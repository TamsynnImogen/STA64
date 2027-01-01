//! A script's go command toward an object (`orders::follow`), on the SIM-36 stand-in ships. The scenes are authored.

use std::sync::Arc;

use sta_content::{ContentDb, MapDef, Profile, Region, RegionKind, RegionShape, UnitDef};
use sta_core::{EntityId, Fixed, PlayerId, TICK_HZ, TeamId, Vec3};

use super::{A1OrderMode, Job};
use crate::command::{Command, CommandKind, Edit, Order};
use crate::movement::approach_tests;
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, SimEvent, WorldSource};

const AHEAD: (Fixed, Fixed) = (Fixed::ZERO, Fixed::ONE);
const HZ: u32 = TICK_HZ;
const FAMILY: [Profile; 4] = [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];

fn n(v: i32) -> Fixed {
    Fixed::from_int(v)
}
fn v(x: i32, z: i32) -> Vec3 {
    Vec3 { x: n(x), y: Fixed::ZERO, z: n(z) }
}
fn flat(a: Vec3, b: Vec3) -> f32 {
    let (dx, dz) = (a.x - b.x, a.z - b.z);
    (dx * dx + dz * dz).sqrt().to_f32()
}
fn apart(sim: &Sim, a: EntityId, b: EntityId) -> f32 {
    flat(sim.unit(a).unwrap().pos, sim.unit(b).unwrap().pos)
}
fn script(kind: CommandKind) -> Command {
    Command { player: PlayerId::SCRIPT, seq: 0, kind }
}
fn go_after(units: &[EntityId], target: EntityId) -> Command {
    script(CommandKind::Order(Order::Follow { units: units.to_vec(), target, warp: false }))
}
fn fly(unit: EntityId, to: Vec3) -> Command {
    script(CommandKind::Order(Order::Move { units: vec![unit], to, queue: false, mode: None }))
}
/// The orders the stuck-order watch ended in `ticks` ticks.
fn run(sim: &mut Sim, first: &[Command], ticks: u32) -> usize {
    (0..ticks).map(|i| {
        let out = WorldSource::step(sim, if i == 0 { first } else { &[] });
        out.events.iter().filter(|e| matches!(e, SimEvent::OrderAbandoned { .. } | SimEvent::OrderBlocked { .. })).count()
    }).sum()
}
fn still(sim: &Sim, id: EntityId) -> bool {
    let u = sim.unit(id).unwrap();
    u.target.is_none() && u.speed == Fixed::ZERO
}
fn follows(sim: &Sim, id: EntityId) -> Option<EntityId> {
    match sim.scripted.job(id) {
        Some(Job::Follow { target, .. }) => Some(*target),
        _ => None,
    }
}
/// What a script's question for the command in force finds.
fn mode(sim: &Sim, id: EntityId) -> Option<A1OrderMode> {
    sim.a1_order_modes().iter().find(|row| row.0 == id).map(|row| row.1)
}

