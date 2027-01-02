//! SIM-41: repair ships beam allies.

use std::sync::Arc;

use sta_content::{ContentDb, DefRef, Hardpoint, WeaponDef, WeaponKind};
use sta_core::{EntityId, Fixed, PlayerId, TICK_HZ, TeamId, Vec3};

use crate::command::{Command, CommandKind, Order};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, SimEvent, WorldSource};

fn v(x: i32, z: i32) -> Vec3 {
    Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::from_int(z) }
}

/// The fake content plus `fx_rship`: a repair ship with `repairRate` 0.25 and a 200-range beam;
/// `fx_cruiser` gets hull 1000 and `healthRate` 2 (100 x 2 x 0.25 = 50 hull a second by beam).
/// Under `profile` (the fake's own when `None`).
fn db_on(profile: Option<sta_content::Profile>) -> Arc<ContentDb> {
    db_with(profile, |_| {})
}

/// [`db_on`] with `fx_rship` changed by `edit`.
fn db_with(profile: Option<sta_content::Profile>, edit: impl Fn(&mut sta_content::UnitDef)) -> Arc<ContentDb> {
    let fake = sta_content::fake::db();
    let mut b = match profile {
        Some(p) => ContentDb::builder().profile(p).features(p.features()),
        None => ContentDb::builder().profile(fake.profile()).features(fake.features().clone()),
    };
    for w in fake.weapons() {
        b = b.weapon(w.clone());
    }
    let mut beam = WeaponDef::new("fx_repairbeam", "cannon", WeaponKind::Beam);
    beam.range = Fixed::from_int(200);
    b = b.weapon(beam);
    for u in fake.units() {
        let mut u = u.clone();
        if u.odf == "fx_cruiser" {
            u.hull = Fixed::from_int(1000);
            u.stats.health_rate = Some(Fixed::from_int(2));
            let mut r = u.clone();
            r.odf = "fx_rship".into();
            r.class = sta_content::ClassLabel::new("repairship");
            r.repair.repair_rate = Some(Fixed::from_bits(1 << 30));
            r.sensor = Fixed::from_int(2000);
            r.hardpoints = vec![Hardpoint { weapon: DefRef::new("fx_repairbeam"), node: "hp01".into(), arc: None }];
            r.controller = Some(sta_content::Controller::RepairShip);
            edit(&mut r);
            b = b.unit(r);
        }
        b = b.unit(u);
    }
    Arc::new(b.build().unwrap())
}

struct W {
    sim: Sim,
    rship: EntityId,
    ship: EntityId,
    foe: EntityId,
}

/// A repair ship of player 1 at the origin, a damaged cruiser of player 1 `gap` away along z,
/// a damaged cruiser of player 2 far off.
fn world(gap: i32) -> W {
    world_on(None, gap)
}

fn world_on(profile: Option<sta_content::Profile>, gap: i32) -> W {
    world_with(db_on(profile), gap)
}

fn world_with(d: Arc<ContentDb>, gap: i32) -> W {
    let seat = |id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control: Control::Idle };
    let mut sim = Sim::from_setup(&GameSetup { seed: 3, map: Arc::new(sta_content::MapDef::empty()), content: Arc::clone(&d), players: vec![seat(1), seat(2)], options: GameOptions::default() });
    let ahead = (Fixed::ZERO, Fixed::ONE);
    let rship = sim.spawn_def(d.key("fx_rship").unwrap(), PlayerId(1), v(0, 0), ahead).unwrap();
    let ship = sim.spawn_def(d.key("fx_cruiser").unwrap(), PlayerId(1), v(0, gap), ahead).unwrap();
    let foe = sim.spawn_def(d.key("fx_cruiser").unwrap(), PlayerId(2), v(5000, 5000), ahead).unwrap();
    for id in [ship, foe] {
        sim.units.get_mut(id).unwrap().hull[0] = Fixed::from_int(600);
    }
    W { sim, rship, ship, foe }
}

impl W {
    fn order(&mut self, units: Vec<EntityId>, target: EntityId) -> Vec<SimEvent> {
        let c = Command { player: PlayerId(1), seq: 9, kind: CommandKind::Order(Order::Repair { units, yard: Some(target) }) };
        self.sim.step(&[c]).events
    }
    fn hull(&self, id: EntityId) -> Fixed {
        self.sim.unit(id).unwrap().hull[0]
    }
    fn run(&mut self, ticks: u32) {
        for _ in 0..ticks {
            self.sim.step(&[]);
        }
    }
}

