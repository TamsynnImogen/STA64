//! The shockwave rings special weapons build (#1989): the area-effect cannons' waves (`waveEffect`, `waveName`,
//! `waveRange`), the ranged object affectors' pulses (`wave_Effect`), the nebula flux's wave where it lands
//! (`wave_name`) and the repulsion wave's arc (`explosionRadius`). Which class builds which wave, where, when and at
//! what radius is content's ([`sta_content::special_wave`], read from the executables, static); the ring is drawn as
//! any shockwave ([`super::stock_explosions`]: its shape, growth, fade and end). Presentation only, under every look.
//!
//! - **Fire.** At the shooter's last seen place when the sim reports the shot (`SimEvent::Fired`).
//! - **Toward.** As fire, turned in the plane toward the aim (a point, else the target unit, else the shooter's
//!   heading), as the sim turns the push.
//! - **Impact.** At the aimed point, once the shot has flown there: the flat distance at the weapon's shot speed,
//!   rounded up to whole ticks, as the sim's flight.
//! - **Pulse.** While the sim shows the special switched on: at once, then every `timeBetween`.
//!
//! A shooter the client does not draw (fog, never seen) builds no wave here (STA64's rule, as for hits and
//! explosions: nothing happens at a place the player cannot see).

use std::collections::BTreeMap;

use bevy::prelude::*;
use sta_content::special_wave::WaveWhen;
use sta_content::{ContentDb, ContentKey, ShockwaveDef};
use sta_sim::command::Target;
use sta_sim::{EntityId, SimEvent, TICK_HZ, Tick};

use super::impacts::Seen;
use super::stock_explosions::StockRing;
use crate::app::GameSet;
use crate::clock::AnimClock;
use crate::render::units::to_bevy;
use crate::sim_link::{ContentRes, SimLink, SimMsg};

/// One wave to build: where, turned how, its definition and radius, and the ticks until it is built.
#[derive(Debug, Clone, PartialEq)]
pub struct WaveSpawn {
    pub at: Vec3,
    pub rotation: Quat,
    pub wave: ShockwaveDef,
    pub radius: f32,
    pub delay: Tick,
}

/// The wave weapon `weapon` builds when it fires at `target` from `shooter` (place and heading, render space), or
/// none: no wave, a pulse (switched on, not fired), or a wave definition that did not resolve. `place_of` gives a target
/// unit's place.
pub fn fire_wave(db: &ContentDb, weapon: ContentKey, target: &Target, shooter: (Vec3, Vec3), place_of: impl Fn(EntityId) -> Option<Vec3>) -> Option<WaveSpawn> {
    let w = db.weapon(weapon)?;
    let special = w.special_wave.as_ref()?;
    let wave = db.explosions().shockwave(&special.wave)?.clone();
    let radius = special.radius.to_f32();
    let (pos, heading) = shooter;
    let aim = match target {
        Target::Point(p) => Some(to_bevy(p.to_f32())),
        Target::Entity(id) => place_of(*id),
        _ => None,
    };
    let spawn = |at, rotation, delay| Some(WaveSpawn { at, rotation, wave: wave.clone(), radius, delay });
    match special.when {
        WaveWhen::Fire => spawn(pos, Quat::IDENTITY, 0),
        WaveWhen::FireToward => {
            let dir = aim.map(|a| Vec3::new(a.x - pos.x, 0.0, a.z - pos.z)).filter(|d| d.length_squared() > 1e-6).unwrap_or(heading);
            spawn(pos, Quat::from_rotation_y(dir.x.atan2(dir.z)), 0)
        }
        WaveWhen::Impact => {
            let Target::Point(_) = target else { return None };
            let at = aim?;
            spawn(at, Quat::IDENTITY, travel_ticks(pos, at, w.shot_speed.to_f32()))
        }
        WaveWhen::Pulse(_) => None,
    }
}

/// Ticks a shot takes over the flat distance from `from` to `to` at `speed` units a second, rounded up; zero without a
/// speed (the sim's flight to a point).
pub fn travel_ticks(from: Vec3, to: Vec3, speed: f32) -> Tick {
    if speed <= 0.0 {
        return 0;
    }
    let distance = Vec2::new(to.x - from.x, to.z - from.z).length();
    (distance * TICK_HZ as f32 / speed).ceil() as Tick
}

/// A pulse at tick `now` for a special switched on whose next pulse is `next` (none: just switched on): whether to
/// build a wave now, and the next pulse.
pub fn pulse(next: Option<Tick>, now: Tick, every: Tick) -> (bool, Tick) {
    let every = every.max(1);
    match next {
        None => (true, now + every),
        Some(next) if now >= next => (true, now + every - (now - next) % every),
        Some(next) => (false, next),
    }
}

