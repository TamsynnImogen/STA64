//! A formation that dissolves leaves nobody halfway. Invented content.

use std::sync::Arc;

use sta_content::{ContentDb, MapDef, MoveStats, Profile, UnitDef};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};

use crate::command::{Command, CommandKind, MoveMode, Order};
use crate::group::formation_move::flat_dist_xz;
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, WorldSource};

fn v(x: i32, z: i32) -> Vec3 {
    Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::from_int(z) }
}

const GOAL: (i32, i32) = (0, 5000);

const PROFILES: [Profile; 6] =
    [Profile::Sta2Classic, Profile::Fo3, Profile::Fo4, Profile::FleetOps4, Profile::Sta1Classic, Profile::Native];

/// `n` craft on a formation move to [`GOAL`]: all but the last have come near it, the last is far behind
/// on its own way back into the formation (ADR 0011 G6), toward a point halfway. Returns the leader and
/// the last craft.
fn one_far_behind(profile: Profile, n: i32, halfway: Vec3) -> (Sim, EntityId, EntityId) {
    one_far_behind_on(profile, n, halfway, false)
}

/// [`one_far_behind`], on a warp move when `warp`.
fn one_far_behind_on(profile: Profile, n: i32, halfway: Vec3, warp: bool) -> (Sim, EntityId, EntityId) {
    let mut dart = UnitDef::new("fx_dart", "craft");
    dart.race = "fx".into();
    dart.movement = MoveStats::from_f32(120.0, 1.0, 1.0, 1.0, 0.2);
    if warp {
        dart.movement.warp_speed = Fixed::from_int(600);
    }
    dart.hull = Fixed::from_int(1000);
    dart.radius = Fixed::from_int(25);
    let mut barge = dart.clone();
    barge.odf = "fx_barge".into();
    barge.radius = Fixed::from_int(150);
    let db = ContentDb::builder().profile(profile).features(profile.features()).unit(dart).unit(barge).build().expect("builds");
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 3,
        map: Arc::new(MapDef::empty()),
        content: Arc::new(db),
        players: vec![PlayerSetup { id: PlayerId(0), team: TeamId(0), race: "fx".into(), control: Control::Human }],
        options: GameOptions::default(),
    });
    let key = sim.content().unwrap().key("fx_dart").unwrap();
    let ids: Vec<EntityId> = (0..n).map(|i| sim.spawn_def(key, PlayerId(0), v(i * 100 - 150, 0), (Fixed::ZERO, Fixed::ONE)).unwrap()).collect();
    let units = ids.clone();
    let (to, mode) = (v(GOAL.0, GOAL.1), Some(MoveMode::Formation));
    let order = if warp { Order::MoveWarp { units, to, queue: false, mode } } else { Order::Move { units, to, queue: false, mode } };
    sim.step(&[Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(order) }]);
    let leader = sim.group_of(ids[0]).expect("one group").leader;
    let last = *ids.iter().rev().find(|&&id| id != leader).unwrap();
    for (i, &id) in ids.iter().enumerate() {
        sim.unit_mut(id).unwrap().pos = if id == last { v(0, 2500) } else { v(i as i32 * 100 - 150, 4500) };
    }
    sim.groups.force_solo_target(last, halfway);
    (sim, leader, last)
}

/// Without the rule the last craft keeps the halfway point as its order and stops there.
#[test]
fn a_straggler_flies_on_to_its_place_when_the_formation_dissolves() {
    for profile in PROFILES {
        let halfway = v(0, 3700);
        let (mut sim, _, last) = one_far_behind(profile, 4, halfway);
        sim.step(&[]);
        assert!(sim.group_of(last).is_none(), "{profile:?}: three of four are near the goal");
        assert_ne!(sim.unit(last).unwrap().target, Some(halfway), "{profile:?}: still bound for the halfway point");
        let mut ticks = 0;
        while sim.unit(last).unwrap().target.is_some() && ticks < 3000 {
            sim.step(&[]);
            ticks += 1;
        }
        let u = sim.unit(last).unwrap();
        let left = flat_dist_xz(u.pos, v(GOAL.0, GOAL.1));
        assert!(left < Fixed::from_int(400), "{profile:?}: {left:?} short of the goal after {ticks} ticks");
        assert!(u.target.is_none(), "{profile:?}: its move never ends, {left:?} from the goal, bound for {:?}", u.target);
    }
}

