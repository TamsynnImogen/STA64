//! ADR 0011 G5, the solids rule: the leg test, the leader's exemptions, forward slots, the pace
//! of filing followers and a leader grazing one side of a gap. Authored data only (the fake
//! content and synthetic craft built in code; no game files, ADR 0003).

use std::sync::Arc;

use sta_content::{ContentDb, MapDef, MoveStats, Profile, Region, RegionKind, RegionShape, Rules, UnitDef};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};

use super::{Lanes, Lead, Slot, Stretch, Trail, leg_near};
use crate::avoid::Obstacle;
use crate::command::{Command, CommandKind, MoveMode, Order};
use crate::group::pace::PaceCap;
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::spatial::{Shape, Solid};
use crate::{Sim, SimEvent, WorldSource};

fn fx(n: i32) -> Fixed {
    Fixed::from_int(n)
}

fn v(x: i32, z: i32) -> Vec3 {
    Vec3 { x: fx(x), y: Fixed::ZERO, z: fx(z) }
}

fn sphere(x: i32, z: i32, r: i32, source: Option<EntityId>) -> Obstacle {
    Obstacle::of(Solid::Sphere { centre: v(x, z), radius: fx(r) }.into(), source, false)
}

#[test]
fn a_leg_meets_a_box_grown_by_the_clearance_with_rounded_corners() {
    let b = Shape::Solid(Solid::Box { min: v(0, 0), max: v(100, 100) });
    let ten = fx(10);
    assert!(leg_near(v(-50, 50), v(150, 50), &b, ten), "through the box");
    assert!(leg_near(v(-50, 109), v(150, 109), &b, ten), "beside a face, within the clearance");
    assert!(!leg_near(v(-50, 115), v(150, 115), &b, ten), "beside a face, clear of it");
    assert!(!leg_near(v(-50, 300), v(150, 300), &b, ten), "far off");
    assert!(!leg_near(v(-50, 50), v(-20, 50), &b, ten), "ends short of the box");
    // 11.3 from the corner: clear of the rounded clearance, as collision and the planner see it.
    assert!(!leg_near(v(98, 118), v(118, 98), &b, ten), "past a corner");
    assert!(leg_near(v(96, 114), v(114, 96), &b, ten), "8.5 from the corner");
}

/// A leader inside a solid (the station it leaves) or at its own berth leaves that solid out of
/// its followers' test; one that merely passes close to a solid does not.
#[test]
fn only_the_leaders_berth_and_a_solid_it_is_inside_are_left_to_it() {
    let berth = EntityId(77);
    let obstacles = [sphere(0, 0, 100, None), sphere(400, 0, 100, Some(berth)), sphere(-400, 0, 100, None)];
    let lanes = Lanes::new(&obstacles).expect("solids");
    assert_eq!(lanes.exempt(v(50, 0), None), [0], "inside the first");
    assert_eq!(lanes.exempt(v(0, 105), None), Vec::<usize>::new(), "grazing the first counts");
    assert_eq!(lanes.exempt(v(0, 105), Some(berth)), [1], "its berth");

    // A gap of two solids at x = -130 and 130. The leader passes 10 from the left solid's edge
    // (within its body of 20, not inside it); its follower's slot, 60 to its left, lies in that
    // solid. The grazed solid is not left to the leader, so the follower files in.
    let gap = [sphere(-130, 600, 100, None), sphere(130, 600, 100, None)];
    let lanes = Lanes::new(&gap).unwrap();
    let lead = |pos: Vec3| Lead { id: EntityId(1), pos, exempt: lanes.exempt(pos, None), anchor: Vec3 { z: fx(3000), ..pos }, last_leg: true };
    let slot = |leader: Vec3, dx: i32| Slot {
        follower: EntityId(2),
        pos: Vec3 { x: leader.x + fx(dx), ..leader },
        dock: None,
        body: fx(20),
        lead: fx(150),
        offset: v(dx, 0),
        point: Vec3 { x: leader.x + fx(dx), z: fx(3000), ..leader },
    };
    let grazing = v(-20, 600);
    assert!(lanes.follow(&lead(grazing), &slot(grazing, -60)).is_some(), "the grazed solid still counts");
    // A leader inside the right solid leaves it to itself: nothing else is in its follower's lane.
    let inside = v(120, 560);
    assert!(lanes.follow(&lead(inside), &slot(inside, 60)).is_none());
}