/// The ticks between a ranged affector's pulses in `db`'s game, for its `timeBetween` of `every` ticks (Roots beats
/// a little early, [`sta_sim::specials::affector_pulse_period`]).
pub fn pulse_beat(db: &ContentDb, every: Tick) -> Tick {
    sta_sim::specials::affector_pulse_period(db.profile(), every)
}

/// Waves waiting for their shot to land, and the next pulse of each switched-on special.
#[derive(Resource, Default)]
pub struct WaveSchedule {
    pending: Vec<(Tick, EntityId, WaveSpawn)>,
    pulses: BTreeMap<(EntityId, u8), Tick>,
}

fn spawn_ring(cmds: &mut Commands, clock: &AnimClock, source: EntityId, w: WaveSpawn) {
    cmds.spawn((
        StockRing { unit: source, born: clock.now() * TICK_HZ as f64, radius: w.radius, wave: w.wave, visuals: false },
        Transform::from_translation(w.at).with_rotation(w.rotation),
        Visibility::default(),
    ));
}

#[allow(clippy::too_many_arguments)]
fn special_waves(
    mut cmds: Commands,
    mut msgs: MessageReader<SimMsg>,
    clock: Res<AnimClock>,
    content: Option<Res<ContentRes>>,
    link: Res<SimLink>,
    seen: Res<Seen>,
    mut schedule: ResMut<WaveSchedule>,
) {
    let Some(db) = content.as_ref().map(|c| &*c.0) else {
        msgs.clear();
        return;
    };
    let now = clock.tick();
    for SimMsg(ev) in msgs.read() {
        let SimEvent::Fired { shooter, weapon, target, .. } = ev else { continue };
        let Some(place) = seen.place(*shooter) else { continue };
        let Some(w) = fire_wave(db, *weapon, target, place, |id| seen.place(id).map(|p| p.0)) else { continue };
        if w.delay == 0 {
            spawn_ring(&mut cmds, &clock, *shooter, w);
        } else {
            schedule.pending.push((now + w.delay, *shooter, w));
        }
    }
    let (due, waiting): (Vec<_>, Vec<_>) = std::mem::take(&mut schedule.pending).into_iter().partition(|(at, ..)| *at <= now);
    schedule.pending = waiting;
    for (_, source, w) in due {
        spawn_ring(&mut cmds, &clock, source, w);
    }
    // The pulses: every special the view shows switched on whose weapon pulses a wave.
    let view = link.curr();
    let mut pulses = BTreeMap::new();
    for &(id, slot) in &view.a1_specials.active {
        let Some(def) = view.unit(id).and_then(|u| db.unit(u.def)) else { continue };
        let Some((_, _, weapon)) = sta_sim::specials::specials_indexed_in_view(db, def, view, id).nth(usize::from(slot)) else { continue };
        let Some(WaveWhen::Pulse(every)) = weapon.special_wave.as_ref().map(|w| w.when) else { continue };
        let (fire, next) = pulse(schedule.pulses.get(&(id, slot)).copied(), now, pulse_beat(db, every));
        pulses.insert((id, slot), next);
        if fire
            && let Some(place) = seen.place(id)
            && let Some(special) = weapon.special_wave.as_ref()
            && let Some(wave) = db.explosions().shockwave(&special.wave)
        {
            let w = WaveSpawn { at: place.0, rotation: Quat::IDENTITY, wave: wave.clone(), radius: special.radius.to_f32(), delay: 0 };
            spawn_ring(&mut cmds, &clock, id, w);
        }
    }
    schedule.pulses = pulses;
}

/// A mission or match starting or ending: nothing waits any more.
fn forget(mut schedule: ResMut<WaveSchedule>) {
    *schedule = WaveSchedule::default();
}

pub struct SpecialWavesPlugin;

impl Plugin for SpecialWavesPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<WaveSchedule>()
            .add_systems(OnEnter(crate::app::AppState::Loading), forget)
            .add_systems(OnExit(crate::app::AppState::InGame), forget)
            .add_systems(
                Update,
                special_waves
                    .after(super::impacts::spawn_impacts)
                    .before(super::stock_explosions::update_rings)
                    .in_set(GameSet::Interpolate)
                    .run_if(resource_exists::<SimLink>),
            );
    }
}

#[cfg(test)]
#[path = "stock_special_waves_tests.rs"]
mod tests;
