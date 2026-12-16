//! #1484: Armada I derelicts. A map's stored crew and hull (`MapObject::initial`), the derelict
//! latch on a crew write, the emptied health pool, and what a derelict stops doing. Authored
//! numbers, no stock values.

use super::casualty::A1_HEALTH_ZERO;
use crate::command::{Command, CommandKind, Edit};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::view::UnitFlags;
use crate::{Sim, WorldSource};
use sta_content::{ContentDb, InitialState, MapDef, MapObject, Profile, UnitDef};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};
use std::sync::Arc;

fn fx(v: f64) -> Fixed {
    Fixed::from_f64(v)
}

fn db(profile: Profile) -> Arc<ContentDb> {
    db_with(profile, |_| {})
}

fn db_with(profile: Profile, edit: impl FnOnce(&mut UnitDef)) -> Arc<ContentDb> {
    let mut b = ContentDb::builder().profile(profile).features(profile.features());
    let mut ship = UnitDef::new("ship", "craft");
    ship.hull = Fixed::from_int(300);
    ship.shields.recharge = fx(1.5);
    ship.crew = Fixed::from_int(100);
    ship.race = "fx".into();
    edit(&mut ship);
    b = b.unit(ship);
    Arc::new(b.build().unwrap())
}

fn object(x: i32, initial: Option<InitialState>) -> MapObject {
    MapObject {
        odf: "ship".into(),
        owner: Some(1),
        pos: Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::ZERO },
        heading: (Fixed::ZERO, Fixed::ONE),
        label: None,
        initial,
    }
}

fn world(profile: Profile, objects: Vec<MapObject>) -> Sim {
    world_of(db(profile), objects)
}

fn world_of(d: Arc<ContentDb>, objects: Vec<MapObject>) -> Sim {
    let seat = |id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control: Control::Idle };
    let map = MapDef { objects, ..MapDef::empty() };
    let setup = GameSetup { seed: 1, map: Arc::new(map), content: d, players: vec![seat(0), seat(1)], options: GameOptions::default() };
    Sim::from_setup(&setup)
}

fn ids(sim: &Sim) -> Vec<EntityId> {
    sim.units.iter().map(|u| u.id).collect()
}

fn script(sim: &mut Sim, e: Edit) {
    sim.step(&[Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(e) }]);
}

fn derelict(sim: &Sim, id: EntityId) -> bool {
    sim.subsystems.get(id).is_some_and(|r| r.derelict)
}

fn state(crew: i32, hull: i32, max_hull: i32) -> Option<InitialState> {
    Some(InitialState { crew: Fixed::from_int(crew), hull: Fixed::from_int(hull), max_hull: Fixed::from_int(max_hull) })
}

#[test]
fn a_map_object_spawns_with_its_stored_crew_and_hull() {
    let sim = world(Profile::Sta1Classic, vec![object(0, state(30, 120, 250)), object(500, None)]);
    let [stored, plain] = ids(&sim)[..] else { panic!() };
    let u = sim.units.get(stored).unwrap();
    assert_eq!((u.crew, u.hull), (Some([Fixed::from_int(30), Fixed::from_int(100)]), [Fixed::from_int(120), Fixed::from_int(250)]));
    assert!(!derelict(&sim, stored));
    let u = sim.units.get(plain).unwrap();
    assert_eq!((u.crew, u.hull), (Some([Fixed::from_int(100); 2]), [Fixed::from_int(300); 2]), "no stored state: the definition's");
}

#[test]
fn a_stored_crewless_craft_spawns_derelict_at_health_zero_and_stays_there() {
    let mut sim = world(Profile::Sta1Classic, vec![object(0, state(0, 0, 250))]);
    let id = ids(&sim)[0];
    let u = sim.units.get(id).unwrap();
    assert_eq!(u.crew, Some([Fixed::ZERO, Fixed::from_int(100)]));
    assert_eq!(u.hull, [A1_HEALTH_ZERO, Fixed::from_int(250)], "alive at health 0");
    assert!(derelict(&sim, id));
    assert!(u.flags.contains(UnitFlags::WEAPONS_OFF) && u.flags.contains(UnitFlags::ENGINES_OFF));
    for _ in 0..50 {
        sim.step(&[]);
    }
    assert_eq!(sim.units.get(id).unwrap().hull[0], A1_HEALTH_ZERO, "no regeneration while derelict");
}

