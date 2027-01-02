//! Hull scars (trial): a shot that reaches the hull leaves a mark where it struck.
//!
//! - **Where**: the sim's `Hit` names no point on the skin, so the client follows the shot's line (shooter to where its
//!   drawing ended, a little scatter) to the first hull triangle ([`trace`]). The spot is kept in the rest pose of every
//!   hull part it reaches, so it moves with the part.
//! - **Drawing**: the hull shader reads the spots from one buffer (`scars.wesl`). A part names its slot by its mesh tag,
//!   so scarred units keep the shared materials; only a bitten part changes to a two-sided copy, shared between units.
//! - **Variants** ([`Scars::variant`]): 0 none, 1 soot, 2 with cooling glow, 3 with torn plating and ribs, 4 with bites cut
//!   out of a hull in a bad state.
//! - **Repair**: the scars' shares of the hull never add up to more than the hull that is missing; the oldest fade first.
//!
//! Trial code: no content keys, nothing saved, a unit first seen damaged has no scars. Driven by keys (Ctrl+Alt, see
//! [`keys`]), by `scar ...` lines of a bench session ([`command`]) or by `STA64_SCARS` (the same lines, `;` between).

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, MeshTag, VertexAttributeValues};
use bevy::math::Affine3A;
use bevy::prelude::*;
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_resource::BufferUsages;
use bevy::render::renderer::RenderQueue;
use bevy::render::storage::{GpuShaderBuffer, ShaderBuffer};
use bevy::render::{Extract, ExtractSchedule, Render, RenderApp, RenderSystems};
use sta_sim::event::SimEvent;
use sta_sim::EntityId;

use super::hulls::{HullBlend, HullMaterial, HullPart, HullSource};
use crate::sim_link::{SimEntities, SimEntity, SimLink, SimMsg};

/// Parts that can carry scars at once; further ones stay clean.
const SLOTS: usize = 4096;
/// Spots per part, lanes per slot: as in `scars.wesl`.
const SPOTS: usize = 10;
const SLOT: usize = 2 + SPOTS * 4;
/// Spots per unit; the oldest goes when a further one comes.
const UNIT_SPOTS: usize = 16;
/// Seconds after which a spot's heat is down to a third.
const COOLING: f32 = 7.0;
/// How much of the hull's local width a bite's opening may take.
const CAP_SHARE: f32 = 0.45;
/// The hull share under which hits bite.
const HEAVY: f32 = 0.45;
/// The most bites fighting leaves on one unit.
const BITES: usize = 5;

pub(crate) fn new_buffer(buffers: &mut Assets<ShaderBuffer>) -> Handle<ShaderBuffer> {
    let mut buffer = ShaderBuffer::new(vec![[0.0f32; 4]; 1 + SLOTS * SLOT], RenderAssetUsages::RENDER_WORLD);
    buffer.label = "hull scars".into();
    buffer.buffer_usage = BufferUsages::STORAGE | BufferUsages::COPY_DST;
    buffers.add(buffer)
}

/// A triangle of a hull part, in the part's space.
struct Tri {
    p: [Vec3; 3],
    uv: [Vec2; 3],
}

#[derive(Resource)]
pub struct Scars {
    pub variant: u8,
    /// Whether bites keep to a share of the hull's local width, and to the damage map.
    pub cap: bool,
    pub map_on: bool,
    pub(crate) buffer: Handle<ShaderBuffer>,
    /// Seconds added to the clock by `scar age`.
    ahead: f32,
    clock: f32,
    seed: u32,
    slots: HashMap<Entity, usize>,
    free: Vec<usize>,
    next: usize,
    meshes: HashMap<AssetId<Mesh>, Arc<Vec<Tri>>>,
    /// Bitten copies of hull materials by the shared one, and back.
    bitten: HashMap<AssetId<HullMaterial>, (Handle<HullMaterial>, Handle<HullMaterial>)>,
    map: Option<(usize, usize, Vec<u8>)>,
    writes: Vec<(u64, Vec<[f32; 4]>)>,
    /// Measured: hits traced and the time they took (microseconds).
    traced: (u32, f64),
    notice: Option<String>,
}

impl Default for Scars {
    fn default() -> Self {
        Scars {
            variant: 3, cap: true, map_on: false, buffer: Handle::default(), ahead: 0.0, clock: 0.0, seed: 1, slots: HashMap::new(), free: Vec::new(),
            next: 0, meshes: HashMap::new(), bitten: HashMap::new(), map: None, writes: Vec::new(), traced: (0, 0.0), notice: None,
        }
    }
}

impl Scars {
    fn rand(&mut self) -> f32 {
        self.seed = self.seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let x = (self.seed ^ (self.seed >> 15)).wrapping_mul(0x2c1b_3c6d);
        ((x ^ (x >> 13)) >> 8) as f32 / 16_777_216.0
    }

    fn rand_dir(&mut self) -> Vec3 {
        let z = self.rand() * 2.0 - 1.0;
        let a = self.rand() * std::f32::consts::TAU;
        let s = (1.0 - z * z).max(0.0).sqrt();
        Vec3::new(s * a.cos(), z, s * a.sin())
    }

