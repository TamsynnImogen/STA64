//! A script's go command toward a gate, and after a ship that takes one (`crate::orders::follow`).

use super::*;
use crate::orders::Job;

const HZ: u32 = sta_core::TICK_HZ;
const NEAR: (i32, i32) = (1000, 0);
const FAR: (i32, i32) = (5000, 5000);

fn go(units: Vec<EntityId>, target: EntityId) -> Command {
    Command { player: PlayerId(1), seq: 1, kind: CommandKind::ScriptOrder(Order::Follow { units, target, warp: false }) }
}

fn follows(sim: &Sim, id: EntityId) -> bool {
    matches!(sim.scripted.job(id), Some(Job::Follow { .. }))
}

#[test]
fn a_gate_as_the_object_is_flown_through_once_and_ends_the_command() {
    for profile in A2_FAMILY {
        let d = db_of(profile, false);
        let (mut sim, a, b) = world_of(&d, &[NEAR, FAR], &[]);
        let gate = label_id(&sim, "G0");
        sim.step(&[go(vec![a], gate), go(vec![b], gate)]);
        let mut through = step_through(&mut sim, HZ * 60);
        through.sort_unstable();
        assert_eq!(through, [a, b], "{profile:?}: each once");
        assert!(sim.scripted.is_empty(), "{profile:?}: nothing is left of the command");
        at_rest_apart(&sim, &[a, b]);
    }
}

#[test]
fn a_gate_lost_on_the_way_stops_the_ships_sent_to_it() {
    for profile in A2_FAMILY {
        let d = db_of(profile, false);
        let (mut sim, a, b) = world_of(&d, &[(4000, 0), FAR], &[]);
        let gate = label_id(&sim, "G0");
        sim.step(&[go(vec![a], gate), go(vec![b], gate)]);
        step_through(&mut sim, HZ * 3);
        let at = pos(&sim, a);
        sim.despawn_removed(gate);
        assert!(step_through(&mut sim, HZ * 20).is_empty());
        at_rest_apart(&sim, &[a, b]);
        assert!(pos(&sim, a).0 - at.0 < 400.0, "{profile:?}: flew on to {:?}", pos(&sim, a));
    }
}

/// Unlike a guard it does not take the gate: it goes to where the ship is now.
#[test]
fn a_follower_goes_after_a_ship_that_took_a_gate() {
    for profile in A2_FAMILY {
        let d = db_of(profile, false);
        let (mut sim, lead, id) = world_of(&d, &[NEAR, FAR], &[]);
        let gate = label_id(&sim, "G0");
        sim.step(&[go(vec![id], lead), go(vec![lead], gate)]);
        assert_eq!(step_through(&mut sim, HZ * 200), [lead], "{profile:?}: only the ship that was sent there");
        assert!(follows(&sim, id), "{profile:?}: the command stays");
        let apart = super::super::flat_distance(sim.unit(lead).unwrap().pos, sim.unit(id).unwrap().pos).to_f32();
        assert!(apart < 600.0, "{profile:?}: {apart} away");
    }
}
