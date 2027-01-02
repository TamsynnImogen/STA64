//! The Stock look's explosion of a destroyed unit or building (#1153): the sprite-cluster fireball of the
//! unit's `fireball` definition and the shockwave ring it names. The Remaster look (`RenderProfile::Refit`)
//! draws the fireball, ring, sparks and debris of `impacts.rs`, unchanged; under Stock those are not drawn
//! for a unit whose definition resolves ([`Effect::Explosions`]).
//!
//! The definitions come from content (`ContentDb::explosion_of`, #1279); the rules and their grades (read
//! from data: a key's presence; read from the executable, static: what the code does; measured: on the
//! original in a bench session):
//!
//! - **When.** At `SimEvent::Destroyed`, where the unit was last seen (the sim removes it in the same tick;
//!   the original's dying phase waits for #1100: INTERIM, the explosion starts at removal, which is when the
//!   original's fireball starts: read from the executable, static; measured). A unit and a building share the
//!   rule (read from the executable, static). Which definition: the unit's `fireball` (the `selfDestruct`
//!   explosion for a self-destruct, below); a craft whose definitions never set it takes the engine's default
//!   (content, #1783; read from the executable, static). A unit whose definition does not resolve keeps today's effect.
//! - **Self-destruct.** A unit that removed itself (the event names the unit as its own killer) while the previous view
//!   had its self-destruct counting down explodes with its `selfDestruct` definition, sized by the self-destruct's own
//!   radius (the launcher's `radius`), not the unit's: the shockwave's minimum, and the ring, which ends at that radius
//!   times `radiusFactor` (read from the executable, static; measured: the ring starts at the hull's removal, grows
//!   linearly, is added, fades out). Without a `selfDestruct` definition that resolves it is the `fireball` as above
//!   (the loader applies the legacy weapon default first). The sprites keep their fixed size (measured).
//! - **Fireball.** The model `dbName` names is a cluster of sprite nodes at fixed offsets, each a camera-facing
//!   additive sprite with its own flipbook, played once and then hidden (read from the executable, static;
//!   measured: once, then hidden; the mechanism, a sprite animation played without looping, is INTERIM). Its
//!   size does not depend on the unit (measured). It lives `length` seconds, else the engine's default, and sprites
//!   still playing then are cut (read from the executable, static). Without `dbName` it is the engine's default
//!   model (read from the executable, static). It
//!   turns a fixed angle per rendered frame about a random axis, so the turn depends on the frame rate
//!   (read from the executable, static; measured as movement). A sprite node plays its node animation once from
//!   the explosion's creation and holds the last key (read from the executable, static; [`node_look`]): a colour
//!   value multiplies the node's colour, black draws nothing, a draw value of false hides the node. No light, no camera shake (read from the executable, static), except
//!   a Fleet Operations rumble explosion's (`stock_rumble.rs`). The cluster is built in the
//!   unit's frame, so its nodes' offsets turn with the unit (read from the executable, static): here from the
//!   last seen heading (INTERIM: the view has no pitch or roll). A sprite with neither a flipbook nor a node
//!   animation stays for the fireball's whole life (INTERIM: STA64's choice, not in the evidence).
//! - **An explosion that is a shockwave itself** (Armada II family: a `selfDestruct` or a `fireball` that names a
//!   shockwave ODF) is that ring from the start, with no fireball, delay or minimum (read from the executables,
//!   static). A freighter that explodes with latinum aboard and a mine array go with their `selfDestruct` definition
//!   too, sized by the load and by `destructRadius` ([`self_explosion_radius`]; read from the executable, static).
//! - **Shockwave.** Made once when the fireball's age passes `shockwaveDelay` and the unit's radius is above
//!   `shockwaveMinimum`, if the definition names a shockwave (read from the executable, static; measured for
//!   the delay). Absent delay or minimum: zero (read from the executable, static). Its ring lies in the
//!   world plane at the unit's place: `rays` rays, each three bands between one and two ring radii, one flat
//!   and two crossed above and below the plane; `u` mirrored from ray to ray, `v` from inner to outer edge
//!   (read from the executable, static; measured). The inner edge grows by `rate` per second and the outer
//!   edge by twice that (read from the executable, static; measured). It ends where the outer edge passes
//!   the unit's radius times `radiusFactor`, fading linearly to nothing from `fadeFactor` of that distance
//!   (read from the executable, static). INTERIM at its end: a measurement found the ring still clearly lit
//!   when it is removed, so either the fade or the radius used differs from this reading (not resolved). It is
//!   the texture `texture` names times `color` times the gain of the game ([`ring_gain`]), added: the ring has the
//!   shield-hit cap's unlit material, so scene light does not touch it and it takes the cap's gain (read from the
//!   executable, static; its own frames measured above one in Armada II). Armada I and STA64's own content keep
//!   the stored colour. The ring is not drawn before it has reached a small minimum age (read from the executable,
//!   static; INTERIM: not applied). A key the shockwave ODF leaves out takes the engine's default (read from the
//!   executable, static: `ShockwaveDef`'s accessors). The radius used is [`death_radius`]; the measurements differ
//!   from the model's own.
//! - **Not drawn.** Death sparks and the hull drawn through the dying phase (they wait for #1100; the hull pieces of
//!   an explosion the local player sees are `stock_chunks.rs`), the hull-hit node particle, the explosion's sound and its
//!   cinematic shot. A weapon impact's hull spark stays Refit's in both looks (INTERIM, `impacts.rs`): the
//!   original's is a node particle whose sprite choice is left for a decision on naming it.