/// #2400: the idle repair search is the repair ship controller's own idle routine. In the Armada
/// II family (Roots included: its craft routine has no repair search) a repair ship that names the
/// craft or starbase controller, or none, repairs no one on its own; one that names the repair
/// ship controller does. Native keeps the class label.
#[test]
fn only_a_repair_ship_naming_the_repair_ship_controller_repairs_on_its_own() {
    use sta_content::{Controller, Profile};

    let on_its_own = |profile: Profile, controller: Option<Controller>| {
        let refused = controller.is_none() && profile != Profile::Native;
        let mut w = world_with(db_with(Some(profile), |u| {
            u.controller = controller;
            u.orders_refused = refused;
        }), 150);
        w.sim.autonomy.set_for_test(w.rship, [2, 1]);
        w.sim.auto_repair();
        w.sim.repairs().beam_of(w.rship) == Some(w.ship)
    };
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        assert!(on_its_own(profile, Some(Controller::RepairShip)), "{profile:?}");
        assert!(!on_its_own(profile, Some(Controller::Craft)), "{profile:?}: the craft routine");
        assert!(!on_its_own(profile, Some(Controller::Starbase)), "{profile:?}");
        assert!(!on_its_own(profile, None), "{profile:?}");
    }
    assert!(on_its_own(Profile::Native, Some(Controller::Starbase)));
    assert!(on_its_own(Profile::Native, None));
}

/// #2400: the Armada II family searches for repair work only while the repair ship's
/// special-weapon autonomy is above the lowest; the movement autonomy must be high, under Roots
/// medium or high (read from the executables, static). STA64's own profile has neither gate
/// beyond high movement autonomy.
#[test]
fn the_idle_repair_search_needs_special_weapon_autonomy_and_the_profiles_movement_autonomy() {
    use sta_content::Profile;

    let on_its_own = |profile: Profile, levels: [u8; 2]| {
        let mut w = world_on(Some(profile), 150);
        w.sim.autonomy.set_for_test(w.rship, levels);
        w.sim.auto_repair();
        w.sim.repairs().beam_of(w.rship) == Some(w.ship)
    };
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        assert!(!on_its_own(profile, [2, 0]), "{profile:?}: lowest special-weapon autonomy");
        assert!(on_its_own(profile, [2, 1]), "{profile:?}");
        assert!(on_its_own(profile, [2, 2]), "{profile:?}");
        assert_eq!(on_its_own(profile, [1, 2]), profile == Profile::Fo4, "{profile:?}: medium movement autonomy");
        assert!(!on_its_own(profile, [0, 2]), "{profile:?}: low movement autonomy");
    }
    assert!(!on_its_own(Profile::Fo4, [1, 0]), "Roots keeps the special-weapon gate at medium too");
    assert!(on_its_own(Profile::Native, [2, 0]));
    assert!(!on_its_own(Profile::Native, [1, 2]));
}

/// Roots' only repair-ship class names the craft controller: a repair order to it is accepted
/// (no refusal) and does nothing, and the unit goes on with what it was doing (read from the
/// executables, static). The same holds in every Armada II family profile.
#[test]
fn a_repair_order_to_a_repair_ship_under_the_craft_controller_is_accepted_and_ignored() {
    use sta_content::{Controller, Profile};

    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let mut w = world_with(db_with(Some(profile), |u| u.controller = Some(Controller::Craft)), 150);
        let (rship, ship) = (w.rship, w.ship);
        let to = v(-3000, 0);
        let mv = Command { player: PlayerId(1), seq: 8, kind: CommandKind::Order(Order::Move { units: vec![rship], to, queue: false, mode: None }) };
        w.sim.step(&[mv]);
        w.run(2);
        let x0 = w.sim.unit(rship).unwrap().pos.x;
        assert!(!rejected(&w.order(vec![rship], ship)), "{profile:?}: accepted");
        assert!(w.sim.repairs().beam_of(rship).is_none(), "{profile:?}: no beam");
        w.run(TICK_HZ);
        assert_eq!(w.hull(ship), w.hull(w.foe), "{profile:?}: nothing repaired beyond the hull's own regeneration");
        assert!(w.sim.unit(rship).unwrap().pos.x < x0, "{profile:?}: it keeps moving away");
    }
    // Armada I and STA64's own profile go by the class label: the same unit beams.
    let mut w = world_with(db_with(None, |u| u.controller = Some(Controller::Craft)), 150);
    let (rship, ship) = (w.rship, w.ship);
    assert!(!rejected(&w.order(vec![rship], ship)));
    assert_eq!(w.sim.repairs().beam_of(rship), Some(ship));
}

fn rejected(ev: &[SimEvent]) -> bool {
    ev.iter().any(|e| matches!(e, SimEvent::Rejected { seq: 9, .. }))
}

