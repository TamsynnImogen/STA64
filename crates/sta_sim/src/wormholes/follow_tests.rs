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

/// Where its team may travel, a follower takes the pair that makes its way shorter, here the only way there is, and
/// goes on from the far side.
#[test]
fn a_follower_whose_team_may_travel_takes_a_gate_pair_to_a_walled_off_ship() {
    use sta_content::{Region, RegionKind, RegionShape};
    for profile in A2_FAMILY {
        for travel in [true, false] {
            let d = db_of(profile, false);
            let (mut sim, lead, id) = world_of(&d, &[NEAR, FAR], &[]);
            let half = Fixed::from_int(30_000);
            let (min, max) = (Vec3 { x: -half, y: Fixed::ZERO, z: Fixed::from_int(2500) }, Vec3 { x: half, y: Fixed::ZERO, z: Fixed::from_int(3000) });
            sim.regions = vec![Region { kind: RegionKind::AsteroidField, odf: "fx_rocks".into(), shape: RegionShape::Box { min, max } }];
            sim.units.get_mut(lead).unwrap().pos = v(5600, 5600);
            script(&mut sim, crate::command::WormholeEdit::Travel(PlayerId(1), travel));
            sim.step(&[go(vec![id], lead)]);
            let through = step_through(&mut sim, HZ * 120);
            let apart = super::super::flat_distance(sim.unit(lead).unwrap().pos, sim.unit(id).unwrap().pos).to_f32();
            assert_eq!(through, if travel { vec![id] } else { Vec::new() }, "{profile:?}");
            assert_eq!(apart < 600.0, travel, "{profile:?}: {apart} away");
            assert!(follows(&sim, id), "{profile:?}: the command stays");
        }
    }
}

/// On its way to the gate: the ship comes back to this side, is lost, or is exchanged; the gate is lost.
#[test]
fn a_follower_on_its_way_to_a_gate_keeps_to_its_ship() {
    use super::super::transit::Post;
    for profile in A2_FAMILY {
        let d = db_of(profile, false);
        let start = || {
            let (mut sim, lead, id) = world_of(&d, &[(3000, 0), (9000, 9000)], &[]);
            sim.units.get_mut(lead).unwrap().pos = v(9500, 9000);
            script(&mut sim, crate::command::WormholeEdit::Travel(PlayerId(1), true));
            sim.step(&[go(vec![id], lead)]);
            step_through(&mut sim, HZ);
            assert_eq!(sim.wormhole_transit.pending.get(&id).and_then(|p| p.post), Some(Post::Go(lead)), "{profile:?}");
            (sim, lead, id)
        };
        let (mut sim, lead, id) = start();
        sim.units.get_mut(lead).unwrap().pos = v(-1000, 0);
        assert!(step_through(&mut sim, HZ * 60).is_empty() && follows(&sim, id), "{profile:?}: back on this side");
        at_rest_apart(&sim, &[lead, id]);

        let (mut sim, lead, id) = start();
        sim.despawn_removed(lead);
        assert!(step_through(&mut sim, HZ * 60).is_empty() && sim.scripted.is_empty(), "{profile:?}: lost");
        at_rest_apart(&sim, &[id]);

        let (mut sim, lead, id) = start();
        let class = d.key("fx_destroyer").or_else(|| d.key("fx_frigate")).unwrap();
        let new = sim.promote_vessel(&d, lead, class).unwrap();
        assert_eq!(step_through(&mut sim, HZ * 90), [id], "{profile:?}");
        assert!(matches!(sim.scripted.job(id), Some(Job::Follow { target, .. }) if *target == new), "{profile:?}: exchanged");

        let (mut sim, _, id) = start();
        let mut loaded = Sim::from_snapshot(&sim.snapshot(), Some(Arc::clone(&d))).unwrap();
        assert_eq!(sim.digest(), loaded.digest());
        sim.despawn_removed(label_id(&sim, "G0"));
        assert!(step_through(&mut sim, HZ).is_empty() && follows(&sim, id), "{profile:?}: it goes on overland");
        assert_eq!(step_through(&mut loaded, HZ * 90), [id], "{profile:?}: a loaded one goes through");
    }
}
