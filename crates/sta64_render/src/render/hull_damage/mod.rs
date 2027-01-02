//! Hull damage: a shot that reaches the hull leaves a mark where it struck ("Hull damage" of the graphics options,
//! [`Settings::hull_damage`]; off by default, the originals have nothing like it). Drawing only: the simulation, saves,
//! replays and the protocol know nothing of it.
//!
//! - **What counts as a hull hit.** Hull taken by the hit (`SimEvent::Hit`'s `hull`). Armada I has one pool for shields
//!   and hull: there the lower half of the pool stands for the hull ([`ONE_POOL_HULL`], STA64's own choice), for hits,
//!   loading and repair alike ([`missing`]).
//! - **Where.** The event names no point on the skin. The line of the shot (shooter to the end of its drawing, with a
//!   little scatter) is followed to the first hull triangle ([`trace`]). The mark is kept in the rest space of every hull
//!   part it reaches, so it moves with the part. A blast ring has no line: a few weak marks from any side.
//! - **Repair.** The marks' shares of the hull never add up to more than the hull that is missing; the oldest fade first.
//! - **A unit first seen damaged** (a loaded game, the option switched on, another model): marks for the hull it has lost,
//!   from a seed of its id, so they are the same every time. They are cold. The same for a unit that has lost
//!   [`UNSEEN_FROM`] of its hull from one frame to the next with no hit to tell of it (out of sight, by a mission).
//! - **Two looks** ([`METAL`], [`LIVING`]): torn plating over frames, or a wound where the race's hulls are grown
//!   ([`sta_content::ContentDb::living_hulls`]).
//! - **Limits.** [`UNIT_MARKS`] per unit, [`ALL_MARKS`] in all (the oldest go), [`PART_MARKS`] drawn per hull part,
//!   [`FRAME_WORK`] of tracing per frame (the rest waits), and the shader fades marks out once they are a few pixels wide.
//!
//! Who has none: ghosts out of sight (the part's tag holds the ghost's light; the marks are back with the unit),
//! placement ghosts and build previews (no unit), units under construction (and they start clean), debris, and a unit
//! that is already dying takes no further ones. On a cloaked ship they fade with the hull they are drawn on.
//!
//! **Drawing.** The hull shader reads the marks from one buffer (`hull_damage.wesl`); a part names its slot there by its
//! mesh tag, so damaged units keep the shared materials and undamaged ones carry no tag.

mod trace;

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;

use bevy::asset::RenderAssetUsages;
use bevy::math::Affine3A;
use bevy::mesh::MeshTag;
use bevy::prelude::*;
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_resource::BufferUsages;
use bevy::render::renderer::RenderQueue;
use bevy::render::storage::{GpuShaderBuffer, ShaderBuffer};
use bevy::render::{Extract, ExtractSchedule, Render, RenderApp, RenderSystems};
use sta_assets::model::Model;
use sta_content::ContentDb;
use sta_sim::event::SimEvent;
use sta_sim::view::UnitFlags;
use sta_sim::{EntityId, UnitView};

use super::appearance::{ModelInstance, ModelNode, ModelPart};
use super::hulls::{HullBlend, HullPart};
use crate::shared::settings::Settings;
use crate::sim_link::{ContentRes, SimEntities, SimEntity, SimLink, SimMsg};
use trace::PartTree;

/// How marks look on one kind of hull. Lengths are shares of the unit's half length.
struct Look {
    /// The radius of the smallest mark, what a hit that takes the whole hull adds to it, and the largest.
    smallest: f32,
    growth: f32,
    largest: f32,
    /// The hull share a hit must take to open the hull, and how much more opens it fully.
    opens_at: f32,
    opens_over: f32,
    /// Seconds after which a mark's heat is down to a third.
    cooling: f32,
    /// The distance between frames under the plating, as a share of the smallest mark on the part.
    spacing: f32,
    living: bool,
}