/// A derelict of the test ship changed by `edit`, and a way to hit it `times` times.
fn derelict_of(edit: impl FnOnce(&mut UnitDef)) -> (Sim, EntityId) {
    let d = db_with(Profile::Sta1Classic, edit);
    let mut sim = world_of(d, vec![object(0, state(0, 0, 250))]);
    let id = ids(&sim)[0];
    sim.step(&[]);
    (sim, id)
}

/// One hit of `damage`; whether it destroyed the unit.
fn hit(sim: &mut Sim, id: EntityId, damage: Fixed) -> bool {
    let db = sim.content.clone().unwrap();
    let mut events = vec![crate::SimEvent::Hit { target: id, by: id, weapon: sta_content::ContentKey::NONE, facing: 0, shield: Fixed::ZERO, hull: damage, at: Vec3::ZERO }];
    let mut ctx = super::casualty::Ctx { upgrades: &Default::default(), subsystems: &mut sim.subsystems, rng: &mut sim.rng, switches: &sim.switches, colonies: &mut sim.colonies, timed: None };
    !super::damage::apply(&mut sim.units, &db, &mut events, 0, &mut ctx, &mut sim.zero_shield_holds, sim.tick, &sim.specials, &[]).is_empty()
}

/// #1555: the empty pool kills nothing; a hit on the hull location never destroys.
#[test]
fn a_derelict_at_health_zero_survives_hits_on_its_hull() {
    let (mut sim, id) = derelict_of(|u| u.casualty.hull_hit_percent = Some(Fixed::from_int(100)));
    for _ in 0..200 {
        assert!(!hit(&mut sim, id, Fixed::from_int(50)));
    }
    assert_eq!(sim.units.get(id).unwrap().hull[0], A1_HEALTH_ZERO);
}

/// The critical location is what the percentages leave of 100; it takes a whole point.
#[test]
fn a_derelict_dies_when_a_hit_of_a_point_or_more_rolls_the_critical_location() {
    let (mut sim, id) = derelict_of(|_| {});
    assert!(!hit(&mut sim, id, fx(0.5)), "under a point");
    assert!(hit(&mut sim, id, Fixed::ONE), "no location has a share: all critical");
}

/// A destroyed system leaves its share to the critical location.
#[test]
fn a_derelicts_destroyed_system_leaves_its_share_to_the_critical_location() {
    let (mut sim, id) = derelict_of(|u| {
        u.casualty.system_hit_percent[0] = Fixed::from_int(100);
        u.system_hit_points[0] = Fixed::ONE;
    });
    assert!(!hit(&mut sim, id, Fixed::from_int(9)), "the system takes the first hit");
    assert!(hit(&mut sim, id, Fixed::from_int(9)));
}

#[test]
fn health_written_on_a_derelict_absorbs_hits_before_any_location_is_rolled() {
    let (mut sim, id) = derelict_of(|_| {});
    sim.units.get_mut(id).unwrap().hull[0] = Fixed::from_int(80);
    assert!(!hit(&mut sim, id, Fixed::from_int(30)));
    assert_eq!(sim.units.get(id).unwrap().hull[0], Fixed::from_int(50));
}

#[test]
fn set_crew_latches_and_clears_derelict_on_armada_one() {
    let mut sim = world(Profile::Sta1Classic, vec![object(0, state(100, 150, 300))]);
    let id = ids(&sim)[0];
    script(&mut sim, Edit::UnitCrew(id, Fixed::ZERO));
    let u = sim.units.get(id).unwrap();
    assert!(derelict(&sim, id), "crew 0 latches");
    assert_eq!(u.hull[0], A1_HEALTH_ZERO, "the latch empties the health pool");
    assert!(u.flags.contains(UnitFlags::WEAPONS_OFF), "a derelict does not fire");
    // Health written while derelict stays: no regeneration.
    sim.units.get_mut(id).unwrap().hull[0] = Fixed::from_int(150);
    for _ in 0..10 {
        sim.step(&[]);
    }
    assert_eq!(sim.units.get(id).unwrap().hull[0], Fixed::from_int(150));
    // Crew of 1 or more clears the latch; the health regenerates from where it is.
    script(&mut sim, Edit::UnitCrew(id, Fixed::from_int(5)));
    let u = sim.units.get(id).unwrap();
    assert!(!derelict(&sim, id));
    assert!(!u.flags.contains(UnitFlags::WEAPONS_OFF));
    assert!(u.hull[0] > Fixed::from_int(150) && u.hull[0] < Fixed::from_int(152), "{:?}", u.hull[0]);
    // Under 1 latches again.
    script(&mut sim, Edit::UnitCrew(id, fx(0.5)));
    assert!(derelict(&sim, id));
    assert_eq!(sim.units.get(id).unwrap().crew.unwrap()[0], Fixed::ZERO);
}