    fn slot(&mut self, part: Entity) -> Option<usize> {
        if let Some(s) = self.slots.get(&part) {
            return Some(*s);
        }
        let s = self.free.pop().or_else(|| (self.next < SLOTS).then(|| { self.next += 1; self.next - 1 }))?;
        self.slots.insert(part, s);
        Some(s)
    }

    /// The damage map at `uv`: 1 bites allowed, 0 protected.
    fn allowed(&self, uv: Vec2) -> f32 {
        match &self.map {
            Some((w, h, px)) if self.map_on => {
                let x = (uv.x.rem_euclid(1.0) * *w as f32) as usize % w;
                let y = (uv.y.rem_euclid(1.0) * *h as f32) as usize % h;
                f32::from(px[y * w + x]) / 255.0
            }
            _ => 1.0,
        }
    }
}

/// One mark on a unit.
struct Spot {
    /// Where it is on each part it reaches: the part, the point and normal in its space, its scale.
    on: Vec<(Entity, Vec3, Vec3, Vec3, f32)>,
    struck: Entity,
    radius: f32,
    born: f32,
    heat: f32,
    seed: f32,
    /// The share of the hull this hit took; what is left of it after repair.
    share: f32,
    left: f32,
    /// How far the plating is open (0..1).
    open: f32,
    /// The bite's radius as wanted, and what the hull's width leaves of it.
    bite: f32,
    room: f32,
    thickness: f32,
    /// Made by a key or a bench line: the hull's state does not fade it.
    by_hand: bool,
}

/// A unit's marks, oldest first.
#[derive(Component, Default)]
pub struct UnitScars {
    spots: Vec<Spot>,
    dirty: bool,
}

/// A hit to trace: a line in the world, the share of the hull it took.
struct Shot {
    unit: Entity,
    from: Vec3,
    to: Vec3,
    share: f32,
    heavy: bool,
    by_hand: bool,
}

static LINES: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Queue a `scar ...` line (without the word): `variant N`, `volley N SEED [heavy]` (every unit), `aim YAW PITCH U V SHARE
/// [heavy]` (every unit, from that direction, offset in shares of its radius), `repair SHARE`, `age SECONDS`, `clear`,
/// `cap on|off`, `map on|off|FILE`, `stats`.
pub fn command(line: &str) {
    LINES.lock().unwrap().push(line.to_owned());
}

pub struct ScarsPlugin;

impl Plugin for ScarsPlugin {
    fn build(&self, app: &mut App) {
        bevy::shader::load_shader_library!(app, "scars.wesl");
        if let Ok(lines) = std::env::var("STA64_SCARS") {
            lines.split(';').for_each(|l| command(l.trim()));
        }
        app.add_systems(Startup, dev_shaders).init_resource::<Scars>()
            .add_systems(PreUpdate, keys.after(bevy::input::InputSystems))
            .add_systems(Update, (strike, bite_materials).chain().after(super::hulls::HullApply).after(crate::app::GameSet::Interpolate))
            .add_systems(PostUpdate, write.before(bevy::camera::visibility::VisibilitySystems::CheckVisibility));
        if let Some(render) = app.get_sub_app_mut(RenderApp) {
            render.init_resource::<Pending>().add_systems(ExtractSchedule, extract).add_systems(Render, upload.in_set(RenderSystems::PrepareBindGroups));
        }
    }
}

/// `STA64_SCAR_SHADERS=<dir>`: the scars' shaders from files, so a look can be tried without a build.
fn dev_shaders(registry: Option<Res<bevy::asset::io::embedded::EmbeddedAssetRegistry>>, server: Option<Res<AssetServer>>) {
    let (Ok(dir), Some(registry), Some(server)) = (std::env::var("STA64_SCAR_SHADERS"), registry, server) else { return };
    for name in ["scars.wesl", "hulls.wesl", "hulls_prepass.wesl", "shadows.wesl"] {
        let Ok(source) = std::fs::read(std::path::Path::new(&dir).join(name)) else { continue };
        let asset = format!("sta64_render/render/{name}");
        registry.insert_asset(std::path::PathBuf::new(), std::path::Path::new(&asset), source);
        server.reload(format!("embedded://{asset}"));
    }
}

#[derive(Resource, Default)]
struct Pending(Handle<ShaderBuffer>, Vec<(u64, Vec<[f32; 4]>)>);

fn extract(scars: Extract<Res<Scars>>, mut pending: ResMut<Pending>) {
    pending.0 = scars.buffer.clone();
    pending.1.extend(scars.writes.iter().cloned());
}

/// Write what changed into the buffer, not the whole of it.
fn upload(mut pending: ResMut<Pending>, buffers: Res<RenderAssets<GpuShaderBuffer>>, queue: Res<RenderQueue>) {
    let Some(buffer) = buffers.get(&pending.0) else { return };
    for (lane, data) in pending.1.drain(..) {
        let bytes: Vec<u8> = data.iter().flatten().flat_map(|f| f.to_le_bytes()).collect();
        queue.write_buffer(&buffer.buffer, lane * 16, &bytes);
    }
}

