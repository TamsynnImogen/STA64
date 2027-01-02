//! The repulsion wave, the flux wave's catch and tumble, a nebula's `clearEffects` and orders at planets.
//! On authored data only (every name and value invented).

use std::sync::Arc;

use sta_content::stock_special::{ModelScale, PushWave, StockSpecial};
use sta_content::{A2Effect, A2SpecialDef, A2Target, ContentDb, DefRef, Hardpoint, MapDef, MoveStats, PlanetRole, Profile, UnitDef, WeaponDef, WeaponKind};
use sta_core::{EntityId, Fixed, PlayerId, TICK_HZ, TeamId, Vec3};

use crate::command::{Command, CommandKind, Edit, Order, Subsystem, Target};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, SimEvent, WorldSource};

const ORIGINALS: [Profile; 5] = [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];
const A2_FAMILY: [Profile; 4] = [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];
/// How long the wave holds engines, in ticks.
const HOLD: u64 = 45;

fn n(v: i32) -> Fixed {
    Fixed::from_int(v)
}

fn at(x: i32, z: i32) -> Vec3 {
    Vec3 { x: n(x), y: Fixed::ZERO, z: n(z) }
}

fn ship(name: &str, mounts: &[&str]) -> UnitDef {
    let mut u = UnitDef::new(name, "craft");
    u.hardpoints = mounts.iter().map(|&name| Hardpoint { weapon: DefRef::new(name), node: "hp01".into(), arc: None }).collect();
    u.movement = MoveStats::from_f32(100.0, 1.5, 1.6, 1.6, 0.3);
    u.hull = n(1000);
    u.crew = n(40);
    u.special_energy_max = n(500);
    u.system_hit_points = [n(1000); 5];
    u.sensor = n(2000);
    u
}

fn special(effect: StockSpecial, target: A2Target, duration: u64) -> WeaponDef {
    let mut w = WeaponDef::new("device", "device", WeaponKind::Beam);
    w.base.special = Some(true);
    w.initial_shot_delay_modifier = Some(Fixed::ZERO);
    w.range = n(2000);
    w.a2_special = Some(A2SpecialDef { effect: A2Effect::Stock(effect), target, duration, flight: 1, max_targets: 20, hit_condition: 0, projectile: false });
    w
}

/// A wave that grows 10 a tick to 300 and covers the half in front, with 30 damage and a push of 60 a second.
fn wave() -> PushWave {
    PushWave { cone_cos: Fixed::ZERO, end: n(300), rate: n(5 * TICK_HZ as i32), damage: n(TICK_HZ as i32) }
}

fn pusher(wave: PushWave) -> WeaponDef {
    special(StockSpecial::Repulsion { force: n(60), wave: Some(wave) }, A2Target::Point, HOLD)
}

fn flux(spin: Fixed) -> WeaponDef {
    let model = ModelScale { initial: Fixed::ONE, max: Fixed::ONE, visual: Fixed::ONE };
    special(StockSpecial::FluxWave { radius: n(400), start: n(400), growth: 1, shrink: 1, disable: 20, spin: [spin; 3], model }, A2Target::Entity, 70)
}

/// Seats 0 and 1 are enemies, 2 is an ally of 0.
fn sim(profile: Profile, weapon: WeaponDef, edit: impl Fn(&mut UnitDef)) -> Sim {
    let mut station = ship("base", &[]);
    station.class = sta_content::ClassLabel("starbase".into());
    let mut world = ship("world", &[]);
    world.class = sta_content::ClassLabel("planet".into());
    world.planet_role = Some(PlanetRole::Producer);
    let mut builder = ContentDb::builder().profile(profile).features(profile.features()).weapon(weapon);
    for mut unit in [ship("caster", &["device"]), ship("target", &[]), station, world] {
        edit(&mut unit);
        builder = builder.unit(unit);
    }
    let seat = |p, team| PlayerSetup { id: PlayerId(p), team: TeamId(team), race: "test".into(), control: Control::Idle };
    Sim::from_setup(&GameSetup {
        seed: 3, content: Arc::new(builder.build().unwrap()), map: Arc::new(MapDef::empty()),
        options: GameOptions::default(), players: vec![seat(0, 0), seat(1, 1), seat(2, 0)],
    })
}

