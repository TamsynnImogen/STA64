//! SIM-68: Armada I hull regeneration (`a1_compat`: the only pool is `maxHealth`, held in the
//! hull, regenerating at `shields.recharge` per tick). Authored numbers, no stock values.

use crate::command::{Command, CommandKind, Edit, Subsystem};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, WorldSource};
use sta_content::{ContentDb, MapDef, Profile, UnitDef};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};
use std::sync::Arc;

fn fx(v: f64) -> Fixed {
    Fixed::from_f64(v)
}

fn db(profile: Profile) -> Arc<ContentDb> {
    let mut b = ContentDb::builder().profile(profile).features(profile.features());
    let mut ship = UnitDef::new("ship", "craft");
    ship.hull = Fixed::from_int(300);
    ship.shields.recharge = fx(1.5);
    ship.crew = Fixed::from_int(100);
    ship.race = "fx".into();
    ship.system_hit_points = [Fixed::from_int(40), Fixed::from_int(40), Fixed::from_int(30), Fixed::from_int(40), Fixed::ZERO];
    b = b.unit(ship);
    Arc::new(b.build().unwrap())
}

fn world(profile: Profile) -> (Sim, EntityId) {
    let d = db(profile);
    let seat = |id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control: Control::Idle };
    let setup = GameSetup { seed: 1, map: Arc::new(MapDef::empty()), content: Arc::clone(&d), players: vec![seat(0), seat(1)], options: GameOptions::default() };
    let mut sim = Sim::from_setup(&setup);
    let at = Vec3 { x: Fixed::ZERO, y: Fixed::ZERO, z: Fixed::ZERO };
    let id = sim.spawn_def(d.key("ship").unwrap(), PlayerId(1), at, (Fixed::ZERO, Fixed::ONE)).unwrap();
    (sim, id)
}

fn script(sim: &mut Sim, e: Edit) {
    sim.step(&[Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(e) }]);
}

fn hull(sim: &Sim, id: EntityId) -> Fixed {
    sim.units.get(id).unwrap().hull[0]
}

fn damaged(profile: Profile) -> (Sim, EntityId) {
    let (mut sim, id) = world(profile);
    sim.units.get_mut(id).unwrap().hull[0] = Fixed::from_int(100);
    (sim, id)
}

/// One recharge pass on its own (no other system moves the hull).
fn pass(sim: &mut Sim) {
    let db = sim.content.clone().unwrap();
    super::damage::recharge(&mut sim.units, &db, &sim.switches, &sim.subsystems, &mut sim.transports, &mut sim.zero_shield_holds, sim.tick, &sim.specials);
}

#[test]
fn the_hull_regains_the_rate_per_tick_up_to_its_maximum_and_no_further() {
    let (mut sim, id) = damaged(Profile::Sta1Classic);
    pass(&mut sim);
    pass(&mut sim);
    assert_eq!(hull(&sim, id), fx(103.0));
    for _ in 0..200 {
        pass(&mut sim);
    }
    assert_eq!(hull(&sim, id), Fixed::from_int(300));
    // An overcharged hull (SetShieldPercent above 1) stays where it is.
    sim.units.get_mut(id).unwrap().hull[0] = Fixed::from_int(450);
    pass(&mut sim);
    assert_eq!(hull(&sim, id), Fixed::from_int(450));
    // The shield pool is untouched: the unit has none.
    assert_eq!(sim.units.get(id).unwrap().shields.now[0], Fixed::ZERO);
}