/// Plating torn open over frames and stringers.
const METAL: Look = Look { smallest: 0.12, growth: 0.34, largest: 0.27, opens_at: 0.035, opens_over: 0.07, cooling: 7.0, spacing: 0.17, living: false };
/// A dark, wet wound with a soft edge.
const LIVING: Look = Look { cooling: 3.0, living: true, ..METAL };

/// Armada I: the share of its single pool that stands for the hull.
const ONE_POOL_HULL: f32 = 0.5;
/// Marks per unit, and in all. The oldest go when a further one comes.
const UNIT_MARKS: usize = 16;
const ALL_MARKS: usize = 2048;
/// Hits waiting to be traced; the oldest go.
const WAITING: usize = 256;
/// Hits traced per frame; building a part's tree counts one per [`TREE_WORK`] triangles.
const FRAME_WORK: i32 = 16;
const TREE_WORK: usize = 200;
/// The hull share below which a unit first seen damaged stays clean.
const SEED_FROM: f32 = 0.02;
/// The hull share lost at once without a hit that is marked like damage seen late. A slow drain leaves no mark.
const UNSEEN_FROM: f32 = 0.1;

/// Hull parts that can show marks at once; further ones stay clean.
const SLOTS: u32 = 4096;
/// Marks drawn per part and lanes per slot, as in `hull_damage.wesl`.
const PART_MARKS: usize = 10;
const SLOT_LANES: usize = 2 + PART_MARKS * 3;

/// Whether a hull part's mesh tag names a slot of marks. Every other tag is the bits of a light factor
/// (`fog_objects`, `moons`), which are far above.
pub(crate) fn is_mark_tag(tag: u32) -> bool {
    (1..=SLOTS).contains(&tag)
}

/// The marks' buffer, which every hull material binds.
pub(crate) fn new_buffer(buffers: &mut Assets<ShaderBuffer>) -> Handle<ShaderBuffer> {
    let mut buffer = ShaderBuffer::new(vec![[0.0f32; 4]; 1 + SLOTS as usize * SLOT_LANES], RenderAssetUsages::RENDER_WORLD);
    buffer.label = "hull damage".into();
    buffer.buffer_usage = BufferUsages::STORAGE | BufferUsages::COPY_DST;
    buffers.add(buffer)
}

/// Whether hulls show damage. Follows the player's setting where there is one.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct HullDamage(pub bool);

/// A mark as one hull part carries it, in that part's space.
struct OnPart {
    part: Entity,
    at: Vec3,
    normal: Vec3,
    up: Vec3,
    /// The part's scale in the unit's frame.
    scale: f32,
}

struct Mark {
    on: Vec<OnPart>,
    /// The part that was struck.
    struck: Entity,
    /// In the unit's frame.
    radius: f32,
    born: f32,
    heat: f32,
    seed: f32,
    /// The share of the hull this hit took, and what is left of it after repair.
    share: f32,
    left: f32,
    /// How far the hull is open (0..1).
    open: f32,
}

/// A unit's marks, oldest first. Every unit has the component while the option is on.
#[derive(Component)]
struct HullMarks {
    marks: Vec<Mark>,
    /// The model they are on.
    model: usize,
    /// Whether the unit has the marks of the damage it was first seen with.
    settled: bool,
    /// The share of its hull that was missing in the last frame.
    missing: f32,
    living: bool,
    random: Random,
    changed: bool,
}

/// A hit to trace: a line in the unit's frame (none: a blast, from any side) and the share of the hull it took.
struct Shot {
    unit: Entity,
    line: Option<(Vec3, Vec3)>,
    share: f32,
}

/// Numbers from a seed, the same on every run.
#[derive(Clone, Copy)]
struct Random(u32);

impl Random {
    fn of(id: EntityId) -> Random {
        Random((id.0 as u32).wrapping_mul(0x9e37_79b9) ^ 0x5bd1_e995)
    }

