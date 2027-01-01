//! Guards, and the fighters of the Fleet Operations hooks, go into the gate their ward or carrier takes (Armada II
//! family; the Armada I follower is in the parent module).

use super::*;
use crate::orders::Job;
use sta_content::Profile;

const HZ: u32 = sta_core::TICK_HZ;
const NEAR: (i32, i32) = (1000, 0);
const FAR: (i32, i32) = (5000, 5000);

fn guard(seq: u32, units: Vec<EntityId>, ward: EntityId) -> Command {
    Command { player: PlayerId(1), seq, kind: CommandKind::Order(Order::Guard { units, ward }) }
}

fn ward_of(sim: &Sim, id: EntityId) -> Option<EntityId> {
    match sim.scripted.job(id) {
        Some(Job::Guard { ward, .. }) => Some(*ward),
        _ => None,
    }
}

fn apart(sim: &Sim, a: EntityId, b: EntityId) -> f32 {
    super::super::flat_distance(sim.unit(a).unwrap().pos, sim.unit(b).unwrap().pos).to_f32()
}

/// A ward at the origin and three guards around it, all of the class `guards`.
fn escort(d: &Arc<ContentDb>, guards: &str) -> (Sim, EntityId, Vec<EntityId>) {
    let (mut sim, ward, other) = world_of(d, &[NEAR, FAR], &[]);
    sim.despawn_removed(other);
    let class = d.key(guards).unwrap();
    let ids = [(-200, 0), (0, 200), (0, -200)].map(|(x, z)| sim.spawn_def(class, PlayerId(1), v(x, z), (Fixed::ONE, Fixed::ZERO)).unwrap()).to_vec();
    (sim, ward, ids)
}

/// Before: only the ward went in, and its guards flew the whole way across open space.
#[test]
fn guards_take_their_wards_gate_there_and_back_and_guard_on() {
    for profile in A2_FAMILY {
        let d = db_of(profile, false);
        let (mut sim, ward, guards) = escort(&d, "fx_cruiser");
        let all: Vec<EntityId> = std::iter::once(ward).chain(guards.iter().copied()).collect();
        sim.step(&[guard(1, guards.clone(), ward)]);
        for (seq, gate) in [(2, NEAR), (3, FAR)] {
            sim.step(&[move_order(PlayerId(1), seq, vec![ward], v(gate.0, gate.1))]);
            let mut through = step_through(&mut sim, HZ * 60);
            through.sort_unstable();
            assert_eq!(through, all, "{profile:?}, gate {gate:?}: each once");
            for &id in &guards {
                assert_eq!(ward_of(&sim, id), Some(ward), "{profile:?}: guards on");
                assert!(apart(&sim, id, ward) < 600.0, "{profile:?}: {} from its ward", apart(&sim, id, ward));
            }
            assert!(sim.wormhole_transit.ahead.is_empty() && sim.wormhole_transit.pending.is_empty(), "{profile:?}");
        }
    }
}

/// The guard is at the gate long before its ward: it goes through once, waits on the far side and does not come back.
#[test]
fn a_guard_through_before_its_ward_waits_on_the_far_side() {
    for profile in A2_FAMILY {
        let d = db_of(profile, false);
        let (mut sim, ward, other) = world_of(&d, &[NEAR, FAR], &[]);
        sim.despawn_removed(ward);
        sim.despawn_removed(other);
        let cruiser = d.key("fx_cruiser").unwrap();
        let h = (Fixed::ONE, Fixed::ZERO);
        let ward = sim.spawn_def(cruiser, PlayerId(1), v(-3500, 0), h).unwrap();
        let first = sim.spawn_def(cruiser, PlayerId(1), v(700, 0), h).unwrap();
        sim.step(&[guard(1, vec![first], ward), move_order(PlayerId(1), 2, vec![ward], v(NEAR.0, NEAR.1))]);
        assert_eq!(step_through(&mut sim, HZ * 15), [first], "{profile:?}");
        assert_eq!(sim.wormhole_transit.ahead.get(&first), Some(&label_id(&sim, "G0")), "{profile:?}");
        assert_eq!(ward_of(&sim, first), Some(ward), "{profile:?}");
        let waits = pos(&sim, first);
        // The memory is saved.
        let mut loaded = Sim::from_snapshot(&sim.snapshot(), Some(Arc::clone(&d))).unwrap();
        assert_eq!(loaded.wormhole_transit, sim.wormhole_transit, "{profile:?}");
        let mut through = Vec::new();
        for _ in 0..HZ * 60 {
            let (x, y) = (sim.step(&[]), loaded.step(&[]));
            assert_eq!(x.view.digest, y.view.digest, "{profile:?}");
            if through.is_empty() && sim.wormhole_transit.going_into(ward).is_none() {
                let at = pos(&sim, first);
                assert!((at.0 - waits.0).abs() < 5.0 && (at.1 - waits.1).abs() < 5.0, "{profile:?}: left its place for {at:?}");
            }
            through.extend(x.events.iter().filter_map(|e| match e {
                SimEvent::WormholeTransported { craft, .. } => Some(*craft),
                _ => None,
            }));
        }
        assert_eq!(through, [ward], "{profile:?}: the guard did not go in again");
        assert!(apart(&sim, first, ward) < 600.0, "{profile:?}");
        assert!(sim.wormhole_transit.ahead.is_empty(), "{profile:?}");
    }
}

