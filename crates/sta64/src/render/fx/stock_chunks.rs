//! The Stock look's hull pieces (#1433): when a unit is removed after being destroyed by another, pieces of its own hull
//! fly off, spinning, and are gone after a few seconds ([`Effect::HullPieces`]). The Remaster look's debris (plain spheres,
//! `impacts.rs`) is unchanged, and under Stock it is not drawn for a unit whose explosion resolves (`stock_explosions.rs`).
//!
//! The rules and their grades (read from data: a key's presence; read from the executable, static: what the code does;
//! measured: on the original in a bench session; the notes are kept outside the repository):
//!
//! - **When.** At `SimEvent::Destroyed` that names a killer, on the removal tick, not during the dying phase (read from
//!   the executable, static; measured for the tick). INTERIM: the original's rule is "the player can see the craft and it
//!   is not being decommissioned"; the event names a killer for a destruction by weapons and none for a removal by other
//!   causes, so a removal that is neither (a scripted one, a self-destruct) draws none here: the cause is not stored
//!   (a stored cause is a later slice). "The player can see the craft" is that the unit has a drawn entity.
//! - **Where from.** Each hull part of the unit as drawn: its triangles are cut into patches, each patch one piece (read
//!   from the executable, static: a seed triangle and the triangles within `ST3D_CHUNK_SIZE_FACTOR` times the mesh's
//!   radius of it). INTERIM: the client keeps at most [`HULL_TRIANGLES_MAX`](crate::render::hulls::HULL_TRIANGLES_MAX)
//!   triangles of each part (an even stride, `HullTriangles`), so the pieces are cut from those; the seeds are taken in
//!   mesh order, each triangle in one patch only; the original's choice of seeds is not read. The part's mesh is never
//!   read at run time (#1426): it is the renderer's by then.
//! - **How they fly.** A direction uniform on the sphere, a speed uniform from zero to `ST3D_CHUNK_MAX_VELOCITY`, a spin
//!   about a random axis at a rate uniform up to `ST3D_CHUNK_MAX_ANGULAR_VELOCITY`, a life of
//!   `ST3D_CHUNK_LIFETIME_AVG` plus or minus `ST3D_CHUNK_LIFETIME_DEVIATION` (read from the executable, static; measured:
//!   pieces appear at removal, the fastest moves as the key says, the count falls over seconds; partly). The unit's own
//!   velocity, gravity and drag are ignored (read from the executable, static). No fade (read from the executable,
//!   static). The larger the mesh the slower and the slower the spin ([`LARGE_RADIUS`]; read from the executable,
//!   static; which radius it uses is not checked: the part's, INTERIM).
//! - **Keys.** [`Settings`]: `ST3D_CHUNK_*` of `ART_CFG.h` as parsed with the explosion definitions (`ChunkCfg`, #1279),
//!   the executable's defaults for absent keys (read from the executable, static). `ST3D_CHUNK_DENSITY` and
//!   `ST3D_CHUNK_MAX_LIFETIME` are read but not applied: their rule is not checked.
//! - **Cap.** At most `ST3D_CHUNK_MANAGER_MAX_CHUNKS` pieces live at once. INTERIM: a piece that would pass the cap is not
//!   made (what the original does at the cap is not established).
//! - **Look.** Each piece is drawn with the `StandardMaterial` of the part it was cut from (its texture and team colour),
//!   lit by the scene. INTERIM: the original draws chunks with the hull materials, lit on the CPU; STA64's hull look is not
//!   applied to them (its shader reads more of the mesh than the pieces carry). No smoke from the pieces (INTERIM).
//! - **Profiles.** Armada II as read. INTERIM: the Fleet Operations family and Roots follow the same reading (not read for
//!   them); Armada I has other chunk keys (`ST3D_CHUNK_DENSITY`, `ST3D_CHUNK_MAX_LIFETIME`) and its rules were not checked:
//!   it follows the same reading with the keys it has. STA64's own content is not under the Stock look by default.
//!
//! The meshes of the pieces are made for the renderer alone and carry position, normal and texture coordinates, which is
//! all `StandardMaterial` needs; nothing reads them after they are made.

