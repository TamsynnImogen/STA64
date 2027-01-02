//! Which order a `replacementMaintainOrders` weapon hands on, per game (read from the hooks,
//! static). Invented names and values.

use std::sync::Arc;

use sta_content::{A2Effect, A2SpecialDef, A2Target, ContentDb, DefRef, Hardpoint, Profile, UnitDef, WeaponDef, WeaponKind};
use sta_core::{EntityId, Fixed, PlayerId, Vec3};

use super::{CarriedOrder, OrderRecords};
use crate::command::{Command, CommandKind, Edit, MoveMode, Order, Target};
use crate::orders::Job;
use crate::replacement::script_replace_tests::{content_with, spawn, world_of};
use crate::{Sim, WorldSource};

const OWNER: PlayerId = PlayerId(1);
const HOOKS: [Profile; 3] = [Profile::Fo3, Profile::FleetOps4, Profile::Fo4];
/// The hooks that record the kind of order only.
const BY_KIND: [Profile; 2] = [Profile::FleetOps4, Profile::Fo4];

fn n(v: i32) -> Fixed {
    Fixed::from_int(v)
}

fn at(x: i32, z: i32) -> Vec3 {
    Vec3 { x: n(x), y: Fixed::ZERO, z: n(z) }
}

/// A game where `class` carries a weapon that replaces it by its own class (`odf` appended).
fn swap_world(profile: Profile, class: &str, odf: &str, edit: impl Fn(&mut UnitDef)) -> (Sim, Arc<ContentDb>) {
    let mut weapon = WeaponDef::new("rx_swap", "replaceweapon", WeaponKind::Beam);
    let raw = sta_odf::resolve("rx_swap", &mut |_| Some(format!(
        "classLabel = replaceweapon\nreplacement0Class0 = {class}\n{odf}"
    ))).unwrap();
    weapon.replace = sta_content::lifecycle::replace_def(&raw);
    weapon.refire = 60;
    let mut jammer = WeaponDef::new("rx_jammer", "rx_jammer", WeaponKind::Beam);
    jammer.base.special = Some(true);
    jammer.range = n(200);
    jammer.a2_special = Some(A2SpecialDef {
        effect: A2Effect::SensorJammer, target: A2Target::Point, duration: 7, flight: 100,
        max_targets: 1, hit_condition: 0, projectile: false,
    });
    world_of(content_with(profile, vec![weapon, jammer], |u| {
        edit(u);
        if u.odf == class {
            u.hardpoints.push(Hardpoint { weapon: DefRef::new("rx_swap"), node: "hp09".into(), arc: None });
        }
    }))
}

/// A special weapon in the first slot, to be ordered out of reach.
fn jammer(u: &mut UnitDef) {
    if u.odf == "fx_cruiser" {
        u.hardpoints.push(Hardpoint { weapon: DefRef::new("rx_jammer"), node: "hp08".into(), arc: None });
    }
}

const KEEP: &str = "replacementMaintainOrders = 1\ntransferStats = 1\n";

fn give(sim: &mut Sim, order: Order) {
    sim.step(&[Command { player: OWNER, seq: 0, kind: CommandKind::Order(order) }]);
}

/// Replace `id`; the new craft.
fn swap(sim: &mut Sim, db: &ContentDb, id: EntityId) -> EntityId {
    let def = db.unit(sim.units.get(id).unwrap().def).unwrap();
    let index = def.hardpoints.len() - 1;
    let weapon = db.weapon(def.hardpoints[index].weapon.key).unwrap().clone();
    assert!(sim.execute_replacement(db, id, index, &weapon, Target::None, true), "the weapon fires");
    sim.units.iter().map(|u| u.id).max().unwrap()
}

/// `id` leaves its order for a special weapon's, as an order out of reach does.
fn hold_special(sim: &mut Sim, db: &ContentDb, id: EntityId) {
    give(sim, Order::Stop { units: vec![id] });
    sim.hold_a2_special(db, id, 0, Target::Point(at(0, 9000)));
    assert!(sim.scripted.a1_special_pending(id));
}