/// A guard that waits beyond the gate and is promoted there keeps its place: the new craft does not fly back through.
#[test]
fn a_promoted_guard_still_waits_on_the_far_side() {
    for profile in A2_FAMILY {
        let d = db_of(profile, false);
        let (mut sim, ward, other) = world_of(&d, &[NEAR, FAR], &[]);
        sim.despawn_removed(ward);
        sim.despawn_removed(other);
        let cruiser = d.key("fx_cruiser").unwrap();
        let h = (Fixed::ONE, Fixed::ZERO);
        let ward = sim.spawn_def(cruiser, PlayerId(1), v(-3500, 0), h).unwrap();
        let first = sim.spawn_def(cruiser, PlayerId(1), v(700, 0), h).unwrap();
        sim.step(&[guard(1, vec![first], ward), move_order(PlayerId(1), 2, vec![ward], v(NEAR.0, NEAR.1))]);
        assert_eq!(step_through(&mut sim, HZ * 15), [first], "{profile:?}");
        let gate = label_id(&sim, "G0");
        assert_eq!(sim.wormhole_transit.ahead.get(&first), Some(&gate), "{profile:?}");
        let promoted = sim.promote_vessel(&d, first, cruiser).expect("exchanged");
        assert_eq!(sim.wormhole_transit.ahead.get(&promoted), Some(&gate), "{profile:?}");
        assert_eq!(step_through(&mut sim, HZ * 60), [ward], "{profile:?}: the guard did not go in again");
        assert_eq!(ward_of(&sim, promoted), Some(ward), "{profile:?}");
        assert!(apart(&sim, promoted, ward) < 600.0, "{profile:?}");
    }
}

#[test]
fn a_loader_refuses_an_escort_ahead_at_something_that_is_no_gate() {
    use crate::snapshot::chain;
    let d = db_of(Profile::Sta2Classic, false);
    let (sim, ward, guards) = escort(&d, "fx_cruiser");
    let rows: std::collections::BTreeMap<EntityId, EntityId> = [(guards[0], ward)].into();
    let bad = chain::with(&sim.snapshot(), chain::ESCORTS_AHEAD, chain::enc(&rows));
    assert!(chain::corrupt(&bad, Some(d)).contains("escorts ahead"));
}

/// Roots' entry check refuses the class: its guard order ends, and it stays behind.
#[test]
fn a_guard_the_gate_refuses_ends_its_order() {
    for profile in A2_FAMILY {
        let d = drone_db(profile);
        let (mut sim, ward, guards) = escort(&d, "fx_drone");
        sim.step(&[guard(1, guards.clone(), ward)]);
        sim.step(&[move_order(PlayerId(1), 2, vec![ward], v(NEAR.0, NEAR.1))]);
        let through = step_through(&mut sim, HZ * 60);
        let refused = profile == Profile::Fo4;
        assert_eq!(through.len(), if refused { 1 } else { 4 }, "{profile:?}");
        for &id in &guards {
            assert_eq!(ward_of(&sim, id), (!refused).then_some(ward), "{profile:?}");
        }
    }
}