    /// 0 to 1.
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(0x9e37_79b9);
        let mut x = self.0;
        x = (x ^ (x >> 16)).wrapping_mul(0x21f0_aaad);
        x = (x ^ (x >> 15)).wrapping_mul(0x735a_2d97);
        ((x ^ (x >> 15)) >> 8) as f32 / 16_777_216.0
    }

    fn direction(&mut self) -> Vec3 {
        let y = self.next() * 2.0 - 1.0;
        let a = self.next() * std::f32::consts::TAU;
        let r = (1.0 - y * y).max(0.0).sqrt();
        Vec3::new(r * a.cos(), y, r * a.sin())
    }
}

/// The parts' trees of one model (kept alive, so that its address stays its own), by node, group and scale.
type ModelTrees = (Arc<Model>, HashMap<(usize, usize, u32), Option<Arc<PartTree>>>);

#[derive(Resource, Default)]
struct DamageState {
    waiting: VecDeque<Shot>,
    /// The hull shares this frame's hits took, by unit.
    told: HashMap<Entity, f32>,
    trees: HashMap<usize, ModelTrees>,
    /// The slots a unit's parts hold.
    slots: HashMap<Entity, Vec<(Entity, u32)>>,
    free: Vec<u32>,
    used: u32,
    /// What changed in the buffer this frame: the first lane and the lanes.
    writes: Vec<(u64, Vec<[f32; 4]>)>,
}

impl DamageState {
    fn take_slot(&mut self) -> Option<u32> {
        self.free.pop().or_else(|| (self.used < SLOTS).then(|| {
            self.used += 1;
            self.used
        }))
    }
}

pub struct HullDamagePlugin;

impl Plugin for HullDamagePlugin {
    fn build(&self, app: &mut App) {
        bevy::shader::load_shader_library!(app, "hull_damage.wesl");
        app.init_resource::<HullDamage>()
            .init_resource::<DamageState>()
            .add_systems(
                Update,
                (follow_setting, hits, mark)
                    .chain()
                    // After the shots of this frame are drawn: they know where they end.
                    .after(crate::app::GameSet::Interpolate)
                    .after(super::hulls::HullApply),
            )
            .add_systems(PostUpdate, write.before(bevy::camera::visibility::VisibilitySystems::CheckVisibility));
        if let Some(render) = app.get_sub_app_mut(RenderApp) {
            render
                .init_resource::<Uploads>()
                .add_systems(ExtractSchedule, extract)
                .add_systems(Render, upload.in_set(RenderSystems::PrepareBindGroups));
        }
    }
}

fn follow_setting(settings: Option<Res<Settings>>, mut on: ResMut<HullDamage>) {
    if let Some(s) = settings.filter(|s| s.is_changed()) {
        on.set_if_neq(HullDamage(s.hull_damage));
    }
}

/// The share of its hull `unit` has lost (0..1). Armada I's single pool: of the pool's part that stands for the hull.
fn missing(db: Option<&ContentDb>, unit: &UnitView) -> f32 {
    let full = unit.hull[1].to_f32() * hull_part(db, unit);
    if full <= 0.0 { 0.0 } else { (1.0 - unit.hull[0].to_f32() / full).clamp(0.0, 1.0) }
}

/// The share of the unit's hull points that is hull.
fn hull_part(db: Option<&ContentDb>, unit: &UnitView) -> f32 {
    let one_pool = db.and_then(|db| db.unit(unit.def).map(|d| db.unit_features(d).a1_compat)).unwrap_or(false);
    if one_pool { ONE_POOL_HULL } else { 1.0 }
}

fn building(unit: &UnitView) -> bool {
    unit.progress.is_some_and(|p| p < sta_core::Fixed::ONE)
}