fn target(sim: &Sim, id: EntityId) -> Option<Vec3> {
    sim.units.get(id).unwrap().target
}

#[test]
fn a_finished_move_is_not_handed_on() {
    for profile in HOOKS {
        let (mut sim, db) = swap_world(profile, "fx_cruiser", KEEP, |_| {});
        let old = spawn(&mut sim, &db, "fx_cruiser", 1, 0);
        give(&mut sim, Order::move_to(vec![old], at(0, 300), false));
        assert_eq!(sim.replacements.orders.rows().len(), 1, "{profile:?}: under way");
        for _ in 0..1800 { sim.step(&[]); }
        assert_eq!(target(&sim, old), None, "{profile:?}: arrived");
        assert!(sim.replacements.orders.is_empty(), "{profile:?}: nothing left to hand on");
        let new = swap(&mut sim, &db, old);
        assert_eq!(target(&sim, new), None, "{profile:?}");
    }
}

/// A warp move goes on as a plain one, except in 3.x, whose hook keeps the whole order.
#[test]
fn a_warp_move_goes_on_at_warp_only_in_three_x() {
    for profile in HOOKS {
        let (mut sim, db) = swap_world(profile, "fx_cruiser", KEEP, |_| {});
        let old = spawn(&mut sim, &db, "fx_cruiser", 1, 0);
        assert!(sim.apply_scripted(OWNER, &Order::MoveWarp { units: vec![old], to: at(0, 9000), queue: false, mode: None }));
        assert_eq!(sim.scripted.job(old), Some(&Job::Warp));
        let new = swap(&mut sim, &db, old);
        assert!(target(&sim, new).is_some(), "{profile:?}");
        assert_eq!(sim.scripted.job(new) == Some(&Job::Warp), profile == Profile::Fo3, "{profile:?}");
    }
}

/// A patrol goes on to its last point.
#[test]
fn a_patrol_of_several_points_goes_on_to_the_last() {
    for profile in HOOKS {
        let (mut sim, db) = swap_world(profile, "fx_cruiser", KEEP, |_| {});
        let old = spawn(&mut sim, &db, "fx_cruiser", 1, 0);
        give(&mut sim, Order::Patrol { units: vec![old], points: vec![at(0, 0), at(0, 5000), at(5000, 5000)] });
        let new = swap(&mut sim, &db, old);
        assert!(matches!(sim.scripted.job(new), Some(Job::Patrol { points, .. }) if points.len() == 2 && points[1] == at(5000, 5000)), "{profile:?}");
    }
}

/// A patrol a mission script gave goes on as a plain move to its last point.
#[test]
fn a_scripts_patrol_goes_on_as_a_move() {
    for profile in HOOKS {
        let (mut sim, db) = swap_world(profile, "fx_cruiser", KEEP, |_| {});
        let old = spawn(&mut sim, &db, "fx_cruiser", 1, 0);
        let order = Order::Patrol { units: vec![old], points: vec![at(0, 0), at(0, 5000), at(5000, 5000)] };
        sim.step(&[Command { player: OWNER, seq: 0, kind: CommandKind::ScriptOrder(order) }]);
        let mut sim = Sim::from_snapshot(&sim.snapshot(), Some(db.clone())).unwrap();
        assert!(matches!(sim.scripted.job(old), Some(Job::Patrol { .. })), "{profile:?}: the old craft patrols");
        let new = swap(&mut sim, &db, old);
        assert_eq!((sim.scripted.job(new), target(&sim, new)), (None, Some(at(5000, 5000))), "{profile:?}");
    }
}