/// A warp move is no job that aims the craft itself: its straggler gets its place as well, at warp still.
#[test]
fn a_straggler_on_a_warp_move_flies_on_to_its_place_too() {
    for profile in PROFILES {
        let halfway = v(0, 3700);
        let (mut sim, _, last) = one_far_behind_on(profile, 4, halfway, true);
        assert!(sim.scripted.is_warp(last), "{profile:?}: on a warp move");
        let place = target_after_dissolving(&mut sim, last, halfway);
        assert!(flat_dist_xz(place, v(GOAL.0, GOAL.1)) < Fixed::from_int(700), "{profile:?}: bound for {place:?}");
        assert!(sim.scripted.is_warp(last), "{profile:?}: still on it");
        for _ in 0..3000 {
            sim.step(&[]);
        }
        let u = sim.unit(last).unwrap();
        assert!(u.target.is_none() && flat_dist_xz(u.pos, v(GOAL.0, GOAL.1)) < Fixed::from_int(400), "{profile:?}: ends at {:?}", u.pos);
    }
}

/// A parked craft stands on the late one's place: it comes to rest against it, at impulse and on a warp move,
/// before the stuck-order watch ends its order.
#[test]
fn a_straggler_whose_place_is_taken_rests_beside_it() {
    for profile in PROFILES.into_iter().filter(|p| p.is_armada2()) {
        for warp in [false, true] {
            let halfway = v(0, 3700);
            let (mut sim, _, last) = one_far_behind_on(profile, 4, halfway, warp);
            let place = target_after_dissolving(&mut sim, last, halfway);
            let key = sim.content().unwrap().key("fx_barge").unwrap();
            sim.spawn_def(key, PlayerId(0), place, (Fixed::ZERO, Fixed::ONE)).unwrap();
            let mut given_up = false;
            for _ in 0..2400 {
                given_up |= sim.step(&[]).events.iter().any(|e| matches!(e, crate::SimEvent::OrderAbandoned { .. }));
            }
            assert!(!given_up && sim.unit(last).unwrap().target.is_none(), "{profile:?}, warp {warp}: given up {given_up}");
        }
    }
}

/// The formation dissolves while the last craft is bound for `halfway`; returns the last craft's target then.
fn target_after_dissolving(sim: &mut Sim, last: EntityId, halfway: Vec3) -> Vec3 {
    sim.unit_mut(last).unwrap().target = Some(halfway);
    sim.prune_groups();
    assert!(sim.group_of(last).is_none(), "the formation dissolves");
    sim.unit(last).unwrap().target.expect("still under way")
}

/// A craft near the destination, but still bound for a point of the leader's track short of it, gets its
/// place too. Kept, that point would be where it stops, and where every craft filing behind it stops.
#[test]
fn a_craft_still_under_way_close_by_gets_its_place_as_well() {
    for profile in PROFILES {
        // The second lies just farther than 700 from the destination, the craft just within.
        for on_the_track in [v(0, 4450), v(300, 4320)] {
            let (mut sim, _, last) = one_far_behind(profile, 4, on_the_track);
            sim.unit_mut(last).unwrap().pos = v(0, 4400);
            let place = target_after_dissolving(&mut sim, last, on_the_track);
            let off = flat_dist_xz(place, v(GOAL.0, GOAL.1));
            assert!(off < Fixed::from_int(400), "{profile:?}: bound for a point {off:?} short of the destination, before it for {on_the_track:?}");
        }
    }
}