/// Take this frame's hull hits in, as lines in the struck unit's frame: it has moved on when they are traced.
#[allow(clippy::too_many_arguments)]
fn hits(
    on: Res<HullDamage>,
    mut events: MessageReader<SimMsg>,
    mut state: ResMut<DamageState>,
    link: Option<Res<SimLink>>,
    content: Option<Res<ContentRes>>,
    entities: Option<Res<SimEntities>>,
    places: Query<&GlobalTransform>,
    ends: Option<Res<super::fx::stock_shots::ShotEnds>>,
    points: Option<Res<super::fx::stock_hull_hits::HullHitPoints>>,
) {
    let (true, Some(link), Some(entities)) = (on.0, link, entities) else {
        events.clear();
        return;
    };
    let db = content.as_deref().map(|c| &*c.0);
    let place = |id: &EntityId| entities.0.get(id).and_then(|e| Some((*e, places.get(*e).ok()?)));
    for SimMsg(event) in events.read() {
        let SimEvent::Hit { target, by, weapon, hull, at, .. } = event else { continue };
        let Some((entity, frame)) = place(target) else { continue };
        let Some(unit) = link.curr().unit(*target).filter(|u| !building(u) && !u.flags.contains(UnitFlags::DYING)) else { continue };
        let full = unit.hull[1].to_f32() * hull_part(db, unit);
        let share = if full > 0.0 { (hull.to_f32() / full).min(1.0) } else { 0.0 };
        if share <= 0.0 || missing(db, unit) <= 0.0 {
            continue;
        }
        let drawn = ends.as_ref().and_then(|e| e.of(*by, *weapon, *target));
        let end = drawn.and_then(|s| s.at)
            .or_else(|| points.as_ref().and_then(|p| p.of(*by, *weapon, *target)))
            .unwrap_or_else(|| super::units::to_bevy(at.to_f32()));
        let from = place(by).map(|(_, t)| t.translation()).filter(|from| from.distance(end) > 1.0)
            // A shooter already gone: the course its shot was drawn on.
            .or_else(|| drawn.map(|s| end - s.course * frame.translation().distance(end).max(1000.0)));
        let back = frame.affine().inverse();
        let line = from.map(|from| (back.transform_point3(from), back.transform_point3(end)));
        if state.waiting.len() >= WAITING {
            state.waiting.pop_front();
        }
        *state.told.entry(entity).or_default() += share;
        state.waiting.push_back(Shot { unit: entity, line, share });
    }
}

/// A hull part of a unit, as it stands in the unit's frame.
struct PartAt {
    entity: Entity,
    at: Affine3A,
    inverse: Affine3A,
    scale: f32,
    tree: Arc<PartTree>,
}

/// A unit's drawn hull parts and half its longest side.
struct Hull {
    parts: Vec<PartAt>,
    half: f32,
}