#[test]
fn nothing_regenerates_with_the_generator_off_or_destroyed() {
    let (mut sim, id) = damaged(Profile::Sta1Classic);
    script(&mut sim, Edit::Subsystem(id, Subsystem::Shields, false));
    let before = hull(&sim, id);
    pass(&mut sim);
    assert_eq!(hull(&sim, id), before);
    // `script` steps the whole sim once, after applying the edit: that step regenerates too.
    script(&mut sim, Edit::Subsystem(id, Subsystem::Shields, true));
    assert_eq!(hull(&sim, id), before + fx(1.5), "switching it back on resumes at once");
    // Destroyed: damage at its hit points, the switch left on.
    script(&mut sim, Edit::SubsystemDamage(id, Subsystem::Shields, Fixed::from_int(30)));
    let before = hull(&sim, id);
    pass(&mut sim);
    assert_eq!(hull(&sim, id), before);
    // Damaged but not destroyed still regenerates.
    script(&mut sim, Edit::SubsystemDamage(id, Subsystem::Shields, Fixed::from_int(-5)));
    assert_eq!(hull(&sim, id), before + fx(1.5));
}

#[test]
fn nothing_regenerates_while_derelict_without_repair_or_at_zero() {
    let (mut sim, id) = damaged(Profile::Sta1Classic);
    sim.subsystems.edit(id, |r| r.derelict = true);
    pass(&mut sim);
    assert_eq!(hull(&sim, id), Fixed::from_int(100));
    sim.subsystems.edit(id, |r| r.derelict = false);
    script(&mut sim, Edit::CraftCanRepair(id, false));
    pass(&mut sim);
    assert_eq!(hull(&sim, id), Fixed::from_int(100));
    script(&mut sim, Edit::CraftCanRepair(id, true));
    sim.units.get_mut(id).unwrap().hull[0] = Fixed::ZERO;
    pass(&mut sim);
    assert_eq!(hull(&sim, id), Fixed::ZERO);
}

#[test]
fn nothing_regenerates_during_a_boarding_hold() {
    let (mut sim, id) = damaged(Profile::Sta1Classic);
    sim.transports.hold(id, super::boarding::TARGET_HOLD, 1000);
    pass(&mut sim);
    assert_eq!(hull(&sim, id), Fixed::from_int(100));
}

/// The recharge pass runs before the hits of a step: a hull of 1 is lifted to 2.5 first, so a
/// hit of 2 leaves it and a hit of 2.5 kills it.
#[test]
fn regeneration_comes_before_the_hit_in_one_step() {
    for (damage, survives) in [(2.0, true), (2.5, false)] {
        let (mut sim, id) = damaged(Profile::Sta1Classic);
        sim.units.get_mut(id).unwrap().hull[0] = Fixed::ONE;
        pass(&mut sim);
        let db = sim.content.clone().unwrap();
        let mut events = vec![crate::SimEvent::Hit {
            target: id,
            by: id,
            weapon: sta_content::ContentKey::NONE,
            facing: 0,
            shield: Fixed::ZERO,
            hull: fx(damage),
            at: Vec3 { x: Fixed::ZERO, y: Fixed::ZERO, z: Fixed::ZERO },
        }];
        let mut ctx = super::casualty::Ctx { upgrades: &Default::default(), subsystems: &mut sim.subsystems, rng: &mut sim.rng, switches: &sim.switches, colonies: &mut sim.colonies, timed: None };
        let killed = super::damage::apply(&mut sim.units, &db, &mut events, 0, &mut ctx, &mut sim.zero_shield_holds, sim.tick, &sim.specials, &[]);
        assert_eq!(killed.is_empty(), survives, "hit of {damage}");
    }
}

#[test]
fn a_maximum_near_the_fixed_range_cannot_wrap() {
    let (mut sim, id) = damaged(Profile::Sta1Classic);
    let top = Fixed::from_bits(i64::MAX - 5);
    {
        let u = sim.units.get_mut(id).unwrap();
        u.hull = [top - Fixed::ONE, top];
    }
    pass(&mut sim);
    assert_eq!(hull(&sim, id), top);
}

#[test]
fn native_hulls_never_regenerate() {
    let (mut sim, id) = damaged(Profile::Native);
    for _ in 0..5 {
        pass(&mut sim);
    }
    assert_eq!(hull(&sim, id), Fixed::from_int(100));
}