#[test]
fn every_fo_hook_cloak_blocks_manual_automatic_and_ongoing_repairs() {
    use crate::view::UnitFlags;
    use sta_content::Profile;

    for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let mut w = world_on(Some(profile), 150);
        let (rship, ship) = (w.rship, w.ship);
        let cloak = |w: &mut W, on| {
            let unit = w.sim.units.get_mut(rship).unwrap();
            unit.flags = unit.flags.with(UnitFlags::CLOAKED, on);
        };
        w.sim.autonomy.set_for_test(rship, [2, 0]);
        cloak(&mut w, true);
        w.sim.auto_repair();
        assert!(w.sim.repairs().beam_of(rship).is_none());
        assert!(rejected(&w.order(vec![rship], ship)));
        // The Armada II family's passive hull regeneration runs either way: one tick of it.
        let start = w.hull(ship);
        w.run(1);
        let passive = w.hull(ship) - start;

        cloak(&mut w, false);
        assert!(!rejected(&w.order(vec![rship], ship)));
        assert_eq!(w.sim.repairs().beam_of(rship), Some(ship));
        cloak(&mut w, true);
        let before = w.hull(ship);
        w.run(1);
        assert!(w.sim.repairs().beam_of(rship).is_none());
        assert_eq!(w.hull(ship) - before, passive, "no beam repair on top");
    }
}

#[test]
fn a_target_class_with_can_repairship_repair_off_is_never_beamed() {
    let d = {
        let base = db_on(None);
        let mut b = ContentDb::builder().profile(base.profile()).features(base.features().clone());
        for wpn in base.weapons() {
            b = b.weapon(wpn.clone());
        }
        for u in base.units() {
            let mut u = u.clone();
            if u.odf == "fx_cruiser" {
                u.repair.can_repairship_repair = Some(false);
            }
            b = b.unit(u);
        }
        Arc::new(b.build().unwrap())
    };
    let seat = |id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control: Control::Idle };
    let mut sim = Sim::from_setup(&GameSetup { seed: 3, map: Arc::new(sta_content::MapDef::empty()), content: Arc::clone(&d), players: vec![seat(1)], options: GameOptions::default() });
    let ahead = (Fixed::ZERO, Fixed::ONE);
    let rship = sim.spawn_def(d.key("fx_rship").unwrap(), PlayerId(1), v(0, 0), ahead).unwrap();
    let ship = sim.spawn_def(d.key("fx_cruiser").unwrap(), PlayerId(1), v(0, 150), ahead).unwrap();
    sim.units.get_mut(ship).unwrap().hull[0] = Fixed::from_int(600);
    let c = Command { player: PlayerId(1), seq: 9, kind: CommandKind::Order(Order::Repair { units: vec![rship], yard: Some(ship) }) };
    assert!(rejected(&sim.step(&[c]).events), "by order");
    sim.autonomy.set_for_test(rship, [2, 0]);
    for _ in 0..4 * TICK_HZ + 1 {
        sim.step(&[]);
    }
    assert!(sim.repairs().beam_of(rship).is_none(), "on its own");
}

#[test]
fn a_repair_ship_beams_an_ally_in_range_at_its_repair_rate_and_stops_when_it_is_whole() {
    let mut w = world(150);
    let (rship, ship) = (w.rship, w.ship);
    assert!(!rejected(&w.order(vec![rship], ship)));
    assert_eq!(w.sim.repairs().beam_of(rship), Some(ship));
    let before = w.hull(ship);
    w.run(TICK_HZ);
    let gained = (w.hull(ship) - before).to_f32();
    assert!((gained - 50.0).abs() < 2.0_f32, "50 hull a second (100 x healthRate 2 x repairRate 0.25), got {gained}");
    w.run(8 * TICK_HZ);
    assert_eq!(w.hull(ship), Fixed::from_int(1000));
    assert!(w.sim.repairs().beam_of(rship).is_none(), "the order ends when the target is whole");
}

#[test]
fn out_of_range_the_repair_ship_approaches_and_does_not_repair_yet() {
    let mut w = world(3000);
    let (rship, ship) = (w.rship, w.ship);
    assert!(!rejected(&w.order(vec![rship], ship)));
    w.run(1);
    assert_eq!(w.hull(ship), Fixed::from_int(600), "3000 apart: out of the beam's 200");
    let z0 = w.sim.unit(rship).unwrap().pos.z;
    w.run(2 * TICK_HZ);
    assert!(w.sim.unit(rship).unwrap().pos.z > z0, "it moves toward the target");
    w.run(60 * TICK_HZ);
    assert!(w.hull(ship) > Fixed::from_int(600), "once near, the beam repairs");
}