/// The gate goes while the guards fly to it, by either end and as the only pair: they guard on. Before: they ended as
/// idle craft beside the lost gate.
#[test]
fn guards_guard_on_when_the_gate_goes() {
    for profile in A2_FAMILY {
        for end in 0..2 {
            let d = db_of(profile, false);
            let (mut sim, ward, guards) = escort(&d, "fx_cruiser");
            let gates = [label_id(&sim, "G0"), label_id(&sim, "G1")];
            sim.step(&[guard(1, guards.clone(), ward)]);
            sim.step(&[move_order(PlayerId(1), 2, vec![ward], v(NEAR.0, NEAR.1))]);
            assert!(guards.iter().all(|&id| sim.wormhole_transit.going_into(id).is_some()), "{profile:?}: on their way");
            sim.despawn_removed(gates[end]);
            assert!(step_through(&mut sim, HZ * 30).is_empty(), "{profile:?}, end {end}");
            for &id in &guards {
                assert_eq!(ward_of(&sim, id), Some(ward), "{profile:?}, end {end}");
                assert!(apart(&sim, id, ward) < 600.0, "{profile:?}, end {end}");
            }
        }
    }
}

/// The same with the guards in the entry queue already.
#[test]
fn guards_in_the_queue_guard_on_when_the_gate_goes() {
    let d = db_of(Profile::Sta2Classic, false);
    let (mut sim, ward, guards) = escort(&d, "fx_cruiser");
    let gate = label_id(&sim, "G0");
    sim.step(&[guard(1, guards.clone(), ward)]);
    sim.step(&[move_order(PlayerId(1), 2, vec![ward], v(NEAR.0, NEAR.1))]);
    for _ in 0..HZ * 30 {
        if guards.iter().any(|&id| sim.wormhole_transit.in_transit(id)) {
            break;
        }
        sim.step(&[]);
    }
    assert!(guards.iter().any(|&id| sim.wormhole_transit.in_transit(id)));
    sim.despawn_removed(gate);
    sim.step(&[]);
    assert!(guards.iter().all(|&id| ward_of(&sim, id) == Some(ward)));
}

/// A guard told again while it dives in keeps the note that it is through, and does not fly back.
#[test]
fn a_guard_ordered_again_in_the_queue_goes_through_once() {
    for profile in A2_FAMILY {
        let d = db_of(profile, false);
        let (mut sim, ward, other) = world_of(&d, &[NEAR, FAR], &[]);
        sim.despawn_removed(ward);
        sim.despawn_removed(other);
        let cruiser = d.key("fx_cruiser").unwrap();
        let h = (Fixed::ONE, Fixed::ZERO);
        let ward = sim.spawn_def(cruiser, PlayerId(1), v(-3500, 0), h).unwrap();
        let first = sim.spawn_def(cruiser, PlayerId(1), v(700, 0), h).unwrap();
        sim.step(&[guard(1, vec![first], ward), move_order(PlayerId(1), 2, vec![ward], v(NEAR.0, NEAR.1))]);
        for _ in 0..HZ * 15 {
            if sim.wormhole_transit.in_transit(first) {
                break;
            }
            sim.step(&[]);
        }
        assert!(sim.wormhole_transit.in_transit(first), "{profile:?}");
        sim.step(&[guard(3, vec![first], ward)]);
        assert_eq!(step_through(&mut sim, HZ * 90), [first, ward], "{profile:?}");
        assert_eq!(ward_of(&sim, first), Some(ward), "{profile:?}");
    }
}

/// The ward changes its mind: its guards turn back with it instead of flying on into the gate.
#[test]
fn guards_turn_back_with_a_ward_that_no_longer_goes_in() {
    for profile in A2_FAMILY {
        let d = db_of(profile, false);
        let (mut sim, ward, guards) = escort(&d, "fx_cruiser");
        sim.step(&[guard(1, guards.clone(), ward)]);
        sim.step(&[move_order(PlayerId(1), 2, vec![ward], v(NEAR.0, NEAR.1))]);
        assert!(guards.iter().all(|&id| sim.wormhole_transit.going_into(id).is_some()), "{profile:?}: on their way");
        sim.step(&[move_order(PlayerId(1), 3, vec![ward], v(-2500, 0))]);
        assert!(guards.iter().all(|&id| ward_of(&sim, id) == Some(ward)), "{profile:?}: they guard again");
        assert!(step_through(&mut sim, HZ * 60).is_empty(), "{profile:?}");
        assert!(guards.iter().all(|&id| apart(&sim, id, ward) < 600.0), "{profile:?}: beside the ward");
    }
}

