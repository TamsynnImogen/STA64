//! SIM-50: a formation keeps going when its leader leaves.
//!
//! STA64 gives every ship of a formation move its own slot when the order is given (the slots
//! are laid out about the destination, in ascending id; see [`crate::movement`]), so no ship
//! follows another: the followers reach their slots whatever happens to the lowest-id ship
//! afterwards. This is the Roots rule (engine changelog: followers continue to the formation's
//! destination when the leader is destroyed, replaced, ranked up or sent away; not measured).
//! Whether stock Armada II's followers stop with their leader is not measured either.

use std::sync::Arc;

use sta_content::{ContentDb, MapDef, Profile};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};

use crate::command::{Command, CommandKind, Order};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, WorldSource};

fn v(x: i32, z: i32) -> Vec3 {
    Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::from_int(z) }
}

fn db(profile: Profile) -> Arc<ContentDb> {
    let fake = sta_content::fake::db();
    let mut b = ContentDb::builder().profile(profile).features(profile.features());
    for w in fake.weapons() {
        b = b.weapon(w.clone());
    }
    for u in fake.units() {
        b = b.unit(u.clone());
    }
    Arc::new(b.build().unwrap())
}

/// Three cruisers of player 1 in line formation, ordered 3000 along x.
fn formation() -> (Sim, Vec<EntityId>) {
    let d = db(Profile::Fo4);
    let seat = |id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control: Control::Idle };
    let mut sim = Sim::from_setup(&GameSetup { seed: 7, map: Arc::new(MapDef::empty()), content: Arc::clone(&d), players: vec![seat(1), seat(2)], options: GameOptions::default() });
    let ids: Vec<EntityId> = (0..3).map(|i| sim.spawn_def(d.key("fx_cruiser").unwrap(), PlayerId(1), v(0, i * 200), (Fixed::ONE, Fixed::ZERO)).unwrap()).collect();
    let order = |seq, o| Command { player: PlayerId(1), seq, kind: CommandKind::Order(o) };
    sim.step(&[order(0, Order::Formation { units: ids.clone(), kind: 1 })]);
    sim.step(&[order(1, Order::Move { units: ids.clone(), to: v(3000, 200), queue: false, mode: None })]);
    (sim, ids)
}

fn run(sim: &mut Sim, ticks: u32) {
    for _ in 0..ticks {
        sim.step(&[]);
    }
}

fn gap(a: Vec3, b: Vec3) -> f32 {
    let (dx, dz) = (a.x - b.x, a.z - b.z);
    (dx * dx + dz * dz).sqrt().to_f32()
}

/// Where the two followers end when nothing happens to the leader.
fn control() -> Vec<Vec3> {
    let (mut sim, ids) = formation();
    run(&mut sim, 1800);
    ids[1..].iter().map(|id| sim.unit(*id).unwrap().pos).collect()
}

#[test]
fn the_followers_reach_their_slots_when_the_leader_is_destroyed_on_the_way() {
    let want = control();
    let (mut sim, ids) = formation();
    run(&mut sim, 150);
    assert!(sim.despawn(ids[0], None), "the leader is lost");
    run(&mut sim, 1650);
    for (id, at) in ids[1..].iter().zip(&want) {
        let now = sim.unit(*id).unwrap().pos;
        assert!(gap(now, *at) < 40.0, "{id:?} ended {} from its slot", gap(now, *at));
        assert!(now.x.to_f32() > 2500.0, "{id:?} went on to the destination");
    }
}

#[test]
fn the_followers_reach_their_slots_when_the_leader_is_sent_elsewhere() {
    let want = control();
    let (mut sim, ids) = formation();
    run(&mut sim, 150);
    let away = Command { player: PlayerId(1), seq: 2, kind: CommandKind::Order(Order::Move { units: vec![ids[0]], to: v(0, -2000), queue: false, mode: None }) };
    sim.step(&[away]);
    run(&mut sim, 1650);
    for (id, at) in ids[1..].iter().zip(&want) {
        let now = sim.unit(*id).unwrap().pos;
        assert!(gap(now, *at) < 40.0, "{id:?} ended {} from its slot", gap(now, *at));
    }
    assert!(sim.unit(ids[0]).unwrap().pos.z.to_f32() < -1000.0, "the leader went its own way");
}