use std::collections::HashMap;
use std::sync::Arc;

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use sta_assets::a2fmt::spr::SpriteTable;
use sta_content::{ContentDb, ContentKey, ExplosionDef, RingShape, ShockwaveDef};
use sta_sim::{EntityId, Removal, TICK_HZ};

use super::stock_shots::{ShotParams, StockShotMaterial};
use crate::app::GameSet;
use crate::shared::match_markers::MatchEntity;
use crate::clock::AnimClock;
use crate::render::profile::{Effect, ProfileEffects, RenderProfile};
use crate::render::sprites::{Billboard, SpriteTables};

/// STA64's turn of the fireball per rendered frame, radians (read from the executable, static).
pub const SPIN_PER_FRAME: f32 = 0.01;
/// The ring's height above and below its plane for the two crossed bands (read from the executable, static).
pub const CROSSED_HEIGHT: f32 = 2.0;
/// The gain on the ring's colour in the Armada II family: the shield-hit cap's (`stock_shield_hits::GAIN`, measured on
/// Armada II's frames). The ring is built with the cap's unlit material (black ambient and specular, diffuse =
/// `color`), so scene light does not touch it and it takes the same gain (read from the executable, static; the ring's
/// own frames measured above one, the factor not separated).
pub const RING_GAIN: f32 = super::stock_shield_hits::GAIN;

/// The gain on a ring's colour under `profile`.
pub fn ring_gain(profile: sta_content::Profile) -> f32 {
    use sta_content::Profile;
    match profile {
        // Measured above one on Armada II's frames; the Fleet Operations and Roots engines keep the stock explosion
        // routines (read from the executables, static).
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => RING_GAIN,
        // Not measured there, and its shield hit is not either: the stored colour stays.
        Profile::Sta1Classic => 1.0,
        // Ours: the stored colour.
        Profile::Native => 1.0,
    }
}

/// The radius of the self-destruct that removed unit `id` (of definition `def`) when the removal names `by` as its
/// killer: the launcher's `radius`, when `by` is the unit itself and `view` (the one before the removal) has the unit's
/// self-destruct counting down.
pub fn self_destruct_radius(db: &ContentDb, view: &sta_sim::WorldView, def: &sta_content::UnitDef, id: EntityId, by: Option<EntityId>) -> Option<f32> {
    if by != Some(id) {
        return None;
    }
    view.a1_specials.active.iter().filter(|(unit, _)| *unit == id).find_map(|(_, slot)| {
        let (_, _, weapon) = sta_sim::specials::specials_indexed_in_view(db, def, view, id).nth(usize::from(*slot))?;
        match weapon.a2_special?.effect {
            sta_content::A2Effect::SelfDestruct(radius) => Some(radius.to_f32()),
            _ => None,
        }
    })
}

/// The radius of the `selfDestruct` explosion unit `id` (of definition `def`) went with, or none when it went with its
/// `fireball` (Armada II family where not said; read from the executable, static): a mine array's own radius, that of a
/// latinum load, `explosionUnitsPerLatinum` times what `view` (the one before the removal) has aboard, or a
/// self-destruct's ([`self_destruct_radius`]).
pub fn self_explosion_radius(db: &ContentDb, view: &sta_sim::WorldView, def: &sta_content::UnitDef, id: EntityId, by: Option<EntityId>, cause: Removal) -> Option<f32> {
    match cause {
        Removal::Detonated { radius, .. } => Some(radius.to_f32()),
        Removal::Exploded => {
            let load = view.mission_cargo.hold(id).filter(|hold| hold.resource.map(usize::from) == Some(sta_content::resources::LATINUM));
            let latinum = def.latinum_freighter.zip(load).map(|(rule, load)| (load.amount * rule.explosion_units).to_f32());
            latinum.filter(|radius| *radius > 0.0).or_else(|| self_destruct_radius(db, view, def, id, by))
        }
        _ => self_destruct_radius(db, view, def, id, by),
    }
}

/// Whether the Stock explosion is the one drawn: under the Stock look with a stock implementation registered.
/// Without the profile resources (the windowless tests of other effects) it is not.
pub(super) fn stock_explosions(profile: Option<&RenderProfile>, effects: Option<&ProfileEffects>) -> bool {
    match (profile, effects) {
        (Some(p), Some(e)) => e.implementation(*p, Effect::Explosions) == RenderProfile::Stock,
        _ => false,
    }
}

// ---------------------------------------------------------------------------------------------
// Rules
// ---------------------------------------------------------------------------------------------

/// What a destroyed unit asks for: its definitions, where and how big, and when (game time in ticks).
#[derive(Debug, Clone, PartialEq)]
pub struct ExplosionRequest {
    pub unit: EntityId,
    pub at: Vec3,
    /// The unit's last seen heading, render space.
    pub heading: Vec3,
    pub radius: f32,
    pub born: f64,
    pub explosion: ExplosionDef,
    pub wave: Option<ShockwaveDef>,
    /// A Fleet Operations impact rumble explosion keeps to the unit it struck ([`Follow`]); every other explosion
    /// stays where it was built.
    pub follow: Option<Follow>,
}