/// A patient in a closed ring of fields: the repair ship gives it up, and the player who ordered the repair is told once,
/// as with a move of the same ship to the same place. One that went there on its own says nothing.
#[test]
fn a_repair_ship_that_cannot_get_to_its_patient_says_so_once_if_it_was_ordered() {
    #[derive(Debug, Clone, Copy, PartialEq)]
    enum Goes {
        ToRepair,
        ByItself,
        ToMove,
    }
    // Twelve fields of 300 on a ring of 900 round (0, 3000): no way in.
    const RING: [(i32, i32); 12] = [
        (0, 900), (450, 779), (779, 450), (900, 0), (779, -450), (450, -779),
        (0, -900), (-450, -779), (-779, -450), (-900, 0), (-779, 450), (-450, 779),
    ];
    let mut map = sta_content::MapDef::empty();
    map.regions = RING.iter().map(|&(x, z)| sta_content::Region {
        kind: sta_content::RegionKind::AsteroidField,
        odf: "fx_asteroids".into(),
        shape: sta_content::RegionShape::Sphere { centre: v(x, 3000 + z), radius: Fixed::from_int(300) },
    }).collect();
    let map = Arc::new(map);
    let d = db_with(None, |r| r.sensor = Fixed::from_int(4000));
    for goes in [Goes::ToRepair, Goes::ByItself, Goes::ToMove] {
        let seat = |id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control: Control::Idle };
        let mut sim = Sim::from_setup(&GameSetup { seed: 3, map: Arc::clone(&map), content: Arc::clone(&d), players: vec![seat(1), seat(2)], options: GameOptions::default() });
        let ahead = (Fixed::ZERO, Fixed::ONE);
        let rship = sim.spawn_def(d.key("fx_rship").unwrap(), PlayerId(1), v(0, 0), ahead).unwrap();
        let ship = sim.spawn_def(d.key("fx_cruiser").unwrap(), PlayerId(1), v(0, 3000), ahead).unwrap();
        sim.units.get_mut(ship).unwrap().hull[0] = Fixed::from_int(600);
        let order = match goes {
            Goes::ToRepair => Some(Order::Repair { units: vec![rship], yard: Some(ship) }),
            Goes::ByItself => None,
            Goes::ToMove => Some(Order::Move { units: vec![rship], to: v(0, 3000), queue: false, mode: None }),
        };
        if order.is_none() {
            sim.autonomy.set_for_test(rship, [2, 1]);
        }
        let commands: Vec<Command> = order.map(|order| Command { player: PlayerId(1), seq: 9, kind: CommandKind::Order(order) }).into_iter().collect();
        let mut events = sim.step(&commands).events;
        assert!(!rejected(&events), "{goes:?}");
        let mut went = false;
        for tick in 0..4000 {
            if tick == 300 {
                // Another order may start the watch afresh and leave the repair as it is; a load changes nothing either.
                sim.watchdog.remove(rship);
                sim = Sim::from_snapshot(&sim.snapshot(), Some(Arc::clone(&d))).unwrap();
            }
            events.extend(sim.step(&[]).events);
            went |= sim.repairs.beam_of(rship) == Some(ship);
        }
        assert_eq!((went, sim.repairs.beam_of(rship)), (goes != Goes::ToMove, None), "{goes:?}: given up");
        let told = events.iter().filter(|e| matches!(e, SimEvent::OrderFellShort { .. })).count();
        assert_eq!(told, usize::from(goes != Goes::ByItself), "{goes:?}");
    }
}

#[test]
fn enemies_whole_ships_and_itself_are_refused() {
    let mut w = world(150);
    let (rship, ship, foe) = (w.rship, w.ship, w.foe);
    assert!(rejected(&w.order(vec![rship], foe)), "an enemy is not repaired");
    assert!(rejected(&w.order(vec![rship], rship)), "not itself");
    w.sim.units.get_mut(ship).unwrap().hull[0] = Fixed::from_int(1000);
    assert!(rejected(&w.order(vec![rship], ship)), "nothing to repair");
    // A ship that is not a repair ship cannot beam: the order is a yard repair, refused (no yard).
    w.sim.units.get_mut(ship).unwrap().hull[0] = Fixed::from_int(600);
    assert!(rejected(&w.order(vec![ship], rship)));
}

#[test]
fn a_snapshot_mid_beam_continues_alike() {
    let mut w = world(150);
    let (rship, ship) = (w.rship, w.ship);
    assert!(!rejected(&w.order(vec![rship], ship)));
    w.run(10);
    let bytes = w.sim.snapshot();
    let mut copy = Sim::from_snapshot(&bytes, w.sim.content.clone()).unwrap();
    assert_eq!(copy.repairs().beam_of(rship), Some(ship));
    for _ in 0..TICK_HZ {
        w.sim.step(&[]);
        copy.step(&[]);
    }
    assert_eq!(copy.digest(), w.sim.digest());
}