fn spawn(sim: &mut Sim, name: &str, owner: u8, place: Vec3) -> EntityId {
    let key = sim.content().unwrap().key(name).unwrap();
    sim.spawn_def(key, PlayerId(owner), place, (Fixed::ONE, Fixed::ZERO)).unwrap()
}

fn cast(caster: EntityId, target: Target) -> Command {
    Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(Order::Special { units: vec![caster], slot: 0, target }) }
}

/// The ticks, from the cast on, in which `id` was hit.
fn hit_ticks(sim: &mut Sim, caster: EntityId, ids: &[EntityId], ticks: usize) -> Vec<Vec<usize>> {
    let mut hits = vec![Vec::new(); ids.len()];
    for tick in 1..=ticks {
        let order = [cast(caster, Target::Point(at(100, 0)))];
        let out = sim.step(if tick == 1 { &order } else { &[] });
        for event in &out.events {
            if let SimEvent::Hit { target, by, weapon, .. } = event
                && let Some(i) = ids.iter().position(|id| id == target)
            {
                assert_eq!((*by, *weapon), (EntityId::NONE, sta_core::ContentKey::NONE), "a wave names nobody");
                assert_eq!(event.registered_hit(sim.content().map(|db| &**db)), None);
                hits[i].push(tick);
            }
        }
    }
    hits
}

/// The arc grows from the caster: each craft is hit from the tick it arrives until the wave has passed its end, whoever
/// owns it, and one behind, beside or beyond it never is (read from the executables, static). Before: every craft in
/// the weapon's range was hit once, at once.
#[test]
fn a_repulsion_wave_reaches_craft_as_it_grows_and_hits_until_it_ends() {
    for profile in ORIGINALS {
        let mut sim = sim(profile, pusher(wave()), |u| u.hull = n(100_000));
        let caster = spawn(&mut sim, "caster", 0, at(0, 0));
        let near = spawn(&mut sim, "target", 1, at(45, 0));
        let friend = spawn(&mut sim, "target", 2, at(0, 95));
        let station = spawn(&mut sim, "base", 1, at(195, 0));
        let behind = spawn(&mut sim, "target", 1, at(-45, 0));
        let beyond = spawn(&mut sim, "target", 1, at(450, 0));
        let hits = hit_ticks(&mut sim, caster, &[near, station, behind, beyond, friend], 60);
        let first = hits[0][0];
        // 10 a tick: 45 is reached in the fifth tick of the wave, 195 in the twentieth; the 31st is past its end.
        assert_eq!(hits[1].first().unwrap() - first, 15, "{profile:?}");
        let last = *hits[1].last().unwrap();
        assert_eq!(last - first, 26, "{profile:?}: until the end is passed");
        assert_eq!(hits[1].len(), 12, "{profile:?}: on every tick");
        assert!(hits[2].is_empty() && hits[3].is_empty(), "{profile:?}: {hits:?}");
        assert!(!hits[4].is_empty(), "{profile:?}: a friend on the edge of the arc is hit too");
        assert_eq!(sim.unit(station).unwrap().pos, at(195, 0), "{profile:?}: a station stays");
        assert_eq!(sim.unit(behind).unwrap().pos, at(-45, 0), "{profile:?}");
        assert!(sim.specials.a2.push_waves().is_empty());
    }
}

/// Firing it costs the caster its life, unless that cannot die (read from the executables, static). Before: it stayed.
#[test]
fn a_repulsion_wave_destroys_its_caster() {
    for profile in ORIGINALS {
        for immortal in [false, true] {
            let mut sim = sim(profile, pusher(wave()), |_| {});
            let caster = spawn(&mut sim, "caster", 0, at(0, 0));
            assert!(sim.apply_edit(PlayerId::SCRIPT, &Edit::Immortal(caster, immortal)));
            sim.step(&[cast(caster, Target::Point(at(100, 0)))]);
            for _ in 0..600 {
                sim.step(&[]);
            }
            assert_eq!(sim.unit(caster).is_some(), immortal, "{profile:?}");
        }
    }
}