type Parts<'w, 's> = Query<'w, 's, (&'static ModelPart, &'static HullPart, &'static GlobalTransform)>;
type Tree<'w, 's> = Query<'w, 's, (Option<&'static Children>, Option<&'static Visibility>, Option<(&'static ModelNode, &'static Name)>)>;

/// The hull of `unit` now. Nodes that are switched off (damage not shown yet, another side's parts) are left out, a unit
/// out of view is not; neither are parts of other models the unit carries (an overlay, a projection). `work` goes down by what had to be built.
fn hull_of(unit: Entity, frame: &GlobalTransform, instance: &ModelInstance, parts: &Parts, tree: &Tree, state: &mut DamageState, work: &mut i32) -> Hull {
    let back = frame.affine().inverse();
    let (_, trees) = state.trees.entry(Arc::as_ptr(&instance.model) as usize).or_insert_with(|| (instance.model.clone(), HashMap::new()));
    let mut out = Hull { parts: Vec::new(), half: 1.0 };
    let (mut lo, mut hi) = (Vec3::MAX, Vec3::MIN);
    // Each with the node of the unit's own model it hangs on.
    let mut open = vec![(unit, None)];
    while let Some((entity, node)) = open.pop() {
        let Ok((children, visibility, own)) = tree.get(entity) else { continue };
        if entity != unit && visibility == Some(&Visibility::Hidden) {
            continue;
        }
        let own = own.filter(|(n, name)| n.root == unit && instance.model.nodes.get(n.index).is_some_and(|m| m.name == name.as_str())).map(|(n, _)| n.index);
        open.extend(children.into_iter().flatten().map(|c| (*c, own)));
        let Ok((part, hull, at)) = parts.get(entity) else { continue };
        if node != Some(part.node) || hull.effect || hull.blend != HullBlend::Solid {
            continue;
        }
        let built = trees.entry((part.node, part.group, instance.scale.to_bits())).or_insert_with(|| {
            let built = PartTree::of_surface(&instance.model, part.node, part.group, instance.scale);
            *work -= built.as_ref().map_or(0, |t| t.len() / TREE_WORK) as i32;
            built.map(Arc::new)
        });
        let Some(tree) = built.clone() else { continue };
        let at = back * at.affine();
        let scale = at.matrix3.x_axis.length();
        if !at.is_finite() || scale < 1e-6 || at.matrix3.determinant().abs() < 1e-12 {
            continue;
        }
        let (a, b) = tree.bounds();
        for i in 0..8 {
            let corner = Vec3::new(if i & 1 == 0 { a.x } else { b.x }, if i & 2 == 0 { a.y } else { b.y }, if i & 4 == 0 { a.z } else { b.z });
            let p = at.transform_point3(corner);
            (lo, hi) = (lo.min(p), hi.max(p));
        }
        out.parts.push(PartAt { entity, inverse: at.inverse(), at, scale, tree });
    }
    if !out.parts.is_empty() {
        out.half = ((hi - lo).max_element() * 0.5).max(1e-3);
    }
    out
}

impl Hull {
    /// The part a line from `o` to `to` and on meets first, the place and the normal there, towards `o`.
    fn first(&self, o: Vec3, to: Vec3) -> Option<(usize, Vec3, Vec3)> {
        let d = (to - o).try_normalize()?;
        let mut best: Option<(usize, trace::Met)> = None;
        for (i, part) in self.parts.iter().enumerate() {
            let (po, pd) = (part.inverse.transform_point3(o), part.inverse.transform_vector3(d));
            let facing = part.inverse.matrix3.determinant().signum();
            if let Some(met) = part.tree.first(po, pd, facing, best.map_or(f32::MAX, |b| b.1.far)) {
                best = Some((i, met));
            }
        }
        let (i, met) = best?;
        let n = (self.parts[i].inverse.matrix3.transpose() * met.normal).normalize_or(-d);
        Some((i, o + d * met.far, if n.dot(d) > 0.0 { -n } else { n }))
    }
}

/// Put the mark of a hit that took `share` of the hull on `unit`, at clock `now` and with `heat`. `false`: its line met
/// no hull.
fn strike(unit: &mut HullMarks, hull: &Hull, line: Option<(Vec3, Vec3)>, share: f32, now: f32, heat: f32) -> bool {
    let look = if unit.living { &LIVING } else { &METAL };
    let random = &mut unit.random;
    // Scatter about the end of the line, less with every try that misses a narrow hull.
    const TRIES: u32 = 8;
    let Some((struck, at, normal)) = (0..TRIES).find_map(|i| {
        let (from, to, spread) = match line {
            Some((from, to)) => (from, to, 0.35),
            None => (random.direction() * hull.half * 20.0, Vec3::ZERO, 0.75),
        };
        let spread = hull.half * spread * (1.0 - i as f32 / (TRIES - 1) as f32);
        let to = to + random.direction() * random.next().sqrt() * spread;
        hull.first(from, to)
    }) else { return false };
    let part = &hull.parts[struck];
    let radius = hull.half * (look.smallest + look.growth * share.sqrt()).min(look.largest);
    let here = part.inverse.transform_point3(at);
    unit.changed = true;
    // Close to an older mark: that one grows, opens and is hot again.
    if let Some(m) = unit.marks.iter_mut().find(|m| m.on.iter().any(|o| o.part == part.entity && o.at.distance(here) * o.scale < m.radius * 0.45)) {
        m.radius = (m.radius.max(radius) * 1.1).min(hull.half * look.largest * 1.1);
        (m.born, m.heat) = (now, heat);
        m.share += share;
        m.left = (m.left + share).min(m.share);
        m.open = (m.open + 0.25).min(1.0);
        return true;
    }
    let reach = radius * 1.8;
    let on = hull.parts.iter().filter_map(|p| {
        let c = p.inverse.transform_point3(at);
        let (lo, hi) = p.tree.bounds();
        (c.clamp(lo, hi).distance(c) * p.scale < reach).then(|| {
            let turn = p.at.matrix3.transpose();
            OnPart { part: p.entity, at: c, normal: (turn * normal).normalize_or(normal), up: (turn * Vec3::Y).normalize_or(Vec3::Y), scale: p.scale }
        })
    }).collect();
    let open = ((share - look.opens_at) / look.opens_over).clamp(0.0, 1.0);
    let open = if open > 0.0 { 0.45 + 0.55 * open } else { 0.0 };
    if unit.marks.len() >= UNIT_MARKS {
        unit.marks.remove(0);
    }
    unit.marks.push(Mark { on, struck: part.entity, radius, born: now, heat, seed: 1.0 + random.next() * 90.0, share, left: share, open });
    true
}

/// Let the oldest marks fade until all of them together are no more than the hull that is `missing`.
fn repair(unit: &mut HullMarks, missing: f32) {
    let mut over = unit.marks.iter().map(|m| m.left).sum::<f32>() - missing;
    if over <= 1e-4 {
        return;
    }
    for m in &mut unit.marks {
        let take = over.clamp(0.0, m.left);
        m.left -= take;
        over -= take;
    }
    unit.marks.retain(|m| m.left > 1e-5);
    unit.changed = true;
}

/// Give the unit, first seen with `missing` of its hull gone, marks for it.
fn seed(unit: &mut HullMarks, hull: &Hull, missing: f32, now: f32) {
    let mut lost = unit.marks.iter().map(|m| m.left).sum::<f32>();
    for _ in 0..UNIT_MARKS {
        if missing - lost < SEED_FROM {
            break;
        }
        let share = (0.04 + 0.1 * unit.random.next()).min(missing - lost);
        // Mostly from above and the sides, where a player looks.
        let mut from = unit.random.direction();
        from.y = from.y.abs() * 0.7 + 0.25;
        let aside = unit.random.direction() * hull.half * 0.6 * unit.random.next();
        strike(unit, hull, Some((from.normalize_or(Vec3::Y) * hull.half * 20.0 + aside, aside)), share, now, 0.0);
        lost += share;
    }
}

/// Trace the waiting hits, seed the units first seen damaged, fade what is repaired.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn mark(
    mut commands: Commands,
    on: Res<HullDamage>,
    mut state: ResMut<DamageState>,
    link: Option<Res<SimLink>>,
    content: Option<Res<ContentRes>>,
    clock: Option<Res<crate::clock::AnimClock>>,
    mut units: Query<(Entity, &SimEntity, &ModelInstance, &GlobalTransform, Option<&mut HullMarks>)>,
    parts: Parts,
    tree: Tree,
) {
    let (true, Some(link)) = (on.0, link) else {
        if on.is_changed() {
            for (entity, .., marks) in &units {
                if marks.is_some() {
                    commands.entity(entity).try_remove::<HullMarks>();
                }
            }
            state.waiting.clear();
            state.trees.clear();
        }
        return;
    };
    if units.is_empty() {
        // Between matches.
        state.waiting.clear();
        state.trees.clear();
        return;
    }
    let told = std::mem::take(&mut state.told);
    let db = content.as_deref().map(|c| &*c.0);
    let now = clock.as_deref().map_or(0.0, |c| c.game_time() as f32);
    let mut work = FRAME_WORK;
    let mut hulls: HashMap<Entity, Hull> = HashMap::new();
    let mut added = false;
    for (entity, id, instance, frame, marks) in &mut units {
        let Some(unit) = link.curr().unit(id.0) else { continue };
        let model = Arc::as_ptr(&instance.model) as usize;
        let Some(mut marks) = marks else {
            // From the next frame on, when its parts have their places. What is still being built starts clean.
            let living = db.is_some_and(|db| db.unit(unit.def).is_some_and(|d| db.living_hulls(&d.race)));
            commands.entity(entity).try_insert(HullMarks { marks: Vec::new(), model, settled: building(unit), missing: 1.0, living, random: Random::of(id.0), changed: false });
            continue;
        };
        if marks.model != model || marks.marks.iter().any(|m| !parts.contains(m.struck)) {
            // Another model, or the same one built anew: the old places are gone.
            let living = marks.living;
            *marks = HullMarks { marks: Vec::new(), model, settled: building(unit), missing: 1.0, living, random: Random::of(id.0), changed: true };
            continue;
        }
        if building(unit) {
            if !marks.marks.is_empty() {
                marks.marks.clear();
                marks.changed = true;
            }
            // What it lacks when it is finished is no damage.
            marks.missing = 1.0;
            continue;
        }
        let missing = missing(db, unit);
        if missing - marks.missing - told.get(&entity).unwrap_or(&0.0) >= UNSEEN_FROM {
            marks.settled = false;
        }
        marks.missing = missing;
        if !marks.settled && work > 0 {
            if missing >= SEED_FROM {
                let hull = hull_of(entity, frame, instance, &parts, &tree, &mut state, &mut work);
                seed(&mut marks, &hull, missing, now);
                work -= marks.marks.len() as i32;
                hulls.insert(entity, hull);
                added = true;
            }
            marks.settled = true;
        }
        repair(&mut marks, missing);
    }
    while work > 0 && let Some(shot) = state.waiting.pop_front() {
        let Ok((_, id, instance, frame, Some(mut marks))) = units.get_mut(shot.unit) else { continue };
        let Some(unit) = link.curr().unit(id.0) else { continue };
        let hull = match hulls.entry(shot.unit) {
            std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
            std::collections::hash_map::Entry::Vacant(e) => e.insert(hull_of(shot.unit, frame, instance, &parts, &tree, &mut state, &mut work)),
        };
        // A blast reaches the hull in several places.
        let places = if shot.line.is_some() { 1 } else { 3 };
        for _ in 0..places {
            added |= strike(&mut marks, hull, shot.line, shot.share / places as f32, now, 1.0);
            work -= 1;
        }
        repair(&mut marks, missing(db, unit));
    }
    if added {
        let mut all: usize = units.iter().filter_map(|u| u.4).map(|m| m.marks.len()).sum();
        while all > ALL_MARKS {
            let oldest = units.iter_mut().filter_map(|u| u.4).filter(|m| !m.marks.is_empty()).min_by(|a, b| a.marks[0].born.total_cmp(&b.marks[0].born));
            let Some(mut unit) = oldest else { break };
            unit.marks.remove(0);
            unit.changed = true;
            all -= 1;
        }
    }
}

