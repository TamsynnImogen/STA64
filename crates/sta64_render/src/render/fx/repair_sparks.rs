//! The sparks of a damaged ship system (`<system>SparkTime`), every profile and look.
//!
//! The rules and their grades (read from the executable, static, in Armada I, Armada II and the Fleet Operations and
//! Roots engines, which run the same code; nothing here is measured):
//!
//! - **When.** While a system is under repair, a timer runs on game time. Each time it passes the system's
//!   `<system>SparkTime` it drops back by that period (the remainder stays) and one spark appears. A long frame that passes several periods still raises one. The period defaults to
//!   [`DEFAULT_SPARK_TIME`] when the unit's ODF leaves the key out. The timer is kept while the system is whole again
//!   and resumes where it stopped.
//! - **Which systems.** Those someone works on, as the view lists them (`AttrsView::mending_systems`): the crew's repair,
//!   a yard's and a repair ship's are one routine in the original, which raises the spark. So a destroyed system sparks
//!   until it is whole; one a script or a timed effect holds off, destroyed or not, does not, nor does any on a derelict or
//!   under a script's `CraftCanRepair(false)` unless a yard or a repair ship is at work. Under a Fleet Operations cloak the
//!   crew works on the shield generator between two steps of its disable timer, so a damaged one sparks.
//! - **Where.** At one of the system's own `<system>TargetHardpoints`, picked at random among those the model has; the
//!   spark hangs on that node and follows it. A system whose model has none of its listed nodes draws none.
//! - **Look.** One node particle of a fixed sprite name ([`REPAIR_SPARK_SPRITE`]), white, half size
//!   [`REPAIR_SPARK_SIZE_FACTOR`] times the unit's bounding radius ([`stock_flares::spark_radius`]; no floor, unlike a
//!   hull hit's spark), living
//!   [`stock_flares::SPARK_LIFE`] seconds. It takes a slot of the shared cap of [`NodeParticles`] like every other
//!   node particle, and is drawn only while its unit is. No sound.
//! - **A yard's pace.** A yard's repair hands the same routine its own step, 100 times game time, and a repair ship's
//!   beam 100 times `repairRate`; the timer runs by those too, so a served craft sparks at most once a system each
//!   simulation tick (`AttrsView::service_pace`).
//! - **Play.** None: the timer feeds nothing else in the original, so STA64 keeps it on the client.
//!
//! STA64's own choices, marked INTERIM where the original differs:
//! - A period at or below zero draws no spark. The original never leaves its remainder loop then (it hangs); no shipped
//!   ODF sets one.
//! - Native's crew repairs nothing, so there a system sparks only at a yard or in a repair ship's beam.
//! - INTERIM: a served craft's timer steps once a simulation tick; how often the original's yard step runs is not
//!   measured.
//! - INTERIM: the random pick is a hash of the unit, the tick and the system, not the original's random stream.

use std::collections::BTreeMap;

use bevy::prelude::*;
use sta_content::{ContentDb, UnitDef};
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

/// The timers of every damaged system, by unit and system slot, in seconds; and the game time last seen.
#[derive(Resource, Default, Debug)]
pub struct RepairSparkTimers {
    timers: BTreeMap<(EntityId, u8), f32>,
    last: Option<f64>,
    last_tick: u64,
}

/// A match or mission starting or ending: the next sim's ids begin again.
fn forget(mut timers: ResMut<RepairSparkTimers>) {
    *timers = RepairSparkTimers::default();
}

/// The model node of unit `root` named `name`, if its model has it.
fn find_node(profile: sta_content::Profile, root: Entity, name: &str, children: &Query<&Children>, names: &Query<(&Name, Option<&crate::render::appearance::ModelNode>)>) -> Option<Entity> {
    crate::render::named_node::find(Some(profile), root, name.trim(), children, names)
}

/// The nodes of system `n`'s target hardpoints that the model under `root` has, in the order the ODF lists them.
fn system_nodes(profile: sta_content::Profile, def: &UnitDef, n: usize, root: Entity, children: &Query<&Children>, names: &Query<(&Name, Option<&crate::render::appearance::ModelNode>)>) -> Vec<Entity> {
    def.stats.system_target_hardpoints[n].iter().filter(|s| !s.trim().is_empty()).filter_map(|s| find_node(profile, root, s, children, names)).collect()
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
    names: Query<(&Name, Option<&crate::render::appearance::ModelNode>)>,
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
    let ticks = tick.saturating_sub(std::mem::replace(&mut timers.last_tick, tick));
    for &(id, mending) in &view.attrs.mending_systems {
        let Some(unit) = view.unit(id) else { continue };
        let Some(def) = db.unit(unit.def) else { continue };
        let pace = view.attrs.service_pace.iter().find(|row| row.0 == id).map(|row| row.1.to_f32());
        // A yard's or repair ship's step, whole ticks at a time; with the crew's own game time.
        let dt = pace.map_or(dt, |pace| ticks as f32 / TICK_HZ as f32 * (1.0 + pace));
        for n in (0..def.system_hit_points.len()).filter(|&n| mending & (1u8 << n) != 0) {
            let Some(period) = spark_period(def, n) else { continue };
            let timer = timers.timers.entry((id, n as u8)).or_insert(0.0);
            if !advance(timer, dt, period) {
                continue;
            }
            let Some(root) = ents.as_ref().and_then(|m| m.0.get(&id)).copied() else { continue };
            let nodes = system_nodes(content.0.profile(), def, n, root, &children, &names);
            if nodes.is_empty() {
                continue;
            }
            if sprites.get(REPAIR_SPARK_SPRITE).is_none() {
                if !std::mem::replace(&mut *logged, true) {
                    warn!("Repair sparks: the mounted sprite table does not define the repair spark; nothing is drawn");
                }
                continue;
            }
            let pick = super::impacts::rand(id, tick, n as u8, 70);
            let node = nodes[((pick * nodes.len() as f32) as usize).min(nodes.len() - 1)];
            let radius = radii.get(root).map_or(super::impacts::DEFAULT_RADIUS, |(r, hull)| {
                stock_flares::spark_radius(db.profile(), hull.copied(), r.0)
            });
            store.spawn(
                &mut cmds,
                Flare {
                    kind: FlareKind::RepairSpark,
                    object: id,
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