#[test]
fn a_crew_write_on_a_unit_already_derelict_leaves_its_health() {
    let mut sim = world(Profile::Sta1Classic, vec![object(0, state(0, 0, 300))]);
    let id = ids(&sim)[0];
    sim.units.get_mut(id).unwrap().hull[0] = Fixed::from_int(80);
    script(&mut sim, Edit::UnitCrew(id, Fixed::ZERO));
    assert_eq!(sim.units.get(id).unwrap().hull[0], Fixed::from_int(80));
}

/// The fake content's armed units under the Armada I profile, two cruisers of enemy seats
/// 0 and 1, the first ordered to attack the second.
fn armed_attack() -> (Sim, EntityId, EntityId) {
    let (mut sim, attacker, victim) = armed(Control::Remote);
    let order = Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(crate::command::Order::Attack { units: vec![attacker], target: victim }) };
    sim.step(&[order]);
    assert_eq!(sim.weapons.attack_of(attacker), Some(victim));
    (sim, attacker, victim)
}

/// [`armed_attack`] without the order; seat 1 driven as `other` says.
fn armed(other: Control) -> (Sim, EntityId, EntityId) {
    let fake = sta_content::fake::db();
    let mut b = ContentDb::builder().profile(Profile::Sta1Classic).features(Profile::Sta1Classic.features());
    for w in fake.weapons() {
        b = b.weapon(w.clone());
    }
    // All hull: a derelict of these ships survives any hit, so a test sees who fires.
    for u in fake.units() {
        let mut u = u.clone();
        u.shields.max = Fixed::ZERO;
        u.casualty.hull_hit_percent = Some(Fixed::from_int(100));
        b = b.unit(u);
    }
    let d = Arc::new(b.build().unwrap());
    // Human seats: a computer seat's idle craft would take an attack order of its own (#1483).
    let seat = |id, control| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control };
    let setup = GameSetup { seed: 1, map: Arc::new(MapDef::empty()), content: Arc::clone(&d), players: vec![seat(0, Control::Human), seat(1, other)], options: GameOptions::default() };
    let mut sim = Sim::from_setup(&setup);
    let key = d.key("fx_cruiser").unwrap();
    let at = |x| Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::ZERO };
    let attacker = sim.spawn_def(key, PlayerId(0), at(0), (Fixed::ZERO, Fixed::ONE)).unwrap();
    let victim = sim.spawn_def(key, PlayerId(1), at(200), (Fixed::ZERO, Fixed::ONE)).unwrap();
    (sim, attacker, victim)
}

/// Measured on the original: a unit latched by `SetCrew(0)` keeps its attack order while
/// derelict (without firing); a `SetCrew` that re-crews it leaves its order Stop.
#[test]
fn set_crew_keeps_a_derelicts_attack_order_and_re_crewing_it_stops_the_order() {
    let (mut sim, attacker, victim) = armed_attack();
    script(&mut sim, Edit::UnitCrew(attacker, Fixed::ZERO));
    assert!(derelict(&sim, attacker));
    sim.step(&[]);
    assert_eq!(sim.weapons.attack_of(attacker), Some(victim), "a derelict keeps its order");
    script(&mut sim, Edit::UnitCrew(attacker, Fixed::from_int(30)));
    assert!(!derelict(&sim, attacker));
    assert_eq!(sim.weapons.attack_of(attacker), None, "re-crewed by SetCrew: Stop");
    // A crew write on a unit that is not derelict leaves the order alone.
    let (mut sim, attacker, victim) = armed_attack();
    script(&mut sim, Edit::UnitCrew(attacker, Fixed::from_int(20)));
    assert_eq!(sim.weapons.attack_of(attacker), Some(victim));
}

/// Measured on the original: an own transport that re-crews a derelict keeps its attack order.
#[test]
fn a_transport_that_re_crews_a_derelict_keeps_its_attack_order() {
    let (mut sim, attacker, victim) = armed_attack();
    script(&mut sim, Edit::UnitCrew(attacker, Fixed::ZERO));
    let db = sim.content.clone().unwrap();
    let party = super::boarding::Party { arrive: 0, seq: 0, target: attacker, size: Fixed::from_int(5), strength: Fixed::ONE, race: "fx".into(), team: PlayerId(0), source: attacker };
    sim.resolve_party(&db, party);
    assert!(!derelict(&sim, attacker));
    assert_eq!(sim.weapons.attack_of(attacker), Some(victim));
}