/// Unarmed stand-in ships (radius 12) and a station `st_base` of radius 60.
fn scene(profile: Profile) -> (Sim, Arc<ContentDb>) {
    let base = approach_tests::db(profile, None);
    let mut builder = ContentDb::builder().profile(profile).features(profile.features());
    for weapon in base.weapons() {
        builder = builder.weapon(weapon.clone());
    }
    for unit in base.units() {
        let mut unit = unit.clone();
        unit.movement.too_close_to_turn = n(30);
        builder = builder.unit(unit);
    }
    let mut station = UnitDef::new("st_base", "starbase");
    station.radius = n(60);
    station.hull = n(100_000);
    let mut other = station.clone();
    other.odf = "st_base_b".into();
    let mut hole = UnitDef::new("st_hole", "blackhole_obj");
    hole.black_hole = Some(sta_content::def::BlackHoleDef { radius: n(300), event_radius: n(100), force: n(1) });
    let db = Arc::new(builder.unit(station).unit(other).unit(hole).build().unwrap());
    (approach_tests::sim_with(Arc::clone(&db)), db)
}
/// [`scene`] on a map with asteroid fields, each a centre and a radius.
fn scene_with(profile: Profile, fields: &[(Vec3, i32)]) -> (Sim, Arc<ContentDb>) {
    let (_, db) = scene(profile);
    let mut map = MapDef::empty();
    map.bounds = (v(-8000, -8000), v(8000, 8000));
    map.regions = fields.iter().map(|&(centre, radius)| Region {
        kind: RegionKind::AsteroidField, odf: "fx_rocks".into(), shape: RegionShape::Sphere { centre, radius: n(radius) },
    }).collect();
    let seat = PlayerSetup { id: PlayerId(1), team: TeamId(1), race: "st".into(), control: Control::Idle };
    let sim = Sim::from_setup(&GameSetup { seed: 5, map: Arc::new(map), content: Arc::clone(&db), players: vec![seat], options: GameOptions::default() });
    (sim, db)
}
fn ship(sim: &mut Sim, db: &ContentDb, at: Vec3) -> EntityId {
    sim.spawn_def(db.key("st_target").unwrap(), PlayerId(1), at, AHEAD).unwrap()
}
fn base(sim: &mut Sim, db: &ContentDb, at: Vec3) -> EntityId {
    sim.spawn_def(db.key("st_base").unwrap(), PlayerId(1), at, AHEAD).unwrap()
}
/// Nine ships in a block behind a tenth.
fn nine(sim: &mut Sim, db: &ContentDb) -> (EntityId, Vec<EntityId>) {
    let lead = ship(sim, db, v(0, 0));
    let crowd = (0..9).map(|i| ship(sim, db, v((i % 3) * 40 - 40, -900 - (i / 3) * 40))).collect();
    (lead, crowd)
}
/// The shortest distance between two of `ids`.
fn closest(sim: &Sim, ids: &[EntityId]) -> f32 {
    let pairs = ids.iter().enumerate().flat_map(|(i, &a)| ids[i + 1..].iter().map(move |&b| (a, b)));
    pairs.map(|(a, b)| apart(sim, a, b)).fold(f32::MAX, f32::min)
}

#[test]
fn nine_followers_of_one_ship_come_to_rest_apart_from_it_and_from_each_other() {
    for profile in FAMILY {
        let (mut sim, db) = scene(profile);
        let (lead, crowd) = nine(&mut sim, &db);
        let all: Vec<EntityId> = std::iter::once(lead).chain(crowd.iter().copied()).collect();
        // One order each, as scripts give them.
        let orders: Vec<Command> = crowd.iter().map(|&id| go_after(&[id], lead)).collect();
        let mut ended = run(&mut sim, &orders, 30 * HZ);
        for leg in [v(0, 0), v(2500, 1500), v(-500, 300)] {
            ended += run(&mut sim, &[fly(lead, leg)], 60 * HZ);
            for &id in &crowd {
                assert!(still(&sim, id), "{profile:?}: {id:?} is not at rest beside a ship at {leg:?}: {:?}", sim.unit(id).unwrap().target);
                assert!(apart(&sim, id, lead) < 350.0, "{profile:?}: {id:?} is {} away", apart(&sim, id, lead));
                assert_eq!((follows(&sim, id), mode(&sim, id)), (Some(lead), Some(A1OrderMode::Other)), "{profile:?}: the command stays");
            }
            assert!(still(&sim, lead) && flat(sim.unit(lead).unwrap().pos, leg) < 10.0, "{profile:?}: the ship got where it was sent");
            assert!(closest(&sim, &all) > 24.0, "{profile:?}: {} apart", closest(&sim, &all));
        }
        assert_eq!(ended, 0, "{profile:?}: nobody was stuck");
    }
}

#[test]
fn followers_keep_up_with_a_ship_under_way() {
    let (mut sim, db) = scene(Profile::Sta2Classic);
    let (lead, crowd) = nine(&mut sim, &db);
    let mut orders: Vec<Command> = crowd.iter().map(|&id| go_after(&[id], lead)).collect();
    run(&mut sim, &orders, 30 * HZ);
    orders = vec![fly(lead, v(6000, 0))];
    for second in 0..30 {
        run(&mut sim, &orders, HZ);
        orders.clear();
        let far = crowd.iter().map(|&id| apart(&sim, id, lead)).fold(0.0, f32::max);
        assert!(far < 500.0, "second {second}: one is {far} behind");
    }
    assert!(!still(&sim, lead), "the scene is long enough");
}