/// The lanes of a part's slot with `marks`, the newest first.
fn lanes(living: bool, marks: &[(&Mark, &OnPart)]) -> Vec<[f32; 4]> {
    let look = if living { &LIVING } else { &METAL };
    let mut out = vec![[0.0; 4]; SLOT_LANES];
    let n = marks.len().min(PART_MARKS);
    let Some((_, first)) = marks.first() else { return out };
    out[0] = [n as f32, first.up.x, first.up.y, first.up.z];
    let smallest = marks.iter().map(|(m, _)| m.radius).fold(f32::MAX, f32::min);
    out[1] = [smallest * look.spacing / first.scale, look.cooling, if look.living { 1.0 } else { 0.0 }, 0.0];
    for (i, (m, on)) in marks.iter().take(n).enumerate() {
        let left = (m.left / m.share.max(1e-5)).clamp(0.0, 1.0);
        out[2 + i * 3] = [on.at.x, on.at.y, on.at.z, m.radius / on.scale];
        out[3 + i * 3] = [on.normal.x, on.normal.y, on.normal.z, m.born];
        out[4 + i * 3] = [m.seed, left, m.heat, m.open];
    }
    out
}

/// Write the changed units' marks into the slots of their parts, and name the slots on the parts.
fn write(
    mut commands: Commands,
    on: Res<HullDamage>,
    mut state: ResMut<DamageState>,
    clock: Option<Res<crate::clock::AnimClock>>,
    mut units: Query<(Entity, &mut HullMarks)>,
    mut gone: RemovedComponents<HullMarks>,
    tags: Query<Option<&MeshTag>, With<HullPart>>,
) {
    let state = &mut *state;
    state.writes.clear();
    let untag = |commands: &mut Commands, part: Entity, slot: u32| {
        if tags.get(part).is_ok_and(|t| t.is_some_and(|t| t.value == slot)) {
            commands.entity(part).try_remove::<MeshTag>();
        }
    };
    for unit in gone.read() {
        for (part, slot) in state.slots.remove(&unit).into_iter().flatten() {
            untag(&mut commands, part, slot);
            state.free.push(slot);
        }
    }
    if !on.0 {
        return;
    }
    state.writes.push((0, vec![[clock.as_deref().map_or(0.0, |c| c.game_time() as f32), 0.0, 0.0, 0.0]]));
    for (unit, mut marks) in &mut units {
        // A part that lost its tag (its unit was out of sight) takes it again.
        let held = state.slots.get(&unit);
        let bare = held.is_some_and(|s| s.iter().any(|(part, _)| matches!(tags.get(*part), Ok(None))));
        if !marks.changed && !bare {
            continue;
        }
        marks.changed = false;
        let mut by_part: HashMap<Entity, Vec<(&Mark, &OnPart)>> = HashMap::new();
        for m in marks.marks.iter().rev() {
            for on in &m.on {
                by_part.entry(on.part).or_default().push((m, on));
            }
        }
        let mut slots = state.slots.remove(&unit).unwrap_or_default();
        slots.retain(|(part, slot)| {
            let keep = by_part.contains_key(part);
            if !keep {
                untag(&mut commands, *part, *slot);
                state.free.push(*slot);
            }
            keep
        });
        let held: HashSet<Entity> = slots.iter().map(|s| s.0).collect();
        for part in by_part.keys().filter(|p| !held.contains(p)) {
            let Some(slot) = state.take_slot() else { break };
            slots.push((*part, slot));
        }
        for (part, slot) in &slots {
            let first = 1 + (*slot as usize - 1) * SLOT_LANES;
            state.writes.push((first as u64, lanes(marks.living, &by_part[part])));
            if matches!(tags.get(*part), Ok(None)) {
                commands.entity(*part).try_insert(MeshTag::new(*slot));
            }
        }
        if !slots.is_empty() {
            state.slots.insert(unit, slots);
        }
    }
}

#[derive(Resource, Default)]
struct Uploads {
    buffer: Handle<ShaderBuffer>,
    writes: Vec<(u64, Vec<[f32; 4]>)>,
}

fn extract(state: Extract<Res<DamageState>>, view: Extract<Res<super::hulls::HullView>>, mut uploads: ResMut<Uploads>) {
    if !state.writes.is_empty() {
        uploads.buffer = view.damage_buffer.clone();
        uploads.writes.extend(state.writes.iter().cloned());
    }
}

/// Write what changed into the buffer, not the whole of it.
fn upload(mut uploads: ResMut<Uploads>, buffers: Res<RenderAssets<GpuShaderBuffer>>, queue: Res<RenderQueue>) {
    let Some(buffer) = buffers.get(&uploads.buffer) else { return };
    for (lane, lanes) in uploads.writes.drain(..) {
        let bytes: Vec<u8> = lanes.iter().flatten().flat_map(|f| f.to_le_bytes()).collect();
        queue.write_buffer(&buffer.buffer, lane * 16, &bytes);
    }
}

#[cfg(test)]
mod look_gpu;
#[cfg(test)]
mod tests;