/// A queued move finds the leader and the ship next in line idle: both start it at once. The
/// next in line is not sent to the group's old destination first.
#[test]
fn every_idle_ship_of_a_group_starts_a_queued_move_at_once() {
    let (mut sim, ids) = formation();
    let order = |seq, to, queue| Command {
        player: PlayerId(1),
        seq,
        kind: CommandKind::Order(Order::Move { units: ids.clone(), to, queue, mode: Some(crate::command::MoveMode::Formation) }),
    };
    sim.step(&[order(2, v(3000, 200), false)]);
    run(&mut sim, 30);
    let group = sim.groups().of_entity(ids[0]).expect("one group");
    let leader = group.leader;
    let next = group.members.iter().filter(|m| m.entity != leader).min_by_key(|m| (m.rank, m.slot)).unwrap().entity;
    let busy = ids.iter().copied().find(|&id| id != leader && id != next).unwrap();
    for id in [leader, next] {
        sim.units.get_mut(id).unwrap().target = None;
        sim.movement.clear(id);
    }
    let to = v(0, -4000);
    sim.step(&[order(3, to, true)]);
    for id in [leader, next] {
        assert!(gap(sim.unit(id).unwrap().target.unwrap(), to) < 1000.0, "{id:?} starts the queued move");
    }
    assert!(gap(sim.unit(busy).unwrap().target.unwrap(), v(3000, 200)) < 1000.0, "the busy ship flies on");
    let queued = sim.movement.course(busy).unwrap().waypoints.last().copied().unwrap();
    assert!(gap(queued, to) < 1000.0, "and flies the queued move after");
}

#[test]
fn armada_one_forms_three_dimensional_clusters_and_uses_the_clicked_grid_cell() {
    let db = db(Profile::Sta1Classic);
    let seat = PlayerId(0);
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 7,
        map: Arc::new(MapDef::empty()),
        content: db.clone(),
        players: vec![PlayerSetup { id: seat, team: TeamId(0), race: "fx".into(), control: Control::Human }],
        options: GameOptions::default(),
    });
    let cruiser = db.key("fx_cruiser").unwrap();
    let frigate = db.key("fx_frigate").unwrap();
    let [high, low, far_above] = [(frigate, [0.0, 140.0, 0.0]), (cruiser, [50.0, 40.0, 0.0]), (cruiser, [0.0, 940.0, 0.0])].map(|(class, pos)| {
        sim.spawn_def(class, seat, Vec3::from_f32(pos), (Fixed::ONE, Fixed::ZERO)).unwrap()
    });
    sim.step(&[Command {
        player: seat,
        seq: 1,
        kind: CommandKind::Order(Order::Move {
            units: vec![high, low, far_above],
            to: Vec3::from_f32([5000.0, 300.0, 0.0]),
            queue: false,
            mode: None,
        }),
    }]);
    let first = sim.groups().of_entity(low).unwrap();
    assert_eq!(first.leader, high, "the class warp speeds tie even though the cruiser is slower at impulse");
    assert_eq!(first.destination, Vec3::from_f32([5000.0, 40.0, 0.0]));
    assert_eq!(first.member(low).unwrap().offset, v(-100, 0));
    assert_eq!(first.member(high).unwrap().offset, Vec3::ZERO);
    let second = sim.groups().of_entity(far_above).unwrap();
    assert_eq!(second.destination, Vec3::from_f32([5000.0, 40.0, -200.0]));
}

#[test]
fn armada_one_paces_a_formation_follower_at_equal_three_dimensional_distance() {
    use crate::command::MoveMode;
    use crate::group::pace::PaceCap;

    let db = db(Profile::Sta1Classic);
    let seat = PlayerId(0);
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 7,
        map: Arc::new(MapDef::empty()),
        content: db.clone(),
        players: vec![PlayerSetup { id: seat, team: TeamId(0), race: "fx".into(), control: Control::Human }],
        options: GameOptions::default(),
    });
    let cruiser = db.key("fx_cruiser").unwrap();
    let [first, second] = [v(0, 0), v(0, 80)].map(|pos| {
        sim.spawn_def(cruiser, seat, pos, (Fixed::ONE, Fixed::ZERO)).unwrap()
    });
    sim.step(&[Command { player: seat, seq: 1, kind: CommandKind::Order(Order::Move {
        units: vec![first, second], to: v(5000, 0), queue: false, mode: Some(MoveMode::Formation),
    }) }]);
    let leader = sim.groups().of_entity(first).unwrap().leader;
    let follower = if leader == first { second } else { first };
    let lead = sim.units.get_mut(leader).unwrap();
    lead.pos = Vec3::ZERO;
    lead.target = Some(v(100, 0));
    lead.speed = Fixed::from_int(7);
    let follow = sim.units.get_mut(follower).unwrap();
    follow.pos = Vec3::ZERO;
    follow.target = Some(Vec3::from_f32([10.0, 100.0, 0.0]));
    let authority = sim.group_rules().leader_slowdown;
    assert_eq!(sim.group_pace_caps(&[]), [(leader, PaceCap::A1LeaderThrottle(authority))]);

    sim.units.get_mut(follower).unwrap().target = Some(Vec3::from_f32([0.0, 100.0, 0.0]));
    let mut expected = [(leader, PaceCap::A1LeaderThrottle(authority)), (follower, PaceCap::A1FollowerSpeed(Fixed::from_int(7)))];
    expected.sort_by_key(|(id, _)| *id);
    assert_eq!(sim.group_pace_caps(&[]), expected);
}