#[test]
fn a_follower_of_a_follower_gets_a_place_clear_of_the_ship_at_the_head() {
    let (mut sim, db) = scene(Profile::Sta2Classic);
    let head = ship(&mut sim, &db, v(0, 0));
    // The second comes from beyond the head: its place beside the first would be the head's own.
    let first = ship(&mut sim, &db, v(600, 0));
    let second = ship(&mut sim, &db, v(-900, 0));
    let ended = run(&mut sim, &[go_after(&[second], first), go_after(&[first], head)], 60 * HZ);
    assert!(still(&sim, first) && still(&sim, second) && ended == 0);
    assert!(closest(&sim, &[head, first, second]) > 24.0);
    assert!(apart(&sim, second, first) < 350.0);
    let ended = run(&mut sim, &[fly(head, v(0, 3000))], 90 * HZ);
    assert!(still(&sim, first) && still(&sim, second) && ended == 0);
    assert!(apart(&sim, first, head) < 350.0 && apart(&sim, second, first) < 350.0);
}

#[test]
fn ships_that_follow_each_other_in_a_circle_close_up_and_rest() {
    let (mut sim, db) = scene(Profile::Sta2Classic);
    let ids = [v(0, 0), v(900, 0), v(300, 1100)].map(|at| ship(&mut sim, &db, at));
    let orders = [go_after(&[ids[0]], ids[1]), go_after(&[ids[1]], ids[2]), go_after(&[ids[2]], ids[0])];
    let ended = run(&mut sim, &orders, 60 * HZ);
    assert!(ids.iter().all(|&id| still(&sim, id)) && ended == 0);
    assert!(closest(&sim, &ids) > 24.0);
    assert!((0..3).all(|i| apart(&sim, ids[i], ids[(i + 1) % 3]) < 350.0));
}

#[test]
fn a_ship_told_to_go_to_itself_stays() {
    let (mut sim, db) = scene(Profile::Sta2Classic);
    let id = ship(&mut sim, &db, v(0, 0));
    run(&mut sim, &[fly(id, v(3000, 0))], HZ);
    run(&mut sim, &[go_after(&[id], id)], 10 * HZ);
    assert!(still(&sim, id) && sim.scripted.is_empty());
}

/// The ends and the non-ends of the command, as the original has them.
#[test]
fn only_the_loss_of_the_ship_or_another_order_ends_the_command() {
    for profile in FAMILY {
        let start = || {
            let (mut sim, db) = scene(profile);
            let lead = ship(&mut sim, &db, v(0, 0));
            let id = ship(&mut sim, &db, v(0, -800));
            run(&mut sim, &[go_after(&[id], lead)], 20 * HZ);
            assert_eq!(follows(&sim, id), Some(lead));
            (sim, lead, id)
        };
        // Lost, on the way to it: the ship stops.
        let (mut sim, lead, id) = start();
        run(&mut sim, &[fly(lead, v(4000, 0))], 5 * HZ);
        run(&mut sim, &[script(CommandKind::Edit(Edit::Kill(lead)))], 10 * HZ);
        assert!(still(&sim, id) && sim.scripted.is_empty(), "{profile:?}");
        assert_eq!(mode(&sim, id), Some(A1OrderMode::Stop), "{profile:?}");
        // Another order.
        let (mut sim, _, id) = start();
        run(&mut sim, &[script(CommandKind::Order(Order::Stop { units: vec![id] }))], 5 * HZ);
        assert!(still(&sim, id) && sim.scripted.is_empty(), "{profile:?}");
        // A queued point is flown to at once.
        let (mut sim, lead, id) = start();
        run(&mut sim, &[script(CommandKind::Order(Order::Move { units: vec![id], to: v(2000, 0), queue: true, mode: None }))], 40 * HZ);
        assert!(flat(sim.unit(id).unwrap().pos, v(2000, 0)) < 10.0 && follows(&sim, id).is_none(), "{profile:?}");
        assert!(still(&sim, lead), "{profile:?}");
        // Cloaked, taken by an enemy, set down elsewhere: it goes on.
        let taken = |lead| Edit::Team(lead, PlayerId(2));
        let carried_off = |lead| Edit::Position(lead, v(3000, 500));
        for (what, edit) in [("a new owner", &taken as &dyn Fn(EntityId) -> Edit), ("carried off", &carried_off)] {
            let (mut sim, lead, id) = start();
            run(&mut sim, &[script(CommandKind::Edit(edit(lead)))], 2);
            run(&mut sim, &[fly(lead, v(3000, 2000))], 90 * HZ);
            assert!(flat(sim.unit(lead).unwrap().pos, v(3000, 2000)) < 10.0, "{profile:?}, {what}");
            assert!(follows(&sim, id) == Some(lead) && apart(&sim, id, lead) < 350.0, "{profile:?}, {what}: {} away", apart(&sim, id, lead));
        }
        let (mut sim, lead, id) = start();
        let ship = sim.units.get_mut(lead).unwrap();
        ship.flags = ship.flags.with(crate::view::UnitFlags::CLOAKED, true);
        run(&mut sim, &[fly(lead, v(3000, 0))], 60 * HZ);
        assert!(follows(&sim, id) == Some(lead) && apart(&sim, id, lead) < 350.0, "{profile:?}: cloaked");
    }
}