/// Where an attached explosion stays on the unit it struck: the Fleet Operations hooks attach their impact
/// explosions of class `rumbleexplode` and move them with the unit each update while it exists, at its root with
/// `rootNode`, else at the struck point in the unit's frame (read from the hooks, static). The explosion's own turn
/// is kept (INTERIM: whether it also takes the unit's turn is not established).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Follow {
    pub unit: EntityId,
    /// The offset from the unit's root in its frame (zero at the root).
    pub local: Vec3,
}

/// The place of a followed explosion in the unit's `frame` now.
pub fn followed_at(follow: &Follow, frame: &Transform) -> Vec3 {
    frame.translation + frame.rotation * follow.local
}

/// The request for a unit of definition `def` destroyed at `at` facing `heading`, or none when its `fireball`
/// does not resolve.
#[allow(clippy::too_many_arguments)]
pub fn request(db: &ContentDb, def: ContentKey, unit: EntityId, at: Vec3, heading: Vec3, radius: f32, born: f64) -> Option<ExplosionRequest> {
    with_definition(db, db.explosion_of(db.unit(def)?)?, unit, at, heading, radius, born)
}

/// The radius a unit's death explosion and its ring are sized by. Armada II family: its class radius (read from the
/// executables, static). `drawn`, the size it was drawn at, for Armada I, STA64's own content and a class without a size.
pub fn death_radius(db: &ContentDb, def: ContentKey, drawn: f32) -> f32 {
    use sta_content::Profile;
    match db.profile() {
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => {
            db.unit(def).map(|d| d.class_radius().to_f32()).filter(|r| *r > 0.0).unwrap_or(drawn)
        }
        Profile::Native | Profile::Sta1Classic => drawn,
    }
}

/// The request for a unit of definition `def` that self-destructed with radius `radius` (`self_destruct_radius`): its
/// `selfDestruct` definition, else its `fireball` as [`request`] with that radius.
#[allow(clippy::too_many_arguments)]
pub fn self_destruct_request(db: &ContentDb, def: ContentKey, unit: EntityId, at: Vec3, heading: Vec3, radius: f32, born: f64) -> Option<ExplosionRequest> {
    match db.self_destruct_explosion_of(db.unit(def)?) {
        Some(explosion) => with_definition(db, explosion, unit, at, heading, radius, born),
        None => request(db, def, unit, at, heading, radius, born),
    }
}

pub(super) fn with_definition(db: &ContentDb, explosion: &ExplosionDef, unit: EntityId, at: Vec3, heading: Vec3, radius: f32, born: f64) -> Option<ExplosionRequest> {
    let explosion = explosion.clone();
    let wave = db.explosions().ring_of(&explosion).cloned();
    Some(ExplosionRequest { unit, at, heading, radius, born, explosion, wave, follow: None })
}

/// How long the fireball lives, seconds: `length`, else the engine's default (`ExplosionDef::life`; read from the
/// executable, static). Sprites still playing then are cut with it.
pub fn fireball_life(def: &ExplosionDef) -> f32 {
    def.life().to_f32()
}

/// Whether the shockwave is due: the definition names one, the fireball is older than `shockwaveDelay` and the
/// unit's radius is above `shockwaveMinimum` (absent keys: zero, the engine's default; read from the executable, static).
pub fn shockwave_due(def: &ExplosionDef, has_wave: bool, age: f32, radius: f32) -> bool {
    has_wave && age > def.delay().to_f32() && radius > def.minimum().to_f32()
}

/// The ring `t` seconds after it was made: the scale of its mesh in the plane and the factor on its colour, or none
/// once it has ended. An absent `rate`, `radiusFactor` or `fadeFactor` takes the engine's default (read from the
/// executable, static). Every shape grows the same: its current radius is twice `rate` times `t`, and it ends when
/// that passes `radius` times `radiusFactor`, fading linearly to nothing from `fadeFactor` of that distance. The
/// plain ring and the arc scale their unit mesh by `rate * t`; the omega ring's mesh holds `rate` itself and is
/// scaled by `t`, and its fade is a third of the plain one, so its colour steps down to a third when the fade
/// starts (read from the executable, static).
pub fn ring_state(wave: &ShockwaveDef, radius: f32, t: f32) -> Option<(f32, f32)> {
    let (rate, factor, fade) = (wave.growth().to_f32(), wave.end_factor().to_f32(), wave.fade_from().to_f32());
    let outer = 2.0 * rate * t;
    let max = radius * factor;
    if outer > max {
        return None;
    }
    let omega = wave.shape() == RingShape::Omega;
    let k = if outer > fade * max { (max - outer) / ((1.0 - fade) * max * if omega { 3.0 } else { 1.0 }) } else { 1.0 };
    Some((if omega { t } else { rate * t }, k.clamp(0.0, 1.0)))
}