/// A follower whose slot is ahead of the leader keeps its place ahead of it in the file; one
/// level with the leader or behind it takes its place behind.
#[test]
fn a_forward_slot_files_ahead_of_the_leader() {
    let gap = [sphere(-160, 300, 100, None), sphere(160, 300, 100, None)];
    let lanes = Lanes::new(&gap).unwrap();
    let leader = v(0, 0);
    let lead = Lead { id: EntityId(1), pos: leader, exempt: Vec::new(), anchor: v(0, 3000), last_leg: true };
    let slot = |offset: Vec3| Slot { follower: EntityId(2), pos: offset, dock: None, body: fx(20), lead: fx(150), offset, point: v(0, 3000) };
    let (aim, ahead) = lanes.follow(&lead, &slot(v(60, 80))).expect("the forward slot's lane meets a solid");
    assert_eq!(ahead.point, v(0, 100), "its slot's distance ahead of the leader");
    assert!(aim.z > fx(80), "it steers forward, not back past the leader");
    let (_, level) = lanes.follow(&lead, &slot(v(80, 0))).expect("the level slot's lane meets a solid");
    assert_eq!(level.point, v(0, -80), "its slot's distance behind the leader");
}

/// A filing follower level with or ahead of its place is held to the leader's current speed
/// times G7's factor, so it never overtakes the leader; one behind its place is not capped.
#[test]
fn a_filing_follower_ahead_of_its_place_is_paced_and_one_behind_is_not() {
    let mut sim = crate::movement::approach_tests::sim(crate::movement::approach_tests::db(Profile::Sta2Classic, None));
    let key = sim.content.as_deref().unwrap().key("st_destroy").unwrap();
    let ahead_of = (Fixed::ZERO, Fixed::ONE);
    let leader = sim.spawn_def(key, PlayerId(1), v(0, 1000), ahead_of).unwrap();
    let follower = sim.spawn_def(key, PlayerId(1), v(0, 900), ahead_of).unwrap();
    let speed = fx(100);
    sim.units.get_mut(leader).unwrap().speed = speed;
    let place = |z: i32| Trail { follower, leader, point: v(0, z), dir: ahead_of };
    let cap = |sim: &Sim| {
        let mut out = Vec::new();
        sim.trail_pace(&mut out);
        out.into_iter().find(|(id, _)| *id == follower).map(|(_, c)| c)
    };
    sim.nav.formation_trail = vec![place(900)];
    match cap(&sim) {
        Some(PaceCap::MaxSpeeds { impulse: Some(s), warp: None }) => assert!((s - speed).abs() < fx(1), "on its place: the leader's speed ({s:?})"),
        other => panic!("on its place it is paced: {other:?}"),
    }
    sim.nav.formation_trail = vec![place(850)];
    match cap(&sim) {
        Some(PaceCap::MaxSpeeds { impulse: Some(s), warp: None }) => assert!(s < speed && s >= speed * Fixed::from_f64(0.2), "ahead: slower than the leader ({s:?})"),
        other => panic!("ahead of its place it is paced: {other:?}"),
    }
    sim.nav.formation_trail = vec![place(950)];
    assert_eq!(cap(&sim), None, "behind its place: not capped");
}

fn gap_db() -> Arc<ContentDb> {
    let base = sta_content::fake::db_with_formations();
    let mut b = ContentDb::builder().profile(Profile::Sta2Classic).features(Profile::Sta2Classic.features());
    for w in base.weapons() {
        b = b.weapon(w.clone());
    }
    for u in base.units() {
        b = b.unit(u.clone());
    }
    let mut big = UnitDef::new("fx_big", "craft");
    big.race = "fx".into();
    big.movement = MoveStats::from_f32(160.0, 1.5, 1.5, 1.2, 0.3);
    big.hull = fx(300);
    big.radius = fx(260);
    big.stats.ship_type = Some("b".into());
    Arc::new(b.unit(big).build().unwrap().with_formations(base.formations().clone()).with_rules(Rules::default()))
}

