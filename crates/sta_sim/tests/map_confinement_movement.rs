//! Public simulation checks for confined command targets and obstacle steering.

use std::sync::Arc;

use sta_content::{
    ContentDb, MapDef, MapObject, MoveStats, Profile, Region, RegionKind, RegionShape, UnitDef,
};
use sta_content::def::ShieldGeometry;
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};
use sta_sim::command::{Command, CommandKind, Edit, Order};
use sta_sim::movement::FORM_LINE;
use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use sta_sim::{Sim, SimEvent, WorldSource};

fn n(x: i32) -> Fixed {
    Fixed::from_int(x)
}
fn p(x: i32, z: i32) -> Vec3 {
    Vec3 {
        x: n(x),
        y: Fixed::ZERO,
        z: n(z),
    }
}
fn upper() -> Fixed {
    n(400) - Fixed::from_bits(429496736)
}

fn content(with_station: bool) -> Arc<ContentDb> {
    let mut craft = UnitDef::new("craft", "craft");
    craft.hull = n(100);
    craft.radius = n(100); // body radius 75
    craft.movement = MoveStats::from_f32(120.0, 2.0, 2.0, 2.0, 1.0);
    let mut builder = ContentDb::builder().profile(Profile::Fo4).unit(craft);
    if with_station {
        let mut station = UnitDef::new("station", "starbase");
        station.hull = n(100);
        station.radius = n(40); // solid radius 30
        builder = builder.unit(station);
    }
    Arc::new(builder.build().unwrap())
}

fn setup(db: Arc<ContentDb>, regions: Vec<Region>, objects: Vec<(&str, u8, Vec3)>) -> GameSetup {
    let mut map = MapDef::empty();
    map.bounds = (p(-500, -500), p(500, 500));
    map.regions = regions;
    map.objects = objects
        .into_iter()
        .map(|(odf, owner, pos)| MapObject {
            odf: odf.into(),
            owner: Some(owner),
            pos,
            heading: (Fixed::ONE, Fixed::ZERO),
            label: None,
            initial: None,
        })
        .collect();
    GameSetup {
        seed: 97,
        map: Arc::new(map),
        content: db,
        players: [0, 1]
            .into_iter()
            .map(|id| PlayerSetup {
                id: PlayerId(id),
                team: TeamId(id),
                race: "synthetic".into(),
                control: Control::Idle,
            })
            .collect(),
        options: GameOptions::default(),
    }
}

fn spawn(sim: &mut Sim, owner: u8, at: Vec3) -> EntityId {
    let key = sim.content().unwrap().key("craft").unwrap();
    sim.spawn_def(key, PlayerId(owner), at, (Fixed::ONE, Fixed::ZERO))
        .unwrap()
}

fn mv(player: u8, seq: u32, ids: &[EntityId], to: Vec3, queue: bool) -> Command {
    Command {
        player: PlayerId(player),
        seq,
        kind: CommandKind::Order(Order::Move {
            units: ids.to_vec(),
            to,
            queue,
            mode: None,
        }),
    }
}

fn force(seq: u32, id: EntityId, enabled: bool) -> Command {
    Command {
        player: PlayerId::SCRIPT,
        seq,
        kind: CommandKind::Edit(Edit::ForceOntoMap { id, enabled }),
    }
}

fn accepted(events: &[SimEvent]) {
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, SimEvent::Rejected { .. })),
        "{events:?}"
    );
}

