//! The light a nebula sheds on the hulls around it, in the Stock look (#1785).
//!
//! Rule (read from the executable, static; Armada II, with the same routines in Fleet Operations and
//! Roots; Armada I has the same light, pulse and lighting arithmetic, its registration was not traced):
//!
//! - Every nebula (`classLabel = nebula_obj`) carries one point light at its centre. Its colour is
//!   `red_glow`, `green_glow`, `blue_glow` (absent: [`DEFAULT_GLOW`] each) plus `sin(divisor x phase)`
//!   times `red_glow_range`, `green_glow_range`, `blue_glow_range` (absent: 0), each channel floored at 0.
//! - The phase is the one the nebula's puffs tumble by: it starts at 0, and each game cycle in which the
//!   nebula was drawn it grows by `min_speed_change + speed_change_range x K x |sin(divisor x phase)|`,
//!   `divisor` being `speed_change_period_divisor` and `K` one draw per nebula in
//!   [`K_BASE`, `K_BASE + K_SPREAD`). The light is set up after the step, from the new phase. A nebula out
//!   of view keeps its phase and sheds no light.
//! - The light lights a hull surface at distance `d` with `material diffuse x colour x N.L x f`, added
//!   to the directional lights' sum: `f` is 1 up to `glow_falloff_start` (absent: [`DEFAULT_FALLOFF_START`])
//!   and falls linearly to 0 over the next `glow_falloff_range` (absent: [`DEFAULT_FALLOFF_RANGE`]); past
//!   their sum the light does nothing. A lighting material of model 2 takes that; one of model 1 takes it
//!   divided by `d` once more (the engine's per-light routine for that model scales the light vector by
//!   `1/d^2` where the other one normalises it: bug-compatible); one of model 0 takes no light.
//! - The light is used only while its reach (a sphere of radius start + range) is in view.
//! - A nebula the player's side does not have in sight lights nothing and its phase stands: what is drawn of it is a
//!   last-seen copy, which runs no simulation and has no light (every game but Armada I, which was not read and takes
//!   the same rule).
//! - Armada I gives a nebula its light only when `RTS_CFG.h`'s `ST3D_SHOW_LIGHT_SOURCE_INFO` (absent: 1) is above 0
//!   and a draw in `[0, one_in_n_chance_of_light_source)` comes out 0 ([`a1_sheds_light`]; read from the executable,
//!   static). The Armada II family never reads `one_in_n_chance_of_light_source`: every nebula there has its light.
//!   A nebula without a light still tumbles.
//! - The phase steps once per game cycle, and a game cycle runs once per drawn frame (read from the executables,
//!   static, every game): with the pause no cycle runs, and the game speed scales only the cycle's time step, not how
//!   many there are. In fullscreen the frames wait for the display's refresh, so the step rate is the refresh rate.
//!   STA64 steps [`CYCLES_PER_SECOND`] times per second of time played (frames shown while not paused,
//!   [`crate::clock::AnimClock::played`]): the pace of a 60 Hz display, the same on every screen, stopped by the pause
//!   and not changed by the game speed (STA64's choice of rate; a faster display would tumble the original faster).
//!   While a mission script has the world paused no cycle runs either (read from the executables, static).
//!
//! - A surface takes every light whose reach covers it: the engine walks all its lights for each piece of a mesh, with no
//!   limit to how many (read from the executables, static, every game). STA64 does the same per pixel: the lights whose
//!   reach is in view all go to the shader, with a grid over the map plane that names, for each of its cells, the
//!   lights that reach it ([`StockNebulaLights::to_buffer`]). Which lights a hull takes never depends on where the
//!   camera stands. The buffer holds [`MAX_LIGHTS`]; beyond that many in view the last in a fixed order (nebulae,
//!   objects, special ordnance, shots) light nothing, and the log says so once (STA64's bound).
//! - A grid cell names at most [`MAX_CELL_LIGHTS`] lights, the first in the same fixed order, and the shader walks no
//!   more than that for a pixel (STA64's bound on the cost of a pixel: the cells follow the lights in view, so in a
//!   place more crowded than that the lights left out can change with the view; the log says so once).
//!
//! STA64's own choices (INTERIM, see the TODO file): the shader lights each pixel where the engine lit each vertex. `K` and
//! the axis weights are drawn from the map object's id, not from the engine's random sequence.
//!
//! The puffs' tumble (read from the executable, static; same routine as the phase step):
//!
//! - A nebula starts at a random orientation, not the map's: its front points along a random direction
//!   (each component `1 - 2u`, `u` in [0, 1)), its right is horizontal (`(front.z, 0, -front.x)`
//!   normalised; `(1, 0, 0)` when the front's horizontal part squared is below [`LEVEL_LIMIT`]), its up is
//!   `front x right` (engine coordinates). It keeps the map's position.
//! - Each step of `d` turns it, in its own frame and after all earlier turns, by the engine's yaw-pitch-roll
//!   matrix with pitch `d x a1` (about its right), yaw `d x a2` (about its up) and roll `d x a0` (about its
//!   front), roll applied first, then pitch, then yaw; `a0..a2` are the nebula's three axis weights, one draw
//!   in [0, 1) each. Angles are radians. In Bevy's mirrored z this is `Ry(-d a2) Rx(-d a1) Rz(d a0)`.
//! - Roots passes weight 0, so its nebulae do not turn (the start orientation, the phase and the pulse are
//!   as in the other games).
//!
//! Only the stock billboards turn: the Remaster look's gas volume is one field per class and keeps its own
//! look. The start direction, like `K` and the weights, is drawn from the map object's id.
//!
//! The Refit look keeps its own nebula light (a Bevy point light calibrated by Refit, `map/mod.rs`);
//! under the Stock look that light is switched off and this one is used.
//!
//! The same buffer carries the other point lights of the Stock look ([`PointLights`]), lit by the same
//! routine (the engine's point light: full up to the falloff start, linear to nothing over the falloff
//! range; read from the executable, static):
//!
//! - **Shots.** An ordnance whose definition sets `lightColor` carries a point light of that colour, with
//!   `lightFalloffStart` and `lightFalloffRange` (absent: the engine's defaults), at the ordnance's place
//!   every frame while it lives, in every game (read from the executable, static; `render/fx/stock_shots.rs`).
//!   The special ordnance the Stock look tracks in flight (`render/fx/a1.rs`) carries it the same way, and
//!   `render/fx/special_lights.rs` lights every other ordnance.
//! - **Objects.** Under the Fleet Operations hooks every object class that sets `lightColor` carries the same
//!   light at the object's centre (read from the hooks, static; `render/stock/object_lights.rs`).
//!
//! Data keys read: `red_glow`, `green_glow`, `blue_glow`, `red_glow_range`, `green_glow_range`,
//! `blue_glow_range`, `glow_falloff_start`, `glow_falloff_range`, `min_speed_change`,
//! `speed_change_period_divisor`, `speed_change_range`, `one_in_n_chance_of_light_source` (Armada I). Config name read
//! (Armada I, `RTS_CFG.h`): `ST3D_SHOW_LIGHT_SOURCE_INFO`.

use bevy::camera::primitives::{Frustum, Sphere};
use bevy::math::Vec3A;
use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::BufferUsages;
use bevy::render::storage::ShaderBuffer;

/// Each colour channel of a nebula whose definition does not set it (read from the executable, static).
pub const DEFAULT_GLOW: f32 = 0.5;
/// `glow_falloff_start` when absent (read from the executable, static).
pub const DEFAULT_FALLOFF_START: f32 = 140.0;
/// `glow_falloff_range` when absent (read from the executable, static).
pub const DEFAULT_FALLOFF_RANGE: f32 = 10.0;
/// `min_speed_change` when absent (read from the executable, static).
pub const DEFAULT_MIN_STEP: f32 = 0.002_52;
/// `speed_change_period_divisor` when absent (read from the executable, static).
pub const DEFAULT_DIVISOR: f32 = 0.319;
/// `speed_change_range` when absent (read from the executable, static).
pub const DEFAULT_STEP_RANGE: f32 = 0.619;
/// The smallest per-nebula step factor `K` (read from the executable, static).
pub const K_BASE: f32 = 0.0005;
/// The spread of `K` above [`K_BASE`] (read from the executable, static).
pub const K_SPREAD: f32 = 0.015;
/// Game cycles per second of time played at which STA64 steps the phase: the pace of a 60 Hz display (see the
/// module).
pub const CYCLES_PER_SECOND: f64 = 60.0;
/// Most cycles one frame catches up; a longer stall is dropped (STA64's).
const MAX_CYCLES_PER_FRAME: i64 = 30;
/// Point lights (nebulae, shots and objects together) the hull shader's buffer holds (STA64's bound, far above what a
/// battle shows; see the module).
pub const MAX_LIGHTS: usize = 512;
/// Cells along each side of the lights' grid over the map plane.
pub const GRID_CELLS: usize = 32;
/// Words of one bit per light in a grid cell.
const CELL_WORDS: usize = MAX_LIGHTS / 32;
/// Most lights one grid cell names, and so most the hull shader walks for one pixel (STA64's bound, twice the sixteen a
/// pixel walked before the grid; see the module).
pub const MAX_CELL_LIGHTS: usize = 32;

/// `ST3D_SHOW_LIGHT_SOURCE_INFO` when `RTS_CFG.h` does not set it (Armada I; read from the executable, static).
pub const A1_SHOW_LIGHT_SOURCE_INFO_DEFAULT: i64 = 1;