/// A craft of `profile` with `healthRate` set to `rate` (`None`: absent), its hull at 100.
fn regenerating(profile: Profile, rate: Option<f64>) -> (Sim, EntityId) {
    let mut ship = UnitDef::new("ship", "craft");
    ship.hull = Fixed::from_int(300);
    ship.shields.recharge = fx(1.5);
    ship.stats.health_rate = rate.map(fx);
    ship.crew = Fixed::from_int(100);
    ship.maximum_crew = Some(Fixed::from_int(100));
    let d = Arc::new(ContentDb::builder().profile(profile).features(profile.features()).unit(ship).build().unwrap());
    let seat = |id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control: Control::Idle };
    let setup = GameSetup { seed: 1, map: Arc::new(MapDef::empty()), content: Arc::clone(&d), players: vec![seat(0), seat(1)], options: GameOptions::default() };
    let mut sim = Sim::from_setup(&setup);
    let id = sim.spawn_def(d.key("ship").unwrap(), PlayerId(1), Vec3::ZERO, (Fixed::ZERO, Fixed::ONE)).unwrap();
    sim.units.get_mut(id).unwrap().hull[0] = Fixed::from_int(100);
    (sim, id)
}

/// The Armada II family regenerates every live craft's hull passively at `healthRate` per
/// second, with no combat gate, up to its maximum; an absent key takes a share of the class's
/// shield rate.
#[test]
fn the_armada_two_family_regenerates_hulls_at_health_rate() {
    let hz = f64::from(sta_core::TICK_HZ);
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let (mut sim, id) = regenerating(profile, Some(7.0));
        for _ in 0..sta_core::TICK_HZ {
            pass(&mut sim);
        }
        let gained = hull(&sim, id).to_f32() as f64 - 100.0;
        assert!((gained - 7.0).abs() < 0.01, "{profile:?}: {gained}");
        for _ in 0..(200 * sta_core::TICK_HZ) {
            pass(&mut sim);
        }
        assert_eq!(hull(&sim, id), Fixed::from_int(300), "{profile:?}: up to the maximum");

        // Absent: a fixed share of the shield rate (1.5 a tick here).
        let (mut sim, id) = regenerating(profile, None);
        pass(&mut sim);
        let share = (hull(&sim, id).to_f32() as f64 - 100.0) / (1.5 * hz) * hz;
        assert!(share > 0.0 && share < 1.0, "{profile:?}: {share}");

        // A zero rate blocks it.
        let (mut sim, id) = regenerating(profile, Some(0.0));
        pass(&mut sim);
        assert_eq!(hull(&sim, id), Fixed::from_int(100), "{profile:?}");
    }
}

#[test]
fn hull_regeneration_skips_derelict_dying_and_repair_held_craft() {
    let still = |sim: &mut Sim, id| {
        pass(sim);
        assert_eq!(hull(sim, id), Fixed::from_int(100));
    };
    let (mut sim, id) = regenerating(Profile::Fo4, Some(7.0));
    script(&mut sim, Edit::CraftCanRepair(id, false));
    sim.units.get_mut(id).unwrap().hull[0] = Fixed::from_int(100);
    still(&mut sim, id);
    let (mut sim, id) = regenerating(Profile::Fo4, Some(7.0));
    sim.subsystems.edit(id, |r| r.derelict = true);
    still(&mut sim, id);
    let (mut sim, id) = regenerating(Profile::Fo4, Some(7.0));
    let u = sim.units.get_mut(id).unwrap();
    u.flags = u.flags.with(crate::view::UnitFlags::DYING, true);
    still(&mut sim, id);
}

#[test]
fn the_whole_step_regenerates_the_hull_and_a_damaged_state_digest_is_pinned() {
    let (mut sim, id) = damaged(Profile::Sta1Classic);
    script(&mut sim, Edit::SubsystemDamage(id, Subsystem::Weapons, Fixed::from_int(7)));
    for _ in 0..4 {
        sim.step(&[]);
    }
    assert_eq!(hull(&sim, id), fx(107.5), "five ticks of the rate, the first one with the edit");
    assert_eq!(sim.digest(), PINNED, "{:#x}", sim.digest());
}