#[test]
fn a_station_is_reached_and_ends_the_command() {
    for profile in FAMILY {
        let (mut sim, db) = scene(profile);
        let station = base(&mut sim, &db, v(0, 0));
        let id = ship(&mut sim, &db, v(0, -2000));
        run(&mut sim, &[go_after(&[id], station)], 5 * HZ);
        assert_eq!(mode(&sim, id), Some(A1OrderMode::Other), "{profile:?}: under way");
        let over = (0..40 * HZ).find(|_| {
            run(&mut sim, &[], 1);
            mode(&sim, id) == Some(A1OrderMode::Stop)
        });
        // As soon as the gap between the two is below `tooCloseToTurn` (30), not when it touches the station.
        let gap = apart(&sim, id, station) - 72.0;
        assert!(over.is_some() && gap < 30.0 && gap > 24.0, "{profile:?}: gap {gap}");
        run(&mut sim, &[], 10 * HZ);
        assert!(still(&sim, id) && sim.scripted.is_empty(), "{profile:?}");
    }
}

#[test]
fn a_move_to_an_object_goes_after_it_when_it_is_moved_and_stops_when_it_is_gone() {
    let (mut sim, db) = scene(Profile::Sta2Classic);
    let station = base(&mut sim, &db, v(0, 0));
    let id = ship(&mut sim, &db, v(0, -2000));
    run(&mut sim, &[go_after(&[id], station)], 3 * HZ);
    run(&mut sim, &[script(CommandKind::Edit(Edit::Position(station, v(2500, -2000))))], 2 * HZ);
    // The state is saved and is in the digest.
    let mut loaded = Sim::from_snapshot(&sim.snapshot(), Some(Arc::clone(&db))).unwrap();
    for _ in 0..40 * HZ {
        let (a, b) = (WorldSource::step(&mut sim, &[]), WorldSource::step(&mut loaded, &[]));
        assert_eq!(a.view.digest, b.view.digest);
    }
    assert!(still(&sim, id) && apart(&sim, id, station) < 102.0);
    // Gone on the way: no flight to where it was.
    run(&mut sim, &[fly(id, v(0, 0))], 40 * HZ);
    run(&mut sim, &[go_after(&[id], station)], 3 * HZ);
    let at = sim.unit(id).unwrap().pos;
    sim.despawn_removed(station);
    assert!(sim.scripted.is_empty(), "none is saved with an object that is gone");
    run(&mut sim, &[], 20 * HZ);
    assert!(still(&sim, id) && flat(sim.unit(id).unwrap().pos, at) < 200.0);
}

#[test]
fn nine_ships_sent_to_a_station_all_arrive() {
    let (mut sim, db) = scene(Profile::Sta2Classic);
    let station = base(&mut sim, &db, v(0, 0));
    let crowd: Vec<EntityId> = (0..9).map(|i| ship(&mut sim, &db, v((i % 3) * 40 - 40, -1500 - (i / 3) * 40))).collect();
    let orders: Vec<Command> = crowd.iter().map(|&id| go_after(&[id], station)).collect();
    run(&mut sim, &orders, 90 * HZ);
    assert!(crowd.iter().all(|&id| still(&sim, id)) && sim.scripted.is_empty());
}