#[test]
fn the_record_refuses_bad_beams() {
    use crate::repair::{Repairs, RepairsRec};
    let ok = |b: Vec<(EntityId, EntityId, bool)>, q: Vec<(EntityId, Vec<EntityId>)>| Repairs::from_rec(RepairsRec { version: 2, queues: q, beams: b }, |id| id.0 < 10).is_some();
    assert!(ok(vec![(EntityId(1), EntityId(2), false), (EntityId(3), EntityId(2), false)], vec![]));
    assert!(!ok(vec![(EntityId(3), EntityId(2), false), (EntityId(1), EntityId(2), false)], vec![]), "unordered");
    assert!(!ok(vec![(EntityId(1), EntityId(1), false)], vec![]), "on itself");
    assert!(!ok(vec![(EntityId(1), EntityId(20), false)], vec![]), "unknown target");
    assert!(!ok(vec![(EntityId(1), EntityId(2), false)], vec![(EntityId(5), vec![EntityId(1)])]), "also queued at a yard");
}

#[test]
fn on_high_autonomy_an_idle_repair_ship_finds_a_damaged_ally_in_scan_range() {
    let mut w = world(1000);
    let (rship, ship) = (w.rship, w.ship);
    w.sim.autonomy.set_for_test(rship, [2, 0]);
    w.run(4 * TICK_HZ + 1);
    assert_eq!(w.sim.repairs().beam_of(rship), Some(ship), "1000 apart, inside its 2000 scan range");
    w.run(30 * TICK_HZ);
    assert!(w.hull(ship) > Fixed::from_int(600), "it went over and repaired");
}

#[test]
fn medium_autonomy_waits_on_stock_and_repairs_only_in_range_without_moving_on_roots() {
    // Stock: medium (the engine default) does nothing on its own.
    let mut w = world(150);
    w.run(4 * TICK_HZ + 1);
    assert!(w.sim.repairs().beam_of(w.rship).is_none());
    // Roots: a ship inside the beam's 200 is repaired where the repair ship stands.
    let mut w = world_on(Some(sta_content::Profile::Fo4), 150);
    let (rship, ship) = (w.rship, w.ship);
    w.sim.autonomy.set_for_test(rship, [1, 1]);
    let at = w.sim.unit(rship).unwrap().pos;
    w.run(4 * TICK_HZ + 1);
    assert_eq!(w.sim.repairs().beam_of(rship), Some(ship));
    w.run(2 * TICK_HZ);
    assert!(w.hull(ship) > Fixed::from_int(600));
    assert_eq!(w.sim.unit(rship).unwrap().pos, at, "it does not move");
}

/// Roots at medium movement autonomy: the search takes a ship anywhere in its scan range, never
/// closes in for it and keeps it while it is out of beam range (the target test has no range
/// check); raised to high, the same order closes in (read from the Roots executable, static).
#[test]
fn roots_medium_autonomy_keeps_a_target_found_out_of_range_without_moving() {
    let mut w = world_on(Some(sta_content::Profile::Fo4), 1000);
    let (rship, ship) = (w.rship, w.ship);
    w.sim.autonomy.set_for_test(rship, [1, 1]);
    let at = w.sim.unit(rship).unwrap().pos;
    w.run(4 * TICK_HZ + 1);
    assert_eq!(w.sim.repairs().beam_of(rship), Some(ship), "1000 apart, inside its 2000 scan range");
    w.run(20 * TICK_HZ);
    assert_eq!(w.sim.repairs().beam_of(rship), Some(ship), "kept out of range");
    assert_eq!(w.sim.unit(rship).unwrap().pos, at, "it does not move");
    assert_eq!(w.hull(ship), w.hull(w.foe), "out of the beam's 200: nothing repaired beyond the hull's own regeneration");
    w.sim.autonomy.set_for_test(rship, [2, 1]);
    w.run(30 * TICK_HZ);
    assert!(w.hull(ship) > w.hull(w.foe), "at high autonomy it goes over and repairs");
}

/// A repair order is a player's, with the flag that makes a Roots repair ship close in at
/// medium movement autonomy as at any other.
#[test]
fn roots_medium_autonomy_closes_in_for_an_ordered_repair() {
    let mut w = world_on(Some(sta_content::Profile::Fo4), 1000);
    let (rship, ship) = (w.rship, w.ship);
    w.sim.autonomy.set_for_test(rship, [1, 1]);
    assert!(!rejected(&w.order(vec![rship], ship)));
    let z0 = w.sim.unit(rship).unwrap().pos.z;
    w.run(2 * TICK_HZ);
    assert!(w.sim.unit(rship).unwrap().pos.z > z0, "it moves toward the target");
    w.run(30 * TICK_HZ);
    assert!(w.hull(ship) > Fixed::from_int(600));
}