/// Ctrl+Alt with: N next variant, H hit under the pointer (Shift: a heavy one, which bites in variant 4), K clear,
/// R repair a quarter, B bites keep to the hull's width or not. The keys are taken before the game sees them.
#[allow(clippy::too_many_arguments)]
fn keys(
    mut input: ResMut<ButtonInput<KeyCode>>,
    mut scars: ResMut<Scars>,
    windows: Query<&Window>,
    cameras: Query<(&Camera, &GlobalTransform), crate::shared::camera::MainCamera>,
    units: Query<(Entity, &GlobalTransform), With<SimEntity>>,
    mut aimed: Local<u32>,
) {
    if !input.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight]) || !input.any_pressed([KeyCode::AltLeft, KeyCode::AltRight]) {
        return;
    }
    let mut took = |k: KeyCode| {
        let pressed = input.just_pressed(k);
        if pressed { input.clear_just_pressed(k); }
        pressed
    };
    let (next, hit, clear, repair, cap) = (took(KeyCode::KeyN), took(KeyCode::KeyH), took(KeyCode::KeyK), took(KeyCode::KeyR), took(KeyCode::KeyB));
    let heavy = input.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
    if next {
        command(&format!("variant {}", (scars.variant + 1) % 5));
    }
    if clear { command("clear"); }
    if repair { command("repair 0.25"); }
    if cap { command(if scars.cap { "cap off" } else { "cap on" }); }
    if hit
        && let Some(at) = windows.iter().find_map(|w| w.cursor_position())
        && let Ok((camera, place)) = cameras.single()
        && let Ok(ray) = camera.viewport_to_world(place, at)
    {
        // The unit the line passes nearest to; its own triangles decide the rest.
        let near = units.iter().map(|(e, t)| {
            let along = (t.translation() - ray.origin).dot(*ray.direction).max(0.0);
            (e, ray.get_point(along).distance(t.translation()), along)
        }).min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((e, _, along)) = near {
            *aimed += 1;
            let to = ray.get_point(along);
            let o = ray.origin;
            command(&format!("line {} {} {} {} {} {} {} {}{}", e.to_bits(), o.x, o.y, o.z, to.x, to.y, to.z, if heavy { 0.16 } else { 0.07 }, if heavy { " heavy" } else { "" }));
        } else {
            scars.notice = Some("no unit under the pointer".into());
        }
    }
}

/// A hull part of a unit, where it is now.
struct PartAt {
    e: Entity,
    at: Affine3A,
    inv: Affine3A,
    scale: f32,
    tris: Arc<Vec<Tri>>,
    shown: bool,
    lo: Vec3,
    hi: Vec3,
}

type Parts<'w, 's> = Query<'w, 's, (&'static Mesh3d, &'static HullPart, &'static GlobalTransform, &'static InheritedVisibility, Has<MeshTag>), With<HullSource>>;

fn triangles(mesh: &Mesh) -> Vec<Tri> {
    let (Some(VertexAttributeValues::Float32x3(p)), Some(ix)) = (mesh.attribute(Mesh::ATTRIBUTE_POSITION), mesh.indices()) else { return Vec::new() };
    let uv = match mesh.attribute(Mesh::ATTRIBUTE_UV_0) { Some(VertexAttributeValues::Float32x2(uv)) => Some(uv), _ => None };
    let ix: Vec<usize> = match ix { Indices::U16(v) => v.iter().map(|i| *i as usize).collect(), Indices::U32(v) => v.iter().map(|i| *i as usize).collect() };
    ix.chunks_exact(3).map(|t| Tri {
        p: [p[t[0]].into(), p[t[1]].into(), p[t[2]].into()],
        uv: uv.map_or([Vec2::ZERO; 3], |uv| [uv[t[0]].into(), uv[t[1]].into(), uv[t[2]].into()]),
    }).collect()
}

fn gather(root: Entity, children: &Query<&Children>, parts: &Parts, meshes: &Assets<Mesh>, scars: &mut Scars) -> Vec<PartAt> {
    let mut out = Vec::new();
    for e in children.iter_descendants(root) {
        let Ok((mesh, part, at, vis, _)) = parts.get(e) else { continue };
        if part.effect || part.blend != HullBlend::Solid { continue; }
        let id = mesh.0.id();
        let tris = match scars.meshes.get(&id) {
            Some(t) => t.clone(),
            None => {
                let Some(m) = meshes.get(&mesh.0) else { continue };
                let t = Arc::new(triangles(m));
                scars.meshes.insert(id, t.clone());
                t
            }
        };
        let (lo, hi) = tris.iter().flat_map(|t| t.p).fold((Vec3::MAX, Vec3::MIN), |(l, h), p| (l.min(p), h.max(p)));
        if tris.is_empty() { continue; }
        let at = at.affine();
        out.push(PartAt { e, inv: at.inverse(), scale: at.matrix3.x_axis.length().max(1e-6), at, tris, shown: vis.get(), lo, hi });
    }
    // A unit not drawn now (out of view) is struck all the same, on any of its parts.
    if out.iter().all(|p| !p.shown) {
        out.iter_mut().for_each(|p| p.shown = true);
    }
    out
}

struct Struck {
    part: usize,
    t: f32,
    at: Vec3,
    /// Out of the hull, against the line.
    normal: Vec3,
    uv: Vec2,
}