/// The gap of the integration test (two fields, 40 wider than one body of 195), with the group
/// started 30 off its centre, so the leader passes close to one field. No member is held at a
/// field, and no follower switches between filing and its slot more than twice (once in, once
/// out): the grazed field does not switch the rule off and on.
#[test]
fn a_leader_grazing_one_side_of_a_gap_does_not_make_its_followers_flicker() {
    let (half, r) = (215, 200);
    let field = |x: i32| Region { kind: RegionKind::AsteroidField, odf: "fx_rocks".into(), shape: RegionShape::Sphere { centre: v(x, 1500), radius: fx(r) } };
    let mut map = MapDef::empty();
    map.regions = vec![field(-(half + r)), field(half + r)];
    let seat = PlayerSetup { id: PlayerId(0), team: TeamId(0), race: "fx".into(), control: Control::Human };
    let mut sim = Sim::from_setup(&GameSetup { seed: 17, map: Arc::new(map), content: gap_db(), players: vec![seat], options: GameOptions::default() });
    let key = sim.content.as_deref().unwrap().key("fx_big").unwrap();
    let ids: Vec<EntityId> = [-510, 30, 570].iter().map(|&x| sim.spawn_def(key, PlayerId(0), v(x, 0), (Fixed::ZERO, Fixed::ONE)).unwrap()).collect();
    let order = Order::Move { units: ids.clone(), to: v(30, 5000), queue: false, mode: Some(MoveMode::Formation) };
    sim.step(&[Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(order) }]);
    let leader = sim.groups.of_entity(ids[0]).expect("group").leader;
    let mut blocked = 0;
    let mut filing = [false; 3];
    let mut switches = [0; 3];
    let mut filed = [false; 3];
    for _ in 0..3000 {
        let out = sim.step(&[]);
        blocked += out.events.iter().filter(|e| matches!(e, SimEvent::OrderBlocked { .. })).count();
        for (k, &id) in ids.iter().enumerate() {
            let now = sim.nav.last_formation_trail.iter().any(|t| t.follower == id);
            if now != filing[k] {
                switches[k] += 1;
                filing[k] = now;
            }
            filed[k] |= now;
        }
        if ids.iter().all(|&id| sim.units.get(id).unwrap().target.is_none()) {
            break;
        }
    }
    assert_eq!(blocked, 0, "a member was held at a field");
    for (k, &id) in ids.iter().enumerate() {
        if id != leader {
            assert!(filed[k], "{id:?} filed through the gap");
        }
        assert!(switches[k] <= 2, "{id:?} switched between filing and its slot {} times", switches[k]);
        assert!(sim.units.get(id).unwrap().target.is_none(), "{id:?} arrived");
    }
}