#[test]
fn final_flag_in_batch_governs_target_projection() {
    let db = content(false);
    let mut sim = Sim::from_setup(&setup(db, vec![], vec![]));
    let id = spawn(&mut sim, 0, p(0, 0));
    accepted(
        &sim.step(&[mv(0, 1, &[id], p(467, 0), false), force(1, id, false)])
            .events,
    );
    assert_eq!(sim.force_onto_map(id), Some(false));
    assert_eq!(sim.unit(id).unwrap().target, Some(p(467, 0)));

    accepted(
        &sim.step(&[mv(0, 2, &[id], p(467, 0), false), force(2, id, true)])
            .events,
    );
    assert_eq!(sim.force_onto_map(id), Some(true));
    assert_eq!(sim.unit(id).unwrap().target.unwrap().x, upper());

    accepted(
        &sim.step(&[
            mv(0, 3, &[id], p(467, 0), false),
            force(3, id, true),
            force(4, id, false),
        ])
        .events,
    );
    assert_eq!(sim.force_onto_map(id), Some(false));
    assert_eq!(sim.unit(id).unwrap().target, Some(p(467, 0)));
}

#[test]
fn active_formation_and_queued_waypoints_are_confined() {
    let mut sim = Sim::from_setup(&setup(content(false), vec![], vec![]));
    let a = spawn(&mut sim, 0, p(-100, -100));
    let b = spawn(&mut sim, 0, p(100, -100));
    let formation = Command {
        player: PlayerId(0),
        seq: 1,
        kind: CommandKind::Order(Order::Formation {
            units: vec![a, b],
            kind: FORM_LINE,
        }),
    };
    accepted(&sim.step(&[formation]).events);
    accepted(&sim.step(&[mv(0, 2, &[a, b], p(467, 467), false)]).events);
    for id in [a, b] {
        let target = sim.unit(id).unwrap().target.unwrap();
        assert!(
            target.x <= n(400) && target.z <= n(400),
            "{id:?}: {target:?}"
        );
        assert!(target.x >= n(-400) && target.z >= n(-400));
    }

    // A queued second leg must be projected before it becomes the current leg.
    let mut sim = Sim::from_setup(&setup(content(false), vec![], vec![]));
    let id = spawn(&mut sim, 0, p(0, 0));
    accepted(&sim.step(&[mv(0, 1, &[id], p(250, 0), false)]).events);
    accepted(&sim.step(&[mv(0, 2, &[id], p(467, 0), true)]).events);
    let mut second = false;
    for _ in 0..900 {
        sim.step(&[]);
        if sim.unit(id).unwrap().target.is_some_and(|t| t.x > n(250)) {
            second = true;
            assert_eq!(sim.unit(id).unwrap().target.unwrap().x, upper());
            break;
        }
    }
    assert!(second, "queued leg never became active");
}

/// A formation led along the map's edge: the place of its outer craft lies outside the map's limits.
/// It is moved onto the map, so the craft flies there and not to a solid far away.
#[test]
fn a_formation_place_beyond_the_edge_is_moved_onto_the_map() {
    let rocks = Region {
        kind: RegionKind::AsteroidField,
        odf: "rocks".into(),
        shape: RegionShape::Sphere { centre: p(1500, 1000), radius: n(200) },
    };
    let mut game = setup(content(false), vec![rocks], vec![]);
    Arc::make_mut(&mut game.map).bounds = (p(-3000, -3000), p(3000, 3000));
    let mut sim = Sim::from_setup(&game);
    let ids = [spawn(&mut sim, 0, p(2500, -1500)), spawn(&mut sim, 0, p(2800, -1500))];
    let line = Order::Formation { units: ids.to_vec(), kind: FORM_LINE };
    accepted(&sim.step(&[Command { player: PlayerId(0), seq: 1, kind: CommandKind::Order(line) }]).events);
    accepted(&sim.step(&[mv(0, 2, &ids, p(2890, 1500), false)]).events);
    let mut at_edge = false;
    for _ in 0..2400 {
        sim.step(&[]);
        for target in ids.iter().filter_map(|&id| sim.unit(id).unwrap().target) {
            at_edge |= target.x > n(2899);
            assert!(target.x <= n(2900), "a place beyond the edge: {:?}", target.to_f32());
        }
    }
    assert!(at_edge, "no place at the edge: the scene proves nothing");
    for id in ids {
        let unit = sim.unit(id).unwrap();
        assert!(unit.target.is_none(), "{id:?} still under way at {:?}", unit.pos.to_f32());
        assert!((unit.pos.z - n(1500)).abs() < n(300) && unit.pos.x > n(2400), "{id:?} stopped at {:?}", unit.pos.to_f32());
    }
}