use bevy::asset::RenderAssetUsages;
use bevy::mesh::PrimitiveTopology;
use bevy::prelude::*;
use sta_content::ChunkCfg;
use sta_sim::{EntityId, SimEvent, TICK_HZ};

use crate::app::GameSet;
use crate::clock::AnimClock;
use crate::render::hulls::{HullPart, HullSource, HullTriangle, HullTriangles};
use crate::render::profile::{Effect, ProfileEffects, RenderProfile};
use crate::sim_link::{ContentRes, SimEntities, SimMsg};

/// Defaults of absent `ART_CFG.h` chunk keys (read from the executable, static; partly measured).
pub const DEFAULT_MAX_CHUNKS: u32 = 3000;
pub const DEFAULT_SIZE_FACTOR: f32 = 0.6;
pub const DEFAULT_LIFETIME_AVERAGE: f32 = 3.0;
pub const DEFAULT_LIFETIME_DEVIATION: f32 = 1.0;
pub const DEFAULT_MAX_ANGULAR_VELOCITY: f32 = 4.0;
pub const DEFAULT_MAX_VELOCITY: f32 = 200.0;
/// Above this radius a mesh's pieces fly slower and spin slower (read from the executable, static; which radius: INTERIM).
pub const LARGE_RADIUS: f32 = 100.0;
/// The share of the radius a large mesh's speed scales with (read from the executable, static).
const LARGE_SPEED_SHARE: f32 = 0.01;

/// The chunk settings in force.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    pub max_chunks: u32,
    pub size_factor: f32,
    pub lifetime_average: f32,
    pub lifetime_deviation: f32,
    pub max_angular_velocity: f32,
    pub max_velocity: f32,
}

impl Settings {
    /// The keys of the content, the executable's defaults for the absent ones.
    pub fn from_cfg(cfg: &ChunkCfg) -> Settings {
        let f = |v: Option<sta_content::Fixed>, d: f32| v.map_or(d, |v| v.to_f32()).max(0.0);
        Settings {
            max_chunks: cfg.max_chunks.unwrap_or(DEFAULT_MAX_CHUNKS),
            size_factor: f(cfg.size_factor, DEFAULT_SIZE_FACTOR),
            lifetime_average: f(cfg.lifetime_average, DEFAULT_LIFETIME_AVERAGE),
            lifetime_deviation: f(cfg.lifetime_deviation, DEFAULT_LIFETIME_DEVIATION),
            max_angular_velocity: f(cfg.max_angular_velocity, DEFAULT_MAX_ANGULAR_VELOCITY),
            max_velocity: f(cfg.max_velocity, DEFAULT_MAX_VELOCITY),
        }
    }
}

/// Whether the Stock pieces are the ones drawn: under the Stock look with a stock implementation registered. Without the
/// profile resources (the windowless tests of other effects) they are not.
pub(super) fn stock_pieces(profile: Option<&RenderProfile>, effects: Option<&ProfileEffects>) -> bool {
    match (profile, effects) {
        (Some(p), Some(e)) => e.implementation(*p, Effect::HullPieces) == RenderProfile::Stock,
        _ => false,
    }
}

fn centroid(t: &HullTriangle) -> Vec3 {
    t.positions.iter().map(|p| Vec3::from(*p)).sum::<Vec3>() / 3.0
}

/// The part's mesh radius about the mean of its triangles' centres, and that mean.
fn bounds(tris: &[HullTriangle]) -> (Vec3, f32) {
    let mean = tris.iter().map(centroid).sum::<Vec3>() / tris.len().max(1) as f32;
    let radius = tris.iter().flat_map(|t| t.positions.iter()).map(|p| (Vec3::from(*p) - mean).length()).fold(0.0, f32::max);
    (mean, radius)
}