#[test]
fn a_repair_ship_with_repairs_shields_also_restores_shields() {
    // Without the key: shields are not the beam's business (the ship is whole otherwise).
    let mut w = world(150);
    let (rship, ship) = (w.rship, w.ship);
    {
        let u = w.sim.units.get_mut(ship).unwrap();
        u.hull[0] = u.hull[1];
        u.shields.now = [Fixed::ZERO; 4];
    }
    assert!(rejected(&w.order(vec![rship], ship)), "only shields down: nothing for a plain beam");
    // With `repairsShields = 1`.
    let d = {
        let base = db_on(None);
        let mut b = ContentDb::builder().profile(base.profile()).features(base.features().clone());
        for wpn in base.weapons() {
            b = b.weapon(wpn.clone());
        }
        for u in base.units() {
            let mut u = u.clone();
            if u.odf == "fx_rship" {
                u.repair.repairs_shields = Some(true);
            }
            b = b.unit(u);
        }
        Arc::new(b.build().unwrap())
    };
    let seat = |id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control: Control::Idle };
    let mut sim = Sim::from_setup(&GameSetup { seed: 3, map: Arc::new(sta_content::MapDef::empty()), content: Arc::clone(&d), players: vec![seat(1)], options: GameOptions::default() });
    let ahead = (Fixed::ZERO, Fixed::ONE);
    let rship = sim.spawn_def(d.key("fx_rship").unwrap(), PlayerId(1), v(0, 0), ahead).unwrap();
    let ship = sim.spawn_def(d.key("fx_cruiser").unwrap(), PlayerId(1), v(0, 150), ahead).unwrap();
    sim.units.get_mut(ship).unwrap().shields.now = [Fixed::ZERO; 4];
    let c = Command { player: PlayerId(1), seq: 9, kind: CommandKind::Order(Order::Repair { units: vec![rship], yard: Some(ship) }) };
    assert!(!rejected(&sim.step(&[c]).events));
    for _ in 0..TICK_HZ {
        sim.step(&[]);
    }
    // On its own the ship recharges `recharge` a tick; the beam adds 50 x 0.25 = 12.5 times that.
    let own = d.unit(d.key("fx_cruiser").unwrap()).unwrap().shields.recharge * Fixed::from_int(TICK_HZ as i32);
    let now = sim.unit(ship).unwrap().shields.now[0];
    assert!(now > Fixed::ZERO && now > own * Fixed::from_int(5), "the beam brings the shields up well past their own recharge: {now:?} vs {own:?} a second");
}

#[test]
fn a_right_click_with_a_repair_ship_on_a_damaged_own_ship_is_the_repair_order() {
    let mut w = world(150);
    let (rship, ship, foe) = (w.rship, w.ship, w.foe);
    let db = w.sim.content.clone().unwrap();
    let view = w.sim.view();
    let order = crate::context::context_order(Some(&db), &view, PlayerId(1), &[rship], ship);
    assert!(matches!(&order, Some(Order::Repair { units, yard: Some(t) }) if units == &[rship] && *t == ship), "{order:?}");
    assert_eq!(crate::context::takers(Some(&db), &view, order.as_ref().unwrap()), [rship]);
    // A whole ship, or a ship of another (enemy) player: no repair vote.
    assert!(!matches!(crate::context::context_order(Some(&db), &view, PlayerId(1), &[rship], foe), Some(Order::Repair { .. })));
    w.sim.units.get_mut(ship).unwrap().hull[0] = Fixed::from_int(1000);
    assert!(crate::context::context_order(Some(&db), &w.sim.view(), PlayerId(1), &[rship], ship).is_none());
    // The order given that way works.
    w.sim.units.get_mut(ship).unwrap().hull[0] = Fixed::from_int(600);
    let c = Command { player: PlayerId(1), seq: 9, kind: CommandKind::Order(order.unwrap()) };
    assert!(!rejected(&w.sim.step(&[c]).events));
    assert_eq!(w.sim.repairs().beam_of(rship), Some(ship));
}

/// The Roots loader's `repairTarget = craft` (#2028 batch R2): one update's beam work, out of
/// range and on another player's ship, and the order is left as it was.
#[test]
fn a_script_repair_target_gives_one_update_of_beam_work_without_the_checks() {
    use crate::command::Edit;
    let mut w = world(150);
    let edit = |id, target| Command { player: PlayerId::SCRIPT, seq: 9, kind: CommandKind::Edit(Edit::RepairTarget(id, target)) };
    let before = w.hull(w.foe);
    assert!(!rejected(&w.sim.step(&[edit(w.rship, w.foe)]).events));
    // 100 x healthRate 2 x repairRate 0.25 = 50 hull a second (to the bit's rounding).
    let one_update = |gain: Fixed| (gain - Fixed::from_int(50) / Fixed::from_int(TICK_HZ as i32)).to_bits().abs() <= 2;
    assert!(one_update(w.hull(w.foe) - before), "{:?}", w.hull(w.foe) - before);
    assert_eq!(w.sim.repairs().beam_of(w.rship), None, "no order comes of it");
    let after = w.hull(w.foe);
    w.run(3);
    assert_eq!(w.hull(w.foe), after, "once only");
    assert!(rejected(&w.sim.step(&[edit(w.ship, w.foe)]).events), "a cruiser is no repair ship");
}