/// Whether an Armada I nebula has its light (see the module): `show` is `RTS_CFG.h`'s
/// `ST3D_SHOW_LIGHT_SOURCE_INFO`, `one_in_n` the nebula's `one_in_n_chance_of_light_source` (absent: 0), `draw` in
/// [0, 1) the nebula's draw. The engine divides by `one_in_n` (a value of 0 or below with the switch on faults in the
/// original); STA64 gives such a nebula its light.
pub fn a1_sheds_light(show: Option<i64>, one_in_n: Option<i64>, draw: f32) -> bool {
    if show.unwrap_or(A1_SHOW_LIGHT_SOURCE_INFO_DEFAULT) <= 0 {
        return false;
    }
    let n = one_in_n.unwrap_or(0);
    n <= 1 || ((draw.clamp(0.0, 1.0) * n as f32) as i64).min(n - 1) == 0
}

/// Below this squared horizontal length of a nebula's start front, its right is the x axis
/// (read from the executable, static).
pub const LEVEL_LIMIT: f32 = 0.02;

/// A nebula's random start orientation (Bevy space) from three draws in [0, 1) (see the module).
pub fn start_orientation(draws: [f32; 3]) -> Quat {
    let d = Vec3::from(draws.map(|u| 1.0 - 2.0 * u.clamp(0.0, 1.0)));
    // Engine coordinates; an all-zero direction (not drawable in practice) faces the front.
    let front = d.try_normalize().unwrap_or(Vec3::Z);
    let right = if front.x * front.x + front.z * front.z >= LEVEL_LIMIT { Vec3::new(front.z, 0.0, -front.x).normalize() } else { Vec3::X };
    let up = front.cross(right);
    // To Bevy as `model_scene::to_bevy` does: mirror z on both sides.
    let m = |v: Vec3| Vec3::new(v.x, v.y, -v.z);
    Quat::from_mat3(&Mat3::from_cols(m(right), m(up), -m(front))).normalize()
}

/// One phase step's turn of `d` radians with axis weights `axes` (`a0..a2`), in Bevy space (see the module).
pub fn step_turn(d: f32, axes: Vec3) -> Quat {
    Quat::from_euler(EulerRot::YXZ, -d * axes.z, -d * axes.y, d * axes.x)
}

/// A seed for a nebula's axis draws from its map object id (a finalising mix, so that consecutive ids give unrelated draws).
pub fn mix_seed(id: u64) -> u64 {
    let mut z = id.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// The billboard entity a nebula's tumble turns, and the rotation it starts from ([`start_orientation`]).
#[derive(Component, Clone, Copy, Debug)]
pub struct TumbleTarget {
    pub entity: Entity,
    pub base: Quat,
}

/// Tumble weights a mission script set on nebulae: `.0` the map's nebulae (`Presentation::NebulaSpin` naming a
/// map region), by region, for as long as the region is there; `.1` the nebula units a script made, by unit,
/// for as long as the unit is there ([`apply_script_spins`]); `.2` the units of `.1` the client's view has
/// shown, so a unit's weights are dropped only once it was there and is gone (a loaded game's weights arrive
/// before its first view). A restart clears them; a loaded game takes them from its mission
/// (`mission_host::share_nebula_spins`).
#[derive(Resource, Default, Debug, Clone, PartialEq)]
pub struct ScriptNebulaSpins(
    pub std::collections::BTreeMap<u32, Vec3>,
    pub std::collections::BTreeMap<sta_sim::EntityId, Vec3>,
    pub std::collections::BTreeSet<sta_sim::EntityId>,
);

impl ScriptNebulaSpins {
    /// Keep the weights a script set on nebula `id`: a map nebula's by its region, a unit's by the unit.
    pub fn set(&mut self, id: sta_sim::EntityId, axes: Vec3) {
        match sta_sim::present::map_region_of(id) {
            Some(region) => self.0.insert(region, axes),
            None => self.1.insert(id, axes),
        };
    }

    pub fn clear(&mut self) {
        self.0.clear();
        self.1.clear();
        self.2.clear();
    }
}

/// The light of a nebula unit (a script made it): the unit whose weights it takes.
#[derive(Component, Clone, Copy, Debug)]
pub struct UnitNebula(pub sta_sim::EntityId);

/// A script's weights replace a nebula's own: roll, pitch and yaw are the axis weights in the engine's order
/// (the loader's nebula fields, read from the loader source and the executable, static). Every drawn nebula
/// of a region with weights takes them (a nebula drawn again later too), and so does a nebula unit's light;
/// one without goes back to its own. The weights of a region the sim removed, or of a unit that is gone,
/// are dropped.
pub fn apply_script_spins(
    link: Option<Res<crate::sim_link::SimLink>>,
    mut spins: ResMut<ScriptNebulaSpins>,
    mut glows: Query<(&mut NebulaGlow, Option<&TumbleTarget>, Option<&UnitNebula>)>,
    regions: Query<&crate::render::stock::nebula::MapRegion>,
) {
    if let Some(link) = link {
        let rows = &link.curr().region_rows;
        if !spins.0.is_empty() && rows.iter().any(|(i, r)| r.removed && spins.0.contains_key(i)) {
            spins.0.retain(|i, _| !rows.iter().any(|(j, r)| j == i && r.removed));
        }
        let view = link.curr();
        if spins.1.keys().any(|id| view.unit(*id).is_some() != spins.2.contains(id)) {
            let ScriptNebulaSpins(_, units, seen) = &mut *spins;
            units.retain(|id, _| match view.unit(*id) {
                Some(_) => {
                    seen.insert(*id);
                    true
                }
                // Gone once shown: dropped; not shown yet (a loaded game's first frames): kept.
                None => !seen.remove(id),
            });
        }
    }
    for (mut glow, target, unit) in &mut glows {
        let script = match (unit, target.and_then(|t| regions.get(t.entity).ok())) {
            (Some(unit), _) => spins.1.get(&unit.0),
            (None, Some(region)) => spins.0.get(&region.0),
            (None, None) => continue,
        };
        let axes = script.copied().unwrap_or(glow.own_axes);
        if glow.axes != axes {
            glow.axes = axes;
        }
    }
}

/// A draw in [0, 1) from `seed`'s `n`th value.
fn unit_draw(seed: u64, n: u64) -> f32 {
    (mix_seed(seed.wrapping_add(n.wrapping_mul(0x632b_e59b_d9b4_e019))) >> 40) as f32 / (1u64 << 24) as f32
}

/// The puffs and light of a nebula unit a script made (`unit`, sim id `id`, class keys `odf`): the same engine
/// nebula object as a map's, so drawn as the map's are (`map::spawn_objects`): a pivot child the puffs hang
/// under, turned from a random start orientation by the tumble ([`TumbleTarget`]), with the board fade
/// ([`crate::render::nebula::NebulaBoards`]), and a child light that steps the phase and takes the script's
/// weights ([`UnitNebula`]). `turns`: whether the nebula has weights of its own (not in Roots). The draws come
/// from the unit's id. Returns the pivot. Every nebula unit carries the light (the Armada I chance is not
/// applied: no Armada I script makes a nebula).
pub fn attach_unit_nebula(commands: &mut Commands, unit: Entity, id: sta_sim::EntityId, odf: &sta_odf::Odf, turns: bool) -> Entity {
    let seed = u64::from(id.0) ^ 0x51a7_c3e9_0d24_86bf;
    let start = start_orientation([unit_draw(seed, 1), unit_draw(seed, 2), unit_draw(seed, 3)]);
    let radius = sta_content::nebula_draw_radius(odf);
    let pivot = commands.spawn((
        Transform::from_rotation(start),
        Visibility::Inherited,
        crate::render::nebula::NebulaBoards { radius },
        ChildOf(unit),
    )).id();
    let glow = NebulaGlow::from_keys(|k| odf.f32(k), unit_draw(seed, 0), radius)
        .with_axes([unit_draw(seed, 4), unit_draw(seed, 5), unit_draw(seed, 6)], turns);
    commands.spawn((glow, Transform::IDENTITY, Visibility::default(), TumbleTarget { entity: pivot, base: start }, UnitNebula(id), ChildOf(unit)));
    pivot
}

/// One nebula's light: its keys and its phase.
#[derive(Component, Clone, Debug, PartialEq)]
pub struct NebulaGlow {
    pub glow: Vec3,
    pub glow_range: Vec3,
    pub falloff_start: f32,
    pub falloff_range: f32,
    pub min_step: f32,
    pub divisor: f32,
    pub step_range: f32,
    /// This nebula's step factor `K`.
    pub k: f32,
    /// The nebula's own radius: the light is used only while the nebula is in view.
    pub radius: f32,
    /// The tumble phase (radians before the divisor).
    pub phase: f64,
    /// The axis weights `a0..a2` (all 0: no tumble).
    pub axes: Vec3,
    /// The nebula's own weights, which a script's may replace for a while ([`apply_script_spins`]).
    pub own_axes: Vec3,
    /// The rotation the steps have composed so far (identity at the start).
    pub tumble: Quat,
    /// The last game cycle seen, if any.
    cycle: Option<i64>,
    /// Whether the nebula has its light (Armada I: [`a1_sheds_light`]; every nebula in the other games).
    pub sheds_light: bool,
}

impl NebulaGlow {
    /// The light of a nebula whose definition answers `key`, with `draw` in [0, 1) for its `K`.
    pub fn from_keys(key: impl Fn(&str) -> Option<f32>, draw: f32, radius: f32) -> NebulaGlow {
        let or = |name: &str, default: f32| key(name).unwrap_or(default);
        NebulaGlow {
            glow: Vec3::new(or("red_glow", DEFAULT_GLOW), or("green_glow", DEFAULT_GLOW), or("blue_glow", DEFAULT_GLOW)),
            glow_range: Vec3::new(or("red_glow_range", 0.0), or("green_glow_range", 0.0), or("blue_glow_range", 0.0)),
            falloff_start: or("glow_falloff_start", DEFAULT_FALLOFF_START),
            falloff_range: or("glow_falloff_range", DEFAULT_FALLOFF_RANGE),
            min_step: or("min_speed_change", DEFAULT_MIN_STEP),
            divisor: or("speed_change_period_divisor", DEFAULT_DIVISOR),
            step_range: or("speed_change_range", DEFAULT_STEP_RANGE),
            k: K_BASE + K_SPREAD * draw.clamp(0.0, 1.0),
            radius,
            phase: 0.0,
            axes: Vec3::ZERO,
            own_axes: Vec3::ZERO,
            tumble: Quat::IDENTITY,
            cycle: None,
            sheds_light: true,
        }
    }

    /// Whether the nebula has its light at all (see [`a1_sheds_light`]).
    pub fn with_light(mut self, sheds_light: bool) -> NebulaGlow {
        self.sheds_light = sheds_light;
        self
    }

    /// This nebula's axis weights (`draws` each in [0, 1), ignored when `turns` is false: Roots).
    pub fn with_axes(mut self, draws: [f32; 3], turns: bool) -> NebulaGlow {
        self.axes = if turns { Vec3::from(draws.map(|d| d.clamp(0.0, 1.0))) } else { Vec3::ZERO };
        self.own_axes = self.axes;
        self
    }

    /// One game cycle in which the nebula was drawn: the tumble step. The phase grows by `d` and the
    /// rotation is followed by [`step_turn`] of `d`.
    pub fn step(&mut self) {
        let s = (f64::from(self.divisor) * self.phase).sin().abs();
        let d = f64::from(self.min_step) + f64::from(self.step_range) * f64::from(self.k) * s;
        self.phase += d;
        if self.axes != Vec3::ZERO {
            self.tumble = (self.tumble * step_turn(d as f32, self.axes)).normalize();
        }
    }

    /// The light's colour at the current phase.
    pub fn colour(&self) -> Vec3 {
        let s = (f64::from(self.divisor) * self.phase).sin() as f32;
        (self.glow + self.glow_range * s).max(Vec3::ZERO)
    }

    /// Distance past which the light does nothing.
    pub fn reach(&self) -> f32 {
        self.falloff_start + self.falloff_range
    }

    /// Advance to time played `now` (seconds): every cycle passed is a step while `drawn`, none while not.
    pub fn advance(&mut self, now: f64, drawn: bool) {
        let cycle = (now * CYCLES_PER_SECOND).floor() as i64;
        let last = self.cycle.replace(cycle).unwrap_or(cycle);
        if drawn {
            for _ in 0..(cycle - last).clamp(0, MAX_CYCLES_PER_FRAME) {
                self.step();
            }
        }
    }
}

/// How much of a nebula light's colour reaches a surface at distance `d` whose normal makes
/// `cos_angle` with the direction to the light, for SOD lighting model `model`. A CPU copy of
/// `hulls.wesl`'s `nebula_light`, for its tests.
#[cfg(test)]
pub fn reaches(model: u8, cos_angle: f32, d: f32, start: f32, range: f32) -> f32 {
    if model == 0 || d >= start + range || d <= 0.0 || cos_angle <= 0.0 {
        return 0.0;
    }
    let f = if d < start { cos_angle } else { cos_angle * (1.0 - (d - start) / range) };
    if model == 1 { f / d } else { f }
}

/// The point lights the Stock hulls take this frame: world position and falloff start, colour and falloff range.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StockNebulaLights {
    pub pos: Vec<Vec4>,
    pub col: Vec<Vec4>,
}