/// The first hull triangle a line from `o` along unit `d` meets, beyond `from`; with `seen`, only one drawn from there
/// (the hull draws its front faces alone, and a model may be open or inside out).
fn trace(parts: &[PartAt], o: Vec3, d: Vec3, from: f32, seen: bool) -> Option<Struck> {
    let mut best: Option<Struck> = None;
    for (i, part) in parts.iter().enumerate().filter(|(_, p)| p.shown) {
        let lo_ = part.inv.transform_point3(o);
        let ld = part.inv.transform_vector3(d);
        // The part's box first.
        let (a, b) = ((part.lo - lo_) / ld, (part.hi - lo_) / ld);
        let (near, far) = (a.min(b).max_element(), a.max(b).min_element());
        if far < near.max(from) || best.as_ref().is_some_and(|s| near > s.t) { continue; }
        // A mirrored part shows its other faces.
        let facing = part.inv.matrix3.determinant().signum();
        for tri in part.tris.iter() {
            let (e1, e2) = (tri.p[1] - tri.p[0], tri.p[2] - tri.p[0]);
            let h = ld.cross(e2);
            let det = e1.dot(h);
            if det.abs() < 1e-12 || (seen && det * facing < 0.0) { continue; }
            let s = (lo_ - tri.p[0]) / det;
            let u = s.dot(h);
            if !(-1e-5..=1.00001).contains(&u) { continue; }
            let q = s.cross(e1);
            let v = ld.dot(q);
            if v < -1e-5 || u + v > 1.00001 { continue; }
            let t = e2.dot(q);
            if t <= from || best.as_ref().is_some_and(|b| t >= b.t) { continue; }
            let n = (part.inv.matrix3.transpose() * e1.cross(e2)).normalize_or_zero();
            let normal = if n.dot(d) > 0.0 { -n } else { n };
            best = Some(Struck { part: i, t, at: o + d * t, normal, uv: tri.uv[0] * (1.0 - u - v) + tri.uv[1] * u + tri.uv[2] * v });
        }
    }
    best
}