/// The Armada II family's repair ships repair stations as they do ships: by order, on their own and by a script, a
/// repair yard too. A whole yard takes the repair ship in, an unfinished station is not repaired.
#[test]
fn the_armada_two_familys_repair_ships_repair_stations() {
    use sta_content::Profile;
    for profile in Profile::ALL {
        let family = profile.is_armada2();
        for facility in [false, true] {
            let what = format!("{profile:?}, a repair yard: {facility}");
            let base = db_on(Some(profile));
            let mut b = ContentDb::builder().profile(profile).features(profile.features());
            for w in base.weapons() {
                b = b.weapon(w.clone());
            }
            for mut u in base.units().cloned() {
                if u.odf == "fx_yard" {
                    u.hull = Fixed::from_int(1000);
                    u.stats.health_rate = Some(Fixed::from_int(2));
                    u.repair.repair_facility = Some(facility);
                }
                b = b.unit(u);
            }
            let d = Arc::new(b.build().unwrap());
            // The ship of the scene is far off and whole.
            let mut w = world_with(Arc::clone(&d), 9000);
            let whole = w.sim.unit(w.ship).unwrap().hull[1];
            w.sim.units.get_mut(w.ship).unwrap().hull[0] = whole;
            let yard = w.sim.spawn_def(d.key("fx_yard").unwrap(), PlayerId(1), v(0, 170), (Fixed::ZERO, Fixed::ONE)).unwrap();
            w.sim.units.get_mut(yard).unwrap().hull[0] = Fixed::from_int(500);

            let click = |w: &W| crate::context::context_order(Some(&d), &w.sim.view(), PlayerId(1), &[w.rship], yard);
            assert_eq!(matches!(click(&w), Some(Order::Repair { .. })), family, "{what}: a right-click");
            let refused = rejected(&w.order(vec![w.rship], yard));
            assert_eq!(refused, !family, "{what}");
            assert_eq!(w.sim.repairs().beam_of(w.rship), family.then_some(yard), "{what}");
            if !family {
                continue;
            }
            assert_eq!(crate::context::takers(Some(&d), &w.sim.view(), &Order::Repair { units: vec![w.rship], yard: Some(yard) }), [w.rship], "{what}");
            let before = w.hull(yard);
            w.run(TICK_HZ);
            // 50 a second from the beam and 2 from its own regeneration.
            assert!(w.hull(yard) - before > Fixed::from_int(45), "{what}: {:?}", w.hull(yard) - before);

            // On its own.
            w.sim.repairs.end(w.rship);
            w.sim.autonomy.set_for_test(w.rship, [2, 1]);
            w.sim.units.get_mut(yard).unwrap().hull[0] = Fixed::from_int(500);
            w.run(4 * TICK_HZ + 1);
            assert_eq!(w.sim.repairs().beam_of(w.rship), Some(yard), "{what}: on its own");

            // Not while it is being built.
            w.sim.units.get_mut(yard).unwrap().progress = Some(Fixed::from_f64(0.5));
            w.run(1);
            assert_eq!(w.sim.repairs().beam_of(w.rship), None, "{what}: unfinished");
            w.sim.units.get_mut(yard).unwrap().progress = None;

            // A whole yard repairs the repair ship.
            w.sim.autonomy.set_for_test(w.rship, [0, 0]);
            w.sim.units.get_mut(yard).unwrap().hull[0] = Fixed::from_int(1000);
            w.sim.units.get_mut(w.rship).unwrap().hull[0] = Fixed::from_int(600);
            w.order(vec![w.rship], yard);
            assert_eq!((w.sim.repairs().beam_of(w.rship), w.sim.repairs().yard_of(w.rship)), (None, facility.then_some(yard)), "{what}: whole");
        }
    }
}

/// A class without `repairRate` repairs at the engine's 0.2 in the Armada II family.
#[test]
fn a_repair_ship_without_a_repair_rate_repairs_at_the_engines_default() {
    use sta_content::Profile;
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let mut w = world_with(db_with(Some(profile), |u| u.repair.repair_rate = None), 150);
        assert!(!rejected(&w.order(vec![w.rship], w.ship)));
        // The enemy's cruiser, damaged alike, shows what the hull regenerates by itself.
        let (ship, foe) = (w.hull(w.ship), w.hull(w.foe));
        w.run(TICK_HZ);
        let gained = ((w.hull(w.ship) - ship) - (w.hull(w.foe) - foe)).to_f32();
        assert!((gained - 40.0).abs() < 1.0_f32, "{profile:?}: 100 x healthRate 2 x 0.2 a second, got {gained}");
    }
}