/// The explosion's damage a second, each tick, and a wave without damage is only drawn.
#[test]
fn a_repulsion_wave_hurts_by_its_explosions_damage_and_without_it_does_nothing() {
    for damage in [0, 1] {
        let mut sim = sim(Profile::Sta2Classic, pusher(PushWave { damage: n(damage * TICK_HZ as i32), ..wave() }), |_| {});
        let caster = spawn(&mut sim, "caster", 0, at(0, 0));
        let station = spawn(&mut sim, "base", 1, at(195, 0));
        let craft = spawn(&mut sim, "target", 1, at(100, 0));
        let hits = hit_ticks(&mut sim, caster, &[station, craft], 60);
        assert_eq!(hits[0].len(), 12 * damage as usize);
        let lost = n(1000) - sim.unit(station).unwrap().hull[0];
        assert!((lost - n(12 * damage)).abs() < Fixed::from_f64(0.1), "{lost:?}");
        assert_eq!(sim.unit(craft).unwrap().pos.x > n(100), damage > 0);
    }
}

/// A craft it pushed slows down without engines, has them back `disableTime` after the wave's last hit, and then does
/// what it is told. Before: it slid at full speed all the time.
#[test]
fn a_pushed_craft_coasts_to_its_engines_return_and_obeys_again() {
    for profile in ORIGINALS {
        let mut sim = sim(profile, pusher(wave()), |_| {});
        let caster = spawn(&mut sim, "caster", 0, at(0, 0));
        let craft = spawn(&mut sim, "target", 1, at(150, 0));
        let hits = hit_ticks(&mut sim, caster, &[craft], 40);
        let last = *hits[0].last().unwrap();
        let engines = |sim: &Sim| sim.subsystem_state(craft, Subsystem::Engines).unwrap().0;
        let mut steps = Vec::new();
        let mut back = None;
        for tick in 41..200 {
            let before = sim.unit(craft).unwrap().pos.x;
            sim.step(&[]);
            steps.push(sim.unit(craft).unwrap().pos.x - before);
            if engines(&sim) {
                back = Some(tick);
                break;
            }
        }
        let back = back.unwrap_or_else(|| panic!("{profile:?}: the engines never came back"));
        assert!((HOLD as usize - 1..=HOLD as usize).contains(&(back - last)), "{profile:?}: {}", back - last);
        assert!(steps[0] > Fixed::ONE && steps.windows(2).take(steps.len() - 2).all(|w| w[1] < w[0]), "{profile:?}: slower and slower {steps:?}");
        let order = Order::Move { units: vec![craft], to: at(-400, 300), queue: false, mode: None };
        sim.step(&[Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(order) }]);
        for _ in 0..900 {
            sim.step(&[]);
        }
        let end = sim.unit(craft).unwrap().pos;
        assert!((end.x + n(400)).abs() < n(40) && (end.z - n(300)).abs() < n(40), "{profile:?}: at {end:?}");
    }
}

/// A repulsion field sets the speed once, and it wears off in the same way (read from the executables, static). Before:
/// the craft slid at full speed until its engines returned.
#[test]
fn a_repulsion_fields_push_wears_off() {
    for profile in ORIGINALS {
        let field = special(StockSpecial::Repulsion { force: n(60), wave: None }, A2Target::Entity, HOLD);
        let mut sim = sim(profile, field, |_| {});
        let caster = spawn(&mut sim, "caster", 0, at(0, 0));
        let craft = spawn(&mut sim, "target", 1, at(150, 0));
        sim.step(&[cast(caster, Target::Entity(craft))]);
        let mut steps = Vec::new();
        for _ in 0..30 {
            let before = sim.unit(craft).unwrap().pos.x;
            sim.step(&[]);
            steps.push(sim.unit(craft).unwrap().pos.x - before);
        }
        let steps: Vec<Fixed> = steps.into_iter().skip_while(|s| *s == Fixed::ZERO).collect();
        assert!(steps.len() > 20 && steps.windows(2).all(|w| w[1] < w[0]), "{profile:?}: {steps:?}");
        assert!(steps[0] > Fixed::from_f64(1.9) && *steps.last().unwrap() > Fixed::ONE, "{profile:?}: {steps:?}");
    }
}

/// A craft has one velocity: a wave that reaches a craft still pushed by another weapon takes that push's place.
#[test]
fn a_wave_takes_the_place_of_another_weapons_push() {
    let mut sim = sim(Profile::Sta2Classic, pusher(wave()), |_| {});
    let caster = spawn(&mut sim, "caster", 0, at(0, 0));
    let craft = spawn(&mut sim, "target", 1, at(15, 0));
    let old = super::stock::Status::Drift { dx: Fixed::ZERO, dz: n(60), holds: true };
    let until = sim.clock + 200;
    sim.specials.a2.effects.push(super::Effect { target: craft, source: caster, weapon: sta_core::ContentKey::NONE, status: super::Status::Stock(old), until });
    hit_ticks(&mut sim, caster, &[], 6);
    let before = sim.unit(craft).unwrap().pos;
    sim.step(&[]);
    let after = sim.unit(craft).unwrap().pos;
    assert!(after.x > before.x && (after.z - before.z) < (after.x - before.x), "{before:?} {after:?}");
    assert!(sim.specials.engines_held(craft, sim.clock + 150), "the older hold runs on");
}