/// How wide the hull is at a struck point, along its surface (or inward, on an edge), no farther than `reach` each way
/// and no farther than the damage map allows; and how thick it is there.
fn room(scars: &Scars, parts: &[PartAt], hit: &Struck, reach: f32, size: f32) -> (f32, f32) {
    let n = hit.normal;
    let u = n.any_orthonormal_vector();
    let w = n.cross(u);
    let lift = reach * 0.35;
    let steps = 9;
    let mut half = [0.0f32; 16];
    for (i, half) in half.iter_mut().enumerate() {
        let a = i as f32 * std::f32::consts::TAU / 16.0;
        let dir = u * a.cos() + w * a.sin();
        for s in 1..=steps {
            let far = reach * s as f32 / steps as f32;
            // The surface goes on where a line straight down finds it about as high.
            let Some(next) = trace(parts, hit.at + dir * far + n * lift, -n, 0.0, true).filter(|h| h.t < lift * 2.2) else { break };
            if scars.allowed(next.uv) < 0.1 { break; }
            *half = far;
        }
    }
    let across = (0..8).map(|i| half[i] + half[i + 8]).fold(f32::MAX, f32::min);
    let thick = trace(parts, hit.at - n * (size * 0.02), -n, size * 0.01, false).map_or(size * 0.3, |h| h.t);
    // A bite is centred on the spot: the nearer edge counts twice.
    let nearest = half.iter().copied().fold(f32::MAX, f32::min) * 2.0;
    if scars.map_on && scars.map.is_some() {
        return (across.min(nearest) * scars.allowed(hit.uv), thick);
    }
    (across.max(thick.min(reach * 2.0)), thick)
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn strike(
    mut cmds: Commands,
    mut scars: ResMut<Scars>,
    mut events: MessageReader<SimMsg>,
    (link, clock, sim): (Option<Res<SimLink>>, Option<Res<crate::clock::AnimClock>>, Option<Res<SimEntities>>),
    ends: Option<Res<super::fx::stock_shots::ShotEnds>>,
    points: Option<Res<super::fx::stock_hull_hits::HullHitPoints>>,
    meshes: Res<Assets<Mesh>>,
    children: Query<&Children>,
    parts: Parts,
    mut units: Query<(Entity, &SimEntity, &GlobalTransform, Option<&mut UnitScars>)>,
    mut notices: Option<MessageWriter<crate::shared::notices::Notice>>,
    sources: Query<(Entity, &HullSource)>,
    mut wait: Local<u32>,
) {
    scars.clock = scars.ahead + clock.as_deref().map_or(0.0, |c| c.game_time() as f32);
    let mut shots: Vec<Shot> = Vec::new();
    let world = |id: EntityId| sim.as_ref().and_then(|s| s.0.get(&id).copied());
    for SimMsg(event) in events.read() {
        let SimEvent::Hit { target, by, weapon, hull, at, .. } = event else { continue };
        let Some(link) = link.as_deref() else { continue };
        if hull.to_f32() <= 0.0 { continue; }
        let Some((unit, view)) = world(*target).zip(link.curr().unit(*target)) else { continue };
        let Ok((_, _, place, _)) = units.get(unit) else { continue };
        let full = view.hull[1].to_f32().max(1.0);
        let share = (hull.to_f32() / full).clamp(0.0, 1.0);
        let heavy = view.hull[0].to_f32() / full < HEAVY;
        let centre = place.translation();
        let flown = ends.as_ref().and_then(|e| e.of(*by, *weapon, *target));
        let end = flown.and_then(|s| s.at).or_else(|| points.as_ref().and_then(|p| p.of(*by, *weapon, *target)))
            .unwrap_or_else(|| { let [x, y, z] = at.to_f32(); Vec3::new(x, y, -z) });
        let end = if end.distance(centre) > 4000.0 { centre } else { end };
        let source = world(*by).and_then(|e| units.get(e).ok()).map(|(_, _, t, _)| t.translation());
        match (flown.map(|s| s.course), source) {
            (_, Some(from)) if from.distance(end) > 1.0 => shots.push(Shot { unit, from, to: end, share, heavy, by_hand: false }),
            (Some(course), _) => shots.push(Shot { unit, from: end - course * 500.0, to: end, share, heavy, by_hand: false }),
            // A blast ring: a few weak marks.
            _ => for _ in 0..3 {
                let from = centre + scars.rand_dir() * 2000.0;
                shots.push(Shot { unit, from, to: centre, share: share / 3.0, heavy: false, by_hand: false });
            },
        }
    }
    // Bench lines and keys wait until there are units with parts.
    let ready = units.iter().any(|(e, ..)| children.iter_descendants(e).any(|d| parts.contains(d)));
    *wait = if ready { *wait + 1 } else { 0 };
    let lines = if *wait > 3 { std::mem::take(&mut *LINES.lock().unwrap()) } else { Vec::new() };
    for line in lines {
        let w: Vec<&str> = line.split_whitespace().collect();
        let num = |i: usize| w.get(i).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
        let heavy = w.last() == Some(&"heavy");
        match w.first().copied().unwrap_or("") {
            "variant" => {
                scars.variant = num(1) as u8;
                let name = ["none", "soot", "soot and cooling glow", "torn plating", "bites"][usize::from(scars.variant.min(4))];
                scars.notice = Some(format!("Hull scars {}: {name}", scars.variant));
                units.iter_mut().filter_map(|u| u.3).for_each(|mut u| u.dirty = true);
            }
            "volley" => {
                scars.seed = num(2) as u32 * 7919 + 1;
                let mut all: Vec<(EntityId, Entity, Vec3)> = units.iter().map(|(e, id, t, _)| (id.0, e, t.translation())).collect();
                all.sort_by_key(|u| u.0);
                for (_, unit, c) in all {
                    for _ in 0..num(1) as u32 {
                        let mut d = scars.rand_dir();
                        d.y = d.y.abs() * 0.7 + 0.25;
                        let share = 0.03 + 0.10 * scars.rand();
                        shots.push(Shot { unit, from: c + d.normalize() * 3000.0, to: c, share, heavy, by_hand: true });
                    }
                }
            }
            "aim" => {
                let (yaw, pitch) = (num(1).to_radians(), num(2).to_radians());
                for (unit, _, t, _) in units.iter() {
                    let (q, c) = (t.rotation(), t.translation());
                    let d = q * Vec3::new(yaw.sin() * pitch.cos(), pitch.sin(), yaw.cos() * pitch.cos());
                    let (right, up) = ((q * Vec3::Y).cross(d).try_normalize().unwrap_or(q * Vec3::X), d);
                    let off = (right * num(3) + up.cross(right) * num(4)) * 100.0;
                    shots.push(Shot { unit, from: c + off + d * 3000.0, to: c + off, share: -num(5), heavy, by_hand: true });
                }
            }
            "line" => {
                let Some(unit) = w.get(1).and_then(|b| b.parse().ok()).and_then(Entity::try_from_bits) else { continue };
                shots.push(Shot { unit, from: Vec3::new(num(2), num(3), num(4)), to: Vec3::new(num(5), num(6), num(7)), share: -num(8), heavy, by_hand: true });
            }
            "repair" => for mut u in units.iter_mut().filter_map(|u| u.3) {
                // The oldest first.
                let mut back = num(1) * u.spots.iter().map(|s| s.share).sum::<f32>().max(0.05);
                for s in &mut u.spots {
                    let take = back.min(s.left);
                    s.left -= take;
                    s.by_hand = true;
                    back -= take;
                }
                u.dirty = true;
                info!("hull scars: repaired, {} marks with something left", u.spots.iter().filter(|s| s.left > 0.0).count());
            },
            "age" => {
                scars.ahead += num(1);
                scars.clock += num(1);
            }
            "clear" => for mut u in units.iter_mut().filter_map(|u| u.3) {
                u.spots.clear();
                u.dirty = true;
            },
            "cap" | "map" => {
                let on = w.get(1) == Some(&"on");
                if w[0] == "cap" {
                    scars.cap = on;
                    scars.notice = Some(format!("Bites keep to the hull's width: {}", if on { "on" } else { "off" }));
                } else if let Some(file) = w.get(1).filter(|f| !["on", "off"].contains(f)) {
                    scars.map = std::fs::read(file).ok().and_then(|b| grey_map(&b));
                    scars.map_on = scars.map.is_some();
                } else {
                    scars.map_on = on;
                }
                units.iter_mut().filter_map(|u| u.3).for_each(|mut u| u.dirty = true);
            }
            "stats" => {
                let spots: usize = units.iter().filter_map(|u| u.3).map(|u| u.spots.len()).sum();
                let (n, us) = scars.traced;
                println!("scars: {spots} spots on {} parts, {} bitten materials, {n} hits traced, {:.0} us each", scars.slots.len(), scars.bitten.len(), us / f64::from(n.max(1)));
                // What draws: hull parts in view, and how many different mesh and material pairs they make (one batch each).
                let mut pairs = HashSet::new();
                let mut drawn = 0;
                for e in units.iter().flat_map(|u| children.iter_descendants(u.0)) {
                    if let Ok((mesh, _, _, vis, _)) = parts.get(e) && vis.get() && let Ok((_, source)) = sources.get(e) {
                        drawn += 1;
                        pairs.insert((mesh.0.id(), source.hull.id()));
                    }
                }
                println!("scars: variant {}, {drawn} hull parts shown in {} mesh and material pairs", scars.variant, pairs.len());
                // How closed each model is: edges only one triangle has, points taken together by place.
                let all: Vec<Entity> = units.iter().map(|u| u.0).take(12).collect();
                for e in all {
                    let at = gather(e, &children, &parts, &meshes, &mut scars);
                    let mut edges: HashMap<([i32; 3], [i32; 3]), u32> = HashMap::new();
                    let mut faces = 0;
                    for part in at.iter().filter(|p| p.shown) {
                        faces += part.tris.len();
                        for t in part.tris.iter() {
                            let p = t.p.map(|p| (part.at.transform_point3(p) * 50.0).round().as_ivec3().to_array());
                            for i in 0..3 {
                                let (a, b) = (p[i], p[(i + 1) % 3]);
                                *edges.entry(if a < b { (a, b) } else { (b, a) }).or_default() += 1;
                            }
                        }
                    }
                    let open = edges.values().filter(|n| **n % 2 == 1).count();
                    println!("scars: unit {e}: {} parts, {faces} faces, {:.1}% open edges", at.iter().filter(|p| p.shown).count(), 100.0 * open as f32 / edges.len().max(1) as f32);
                }
            }
            _ => {}
        }
    }
    if let Some(text) = scars.notice.take() {
        info!("{text}");
        match notices.as_mut() {
            Some(n) => { n.write(crate::shared::notices::Notice { text, severity: crate::shared::notices::Severity::Info, in_match: Some(crate::shared::notices::LineOf::Game) }); }
            None => {}
        }
    }
    let mut known: HashMap<Entity, (Vec<PartAt>, f32)> = HashMap::new();
    let mut added: HashMap<Entity, UnitScars> = HashMap::new();
    let scars = &mut *scars;
    for shot in shots {
        let begun = std::time::Instant::now();
        if !known.contains_key(&shot.unit) {
            let at = gather(shot.unit, &children, &parts, &meshes, scars);
            // The ship's size: half its longest side.
            let Ok((_, _, place, _)) = units.get(shot.unit) else { continue };
            let back = place.affine().inverse();
            let (lo, hi) = at.iter().flat_map(|p| (0..8).map(move |i| {
                let c = Vec3::new(if i & 1 == 0 { p.lo.x } else { p.hi.x }, if i & 2 == 0 { p.lo.y } else { p.hi.y }, if i & 4 == 0 { p.lo.z } else { p.hi.z });
                back.transform_point3(p.at.transform_point3(c))
            })).fold((Vec3::MAX, Vec3::MIN), |(l, h), p| (l.min(p), h.max(p)));
            known.insert(shot.unit, (at, ((hi - lo).max_element() * 0.5).max(1.0)));
        }
        let (at, size) = &known[&shot.unit];
        let size = *size;
        if at.is_empty() { continue; }
        // `aim` and `line` are meant for one place (a negative share); others scatter about theirs.
        let exact = shot.share < 0.0;
        let share = shot.share.abs();
        let centre = units.get(shot.unit).map(|u| u.2.translation()).unwrap_or(shot.to);
        let from = if exact && shot.from.distance(shot.to) > 2900.0 { shot.to + (shot.to - centre) * (size / 100.0 - 1.0) + (shot.from - shot.to) } else { shot.from };
        let to = if exact && shot.from.distance(shot.to) > 2900.0 { shot.to + (shot.to - centre) * (size / 100.0 - 1.0) } else { shot.to };
        let mut hit = None;
        for attempt in 0..8 {
            let spread = if exact { 0.0 } else { size * (if shot.by_hand { 0.75 } else { 0.35 }) * (1.0 - attempt as f32 / 7.0) };
            let to = to + scars.rand_dir() * scars.rand().sqrt() * spread;
            let d = (to - from).normalize_or_zero();
            hit = trace(at, from, d, 0.0, true);
            if hit.is_some() || exact { break; }
        }
        let Some(hit) = hit else { continue };
        let radius = size * (0.12 + 0.34 * share.sqrt()).min(0.27);
        let mut wanted = if shot.heavy { radius * 0.55 } else { 0.0 };
        let now = scars.clock;
        let ship_up = units.get(shot.unit).map_or(Vec3::Y, |u| u.2.rotation() * Vec3::Y);
        let old = units.get_mut(shot.unit).ok().and_then(|u| u.3);
        let mut old = old;
        let u: &mut UnitScars = match old.as_deref_mut() { Some(u) => u, None => added.entry(shot.unit).or_default() };
        u.dirty = true;
        // A wreck full of holes is no better a wreck: at most BITES of them from fighting.
        if !shot.by_hand && u.spots.iter().filter(|s| s.bite > 0.0).count() >= BITES {
            wanted = 0.0;
        }
        // Near an older mark: that one grows and is hot again.
        let struck = at[hit.part].e;
        let here = at[hit.part].inv.transform_point3(hit.at);
        let scale = at[hit.part].scale;
        if let Some(s) = u.spots.iter_mut().find(|s| s.on.iter().any(|o| o.0 == struck && o.1.distance(here) * scale < s.radius * 0.45)) {
            s.radius = (s.radius.max(radius) * 1.1).min(size * 0.3);
            (s.born, s.heat) = (now, 1.0);
            s.share += share;
            s.left = (s.left + share).min(s.share);
            s.open = (s.open + 0.25).min(1.0);
            s.bite = s.bite.max(wanted).max(if s.bite > 0.0 { s.bite * 1.08 } else { 0.0 }).min(size * 0.22);
        } else {
            let (mut width, thickness) = if wanted > 0.0 { room(scars, at, &hit, wanted * 3.0, size) } else { (0.0, size * 0.2) };
            // Earlier bites nearby have taken their part of the width.
            for s in u.spots.iter().filter(|s| s.bite > 0.0) {
                if let Some(o) = s.on.iter().find(|o| o.0 == struck) {
                    let gap = o.1.distance(here) * scale;
                    if gap < width { width -= 2.0 * s.bite.min(s.room) * (1.0 - gap / width.max(1e-3)) * 1.5; }
                }
            }
            let reach = radius * 1.8;
            let on = at.iter().filter_map(|p| {
                let c = p.inv.transform_point3(hit.at);
                (c.clamp(p.lo, p.hi).distance(c) * p.scale < reach).then(|| {
                    let n = (p.at.matrix3.transpose() * hit.normal).normalize_or_zero();
                    let up = (p.at.matrix3.transpose() * ship_up).normalize_or_zero();
                    (p.e, c, Vec3::from(n), Vec3::from(up), p.scale)
                })
            }).collect();
            if u.spots.len() >= UNIT_SPOTS {
                u.spots.remove(0);
            }
            let open = ((share - 0.035) * 14.0).clamp(0.0, 1.0);
            u.spots.push(Spot {
                on, struck, radius, born: now, heat: 1.0, seed: 1.0 + scars.rand() * 90.0, share, left: share,
                open: if open > 0.0 { 0.45 + 0.55 * open } else { 0.0 },
                bite: wanted, room: width.max(0.0) * CAP_SHARE * 0.5, thickness, by_hand: shot.by_hand,
            });
        }
        if exact { info!("hull scars: a mark of radius {radius:.1}, bite {wanted:.1}, {} on the unit", u.spots.len()); }
        scars.traced.0 += 1;
        scars.traced.1 += begun.elapsed().as_secs_f64() * 1e6;
    }
    for (e, u) in added {
        cmds.entity(e).try_insert(u);
    }
    // Repair: the marks' shares add up to no more than the hull that is missing.
    let Some(link) = link.as_deref() else { return };
    for (_, id, _, u) in &mut units {
        let (Some(mut u), Some(view)) = (u, link.curr().unit(id.0)) else { continue };
        let missing = 1.0 - (view.hull[0].to_f32() / view.hull[1].to_f32().max(1.0)).clamp(0.0, 1.0);
        let mut over = u.spots.iter().filter(|s| !s.by_hand).map(|s| s.left).sum::<f32>() - missing;
        let gone = u.spots.iter().any(|s| s.left <= 0.0);
        if over <= 1e-4 && !gone { continue; }
        for s in u.spots.iter_mut().filter(|s| !s.by_hand) {
            let take = over.clamp(0.0, s.left);
            s.left -= take;
            over -= take;
        }
        u.spots.retain(|s| s.left > 0.0);
        u.dirty = true;
    }
}

/// A grey PGM (P5) picture.
fn grey_map(b: &[u8]) -> Option<(usize, usize, Vec<u8>)> {
    let mut at = 0;
    let mut word = || {
        while b.get(at)?.is_ascii_whitespace() { at += 1; }
        let from = at;
        while !b.get(at)?.is_ascii_whitespace() { at += 1; }
        std::str::from_utf8(&b[from..at]).ok().map(|w| (w.to_owned(), at))
    };
    let (kind, _) = word()?;
    let (w, _) = word()?;
    let (h, _) = word()?;
    let (_, end) = word()?;
    let (w, h) = (w.parse().ok()?, h.parse().ok()?);
    (kind == "P5" && b.len() > end + w * h).then(|| (w, h, b[end + 1..end + 1 + w * h].to_vec()))
}

/// Write changed units' spots into the buffer's slots and name the slots on their parts.
#[allow(clippy::type_complexity)]
fn write(
    mut cmds: Commands,
    mut scars: ResMut<Scars>,
    mut units: Query<&mut UnitScars>,
    tags: Query<(Option<&MeshTag>, Option<&super::shadows::Proxied>), With<HullPart>>,
) {
    let scars = &mut *scars;
    scars.writes.clear();
    scars.writes.push((0, vec![[scars.clock, f32::from(scars.variant), COOLING, 0.0]]));
    let mut wanted: HashSet<Entity> = HashSet::new();
    for mut u in &mut units {
        wanted.extend(u.spots.iter().flat_map(|s| s.on.iter().map(|o| o.0)));
        if !u.dirty { continue; }
        u.dirty = false;
        let mut by_part: HashMap<Entity, Vec<(&Spot, Vec3, Vec3, Vec3, f32)>> = HashMap::new();
        // The newest first: a part shows at most SPOTS.
        for s in u.spots.iter().rev() {
            for (e, c, n, up, scale) in &s.on {
                by_part.entry(*e).or_default().push((s, *c, *n, *up, *scale));
            }
        }
        for (e, spots) in by_part {
            let Ok((tag, proxy)) = tags.get(e) else { continue };
            // A copy out of sight keeps its light factor.
            if tag.is_some_and(|t| t.value > 65535) { continue; }
            let Some(slot) = scars.slot(e) else { continue };
            let mut lanes = vec![[0.0; 4]; SLOT];
            let n = spots.len().min(SPOTS);
            let (_, _, _, up, scale) = spots[0];
            lanes[0] = [n as f32, up.x, up.y, up.z];
            // Decks about as high as a few per cent of the ship, by its smallest usual mark.
            let deck = spots.iter().map(|s| s.0.radius).fold(f32::MAX, f32::min) * 0.17;
            lanes[1] = [deck / scale, 0.0, 0.0, 0.0];
            for (i, (s, c, n, _, scale)) in spots.iter().take(SPOTS).enumerate() {
                let left = (s.left / s.share.max(1e-5)).clamp(0.0, 1.0);
                let mut bite = if scars.cap || scars.map_on { s.bite.min(s.room) } else { s.bite };
                // Too narrow for a bite worth seeing: soot and torn plating only.
                if bite < s.radius * 0.16 { bite = 0.0; }
                let at = 2 + i * 4;
                lanes[at] = [c.x, c.y, c.z, s.radius / scale];
                lanes[at + 1] = [n.x, n.y, n.z, s.born];
                lanes[at + 2] = [s.seed, left, s.heat, if s.struck == e { 1.0 } else { 0.0 }];
                lanes[at + 3] = [bite / scale, s.thickness / scale, s.open, 0.0];
            }
            scars.writes.push(((1 + slot * SLOT) as u64, lanes));
            let value = slot as u32 + 1;
            if tag.is_none_or(|t| t.value != value) {
                cmds.entity(e).try_insert(MeshTag::new(value));
                if let Some(p) = proxy { cmds.entity(p.0).try_insert(MeshTag::new(value)); }
            }
        }
    }
    let gone: Vec<Entity> = scars.slots.keys().copied().filter(|e| !wanted.contains(e)).collect();
    for e in gone {
        if let Some(s) = scars.slots.remove(&e) { scars.free.push(s); }
        if let Ok((_, proxy)) = tags.get(e) {
            cmds.entity(e).try_remove::<MeshTag>();
            if let Some(p) = proxy { cmds.entity(p.0).try_remove::<MeshTag>(); }
        }
    }
}

/// Give a bitten unit's parts the two-sided, discarding copy of their material, and take it back.
#[allow(clippy::type_complexity)]
fn bite_materials(
    mut scars: ResMut<Scars>,
    units: Query<&UnitScars>,
    mut parts: Query<(Entity, &mut HullSource, &mut MeshMaterial3d<HullMaterial>), Without<super::hulls::fade::FadedHull>>,
    mut materials: ResMut<Assets<HullMaterial>>,
) {
    let mut wanted: HashSet<Entity> = HashSet::new();
    if scars.variant == 4 {
        for s in units.iter().flat_map(|u| &u.spots).filter(|s| s.bite > 0.0) {
            wanted.extend(s.on.iter().map(|o| o.0));
        }
    }
    if wanted.is_empty() && scars.bitten.is_empty() { return; }
    let back: HashMap<AssetId<HullMaterial>, Handle<HullMaterial>> = scars.bitten.values().map(|(own, copy)| (copy.id(), own.clone())).collect();
    for (e, mut source, mut shown) in &mut parts {
        let own = back.get(&source.hull.id()).cloned();
        match (wanted.contains(&e), own) {
            (true, None) => {
                let shared = source.hull.clone();
                let copy = match scars.bitten.get(&shared.id()) {
                    Some((_, c)) => c.clone(),
                    None => {
                        let Some(m) = materials.get(&shared).map(as_bitten) else { continue };
                        let copy = materials.add(m);
                        scars.bitten.insert(shared.id(), (shared, copy.clone()));
                        copy
                    }
                };
                source.hull = copy.clone();
                shown.0 = copy;
            }
            (false, Some(own)) => {
                source.hull = own.clone();
                shown.0 = own;
            }
            _ => {}
        }
    }
    // The copies follow their own (team colour, flipbook, a changed look).
    for (own, copy) in scars.bitten.values() {
        let Some(m) = materials.get(own).map(as_bitten) else { continue };
        if materials.get(copy).is_some_and(|c| c.params != m.params || c.texture != m.texture)
            && let Some(mut c) = materials.get_mut(copy)
        {
            *c = m;
        }
    }
}

fn as_bitten(m: &HullMaterial) -> HullMaterial {
    let mut m = m.clone();
    m.params.map.z = 1.0;
    m.double_sided = true;
    m
}