/// Stations collide by their shield outline in the Armada II family. A long, thin outline
/// (invented, 60 across and 400 along the way) stands 250 beside a formation's line of flight:
/// its bounding circle (400) covers the followers' lanes, the outline itself is well clear of
/// them. The followers keep their slots past it (none files behind the leader), and all arrive.
#[test]
fn followers_keep_their_slots_past_an_outline_they_clear() {
    let base = sta_content::fake::db_with_formations();
    let mut b = ContentDb::builder().profile(Profile::Sta2Classic).features(Profile::Sta2Classic.features());
    for w in base.weapons() {
        b = b.weapon(w.clone());
    }
    for u in base.units() {
        let mut u = u.clone();
        if u.odf == "fx_yard" {
            u.radius = fx(300);
            u.scale = Fixed::ONE;
            u.shield_geometry = Some(sta_content::def::ShieldGeometry { centre: Vec3::ZERO, axes: Vec3::from_f32([60.0, 80.0, 400.0]) });
        }
        b = b.unit(u);
    }
    let mut light = UnitDef::new("fx_light", "craft");
    light.race = "fx".into();
    light.movement = MoveStats::from_f32(160.0, 1.5, 1.5, 1.2, 0.3);
    light.hull = fx(300);
    light.radius = fx(25);
    light.stats.ship_type = Some("b".into());
    let db = Arc::new(b.unit(light).build().unwrap().with_formations(base.formations().clone()).with_rules(Rules::default()));
    let seats = [0, 1].map(|id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control: Control::Human });
    let mut sim = Sim::from_setup(&GameSetup { seed: 17, map: Arc::new(MapDef::empty()), content: db, players: seats.to_vec(), options: GameOptions::default() });
    let yard = sim.content.as_deref().unwrap().key("fx_yard").unwrap();
    let station = sim.spawn_def(yard, PlayerId(1), v(250, 1500), (Fixed::ZERO, Fixed::ONE)).unwrap();
    let outline = sim.obstacles().into_iter().find(|o| o.source == Some(station)).and_then(|o| o.ellipse);
    assert!(outline.is_some(), "the station collides by its outline");
    let key = sim.content.as_deref().unwrap().key("fx_light").unwrap();
    let ids: Vec<EntityId> = [-60, 0, 60].iter().map(|&x| sim.spawn_def(key, PlayerId(0), v(x, 0), (Fixed::ZERO, Fixed::ONE)).unwrap()).collect();
    sim.step(&[
        Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(Order::Formation { units: ids.clone(), kind: crate::movement::FORM_LINE }) },
        Command { player: PlayerId(0), seq: 1, kind: CommandKind::Order(Order::Move { units: ids.clone(), to: v(0, 3500), queue: false, mode: Some(MoveMode::Formation) }) },
    ]);
    let mut filed = 0;
    for _ in 0..2000 {
        sim.step(&[]);
        filed += sim.nav.last_formation_trail.len();
        if ids.iter().all(|&id| sim.units.get(id).unwrap().target.is_none()) {
            break;
        }
    }
    assert_eq!(filed, 0, "followers filed behind the leader past an outline they clear");
    for &id in &ids {
        assert!(sim.units.get(id).unwrap().target.is_none(), "{id:?} arrived");
    }
}

