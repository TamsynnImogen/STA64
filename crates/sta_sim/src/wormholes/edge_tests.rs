//! Gates at the map's edge, gates that go, and crowds at the point beyond a gate.

use super::*;
use sta_content::Profile;

const HZ: u32 = sta_core::TICK_HZ;

/// The fixture with a gate and a cruiser of these class radii.
fn sized_db(profile: Profile, gate: i32, own: i32) -> Arc<ContentDb> {
    let fake = db_of(profile, false);
    let mut b = ContentDb::builder().profile(profile).features(fake.features().clone());
    for w in fake.weapons().cloned() {
        b = b.weapon(w);
    }
    for mut u in fake.units().cloned() {
        match u.odf.as_str() {
            "fx_gate" => u.build_radius = Fixed::from_int(gate),
            "fx_cruiser" => (u.radius, u.build_radius) = (Fixed::from_int(own), Fixed::from_int(own)),
            _ => {}
        }
        b = b.unit(u);
    }
    Arc::new(b.build().unwrap())
}

/// A gate 200 beyond the edge of the map: a craft's goal on it is kept at the edge. A large class is within the
/// gate's reach there and goes in, one ship and nine; a small one is not, and its order ends at the edge.
/// Before: the large ones stopped at the edge as well.
#[test]
fn a_gate_beyond_the_edge_takes_in_the_craft_it_reaches_from_there() {
    let gate = (8192 + 200, 0);
    for profile in A2_FAMILY {
        for (own, count, goes_in) in [(90, 1, true), (90, 9, true), (5, 1, false), (5, 9, false)] {
            let tag = format!("{profile:?}, {count} of radius {own}");
            let d = sized_db(profile, 80, own);
            let (mut sim, a, b) = world_of(&d, &[gate, (-3000, 0)], &[]);
            for other in [a, b] {
                sim.despawn_removed(other);
            }
            let cruiser = d.key("fx_cruiser").unwrap();
            let starts: Vec<_> = (0..count).map(|i| v(6000 - 300 * (i % 3), 300 * (i / 3 - 1))).collect();
            let ids: Vec<_> = starts.iter().map(|&at| sim.spawn_def(cruiser, PlayerId(1), at, (Fixed::ONE, Fixed::ZERO)).unwrap()).collect();
            let u = sim.unit(ids[0]).unwrap();
            let reach = u.stats.too_close_to_turn.to_f32() + 2.0 * (80 + own) as f32;
            let kept = sim.gate_goal(u, v(gate.0, gate.1)).x.to_f32();
            assert!(kept <= 8192.0, "{tag}: the goal is kept on the map");
            assert_eq!(gate.0 as f32 - kept + 4.0 <= reach, goes_in, "{tag}: the scene");
            sim.step(&[move_order(PlayerId(1), 1, ids.clone(), v(gate.0, gate.1))]);
            let mut through = step_through(&mut sim, HZ * 180);
            through.sort_unstable();
            assert_eq!(through, if goes_in { ids.clone() } else { Vec::new() }, "{tag}");
            assert!(ids.iter().all(|&id| sim.unit(id).unwrap().target.is_none()), "{tag}: at rest");
            if !goes_in {
                // The gate is an ordinary point to them: they rest where the same order takes them without a gate.
                let (mut plain, a, b) = world_of(&d, &[], &[]);
                for other in [a, b] {
                    plain.despawn_removed(other);
                }
                let twins: Vec<_> = starts.iter().map(|&at| plain.spawn_def(cruiser, PlayerId(1), at, (Fixed::ONE, Fixed::ZERO)).unwrap()).collect();
                plain.step(&[move_order(PlayerId(1), 1, twins.clone(), v(gate.0, gate.1))]);
                step_through(&mut plain, HZ * 180);
                for (&one, &twin) in ids.iter().zip(&twins) {
                    let off = super::super::flat_distance(sim.unit(one).unwrap().pos, plain.unit(twin).unwrap().pos);
                    assert!(off < Fixed::ONE, "{tag}: {one:?} rests {off:?} from its place without a gate");
                }
            }
        }
    }
}