#[test]
fn a_warp_order_warps_to_the_ship_once() {
    let (mut sim, db) = scene(Profile::Sta2Classic);
    let lead = ship(&mut sim, &db, v(0, 0));
    let id = ship(&mut sim, &db, v(0, -8000));
    let order = script(CommandKind::Order(Order::Follow { units: vec![id], target: lead, warp: true }));
    let top = sim.unit(id).unwrap().stats.max_speed;
    let warped = |sim: &mut Sim, first: &[Command], ticks: u32| (0..ticks).any(|i| {
        WorldSource::step(sim, if i == 0 { first } else { &[] });
        sim.unit(id).unwrap().speed > top + top
    });
    assert!(warped(&mut sim, &[order], 60 * HZ));
    run(&mut sim, &[], 40 * HZ);
    assert!(still(&sim, id) && apart(&sim, id, lead) < 350.0 && follows(&sim, id) == Some(lead));
    assert!(!warped(&mut sim, &[fly(lead, v(0, 6000))], 30 * HZ), "behind it at impulse speed from then on");
}

#[test]
fn a_player_cannot_give_the_order() {
    let (mut sim, db) = scene(Profile::Sta2Classic);
    let lead = ship(&mut sim, &db, v(0, 0));
    let id = ship(&mut sim, &db, v(0, -800));
    let order = Order::Follow { units: vec![id], target: lead, warp: false };
    run(&mut sim, &[Command { player: PlayerId(1), seq: 1, kind: CommandKind::Order(order.clone()) }], HZ);
    assert!(sim.scripted.is_empty() && still(&sim, id));
    run(&mut sim, &[Command { player: PlayerId(1), seq: 2, kind: CommandKind::ScriptOrder(order) }], HZ);
    assert_eq!(follows(&sim, id), Some(lead), "a script's in the player's name");
}

#[test]
fn a_follower_survives_a_snapshot_and_a_forged_row_is_refused() {
    let (mut sim, db) = scene(Profile::Sta2Classic);
    let (lead, crowd) = nine(&mut sim, &db);
    let before = WorldSource::step(&mut sim, &[]).view.digest;
    let orders: Vec<Command> = crowd.iter().map(|&id| go_after(&[id], lead)).collect();
    run(&mut sim, &orders, 1);
    assert_ne!(before, sim.digest());
    run(&mut sim, &[fly(lead, v(2000, 0))], 10 * HZ);
    let mut loaded = Sim::from_snapshot(&sim.snapshot(), Some(Arc::clone(&db))).unwrap();
    for _ in 0..30 * HZ {
        let (a, b) = (WorldSource::step(&mut sim, &[]), WorldSource::step(&mut loaded, &[]));
        assert_eq!(a.view.digest, b.view.digest);
    }
    sim.scripted.rows.insert(crowd[0], Job::Follow { target: EntityId(9999), offset: Vec3::ZERO, warp: false, rest: None });
    assert!(Sim::from_snapshot(&sim.snapshot(), Some(Arc::clone(&db))).is_err());
}

/// Nobody of `ids` moves, or is told to, in the next minute and a half.
fn stay(sim: &mut Sim, ids: &[EntityId]) -> bool {
    let at: Vec<Vec3> = ids.iter().map(|&id| sim.unit(id).unwrap().pos).collect();
    (0..90 * HZ).all(|_| {
        WorldSource::step(sim, &[]);
        ids.iter().zip(&at).all(|(&id, &at)| still(sim, id) && flat(sim.unit(id).unwrap().pos, at) < 1.0)
    })
}