/// The patches of a part's triangles: each the triangle indices of one piece. A seed (the first triangle not yet taken, in
/// mesh order) takes every triangle not yet taken whose centre is within `size_factor` times the part's radius of its own;
/// every triangle is in one patch. Also the part's radius.
pub fn cut(tris: &[HullTriangle], size_factor: f32) -> (Vec<Vec<usize>>, f32) {
    let (_, radius) = bounds(tris);
    let reach = size_factor.max(0.0) * radius;
    let centres: Vec<Vec3> = tris.iter().map(centroid).collect();
    let mut taken = vec![false; tris.len()];
    let mut patches = Vec::new();
    #[allow(clippy::needless_range_loop)]
    for seed in 0..tris.len() {
        if taken[seed] {
            continue;
        }
        let mut patch = Vec::new();
        for (i, c) in centres.iter().enumerate() {
            if !taken[i] && (*c - centres[seed]).length() <= reach {
                taken[i] = true;
                patch.push(i);
            }
        }
        // The seed itself is always in (distance zero).
        patches.push(patch);
    }
    (patches, radius)
}

/// One piece: a patch's triangles about its own centre, for the renderer alone, with every attribute `StandardMaterial`
/// reads. Returns the mesh and the centre in the part's space.
pub fn piece_mesh(tris: &[HullTriangle], patch: &[usize]) -> (Mesh, Vec3) {
    let centre = patch.iter().map(|&i| centroid(&tris[i])).sum::<Vec3>() / patch.len().max(1) as f32;
    let (mut positions, mut normals, mut uvs) = (Vec::new(), Vec::new(), Vec::new());
    for &i in patch {
        let t = &tris[i];
        for k in 0..3 {
            positions.push((Vec3::from(t.positions[k]) - centre).to_array());
            normals.push(t.normals[k]);
            uvs.push(t.uvs[k]);
        }
    }
    let mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    (mesh, centre)
}

/// One piece in flight. Its place at age `t` seconds is `origin + velocity * t`, turned about `axis` by `spin * t`.
#[derive(Component, Debug, Clone)]
pub struct HullPiece {
    pub unit: EntityId,
    /// Game time in ticks.
    pub born: f64,
    /// Seconds.
    pub life: f32,
    pub origin: Vec3,
    pub velocity: Vec3,
    pub rotation: Quat,
    pub axis: Vec3,
    /// Radians per second.
    pub spin: f32,
}

fn secs_since(clock: &AnimClock, born: f64) -> f32 {
    ((clock.now() * TICK_HZ as f64 - born) / TICK_HZ as f64) as f32
}

/// The motion of piece `index` of a unit's removal: from the hash the effects share, one stream per piece.
fn motion(unit: EntityId, tick: u64, index: usize, settings: &Settings, part_radius: f32, patch_radius: f32) -> (Vec3, Vec3, f32, f32) {
    let r = |salt: u8| super::impacts::rand(unit, tick.wrapping_add((index / 256) as u64), (index % 256) as u8, salt);
    let dir = |a: u8, b: u8| {
        let (y, phi) = (r(a) * 2.0 - 1.0, r(b) * std::f32::consts::TAU);
        let s = (1.0 - y * y).max(0.0).sqrt();
        Vec3::new(s * phi.cos(), y, s * phi.sin())
    };
    let mut speed = r(3) * settings.max_velocity;
    if part_radius > LARGE_RADIUS {
        speed *= (LARGE_SPEED_SHARE * part_radius).sqrt();
    }
    let mut spin = (r(4) * 2.0 - 1.0) * settings.max_angular_velocity;
    if patch_radius > LARGE_RADIUS {
        spin *= LARGE_RADIUS / patch_radius;
    }
    let life = (settings.lifetime_average + (r(5) * 2.0 - 1.0) * settings.lifetime_deviation).max(0.0);
    (dir(1, 2) * speed, dir(6, 7), spin, life)
}