/// The ward's engines fail on its way to the gate, whose queue takes no such craft: its guard turns back to it. Before:
/// the guard went through and waited on the far side for good.
#[test]
fn a_guard_does_not_go_ahead_of_a_ward_that_cannot_move() {
    use crate::view::UnitFlags;
    for profile in A2_FAMILY {
        let d = db_of(profile, false);
        let (mut sim, ward, other) = world_of(&d, &[NEAR, FAR], &[]);
        sim.despawn_removed(ward);
        sim.despawn_removed(other);
        let cruiser = d.key("fx_cruiser").unwrap();
        let h = (Fixed::ONE, Fixed::ZERO);
        let ward = sim.spawn_def(cruiser, PlayerId(1), v(-3500, 0), h).unwrap();
        let first = sim.spawn_def(cruiser, PlayerId(1), v(300, 0), h).unwrap();
        sim.step(&[guard(1, vec![first], ward), move_order(PlayerId(1), 2, vec![ward], v(NEAR.0, NEAR.1))]);
        assert!(sim.wormhole_transit.going_into(first).is_some(), "{profile:?}: sent ahead");
        let stuck = sim.units.get_mut(ward).unwrap();
        stuck.flags = stuck.flags.with(UnitFlags::ENGINES_OFF, true);
        assert!(step_through(&mut sim, HZ * 30).is_empty(), "{profile:?}: nobody goes through");
        assert!(sim.unit(ward).unwrap().flags.contains(UnitFlags::ENGINES_OFF), "{profile:?}");
        assert!(sim.wormhole_transit.going_into(first).is_none() && sim.wormhole_transit.ahead.is_empty(), "{profile:?}");
        assert_eq!(ward_of(&sim, first), Some(ward), "{profile:?}: it guards on");
    }
}

/// A guard taken over on its way to the gate drops what it carried there: it does not guard its old side's ward on.
#[test]
fn a_guard_that_changes_sides_on_the_way_to_the_gate_guards_nobody() {
    for profile in A2_FAMILY {
        let d = db_of(profile, false);
        let (mut sim, ward, guards) = escort(&d, "fx_cruiser");
        sim.step(&[guard(1, guards.clone(), ward)]);
        sim.step(&[move_order(PlayerId(1), 2, vec![ward], v(NEAR.0, NEAR.1))]);
        let taken = guards[0];
        assert!(sim.wormhole_transit.going_into(taken).is_some(), "{profile:?}: on its way");
        assert!(sim.transfer_owner(PlayerId::SCRIPT, taken, crate::world::NEUTRAL), "{profile:?}");
        assert!(sim.wormhole_transit.going_into(taken).is_none(), "{profile:?}");
        let through = step_through(&mut sim, HZ * 60);
        assert!(!through.contains(&taken) && through.contains(&ward), "{profile:?}: {through:?}");
        assert_eq!(ward_of(&sim, taken), None, "{profile:?}");
        assert!(sim.unit(taken).unwrap().target.is_none(), "{profile:?}: it stays where it was taken");
    }
}

#[test]
fn a_guard_whose_ward_dies_on_the_way_to_the_gate_stops() {
    let d = db_of(Profile::Sta2Classic, false);
    let (mut sim, ward, guards) = escort(&d, "fx_cruiser");
    sim.step(&[guard(1, guards.clone(), ward)]);
    sim.step(&[move_order(PlayerId(1), 2, vec![ward], v(NEAR.0, NEAR.1))]);
    sim.despawn_removed(ward);
    assert!(step_through(&mut sim, HZ * 30).is_empty());
    assert!(guards.iter().all(|&id| sim.unit(id).unwrap().target.is_none() && sim.scripted.job(id).is_none()));
}