/// The authored content includes the Armada I profile's gameplay defaults. Re-pinned for bench
/// batch 5: the damaged weapons now mend passively each tick (Armada I passive repair), and
/// Armada I's feature set (in the content digest) gains `shield_zero_hold`.
const PINNED: u64 = 0x4a9a_dcd7_9f9f_dc3d;

/// Bench batch 5 (Armada I, measured): a hit that empties the pool holds regeneration for
/// `shieldDelay`, each later hit at empty restarts the wait, and a hit that leaves it above zero
/// causes none.
#[test]
fn an_empty_pool_waits_the_shield_delay_and_hits_at_empty_restart_it() {
    let mut b = ContentDb::builder().profile(Profile::Sta1Classic).features(Profile::Sta1Classic.features());
    let mut ship = UnitDef::new("ship", "craft");
    ship.hull = Fixed::from_int(300);
    ship.shields.recharge = fx(1.5);
    ship.crew = Fixed::from_int(100);
    ship.race = "fx".into();
    ship.transport.shield_delay = Some(Fixed::ONE);
    b = b.unit(ship).weapon(sta_content::WeaponDef::new("zap", "phaser", sta_content::WeaponKind::Beam));
    let d = Arc::new(b.build().unwrap());
    let seat = |id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control: Control::Idle };
    let setup = GameSetup { seed: 1, map: Arc::new(MapDef::empty()), content: Arc::clone(&d), players: vec![seat(0), seat(1)], options: GameOptions::default() };
    let mut sim = Sim::from_setup(&setup);
    let id = sim.spawn_def(d.key("ship").unwrap(), PlayerId(1), Vec3::ZERO, (Fixed::ZERO, Fixed::ONE)).unwrap();
    // Immortal: no critical roll may end the test early.
    sim.units.get_mut(id).unwrap().flags = sim.units.get(id).unwrap().flags.with(crate::view::UnitFlags::IMMORTAL, true);
    let zap = d.key("zap").unwrap();
    let hit = |sim: &mut Sim, damage: f64| {
        let mut events = vec![crate::SimEvent::Hit { target: id, by: id, weapon: zap, facing: 0, shield: Fixed::ZERO, hull: fx(damage), at: Vec3::ZERO }];
        let mut ctx = super::casualty::Ctx { upgrades: &Default::default(), subsystems: &mut sim.subsystems, rng: &mut sim.rng, switches: &sim.switches, colonies: &mut sim.colonies, timed: None };
        super::damage::apply(&mut sim.units, &d, &mut events, 0, &mut ctx, &mut sim.zero_shield_holds, sim.tick, &sim.specials, &[]);
    };
    let wait = |sim: &mut Sim, ticks: u64| {
        for _ in 0..ticks {
            pass(sim);
            sim.tick += 1;
        }
    };
    // Above zero: no wait.
    sim.units.get_mut(id).unwrap().hull[0] = Fixed::from_int(50);
    hit(&mut sim, 20.0);
    assert!(hull(&sim, id) > super::casualty::A1_HEALTH_ZERO);
    let before = hull(&sim, id);
    wait(&mut sim, 1);
    assert_eq!(hull(&sim, id), before + fx(1.5), "regenerates on the next tick");
    // Emptied: held for one second (30 ticks).
    sim.units.get_mut(id).unwrap().hull[0] = Fixed::from_int(10);
    hit(&mut sim, 20.0);
    assert_eq!(hull(&sim, id), super::casualty::A1_HEALTH_ZERO);
    wait(&mut sim, 20);
    assert_eq!(hull(&sim, id), super::casualty::A1_HEALTH_ZERO, "held");
    // A hit at empty restarts the wait.
    hit(&mut sim, 5.0);
    wait(&mut sim, 25);
    assert_eq!(hull(&sim, id), super::casualty::A1_HEALTH_ZERO, "restarted");
    wait(&mut sim, 10);
    assert!(hull(&sim, id) > super::casualty::A1_HEALTH_ZERO, "back after the delay");
}