/// The file of a group move holds the craft behind and only it, only on its stretch, and never for
/// one that is out of the move: dead, disabled, captured or under another order.
#[test]
fn a_file_never_waits_for_a_craft_out_of_the_move_and_holds_only_on_its_stretch() {
    let north = (Fixed::ZERO, Fixed::ONE);
    let mut sim = crate::movement::approach_tests::sim(crate::movement::approach_tests::db(Profile::Sta2Classic, None));
    let key = sim.content.as_deref().unwrap().key("st_destroy").unwrap();
    // The leader is ahead with room; two followers side by side, a third well behind them.
    let ids: Vec<EntityId> = [v(0, 1400), v(-40, 1030), v(40, 1000), v(0, 700)].map(|p| sim.spawn_def(key, PlayerId(1), p, north).unwrap()).to_vec();
    let move_order = |seq, units: &[EntityId], to| Command { player: PlayerId(1), seq, kind: CommandKind::Order(Order::Move { units: units.to_vec(), to, queue: false, mode: Some(MoveMode::Group) }) };
    sim.step(&[move_order(0, &ids, v(0, 9000))]);
    let group = sim.groups.groups.iter_mut().find(|g| g.contains(ids[1])).expect("a group");
    group.leader = ids[0];
    group.files = vec![Stretch { from: v(0, 0), to: v(0, 3000), gap: fx(200) }];
    assert!(ids.iter().all(|id| group.contains(*id)), "one group");
    for &id in &ids[1..] {
        sim.units.get_mut(id).unwrap().target = Some(v(0, 3500));
    }
    let held = |sim: &Sim| sim.file_pace();
    let speed = sim.units.get(ids[2]).unwrap().stats.max_speed;
    for &id in &ids {
        sim.units.get_mut(id).unwrap().speed = speed;
    }
    let caps = held(&sim);
    assert_eq!(caps.iter().map(|c| c.0).collect::<Vec<_>>(), [ids[2]], "the one behind gives way; the foremost and one with room do not");
    assert!(caps[0].1 < speed && caps[0].1 > Fixed::ZERO, "it slows and never stands");
    let mut elsewhere = sim.clone();
    for &id in &ids {
        let u = elsewhere.units.get_mut(id).unwrap();
        u.pos.x = u.pos.x + fx(2000);
    }
    assert!(held(&elsewhere).is_empty(), "craft still on their way to the stretch are not in its file");

    type Change = fn(&mut Sim, EntityId);
    let out_of_the_move: [(&str, Change); 7] = [
        ("at a stand", |s, id| s.units.get_mut(id).unwrap().speed = Fixed::from_f64(0.01)),
        ("sent another way by the watch", |s, id| {
            let target = s.units.get(id).unwrap().target.unwrap();
            let row = crate::watchdog::Row { target, best: 9000, since: s.clock, reported: false, keep_out: v(0, 0), replanned: 1, keep_out_radius: Fixed::ZERO, born: 1, replans: 1, own_keep_out: v(0, 0), headway: false, look: Default::default() };
            s.watchdog = crate::watchdog::Watchdog::from_rec(vec![(id, row)], vec![], vec![], vec![], vec![]).unwrap();
        }),
        ("disabled", |s, id| s.units.get_mut(id).unwrap().flags.0 |= crate::view::UnitFlags::ENGINES_OFF.0),
        ("captured", |s, id| s.units.get_mut(id).unwrap().owner = PlayerId(0)),
        ("dying", |s, id| {
            s.units.get_mut(id).unwrap().flags.0 |= crate::view::UnitFlags::DYING.0;
            let row = crate::combat::dying::Row { ends: s.clock + 100, by: None };
            s.dying = crate::combat::dying::Dying::from_rows(vec![(id, row)], s.clock, &s.units).unwrap();
        }),
        ("dead", |s, id| { s.units.remove(id); }),
        ("ordered elsewhere", |s, id| s.units.get_mut(id).unwrap().target = Some(v(-900, 1030))),
    ];
    for (why, change) in out_of_the_move {
        let mut other = sim.clone();
        change(&mut other, ids[1]);
        assert_eq!(held(&other), [], "{why}: nobody waits");
    }
    // An order of its own takes it out of the group.
    let mut other = sim.clone();
    other.step(&[move_order(1, &ids[1..2], v(-900, 1030))]);
    assert!(!other.groups.of_entity(ids[2]).unwrap().contains(ids[1]));
    // Before the stretch and past the solid each craft flies at its own speed.
    for (why, from, to) in [("before", 1100, 3000), ("after", 0, 900)] {
        let mut other = sim.clone();
        let group = other.groups.groups.iter_mut().find(|g| g.contains(ids[1])).unwrap();
        group.files = vec![Stretch { from: v(0, from), to: v(0, to), gap: fx(200) }];
        assert_eq!(held(&other), [], "{why} the file");
    }
}

/// Armada I has no file (G5): its group move past a narrow gap gives every follower only its own
/// shifted points, and a small leader plans for itself, though the same move files in Armada II.
#[test]
fn an_armada_one_group_move_has_no_file() {
    let files = |profile| {
        let ship = |name: &str, radius| {
            let mut ship = UnitDef::new(name, "craft");
            (ship.hull, ship.radius) = (fx(100), fx(radius));
            ship.movement = MoveStats::from_f32(100.0, 1.0, 3.0, 1.0, 2.0);
            ship
        };
        let content = ContentDb::builder().profile(profile).a1_play_physics(Some(crate::kinematics::a1_tests::play())).unit(ship("small", 8)).unit(ship("large", 30)).build().unwrap();
        let [small, large] = ["small", "large"].map(|n| content.key(n).unwrap());
        let mut map = MapDef::empty();
        for side in [-1, 1] {
            map.regions.extend((0..6).map(|i| Region { kind: RegionKind::AsteroidField, odf: "rocks".into(), shape: RegionShape::Sphere { centre: v(side * (310 + i * 400), 2200), radius: fx(250) } }));
        }
        let seat = PlayerSetup { id: PlayerId(0), team: TeamId(0), race: "fx".into(), control: Control::Human };
        let mut sim = Sim::from_setup(&GameSetup { seed: 7, map: Arc::new(map), content: Arc::new(content), players: vec![seat], options: GameOptions::default() });
        let ids: Vec<EntityId> = (0..6).map(|i| sim.spawn_def(if i == 1 { small } else { large }, PlayerId(0), v((i % 3 - 1) * 150, -(i / 3) * 150), (Fixed::ZERO, Fixed::ONE)).unwrap()).collect();
        sim.step(&[Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(Order::Move { units: ids.clone(), to: v(0, 5000), queue: false, mode: Some(MoveMode::Group) }) }]);
        sim.groups.groups[0].leader = ids[1];
        (sim.groups.groups[0].files.len(), sim.groups.filed().count(), sim.group_max_body_radius(ids[1]).is_some())
    };
    let (stretches, craft, largest) = files(Profile::Sta2Classic);
    assert!(stretches > 0 && craft > 0 && largest, "Armada II files: {stretches} {craft} {largest}");
    assert_eq!(files(Profile::Sta1Classic), (0, 0, false));
}