#[test]
fn nine_followers_of_a_ship_beside_a_solid_come_to_rest_clear_of_it() {
    for profile in FAMILY {
        for rocks in [true, false] {
            // The ship rests 40 from the edge of the field, or of the zone the planner keeps clear round a black hole.
            let fields = if rocks { vec![(v(440, 0), 400)] } else { vec![] };
            let (mut sim, db) = scene_with(profile, &fields);
            let clear = if rocks { 400.0 } else {
                sim.spawn_def(db.key("st_hole").unwrap(), PlayerId::BENCH, v(190, 0), AHEAD).unwrap();
                150.0
            };
            let middle = if rocks { v(440, 0) } else { v(190, 0) };
            let (lead, crowd) = nine(&mut sim, &db);
            let orders: Vec<Command> = crowd.iter().map(|&id| go_after(&[id], lead)).collect();
            let ended = run(&mut sim, &orders, 60 * HZ);
            let what = format!("{profile:?}, rocks {rocks}");
            for &id in &crowd {
                assert!(still(&sim, id) && follows(&sim, id) == Some(lead), "{what}: {id:?} goes on to {:?}", sim.unit(id).unwrap().target);
                let off = flat(sim.unit(id).unwrap().pos, middle);
                assert!(off > clear + 9.0, "{what}: {id:?} is {off} from the middle of the solid");
                assert!(apart(&sim, id, lead) < 450.0, "{what}: {} away", apart(&sim, id, lead));
            }
            assert!(closest(&sim, &crowd) > 24.0, "{what}");
            assert!(stay(&mut sim, &crowd), "{what}: they stay");
            assert_eq!(ended, 0, "{what}: nobody was stuck");
        }
    }
}

/// The ship rests in a narrow dead end between fields: most places beside it lie in them.
#[test]
fn followers_of_a_ship_in_a_pocket_rest_and_do_not_start_again() {
    for profile in FAMILY {
        let (mut sim, db) = scene_with(profile, &[(v(-460, 0), 400), (v(460, 0), 400), (v(0, 430), 380)]);
        let (lead, crowd) = nine(&mut sim, &db);
        let orders: Vec<Command> = crowd.iter().map(|&id| go_after(&[id], lead)).collect();
        let ended = run(&mut sim, &orders, 120 * HZ);
        assert!(stay(&mut sim, &crowd), "{profile:?}");
        assert!(crowd.iter().all(|&id| follows(&sim, id) == Some(lead)), "{profile:?}");
        assert_eq!(ended, 0, "{profile:?}: nobody was stuck");
        // It comes out again: they go with it.
        run(&mut sim, &[fly(lead, v(0, -3000))], 90 * HZ);
        assert!(crowd.iter().all(|&id| still(&sim, id) && apart(&sim, id, lead) < 450.0), "{profile:?}");
    }
}

/// The ship rests at the end of a slot hardly wider than a ship: there are fewer places than followers.
#[test]
fn followers_without_a_place_of_their_own_rest_where_they_get_to() {
    for profile in FAMILY {
        let (mut sim, db) = scene_with(profile, &[(v(-3030, 0), 3000), (v(3030, 0), 3000), (v(0, 450), 400)]);
        let (lead, crowd) = nine(&mut sim, &db);
        let orders: Vec<Command> = crowd.iter().map(|&id| go_after(&[id], lead)).collect();
        let ended = run(&mut sim, &orders, 120 * HZ);
        assert!(!sim.settle_follow_places(&db).crowded.is_empty(), "{profile:?}: the slot is too long");
        assert_eq!(ended, 0, "{profile:?}: nobody was stuck");
        assert!(stay(&mut sim, &crowd), "{profile:?}");
        assert!(crowd.iter().all(|&id| follows(&sim, id) == Some(lead) && apart(&sim, id, lead) < 500.0), "{profile:?}");
    }
}

#[test]
fn a_follower_the_watch_stopped_waits_until_the_ship_has_moved_on() {
    let (mut sim, db) = scene(Profile::Sta2Classic);
    let lead = ship(&mut sim, &db, v(0, 0));
    let id = ship(&mut sim, &db, v(0, -600));
    run(&mut sim, &[go_after(&[id], lead)], HZ);
    sim.rest_follower(id);
    assert!(stay_after_braking(&mut sim, id));
    let mut loaded = Sim::from_snapshot(&sim.snapshot(), Some(Arc::clone(&db))).unwrap();
    assert_eq!(sim.digest(), loaded.digest());
    for sim in [&mut sim, &mut loaded] {
        run(sim, &[fly(lead, v(1500, 0))], 60 * HZ);
        assert!(still(sim, id) && apart(sim, id, lead) < 350.0);
    }
}
fn stay_after_braking(sim: &mut Sim, id: EntityId) -> bool {
    run(sim, &[], 10 * HZ);
    stay(sim, &[id])
}