/// A sprite's texture rectangle `age` seconds into a flipbook that plays once, and the age it ends at; none after
/// it ended. A sprite with no flipbook shows its rectangle for as long as the explosion lives (INTERIM: STA64's
/// choice, not in the evidence); [`node_look`] ends a node that has a node animation.
pub fn once_uv(table: &SpriteTable, sprite: &sta_assets::a2fmt::spr::Sprite, age: f32) -> Option<[f32; 4]> {
    let end = flipbook_end(table, sprite);
    if end.is_some_and(|e| age >= e) {
        return None;
    }
    // The sprite's rectangle as `sta_assets::spr_anim::sprite_uv` takes it, then the offsets of its flipbook played
    // once (the shared evaluator with the play flags that do not loop).
    let r = sprite.uv_rect().unwrap_or_else(|| {
        let rw = sprite.reference[0].unwrap_or(256.0).max(1.0);
        let rh = sprite.reference[1].unwrap_or(rw).max(1.0);
        [sprite.rect[0] / rw, sprite.rect[1] / rh, sprite.rect[2] / rw, sprite.rect[3] / rh]
    });
    let mut off = [0.0f32; 2];
    for id in &sprite.anims {
        if let Some(a) = table.animation(id) {
            let o = sta_assets::spr_anim::offset_of(sta_assets::spr_anim::value(a, age, 0));
            off = [off[0] + o[0], off[1] + o[1]];
        }
    }
    Some([r[0] + off[0], r[1] + off[1], r[2], r[3]])
}

/// A sprite node's colour factor `age` seconds after the explosion was made, or none while the node is not drawn.
/// The node's `@animation` plays once from the creation and holds its last key (read from the executable, static;
/// played without the loop flag): a colour value multiplies the node's colour (as `render/sprites.rs` does for a hull's sprite
/// nodes), a draw value of false hides it, and a colour that is black draws nothing (additive). A node without an
/// animation keeps its own colour.
pub fn node_look(table: &SpriteTable, animation: Option<&str>, colour: Vec3, age: f32) -> Option<Vec3> {
    use sta_assets::spr_anim::{value, Value};
    let anim = animation.and_then(|id| table.animation(id));
    let tint = match anim.and_then(|a| value(a, age, 0)) {
        Some(Value::Draw(false)) => return None,
        Some(Value::Colour(c)) => colour * Vec3::from(c),
        _ => colour,
    };
    (anim.is_none() || tint != Vec3::ZERO).then_some(tint)
}

/// The age a sprite's flipbook ends at: the longest of its animations; none for a sprite without any.
pub fn flipbook_end(table: &SpriteTable, sprite: &sta_assets::a2fmt::spr::Sprite) -> Option<f32> {
    sprite.anims.iter().filter_map(|id| table.animation(id)).map(|a| a.length).fold(None, |m: Option<f32>, l| Some(m.map_or(l, |m| m.max(l))))
}

/// The ring's unit mesh: `rays` rays about the vertical axis, each three bands between radius one and two (one
/// flat, two crossed at [`CROSSED_HEIGHT`] above and below the plane); `u` is the ray's parity, `v` runs from the inner
/// to the outer edge. Scaled by `rate * t` in the plane it is the ring of the rules above.
pub fn ring_mesh(rays: u32) -> Mesh {
    let n = rays.max(1);
    ray_mesh(&(0..n).map(|i| std::f32::consts::TAU * i as f32 / n as f32).collect::<Vec<_>>())
}

/// A shockwave arc's unit mesh (class `shockwavecannon`): the plain ring's bands at the arc's ray angles (degrees
/// about local +Z, which the arc's transform turns to its direction; [`ShockwaveDef::arc_ray_degrees`]: the Armada II
/// family's ray table, read from the executables, static). As in the plain ring, the last ray joins the first (read
/// from the executable, static).
pub fn arc_mesh(degrees: &[f32]) -> Mesh {
    ray_mesh(&degrees.iter().map(|d| d.to_radians()).collect::<Vec<_>>())
}

/// The plain ring's bands at the given ray angles (radians about the vertical axis, 0 along local +Z), each ray
/// joined to the next and the last to the first.
fn ray_mesh(angles: &[f32]) -> Mesh {
    let n = angles.len() as u32;
    let heights = [(0.0, 0.0), (CROSSED_HEIGHT, -CROSSED_HEIGHT), (-CROSSED_HEIGHT, CROSSED_HEIGHT)];
    let mut positions = Vec::new();
    let mut uvs = Vec::new();
    for (i, a) in angles.iter().enumerate() {
        let (s, c) = a.sin_cos();
        for (inner, outer) in heights {
            for (m, y, v) in [(1.0, inner, 0.0), (2.0, outer, 1.0)] {
                positions.push([s * m, y, c * m]);
                uvs.push([(i & 1) as f32, v]);
            }
        }
    }
    let mut indices = Vec::new();
    for i in 0..n {
        let j = (i + 1) % n;
        for b in 0..3 {
            let (a_in, a_out) = (i * 6 + b * 2, i * 6 + b * 2 + 1);
            let (b_in, b_out) = (j * 6 + b * 2, j * 6 + b * 2 + 1);
            indices.extend([a_in, a_out, b_out, a_in, b_out, b_in]);
        }
    }
    shape_mesh(positions, uvs, indices)
}