/// A craft that stands in the file without progress leaves it after a while for its own way to the
/// next point after it, one that still moves leaves it when the stuck-order watch replans, and the
/// watch's time runs on: as a follower, after it has become the leader and when its group has
/// dissolved. Its place at the destination is kept though it lies on the leader's track, with a
/// queued move after it.
#[test]
fn a_stalled_craft_leaves_the_file_before_the_watch_replans() {
    use crate::watchdog::{LEAVE_FILE, REPLAN};
    const { assert!(LEAVE_FILE < REPLAN) };
    let north = (Fixed::ZERO, Fixed::ONE);
    let mut start = crate::movement::approach_tests::sim(crate::movement::approach_tests::db(Profile::Sta2Classic, None));
    let key = start.content.as_deref().unwrap().key("st_destroy").unwrap();
    let ids = [v(0, 400), v(40, 200)].map(|p| start.spawn_def(key, PlayerId(1), p, north).unwrap());
    start.step(&[Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(Order::Move { units: ids.to_vec(), to: v(0, 9000), queue: false, mode: Some(MoveMode::Group) }) }]);
    start.groups.groups[0].leader = ids[0];
    start.groups.groups[0].files = vec![Stretch { from: v(0, 0), to: v(0, 3000), gap: fx(100) }];
    let (slot, queued) = (v(0, 9000), v(500, 12_000));
    let file = [v(0, 1000), v(0, 2000), v(0, 3500)];
    start.units.get_mut(ids[1]).unwrap().target = Some(file[0]);
    start.movement.set_waypoints(ids[1], vec![file[1], file[2], slot, queued]);
    start.groups.filed.insert(ids[1], file.to_vec());
    let since = 1;
    let row = crate::watchdog::Row { target: file[0], best: 1, since, reported: false, keep_out: v(0, 0), replanned: 0, keep_out_radius: Fixed::ZERO, born: 1, replans: 0, own_keep_out: v(0, 0), headway: false, look: Default::default() };
    start.watchdog = crate::watchdog::Watchdog::from_rec(vec![(ids[1], row)], vec![], vec![], vec![], vec![]).unwrap();

    type Change = fn(&mut Sim, EntityId);
    let places: [(&str, Change); 3] = [
        ("a follower", |_, _| ()),
        ("the leader now", |s, id| s.groups.groups[0].leader = id),
        ("its group dissolved", |s, _| s.groups.groups.clear()),
    ];
    let fifth = start.units.get(ids[1]).unwrap().stats.max_speed / fx(5);
    for (who, change) in places {
        for (speed, after) in [(Fixed::ZERO, LEAVE_FILE), (fifth, REPLAN)] {
            let mut sim = start.clone();
            change(&mut sim, ids[1]);
            sim.units.get_mut(ids[1]).unwrap().speed = speed;
            let target = |sim: &Sim| sim.units.get(ids[1]).unwrap().target;
            sim.clock = since + after - 1;
            sim.step_files();
            assert_eq!(target(&sim), Some(file[0]), "{who}, {speed:?}: not yet");
            sim.clock += 1;
            sim.step_files();
            assert_eq!(target(&sim), Some(slot), "{who}, {speed:?}: past every point of the file");
            assert_eq!(sim.movement.course(ids[1]).unwrap().waypoints, [queued], "{who}");
            assert_eq!(sim.watchdog.row(ids[1]).map(|r| (r.target, r.since)), Some((slot, since)), "{who}");
            sim.step_files();
            assert!(sim.groups.filed.is_empty(), "{who}: nothing left of the file");
        }
    }
}