/// A ship of a formation move, leader or not, goes on to the plain point of the last order: not to its
/// slot beside the leader, and not shifted by an earlier move (measured in Roots).
#[test]
fn a_formation_ship_goes_on_to_the_ordered_point() {
    let goal = at(0, 7000);
    for profile in HOOKS {
        for (earlier, replace_leader) in [(false, false), (true, false), (true, true)] {
            let (mut sim, db) = swap_world(profile, "fx_cruiser", KEEP, |_| {});
            let units: Vec<EntityId> = [0, 300, 600].map(|x| spawn(&mut sim, &db, "fx_cruiser", 1, x)).to_vec();
            for to in earlier.then(|| at(3000, 3000)).into_iter().chain([goal]) {
                give(&mut sim, Order::Move { units: units.clone(), to, queue: false, mode: Some(MoveMode::Formation) });
                for _ in 0..60 { sim.step(&[]); }
            }
            let leader = sim.groups.of_entity(units[0]).expect("a group").leader;
            let old = *units.iter().find(|&&id| (id == leader) == replace_leader).unwrap();
            assert!(replace_leader || target(&sim, old) != Some(goal), "{profile:?}: the follower flies to its slot");
            let new = swap(&mut sim, &db, old);
            assert_eq!(target(&sim, new), Some(goal), "{profile:?}, earlier move {earlier}, leader {replace_leader}");
        }
    }
}

/// A queued move given to several craft goes on to its plain point, not to the craft's slot there: while
/// it is queued and once it is flown, in a formation or not, and after a save (measured in Roots).
#[test]
fn a_queued_move_of_several_ships_goes_on_to_the_ordered_point() {
    let last = at(3000, 7000);
    for profile in HOOKS {
        for mode in [MoveMode::Formation, MoveMode::Group] {
            for flown in [false, true] {
                let (mut sim, db) = swap_world(profile, "fx_cruiser", KEEP, |_| {});
                let units: Vec<EntityId> = [0, 300, 600].map(|x| spawn(&mut sim, &db, "fx_cruiser", 1, x)).to_vec();
                for (to, queue) in [(at(0, 6000), false), (last, true)] {
                    give(&mut sim, Order::Move { units: units.clone(), to, queue, mode: Some(mode) });
                }
                let slots: Vec<Vec3> = units.iter().map(|&id| *sim.movement.course(id).unwrap().waypoints.last().unwrap()).collect();
                assert!(slots.iter().any(|slot| *slot != last), "{profile:?}: the craft have slots of their own");
                if flown {
                    for &id in &units {
                        sim.leave_group(id);
                        sim.set_target(id, None);
                    }
                    sim.step(&[]);
                    assert!(units.iter().zip(&slots).all(|(&id, slot)| target(&sim, id) == Some(*slot)), "{profile:?}: on the queued leg");
                }
                for &old in &units {
                    let mut sim = Sim::from_snapshot(&sim.snapshot(), Some(db.clone())).unwrap();
                    let new = swap(&mut sim, &db, old);
                    assert_eq!(target(&sim, new), Some(last), "{profile:?} {mode:?}, on that leg: {flown}");
                }
                // Another order ends the record of the queued move.
                give(&mut sim, Order::Stop { units });
                sim.step(&[]);
                assert!(sim.replacements.orders.saved().1.is_empty(), "{profile:?} {mode:?}, on that leg: {flown}");
            }
        }
    }
}

/// Attack, attack on a point, search and destroy and scout go on as they are in every hook.
#[test]
fn combat_orders_and_scout_go_on() {
    for profile in HOOKS {
        for kind in 0..4 {
            let (mut sim, db) = swap_world(profile, "fx_cruiser", KEEP, |_| {});
            let old = spawn(&mut sim, &db, "fx_cruiser", 1, 0);
            let enemy = spawn(&mut sim, &db, "fx_station", 2, 6000);
            let (units, point) = (vec![old], at(0, 5000));
            let (order, carried) = match kind {
                0 => (Order::Attack { units, target: enemy }, CarriedOrder::Attack(enemy)),
                1 => (Order::AttackPoint { units, at: point }, CarriedOrder::AttackPoint(point)),
                2 => (Order::SearchAndDestroy { units }, CarriedOrder::SearchAndDestroy),
                _ => (Order::Scout { units }, CarriedOrder::Scout),
            };
            give(&mut sim, order);
            assert_eq!(sim.replacements.orders.rows(), [(old, carried)], "{profile:?}: recorded");
            let new = swap(&mut sim, &db, old);
            let job = sim.scripted.job(new);
            assert!(match kind {
                0 => sim.weapons.attack_of(new) == Some(enemy),
                1 => matches!(job, Some(Job::AttackPoint { at }) if *at == point),
                2 => matches!(job, Some(Job::SearchAndDestroy)),
                _ => matches!(job, Some(Job::Scout { .. })),
            }, "{profile:?}: {carried:?} goes on, not {job:?}");
        }
    }
}