#[test]
fn station_solid_blocks_craft_of_any_owner() {
    let db = content(true);
    for owner in [0, 1] {
        let mut sim = Sim::from_setup(&setup(db.clone(), vec![], vec![("station", owner, p(0, 0))]));
        let craft = spawn(&mut sim, 0, p(-300, 0));
        accepted(&sim.step(&[mv(0, 1, &[craft], p(0, 0), false)]).events);
        for _ in 0..450 {
            sim.step(&[]);
        }
        let at = sim.unit(craft).unwrap().pos;
        assert!(at.x * at.x + at.z * at.z >= n(105) * n(105), "owner {owner}: {at:?}");
    }
}

#[test]
fn border_sphere_contact_stays_inside_and_clear() {
    let db = content(true);
    let mut sim = Sim::from_setup(&setup(db, vec![], vec![("station", 1, p(350, 0))]));
    let id = spawn(&mut sim, 0, p(350, -300));
    accepted(&sim.step(&[mv(0, 1, &[id], p(467, 0), false)]).events);
    let first = sim.unit(id).unwrap().pos;
    for _ in 0..450 {
        sim.step(&[]);
    }
    let at = sim.unit(id).unwrap().pos;
    assert!(at.z > first.z, "no legal inward progress: {at:?}");
    assert!(
        at.x >= n(-400) && at.x <= n(400) && at.z >= n(-400) && at.z <= n(400),
        "{at:?}"
    );
    let dx = at.x - n(350);
    assert!(
        dx * dx + at.z * at.z >= n(105) * n(105),
        "clipped into blocker: {at:?}"
    );
}

#[test]
fn blocked_preferred_detour_uses_inward_side() {
    // Traveling left makes the old preferred tangent point above the upper
    // Z comparison limit. The alternate tangent remains inside the map.
    let db = content(true);
    let mut sim = Sim::from_setup(&setup(db, vec![], vec![("station", 1, p(0, 350))]));
    let key = sim.content().unwrap().key("craft").unwrap();
    let id = sim
        .spawn_def(key, PlayerId(0), p(300, 350), (-Fixed::ONE, Fixed::ZERO))
        .unwrap();
    accepted(&sim.step(&[mv(0, 1, &[id], p(-300, 350), false)]).events);
    let mut crossed = false;
    for _ in 0..600 {
        sim.step(&[]);
        let at = sim.unit(id).unwrap().pos;
        assert!(at.z <= n(400), "escaped volume while detouring: {at:?}");
        if at.x < n(-120) {
            crossed = true;
            assert!(at.z < n(350), "did not take inward side: {at:?}");
            break;
        }
    }
    assert!(crossed, "alternate detour did not carry craft past blocker");
}

#[test]
fn fully_occluded_space_holds_and_snapshot_keeps_logical_target() {
    let wall = Region {
        kind: RegionKind::AsteroidField,
        odf: "synthetic_wall".into(),
        shape: RegionShape::Box {
            min: p(-400, -400),
            max: p(400, 400),
        },
    };
    let db = content(false);
    let mut sim = Sim::from_setup(&setup(db.clone(), vec![wall], vec![]));
    let id = spawn(&mut sim, 0, p(-400, 0));
    accepted(&sim.step(&[mv(0, 1, &[id], p(300, 0), false)]).events);
    for _ in 0..60 {
        assert_eq!(sim.unit(id).unwrap().target, Some(p(300, 0)));
        sim.step(&[]);
    }
    let saved = sim.snapshot();
    let mut loaded = Sim::from_snapshot(&saved, Some(db)).unwrap();
    assert_eq!(loaded.unit(id).unwrap().target, Some(p(300, 0)));
    assert_eq!(loaded.digest(), sim.digest());
    for _ in 0..30 {
        sim.step(&[]);
        loaded.step(&[]);
    }
    assert_eq!(loaded.digest(), sim.digest());
    assert_eq!(loaded.unit(id).unwrap().target, Some(p(300, 0)));
}