/// Armada I was not read, and the Native profile keeps its own rule.
#[test]
fn outside_the_armada_two_family_the_command_is_a_move_to_where_the_object_was() {
    for profile in [Profile::Sta1Classic, Profile::Native] {
        let (mut sim, db) = scene(profile);
        let lead = ship(&mut sim, &db, v(0, 0));
        let id = ship(&mut sim, &db, v(0, -1500));
        run(&mut sim, &[go_after(&[id], lead), fly(lead, v(4000, 0))], HZ);
        assert!(sim.scripted.is_empty(), "{profile:?}: a move and no more");
        run(&mut sim, &[], 60 * HZ);
        assert!(still(&sim, id) && flat(sim.unit(id).unwrap().pos, v(0, 0)) < 30.0, "{profile:?}: {:?}", sim.unit(id).unwrap().pos);
        // Toward a station: not stopped short of it by this rule, nor sent after it.
        let station = base(&mut sim, &db, v(3000, -3000));
        run(&mut sim, &[go_after(&[id], station)], HZ);
        assert!(sim.scripted.is_empty(), "{profile:?}");
    }
}

/// A rank-up and a class for a new owner exchange the object under the command.
#[test]
fn the_command_goes_on_with_an_object_that_changes_its_class() {
    for profile in FAMILY {
        for by_owner in [false, true] {
            let (mut sim, db) = scene(profile);
            let (lead, station) = (ship(&mut sim, &db, v(0, 0)), base(&mut sim, &db, v(3000, 0)));
            let (id, other) = (ship(&mut sim, &db, v(0, -900)), ship(&mut sim, &db, v(3000, -2000)));
            run(&mut sim, &[go_after(&[id], lead), go_after(&[other], station)], HZ);
            let change = |sim: &mut Sim, old, class: &str| {
                let key = db.key(class).unwrap();
                if by_owner { sim.swap_owner_class(&db, old, key) } else { sim.promote_vessel(&db, old, key) }.unwrap()
            };
            let (lead, station) = (change(&mut sim, lead, "st_destroy"), change(&mut sim, station, "st_base_b"));
            assert_eq!(follows(&sim, id), Some(lead), "{profile:?}, by owner {by_owner}");
            assert_eq!(sim.scripted.toward.get(other).map(|t| t.object), Some(station), "{profile:?}, by owner {by_owner}");
            run(&mut sim, &[fly(lead, v(0, 2000))], 60 * HZ);
            assert!(still(&sim, id) && apart(&sim, id, lead) < 350.0, "{profile:?}: {} away", apart(&sim, id, lead));
            assert!(still(&sim, other) && apart(&sim, other, station) < 102.0, "{profile:?}");
        }
    }
}

#[test]
fn a_follower_goes_on_at_impulse_behind_a_ship_that_warps_away() {
    for profile in FAMILY {
        let (mut sim, db) = scene(profile);
        let lead = ship(&mut sim, &db, v(0, 0));
        let id = ship(&mut sim, &db, v(0, -800));
        run(&mut sim, &[go_after(&[id], lead)], 20 * HZ);
        let top = sim.unit(id).unwrap().stats.max_speed;
        let away = script(CommandKind::Order(Order::MoveWarp { units: vec![lead], to: v(0, 7000), queue: false, mode: None }));
        let (mut farthest, mut ended) = (0.0_f32, 0);
        for i in 0..100 * HZ {
            ended += run(&mut sim, if i == 0 { std::slice::from_ref(&away) } else { &[] }, 1);
            farthest = farthest.max(apart(&sim, id, lead));
            assert!(sim.unit(id).unwrap().speed <= top + n(1), "{profile:?}: it does not warp");
        }
        assert!(farthest > 1500.0, "{profile:?}: the ship got away: {farthest}");
        assert!(still(&sim, id) && apart(&sim, id, lead) < 350.0 && follows(&sim, id) == Some(lead), "{profile:?}: {} away", apart(&sim, id, lead));
        assert_eq!(ended, 0, "{profile:?}");
    }
}