/// Pushed at the edge of the map, a craft stays on the map and flies away from there afterwards.
#[test]
fn a_craft_pushed_at_the_maps_edge_is_not_stuck() {
    for profile in ORIGINALS {
        let mut map = MapDef::empty();
        map.bounds = (Vec3 { x: n(-2000), y: n(-500), z: n(-2000) }, Vec3 { x: n(300), y: n(500), z: n(2000) });
        let content = sim(profile, pusher(PushWave { end: n(900), ..wave() }), |u| u.confinement.capability = Some(true)).content.clone().unwrap();
        let seat = |p| PlayerSetup { id: PlayerId(p), team: TeamId(p), race: "test".into(), control: Control::Idle };
        let mut sim = Sim::from_setup(&GameSetup {
            seed: 3, content, map: Arc::new(map), options: GameOptions::default(), players: vec![seat(0), seat(1)],
        });
        let caster = spawn(&mut sim, "caster", 0, at(0, 0));
        let craft = spawn(&mut sim, "target", 1, at(150, 0));
        hit_ticks(&mut sim, caster, &[], 200);
        let pushed = sim.unit(craft).unwrap().pos.x;
        assert!(pushed > n(150) && pushed <= n(300), "{profile:?}: {pushed:?}");
        let order = Order::Move { units: vec![craft], to: at(-400, 0), queue: false, mode: None };
        sim.step(&[Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(order) }]);
        for _ in 0..900 {
            sim.step(&[]);
        }
        assert!((sim.unit(craft).unwrap().pos.x + n(400)).abs() < n(40), "{profile:?}");
    }
}

/// A match saved while a wave runs goes on as the one that was not.
#[test]
fn a_running_wave_is_saved_and_in_the_digest() {
    let mut sim = sim(Profile::Sta2Classic, pusher(wave()), |_| {});
    let caster = spawn(&mut sim, "caster", 0, at(0, 0));
    let craft = spawn(&mut sim, "target", 1, at(195, 0));
    hit_ticks(&mut sim, caster, &[], 5);
    assert_eq!(sim.specials.a2.push_waves().len(), 1);
    let digest = sim.digest();
    let mut back = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
    assert_eq!(back.specials.a2.push_waves(), sim.specials.a2.push_waves());
    assert_eq!(back.digest(), digest);
    for _ in 0..60 {
        sim.step(&[]);
        back.step(&[]);
    }
    assert!(sim.unit(craft).unwrap().pos.x > n(195));
    assert_eq!(back.digest(), sim.digest());
}

/// The flux wave catches a craft once: its systems go off for `duration` and it tumbles until they return; then, while
/// the wave is on it, it is caught again. Without `spinRate` it does not turn (read from the executable, static; Armada
/// II family). Before: the hold started anew on every tick, to the wave's end and beyond, and nothing turned.
#[test]
fn a_flux_wave_catches_a_craft_anew_when_its_engines_return_and_it_tumbles() {
    for profile in A2_FAMILY {
        for spin in [n(0), n(3)] {
            let mut sim = sim(profile, flux(spin), |_| {});
            let caster = spawn(&mut sim, "caster", 0, at(0, 0));
            let craft = spawn(&mut sim, "target", 1, at(100, 0));
            sim.step(&[cast(caster, Target::Entity(craft))]);
            let mut on = Vec::new();
            let mut turned = false;
            let mut rates = std::collections::BTreeSet::new();
            for tick in 0..140 {
                let heading = sim.unit(craft).unwrap().heading;
                sim.step(&[]);
                turned |= sim.unit(craft).unwrap().heading != heading;
                rates.extend(sim.units.get(craft).unwrap().tumble.map(|t| t.pitch_rate));
                if sim.subsystem_state(craft, Subsystem::Engines).unwrap().0 {
                    on.push(tick);
                }
            }
            assert_eq!(turned, spin > Fixed::ZERO, "{profile:?}");
            assert!(rates.len() >= if spin > Fixed::ZERO { 2 } else { 0 }, "{profile:?}: a new draw at every catch: {rates:?}");
            assert!(rates.iter().all(|r| r.abs() <= spin), "{profile:?}");
            // The wave lasts 70 ticks and its last catch 20: from then on the engines stay on and nothing turns.
            assert!(on.iter().filter(|t| **t >= 95).count() == 45, "{profile:?}: {on:?}");
            assert_eq!(sim.units.get(craft).unwrap().tumble, None, "{profile:?}");
            let order = Order::Move { units: vec![craft], to: at(-300, 300), queue: false, mode: None };
            sim.step(&[Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(order) }]);
            for _ in 0..900 {
                sim.step(&[]);
            }
            let end = sim.unit(craft).unwrap().pos;
            assert!((end.x + n(300)).abs() < n(40) && (end.z - n(300)).abs() < n(40), "{profile:?}: at {end:?}");
        }
    }
}