fn walled_in() -> (Sim, EntityId, Arc<ContentDb>) {
    let wall = Region {
        kind: RegionKind::AsteroidField,
        odf: "synthetic_wall".into(),
        shape: RegionShape::Box {
            min: p(-400, -400),
            max: p(400, 400),
        },
    };
    let db = content(false);
    let mut sim = Sim::from_setup(&setup(db.clone(), vec![wall], vec![]));
    let id = spawn(&mut sim, 0, p(-400, 0));
    (sim, id, db)
}

fn fell_short(events: &[SimEvent]) -> usize {
    events.iter().filter(|e| matches!(e, SimEvent::OrderFellShort { .. })).count()
}

fn blocked(events: &[SimEvent]) -> usize {
    events.iter().filter(|e| matches!(e, SimEvent::OrderBlocked { .. })).count()
}

#[test]
fn an_order_into_a_wall_is_reported_at_once_even_from_rest_and_ends_after_two_minutes() {
    let (mut sim, id, _) = walled_in();
    let out = sim.step(&[mv(0, 1, &[id], p(300, 0), false)]);
    accepted(&out.events);
    let mut reports = blocked(&out.events);
    let mut told = fell_short(&out.events);
    for _ in 0..90 {
        let events = sim.step(&[]).events;
        reports += blocked(&events);
        told += fell_short(&events);
    }
    assert_eq!(reports, 1, "reported once, the first tick the craft cannot go");
    assert_eq!(told, 0, "the player hears nothing while the order stands");
    assert_eq!(sim.unit(id).unwrap().target, Some(p(300, 0)), "SIM-22 keeps the order while it holds");
    // Two minutes (30 Hz) after the order with no progress the watch ends it.
    for _ in 0..3700 {
        let events = sim.step(&[]).events;
        reports += blocked(&events);
        told += fell_short(&events);
    }
    assert_eq!(reports, 1, "no second report for the same order");
    assert_eq!(told, 1, "the player hears of its end");
    assert_eq!(sim.unit(id).unwrap().target, None, "the stuck order ended");
    // A new order starts afresh.
    sim.step(&[mv(0, 2, &[id], p(-300, 300), false)]);
    assert!(sim.unit(id).unwrap().target.is_some());
}

#[test]
fn a_restored_snapshot_times_a_stuck_order_out_on_the_same_tick() {
    let (mut sim, id, db) = walled_in();
    sim.step(&[mv(0, 1, &[id], p(300, 0), false)]);
    for _ in 0..1000 {
        sim.step(&[]);
    }
    let mut loaded = Sim::from_snapshot(&sim.snapshot(), Some(db)).unwrap();
    for tick in 0..2700 {
        let a = sim.step(&[]);
        let b = loaded.step(&[]);
        assert_eq!(sim.unit(id).unwrap().target, loaded.unit(id).unwrap().target, "tick {tick}");
        assert_eq!(a.events, b.events, "tick {tick}");
    }
    assert_eq!(sim.unit(id).unwrap().target, None);
}

/// Turned by `turn` quarters, and mirrored first: eight positions of one scene.
fn place(turn: u32, mirrored: bool, (x, z): (i32, i32)) -> Vec3 {
    let (mut x, mut z) = (if mirrored { -x } else { x }, z);
    for _ in 0..turn {
        (x, z) = (-z, x);
    }
    p(x, z)
}

/// What the stations of [`curved_gap`] block.
#[derive(Clone, Copy, Debug)]
enum Round {
    Circles,
    /// Shield outlines, with a further small station beside the small one.
    Outlines,
}