/// The fixture with `fx_wasp`, a hook fighter that flies for cruisers and that no entry check would let in.
fn wasp_db(profile: Profile) -> Arc<ContentDb> {
    let base = db_of(profile, false);
    let mut b = ContentDb::builder().profile(profile).features(base.features().clone());
    for w in base.weapons().cloned() {
        b = b.weapon(w);
    }
    for u in base.units().cloned() {
        if u.odf == "fx_cruiser" {
            let mut wasp = u.clone();
            wasp.odf = "fx_wasp".into();
            wasp.stats.gate_routes_refused = profile == Profile::Fo4;
            wasp.controller = Some(sta_content::Controller::Fighter);
            wasp.fighter = Some(sta_content::def::FighterDef {
                carriers: sta_content::Lookup { base: Fixed::ZERO, rows: [("fx_cruiser".into(), Fixed::ONE)].into() },
                operation_range: Fixed::from_int(400),
            });
            b = b.unit(wasp);
        }
        b = b.unit(u);
    }
    Arc::new(b.build().unwrap())
}

/// Before: a fighter was sent back to its carrier across the whole map.
#[test]
fn hook_fighters_go_into_the_gate_after_their_carrier() {
    for profile in A2_FAMILY {
        let d = wasp_db(profile);
        let (mut sim, carrier, fighters) = escort(&d, "fx_wasp");
        sim.step(&[]);
        let hook = profile.has_fo_hook();
        assert_eq!(sim.fleet_ops4.carriers().len(), if hook { 3 } else { 0 }, "{profile:?}");
        sim.step(&[move_order(PlayerId(1), 1, vec![carrier], v(NEAR.0, NEAR.1))]);
        let mut through = step_through(&mut sim, HZ * 60);
        through.sort_unstable();
        let mut want = vec![carrier];
        if hook {
            want.extend(&fighters);
        }
        assert_eq!(through, want, "{profile:?}: each once");
        if hook {
            for &id in &fighters {
                assert_eq!(sim.fleet_ops4.carrier_of(id), Some(carrier), "{profile:?}");
                assert!(apart(&sim, id, carrier) < 600.0, "{profile:?}: {} from its carrier", apart(&sim, id, carrier));
            }
        }
    }
}

/// A carrier at rest beside a gate: its fighters circle past the gate and are not taken in.
#[test]
fn circling_fighters_do_not_fall_into_a_gate_beside_their_carrier() {
    for profile in A2_FAMILY.into_iter().filter(|p| p.has_fo_hook()) {
        let d = wasp_db(profile);
        let (mut sim, carrier, _) = escort(&d, "fx_wasp");
        sim.edit_position(carrier, v(NEAR.0 - 150, 0));
        assert!(step_through(&mut sim, HZ * 60).is_empty(), "{profile:?}");
    }
}

/// The engines have an order of their own for it, which Roots' mission fleets react to.
#[test]
fn a_players_order_onto_a_gate_is_reported_as_one() {
    let d = db_of(Profile::Fo4, false);
    let (mut sim, ward, guards) = escort(&d, "fx_cruiser");
    let units = vec![ward, guards[0]];
    let kinds = |events: &[SimEvent]| -> Vec<crate::OrderedKind> {
        events.iter().filter_map(|e| match e {
            SimEvent::Ordered { units: got, kind, .. } if *got == units => Some(*kind),
            _ => None,
        }).collect()
    };
    let onto = Order::move_to(units.clone(), v(NEAR.0, NEAR.1), false);
    let out = sim.step(&[Command { player: PlayerId(1), seq: 1, kind: CommandKind::Order(onto.clone()) }]);
    assert_eq!(kinds(&out.events), [crate::OrderedKind::Wormhole]);
    let out = sim.step(&[Command { player: PlayerId(1), seq: 2, kind: CommandKind::ScriptOrder(onto) }]);
    assert!(kinds(&out.events).is_empty(), "a script sends to a point");
    let out = sim.step(&[Command { player: PlayerId(1), seq: 3, kind: CommandKind::Order(Order::move_to(units.clone(), v(0, 900), false)) }]);
    assert!(kinds(&out.events).is_empty(), "beside the gate");
}