/// Roots: a repair ship lowered from high to medium autonomy on its way to a target it found itself stops there.
#[test]
fn a_roots_repair_ship_lowered_to_medium_autonomy_stops_closing_in() {
    let mut w = world_on(Some(sta_content::Profile::Fo4), 1500);
    w.sim.autonomy.set_for_test(w.rship, [2, 1]);
    w.run(4 * TICK_HZ + TICK_HZ);
    assert!(w.sim.unit(w.rship).unwrap().target.is_some(), "closing in");
    w.sim.autonomy.set_for_test(w.rship, [1, 1]);
    w.run(1);
    assert_eq!(w.sim.repairs().beam_of(w.rship), Some(w.ship), "it keeps the target");
    assert_eq!(w.sim.unit(w.rship).unwrap().target, None, "and moves no further");
}

/// A target at rest it gets no nearer to: the order ends, and the idle search leaves that target out until another order.
#[test]
fn a_repair_ship_that_gets_no_nearer_is_free_again_and_leaves_the_target_out() {
    let mut w = world(1000);
    let (rship, ship) = (w.rship, w.ship);
    w.order(vec![rship], ship);
    let at = w.sim.unit(rship).unwrap().pos;
    let held = |w: &mut W, ticks: u64| {
        for _ in 0..ticks {
            let u = w.sim.units.get_mut(rship).unwrap();
            (u.pos, u.speed) = (at, Fixed::ZERO);
            w.sim.step(&[]);
        }
    };
    held(&mut w, 30 * u64::from(TICK_HZ));
    assert_eq!(w.sim.repairs().beam_of(rship), Some(ship), "it keeps trying for a while");
    held(&mut w, 60 * u64::from(TICK_HZ));
    assert_eq!((w.sim.repairs().beam_of(rship), w.sim.unit(rship).unwrap().target), (None, None));

    w.sim.autonomy.set_for_test(rship, [2, 1]);
    held(&mut w, 10 * u64::from(TICK_HZ));
    assert_eq!(w.sim.repairs().beam_of(rship), None, "not again on its own");
    let mut copy = Sim::from_snapshot(&w.sim.snapshot(), w.sim.content.clone()).unwrap();
    for _ in 0..10 * TICK_HZ {
        copy.step(&[]);
    }
    assert_eq!(copy.repairs().beam_of(rship), None, "after a load neither");
    w.order(vec![rship], ship);
    assert_eq!(w.sim.repairs().beam_of(rship), Some(ship), "an order tries again");
    w.sim.repairs.end(rship);
    w.sim.set_target(rship, None);
    // In range it is repaired as any other.
    w.sim.units.get_mut(ship).unwrap().pos = v(0, 150);
    w.run(10 * TICK_HZ);
    assert!(w.hull(ship) > Fixed::from_int(700));
}

/// A station whose outline is much longer than its class radius: the ship beams it from the outline's edge, farther off
/// than the beam's range by the class radii.
#[test]
fn a_long_station_is_repaired_from_the_edge_of_its_outline() {
    let profile = sta_content::Profile::Sta2Classic;
    let base = db_with(Some(profile), |r| r.radius = Fixed::from_int(60));
    let mut b = ContentDb::builder().profile(profile).features(profile.features());
    for w in base.weapons() {
        b = b.weapon(w.clone());
    }
    for mut u in base.units().cloned() {
        if u.odf == "fx_yard" {
            u.hull = Fixed::from_int(1000);
            u.stats.health_rate = Some(Fixed::from_int(2));
            u.radius = Fixed::from_int(100);
            u.shield_geometry = Some(sta_content::def::ShieldGeometry { centre: Vec3::ZERO, axes: Vec3::from_f32([150.0, 80.0, 600.0]) });
        }
        b = b.unit(u);
    }
    let d = Arc::new(b.build().unwrap());
    let mut w = world_with(Arc::clone(&d), 9000);
    let yard = w.sim.spawn_def(d.key("fx_yard").unwrap(), PlayerId(1), v(0, 1200), (Fixed::ZERO, Fixed::ONE)).unwrap();
    w.sim.units.get_mut(yard).unwrap().hull[0] = Fixed::from_int(500);
    w.order(vec![w.rship], yard);
    w.run(60 * TICK_HZ);
    // Its own regeneration is 2 a second, the beam 50.
    assert_eq!(w.hull(yard), Fixed::from_int(1000));
    assert_eq!(w.sim.repairs().beam_of(w.rship), None, "done");
}

/// What a repair ship is at work on is its target within the beam's range, not one it is still flying to.
#[test]
fn a_beam_is_at_work_only_within_its_range() {
    for (gap, works) in [(150, true), (1500, false)] {
        let mut w = world(gap);
        let (rship, ship) = (w.rship, w.ship);
        assert!(!rejected(&w.order(vec![rship], ship)));
        assert_eq!(w.sim.repairs().beam_of(rship), Some(ship));
        let db = w.sim.content.clone().unwrap();
        assert_eq!(w.sim.beamed(&db).map(|(t, _)| t).collect::<Vec<_>>(), if works { vec![ship] } else { vec![] }, "{gap}");
    }
}