/// A craft that already flies its next, queued order keeps it, close by or still far behind. Its course no
/// longer holds that order, so a new target would lose it.
#[test]
fn a_craft_that_has_moved_on_to_its_next_order_keeps_it() {
    let mut lost = Vec::new();
    for profile in PROFILES {
        for (pos, leader_too) in [(v(0, 4900), true), (v(0, 4900), false), (v(0, 2500), true)] {
            let (mut sim, leader, last) = one_far_behind(profile, 4, v(0, 3700));
            if leader_too {
                sim.unit_mut(leader).unwrap().target = Some(v(9000, 5000));
            }
            sim.unit_mut(last).unwrap().pos = pos;
            let next = v(9100, 5000);
            if target_after_dissolving(&mut sim, last, next) != next {
                lost.push(format!("{profile:?}: from {:?}, leader too: {leader_too}", pos.to_f32()));
            }
        }
    }
    assert!(lost.is_empty(), "{lost:#?}");
}

/// A craft at rest near the destination is not sent off again.
#[test]
fn a_craft_at_rest_close_by_stays() {
    for profile in PROFILES {
        let (mut sim, _, last) = one_far_behind(profile, 4, v(0, 3700));
        let u = sim.unit_mut(last).unwrap();
        (u.pos, u.target) = (v(0, 4400), None);
        sim.prune_groups();
        assert!(sim.group_of(last).is_none(), "{profile:?}: the formation dissolves");
        assert_eq!(sim.unit(last).unwrap().target, None, "{profile:?}");
    }
}

/// The leader has arrived and already flies its next order: the straggler's place is at the destination
/// of the formation, not beside the leader's next goal.
#[test]
fn a_straggler_does_not_follow_a_leader_that_has_moved_on() {
    for profile in PROFILES {
        let halfway = v(0, 3700);
        let (mut sim, leader, last) = one_far_behind(profile, 4, halfway);
        sim.unit_mut(leader).unwrap().target = Some(v(9000, 5000));
        let place = target_after_dissolving(&mut sim, last, halfway);
        let off = flat_dist_xz(place, v(GOAL.0, GOAL.1));
        assert!(off < Fixed::from_int(700), "{profile:?}: its place is {off:?} from the destination");
    }
}

/// The leader is lost in the tick in which the formation dissolves.
#[test]
fn a_straggler_without_a_leader_flies_on_to_the_destination() {
    for profile in PROFILES {
        let halfway = v(0, 3700);
        let (mut sim, leader, last) = one_far_behind(profile, 5, halfway);
        assert!(sim.despawn(leader, None));
        let place = target_after_dissolving(&mut sim, last, halfway);
        let off = flat_dist_xz(place, v(GOAL.0, GOAL.1));
        assert!(off < Fixed::from_int(700), "{profile:?}: its place is {off:?} from the destination");
    }
}

/// A craft that attacks keeps the point it flies to.
#[test]
fn a_straggler_with_its_own_job_keeps_its_target() {
    for profile in PROFILES {
        let halfway = v(0, 3700);
        let (mut sim, leader, last) = one_far_behind(profile, 4, halfway);
        sim.weapons.set_attack(last, leader);
        assert_eq!(target_after_dissolving(&mut sim, last, halfway), halfway, "{profile:?}");
    }
}

/// Its place lies within the heights a move order may ask for.
#[test]
fn a_stragglers_place_is_within_the_height_band() {
    for profile in PROFILES.into_iter().filter(|p| p.is_armada2()) {
        let halfway = v(0, 3700);
        let (mut sim, leader, last) = one_far_behind(profile, 4, halfway);
        let (_, ceiling) = sim.combat_band().expect("the Armada II family has one");
        let above = Vec3 { y: ceiling + Fixed::from_int(500), ..v(GOAL.0, GOAL.1) };
        sim.unit_mut(leader).unwrap().target = Some(above);
        assert!(target_after_dissolving(&mut sim, last, halfway).y <= ceiling, "{profile:?}");
    }
}
