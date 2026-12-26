//! The sparks of a damaged ship system (`<system>SparkTime`), every profile and look.
//!
//! The rules and their grades (read from the executable, static, in Armada I, Armada II and the Fleet Operations and
//! Roots engines, which run the same code; nothing here is measured):
//!
//! - **When.** While a system is below its full hit points and its crew repairs it, a timer runs on game time. Each
//!   time it passes the system's `<system>SparkTime` it drops back by that period (the remainder stays) and one spark
//!   appears. A long frame that passes several periods still raises one. The period defaults to
//!   [`DEFAULT_SPARK_TIME`] when the unit's ODF leaves the key out. The timer is kept while the system is whole again
//!   and resumes where it stopped.
//! - **Which systems.** A system switched off or held off for a while (a special weapon's timed disable) does not
//!   spark; a destroyed one does until it is whole, as the crew keeps repairing it. A unit whose crew has fallen under one (STA64's
//!   derelict latch) does not: the original runs no crew repair then (the flag it tests is read as the derelict
//!   one, inferred).
//! - **Where.** At one of the system's own `<system>TargetHardpoints`, picked at random among those the model has; the
//!   spark hangs on that node and follows it. A system whose model has none of its listed nodes draws none.
//! - **Look.** One node particle of a fixed sprite name ([`REPAIR_SPARK_SPRITE`]), white, half size
//!   [`REPAIR_SPARK_SIZE_FACTOR`] times the unit's bounding radius ([`stock_flares::spark_radius`]; no floor, unlike a
//!   hull hit's spark), living
//!   [`stock_flares::SPARK_LIFE`] seconds. It takes a slot of the shared cap of [`NodeParticles`] like every other
//!   node particle, and is drawn only while its unit is. No sound.
//! - **Play.** None: the timer feeds nothing else in the original, so STA64 keeps it on the client.
//!
//! STA64's own choices, marked INTERIM where the original differs:
//! - A period at or below zero draws no spark. The original never leaves its remainder loop then (it hangs); no shipped
//!   ODF sets one.
//! - The sparks end when the passive crew repair (`sta_sim` `repair/passive.rs`, Armada I and the Armada II family)
//!   has mended the system; no separate rule. Native has no passive repair, so there a damaged system sparks until a
//!   yard or a repair ship mends it.
//! - INTERIM: under a Fleet Operations cloak the crew mends the shield generator between two steps of its disable
//!   timer, and the original sparks; the view says "disabled" all the while, so STA64 draws none.
//! - INTERIM: a script's `CraftCanRepair(false)` stops the original's sparks with the crew repair; the view does not
//!   carry that switch, so they go on. A yard's or a repair ship's repair advances the original's timer by its own
//!   step (faster or slower than game time) and sparks also under that switch; STA64 runs the timer on game time.
//! - INTERIM: the random pick is a hash of the unit, the tick and the system, not the original's random stream.

use std::collections::BTreeMap;

use bevy::prelude::*;
use sta_content::{ContentDb, UnitDef};
use sta_sim::appearance::SystemAppearance;
use sta_sim::{EntityId, Fixed, TICK_HZ};

use super::stock_flares::{self, Anchor, Flare, FlareKind, NodeParticles};
use super::stock_shots::ShotSprites;
use crate::app::GameSet;
use crate::clock::AnimClock;
use crate::render::units::SelectRadius;
use crate::sim_link::{ContentRes, SimEntities, SimLink};

/// The sprite-table name of a repair spark. No data key names it; every engine uses this fixed name (read from the
/// executable, static). A mod's sprite table may define it.
pub const REPAIR_SPARK_SPRITE: &str = "xspark";
/// A repair spark's half size is this share of the unit's radius (read from the executable, static).
pub const REPAIR_SPARK_SIZE_FACTOR: f32 = 0.14;
/// Seconds between a damaged system's sparks when its ODF leaves `<system>SparkTime` out (read from the executable,
/// static: the craft class defaults of Armada I and Armada II).
pub const DEFAULT_SPARK_TIME: f32 = 0.5;

/// Seconds between the sparks of system `n` (in [`UnitDef::system_hit_points`] order) of `def`; `None` for a period
/// at or below zero (STA64's own: the original hangs).
pub fn spark_period(def: &UnitDef, n: usize) -> Option<f32> {
    let period = def.stats.system_spark_time.get(n).copied().flatten().map_or(DEFAULT_SPARK_TIME, Fixed::to_f32);
    (period > 0.0).then_some(period)
}

/// Whether the crew's repair, and so the timer, runs on a system: below its full hit points, and neither switched off
/// nor disabled for a time (`held`, its bit in the view's `held_systems`). A system that is off only until it is whole,
/// after a hit destroyed it or something had it off, is under repair.
pub fn repairing(system: &SystemAppearance, held: bool) -> bool {
    let [now, max] = system.health;
    now < max && !held
}

/// Run `timer` on by `dt` seconds; true when it passes `period`, which it then drops back by, whole periods at a time,
/// until it is no more than one period (the original's remainder loop: one spark however many periods passed).
pub fn advance(timer: &mut f32, dt: f32, period: f32) -> bool {
    *timer += dt.max(0.0);
    if *timer <= period {
        return false;
    }
    *timer -= period * ((*timer / period).ceil() - 1.0).max(1.0);
    true
}