impl StockNebulaLights {
    /// Add a light, unless it reaches nothing or its numbers are none. `false`: the buffer is full.
    fn push(&mut self, pos: Vec4, col: Vec4) -> bool {
        if !pos.is_finite() || !col.is_finite() || pos.w + col.w <= 0.0 {
            return true;
        }
        if self.pos.len() >= MAX_LIGHTS {
            return false;
        }
        self.pos.push(pos);
        self.col.push(col);
        true
    }

    /// The grid over the lights' reaches: its lowest corner (world x and z) and its cells per world unit.
    fn grid(&self) -> (Vec2, Vec2) {
        let (mut lo, mut hi) = (Vec2::INFINITY, Vec2::NEG_INFINITY);
        for (at, reach) in self.reaches() {
            lo = lo.min(at - reach);
            hi = hi.max(at + reach);
        }
        if self.pos.is_empty() {
            return (Vec2::ZERO, Vec2::ZERO);
        }
        (lo, GRID_CELLS as f32 / (hi - lo).max(Vec2::ONE))
    }

    /// Each light's place on the map plane and its reach.
    fn reaches(&self) -> impl Iterator<Item = (Vec2, f32)> + '_ {
        self.pos.iter().zip(&self.col).map(|(p, c)| (Vec2::new(p.x, p.z), p.w + c.w))
    }

    /// The shared buffer's contents (`NebulaLights` in `hulls.wesl`), the floats as their bits: the count and the words
    /// in use, the grid, the positions, the colours, then each cell's lights, one bit each: at most [`MAX_CELL_LIGHTS`]
    /// a cell, the first in the lights' order.
    pub fn to_buffer(&self) -> Vec<[u32; 4]> {
        let mut out = vec![[0; 4]; BUFFER_VEC4S];
        let bits = |v: Vec4| v.to_array().map(f32::to_bits);
        let (lo, per_unit) = self.grid();
        out[0] = bits(Vec4::new(self.pos.len() as f32, self.pos.len().div_ceil(32) as f32, 0.0, 0.0));
        out[1] = bits(Vec4::new(lo.x, lo.y, per_unit.x, per_unit.y));
        for (i, (pos, col)) in self.pos.iter().zip(&self.col).enumerate() {
            out[2 + i] = bits(*pos);
            out[2 + MAX_LIGHTS + i] = bits(*col);
        }
        // A light's cells, a hundredth of a cell wider than its reach: the shader's rounding never misses one.
        let cell = |v: Vec2| v.floor().clamp(Vec2::ZERO, Vec2::splat((GRID_CELLS - 1) as f32)).as_uvec2();
        let mut named = [0u8; GRID_CELLS * GRID_CELLS];
        let mut crowded = false;
        for (i, (at, reach)) in self.reaches().enumerate() {
            let (a, b) = (cell((at - reach - lo) * per_unit - 0.01), cell((at + reach - lo) * per_unit + 0.01));
            for z in a.y..=b.y {
                for x in a.x..=b.x {
                    let c = z as usize * GRID_CELLS + x as usize;
                    if usize::from(named[c]) >= MAX_CELL_LIGHTS {
                        crowded = true;
                        continue;
                    }
                    named[c] += 1;
                    let first = FIRST_CELL + c * (CELL_WORDS / 4);
                    out[first + i / 128][i / 32 % 4] |= 1 << (i % 32);
                }
            }
        }
        if crowded {
            warn_once!("more than {MAX_CELL_LIGHTS} point lights reach one place: the rest light no hull there");
        }
        out
    }
}

/// The lane where the grid's cells begin.
const FIRST_CELL: usize = 2 + 2 * MAX_LIGHTS;

/// Lanes of four numbers in the shared buffer.
pub const BUFFER_VEC4S: usize = FIRST_CELL + GRID_CELLS * GRID_CELLS * (CELL_WORDS / 4);

/// A point light of the Stock look other than a nebula's: a shot's or an object's (see the module).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StockPointLight {
    pub at: Vec3,
    pub colour: Vec3,
    pub falloff_start: f32,
    pub falloff_range: f32,
}

impl StockPointLight {
    /// The light `light` keys describe, at `at`.
    pub fn new(at: Vec3, light: &sta_content::ShotLight) -> StockPointLight {
        StockPointLight { at, colour: Vec3::from(light.color), falloff_start: light.falloff_start, falloff_range: light.falloff_range }
    }

    /// Distance past which the light does nothing.
    pub fn reach(&self) -> f32 {
        self.falloff_start + self.falloff_range
    }
}

/// This frame's shot and object lights, written in `GameSet::Interpolate` and read by [`update`] after it.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct PointLights {
    pub shots: Vec<StockPointLight>,
    pub objects: Vec<StockPointLight>,
    /// The special ordnance in flight that the stock shots do not draw (`render/fx/a1.rs`).
    pub ordnance: Vec<StockPointLight>,
    /// The ordnance neither of them carries a light for (`render/fx/special_lights.rs`).
    pub carried: Vec<StockPointLight>,
}

/// This frame's point lights, as last written into the hulls' shared buffer.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct NebulaLights(pub StockNebulaLights);

/// The one buffer every hull material binds for the nebula lights: a change rewrites this buffer
/// (Bevy writes it in place, its size never changes), not the materials.
pub fn new_buffer(buffers: &mut Assets<ShaderBuffer>, lights: &StockNebulaLights) -> Handle<ShaderBuffer> {
    let mut buffer = ShaderBuffer::new(lights.to_buffer(), RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD);
    buffer.label = "nebula lights".into();
    buffer.buffer_usage = BufferUsages::STORAGE | BufferUsages::COPY_DST;
    buffers.add(buffer)
}

/// A nebula light's parts: glow, place, the Refit look's light visibility, whether it has one, the tumble target.
type Glow = (&'static mut NebulaGlow, &'static GlobalTransform, Option<&'static mut Visibility>, Has<PointLight>, Option<&'static TumbleTarget>);

/// The time played while a mission script had the world paused, in which no game cycle ran.
#[derive(Default)]
pub(crate) struct ScriptHeld {
    last: f64,
    held: f64,
}