/// The note which end of a pair lost its last craft goes with the pair. Before: the gate left over kept it, and a
/// script that linked it again handed it to the new pair.
#[test]
fn the_last_exit_of_a_broken_pair_is_forgotten() {
    use crate::command::WormholeEdit;
    for profile in A2_FAMILY {
        for relink in [false, true] {
            let d = db_of(profile, false);
            let (mut sim, a, _) = world_of(&d, &[(1000, 0), (5000, 5000)], &[]);
            let gates = [label_id(&sim, "G0"), label_id(&sim, "G1")];
            script(&mut sim, WormholeEdit::Stuff(gates[0], a));
            for _ in 0..HZ * 30 {
                if !sim.wormhole_transit.emptied.is_empty() {
                    break;
                }
                sim.step(&[]);
            }
            assert!(sim.wormhole_transit.emptied.contains_key(&gates[0]), "{profile:?}");
            if relink {
                let new = sim.spawn_def(d.key("fx_gate").unwrap(), PlayerId(255), v(-4000, 2500), (Fixed::ONE, Fixed::ZERO)).unwrap();
                assert!(sim.edit_wormhole(WormholeEdit::Link(gates[0], new)), "{profile:?}");
            } else {
                sim.despawn_removed(gates[1]);
            }
            assert!(sim.wormhole_transit.emptied.is_empty(), "{profile:?}, relink {relink}");
        }
    }
}

/// Before: only craft on a plain move got places of their own, and those at warp ended at one point.
#[test]
fn a_fleet_at_warp_whose_gate_goes_comes_to_rest_apart() {
    for profile in FLEET_PROFILES {
        let (_, mut sim, ids) = fleet_world(profile);
        let gate = sim.gate_pairs()[0].0;
        sim.step(&[Command { player: PlayerId(1), seq: 1, kind: CommandKind::Order(Order::MoveWarp { units: ids.clone(), to: v(-3000, 0), queue: false, mode: None }) }]);
        assert!(step_through(&mut sim, HZ * 3).is_empty(), "{profile:?}");
        assert!(ids.iter().all(|&id| sim.scripted.is_warp(id)), "{profile:?}: still at it");
        sim.despawn_removed(gate);
        assert!(ids.iter().all(|&id| sim.scripted.is_warp(id)), "{profile:?}: the warp move goes on");
        step_through(&mut sim, FLEET_TICKS);
        at_rest_apart(&sim, &ids);
    }
}

/// Nine large ships whose side may route through gates, sent to one point beyond the far gate: each gets there or rests
/// beside it, and the stuck-order watch ends none of their orders.
#[test]
fn nine_large_ships_routed_through_a_gate_keep_their_orders_to_the_point_beyond() {
    for profile in FLEET_PROFILES {
        let d = sized_db(profile, 40, 60);
        let (mut sim, a, b) = world_of(&d, &[(-3000, 0), (2000, 0)], &[]);
        for other in [a, b] {
            sim.despawn_removed(other);
        }
        let cruiser = d.key("fx_cruiser").unwrap();
        let ids: Vec<_> = (0..9).map(|i| sim.spawn_def(cruiser, PlayerId(1), v(-5000 - 300 * (i % 3), 300 * (i / 3 - 1)), (Fixed::ONE, Fixed::ZERO)).unwrap()).collect();
        script(&mut sim, crate::command::WormholeEdit::Travel(PlayerId(1), true));
        let goal = v(3500, 0);
        sim.step(&[move_order(PlayerId(1), 1, ids.clone(), goal)]);
        let (mut through, mut ended) = (0, Vec::new());
        for _ in 0..FLEET_TICKS {
            for e in sim.step(&[]).events {
                match e {
                    SimEvent::WormholeTransported { .. } => through += 1,
                    SimEvent::OrderAbandoned { id } => ended.push(id),
                    _ => {}
                }
            }
        }
        assert_eq!((through, ended), (9, Vec::new()), "{profile:?}");
        for &id in &ids {
            let u = sim.unit(id).unwrap();
            assert!(u.target.is_none(), "{profile:?}: {id:?} still under way");
            assert!(super::super::flat_distance(u.pos, goal) < Fixed::from_int(900), "{profile:?}: {id:?} rests at {:?}", u.pos.to_f32());
        }
    }
}