/// Red alert: a yellow craft only returns fire, which a derelict never gives it cause to.
fn red(sim: &mut Sim, id: EntityId) {
    script(sim, Edit::Alert(id, crate::command::AlertState::Red));
}

/// Whether `shooter` fires at `target` over the next 20 seconds.
fn fires_at(sim: &mut Sim, shooter: EntityId, target: EntityId, first: Vec<Command>) -> bool {
    let mut first = Some(first);
    (0..20 * sta_core::TICK_HZ).any(|_| {
        sim.step(&first.take().unwrap_or_default()).events.iter().any(|e| {
            matches!(e, crate::SimEvent::Hit { by, target: t, .. } if *by == shooter && *t == target)
        })
    })
}

/// #1550: a human seat's craft leaves an enemy derelict alone, and fires on the same craft
/// crewed (the control).
#[test]
fn a_human_seats_craft_does_not_fire_on_a_derelict_by_itself() {
    let (mut sim, ship, other) = armed(Control::Remote);
    red(&mut sim, ship);
    script(&mut sim, Edit::Alert(other, crate::command::AlertState::Green));
    assert!(fires_at(&mut sim, ship, other, Vec::new()), "control: a crewed enemy is fired on");
    // Latched before the alert goes red, so no shot is on its way yet.
    let (mut sim, ship, other) = armed(Control::Remote);
    script(&mut sim, Edit::UnitCrew(other, Fixed::ZERO));
    red(&mut sim, ship);
    assert!(!fires_at(&mut sim, ship, other, Vec::new()));
    assert_eq!(sim.weapons.attack_of(ship), None);
}

#[test]
fn an_attack_order_still_fires_on_a_derelict() {
    let (mut sim, ship, other) = armed(Control::Remote);
    script(&mut sim, Edit::UnitCrew(other, Fixed::ZERO));
    let order = Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(crate::command::Order::Attack { units: vec![ship], target: other }) };
    assert!(fires_at(&mut sim, ship, other, vec![order]));
}

/// A computer seat's craft does pick derelicts.
#[test]
fn a_computer_seats_craft_fires_on_a_derelict_by_itself() {
    let (mut sim, other, ship) = armed(Control::Idle);
    script(&mut sim, Edit::UnitCrew(other, Fixed::ZERO));
    red(&mut sim, ship);
    assert!(fires_at(&mut sim, ship, other, Vec::new()));
}

/// Measured on the original: an attack order on a unit ends when it latches derelict.
#[test]
fn an_attack_ends_when_its_target_latches_derelict() {
    let (mut sim, ship, other) = armed_attack();
    script(&mut sim, Edit::UnitCrew(other, Fixed::from_int(5)));
    assert_eq!(sim.weapons.attack_of(ship), Some(other), "a crew write that does not latch");
    script(&mut sim, Edit::UnitCrew(other, Fixed::ZERO));
    assert_eq!(sim.weapons.attack_of(ship), None);
}

#[test]
fn a_weapon_hit_that_empties_the_crew_ends_the_attack_after_restore() {
    let (mut sim, ship, target) = armed(Control::Remote);
    let db = sim.content.clone().unwrap();
    let unit = sim.units.get_mut(target).unwrap();
    unit.hull[0] = Fixed::from_int(5);
    unit.crew.as_mut().unwrap()[0] = Fixed::ONE;
    let mut restored = Sim::from_snapshot(&sim.snapshot(), Some(db)).unwrap();
    let order = |seq| Command {
        player: PlayerId(0),
        seq,
        kind: CommandKind::Order(crate::command::Order::Attack { units: vec![ship], target }),
    };
    for battle in [&mut sim, &mut restored] {
        assert!(fires_at(battle, ship, target, vec![order(0)]));
        assert!(derelict(battle, target), "the hull-location hit depleted the final crew");
        assert_eq!(battle.units.get(target).unwrap().hull[0], A1_HEALTH_ZERO);
        assert_eq!(battle.weapons.attack_of(ship), None, "the existing attack ended");
        assert!(fires_at(battle, ship, target, vec![order(1)]), "a new attack can target the derelict");
        assert_eq!(battle.weapons.attack_of(ship), Some(target));
    }
    assert_eq!(sim.snapshot(), restored.snapshot());
}