/// The omega ring's mesh (class `omegaexplode`), scaled by `t` in the plane: four concentric rings `k` of `rays`
/// rays, each ray's base vertex in the plane at `0.1 (k + 1) rate`, joined to two outer vertices at
/// `topEdgeModifier` times that radius and `waveHeight` above and below the plane, so each ring is a band up and a band
/// down; `u` is the ray's parity, `v` is one at the base and zero at the outer edge (read from the executable, static).
pub fn omega_mesh(rays: u32, rate: f32, top_edge: f32, height: f32) -> Mesh {
    let n = rays.max(1);
    let mut positions = Vec::new();
    let mut uvs = Vec::new();
    for k in 0..4 {
        let r = 0.1 * (k + 1) as f32 * rate;
        for i in 0..n {
            let (s, c) = (std::f32::consts::TAU * i as f32 / n as f32).sin_cos();
            let u = (i & 1) as f32;
            positions.push([s * r, 0.0, c * r]);
            positions.push([s * r * top_edge, height, c * r * top_edge]);
            positions.push([s * r * top_edge, -height, c * r * top_edge]);
            uvs.extend([[u, 1.0], [u, 0.0], [u, 0.0]]);
        }
    }
    let mut indices = Vec::new();
    for k in 0..4 {
        for i in 0..n {
            let (a, b) = ((k * n + i) * 3, (k * n + (i + 1) % n) * 3);
            indices.extend([a, a + 1, b + 1, a, b + 1, b, a, b, b + 2, a, b + 2, a + 2]);
        }
    }
    shape_mesh(positions, uvs, indices)
}

/// The mesh of a shockwave of `wave`'s shape.
pub fn wave_mesh(wave: &ShockwaveDef) -> Mesh {
    let rays = wave.ray_count();
    match wave.shape() {
        RingShape::Ring => ring_mesh(rays),
        RingShape::Arc => arc_mesh(&wave.arc_ray_degrees()),
        RingShape::Omega => omega_mesh(rays, wave.growth().to_f32(), wave.top_edge_factor().to_f32(), wave.height().to_f32()),
    }
}

fn shape_mesh(positions: Vec<[f32; 3]>, uvs: Vec<[f32; 2]>, indices: Vec<u32>) -> Mesh {
    let n_vertices = positions.len();
    let normals = vec![[0.0, 1.0, 0.0]; n_vertices];
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
        // The material's fragment stage reads a vertex colour; white leaves the texture and the ring's tint as they were.
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, vec![[1.0f32; 4]; n_vertices])
        .with_inserted_indices(Indices::U32(indices))
}

/// The sprite quad of a fireball cluster: the unit quad with a white vertex colour, which the material's fragment stage
/// reads (a mesh without it makes the pipeline fail validation: #1418).
pub fn cluster_quad() -> Mesh {
    crate::render::sprites::unit_quad().with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, vec![[1.0f32; 4]; 4])
}

/// The quads of a cluster's sprite nodes: a flat node's, and a billboard's, whose vertices say that it faces the camera
/// (`sprites::facing`: each view turns it to itself).
#[derive(Clone)]
pub struct ClusterQuads {
    flat: Handle<Mesh>,
    board: Handle<Mesh>,
}

impl ClusterQuads {
    pub fn new(meshes: &mut Assets<Mesh>) -> Self {
        Self { flat: meshes.add(cluster_quad()), board: meshes.add(crate::render::sprites::facing::board(cluster_quad())) }
    }

    /// One mesh for both kinds (tests that draw nothing).
    #[cfg(test)]
    pub(super) fn both(quad: Handle<Mesh>) -> Self {
        Self { flat: quad.clone(), board: quad }
    }
}

// ---------------------------------------------------------------------------------------------
// Entities
// ---------------------------------------------------------------------------------------------

/// The requests of this frame, from `impacts.rs`.
#[derive(Resource, Default, Debug)]
pub struct ExplosionQueue(pub Vec<ExplosionRequest>);

/// A beam's Fleet Operations hull explosion was built this frame (`stock_shots.rs`), for its sound.
#[derive(Message, Debug, Clone, Copy, PartialEq)]
pub struct BeamImpactBuilt {
    pub target: EntityId,
    pub weapon: ContentKey,
    /// Where the explosion was built, in map space (the renderer mirrors Z), so its sound plays there.
    pub at: sta_sim::Vec3,
}

/// One fireball. Tests key on `(unit, born)`, never on the Bevy `Entity`.
#[derive(Component, Debug, Clone)]
pub struct StockExplosion {
    pub unit: EntityId,
    /// Game time in ticks.
    pub born: f64,
    pub radius: f32,
    pub explosion: ExplosionDef,
    pub wave: Option<ShockwaveDef>,
    pub ring_made: bool,
    /// The turn per frame's axis.
    axis: Vec3,
    pub visuals: bool,
    pub follow: Option<Follow>,
}

/// One ring.
#[derive(Component, Debug, Clone)]
pub struct StockRing {
    /// The unit whose explosion made it; read by the tests.
    pub unit: EntityId,
    pub born: f64,
    pub radius: f32,
    pub wave: ShockwaveDef,
    pub visuals: bool,
}

/// A sprite node of the cluster and the rectangle it shows.
#[derive(Component, Debug, Clone)]
pub struct ExplosionSprite {
    pub sprite: String,
    /// The node's colour and its `@animation`, which plays once from the explosion's creation ([`node_look`]).
    pub colour: Vec3,
    pub animation: Option<String>,
}

/// A cluster node: sprite, offset from the cluster's centre, size, colour, camera-facing.
#[derive(Debug, Clone)]
pub(super) struct ClusterNode {
    sprite: String,
    offset: Vec3,
    size: Vec2,
    colour: Vec3,
    /// The node's `@animation` id (`SpriteNodeDef.animation`).
    animation: Option<String>,
    billboard: bool,
    texture: Option<Handle<Image>>,
}