impl ScriptHeld {
    /// The time game cycles ran for, at time played `played`.
    fn cycle_time(&mut self, played: f64, paused: bool) -> f64 {
        if paused {
            self.held += (played - self.last).max(0.0);
        }
        self.last = played;
        played - self.held
    }
}

/// Each frame: step each nebula's phase, pick the lights in view (the nebulae's and [`PointLights`]), write them
/// into the shared buffer when they changed, and switch the Refit look's own nebula light off under the Stock look.
#[allow(clippy::too_many_arguments)]
pub(crate) fn update(
    others: Option<Res<PointLights>>,
    clock: Option<Res<crate::clock::AnimClock>>,
    profile: Option<Res<crate::render::profile::RenderProfile>>,
    effects: Option<Res<crate::render::profile::ProfileEffects>>,
    camera: Query<&Frustum, crate::shared::camera::MainCamera>,
    mut glows: Query<Glow>,
    mut boards: Query<&mut Transform, Without<NebulaGlow>>,
    parents: Query<&ChildOf>,
    gates: Query<(Has<crate::render::fog_objects::OutOfSight>, &Visibility), Without<NebulaGlow>>,
    mut current: ResMut<NebulaLights>,
    mut view: ResMut<crate::render::hulls::HullView>,
    buffers: Option<ResMut<Assets<ShaderBuffer>>>,
    materials: Option<ResMut<Assets<crate::render::hulls::HullMaterial>>>,
    link: Option<Res<crate::sim_link::SimLink>>,
    mut held: Local<ScriptHeld>,
) {
    let stock = matches!((profile, effects), (Some(p), Some(e)) if e.implementation(*p, crate::render::profile::Effect::Hulls) == crate::render::profile::RenderProfile::Stock);
    let now = held.cycle_time(clock.as_deref().map_or(0.0, crate::clock::AnimClock::played), link.is_some_and(|l| l.script_paused()));
    let cam = camera.single().ok();
    let in_view = |c: Vec3, r: f32| cam.is_none_or(|f| f.intersects_sphere(&Sphere { center: Vec3A::from(c), radius: r }, false));
    let mut lights = StockNebulaLights::default();
    let mut all = true;
    for (mut g, t, vis, refit_light, target) in &mut glows {
        let at = t.translation();
        // A last-seen copy and a nebula never seen: the puffs hang under a gate (or a unit) that says so.
        let in_sight = target.is_none_or(|t| {
            !parents.iter_ancestors(t.entity).any(|a| gates.get(a).is_ok_and(|(copy, vis)| copy || *vis == Visibility::Hidden))
        });
        let drawn = in_sight && in_view(at, g.radius);
        g.advance(now, drawn);
        if let Some(target) = target
            && let Ok(mut board) = boards.get_mut(target.entity)
        {
            let want = target.base * g.tumble;
            if board.rotation != want {
                board.rotation = want;
            }
        }
        if stock && g.sheds_light && drawn && g.reach() > 0.0 && in_view(at, g.reach()) {
            all &= lights.push(at.extend(g.falloff_start), g.colour().extend(g.falloff_range));
        }
        // The Refit look's light: off under the Stock look.
        if let (true, Some(mut vis)) = (refit_light, vis) {
            let want = if stock { Visibility::Hidden } else { Visibility::Inherited };
            if *vis != want {
                *vis = want;
            }
        }
    }
    if stock && let Some(others) = others.as_deref() {
        for l in others.objects.iter().chain(&others.ordnance).chain(&others.carried).chain(&others.shots) {
            if l.reach() > 0.0 && in_view(l.at, l.reach()) {
                all &= lights.push(l.at.extend(l.falloff_start), l.colour.extend(l.falloff_range));
            }
        }
    }
    if !all {
        warn_once!("more than {MAX_LIGHTS} point lights in view at once: the rest light no hull");
    }
    let Some(mut buffers) = buffers else {
        // No renderer (a test app): only the choice is kept.
        if current.0 != lights {
            current.0 = lights;
        }
        return;
    };
    if buffers.get(&view.nebula_buffer).is_none() {
        // The buffer is made once (normally by `HullPlugin::finish`); materials made before it take it now.
        view.nebula_buffer = new_buffer(&mut buffers, &lights);
        current.0 = lights;
        if let Some(mut materials) = materials {
            for (_, m) in materials.iter_mut() {
                m.nebula = view.nebula_buffer.clone();
            }
        }
        return;
    }
    if current.0 == lights {
        return;
    }
    if let Some(mut buffer) = buffers.get_mut(&view.nebula_buffer)
        && let Some(data) = buffer.cast_slice_mut::<[u32; 4]>()
    {
        data.copy_from_slice(&lights.to_buffer());
    }
    current.0 = lights;
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;

    fn glow(keys: &[(&str, f32)]) -> NebulaGlow {
        NebulaGlow::from_keys(|k| keys.iter().find(|(n, _)| *n == k).map(|(_, v)| *v), 0.0, 50.0)
    }

    #[test]
    fn absent_keys_take_the_engines_defaults() {
        let g = glow(&[]);
        assert_eq!(g.glow, Vec3::splat(DEFAULT_GLOW), "a nebula with no glow keys still lights");
        assert_eq!(g.glow_range, Vec3::ZERO);
        assert_eq!((g.falloff_start, g.falloff_range), (DEFAULT_FALLOFF_START, DEFAULT_FALLOFF_RANGE));
        assert_eq!((g.min_step, g.divisor, g.step_range), (DEFAULT_MIN_STEP, DEFAULT_DIVISOR, DEFAULT_STEP_RANGE));
        assert_eq!(g.colour(), Vec3::splat(DEFAULT_GLOW), "no range: no pulse");
    }

    #[test]
    fn the_phase_steps_by_the_tumble_rule_and_drives_the_pulse() {
        // Invented values.
        let mut g = glow(&[("red_glow", 0.2), ("green_glow", 0.7), ("blue_glow", 0.4), ("red_glow_range", 0.3), ("blue_glow_range", 0.9),
            ("min_speed_change", 0.01), ("speed_change_period_divisor", 0.5), ("speed_change_range", 0.4)]);
        assert_eq!(g.colour(), Vec3::new(0.2, 0.7, 0.4), "phase 0: the base colour");
        g.step();
        let first = 0.01f64;
        assert!((g.phase - first).abs() < 1e-9, "first step from phase 0 is the minimum: {}", g.phase);
        g.step();
        let second = first + 0.01 + 0.4 * f64::from(K_BASE) * (0.5 * first).sin().abs();
        assert!((g.phase - second).abs() < 1e-6, "{} vs {second}", g.phase);
        let s = (0.5 * second).sin() as f32;
        let c = g.colour();
        assert!((c.x - (0.2 + 0.3 * s)).abs() < 1e-6 && c.y == 0.7 && (c.z - (0.4 + 0.9 * s)).abs() < 1e-6, "{c}");
        // A phase where the sine is negative: channels floor at 0.
        g.phase = std::f64::consts::PI * 3.0;
        assert_eq!(g.colour().x, 0.0, "0.2 - 0.3 floors at 0");
        assert_eq!(g.colour().z, 0.0);
    }

    #[test]
    fn the_phase_holds_while_out_of_view_and_follows_time_played() {
        let mut g = glow(&[("min_speed_change", 0.01), ("speed_change_range", 0.0)]);
        g.advance(1.0, true);
        assert_eq!(g.phase, 0.0, "the first frame only notes the cycle");
        g.advance(1.5, false);
        assert_eq!(g.phase, 0.0, "out of view: no step");
        g.advance(2.0, true);
        let cycles = (CYCLES_PER_SECOND * 0.5).round();
        assert!((g.phase - 0.01 * cycles).abs() < 1e-6, "{}", g.phase);
        let held = g.phase;
        g.advance(2.0, true);
        assert_eq!(g.phase, held, "no time played (paused): no step");
    }

    #[test]
    fn armada_one_lights_a_nebula_only_with_the_switch_on_and_a_zero_draw() {
        // Absent switch: on (the engine's own value); the install's config may set it off.
        assert!(a1_sheds_light(None, None, 0.7), "absent chance: every nebula");
        assert!(!a1_sheds_light(Some(0), None, 0.0), "switch off: none");
        assert!(!a1_sheds_light(Some(0), Some(1), 0.0));
        // Invented chance of one in four: only the draws that land on 0.
        assert!(a1_sheds_light(Some(1), Some(4), 0.1));
        assert!(!a1_sheds_light(Some(1), Some(4), 0.3));
        assert!(!a1_sheds_light(Some(2), Some(4), 0.99));
        assert!(a1_sheds_light(Some(1), Some(1), 0.99), "one in one: always");
        assert!(a1_sheds_light(Some(1), Some(-3), 0.5), "nonsense chance: the light (the original faults)");
    }

    #[test]
    fn a_nebula_without_its_light_lights_no_hull() {
        let (mut app, e) = scene(crate::render::profile::RenderProfile::Stock, false);
        app.world_mut().get_mut::<NebulaGlow>(e).unwrap().sheds_light = false;
        app.update();
        assert_eq!(app.world().resource::<NebulaLights>().0.pos.len(), 0);
    }

    #[test]
    fn k_comes_from_its_draw() {
        assert_eq!(NebulaGlow::from_keys(|_| None, 0.0, 1.0).k, K_BASE);
        assert!((NebulaGlow::from_keys(|_| None, 0.5, 1.0).k - (K_BASE + 0.5 * K_SPREAD)).abs() < 1e-6);
    }

    #[test]
    fn each_step_composes_the_rotation_by_its_axis_weights() {
        // Invented weights: only the first axis weight is set, so only the roll (about the front) turns.
        let mut g = glow(&[("min_speed_change", 0.1), ("speed_change_range", 0.0)]).with_axes([1.0, 0.0, 0.0], true);
        g.step();
        g.step();
        let want = Quat::from_rotation_z(0.2);
        assert!(g.tumble.angle_between(want) < 1e-5, "{:?}", g.tumble);
        // Weights scale the angle: half weight, half the turn; the pitch turns the other way in Bevy's mirrored z.
        let mut h = glow(&[("min_speed_change", 0.1), ("speed_change_range", 0.0)]).with_axes([0.0, 0.5, 0.0], true);
        h.step();
        assert!(h.tumble.angle_between(Quat::from_rotation_x(-0.05)) < 1e-5);
        // Later turns follow earlier ones in the nebula's own frame.
        let mut k = glow(&[("min_speed_change", 0.1), ("speed_change_range", 0.0)]).with_axes([0.3, 0.6, 0.9], true);
        k.step();
        k.step();
        let one = step_turn(0.1, Vec3::new(0.3, 0.6, 0.9));
        assert!(k.tumble.angle_between(one * one) < 1e-5);
    }

    /// The engine's rotation rows for pitch `p`, yaw `h`, roll `r` (right, up, front; engine coordinates).
    fn engine_rows(p: f32, h: f32, r: f32) -> [Vec3; 3] {
        let ((sp, cp), (sh, ch), (sr, cr)) = (p.sin_cos(), h.sin_cos(), r.sin_cos());
        [
            Vec3::new(sr * sh * sp + cr * ch, cp * sr, ch * sr * sp - cr * sh),
            Vec3::new(cr * sh * sp - ch * sr, cp * cr, sr * sh + cr * ch * sp),
            Vec3::new(cp * sh, -sp, cp * ch),
        ]
    }

    /// Engine rows (basis vectors) to a Bevy rotation, as `model_scene::to_bevy` maps a transform.
    fn rows_to_bevy(rows: [Vec3; 3]) -> Quat {
        let m = Mat3::from_cols(rows[0], rows[1], rows[2]);
        let s = Mat3::from_diagonal(Vec3::new(1.0, 1.0, -1.0));
        Quat::from_mat3(&(s * m * s))
    }

    #[test]
    fn the_step_turn_is_the_engines_yaw_pitch_roll_with_its_weights() {
        // Invented weights and step: pitch takes a1, yaw a2, roll a0.
        let (d, axes) = (0.4, Vec3::new(0.7, 0.2, 0.9));
        let want = rows_to_bevy(engine_rows(d * axes.y, d * axes.z, d * axes.x));
        assert!(step_turn(d, axes).angle_between(want) < 1e-5, "{:?} vs {want:?}", step_turn(d, axes));
        // Not the x, y, z order.
        let xyz = Quat::from_euler(EulerRot::XYZ, d * axes.y, d * axes.z, d * axes.x);
        assert!(step_turn(d, axes).angle_between(xyz) > 1e-2);
    }

    #[test]
    fn a_nebula_starts_facing_its_drawn_direction_with_a_level_right() {
        // Draws of one half give 0: a direction straight along the engine's front is no turn.
        assert!(start_orientation([0.5, 0.5, 0.0]).angle_between(Quat::IDENTITY) < 1e-5);
        // Straight up (engine y): the right is the x axis, the front (Bevy -z locally) points up.
        let up = start_orientation([0.5, 0.0, 0.5]);
        assert!((up * Vec3::NEG_Z - Vec3::Y).length() < 1e-5 && (up * Vec3::X - Vec3::X).length() < 1e-5, "{up:?}");
        // Invented draws: the front points along the normalised direction (z mirrored) and the right stays level.
        let q = start_orientation([0.1, 0.3, 0.8]);
        let dir = Vec3::new(0.8, 0.4, -0.6).normalize();
        assert!((q * Vec3::NEG_Z - Vec3::new(dir.x, dir.y, -dir.z)).length() < 1e-5);
        assert!((q * Vec3::X).y.abs() < 1e-6, "right is horizontal");
        assert!((q * Vec3::Y).y > 0.0, "up is up");
        assert!(q.is_normalized());
    }

    #[test]
    fn a_default_nebula_turns_slowly() {
        // The engine's defaults with the largest K: at most about 0.012 radians a step.
        let mut g = glow(&[]);
        g.k = K_BASE + K_SPREAD;
        let mut largest = 0.0f64;
        for _ in 0..2000 {
            let before = g.phase;
            g.step();
            largest = largest.max(g.phase - before);
        }
        assert!(largest > 0.011 && largest < 0.0125, "{largest}");
    }

    #[test]
    fn a_nebula_without_axis_weights_does_not_turn_but_its_phase_runs() {
        // Roots: the weights are drawn and not used.
        let mut g = glow(&[("min_speed_change", 0.1)]).with_axes([0.9, 0.4, 0.7], false);
        assert_eq!(g.axes, Vec3::ZERO);
        g.step();
        g.step();
        assert_eq!(g.tumble, Quat::IDENTITY);
        assert!(g.phase > 0.19, "the pulse's phase still steps: {}", g.phase);
    }

    #[test]
    fn axis_weights_follow_their_draws_and_are_the_same_for_the_same_draws() {
        let a = glow(&[]).with_axes([0.25, 0.5, 0.75], true);
        let b = glow(&[]).with_axes([0.25, 0.5, 0.75], true);
        assert_eq!(a.axes, Vec3::new(0.25, 0.5, 0.75));
        assert_eq!(a, b, "same draws, same nebula");
        assert_ne!(glow(&[]).with_axes([0.1, 0.5, 0.75], true).axes, a.axes);
    }

    #[test]
    fn neighbouring_ids_give_unrelated_seeds_and_the_same_id_the_same_seed() {
        assert_eq!(mix_seed(7), mix_seed(7));
        let (a, b, c) = (mix_seed(7), mix_seed(8), mix_seed(9));
        // Not an arithmetic run (consecutive ids must not give weights a constant apart).
        assert_ne!(b.wrapping_sub(a), c.wrapping_sub(b));
        assert_ne!(a >> 40, b >> 40);
    }

    #[test]
    fn the_tumble_holds_while_out_of_view() {
        let mut g = glow(&[("min_speed_change", 0.1)]).with_axes([1.0, 1.0, 1.0], true);
        g.advance(1.0, true);
        g.advance(2.0, false);
        assert_eq!((g.phase, g.tumble), (0.0, Quat::IDENTITY), "out of view: no step, no turn");
        g.advance(3.0, true);
        assert_ne!(g.tumble, Quat::IDENTITY);
    }

    #[test]
    fn the_update_turns_the_billboards_from_the_map_rotation() {
        let mut app = App::new();
        app.init_resource::<crate::render::hulls::HullView>().init_resource::<NebulaLights>().add_systems(Update, update);
        let base = Quat::from_rotation_y(0.3);
        let board = app.world_mut().spawn(Transform::from_rotation(base)).id();
        let mut g = glow(&[("min_speed_change", 0.1)]).with_axes([1.0, 0.0, 0.0], true);
        g.advance(1.0, true);
        g.advance(1.5, true);
        let turned = g.tumble;
        assert_ne!(turned, Quat::IDENTITY);
        app.world_mut().spawn((g, GlobalTransform::default(), Visibility::default(), TumbleTarget { entity: board, base }));
        app.update();
        let r = app.world().get::<Transform>(board).unwrap().rotation;
        assert!(r.angle_between(base * turned) < 1e-6);
    }

    /// A script's weights for a map nebula (by region) replace that nebula's own while they are kept, also
    /// on a nebula drawn again later; another region's nebula keeps its own; without them (a restart, a
    /// load) a nebula goes back to its own; the sim removing the region drops its weights.
    #[test]
    fn script_spins_reach_the_drawn_nebula_of_their_region_while_kept() {
        use crate::render::stock::nebula::MapRegion;
        let mut app = App::new();
        app.init_resource::<ScriptNebulaSpins>().add_systems(Update, apply_script_spins);
        let own = Vec3::new(0.2, 0.4, 0.6);
        let nebula = |app: &mut App, region: u32| {
            let board = app.world_mut().spawn(MapRegion(region)).id();
            app.world_mut().spawn((glow(&[]).with_axes([0.2, 0.4, 0.6], true), TumbleTarget { entity: board, base: Quat::IDENTITY })).id()
        };
        let axes = |app: &App, e: Entity| app.world().get::<NebulaGlow>(e).unwrap().axes;
        let (one, two) = (nebula(&mut app, 1), nebula(&mut app, 2));
        let script = Vec3::new(0.5, 0.0, 2.0);
        app.world_mut().resource_mut::<ScriptNebulaSpins>().0.extend([(1, script), (7, Vec3::ONE)]);
        app.update();
        assert_eq!((axes(&app, one), axes(&app, two)), (script, own));
        app.world_mut().despawn(one);
        let again = nebula(&mut app, 1);
        app.update();
        assert_eq!(axes(&app, again), script, "a nebula drawn again takes the kept weights");
        assert_eq!(app.world().resource::<ScriptNebulaSpins>().0.len(), 2, "kept, region 7 too");
        app.world_mut().resource_mut::<ScriptNebulaSpins>().0.clear();
        app.update();
        assert_eq!(axes(&app, again), own, "cleared: back to its own weights");

        // The sim removes region 1: its weights go.
        use sta_content::{ContentDb, MapDef, Region, RegionKind, RegionShape};
        use sta_sim::command::{Command, CommandKind, Edit, RegionEdit};
        use sta_sim::WorldSource;
        let db = std::sync::Arc::new(ContentDb::builder().unit(sta_content::UnitDef::new("m_haze", "nebula_obj")).build().unwrap());
        let mut map = MapDef::empty();
        let haze = Region { kind: RegionKind::Nebula, odf: "m_haze".into(), shape: RegionShape::Sphere { centre: sta_core::Vec3::ZERO, radius: sta_core::Fixed::from_int(100) } };
        map.regions = vec![haze.clone(), haze];
        let seat = sta_sim::setup::PlayerSetup { id: sta_core::PlayerId(0), team: sta_core::TeamId(0), race: "zeta".into(), control: sta_sim::setup::Control::Idle };
        let setup = sta_sim::setup::GameSetup { seed: 1, map: std::sync::Arc::new(map), content: db, players: vec![seat], options: Default::default() };
        let mut sim = sta_sim::Sim::from_setup(&setup);
        sim.step(&[Command { player: sta_core::PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(Edit::Region(RegionEdit::Remove(1))) }]);
        app.insert_resource(crate::sim_link::SimLink::new(Box::new(sim), Box::new(sta_sim::command::LocalRouter::new()), sta_core::PlayerId(0)));
        app.world_mut().resource_mut::<ScriptNebulaSpins>().0.extend([(0, script), (1, script)]);
        app.update();
        assert_eq!(app.world().resource::<ScriptNebulaSpins>().0.keys().copied().collect::<Vec<_>>(), [0], "region 1 is gone");
        // A unit the view has not shown yet (a loaded game's weights come before its first view): kept.
        app.world_mut().resource_mut::<ScriptNebulaSpins>().set(sta_sim::EntityId(42), script);
        app.update();
        assert_eq!(app.world().resource::<ScriptNebulaSpins>().1.len(), 1, "not shown yet: kept");
        // Shown, then gone: its weights go.
        app.world_mut().resource_mut::<ScriptNebulaSpins>().2.insert(sta_sim::EntityId(42));
        app.update();
        assert!(app.world().resource::<ScriptNebulaSpins>().1.is_empty(), "gone once shown: dropped");
        assert!(app.world().resource::<ScriptNebulaSpins>().2.is_empty());
    }

    /// The update steps the phase by time played: at twice the game speed a quarter second of frames
    /// is 15 cycles (not the 30 that half a second of game time would give), and a paused frame none.
    #[test]
    fn the_update_steps_by_time_played_not_game_time() {
        use crate::clock::{AnimClock, ClockMode};
        let mut app = App::new();
        app.init_resource::<NebulaLights>().init_resource::<crate::render::hulls::HullView>()
            .insert_resource(AnimClock::new(ClockMode::Wall, 0))
            .add_systems(Update, update);
        let nebula = app.world_mut().spawn((glow(&[("min_speed_change", 0.01), ("speed_change_range", 0.0)]), GlobalTransform::IDENTITY)).id();
        let phase = |app: &App| app.world().get::<NebulaGlow>(nebula).unwrap().phase;
        let frame = |app: &mut App, dt: f64| {
            let mut clock = app.world_mut().resource_mut::<AnimClock>();
            for _ in 0..clock.begin_frame(dt) {
                clock.ticked();
            }
            clock.end_frame();
            app.update();
        };
        app.world_mut().resource_mut::<AnimClock>().set_game_speed(2.0);
        frame(&mut app, 0.25);
        let first = phase(&app);
        frame(&mut app, 0.25);
        let cycles = (phase(&app) - first) / 0.01;
        assert!((cycles - 15.0).abs() < 1e-6, "{cycles} cycles");
        app.world_mut().resource_mut::<AnimClock>().set_paused(true);
        let held = phase(&app);
        frame(&mut app, 0.25);
        assert_eq!(phase(&app), held, "paused: no step");
    }

    /// While a mission script has the world paused (ticks go on, the game clock stands) the phase holds, and it goes on
    /// from there without catching up.
    #[test]
    fn the_phase_holds_while_a_script_has_the_world_paused() {
        use crate::clock::{AnimClock, ClockMode};
        use crate::sim_link::SimLink;
        struct Still;
        impl sta_sim::WorldSource for Still {
            sta_sim::stateless_source!();
            fn step(&mut self, _: &[sta_sim::command::Command]) -> sta_sim::TickOutput {
                sta_sim::TickOutput { view: self.view(), events: Vec::new() }
            }
            fn view(&self) -> std::sync::Arc<sta_sim::WorldView> {
                std::sync::Arc::default()
            }
        }
        let mut app = App::new();
        app.init_resource::<NebulaLights>().init_resource::<crate::render::hulls::HullView>()
            .insert_resource(AnimClock::new(ClockMode::Wall, 0))
            .insert_resource(SimLink::new(Box::new(Still), Box::new(sta_sim::command::LocalRouter::new()), sta_sim::PlayerId::BENCH))
            .add_systems(Update, update);
        let nebula = app.world_mut().spawn((glow(&[("min_speed_change", 0.01), ("speed_change_range", 0.0)]), GlobalTransform::IDENTITY)).id();
        let phase = |app: &App| app.world().get::<NebulaGlow>(nebula).unwrap().phase;
        // A quarter second of frames with one tick, whose game clock goes on or stands.
        let frame = |app: &mut App, paused: bool| {
            let mut link = app.world_mut().resource_mut::<SimLink>();
            let (tick, clock) = (link.curr().tick + 1, link.curr().clock + u64::from(!paused));
            link.feed(std::sync::Arc::new(sta_sim::WorldView { tick, clock, ..Default::default() }));
            let mut clock = app.world_mut().resource_mut::<AnimClock>();
            for _ in 0..clock.begin_frame(0.25) {
                clock.ticked();
            }
            clock.end_frame();
            app.update();
        };
        frame(&mut app, false);
        let first = phase(&app);
        frame(&mut app, false);
        assert!((phase(&app) - first - 0.15).abs() < 1e-6, "15 cycles");
        let held = phase(&app);
        for _ in 0..3 {
            frame(&mut app, true);
        }
        assert_eq!(phase(&app), held, "script pause: no step");
        frame(&mut app, false);
        assert!((phase(&app) - held - 0.15).abs() < 1e-6, "goes on where it stood");
    }

    /// A script-made nebula unit gets a turned pivot with the board fade, and a light that tumbles it: still
    /// without weights (Roots), turning once the script sets them.
    #[test]
    fn a_nebula_unit_gets_its_pivot_and_a_light_that_tumbles_it() {
        let mut app = App::new();
        app.init_resource::<ScriptNebulaSpins>().init_resource::<NebulaLights>().init_resource::<crate::render::hulls::HullView>()
            .add_systems(Update, (apply_script_spins, update).chain());
        let unit = app.world_mut().spawn((Transform::IDENTITY, GlobalTransform::IDENTITY)).id();
        let odf = sta_odf::Odf::default();
        let pivot = app.world_mut().run_system_once(move |mut c: Commands| attach_unit_nebula(&mut c, unit, sta_sim::EntityId(7), &odf, false)).unwrap();
        app.world_mut().flush();
        assert!(app.world().get::<crate::render::nebula::NebulaBoards>(pivot).is_some());
        assert_eq!(app.world().get::<ChildOf>(pivot).map(ChildOf::parent), Some(unit));
        let start = app.world().get::<Transform>(pivot).unwrap().rotation;
        let mut q = app.world_mut().query::<(&NebulaGlow, &TumbleTarget, &UnitNebula)>();
        let (g, t, u) = q.single(app.world()).unwrap();
        assert_eq!((g.axes, t.entity, t.base, u.0), (Vec3::ZERO, pivot, start, sta_sim::EntityId(7)));
        app.update();
        assert!(app.world().get::<Transform>(pivot).unwrap().rotation.angle_between(start) < 1e-5, "no weights: no turn");
        app.world_mut().resource_mut::<ScriptNebulaSpins>().set(sta_sim::EntityId(7), Vec3::new(0.0, 0.0, 1.0));
        app.update();
        // A test app has no clock: the phase steps by hand, as a drawn game cycle would.
        let mut q = app.world_mut().query::<&mut NebulaGlow>();
        let mut g = q.single_mut(app.world_mut()).unwrap();
        assert_eq!(g.axes, Vec3::new(0.0, 0.0, 1.0));
        g.step();
        app.update();
        assert!(app.world().get::<Transform>(pivot).unwrap().rotation.angle_between(start) > 1e-4, "the script's weights turn it");
    }

    /// A nebula unit a script made tumbles by the weights the script set on it, and by its own once they
    /// are cleared; a map nebula's weights do not reach it, nor its weights a map nebula.
    #[test]
    fn script_spins_reach_the_light_of_their_nebula_unit() {
        use crate::render::stock::nebula::MapRegion;
        let mut app = App::new();
        app.init_resource::<ScriptNebulaSpins>().add_systems(Update, apply_script_spins);
        let own = Vec3::ZERO;
        let unit = app.world_mut().spawn((glow(&[]).with_axes([0.2, 0.4, 0.6], false), UnitNebula(sta_sim::EntityId(5)))).id();
        let board = app.world_mut().spawn(MapRegion(5)).id();
        let map = app.world_mut().spawn((glow(&[]).with_axes([0.2, 0.4, 0.6], false), TumbleTarget { entity: board, base: Quat::IDENTITY })).id();
        let axes = |app: &App, e: Entity| app.world().get::<NebulaGlow>(e).unwrap().axes;
        let script = Vec3::new(0.0, 0.0, 0.3);
        app.world_mut().resource_mut::<ScriptNebulaSpins>().set(sta_sim::EntityId(5), script);
        app.update();
        assert_eq!((axes(&app, unit), axes(&app, map)), (script, own), "the unit's, not region 5's");
        app.world_mut().resource_mut::<ScriptNebulaSpins>().set(sta_sim::present::map_region_handle(5).unwrap(), Vec3::ONE);
        app.update();
        assert_eq!((axes(&app, unit), axes(&app, map)), (script, Vec3::ONE));
        app.world_mut().resource_mut::<ScriptNebulaSpins>().clear();
        app.update();
        assert_eq!((axes(&app, unit), axes(&app, map)), (own, own));
    }

    #[test]
    fn falloff_is_flat_then_linear_and_model_one_divides_by_distance() {
        // Invented start 30, range 20.
        assert_eq!(reaches(2, 1.0, 10.0, 30.0, 20.0), 1.0, "inside the start: full");
        assert_eq!(reaches(2, 0.5, 29.0, 30.0, 20.0), 0.5, "N.L");
        assert!((reaches(2, 1.0, 40.0, 30.0, 20.0) - 0.5).abs() < 1e-6, "halfway down the range");
        assert_eq!(reaches(2, 1.0, 50.0, 30.0, 20.0), 0.0, "at the reach: none");
        assert_eq!(reaches(2, -0.1, 10.0, 30.0, 20.0), 0.0, "facing away");
        assert!((reaches(1, 1.0, 10.0, 30.0, 20.0) - 0.1).abs() < 1e-6, "model 1: divided by d");
        assert!((reaches(1, 1.0, 40.0, 30.0, 20.0) - 0.5 / 40.0).abs() < 1e-6);
        assert_eq!(reaches(0, 1.0, 10.0, 30.0, 20.0), 0.0, "model 0: no light");
        assert_eq!(reaches(2, 1.0, 10.0, 0.0, 0.0), 0.0, "no reach");
    }

    fn scene(profile: crate::render::profile::RenderProfile, refit_light: bool) -> (App, Entity) {
        let mut app = App::new();
        let mut effects = crate::render::profile::ProfileEffects::default();
        effects.register_stock(crate::render::profile::Effect::Hulls);
        app.insert_resource(profile)
            .insert_resource(effects)
            .init_resource::<crate::render::hulls::HullView>()
            .init_resource::<NebulaLights>()
            .add_systems(Update, update);
        let mut g = glow(&[("red_glow", 0.3), ("green_glow", 0.6), ("blue_glow", 0.1), ("glow_falloff_start", 25.0), ("glow_falloff_range", 15.0)]);
        g.radius = 40.0;
        let at = GlobalTransform::from_xyz(5.0, 0.0, -7.0);
        let e = if refit_light {
            app.world_mut().spawn((g, at, Visibility::default(), PointLight::default())).id()
        } else {
            app.world_mut().spawn((g, at, Visibility::default())).id()
        };
        app.update();
        (app, e)
    }

    #[test]
    fn the_stock_look_lights_hulls_with_the_nebula_and_turns_the_refit_light_off() {
        let (app, e) = scene(crate::render::profile::RenderProfile::Stock, true);
        let lights = app.world().resource::<NebulaLights>().0.clone();
        assert_eq!(lights.pos.len(), 1);
        assert_eq!(lights.pos[0], Vec4::new(5.0, 0.0, -7.0, 25.0), "position and falloff start");
        assert_eq!(lights.col[0], Vec4::new(0.3, 0.6, 0.1, 15.0), "the glow colour as is, and the falloff range");
        assert_eq!(*app.world().get::<Visibility>(e).unwrap(), Visibility::Hidden, "Refit's light is off");
        // A nebula without Refit's light (no glow keys set) still lights in the Stock look.
        let (app, _) = scene(crate::render::profile::RenderProfile::Stock, false);
        assert_eq!(app.world().resource::<NebulaLights>().0.pos.len(), 1);
    }

    #[test]
    fn shot_and_object_lights_join_the_nebulae_and_none_is_left_out() {
        // Invented lights: the nebula of `scene` at (5, 0, -7), a shot light nearer the origin, an object light
        // further out.
        let (mut app, _) = scene(crate::render::profile::RenderProfile::Stock, false);
        let shot = StockPointLight { at: Vec3::new(1.0, 0.0, 0.0), colour: Vec3::new(0.0, 1.0, 0.0), falloff_start: 50.0, falloff_range: 5.0 };
        let object = StockPointLight { at: Vec3::new(0.0, 0.0, 30.0), colour: Vec3::new(1.0, 0.6, 0.0), falloff_start: 400.0, falloff_range: 700.0 };
        app.insert_resource(PointLights { shots: vec![shot], objects: vec![object], ..default() });
        app.update();
        let lights = app.world().resource::<NebulaLights>().0.clone();
        assert_eq!(lights.pos.len(), 3);
        assert_eq!(lights.pos[0].truncate(), Vec3::new(5.0, 0.0, -7.0), "the nebula");
        assert_eq!((lights.pos[1], lights.col[1]), (Vec4::new(0.0, 0.0, 30.0, 400.0), Vec4::new(1.0, 0.6, 0.0, 700.0)), "the object");
        assert_eq!((lights.pos[2], lights.col[2]), (Vec4::new(1.0, 0.0, 0.0, 50.0), Vec4::new(0.0, 1.0, 0.0, 5.0)), "the shot");
        // Many shots: all of them light, the same ones wherever the camera stands.
        let many: Vec<_> = (0..100).map(|i| StockPointLight { at: Vec3::new(i as f32, 0.0, 0.0), ..shot }).collect();
        app.insert_resource(PointLights { shots: many, objects: Vec::new(), ..default() });
        app.update();
        let lights = app.world().resource::<NebulaLights>().0.clone();
        assert_eq!(lights.pos.len(), 101, "every light");
        assert!((0..100).all(|i| lights.pos[1 + i].x == i as f32), "in their own order, not the camera's");
        // More than the buffer holds: the nebula and the first shots.
        let flood = vec![shot; 2 * MAX_LIGHTS];
        app.insert_resource(PointLights { shots: flood, objects: vec![object], ..default() });
        app.update();
        let lights = app.world().resource::<NebulaLights>().0.clone();
        assert_eq!(lights.pos.len(), MAX_LIGHTS);
        assert_eq!((lights.pos[0].x, lights.pos[1].z), (5.0, 30.0), "nebulae and objects first");
        // The Refit look takes none of them.
        let (mut app, _) = scene(crate::render::profile::RenderProfile::Refit, false);
        app.insert_resource(PointLights { shots: vec![shot], objects: vec![object], ..default() });
        app.update();
        assert_eq!(app.world().resource::<NebulaLights>().0.pos.len(), 0);
    }

    /// The lights the shader's `point_lights` walks at `at`, from the buffer's own bits.
    fn walked(buffer: &[[u32; 4]], at: Vec3) -> Vec<usize> {
        let f = |lane: usize| buffer[lane].map(f32::from_bits);
        let (head, grid) = (f(0), f(1));
        let cell = [((at.x - grid[0]) * grid[2]).floor(), ((at.z - grid[1]) * grid[3]).floor()];
        if head[0] < 0.5 || cell.iter().any(|c| *c < 0.0 || *c >= GRID_CELLS as f32) {
            return Vec::new();
        }
        let first = FIRST_CELL + (cell[1] as usize * GRID_CELLS + cell[0] as usize) * (CELL_WORDS / 4);
        (0..head[1] as usize * 32).filter(|i| buffer[first + i / 128][i / 32 % 4] >> (i % 32) & 1 == 1).collect()
    }

    /// Wherever a surface is, the grid names every light that reaches it, and it leaves far ones out.
    #[test]
    fn the_grid_names_every_light_that_reaches_a_place() {
        // Invented lights over a wide map: many small ones, some wide ones.
        let mut lights = StockNebulaLights::default();
        for i in 0..300u64 {
            let u = |n| unit_draw(77, i * 4 + n);
            let reach = if i % 50 == 0 { 900.0 } else { 20.0 + 80.0 * u(3) };
            assert!(lights.push(Vec4::new(6000.0 * u(0) - 3000.0, 50.0 * u(1), 6000.0 * u(2) - 3000.0, 0.7 * reach), Vec4::new(1.0, 1.0, 1.0, 0.3 * reach)));
        }
        let buffer = lights.to_buffer();
        assert_eq!(buffer.len(), BUFFER_VEC4S);
        let mut most = 0;
        for i in 0..2000u64 {
            let u = |n| unit_draw(5, i * 2 + n);
            // Half the places at a light, where the small ones reach.
            let at = if i % 2 == 0 { Vec3::new(7000.0 * u(0) - 3500.0, 0.0, 7000.0 * u(1) - 3500.0) } else { lights.pos[i as usize % 300].truncate() + Vec3::X * 15.0 * u(0) };
            let named = walked(&buffer, at);
            for (j, (p, c)) in lights.pos.iter().zip(&lights.col).enumerate() {
                if p.truncate().distance(at) < p.w + c.w {
                    assert!(named.contains(&j), "light {j} reaches {at}");
                }
            }
            most = most.max(named.len());
        }
        assert!(most > 1 && most <= MAX_CELL_LIGHTS, "a place walks only the lights near it: {most}");
        assert!(walked(&StockNebulaLights::default().to_buffer(), Vec3::ZERO).is_empty(), "no lights");
    }

    /// However many lights crowd one place, a pixel there walks at most [`MAX_CELL_LIGHTS`], the first in the lights'
    /// order; a place they do not reach is not touched by the bound.
    #[test]
    fn a_crowded_place_walks_a_bounded_number_of_lights_the_first_in_order() {
        // Invented lights: one far off that spreads the grid, then three times the bound in one spot.
        let mut lights = StockNebulaLights::default();
        assert!(lights.push(Vec4::new(4000.0, 0.0, 4000.0, 50.0), Vec4::new(1.0, 1.0, 1.0, 10.0)));
        for i in 0..3 * MAX_CELL_LIGHTS {
            assert!(lights.push(Vec4::new(i as f32 * 0.25, 0.0, 0.0, 50.0), Vec4::new(1.0, 1.0, 1.0, 10.0)));
        }
        let buffer = lights.to_buffer();
        let named = walked(&buffer, Vec3::new(5.0, 0.0, 0.0));
        assert_eq!(named, (1..=MAX_CELL_LIGHTS).collect::<Vec<_>>(), "the first of the crowd, in order");
        assert_eq!(walked(&buffer, Vec3::new(4000.0, 0.0, 4000.0)), [0], "the far light's own place");
        // No cell of the whole grid names more.
        for c in 0..GRID_CELLS * GRID_CELLS {
            let first = FIRST_CELL + c * (CELL_WORDS / 4);
            let bits: u32 = buffer[first..first + CELL_WORDS / 4].iter().flatten().map(|w| w.count_ones()).sum();
            assert!(bits as usize <= MAX_CELL_LIGHTS, "cell {c} names {bits}");
        }
    }

    #[test]
    fn a_light_without_reach_or_with_no_numbers_is_left_out() {
        let mut l = StockNebulaLights::default();
        assert!(l.push(Vec4::ZERO, Vec4::ONE.with_w(0.0)) && l.push(Vec4::new(f32::NAN, 0.0, 0.0, 5.0), Vec4::ONE) && l.push(Vec4::splat(1.0), Vec4::splat(f32::INFINITY)));
        assert!(l.pos.is_empty());
    }

    #[test]
    fn the_refit_look_keeps_its_own_light_and_takes_none_of_these() {
        let (app, e) = scene(crate::render::profile::RenderProfile::Refit, true);
        assert_eq!(app.world().resource::<NebulaLights>().0.pos.len(), 0);
        assert_eq!(*app.world().get::<Visibility>(e).unwrap(), Visibility::Inherited);
    }

    /// A Stock hull material carries its lighting model and binds the view's one shared light buffer.
    #[test]
    fn stock_hull_materials_take_their_model_and_the_shared_buffer() {
        use crate::render::hulls::{hull_material, HullPart};
        let mut buffers = Assets::<ShaderBuffer>::default();
        let mut view = crate::render::hulls::HullView::default();
        view.nebula_buffer = new_buffer(&mut buffers, &StockNebulaLights::default());
        let part = HullPart { stock: Some(crate::render::stock::hulls::StockLight { model: 1, diffuse: [1.0; 3], ..default() }), ..default() };
        let refit = hull_material(&StandardMaterial::default(), &part, &view);
        assert_eq!(refit.params.nmod.x, 0.0, "the Refit look writes no lighting model");
        view.set_stock(true);
        let stock = hull_material(&StandardMaterial::default(), &part, &view);
        assert_eq!(stock.params.nmod.x, 1.0);
        assert_eq!(stock.nebula, view.nebula_buffer, "every material binds the one buffer");
    }

    #[test]
    fn the_buffer_holds_the_count_the_grid_the_positions_and_the_colours() {
        let l = StockNebulaLights {
            pos: vec![Vec4::new(-60.0, 2.0, 0.0, 25.0), Vec4::new(1.0, 2.0, 3.0, 25.0)],
            col: vec![Vec4::new(0.1, 0.2, 0.3, 15.0), Vec4::new(0.5, 0.25, 0.0, 15.0)],
        };
        let b = l.to_buffer();
        let f = |lane: usize| b[lane].map(f32::from_bits);
        assert_eq!(b.len(), BUFFER_VEC4S);
        assert_eq!(f(0), [2.0, 1.0, 0.0, 0.0], "two lights, one word of bits");
        assert_eq!(f(1), [-100.0, -40.0, 32.0 / 141.0, 32.0 / 83.0], "from the lowest reach, 32 cells to the highest");
        assert_eq!(f(3), [1.0, 2.0, 3.0, 25.0]);
        assert_eq!(f(2 + MAX_LIGHTS + 1), [0.5, 0.25, 0.0, 15.0]);
    }

    /// A nebula out of sight is a last-seen copy: no light on hulls and no step of its phase, until it is seen again. One
    /// never seen lights nothing either.
    #[test]
    fn a_nebula_out_of_sight_lights_no_hull_and_its_phase_stands() {
        use crate::render::fog_objects::OutOfSight;
        let (mut app, light) = scene(crate::render::profile::RenderProfile::Stock, false);
        let gate = app.world_mut().spawn(Visibility::Inherited).id();
        // The puffs themselves are hidden where a gas volume stands in for them: that is not out of sight.
        let puffs = app.world_mut().spawn((Transform::default(), Visibility::Hidden, ChildOf(gate))).id();
        app.world_mut().entity_mut(light).insert(TumbleTarget { entity: puffs, base: Quat::IDENTITY });
        app.insert_resource(crate::clock::AnimClock::new(crate::clock::ClockMode::Wall, 0));
        let phase = |app: &App| app.world().get::<NebulaGlow>(light).unwrap().phase;
        let lit = |app: &mut App| {
            let mut clock = app.world_mut().resource_mut::<crate::clock::AnimClock>();
            for _ in 0..clock.begin_frame(0.25) {
                clock.ticked();
            }
            clock.end_frame();
            app.update();
            app.world().resource::<NebulaLights>().0.pos.len()
        };
        assert_eq!(lit(&mut app), 1, "in sight");
        app.world_mut().entity_mut(gate).insert(OutOfSight);
        let stood = phase(&app);
        assert_eq!(lit(&mut app), 0, "a last-seen copy");
        assert_eq!(phase(&app), stood, "its phase stands");
        app.world_mut().entity_mut(gate).remove::<OutOfSight>();
        assert_eq!(lit(&mut app), 1, "seen again");
        assert!(phase(&app) > stood, "and goes on");
        *app.world_mut().get_mut::<Visibility>(gate).unwrap() = Visibility::Hidden;
        assert_eq!(lit(&mut app), 0, "never seen");
    }

    /// A pulsing nebula rewrites the one shared buffer each step, never the hull materials.
    #[test]
    fn a_pulse_rewrites_the_shared_buffer_and_no_material() {
        use crate::render::hulls::HullMaterial;
        let mut app = App::new();
        let mut effects = crate::render::profile::ProfileEffects::default();
        effects.register_stock(crate::render::profile::Effect::Hulls);
        app.insert_resource(crate::render::profile::RenderProfile::Stock)
            .insert_resource(effects)
            .init_resource::<crate::render::hulls::HullView>()
            .init_resource::<NebulaLights>()
            .init_resource::<Assets<ShaderBuffer>>()
            .init_resource::<Assets<HullMaterial>>()
            .add_systems(Update, update);
        let mut g = glow(&[("red_glow", 0.3), ("red_glow_range", 0.2), ("min_speed_change", 0.5)]);
        g.radius = 40.0;
        let e = app.world_mut().spawn((g, GlobalTransform::from_xyz(5.0, 0.0, -7.0))).id();
        app.update();
        let handle = app.world().resource::<crate::render::hulls::HullView>().nebula_buffer.clone();
        assert!(app.world().resource::<Assets<ShaderBuffer>>().get(&handle).is_some(), "the buffer is made once");
        for step in 0..3 {
            app.world_mut().get_mut::<NebulaGlow>(e).unwrap().step();
            app.update();
            assert!(!app.world().is_resource_changed::<Assets<HullMaterial>>(), "step {step}: no material written");
            assert_eq!(app.world().resource::<crate::render::hulls::HullView>().nebula_buffer, handle, "the same buffer");
            let lights = app.world().resource::<NebulaLights>().0.clone();
            let data = app.world().resource::<Assets<ShaderBuffer>>().get(&handle).unwrap().cast_slice::<[u32; 4]>().unwrap().to_vec();
            assert_eq!(data, lights.to_buffer(), "step {step}: the buffer holds this frame's lights");
        }
    }

    /// The shader carries the same rule as [`reaches`].
    #[test]
    fn the_hull_shader_applies_the_nebula_lights() {
        let shader = include_str!("../hulls.wesl").split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(shader.contains("fn nebula_light("), "the stock branch has the nebula light");
        assert!(shader.contains("if model < 1.5 { f = f / d; }"), "model 1 divides by the distance");
        assert!(shader.contains("dif += point_lights(n, wp) * relief;"), "added with the directional lights");
        assert!(shader.contains("sum += nebula_light(n, wp, i32(w * 32u + firstTrailingBit(bits)));"), "every light of the cell");
        // The buffer's lengths are the shader's.
        assert!(shader.contains(&format!("pos: array<vec4<f32>, {MAX_LIGHTS}>")) && shader.contains(&format!("col: array<vec4<f32>, {MAX_LIGHTS}>")));
        assert!(shader.contains(&format!("cells: array<array<vec4<u32>, {}>, {}>", CELL_WORDS / 4, GRID_CELLS * GRID_CELLS)));
        assert!(shader.contains(&format!("const LIGHT_GRID: i32 = {GRID_CELLS};")));
        // The walk is bounded for every pixel, whatever the buffer holds.
        assert!(shader.contains(&format!("const LIGHT_CELL_MAX: i32 = {MAX_CELL_LIGHTS};")) && shader.contains(&format!("const LIGHT_CELL_WORDS: u32 = {CELL_WORDS}u;")));
        assert!(shader.contains("w < min(u32(nebula.head.y), LIGHT_CELL_WORDS)") && shader.contains("while bits != 0u && left > 0 {") && shader.contains("left -= 1;"));
    }
}
