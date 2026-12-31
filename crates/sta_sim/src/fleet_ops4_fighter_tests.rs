//! The Fleet Operations hooks' fighters round their carrier. Class names are invented and the scenes authored, on the
//! SIM-36 stand-in ships (`approach_tests::db`).

use std::sync::Arc;

use sta_content::{ContentDb, Controller, Lookup, Profile, def::FighterDef};
use sta_core::{EntityId, Fixed, PlayerId, TICK_HZ, Vec3};

use crate::command::{AlertState, Command, CommandKind, Order};
use crate::movement::approach_tests;
use crate::{Sim, SimEvent, WorldSource};

const HOOKS: [Profile; 3] = [Profile::Fo3, Profile::FleetOps4, Profile::Fo4];
const RANGE: i32 = 800;

fn v(x: i32, z: i32) -> Vec3 {
    Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::from_int(z) }
}

/// The stand-in ships and `st_wasp`, a fighter that flies for the armed `st_seer` and the unarmed `st_target`.
fn scene(profile: Profile) -> (Sim, Arc<ContentDb>) {
    let base = approach_tests::db(profile, None);
    let mut b = ContentDb::builder().profile(profile).features(profile.features());
    for w in base.weapons() {
        b = b.weapon(w.clone());
    }
    for u in base.units() {
        b = b.unit(u.clone());
    }
    let mut wasp = base.unit(base.key("st_seer").unwrap()).unwrap().clone();
    wasp.odf = "st_wasp".into();
    wasp.controller = Some(Controller::Fighter);
    wasp.fighter = Some(FighterDef {
        carriers: Lookup { base: Fixed::ZERO, rows: [("st_seer".into(), Fixed::ONE), ("st_target".into(), Fixed::ONE)].into() },
        operation_range: Fixed::from_int(RANGE),
    });
    let db = Arc::new(b.unit(wasp).build().unwrap());
    (approach_tests::sim_with(Arc::clone(&db)), db)
}

fn spawn(sim: &mut Sim, db: &ContentDb, def: &str, player: u8, at: Vec3) -> EntityId {
    sim.spawn_def(db.key(def).unwrap(), PlayerId(player), at, (Fixed::ZERO, Fixed::ONE)).unwrap()
}

fn give(sim: &mut Sim, player: u8, order: Order) {
    WorldSource::step(sim, &[Command { player: PlayerId(player), seq: 0, kind: CommandKind::Order(order) }]);
}

fn apart(sim: &Sim, a: EntityId, b: EntityId) -> f32 {
    let (a, b) = (sim.unit(a).unwrap().pos, sim.unit(b).unwrap().pos);
    ((a.x - b.x).to_f32().powi(2) + (a.z - b.z).to_f32().powi(2)).sqrt()
}

fn run(sim: &mut Sim, seconds: u32) -> Vec<SimEvent> {
    (0..seconds * TICK_HZ).flat_map(|_| WorldSource::step(sim, &[]).events).collect()
}

/// It keeps moving round the carrier, on every side of it, and is never given up as stuck; one that is far off comes
/// to it first, and it comes along when the carrier leaves.
#[test]
fn an_idle_fighter_circles_its_carrier() {
    for profile in HOOKS {
        let (mut sim, db) = scene(profile);
        let carrier = spawn(&mut sim, &db, "st_target", 1, v(0, 0));
        let wasp = spawn(&mut sim, &db, "st_wasp", 1, v(1500, 0));
        run(&mut sim, 30);
        let mut sides = std::collections::BTreeSet::new();
        for _ in 0..90 * TICK_HZ {
            let events = WorldSource::step(&mut sim, &[]).events;
            assert!(!events.iter().any(|e| matches!(e, SimEvent::OrderAbandoned { .. })), "{profile:?}");
            let (u, c) = (sim.unit(wasp).unwrap(), sim.unit(carrier).unwrap());
            assert!(u.speed > Fixed::ZERO, "{profile:?}: it stands");
            assert!(apart(&sim, wasp, carrier) < 600.0, "{profile:?}: {} away", apart(&sim, wasp, carrier));
            sides.insert((u.pos.x > c.pos.x, u.pos.z > c.pos.z));
        }
        assert_eq!(sides.len(), 4, "{profile:?}: all round it");
        give(&mut sim, 1, Order::move_to(vec![carrier], v(0, 5000), false));
        run(&mut sim, 60);
        assert!(sim.unit(carrier).unwrap().pos.z > Fixed::from_int(4500), "{profile:?}: the carrier got away from it");
        assert!(apart(&sim, wasp, carrier) < 600.0, "{profile:?}: it came along");
    }
}