/// Whether a unit's crew is under one: the derelict latch, which stops the crew's repair.
fn derelict(crew: Option<[Fixed; 2]>) -> bool {
    crew.is_some_and(|[now, _]| now < Fixed::ONE)
}

/// The timers of every damaged system, by unit and system slot, in seconds; and the game time last seen.
#[derive(Resource, Default, Debug)]
pub struct RepairSparkTimers {
    timers: BTreeMap<(EntityId, u8), f32>,
    last: Option<f64>,
}

/// A match or mission starting or ending: the next sim's ids begin again.
fn forget(mut timers: ResMut<RepairSparkTimers>) {
    *timers = RepairSparkTimers::default();
}

/// The model node of unit `root` named `name`, if its model has it.
fn find_node(root: Entity, name: &str, children: &Query<&Children>, names: &Query<&Name>) -> Option<Entity> {
    children.iter_descendants(root).find(|e| names.get(*e).is_ok_and(|n| n.as_str().eq_ignore_ascii_case(name.trim())))
}

/// The nodes of system `n`'s target hardpoints that the model under `root` has, in the order the ODF lists them.
fn system_nodes(def: &UnitDef, n: usize, root: Entity, children: &Query<&Children>, names: &Query<&Name>) -> Vec<Entity> {
    def.stats.system_target_hardpoints[n].iter().filter(|s| !s.trim().is_empty()).filter_map(|s| find_node(root, s, children, names)).collect()
}

#[allow(clippy::too_many_arguments)]
fn emit_repair_sparks(
    mut cmds: Commands,
    link: Res<SimLink>,
    content: Res<ContentRes>,
    clock: Res<AnimClock>,
    sprites: Option<Res<ShotSprites>>,
    store: Option<ResMut<NodeParticles>>,
    ents: Option<Res<SimEntities>>,
    radii: Query<(&SelectRadius, Option<&super::impacts::ShieldHull>)>,
    children: Query<&Children>,
    names: Query<&Name>,
    mut timers: ResMut<RepairSparkTimers>,
    mut logged: Local<bool>,
) {
    let now = clock.now();
    let dt = timers.last.map_or(0.0, |last| (now - last).max(0.0)) as f32;
    timers.last = Some(now);
    let view = link.curr();
    timers.timers.retain(|(id, _), _| view.unit(*id).is_some());
    let db: &ContentDb = &content.0;
    let (Some(sprites), Some(mut store)) = (sprites, store) else { return };
    let tick = (now * f64::from(TICK_HZ)) as u64;
    for (id, systems) in &view.appearance.systems {
        let Some(unit) = view.unit(*id) else { continue };
        let Some(def) = db.unit(unit.def) else { continue };
        if derelict(unit.crew) {
            continue;
        }
        let held = view.attrs.held_systems.binary_search_by_key(id, |r| r.0).map_or(0, |i| view.attrs.held_systems[i].1);
        for (n, system) in systems.iter().enumerate() {
            let (Some(system), Some(period)) = (system, spark_period(def, n)) else { continue };
            if !repairing(system, held & (1 << n) != 0) {
                continue;
            }
            let timer = timers.timers.entry((*id, n as u8)).or_insert(0.0);
            if !advance(timer, dt, period) {
                continue;
            }
            let Some(root) = ents.as_ref().and_then(|m| m.0.get(id)).copied() else { continue };
            let nodes = system_nodes(def, n, root, &children, &names);
            if nodes.is_empty() {
                continue;
            }
            if sprites.get(REPAIR_SPARK_SPRITE).is_none() {
                if !std::mem::replace(&mut *logged, true) {
                    warn!("Repair sparks: the mounted sprite table does not define the repair spark; nothing is drawn");
                }
                continue;
            }
            let pick = super::impacts::rand(*id, tick, n as u8, 70);
            let node = nodes[((pick * nodes.len() as f32) as usize).min(nodes.len() - 1)];
            let radius = radii.get(root).map_or(super::impacts::DEFAULT_RADIUS, |(r, hull)| {
                stock_flares::spark_radius(db.profile(), hull.copied(), r.0)
            });
            store.spawn(
                &mut cmds,
                Flare {
                    kind: FlareKind::RepairSpark,
                    object: *id,
                    sprite: REPAIR_SPARK_SPRITE.to_owned(),
                    half: radius * REPAIR_SPARK_SIZE_FACTOR,
                    colour: Vec3::ONE,
                    born: now * f64::from(TICK_HZ),
                    life: stock_flares::SPARK_LIFE * TICK_HZ as f32,
                    anchor: Anchor::Node(Some(node)),
                    at: Vec3::ZERO,
                    shown: false,
                },
            );
        }
    }
}

#[cfg(test)]
#[path = "repair_sparks_tests.rs"]
mod tests;

/// Runs the sparks of damaged systems.
pub struct RepairSparksPlugin;

impl Plugin for RepairSparksPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<RepairSparkTimers>();
        app.add_systems(OnEnter(crate::app::AppState::Loading), forget).add_systems(OnExit(crate::app::AppState::InGame), forget);
        app.add_systems(
            Update,
            emit_repair_sparks
                .in_set(GameSet::Interpolate)
                .distributive_run_if(resource_exists::<SimLink>)
                .distributive_run_if(resource_exists::<ContentRes>),
        );
    }
}