/// While the craft carries out a special weapon's order, the order before it is handed on.
#[test]
fn a_special_weapons_order_leaves_the_order_before_it() {
    for profile in HOOKS {
        let (mut sim, db) = swap_world(profile, "fx_cruiser", KEEP, jammer);
        let old = spawn(&mut sim, &db, "fx_cruiser", 1, 0);
        let goal = at(0, 8000);
        give(&mut sim, Order::move_to(vec![old], goal, false));
        let restored = Sim::from_snapshot(&sim.snapshot(), Some(db.clone())).unwrap();
        assert_eq!((restored.digest(), restored.replacements.orders.rows()), (sim.digest(), sim.replacements.orders.rows()));
        // The special's order takes the craft over within the tick: no record of the stop.
        sim.set_target(old, None);
        sim.hold_a2_special(&db, old, 0, Target::Point(at(0, 9000)));
        assert!(sim.scripted.a1_special_pending(old));
        sim.record_carried_orders(&db);
        assert_eq!(sim.replacements.orders.rows(), [(old, CarriedOrder::Move(goal))], "{profile:?}");
        let new = swap(&mut sim, &db, old);
        assert_eq!(target(&sim, new), Some(goal), "{profile:?}: the move before it");
        assert!(!sim.replacements.orders.rows().iter().any(|(id, _)| *id == old), "{profile:?}: gone with the old craft");

        // After a stop there is nothing before it.
        let old = spawn(&mut sim, &db, "fx_cruiser", 1, 2000);
        hold_special(&mut sim, &db, old);
        let new = swap(&mut sim, &db, old);
        assert_eq!(target(&sim, new), None, "{profile:?}: a stop");
    }
}

/// A record goes with the craft it names; a load refuses what a game could not have written.
#[test]
fn a_record_is_dropped_with_the_craft_it_names() {
    let (mut sim, db) = swap_world(Profile::Fo4, "fx_cruiser", KEEP, |_| {});
    let old = spawn(&mut sim, &db, "fx_cruiser", 1, 0);
    let ward = spawn(&mut sim, &db, "fx_frigate", 1, 500);
    give(&mut sim, Order::Guard { units: vec![old], ward });
    let rows = sim.replacements.orders.rows();
    assert_eq!(rows, [(old, CarriedOrder::Guard(ward))]);
    let load = |rows, db: Option<&ContentDb>| OrderRecords::from_saved((rows, Vec::new()), &sim.units, db).is_some();
    let ends = [Vec3::ZERO; 2];
    assert!(OrderRecords::from_saved((Vec::new(), vec![(old, ends)]), &sim.units, Some(&db)).is_some());
    assert!(OrderRecords::from_saved((Vec::new(), vec![(EntityId(999), ends)]), &sim.units, Some(&db)).is_none(), "an unknown craft's queued move");
    assert!(load(rows.clone(), Some(&*db)));
    assert!(!load(vec![(old, CarriedOrder::Guard(EntityId(999)))], Some(&*db)), "an unknown ward");
    assert!(!load(vec![(EntityId(999), CarriedOrder::Scout)], Some(&*db)), "an unknown craft");
    assert!(!load(vec![rows[0]; 2], Some(&*db)), "repeated");
    let (_, stock) = swap_world(Profile::Sta2Classic, "fx_cruiser", KEEP, |_| {});
    assert!(!load(rows, Some(&*stock)), "a game without the hook");
    sim.replacements.remove(ward);
    assert!(sim.replacements.orders.is_empty());
}