/// Craft of top speed 30 and radius 60 in one group's file: `n` side by side at z = 1000, their
/// points in the file far ahead, the leader farther still.
fn slow_file(n: i32) -> (Sim, Vec<EntityId>) {
    let north = (Fixed::ZERO, Fixed::ONE);
    let mut ship = UnitDef::new("ship", "craft");
    ship.hull = fx(100);
    ship.radius = fx(60);
    ship.movement = MoveStats::from_f32(30.0, 1.0, 1.0, 1.0, 1.0);
    let content = ContentDb::builder().profile(Profile::Sta2Classic).features(Profile::Sta2Classic.features()).unit(ship).build().unwrap();
    let key = content.key("ship").unwrap();
    let seat = PlayerSetup { id: PlayerId(0), team: TeamId(0), race: "fx".into(), control: Control::Human };
    let mut sim = Sim::from_setup(&GameSetup { seed: 7, map: Arc::new(MapDef::empty()), content: Arc::new(content), players: vec![seat], options: GameOptions::default() });
    let ids: Vec<EntityId> = (0..n).map(|i| sim.spawn_def(key, PlayerId(0), v(i * 130 - n * 65, 1000), north).unwrap()).collect();
    let leader = sim.spawn_def(key, PlayerId(0), v(0, 1900), north).unwrap();
    let units = ids.iter().copied().chain([leader]).collect();
    sim.step(&[Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(Order::Move { units, to: v(0, 8000), queue: false, mode: Some(MoveMode::Group) }) }]);
    assert_eq!(sim.groups.groups.len(), 1);
    sim.groups.groups[0].leader = leader;
    sim.groups.groups[0].files = vec![Stretch { from: v(0, 0), to: v(0, 9000), gap: fx(120) }];
    for (i, &id) in ids.iter().enumerate() {
        let point = v(0, 6000 - 130 * i as i32);
        sim.units.get_mut(id).unwrap().target = Some(point);
        sim.movement.set_waypoints(id, vec![v(i as i32 * 130, 8000)]);
        sim.groups.filed.insert(id, vec![point]);
    }
    (sim, ids)
}

/// Slow craft that start side by side and are held in file one behind the other keep in it: being
/// held is progress at the speed they are held to.
#[test]
fn slow_craft_held_in_file_stay_in_it() {
    let (mut sim, ids) = slow_file(12);
    let mut held = false;
    for tick in 0..2 * crate::watchdog::REPLAN {
        sim.step(&[]);
        held |= sim.file_pace().iter().any(|c| c.1 < fx(8));
        for &id in &ids {
            assert!(sim.groups.filed.get(id).is_some(), "{id:?} left the file at tick {tick}");
            assert!(sim.watchdog.row(id).is_none_or(|r| r.replanned == 0), "{id:?} replanned at tick {tick}");
        }
    }
    assert!(held, "some were held to about a fifth of their speed");
}

/// A craft that crawls in the file without getting on, and so never stands, is the stuck-order
/// watch's: it leaves the file and replans when the watch does for any craft, held or not.
#[test]
fn a_crawling_craft_in_file_is_replanned_by_the_watch() {
    let (mut sim, ids) = slow_file(2);
    let places = [v(0, 1050), v(0, 1000)];
    let (mut left, mut held) = ([None; 2], false);
    for tick in 0..=crate::watchdog::REPLAN + 5 {
        for (&id, at) in ids.iter().zip(places) {
            let u = sim.units.get_mut(id).unwrap();
            (u.pos, u.speed) = (at, fx(6));
        }
        held |= sim.file_pace().iter().any(|c| c.0 == ids[1]);
        sim.step(&[]);
        for (left, &id) in left.iter_mut().zip(&ids) {
            if left.is_none() && sim.watchdog.row(id).is_some_and(|r| r.replanned != 0) {
                *left = Some(tick);
                assert_eq!(sim.units.get(id).unwrap().target.map(|t| t.z), Some(fx(8000)), "{id:?} flies on beyond the file");
            }
        }
    }
    assert!(held, "the one behind was held");
    assert!(left.iter().all(|t| t.is_some_and(|t| t > crate::watchdog::LEAVE_FILE)), "both replanned, not before: {left:?}");
}