/// The enemy the carrier fights counts by its distance from the carrier. The fight ends with the carrier's.
#[test]
fn a_fighter_fights_whom_its_carrier_fights_within_operation_range() {
    for profile in HOOKS {
        for (distance, joins) in [(RANGE - 100, true), (RANGE + 400, false)] {
            let (mut sim, db) = scene(profile);
            let carrier = spawn(&mut sim, &db, "st_seer", 1, v(0, 0));
            let wasp = spawn(&mut sim, &db, "st_wasp", 1, v(0, -100));
            let foe = spawn(&mut sim, &db, "st_target", 2, v(0, distance));
            give(&mut sim, 1, Order::Alert { units: vec![carrier, wasp], level: AlertState::Green });
            run(&mut sim, 2);
            assert_eq!(sim.weapons.attack_of(wasp), None, "{profile:?}: nobody fights yet");
            give(&mut sim, 1, Order::Attack { units: vec![carrier], target: foe });
            WorldSource::step(&mut sim, &[]);
            assert_eq!(sim.weapons.attack_of(wasp), joins.then_some(foe), "{profile:?}, enemy at {distance}");
            if !joins {
                continue;
            }
            assert!(run(&mut sim, 20).iter().any(|e| matches!(e, SimEvent::Fired { shooter, .. } if *shooter == wasp)), "{profile:?}: it fires, whatever its alert");
            // A load on the way changes nothing.
            let mut loaded = Sim::from_snapshot(&sim.snapshot(), Some(Arc::clone(&db))).unwrap();
            for _ in 0..TICK_HZ {
                assert_eq!(WorldSource::step(&mut sim, &[]).view.digest, WorldSource::step(&mut loaded, &[]).view.digest, "{profile:?}");
            }
            give(&mut sim, 1, Order::Stop { units: vec![carrier] });
            run(&mut sim, 2);
            assert_eq!(sim.weapons.attack_of(wasp), None, "{profile:?}: back to its circles");
            run(&mut sim, 20);
            assert!(apart(&sim, wasp, carrier) < 600.0, "{profile:?}");
        }
    }
}

/// An unarmed carrier's attacker is fought too. With the carrier's enemy changed, 3.x ends its fight first.
#[test]
fn a_fighter_defends_its_carrier_and_changes_enemy_with_it_in_the_four_x_hooks() {
    for profile in HOOKS {
        let (mut sim, db) = scene(profile);
        let carrier = spawn(&mut sim, &db, "st_target", 1, v(0, 0));
        let wasp = spawn(&mut sim, &db, "st_wasp", 1, v(0, -100));
        let foe = spawn(&mut sim, &db, "st_seer", 2, v(0, 350));
        give(&mut sim, 2, Order::Attack { units: vec![foe], target: carrier });
        let fought = (0..20 * TICK_HZ).any(|_| {
            WorldSource::step(&mut sim, &[]);
            sim.weapons.attack_of(wasp) == Some(foe)
        });
        assert!(fought, "{profile:?}");

        let (mut sim, db) = scene(profile);
        let carrier = spawn(&mut sim, &db, "st_seer", 1, v(0, 0));
        let wasp = spawn(&mut sim, &db, "st_wasp", 1, v(0, -100));
        let [first, second] = [v(-200, 300), v(200, 300)].map(|at| spawn(&mut sim, &db, "st_target", 2, at));
        for target in [first, second] {
            give(&mut sim, 1, Order::Attack { units: vec![carrier], target });
            WorldSource::step(&mut sim, &[]);
        }
        let want = if profile == Profile::Fo3 { first } else { second };
        assert_eq!(sim.weapons.attack_of(wasp), Some(want), "{profile:?}");
    }
}

/// It joins no fight near it that is not its carrier's, and flies off to no other place.
#[test]
fn a_fighter_with_a_carrier_has_no_fight_and_no_way_of_its_own() {
    for profile in HOOKS {
        let (mut sim, db) = scene(profile);
        let carrier = spawn(&mut sim, &db, "st_target", 1, v(0, 0));
        let wasp = spawn(&mut sim, &db, "st_wasp", 1, v(0, -100));
        let mate = spawn(&mut sim, &db, "st_seer", 1, v(1200, 0));
        let foe = spawn(&mut sim, &db, "st_seer", 2, v(1500, 0));
        give(&mut sim, 2, Order::Attack { units: vec![foe], target: mate });
        for _ in 0..15 * TICK_HZ {
            WorldSource::step(&mut sim, &[]);
            assert_eq!(sim.weapons.attack_of(wasp), None, "{profile:?}");
        }
        assert_eq!(sim.fleet_ops4.carrier_of(wasp), Some(carrier), "{profile:?}: the nearer one");
        give(&mut sim, 1, Order::move_to(vec![wasp], v(0, -4000), false));
        run(&mut sim, 20);
        assert!(apart(&sim, wasp, carrier) < 600.0, "{profile:?}: {} away", apart(&sim, wasp, carrier));
    }
}

/// Nothing is left to circle.
#[test]
fn a_fighter_that_loses_its_carrier_stops() {
    for profile in HOOKS {
        let (mut sim, db) = scene(profile);
        let carrier = spawn(&mut sim, &db, "st_target", 1, v(0, 0));
        let wasp = spawn(&mut sim, &db, "st_wasp", 1, v(0, -100));
        run(&mut sim, 5);
        assert_eq!(sim.circled_carrier(wasp), Some(carrier), "{profile:?}");
        sim.despawn_removed(carrier);
        run(&mut sim, 1);
        assert!(sim.unit(wasp).unwrap().target.is_none(), "{profile:?}");
        assert_eq!(sim.circled_carrier(wasp), None, "{profile:?}");
    }
}