/// What is loaded: cluster models by `dbName`, textures by name, ring meshes by shockwave name (each shape's mesh
/// depends on the wave's own keys).
#[derive(Resource, Default)]
pub struct ExplosionAssets {
    clusters: HashMap<String, Option<Arc<Vec<ClusterNode>>>>,
    textures: HashMap<String, Option<Handle<Image>>>,
    rings: HashMap<String, Handle<Mesh>>,
    quad: Option<ClusterQuads>,
}

#[cfg(test)]
impl ExplosionAssets {
    /// The assets of authored content, for a scene without mounted files: the cluster of `model` is one sprite node
    /// (`sprite`, drawn with `texture`), and the shockwave texture `ring_texture` is `texture` too.
    pub(crate) fn authored(model: &str, sprite: &str, ring_texture: &str, texture: Handle<Image>) -> Self {
        let node = ClusterNode { sprite: sprite.into(), offset: Vec3::ZERO, size: Vec2::splat(8.0), colour: Vec3::ONE, animation: None, billboard: true, texture: Some(texture.clone()) };
        let mut assets = Self::default();
        assets.clusters.insert(model.to_ascii_lowercase(), Some(Arc::new(vec![node])));
        assets.textures.insert(ring_texture.to_ascii_lowercase(), Some(texture));
        assets
    }
}

fn secs_since(clock: &AnimClock, born: f64) -> f32 {
    ((clock.now() * TICK_HZ as f64 - born) / TICK_HZ as f64) as f32
}

fn spawn_explosions(mut cmds: Commands, mut queue: ResMut<ExplosionQueue>) {
    for r in queue.0.drain(..) {
        let a = |salt| super::impacts::rand(r.unit, r.born as u64, 0, salt) * 2.0 - 1.0;
        let axis = Vec3::new(a(60), a(61), a(62)).try_normalize().unwrap_or(Vec3::Y);
        // Built in the unit's frame: the last seen heading (INTERIM: no pitch or roll in the view).
        let frame = Transform::IDENTITY.looking_to(r.heading, Vec3::Y).rotation;
        // A Fleet Operations rumble explosion also shakes the camera, for its own duration (`stock_rumble.rs`).
        let seed = u64::from(r.unit.0).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ r.born.to_bits().rotate_left(17);
        super::stock_rumble::spawn_rumble(&mut cmds, r.explosion.rumble.as_ref(), r.at, r.born, seed);
        // An explosion that is a shockwave itself is its ring from the start and has no fireball.
        if r.explosion.is_ring() && let Some(wave) = r.wave.clone().filter(|wave| wave.name == r.explosion.name) {
            cmds.spawn((StockRing { unit: r.unit, born: r.born, radius: r.radius, wave, visuals: false }, MatchEntity, Transform::from_translation(r.at), Visibility::default()));
            continue;
        }
        cmds.spawn((
            StockExplosion { unit: r.unit, born: r.born, radius: r.radius, explosion: r.explosion, wave: r.wave, ring_made: false, axis, visuals: false, follow: r.follow },
            MatchEntity,
            Transform::from_translation(r.at).with_rotation(frame),
            Visibility::default(),
        ));
    }
}

/// Make each fireball's ring when due, turn it and end it at its life. The shockwave is checked before the end of
/// life in the same update (read from the executable, static), so a long frame does not skip a ring whose delay is
/// close to the length.
fn update_explosions(
    mut cmds: Commands,
    clock: Res<AnimClock>,
    link: Option<Res<crate::sim_link::SimLink>>,
    offsets: Option<Res<crate::render::mining::VisualOffsets>>,
    mut q: Query<(Entity, &mut StockExplosion, &mut Transform)>,
) {
    for (e, mut x, mut tf) in &mut q {
        if let (Some(follow), Some(link)) = (x.follow, link.as_deref())
            && let Some(frame) = super::stock_flares::unit_frame(link, follow.unit, clock.alpha(), super::weapons::shifted(&offsets, follow.unit))
        {
            tf.translation = followed_at(&follow, &frame);
        }
        let age = secs_since(&clock, x.born);
        if !x.ring_made && shockwave_due(&x.explosion, x.wave.is_some(), age, x.radius) {
            x.ring_made = true;
            if let Some(wave) = x.wave.clone() {
                cmds.spawn((StockRing { unit: x.unit, born: clock.now() * TICK_HZ as f64, radius: x.radius, wave, visuals: false }, MatchEntity, Transform::from_translation(tf.translation), Visibility::default()));
            }
        }
        if age >= fireball_life(&x.explosion) {
            cmds.entity(e).try_despawn();
            continue;
        }
        tf.rotation = Quat::from_axis_angle(x.axis, SPIN_PER_FRAME) * tf.rotation;
    }
}