/// A station of a scene: its class, its half axes and its place.
type Placed = (&'static str, (i32, i32), (i32, i32));

/// A large station, a small one beside it and a second large one across from them, on a map between two corners.
fn curved_gap(profile: Profile, round: Round, turn: u32, mirrored: bool, corners: [(i32, i32); 2]) -> (Sim, (Vec3, Vec3)) {
    curved_gap_for(profile, round, turn, mirrored, corners, 120)
}

/// [`curved_gap`] for ships that count a point within `close` as reached.
fn curved_gap_for(profile: Profile, round: Round, turn: u32, mirrored: bool, corners: [(i32, i32); 2], close: i32) -> (Sim, (Vec3, Vec3)) {
    let mut craft = UnitDef::new("craft", "craft");
    craft.hull = n(100);
    craft.radius = n(50);
    craft.movement = MoveStats::from_f32(100.0, 1.0, 1.0, 1.0, 1.0);
    craft.movement.too_close_to_turn = n(close);
    let mut builder = ContentDb::builder().profile(profile).unit(craft);
    let placed: &[Placed] = match round {
        Round::Circles => &[("base", (290, 290), (0, 0)), ("post", (50, 50), (285, 90)), ("second_base", (265, 265), (320, 400))],
        Round::Outlines => &[
            ("base", (220, 220), (0, 0)),
            ("post", (35, 40), (285, 90)),
            ("second_post", (50, 50), (285, -10)),
            ("second_base", (220, 180), (320, 400)),
        ],
    };
    let mut stations = Vec::new();
    for &(odf, (x, z), at) in placed {
        let mut station = UnitDef::new(odf, "starbase");
        station.hull = n(100);
        station.radius = n(x.max(z));
        if let Round::Outlines = round {
            let (x, z) = if turn.is_multiple_of(2) { (x, z) } else { (z, x) };
            station.shield_geometry = Some(ShieldGeometry { centre: p(0, 0), axes: Vec3 { x: n(x), y: n(60), z: n(z) } });
        }
        builder = builder.unit(station);
        stations.push((odf, 1, place(turn, mirrored, at)));
    }
    let mut setup = setup(Arc::new(builder.build().unwrap()), vec![], stations);
    let mut map = MapDef::clone(&setup.map);
    let [a, b] = corners.map(|c| place(turn, mirrored, c));
    let bounds = (
        Vec3 { x: a.x.min(b.x), y: Fixed::ZERO, z: a.z.min(b.z) },
        Vec3 { x: a.x.max(b.x), y: Fixed::ZERO, z: a.z.max(b.z) },
    );
    map.bounds = bounds;
    setup.map = Arc::new(map);
    (Sim::from_setup(&setup), bounds)
}

const WIDE: [(i32, i32); 2] = [(-3000, -3000), (3000, 3000)];

/// A ship that touches both sides of a gap so curved that no straight leg as long as its turn distance keeps clear
/// flies out of it at once instead of standing there.
#[test]
fn a_ship_in_a_curved_gap_between_stations_does_not_stand_still() {
    // Known limit: beside shield outlines two of the eight orientations still stand at first, on the way to both goals.
    for (round, may_stand) in [(Round::Circles, 0), (Round::Outlines, 4)] {
        let mut slow = 0;
        for turn in 0..4 {
            for mirrored in [false, true] {
                // Out along the large base, near and far, and past the gap from beside it.
                for (from, to, limit) in [((220, 128), (86, 250), 120), ((220, 128), (-1200, 300), 600), ((86, 250), (1200, -300), 900)] {
                    let (mut sim, _) = curved_gap(Profile::Fo4, round, turn, mirrored, WIDE);
                    let id = spawn(&mut sim, 0, place(turn, mirrored, from));
                    let goal = place(turn, mirrored, to);
                    let mut reports = blocked(&sim.step(&[mv(0, 1, &[id], goal, false)]).events);
                    let (mut ticks, mut turns, mut last) = (0, 0, None);
                    while sim.unit(id).unwrap().target.is_some() && ticks < 1800 {
                        let before = sim.unit(id).unwrap().pos;
                        reports += blocked(&sim.step(&[]).events);
                        ticks += 1;
                        let after = sim.unit(id).unwrap().pos;
                        let step = (after.x - before.x, after.z - before.z);
                        if step.0.abs() + step.1.abs() > Fixed::ONE {
                            turns += u32::from(last.is_some_and(|(x, z)| step.0 * x + step.1 * z < Fixed::ZERO));
                            last = Some(step);
                        }
                    }
                    let end = sim.unit(id).unwrap().pos;
                    let what = format!("{round:?}, turn {turn}, mirrored {mirrored}, {from:?} to {to:?}: at {end:?} after {ticks} ticks");
                    assert_eq!(reports, 0, "{what}");
                    // It keeps to one way round, not now one side and now the other.
                    assert_eq!(turns, 0, "{what}: turned back");
                    assert!((end.x - goal.x).abs() < n(130) && (end.z - goal.z).abs() < n(130), "{what}");
                    slow += u32::from(ticks > limit);
                    // One that stands is planned anew by the stuck watch after about 20 seconds.
                    assert!(ticks < limit + 660, "{what}");
                }
            }
        }
        assert!(slow <= may_stand, "{round:?}: {slow} stood");
    }
}

/// A ship touching one side of a gap it just fits, with the goal straight ahead, flies on instead of turning to a way round.
#[test]
fn a_ship_touching_one_side_of_a_straight_gap_flies_on() {
    let mut craft = UnitDef::new("craft", "craft");
    craft.hull = n(100);
    craft.radius = n(50);
    craft.movement = MoveStats::from_f32(100.0, 1.0, 1.0, 1.0, 1.0);
    let mut station = UnitDef::new("base", "starbase");
    station.hull = n(100);
    station.radius = n(260);
    let db = ContentDb::builder().profile(Profile::Fo4).unit(craft).unit(station).build().unwrap();
    // Two units of room on each side of the ship: craft and stations block with 3/4 of their radius.
    let apart = 260 * 3 / 4 + 38 + 2;
    let mut setup = setup(Arc::new(db), vec![], vec![("base", 1, p(0, apart)), ("base", 1, p(0, -apart))]);
    let mut map = MapDef::clone(&setup.map);
    map.bounds = (p(-3000, -3000), p(3000, 3000));
    setup.map = Arc::new(map);
    for from in [(0, 2), (60, 1)] {
        let mut sim = Sim::from_setup(&setup);
        let id = spawn(&mut sim, 0, p(from.0, from.1));
        sim.step(&[mv(0, 1, &[id], p(900, 0), false)]);
        for tick in 0..900 {
            let at = sim.unit(id).unwrap().pos;
            assert!(at.z.abs() < n(10), "from {from:?}: at {at:?} at tick {tick}");
            sim.step(&[]);
        }
        let end = sim.unit(id).unwrap().pos;
        assert!((end.x - n(900)).abs() < n(130), "from {from:?}: at {end:?}");
    }
}

/// Most with a short arrival distance get out as well. A few still stand where they are (a known limit, in the todo file).
#[test]
fn most_ships_that_turn_close_leave_a_curved_gap() {
    let mut standing = Vec::new();
    for round in [Round::Circles, Round::Outlines] {
        for turn in 0..4 {
            for mirrored in [false, true] {
                for from in [(220, 128), (212, 133), (165, 180)] {
                    let (mut sim, _) = curved_gap_for(Profile::Fo4, round, turn, mirrored, WIDE, 40);
                    let id = spawn(&mut sim, 0, place(turn, mirrored, from));
                    let goal = place(turn, mirrored, (-1200, 300));
                    sim.step(&[mv(0, 1, &[id], goal, false)]);
                    let mut ticks = 0;
                    while sim.unit(id).unwrap().target.is_some() && ticks < 1800 {
                        sim.step(&[]);
                        ticks += 1;
                    }
                    let end = sim.unit(id).unwrap().pos;
                    if (end.x - goal.x).abs() >= n(130) || (end.z - goal.z).abs() >= n(130) {
                        standing.push((round, turn, mirrored, from));
                    }
                }
            }
        }
    }
    assert!(standing.len() <= 8, "{standing:?}");
}

/// Likewise under the flight models of the other games.
#[test]
fn a_ship_in_a_curved_gap_flies_out_in_every_game() {
    for profile in [Profile::Native, Profile::Sta1Classic, Profile::Sta2Classic] {
        for mirrored in [false, true] {
            for to in [(86, 250), (-1200, 300)] {
                let (mut sim, _) = curved_gap(profile, Round::Circles, 0, mirrored, WIDE);
                let id = spawn(&mut sim, 0, place(0, mirrored, (220, 128)));
                let goal = place(0, mirrored, to);
                sim.step(&[mv(0, 1, &[id], goal, false)]);
                let mut ticks = 0;
                while sim.unit(id).unwrap().target.is_some() && ticks < 1800 {
                    sim.step(&[]);
                    ticks += 1;
                }
                let end = sim.unit(id).unwrap().pos;
                assert!((end.x - goal.x).abs() < n(130) && (end.z - goal.z).abs() < n(130), "{profile:?}, mirrored {mirrored}, to {to:?}: at {end:?}");
            }
        }
    }
}

/// Nine ships ordered together from one side of the gap to the other all get there.
#[test]
fn nine_ships_pass_the_curved_gap() {
    for turn in 0..4 {
        for mirrored in [false, true] {
            for (from, to) in [((900, -500), (-700, 900)), ((-700, 900), (900, -500))] {
                let (mut sim, _) = curved_gap(Profile::Fo4, Round::Circles, turn, mirrored, WIDE);
                let ids: Vec<EntityId> = (0..9).map(|i| spawn(&mut sim, 0, place(turn, mirrored, (from.0 + i % 3 * 110, from.1 + i / 3 * 110)))).collect();
                let goal = place(turn, mirrored, to);
                sim.step(&[mv(0, 1, &ids, goal, false)]);
                for _ in 0..3600 {
                    sim.step(&[]);
                }
                let what = format!("turn {turn}, mirrored {mirrored}, {from:?} to {to:?}");
                for &id in &ids {
                    let u = sim.unit(id).unwrap();
                    assert!(u.target.is_none(), "{what}: {id:?} still flies at {:?}", u.pos);
                    assert!((u.pos.x - goal.x).abs() < n(600) && (u.pos.z - goal.z).abs() < n(600), "{what}: {id:?} at {:?}", u.pos);
                }
            }
        }
    }
}

/// The same gap right at the map's edge: whatever steering tries there, the ship stays on the map.
#[test]
fn a_ship_in_a_curved_gap_at_the_edge_never_leaves_the_map() {
    for turn in 0..4 {
        for mirrored in [false, true] {
            for edge in [260, 330, 420] {
                let (mut sim, (lo, hi)) = curved_gap(Profile::Fo4, Round::Circles, turn, mirrored, [(-600, -600), (700, edge)]);
                let id = spawn(&mut sim, 0, place(turn, mirrored, (220, 128)));
                sim.step(&[mv(0, 1, &[id], place(turn, mirrored, (-400, 150)), false)]);
                for tick in 0..1800 {
                    let at = sim.unit(id).unwrap().pos;
                    assert!(at.x >= lo.x && at.x <= hi.x && at.z >= lo.z && at.z <= hi.z, "turn {turn}, mirrored {mirrored}, edge {edge}: {at:?} at tick {tick}");
                    sim.step(&[]);
                }
            }
        }
    }
}