/// What an order names may leave in the tick's commands, before the orders are recorded and while
/// the craft's job still names it: the save made then loads.
#[test]
fn an_order_naming_something_gone_is_not_recorded() {
    let removed = |mut sim: Sim, db: &Arc<ContentDb>, old: EntityId, gone: EntityId| {
        assert_eq!(sim.replacements.orders.rows().len(), 1, "recorded");
        sim.step(&[Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(Edit::Remove(gone)) }]);
        assert!(!sim.units.contains(gone));
        assert!(sim.replacements.orders.rows().iter().all(|(id, order)| *id == old && order.target().is_none()));
        let loaded = Sim::from_snapshot(&sim.snapshot(), Some(db.clone())).expect("the save loads");
        assert_eq!(loaded.digest(), sim.digest());
    };
    for profile in HOOKS {
        let (mut sim, db) = swap_world(profile, "fx_cruiser", KEEP, |_| {});
        let old = spawn(&mut sim, &db, "fx_cruiser", 1, 0);
        let ward = spawn(&mut sim, &db, "fx_frigate", 1, 500);
        give(&mut sim, Order::Guard { units: vec![old], ward });
        removed(sim, &db, old, ward);

        let (mut sim, db) = swap_world(profile, "fx_miner", KEEP, |_| {});
        let old = spawn(&mut sim, &db, "fx_miner", 1, 0);
        let moon = spawn(&mut sim, &db, "fx_moon", 0, 4000);
        give(&mut sim, Order::Mine { units: vec![old], node: moon });
        removed(sim, &db, old, moon);
    }
}

/// The wait in a gate's queue is not recorded: the move before it stays.
#[test]
fn a_gates_queue_leaves_the_order_before_it() {
    let goal = at(0, 8000);
    for profile in HOOKS {
        let (mut sim, db) = swap_world(profile, "fx_cruiser", KEEP, |_| {});
        let old = spawn(&mut sim, &db, "fx_cruiser", 1, 0);
        let gate = spawn(&mut sim, &db, "fx_moon", 0, 4000);
        give(&mut sim, Order::move_to(vec![old], goal, false));
        sim.wormhole_transit.stuffed.push(crate::wormholes::transit::StuffedCraft { gate, craft: old, origin: Vec3::ZERO });
        sim.set_target(old, None);
        sim.record_carried_orders(&db);
        assert_eq!(sim.replacements.orders.rows(), [(old, CarriedOrder::Move(goal))], "{profile:?}");
    }
}

/// Repair trips: the priority stays, and only 3.x keeps the yard; a craft that has just left its
/// build yard is on no such trip.
#[test]
fn a_repair_trip_goes_on_with_its_priority() {
    for profile in HOOKS {
        for priority in [false, true] {
            let (mut sim, db) = swap_world(profile, "fx_cruiser", KEEP, |u| {
                if u.odf == "fx_yard" { u.repair.repair_facility = Some(true); }
            });
            let near = spawn(&mut sim, &db, "fx_yard", 1, 1500);
            let far = spawn(&mut sim, &db, "fx_yard", 1, -9000);
            let old = spawn(&mut sim, &db, "fx_cruiser", 1, 0);
            let hull = &mut sim.units.get_mut(old).unwrap().hull;
            hull[0] = hull[1] * Fixed::from_f64(0.5);
            let (units, yard) = (vec![old], Some(far));
            give(&mut sim, if priority { Order::PriorityRepair { units, yard } } else { Order::Repair { units, yard } });
            assert_eq!(sim.repairs.yard_of(old), Some(far), "{profile:?}: on its way");
            let new = swap(&mut sim, &db, old);
            let expected = if profile == Profile::Fo3 { far } else { near };
            assert_eq!((sim.repairs.yard_of(new), sim.repairs.is_priority(new)), (Some(expected), priority), "{profile:?}");
        }
    }
}

/// A trip to be decommissioned goes on, to the yard named only in 3.x.
#[test]
fn a_decommission_goes_on() {
    for profile in HOOKS {
        let (mut sim, db) = swap_world(profile, "fx_cruiser", KEEP, |u| {
            if u.odf == "fx_yard" { u.repair.decommission_facility = Some(true); }
        });
        let near = spawn(&mut sim, &db, "fx_yard", 1, 1500);
        let far = spawn(&mut sim, &db, "fx_yard", 1, -9000);
        let old = spawn(&mut sim, &db, "fx_cruiser", 1, 0);
        give(&mut sim, Order::Decommission { units: vec![old], yard: Some(far) });
        assert_eq!(sim.recycles.job_of(old).and_then(|job| job.yard), Some(far), "{profile:?}");
        let new = swap(&mut sim, &db, old);
        let expected = if profile == Profile::Fo3 { far } else { near };
        assert_eq!(sim.recycles.job_of(new).and_then(|job| job.yard), Some(expected), "{profile:?}");
    }
}