/// An enemy station under it ends the flux wave, and so does any enemy once its caster is gone (read from the
/// executable, static). Before: neither did.
#[test]
fn a_flux_wave_ends_at_a_station_or_without_its_caster() {
    for (with_station, caster_goes, runs_on) in [(false, false, true), (true, false, false), (false, true, false)] {
        let mut sim = sim(Profile::Sta2Classic, flux(n(1)), |_| {});
        let caster = spawn(&mut sim, "caster", 0, at(0, 0));
        let craft = spawn(&mut sim, "target", 1, at(100, 0));
        if with_station {
            spawn(&mut sim, "base", 1, at(0, 200));
        }
        sim.step(&[cast(caster, Target::Entity(craft))]);
        if caster_goes {
            sim.despawn(caster, None);
        }
        for _ in 0..25 {
            sim.step(&[]);
        }
        assert_eq!(!sim.specials.a2.shots.is_empty(), runs_on, "station {with_station} gone {caster_goes}");
    }
}

/// `clearEffects` ends what a special put on a craft, and leaves a flux wave's hold, which is no effect there.
#[test]
fn clearing_ends_a_push_and_leaves_a_flux_waves_hold() {
    for (weapon, target, cleared) in [(pusher(wave()), Target::Point(at(100, 0)), true), (flux(n(0)), Target::None, false)] {
        let mut sim = sim(Profile::Sta2Classic, weapon, |_| {});
        let caster = spawn(&mut sim, "caster", 0, at(0, 0));
        let craft = spawn(&mut sim, "target", 1, at(150, 0));
        sim.step(&[cast(caster, if target == Target::None { Target::Entity(craft) } else { target })]);
        for _ in 0..40 {
            sim.step(&[]);
        }
        assert!(sim.specials.engines_held(craft, sim.clock));
        let db = sim.content.clone().unwrap();
        sim.clear_special_effects(&db, craft);
        assert_eq!(sim.specials.engines_held(craft, sim.clock), !cleared);
    }
}

/// An order at an enemy planet asks the craft's `canAttackPlanets` and the weapon's `targetEnemyCraft`, never
/// `targetEnemyPlanets` (read from the executables, static). Before: the weapon's key alone decided.
#[test]
fn a_special_ordered_at_a_planet_asks_the_craft() {
    for profile in A2_FAMILY {
        for (bombards, planets_key, craft_key, taken) in
            [(true, None, None, true), (false, Some(true), None, false), (true, Some(false), None, true), (true, Some(true), Some(false), false)]
        {
            let mut weapon = flux(n(0));
            (weapon.base.targets.enemy_planets, weapon.base.targets.enemy_craft) = (planets_key, craft_key);
            let mut sim = sim(profile, weapon, |u| u.stats.can_attack_planets = Some(bombards && u.odf == "caster"));
            let caster = spawn(&mut sim, "caster", 0, at(0, 0));
            let planet = spawn(&mut sim, "world", 1, at(300, 0));
            let db = sim.content.clone().unwrap();
            let offered = crate::specials::a2_special_target_ok(&sim.view(), &db, caster, 0, Target::Entity(planet));
            let out = sim.step(&[cast(caster, Target::Entity(planet))]);
            let fired = out.events.iter().any(|e| matches!(e, SimEvent::Fired { shooter, .. } if *shooter == caster));
            assert_eq!((offered, fired), (taken, taken), "{profile:?} {bombards} {planets_key:?} {craft_key:?}");
        }
    }
}