/// The pieces of each destroyed unit that names a killer: cut from its drawn hull parts.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn spawn_pieces(
    mut cmds: Commands,
    mut msgs: MessageReader<SimMsg>,
    clock: Res<AnimClock>,
    profile: Option<Res<RenderProfile>>,
    effects: Option<Res<ProfileEffects>>,
    content: Option<Res<ContentRes>>,
    ents: Option<Res<SimEntities>>,
    children: Query<&Children>,
    parts: Query<(&HullTriangles, &GlobalTransform, Option<&HullSource>, Option<&MeshMaterial3d<StandardMaterial>>), With<HullPart>>,
    live: Query<(), With<HullPiece>>,
    meshes: Option<ResMut<Assets<Mesh>>>,
) {
    let stock = stock_pieces(profile.as_deref(), effects.as_deref());
    let (Some(mut meshes), Some(content), Some(ents)) = (meshes, content, ents) else {
        msgs.clear();
        return;
    };
    let settings = Settings::from_cfg(content.0.explosions().chunks());
    let tick = (clock.now() * TICK_HZ as f64).max(0.0) as u64;
    let mut made = live.iter().count();
    for SimMsg(ev) in msgs.read() {
        // A removal that names no killer (a decommission, a scripted removal) draws none.
        let SimEvent::Destroyed { id, by: Some(_) } = ev else { continue };
        if !stock {
            continue;
        }
        // A unit without a drawn entity is one the player cannot see.
        let Some(&root) = ents.0.get(id) else { continue };
        let mut index = 0;
        for e in children.iter_descendants(root) {
            let Ok((tris, at, source, standard)) = parts.get(e) else { continue };
            let Some(material) = source.map(|s| s.source.clone()).or_else(|| standard.map(|m| m.0.clone())) else { continue };
            let (scale, rotation, _) = at.to_scale_rotation_translation();
            let (patches, radius) = cut(&tris.0, settings.size_factor);
            let part_radius = radius * scale.max_element();
            for patch in patches {
                if made >= settings.max_chunks as usize {
                    break;
                }
                let (mesh, centre) = piece_mesh(&tris.0, &patch);
                let patch_radius = patch.iter().flat_map(|&i| tris.0[i].positions.iter()).map(|p| (Vec3::from(*p) - centre).length()).fold(0.0, f32::max) * scale.max_element();
                let (velocity, axis, spin, life) = motion(*id, tick, index, &settings, part_radius, patch_radius);
                cmds.spawn((
                    HullPiece { unit: *id, born: clock.now() * TICK_HZ as f64, life, origin: at.transform_point(centre), velocity, rotation, axis, spin },
                    Mesh3d(meshes.add(mesh)),
                    MeshMaterial3d(material.clone()),
                    Transform { translation: at.transform_point(centre), rotation, scale },
                    Visibility::default(),
                ));
                index += 1;
                made += 1;
            }
        }
    }
}

/// Fly each piece and end it at its life.
fn update_pieces(mut cmds: Commands, clock: Res<AnimClock>, mut q: Query<(Entity, &HullPiece, &mut Transform)>) {
    for (e, p, mut tf) in &mut q {
        let t = secs_since(&clock, p.born).max(0.0);
        if t >= p.life {
            cmds.entity(e).try_despawn();
            continue;
        }
        tf.translation = p.origin + p.velocity * t;
        tf.rotation = Quat::from_axis_angle(p.axis.normalize_or(Vec3::Y), p.spin * t) * p.rotation;
    }
}

/// Registers the stock hull pieces and runs them.
pub struct StockHullPiecesPlugin;

impl Plugin for StockHullPiecesPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ProfileEffects>();
        app.world_mut().resource_mut::<ProfileEffects>().register_stock(Effect::HullPieces);
        // Before the unit sync: the frame a unit leaves the view its drawn entity is still there to cut from.
        app.add_systems(Update, (spawn_pieces.before(crate::render::units::sync_units), update_pieces.after(spawn_pieces)).in_set(GameSet::Interpolate));
    }
}

#[cfg(test)]
#[path = "stock_chunks_tests.rs"]
mod tests;