/// Mining goes on; only 3.x keeps the resource the player chose.
#[test]
fn mining_goes_on_at_the_chosen_moon_only_in_three_x() {
    for profile in HOOKS {
        let (mut sim, db) = swap_world(profile, "fx_miner", KEEP, |_| {});
        let old = spawn(&mut sim, &db, "fx_miner", 1, 0);
        let moon = spawn(&mut sim, &db, "fx_moon", 0, 4000);
        give(&mut sim, Order::Mine { units: vec![old], node: moon });
        assert_eq!(sim.economy.mining_node(old), Some(moon), "{profile:?}");
        let new = swap(&mut sim, &db, old);
        assert!(sim.economy.is_mining(new), "{profile:?}");
        assert_eq!(sim.economy.mining_node(new) == Some(moon), profile == Profile::Fo3, "{profile:?}");
    }
}

/// What 4.0 and Roots do not record leaves the order before it; an attack without a target is
/// recorded once it has one.
#[test]
fn an_attack_without_a_target_leaves_the_order_before_it() {
    for profile in BY_KIND {
        let (mut sim, db) = swap_world(profile, "fx_cruiser", KEEP, |_| {});
        let old = spawn(&mut sim, &db, "fx_cruiser", 1, 0);
        let goal = at(0, 8000);
        give(&mut sim, Order::move_to(vec![old], goal, false));
        assert!(sim.apply_scripted(OWNER, &Order::AttackAny { units: vec![old] }));
        let new = swap(&mut sim, &db, old);
        assert_eq!(target(&sim, new), Some(goal), "{profile:?}");
    }
}

/// Without the key nothing is recorded or handed on.
#[test]
fn nothing_is_recorded_without_the_key() {
    let (mut sim, db) = swap_world(Profile::Fo4, "fx_cruiser", "", |_| {});
    let old = spawn(&mut sim, &db, "fx_cruiser", 1, 0);
    give(&mut sim, Order::move_to(vec![old], at(0, 8000), false));
    assert!(sim.replacements.orders.is_empty());
    let new = swap(&mut sim, &db, old);
    assert_eq!(target(&sim, new), None);
}

/// The ships behind a formation's leader go on to the goal when a weapon swaps the leader on the way, whether or not
/// the new craft gets its order: the next in line leads.
#[test]
fn a_formation_goes_on_when_its_leader_is_swapped() {
    let goal = at(0, 5000);
    for profile in HOOKS {
        for keys in [KEEP, ""] {
            let (mut sim, db) = swap_world(profile, "fx_cruiser", keys, |_| {});
            let units: Vec<EntityId> = [0, 300, 600, 900].map(|x| spawn(&mut sim, &db, "fx_cruiser", 1, x)).to_vec();
            give(&mut sim, Order::Move { units: units.clone(), to: goal, queue: false, mode: Some(MoveMode::Formation) });
            for _ in 0..60 { sim.step(&[]); }
            let leader = sim.groups.of_entity(units[0]).expect("a group").leader;
            swap(&mut sim, &db, leader);
            let rest: Vec<EntityId> = units.iter().copied().filter(|&id| id != leader).collect();
            for _ in 0..180 * sta_core::TICK_HZ {
                for e in sim.step(&[]).events {
                    assert!(!matches!(e, crate::SimEvent::OrderAbandoned { .. }), "{profile:?} {keys:?}: {e:?}");
                }
            }
            for id in rest {
                let u = sim.unit(id).unwrap();
                assert!(u.target.is_none() && (u.pos.z - goal.z).abs() < n(1200), "{profile:?} {keys:?}: {id:?} at {:?}", u.pos.to_f32());
            }
        }
    }
}