/// Place each ring and end it where the rules end it.
pub(super) fn update_rings(
    mut cmds: Commands, clock: Res<AnimClock>, content: Option<Res<crate::sim_link::ContentRes>>,
    mut rings: Query<(Entity, &StockRing, &mut Transform, Option<&MeshMaterial3d<StockShotMaterial>>)>, mut mats: Option<ResMut<Assets<StockShotMaterial>>>,
) {
    // Without content there is no game to ask: the stored colour.
    let gain = content.as_ref().map_or(1.0, |content| ring_gain(content.0.profile()));
    for (e, ring, mut tf, material) in &mut rings {
        let t = secs_since(&clock, ring.born).max(0.0);
        let Some((scale, k)) = ring_state(&ring.wave, ring.radius, t) else {
            cmds.entity(e).try_despawn();
            continue;
        };
        tf.scale = Vec3::new(scale.max(1e-4), 1.0, scale.max(1e-4));
        // A material is written only when its value changes (a write marks it changed and prepares it again).
        if let (Some(m), Some(tint), Some(mats)) = (material, Some(ring_tint(&ring.wave, gain, k)), mats.as_mut())
            && mats.get(&m.0).is_some_and(|mat| mat.params.tint != tint)
            && let Some(mut mat) = mats.get_mut(&m.0)
        {
            mat.params.tint = tint;
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Assets
// ---------------------------------------------------------------------------------------------

fn texture(assets: &mut ExplosionAssets, loader: &mut crate::render::textures::LoaderParams, name: &str) -> Option<Handle<Image>> {
    let key = name.to_ascii_lowercase();
    assets.textures.entry(key).or_insert_with(|| loader.loader().colour(name, false)).clone()
}

fn mirror(p: [f32; 3]) -> Vec3 {
    Vec3::new(p[0], p[1], -p[2])
}

/// The sprite nodes of a model, with their textures.
pub(super) fn cluster(model: &sta_assets::model::Model, table: &SpriteTable, assets: &mut ExplosionAssets, loader: &mut crate::render::textures::LoaderParams) -> Vec<ClusterNode> {
    let mut out = Vec::new();
    for (i, node) in model.nodes.iter().enumerate() {
        if !matches!(node.kind, sta_assets::model::NodeKind::Sprite) {
            continue;
        }
        let Some(def) = table.sprite_node(node.sprite_node_id()) else { continue };
        let Some(sprite) = table.sprite(&def.sprite) else { continue };
        out.push(ClusterNode {
            sprite: def.sprite.clone(),
            offset: mirror(model.model_transform(i).transform_point([0.0; 3])),
            size: Vec2::new(def.size[0], def.size[1]),
            colour: Vec3::from(def.colour),
            animation: def.animation.clone(),
            billboard: def.billboard,
            texture: texture(assets, loader, &sprite.texture),
        });
    }
    out
}

/// A sprite node's quad scale: a billboard is sized by half extents, a flat sprite by full size (the repo's
/// reading of the sprite-node table, as `model_scene.rs` spawns them).
fn node_scale(n: &ClusterNode) -> Vec3 {
    if n.billboard { Vec3::new(n.size.x * 2.0, n.size.y * 2.0, 1.0) } else { Vec3::new(n.size.x, n.size.y, 1.0) }
}

/// Spawn the cluster's sprite quads under `parent`. Each quad plays its own flipbook (`animate_sprites`).
pub(super) fn spawn_cluster(cmds: &mut Commands, parent: Entity, nodes: &[ClusterNode], quad: &ClusterQuads, mats: &mut Assets<StockShotMaterial>) {
    for n in nodes {
        // A missing picture leaves the node in its plain colour, as the originals draw it (static).
        let texture = n.texture.clone().unwrap_or_default();
        let params = ShotParams { rect: Vec4::ZERO, flags: Vec4::ZERO, tint: n.colour.extend(1.0) };
        let mut c = cmds.spawn((
            ExplosionSprite { sprite: n.sprite.clone(), colour: n.colour, animation: n.animation.clone() },
            Mesh3d(if n.billboard { quad.board.clone() } else { quad.flat.clone() }),
            MeshMaterial3d(mats.add(StockShotMaterial { params, texture })),
            Transform::from_translation(n.offset).with_scale(node_scale(n)),
            // Explicit: `animate_sprites` shows and hides the quad through it.
            Visibility::default(),
            bevy::camera::visibility::NoFrustumCulling,
            ChildOf(parent),
        ));
        if n.billboard {
            c.insert(Billboard);
        }
    }
}

/// The ring's colour factor: `color` (else the engine's default) times the game's `gain` ([`ring_gain`]) times the fade.
fn ring_tint(wave: &ShockwaveDef, gain: f32, fade: f32) -> Vec4 {
    let c = wave.tint();
    (Vec3::new(c[0].to_f32(), c[1].to_f32(), c[2].to_f32()) * (gain * fade)).extend(1.0)
}

/// Give each new fireball its sprite nodes (loading the model of its `dbName` once) and each new ring its mesh and texture.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn attach_visuals(
    mut cmds: Commands,
    vfs: Res<crate::shared::mounted::Mounted>,
    tables: Res<SpriteTables>,
    mut loader: crate::render::textures::LoaderParams,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StockShotMaterial>>,
    mut assets: ResMut<ExplosionAssets>,
    content: Option<Res<crate::sim_link::ContentRes>>,
    mut fireballs: Query<(Entity, &mut StockExplosion)>,
    mut rings: Query<(Entity, &mut StockRing)>,
) {
    for (e, mut x) in &mut fireballs {
        if x.visuals {
            continue;
        }
        x.visuals = true;
        let name = x.explosion.model_name().to_owned();
        let key = name.to_ascii_lowercase();
        if !assets.clusters.contains_key(&key) {
            let nodes = match super::mining_beam::load_named_model(&vfs.0, &name, "stock explosion model") {
                Some((_, model)) => Some(Arc::new(cluster(&model, &tables.0, &mut assets, &mut loader))),
                None => {
                    warn!("stock explosions: the model {name} is not in the mounted files; the fireball is not drawn");
                    None
                }
            };
            assets.clusters.insert(key.clone(), nodes);
        }
        let Some(nodes) = assets.clusters[&key].clone() else { continue };
        let quad = assets.quad.get_or_insert_with(|| ClusterQuads::new(&mut meshes)).clone();
        spawn_cluster(&mut cmds, e, &nodes, &quad, &mut mats);
    }
    for (e, mut ring) in &mut rings {
        if ring.visuals {
            continue;
        }
        ring.visuals = true;
        let name = ring.wave.texture_name().to_owned();
        let plain = content.as_ref().is_some_and(|c| crate::render::textures::rules::plain_rings_and_stars(c.0.profile()));
        let Some(texture) = texture(&mut assets, &mut loader, &name).or_else(|| plain.then(Handle::default)) else {
            warn!("stock explosions: the shockwave texture {name} is not in the mounted files; the ring is not drawn");
            continue;
        };
        if ring.wave.ray_count() == 0 {
            continue;
        }
        let mesh = assets.rings.entry(ring.wave.name.clone()).or_insert_with(|| meshes.add(wave_mesh(&ring.wave))).clone();
        let params = ShotParams { rect: Vec4::new(0.0, 0.0, 1.0, 1.0), flags: Vec4::ZERO, tint: Vec4::ZERO };
        cmds.entity(e).try_insert((Mesh3d(mesh), MeshMaterial3d(mats.add(StockShotMaterial { params, texture })), bevy::camera::visibility::NoFrustumCulling));
    }
}

/// Show each sprite node's flipbook cell at the fireball's age; hide it once its flipbook has played. A weapon's
/// `spriteDuration` does not change its pace (`render/sprites/pace.rs`).
fn animate_sprites(
    clock: Res<AnimClock>,
    written: crate::render::sprites::WrittenSprites,
    fireballs: Query<&StockExplosion>,
    caps: Query<&super::stock_shield_hits::SpriteStart>,
    mut sprites: Query<(&ExplosionSprite, &ChildOf, &MeshMaterial3d<StockShotMaterial>, &mut Visibility)>,
    mut mats: ResMut<Assets<StockShotMaterial>>,
) {
    let table = written.table();
    for (s, parent, m, mut vis) in &mut sprites {
        let born = fireballs.get(parent.parent()).map(|x| x.born).or_else(|_| caps.get(parent.parent()).map(|x| x.0));
        let Ok(born) = born else { continue };
        let age = secs_since(&clock, born);
        let uv = table.sprite(&s.sprite).and_then(|sp| once_uv(table, sp, age));
        let look = node_look(table, s.animation.as_deref(), s.colour, age);
        let drawn = uv.zip(look);
        let want = if drawn.is_some() { Visibility::Inherited } else { Visibility::Hidden };
        if *vis != want {
            *vis = want;
        }
        // Written only when the cell or the colour changed (a write marks the material changed and prepares it again).
        if let Some((uv, tint)) = drawn {
            let (rect, tint) = (Vec4::from(uv), tint.extend(1.0));
            if mats.get(&m.0).is_some_and(|mat| mat.params.rect != rect || mat.params.tint != tint)
                && let Some(mut mat) = mats.get_mut(&m.0)
            {
                mat.params.rect = rect;
                mat.params.tint = tint;
            }
        }
    }
}

/// Everything the drawing needs is there (a windowless app has none of it).
#[allow(clippy::too_many_arguments)]
fn visuals_ready(
    vfs: Option<Res<crate::shared::mounted::Mounted>>,
    tables: Option<Res<SpriteTables>>,
    cache: Option<Res<crate::render::textures::TextureCache>>,
    meshes: Option<Res<Assets<Mesh>>>,
    mats: Option<Res<Assets<StockShotMaterial>>>,
    images: Option<Res<Assets<Image>>>,
) -> bool {
    vfs.is_some() && tables.is_some() && cache.is_some() && meshes.is_some() && mats.is_some() && images.is_some()
}

/// Without assets there is nothing to attach: the fireballs and rings are what the rules say and nothing more.
fn skip_visuals(mut fireballs: Query<&mut StockExplosion>, mut rings: Query<&mut StockRing>) {
    for mut x in &mut fireballs {
        x.visuals = true;
    }
    for mut r in &mut rings {
        r.visuals = true;
    }
}

pub struct StockExplosionsPlugin;

impl Plugin for StockExplosionsPlugin {
    fn build(&self, app: &mut App) {
        crate::render::safe_mode::register_mesh_guard(app);
        app.init_resource::<ProfileEffects>();
        app.world_mut().resource_mut::<ProfileEffects>().register_stock(Effect::Explosions);
        app.init_resource::<ExplosionQueue>().init_resource::<ExplosionAssets>().add_message::<BeamImpactBuilt>();
        app.add_systems(
            Update,
            (
                spawn_explosions,
                update_explosions,
                (attach_visuals, animate_sprites.after(super::stock_shield_hits::attach_visuals)).chain().run_if(visuals_ready),
                skip_visuals.run_if(not(visuals_ready)),
                update_rings,
                super::stock_rumble::shake_camera,
            )
                .chain()
                .after(super::impacts::spawn_impacts)
                .in_set(GameSet::Interpolate),
        );
    }
}

#[cfg(test)]
#[path = "stock_explosions_tests.rs"]
mod tests;
