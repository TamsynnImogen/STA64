use std::sync::Arc;

use sta_content::{
    ContentDb, MapDef, PathingRules, Region, RegionKind, RegionShape, Rules, UnitDef,
};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};

use crate::command::{Command, CommandKind, Order};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, WorldSource};

pub(super) fn v(x: i32, z: i32) -> Vec3 {
    Vec3 {
        x: Fixed::from_int(x),
        y: Fixed::ZERO,
        z: Fixed::from_int(z),
    }
}

#[test]
fn straightening_respects_blocked_corners_between_samples() {
    use super::grid::{Grid, Spec};
    use crate::spatial::Solid;

    let grid = Grid::build(Spec {
        origin: (0, 0),
        cell: 50,
        width: 4,
        height: 4,
        default_cost: 100,
        body: Fixed::ONE,
        solids: vec![Solid::Box {
            min: v(60, 10),
            max: v(90, 40),
        }
        .into()],
        hazards: Default::default(),
        area: None,
    });
    assert!(!grid.passable(grid.cell_of(v(75, 25))));

    // The cells at both ends and at every quarter-cell sample are open.
    // The line briefly crosses the blocked cell just below (50, 50).
    let from = v(25, 41);
    let to = v(125, 75);
    assert_eq!(grid.line_cost(from, to), None);
    assert_eq!(grid.line_cost(to, from), None);

    // The slightly higher line crosses the other face first and stays open.
    assert!(grid.line_cost(v(25, 43), to).is_some());
    assert!(grid.line_cost(to, v(25, 43)).is_some());

    // The diagonal at the exact vertex uses the same no-corner-cut rule as the field.
    assert_eq!(grid.line_cost(v(25, 25), v(75, 75)), None);
    assert_eq!(grid.line_cost(v(65, 85), v(135, 15)), None);
    assert_eq!(grid.line_cost(v(135, 15), v(65, 85)), None);
}

/// A craft on a blocked cell plans from the nearest free one it gets to, not from one behind the gap it is wedged in;
/// one on a free cell from its own, and one with no such cell from the nearest.
#[test]
fn a_wedged_craft_plans_from_its_own_side_of_the_gap() {
    use super::grid::{Grid, Spec};
    use crate::spatial::{Shape, Solid};

    let build = |solids: Vec<Shape>| {
        Grid::build(Spec { origin: (0, 0), cell: 50, width: 12, height: 12, default_cost: 100, body: Fixed::from_int(40), solids, hazards: Default::default(), area: None })
    };
    let wall = |x0, z0, x1, z1| Solid::Box { min: v(x0, z0), max: v(x1, z1) }.into();
    // Two thin walls end to end, with a gap narrower than the craft between them; it touches both, and behind it a
    // block leaves only cells farther off than the first ones beyond the gap.
    let grid = build(vec![wall(0, 290, 270, 300), wall(330, 290, 600, 300), wall(150, 130, 450, 182)]);
    let craft = v(300, 250);
    assert!(!grid.passable(grid.cell_of(craft)));
    assert!(grid.passable(grid.cell_of(v(325, 375))));
    let from = grid.centre(grid.entry(&grid.spec, craft).unwrap(), Fixed::ZERO);
    assert_eq!(from, v(475, 225));

    let free = v(75, 75);
    assert!(grid.passable(grid.cell_of(free)));
    assert_eq!(grid.entry(&grid.spec, free), Some(grid.cell_of(free)));

    // Shut in by walls on every side: the nearest cell, as good as any.
    let shut = build(vec![wall(240, 240, 360, 250), wall(240, 350, 360, 360), wall(240, 240, 250, 360), wall(350, 240, 360, 360)]);
    assert!(shut.entry(&shut.spec, v(300, 300)).is_some());
}

/// A cached grid stands for one whose solids crept without changing a cell; where a craft beside them enters it still
/// follows where the solids are now, as on a new grid. Else a loaded match would plan another way.
#[test]
fn a_craft_enters_a_kept_grid_as_a_new_one() {
    use super::grid::{Grid, Spec};
    use crate::spatial::Solid;

    let spec = |creep: i32| {
        let wall = |x0, z0, x1, z1| Solid::Box { min: v(x0 + creep, z0 + creep), max: v(x1 + creep, z1 + creep) }.into();
        let solids = vec![wall(0, 290, 270, 300), wall(330, 290, 600, 300), wall(150, 130, 450, 182)];
        Spec { origin: (0, 0), cell: 50, width: 12, height: 12, default_cost: 100, body: Fixed::from_int(40), solids, hazards: Default::default(), area: None }
    };
    let kept = Grid::build(spec(0));
    let (mut same, mut moved) = (0, 0);
    for creep in [-3, -2, -1, 1, 2, 3] {
        let now = spec(creep);
        if !kept.matches_moved_solids(&now) {
            continue;
        }
        same += 1;
        let new = Grid::build(now.clone());
        for x in 100..500 {
            for z in 180..300 {
                let craft = v(x, z);
                assert_eq!(kept.entry(&now, craft), new.entry(&now, craft), "creep {creep}, craft at {x},{z}");
                assert_eq!(kept.open_entry(&now, craft), new.open_entry(&now, craft), "creep {creep}, craft at {x},{z}");
                moved += usize::from(kept.entry(&kept.spec, craft) != new.entry(&now, craft));
            }
        }
    }
    assert!(same > 0 && moved > 0, "{same} grids kept, {moved} starts differ by where the solids were");
}

/// A `nebula_obj` definition from ODF text, as the content loader makes one.
pub(super) fn nebula(odf: &str, text: &str) -> UnitDef {
    let text = format!("classLabel = \"nebula_obj\"\nunitName = \"{odf}\"\n{text}");
    let stems = [odf.to_owned()];
    let (db, _) = sta_content::odf::load_with(
        Default::default(),
        &Default::default(),
        &stems,
        &mut |_, version| (version == 0).then(|| text.clone()),
    )
    .unwrap();
    let u = db
        .units()
        .next()
        .expect("a nebula_obj with unitName is a unit def")
        .clone();
    assert!(u.nebula_pathing.is_some());
    u
}

/// Fake content with bodies (cruiser 75, moon 300, as SIM-21's tests) and
/// nebulae: `fx_toxic` (a declared cost, and damage: a danger, kept out of), `fx_tachyon`
/// (100, open space), `fx_generated` (10000 but `addToPathPlanner = 0`).
fn content(pathing: Option<PathingRules>) -> Arc<ContentDb> {
    content_as(sta_content::fake::db().profile(), pathing, Vec::new())
}

pub(super) fn content_as(profile: sta_content::Profile, pathing: Option<PathingRules>, extra: Vec<UnitDef>) -> Arc<ContentDb> {
    let fake = sta_content::fake::db();
    let mut b = ContentDb::builder()
        .profile(profile)
        .features(fake.features().clone());
    for w in fake.weapons() {
        b = b.weapon(w.clone());
    }
    for u in fake.units() {
        let mut u = u.clone();
        u.radius = Fixed::from_int(match u.odf.as_str() {
            "fx_cruiser" => 100,
            "fx_moon" => 400,
            _ => 0,
        });
        b = b.unit(u);
    }
    b = b
        .unit(nebula(
            "fx_toxic",
            "effectRadius = 400\npathing_cost = 700\ndamageValue = 5\n",
        ))
        .unit(nebula(
            "fx_tachyon",
            "effectRadius = 400\npathing_cost = 100\n",
        ))
        .unit(nebula(
            "fx_generated",
            "effectRadius = 400\npathing_cost = 10000\naddToPathPlanner = 0\n",
        ));
    for u in extra {
        b = b.unit(u);
    }
    let db = b.build().unwrap();
    Arc::new(match pathing {
        Some(p) => db.with_rules(Rules::default().with_pathing(p)),
        None => db,
    })
}

pub(super) fn sim_with(regions: Vec<Region>, db: Arc<ContentDb>) -> Sim {
    let mut map = MapDef::empty();
    map.regions = regions;
    let seat = |id| PlayerSetup {
        id: PlayerId(id),
        team: TeamId(id),
        race: "fx".into(),
        control: Control::Idle,
    };
    Sim::from_setup(&GameSetup {
        seed: 3,
        map: Arc::new(map),
        content: db,
        players: vec![seat(1), seat(2)],
        options: GameOptions::default(),
    })
}

#[test]
fn armada_one_black_hole_path_cost_controls_the_planner_layer() {
    let mut well = UnitDef::new("well", "blackhole_obj");
    well.black_hole = Some(sta_content::def::BlackHoleDef {
        radius: Fixed::from_int(500), event_radius: Fixed::from_int(200), force: Fixed::ONE,
    });
    for (value, expected) in [("IMPASSABLE_TERRAIN", None), ("450.0", Some(450))] {
        let (rules, warnings) = Rules::from_header(&format!("float BLACKHOLE_PATHING_COST = {value};"));
        assert!(warnings.is_empty());
        let db = ContentDb::builder().profile(sta_content::Profile::Sta1Classic)
            .unit(well.clone()).build().unwrap().with_rules(rules);
        let key = db.key("well").unwrap();
        let mut sim = sim_with(Vec::new(), Arc::new(db));
        sim.spawn_def(key, PlayerId::BENCH, Vec3::ZERO, (Fixed::ZERO, Fixed::ONE)).unwrap();
        let (solids, hazards) = sim.planner_obstacles(&sim.pathing_rules(), true);
        assert_eq!(hazards.first().map(|h| h.cost), expected);
        assert_eq!(solids.len(), usize::from(expected.is_none()));

        let keep_out = sim.formation_keep_out().unwrap();
        let hull = Fixed::from_int(25);
        assert_eq!(keep_out.clear_black_holes(v(240, 0), v(450, 0), hull), v(326, 0));
        assert_eq!(keep_out.clear_black_holes(v(240, 0), v(250, 0), hull), v(240, 0));
        assert_eq!(keep_out.clear_black_holes(v(450, 0), v(450, 0), hull), v(450, 0));
    }
}

#[test]
fn armada_one_asteroids_route_around_stationary_footprints_and_not_the_belt_track() {
    use super::{grid::BLOCKED, inside};
    use sta_content::{AsteroidBelt, BeltPath, MoveStats, Profile};

    let (rules, warnings) = Rules::from_header("float ASTEROID_BELT_PATHING_COST = 1800.9;\nfloat ASTEROID_BELT_PATHING_DISTANCE = 150;\nfloat FORMATION_SPACING = 125;\n");
    assert!(warnings.is_empty(), "{warnings:?}");
    let mut craft = UnitDef::new("patrol", "scout");
    craft.movement = MoveStats::from_f32(30.0, 1.0, 1.0, 1.0, 1.0);
    let db = Arc::new(ContentDb::builder().profile(Profile::Sta1Classic).unit(craft).build().unwrap().with_rules(rules));
    let field = |at: Vec3| Region {
        kind: RegionKind::AsteroidField,
        odf: "field".to_owned(),
        shape: RegionShape::Sphere { centre: at, radius: Fixed::from_int(500) },
    };
    let mut sim = sim_with(vec![field(v(2000, 0)), field(v(1600, -400))], db.clone());
    sim.belts = crate::belts::Belts::of_map(
        &[BeltPath::new(vec![v(0, -400), v(0, 400)], Fixed::ONE)],
        &[AsteroidBelt { region: 1, path: 0, offset: v(1600, 0), t: Fixed::ZERO }],
        &sim.regions,
    );

    let rules = sim.pathing_rules();
    let plan = sim.nebula_plan(&rules);
    let covers = |p, cost| plan.hazards.iter().any(|h| h.cost == cost && inside(p, &h.shape));
    assert!(covers(v(2075, 75), BLOCKED), "the inner footprint is a square");
    assert!(!covers(v(2076, 0), BLOCKED));
    assert!(covers(v(2200, 200), 3 * rules.default_cost as u32), "the shoulder adds formation spacing");
    assert!(!covers(v(2201, 0), 3 * rules.default_cost as u32));
    // ADR 0011 G15: the belt's track is not costed; steering judges its moving fields.
    assert!(!plan.hazards.iter().any(|h| h.cost == 1800), "the belt's track is left out of planning");

    let craft = sim.spawn_def(db.key("patrol").unwrap(), PlayerId(1), v(-800, 0), (Fixed::ONE, Fixed::ZERO)).unwrap();
    let to = v(800, 0);
    let route = sim.capture_leader_route(craft, to, Fixed::ZERO, Fixed::ZERO, false, Default::default());
    assert_eq!(route, vec![to], "straight across the belt's track");
    sim.belts.step(&mut sim.regions);
    sim.belts.step(&mut sim.regions);
    assert!(Arc::ptr_eq(&plan, &sim.nebula_plan(&rules)), "moving the field leaves the planned lane in place");

    let older = sta_content::ContentDigest::from_entries(db.digest().entries().iter()
        .filter(|e| !e.key.starts_with("RTS_CFG.h:ASTEROID_BELT_PATHING_"))
        .cloned().collect());
    let legacy = db.with_legacy_a1_movement(older.hash64()).unwrap();
    assert!(db.matches_pre_a1_movement_hash(legacy.hash()));
    sim.content = Some(Arc::new(legacy));
    assert!(sim.nebula_plan(&rules).hazards.is_empty(), "an older replay uses the original planner");
    let snapshot = crate::snapshot::chain::legacy(&sim.snapshot(), crate::snapshot::chain::A1_EXPLORATION, 110);
    assert!(Sim::from_snapshot(&snapshot, Some(db)).is_ok(), "a saved game can resume with the updated planner");
}

#[test]
fn armada_one_belt_track_declared_impassable_is_a_wall() {
    use super::{grid::BLOCKED, inside};
    use sta_content::{AsteroidBelt, BeltPath, MoveStats, Profile};

    let (rules, warnings) = Rules::from_header("float ASTEROID_BELT_PATHING_COST = -1;\nfloat ASTEROID_BELT_PATHING_DISTANCE = 150;\n");
    assert!(warnings.is_empty(), "{warnings:?}");
    let mut craft = UnitDef::new("patrol", "scout");
    craft.movement = MoveStats::from_f32(30.0, 1.0, 1.0, 1.0, 1.0);
    let db = Arc::new(ContentDb::builder().profile(Profile::Sta1Classic).unit(craft).build().unwrap().with_rules(rules));
    let field = Region {
        kind: RegionKind::AsteroidField,
        odf: "field".to_owned(),
        shape: RegionShape::Sphere { centre: v(1600, 0), radius: Fixed::from_int(500) },
    };
    let mut sim = sim_with(vec![field], db.clone());
    sim.belts = crate::belts::Belts::of_map(
        &[BeltPath::new(vec![v(0, -400), v(0, 400)], Fixed::ONE)],
        &[AsteroidBelt { region: 0, path: 0, offset: v(1600, 0), t: Fixed::ZERO }],
        &sim.regions,
    );

    let rules = sim.pathing_rules();
    let plan = sim.nebula_plan(&rules);
    assert!(plan.hazards.iter().any(|h| h.cost == BLOCKED && inside(v(0, 300), &h.shape)), "the declared wall blocks the track");

    let craft = sim.spawn_def(db.key("patrol").unwrap(), PlayerId(1), v(-800, 0), (Fixed::ONE, Fixed::ZERO)).unwrap();
    let to = v(800, 0);
    let route = sim.capture_leader_route(craft, to, Fixed::ZERO, Fixed::ZERO, false, Default::default());
    assert_eq!(route.last(), Some(&to));
    assert!(route.iter().any(|p| p.z.abs() > Fixed::from_int(400)), "round the wall: {route:?}");
}

fn sim(regions: Vec<Region>) -> Sim {
    sim_with(regions, content(None))
}

pub(super) fn put(sim: &mut Sim, odf: &str, at: Vec3) -> EntityId {
    let key = sim.content().unwrap().key(odf).unwrap();
    sim.spawn_def(key, PlayerId(1), at, (Fixed::ZERO, Fixed::ONE))
        .unwrap()
}

pub(super) fn go(sim: &mut Sim, id: EntityId, to: Vec3) {
    sim.step(&[Command {
        player: PlayerId(1),
        seq: 0,
        kind: CommandKind::Order(Order::Move {
            units: vec![id],
            to,
            queue: false,
            mode: None,
        }),
    }]);
}

pub(super) fn gap(a: Vec3, b: Vec3) -> f64 {
    let (dx, dz) = (a.x - b.x, a.z - b.z);
    (dx * dx + dz * dz).sqrt().to_f32() as f64
}

pub(super) fn sphere(kind: RegionKind, odf: &str, x: i32, z: i32, r: i32) -> Region {
    Region {
        kind,
        odf: odf.into(),
        shape: RegionShape::Sphere {
            centre: v(x, z),
            radius: Fixed::from_int(r),
        },
    }
}

/// Fly a cruiser from the origin to (0, 3000) for `ticks`; the closest it
/// came to `centre`, and the sim.
fn cross(
    regions: Vec<Region>,
    db: Arc<ContentDb>,
    centre: Vec3,
    ticks: u32,
) -> (f64, Sim, EntityId) {
    let mut sim = sim_with(regions, db);
    let ship = put(&mut sim, "fx_cruiser", v(0, 0));
    go(&mut sim, ship, v(0, 3000));
    let mut closest = f64::MAX;
    for _ in 0..ticks {
        sim.step(&[]);
        closest = closest.min(gap(sim.unit(ship).unwrap().pos, centre));
    }
    (closest, sim, ship)
}

#[test]
fn a_ship_routes_round_a_hazard_nebula_and_arrives() {
    let (closest, sim, ship) = cross(
        vec![sphere(RegionKind::Nebula, "fx_toxic", 0, 1500, 400)],
        content(None),
        v(0, 1500),
        3000,
    );
    assert!(
        closest > 400.0,
        "entered the nebula: {closest} from its centre"
    );
    assert!(
        gap(sim.unit(ship).unwrap().pos, v(0, 3000)) < 1.0,
        "ended at {:?}",
        sim.unit(ship).unwrap().pos
    );
}

#[test]
fn an_unknown_nebula_costs_the_rules_default() {
    // `fx_nebula` is not in the content: `NEBULAE_PATHING_COST` (300) applies.
    let (closest, _, _) = cross(
        vec![sphere(RegionKind::Nebula, "fx_nebula", 0, 1500, 400)],
        content(None),
        v(0, 1500),
        3000,
    );
    assert!(closest > 400.0, "{closest}");
}

/// A nebula ODF without `pathing_cost`, lasting damage or a slowdown costs open space in every
/// profile (ADR 0011 G15). The Armada II family's engines never read `NEBULAE_PATHING_COST` for it
/// (read from the executable, static); before G15 Native kept that header default.
#[test]
fn a_nebula_without_a_pathing_cost_damage_or_slowdown_is_open_space() {
    use sta_content::Profile;
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4, Profile::Native] {
        let (closest, _, _) = cross(vec![sphere(RegionKind::Nebula, "fx_plain", 0, 1500, 400)], content_as(profile, None, vec![nebula("fx_plain", "effectRadius = 400\n")]), v(0, 1500), 3000);
        assert!(closest < 1.0, "{profile:?}: {closest}");
    }
}

#[test]
fn open_space_nebulae_and_unplanned_ones_are_flown_through() {
    for odf in ["fx_tachyon", "fx_generated"] {
        let (closest, _, _) = cross(
            vec![sphere(RegionKind::Nebula, odf, 0, 1500, 400)],
            content(None),
            v(0, 1500),
            3000,
        );
        assert!(closest < 1.0, "{odf}: {closest}");
    }
}

#[test]
fn the_rules_switch_planning_off_and_set_the_costs() {
    let off = PathingRules {
        enabled: false,
        ..Default::default()
    };
    let (closest, _, _) = cross(
        vec![sphere(RegionKind::Nebula, "fx_toxic", 0, 1500, 400)],
        content(Some(off)),
        v(0, 1500),
        3000,
    );
    assert!(closest < 1.0, "{closest}");
    // A default nebula cost of open space: an unknown nebula is no hazard.
    let open = PathingRules {
        nebula_cost: 100,
        ..Default::default()
    };
    let (closest, _, _) = cross(
        vec![sphere(RegionKind::Nebula, "fx_nebula", 0, 1500, 400)],
        content(Some(open)),
        v(0, 1500),
        3000,
    );
    assert!(closest < 1.0, "{closest}");
}

#[test]
fn a_ship_goes_through_the_gap_in_a_barrier() {
    // A wall of blocking fields across z = 1500 from x = -4000 to 4000,
    // with one gap of 800 units centred on x = 1800.
    let mut wall = Vec::new();
    for x in (-4000..=1200)
        .step_by(400)
        .chain((2400..=4000).step_by(400))
    {
        wall.push(sphere(
            RegionKind::AsteroidField,
            "fx_asteroids",
            x,
            1500,
            200,
        ));
    }
    let mut sim = sim(wall.clone());
    let ship = put(&mut sim, "fx_cruiser", v(0, 0));
    go(&mut sim, ship, v(0, 3000));
    let mut worst = f64::MAX;
    for _ in 0..4000 {
        sim.step(&[]);
        let p = sim.unit(ship).unwrap().pos;
        for r in &wall {
            if let RegionShape::Sphere { centre, .. } = r.shape {
                worst = worst.min(gap(p, centre));
            }
        }
    }
    let end = sim.unit(ship).unwrap().pos;
    assert!(gap(end, v(0, 3000)) < 1.0, "ended at {:?}", end.to_f32());
    assert!(worst >= 200.0 + 75.0 - 1.0, "touched a field: {worst}");
}

/// 900 * (sin, cos) of k * 30 degrees, rounded: a ring of field centres.
const RING: [(i32, i32); 12] = [
    (0, 900),
    (450, 779),
    (779, 450),
    (900, 0),
    (779, -450),
    (450, -779),
    (0, -900),
    (-450, -779),
    (-779, -450),
    (-900, 0),
    (-779, 450),
    (-450, 779),
];

#[test]
fn an_enclosed_goal_stops_at_the_nearest_reachable_point() {
    // Twelve fields of 300 on a ring of 900 round (0, 3000): no way in.
    let ring: Vec<Region> = RING
        .iter()
        .map(|&(x, z)| sphere(RegionKind::AsteroidField, "fx_asteroids", x, 3000 + z, 300))
        .collect();
    let mut sim = sim(ring);
    let ship = put(&mut sim, "fx_cruiser", v(0, 0));
    go(&mut sim, ship, v(0, 3000));
    let mut blocked = 0;
    for _ in 0..3000 {
        blocked += sim.step(&[]).events.iter().filter(|e| matches!(e, crate::SimEvent::OrderFellShort { .. })).count();
    }
    assert_eq!(blocked, 1, "the ship says once that it cannot get there");
    let u = sim.unit(ship).unwrap();
    assert_eq!(u.target, None, "order still open at {:?}", u.pos.to_f32());
    assert_eq!(u.speed, Fixed::ZERO);
    let d = gap(u.pos, v(0, 3000));
    // Outside the ring, perhaps in a notch between two fields, touching
    // none (each 300 + body 75), on the near side.
    assert!(
        (1100.0..1700.0).contains(&d),
        "stopped {d} from the goal at {:?}",
        u.pos.to_f32()
    );
    for &(x, z) in &RING {
        assert!(
            gap(u.pos, v(x, 3000 + z)) >= 375.0 - 1.0,
            "touching the field at {x}, {z}"
        );
    }
    assert!(u.pos.z < Fixed::from_int(3000));
}

/// A goal inside one field of a closed ring, on its inner side: the edge the craft is sent to lies within
/// the ring, and no way leads there. The planner takes it to the nearest place outside, where the order
/// ends. Left to steering, which looks at one field at a time, it flew to and fro before the ring until
/// the stuck-order watch ended the order.
#[test]
fn a_goal_inside_a_field_of_a_closed_ring_ends_at_the_nearest_reachable_point() {
    let ring = || RING.iter().map(|&(x, z)| sphere(RegionKind::AsteroidField, "fx_asteroids", x, 3000 + z, 300)).collect::<Vec<Region>>();
    let goal = v(0, 2250);
    for (name, db) in [("native", content(None)), ("smooth", smooth_content(120))] {
        for start in [v(0, 0), v(300, 0), v(-1200, 400), v(1600, 2600), v(-1500, 1500)] {
            let mut sim = sim_with(ring(), db.clone());
            let ship = put(&mut sim, "fx_cruiser", start);
            go(&mut sim, ship, goal);
            let (mut blocked, mut ticks) = (0, 0);
            while sim.unit(ship).unwrap().target.is_some() && ticks < 6000 {
                blocked += sim.step(&[]).events.iter().filter(|e| matches!(e, crate::SimEvent::OrderBlocked { .. })).count();
                ticks += 1;
            }
            let end = sim.unit(ship).unwrap();
            assert!(end.target.is_none() && blocked == 0, "{name} from {:?}: at {:?} after {ticks} ticks, ended as blocked {blocked}", start.to_f32(), end.pos.to_f32());
        }
    }
}

/// A move into the middle of a field ends beside it and says so once; one just inside its edge ends as quietly as
/// any other.
#[test]
fn a_move_that_ends_well_short_of_its_goal_says_so() {
    for (goal, told) in [(v(0, 3000), 1), (v(0, 2750), 0)] {
        let mut sim = sim_with(vec![sphere(RegionKind::AsteroidField, "fx_asteroids", 0, 3000, 300)], content(None));
        let ship = put(&mut sim, "fx_cruiser", v(0, 0));
        go(&mut sim, ship, goal);
        let mut blocked = 0;
        for _ in 0..4000 {
            blocked += sim.step(&[]).events.iter().filter(|e| matches!(e, crate::SimEvent::OrderFellShort { .. })).count();
        }
        let end = sim.unit(ship).unwrap();
        assert!(end.target.is_none(), "still under way at {:?}", end.pos.to_f32());
        assert_eq!(blocked, told, "goal {:?}, ended at {:?}", goal.to_f32(), end.pos.to_f32());
    }
}

/// A leg that ends beside a field is not the end of the order: the ship flies on, and the player hears nothing.
#[test]
fn a_leg_that_ends_short_of_its_way_point_is_no_news_while_more_follow() {
    let mut sim = sim_with(vec![sphere(RegionKind::AsteroidField, "fx_asteroids", 0, 3000, 300)], content(None));
    let ship = put(&mut sim, "fx_cruiser", v(0, 0));
    go(&mut sim, ship, v(0, 3000));
    let last = v(3000, 3000);
    let mut events = sim.step(&[Command { player: PlayerId(1), seq: 1, kind: CommandKind::Order(Order::Move { units: vec![ship], to: last, queue: true, mode: None }) }]).events;
    for _ in 0..8000 {
        events.extend(sim.step(&[]).events);
    }
    let end = sim.unit(ship).unwrap();
    assert!(end.target.is_none() && gap(end.pos, last) < 100.0, "ended at {:?}", end.pos.to_f32());
    assert_eq!(events.iter().filter(|e| matches!(e, crate::SimEvent::OrderFellShort { .. })).count(), 0);
}

/// Only a goal that stays put is planned out of the field it lies in: the followers' places of a group
/// that stops before a closed ring pass through its fields, a new one every tick, and are left to steering.
#[test]
fn places_that_move_through_a_field_are_not_searched_for() {
    let ring = RING.iter().map(|&(x, z)| sphere(RegionKind::AsteroidField, "fx_asteroids", x, 3000 + z, 300)).collect();
    let mut sim = sim_with(ring, smooth_content(120));
    let ids: Vec<EntityId> = (0..9).map(|i| put(&mut sim, "fx_cruiser", v((i % 3) * 350 - 350, (i / 3) * -350))).collect();
    sim.step(&[Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(Order::Move { units: ids.clone(), to: v(0, 3000), queue: false, mode: None }) }]);
    for _ in 0..3000 {
        sim.step(&[]);
    }
    assert!(ids.iter().all(|&id| sim.unit(id).unwrap().target.is_none()), "an order is still open");
    // Each place out of reach that was planned to is kept here, after a pass over the whole grid.
    assert!(sim.nav.nearest.len() <= 4 * ids.len(), "{} places planned to", sim.nav.nearest.len());
}

/// The same for a point set anew after each tick, as a miner's or a colony ship's circle sets it: it is
/// planned to only once it stays.
#[test]
fn a_point_set_anew_after_every_tick_is_not_searched_for() {
    let ring = RING.iter().map(|&(x, z)| sphere(RegionKind::AsteroidField, "fx_asteroids", x, 3000 + z, 300)).collect();
    let mut sim = sim_with(ring, smooth_content(120));
    let ship = put(&mut sim, "fx_cruiser", v(0, 0));
    for tick in 0..100 {
        // Straight behind the one field it lies in: no other is in the way.
        sim.units.get_mut(ship).unwrap().target = Some(v(tick % 10 - 5, 2250));
        sim.step(&[]);
    }
    assert_eq!(sim.nav.nearest.len(), 0, "places planned to while the point moved");
    sim.step(&[]);
    sim.step(&[]);
    assert_eq!(sim.nav.nearest.len(), 1, "places planned to once it stayed");
}

/// A ring of fields round the goal with one entrance the ship fits through with little to spare:
/// it is found wherever it lies against the planner's cells. (Where no cell centre lay in it, the
/// goal counted as walled in and the ship stopped outside.)
#[test]
fn a_narrow_entrance_is_found_wherever_it_lies_against_the_cells() {
    for x in (0..50).step_by(10) {
        // The ring of [`RING`] without its near field; the two beside the entrance are wider, so
        // that 186 units stay between them for a body of 75 a side and the planner's room.
        let ring = RING
            .iter()
            .filter(|&&at| at != (0, -900))
            .map(|&(dx, dz)| sphere(RegionKind::AsteroidField, "fx_asteroids", x + dx, 3000 + dz, if (dx.abs(), dz) == (450, -779) { 357 } else { 300 }))
            .collect();
        let mut sim = sim(ring);
        let ship = put(&mut sim, "fx_cruiser", v(x + 900, 0));
        go(&mut sim, ship, v(x, 3000));
        for _ in 0..4000 {
            sim.step(&[]);
        }
        let end = sim.unit(ship).unwrap().pos;
        assert!(gap(end, v(x, 3000)) < 5.0, "entrance at x = {x}: ended at {:?}", end.to_f32());
    }
}

/// The ring with one narrow entrance that [`a_narrow_entrance_is_found_wherever_it_lies_against_the_cells`]
/// uses, at x = 30, which no cell centre lies in.
fn ring_with_a_narrow_entrance() -> Vec<Region> {
    RING.iter()
        .filter(|&&at| at != (0, -900))
        .map(|&(dx, dz)| sphere(RegionKind::AsteroidField, "fx_asteroids", 30 + dx, 3000 + dz, if (dx.abs(), dz) == (450, -779) { 357 } else { 300 }))
        .collect()
}

/// More craft than the looks of a tick, each of a size of its own and so on a grid of its own, all
/// get their turn and fly in. The turns are saved: a sim loaded anew every tick does the same.
#[test]
fn craft_of_many_sizes_take_turns_to_look_and_all_get_in() {
    let fake = sta_content::fake::db();
    let sizes: Vec<UnitDef> = (0..8)
        .map(|i| {
            let mut u = fake.units().find(|u| u.odf == "fx_cruiser").unwrap().clone();
            u.odf = format!("fx_size{i}");
            u.radius = Fixed::from_int(100 - 2 * i);
            u
        })
        .collect();
    let db = content_as(fake.profile(), None, sizes);
    let mut warm = sim_with(ring_with_a_narrow_entrance(), db.clone());
    let ships: Vec<EntityId> = (0..8).map(|i| put(&mut warm, &format!("fx_size{i}"), v(i * 300 - 1050, -300))).collect();
    let orders: Vec<Command> = ships
        .iter()
        .enumerate()
        .map(|(i, &id)| Command {
            player: PlayerId(1),
            seq: i as u32,
            kind: CommandKind::Order(Order::Move { units: vec![id], to: v(30 + (i as i32 % 3 - 1) * 220, 3000 + (i as i32 / 3 - 1) * 220), queue: false, mode: None }),
        })
        .collect();
    warm.step(&orders);
    let mut cold = Sim::from_snapshot(&warm.snapshot(), Some(db.clone())).unwrap();
    let mut waited = false;
    for tick in 0..6000 {
        let before = warm.nav.looks;
        warm.step(&[]);
        let looked_at = warm.nav.looked_at.len();
        assert!(looked_at <= super::LOOKS, "{looked_at} grids looked at in one tick");
        waited |= warm.nav.looks - before < ships.len() as u64 && looked_at == super::LOOKS;
        if tick < 600 {
            cold = Sim::from_snapshot(&cold.snapshot(), Some(db.clone())).unwrap();
            cold.step(&[]);
            assert_eq!(warm.digest(), cold.digest(), "tick {tick}");
            assert_eq!(warm.watchdog.to_rec(), cold.watchdog.to_rec(), "tick {tick}");
        }
    }
    assert!(waited, "the scene should have more craft than turns");
    for &id in &ships {
        let end = warm.unit(id).unwrap().pos;
        assert!(gap(end, v(30, 3000)) < 600.0, "{id:?} ended at {:?}", end.to_f32());
    }
}

/// A solid that shuts the entrance for a tick does not end the order of a craft on its way in,
/// wherever it is just then.
#[test]
fn an_entrance_shut_for_a_moment_ends_no_order() {
    let mut sim = sim(ring_with_a_narrow_entrance());
    let db = sim.content.clone();
    let ship = put(&mut sim, "fx_cruiser", v(30, 1000));
    let moon = put(&mut sim, "fx_moon", v(6000, 6000));
    go(&mut sim, ship, v(30, 3000));
    let mut tried = 0;
    while sim.unit(ship).unwrap().pos.z < Fixed::from_int(2100) {
        sim.step(&[]);
        assert!(sim.tick < 2000, "the ship should fly in");
        let mut shut = Sim::from_snapshot(&sim.snapshot(), db.clone()).unwrap();
        shut.units.get_mut(moon).unwrap().pos = v(30, 2221);
        shut.step(&[]);
        shut.units.get_mut(moon).unwrap().pos = v(6000, 6000);
        shut.step(&[]);
        tried += 1;
        assert!(shut.unit(ship).unwrap().target.is_some(), "the order ended with the ship at {:?}", sim.unit(ship).unwrap().pos.to_f32());
    }
    assert!(tried > 20, "{tried}");
}

/// A craft on its way to a goal with no way in looks for a narrow one every five seconds, not
/// every tick, also when the goal moves a little each tick (an approach to a moving target).
#[test]
fn a_goal_with_no_way_in_is_looked_at_again_only_after_a_while() {
    for moving in [false, true] {
        let ring = RING.iter().map(|&(x, z)| sphere(RegionKind::AsteroidField, "fx_asteroids", x, 9000 + z, 300)).collect();
        let mut sim = sim(ring);
        let ship = put(&mut sim, "fx_cruiser", v(0, 0));
        go(&mut sim, ship, v(0, 9000));
        let ticks = 3 * crate::watchdog::LOOK_AGAIN;
        let before = sim.nav.looks;
        for i in 0..ticks {
            if moving {
                sim.units.get_mut(ship).unwrap().target = Some(v((i % 40) as i32, 9000));
            }
            sim.step(&[]);
        }
        assert!(sim.unit(ship).unwrap().target.is_some(), "still on its way");
        let looks = sim.nav.looks - before;
        assert!((2..=5).contains(&looks), "{looks} looks in {ticks} ticks (moving goal: {moving})");
    }
}

#[test]
fn a_leg_with_nothing_on_it_is_untouched() {
    // A nebula and a planet well off the course change nothing: the same
    // motion, tick by tick, as with planning switched off (the digests
    // differ only by the rules in the content hash).
    let run = |pathing: Option<PathingRules>| {
        let mut out = Vec::new();
        let mut sim = sim_with(
            vec![sphere(RegionKind::Nebula, "fx_toxic", 3000, 1500, 400)],
            content(pathing),
        );
        put(&mut sim, "fx_moon", v(-3000, 1500));
        let ship = put(&mut sim, "fx_cruiser", v(0, 0));
        go(&mut sim, ship, v(0, 3000));
        for _ in 0..1200 {
            sim.step(&[]);
            let u = sim.unit(ship).unwrap();
            out.push((u.pos, u.heading, u.speed, u.omega, u.target));
        }
        out
    };
    let off = PathingRules {
        enabled: false,
        ..Default::default()
    };
    assert_eq!(run(None), run(Some(off)));
}

#[test]
fn a_snapshot_mid_route_continues_on_the_same_route() {
    let db = content(None);
    let mut a = sim_with(
        vec![sphere(RegionKind::Nebula, "fx_toxic", 0, 1500, 400)],
        db.clone(),
    );
    let ship = put(&mut a, "fx_cruiser", v(0, 0));
    go(&mut a, ship, v(0, 3000));
    for _ in 0..300 {
        a.step(&[]);
    }
    let mut b = Sim::from_snapshot(&a.snapshot(), Some(db)).unwrap();
    for _ in 0..900 {
        a.step(&[]);
        b.step(&[]);
        assert_eq!(a.digest(), b.digest());
    }
}

/// The route round a nebula pins the planner's arithmetic on every CI target.
#[test]
fn the_route_digest_is_pinned() {
    let (_, sim, _) = cross(
        vec![sphere(RegionKind::Nebula, "fx_toxic", 0, 1500, 400)],
        content(None),
        v(0, 1500),
        1500,
    );
    let (_, again, _) = cross(
        vec![sphere(RegionKind::Nebula, "fx_toxic", 0, 1500, 400)],
        content(None),
        v(0, 1500),
        1500,
    );
    assert_eq!(sim.digest(), again.digest());
    assert_eq!(sim.digest(), ROUTE_DIGEST, "got {:#x}", sim.digest());
}

/// SIM-75 moved it (nebula effects entered the sim state); the route keeps the
/// ship out of the nebula, so the speed rule does not touch it. The nebula's
/// `damageVariance` entering the content hash moved it again (#1785). ADR 0011 G15 moved it again:
/// the test nebula now hurts the hull (its `damageValue` enters the content hash) and is planned
/// round at the danger cost.
const ROUTE_DIGEST: u64 = 0x3980_6b32_33df_f2e9;

#[test]
fn a_group_crossing_a_nebula_keeps_out_of_it() {
    // Thirty cruisers in a line, each ordered straight across a big Mutara
    // nebula to its own point: thirty goals, one grid, cached fields.
    let centre = v(0, 2500);
    let mut sim = sim(vec![sphere(RegionKind::Nebula, "fx_toxic", 0, 2500, 800)]);
    let ships: Vec<_> = (0..30)
        .map(|k| put(&mut sim, "fx_cruiser", v(-1450 + k * 100, 0)))
        .collect();
    let orders: Vec<Command> = ships
        .iter()
        .enumerate()
        .map(|(k, &id)| Command {
            player: PlayerId(1),
            seq: k as u32,
            kind: CommandKind::Order(Order::Move {
                units: vec![id],
                to: v(-1450 + k as i32 * 100, 5000),
                queue: false,
                mode: None,
            }),
        })
        .collect();
    sim.step(&orders);
    let mut closest = f64::MAX;
    for _ in 0..1500 {
        sim.step(&[]);
        for &id in &ships {
            closest = closest.min(gap(sim.unit(id).unwrap().pos, centre));
        }
    }
    assert!(closest > 800.0, "a ship entered the nebula: {closest}");
}

/// #1502: a goal in one hazard nebula does not open another of the same cost on the way. The
/// craft goes round the near one and still flies into the one its goal lies in.
#[test]
fn a_goal_in_one_nebula_does_not_open_another_of_the_same_cost() {
    let (near, far) = (v(0, 1500), v(0, 3000));
    let mut sim = sim(vec![sphere(RegionKind::Nebula, "fx_toxic", 0, 1500, 400), sphere(RegionKind::Nebula, "fx_toxic", 0, 3000, 400)]);
    let ship = put(&mut sim, "fx_cruiser", v(0, 0));
    go(&mut sim, ship, far);
    let mut closest = f64::MAX;
    for _ in 0..4000 {
        sim.step(&[]);
        closest = closest.min(gap(sim.unit(ship).unwrap().pos, near));
    }
    assert!(closest > 400.0, "crossed the near nebula: {closest} from its centre");
    let end = sim.unit(ship).unwrap().pos;
    assert!(gap(end, far) < 1.0, "ended at {:?}", end.to_f32());
}

/// #1502: the attack approach (search and destroy closes in on the enemy it picks with it) to
/// an enemy in a hazard nebula goes round another hazard nebula of the same cost on the way.
#[test]
fn an_attack_approach_goes_round_a_nebula_on_the_way_to_an_enemy_in_another() {
    let near = v(900, 0);
    let mut sim = sim(vec![sphere(RegionKind::Nebula, "fx_toxic", 900, 0, 300), sphere(RegionKind::Nebula, "fx_toxic", 2300, 0, 600)]);
    let ship = put(&mut sim, "fx_cruiser", v(0, 0));
    let key = sim.content().unwrap().key("fx_cruiser").unwrap();
    let enemy = sim.spawn_def(key, PlayerId(2), v(2000, 0), (Fixed::ZERO, Fixed::ONE)).unwrap();
    sim.step(&[Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(Order::Attack { units: vec![ship], target: enemy }) }]);
    let mut closest = f64::MAX;
    let mut nearest_enemy = f64::MAX;
    for _ in 0..2400 {
        sim.step(&[]);
        let Some(u) = sim.unit(ship) else { break };
        closest = closest.min(gap(u.pos, near));
        nearest_enemy = nearest_enemy.min(gap(u.pos, v(2000, 0)));
    }
    assert!(closest > 300.0, "crossed the near nebula: {closest} from its centre");
    assert!(nearest_enemy < 900.0, "never closed in: {nearest_enemy}");
}

#[test]
fn a_goal_in_a_nebulas_safety_halo_is_still_reached_round_it() {
    // (0, 2150) is 650 from the centre: outside the nebula (400), inside
    // the halo planned round (720). The way there must not cut the nebula.
    let centre = v(0, 1500);
    let mut sim = sim(vec![sphere(RegionKind::Nebula, "fx_toxic", 0, 1500, 400)]);
    let ship = put(&mut sim, "fx_cruiser", v(0, 0));
    go(&mut sim, ship, v(0, 2150));
    let mut closest = f64::MAX;
    for _ in 0..3000 {
        sim.step(&[]);
        closest = closest.min(gap(sim.unit(ship).unwrap().pos, centre));
    }
    assert!(closest > 400.0, "entered the nebula: {closest}");
    assert!(
        gap(sim.unit(ship).unwrap().pos, v(0, 2150)) < 1.0,
        "ended at {:?}",
        sim.unit(ship).unwrap().pos.to_f32()
    );
}

#[test]
fn a_gap_sim21_can_fly_is_not_called_unreachable() {
    // Two fields of 400 with 300 units between their edges: room for a body
    // of 75 on either side, so the ship goes through and arrives.
    let mut sim = sim(vec![
        sphere(RegionKind::AsteroidField, "fx_asteroids", -550, 1500, 400),
        sphere(RegionKind::AsteroidField, "fx_asteroids", 550, 1500, 400),
    ]);
    let ship = put(&mut sim, "fx_cruiser", v(0, 0));
    go(&mut sim, ship, v(0, 3000));
    for _ in 0..3000 {
        sim.step(&[]);
    }
    assert!(
        gap(sim.unit(ship).unwrap().pos, v(0, 3000)) < 1.0,
        "ended at {:?}",
        sim.unit(ship).unwrap().pos.to_f32()
    );
}

#[test]
fn a_craft_wedged_in_a_pocket_keeps_its_order() {
    // Four fields of 300 round the ship, 380 from it: it fits (300 + 75),
    // but its passable pocket is tiny. The planner must not end the order.
    let regions = [(380, 0), (-380, 0), (0, 380), (0, -380)]
        .iter()
        .map(|&(x, z)| sphere(RegionKind::AsteroidField, "fx_asteroids", x, z, 300))
        .collect();
    let mut sim = sim(regions);
    let ship = put(&mut sim, "fx_cruiser", v(0, 0));
    go(&mut sim, ship, v(0, 3000));
    for _ in 0..10 {
        sim.step(&[]);
    }
    assert_eq!(sim.unit(ship).unwrap().target, Some(v(0, 3000)));
}

/// The cache is a memo: a sim whose cache is thrown away every tick (a
/// snapshot round trip) runs the same digests as one that keeps it, with
/// two owners, two body sizes and many goals churning it.
#[test]
fn a_cold_cache_every_tick_runs_the_same_digests() {
    let db = content(None);
    let regions = vec![
        sphere(RegionKind::Nebula, "fx_toxic", 0, 2500, 800),
        sphere(RegionKind::AsteroidField, "fx_asteroids", 2500, 2500, 400),
    ];
    let mut warm = sim_with(regions, db.clone());
    put(&mut warm, "fx_moon", v(-2500, 2500));
    let mut orders = Vec::new();
    for k in 0..12 {
        let owner = 1 + (k % 2) as u8;
        let key = warm
            .content()
            .unwrap()
            .key(if k % 3 == 0 {
                "fx_frigate"
            } else {
                "fx_cruiser"
            })
            .unwrap();
        let id = warm
            .spawn_def(
                key,
                PlayerId(owner),
                v(-3000 + k * 500, 0),
                (Fixed::ZERO, Fixed::ONE),
            )
            .unwrap();
        orders.push(Command {
            player: PlayerId(owner),
            seq: k as u32,
            kind: CommandKind::Order(Order::Move {
                units: vec![id],
                to: v(3000 - k * 500, 5000),
                queue: false,
                mode: None,
            }),
        });
    }
    warm.step(&orders);
    let mut cold = Sim::from_snapshot(&warm.snapshot(), Some(db.clone())).unwrap();
    for _ in 0..200 {
        warm.step(&[]);
        cold = Sim::from_snapshot(&cold.snapshot(), Some(db.clone())).unwrap();
        cold.step(&[]);
        assert_eq!(warm.digest(), cold.digest(), "tick {}", warm.tick);
    }
}

/// The smooth movement model with a heavy cruiser (slow to turn, a wide
/// "too close to turn" radius, `speed` units per second) and an impassable
/// nebula. Every number is authored for these tests.
fn smooth_content(speed: i32) -> Arc<ContentDb> {
    let fake = sta_content::fake::db();
    let mut b = ContentDb::builder().profile(sta_content::Profile::Fo4);
    for w in fake.weapons() {
        b = b.weapon(w.clone());
    }
    for u in fake.units() {
        let mut u = u.clone();
        if u.odf == "fx_cruiser" {
            u.radius = Fixed::from_int(100);
            u.movement.max_speed = Fixed::from_int(speed);
            u.movement.combat_speed = Fixed::from_int(speed);
            u.movement.turn_at_rest = Fixed::ONE;
            u.movement.turn_alpha_at_rest = Fixed::ONE;
            u.movement.forward_accel = Fixed::from_f64(0.5);
            u.movement.turn_omega = Fixed::from_f64(0.125);
            u.movement.turn_alpha = Fixed::from_f64(0.25);
            u.movement.too_close_to_turn = Fixed::from_int(128);
            u.movement.path_lead = Fixed::from_int(256);
        }
        b = b.unit(u);
    }
    let b = b.unit(nebula("fx_wall", "effectRadius = 400\npathing_cost = -1\n"));
    Arc::new(b.build().unwrap())
}

/// The smooth model's craft at rest next to an impassable nebula: the path's
/// first cells lie within the model's arrival radius, so the aim point is the
/// first cell beyond it, which a straight line may reach across the nebula's
/// corner. The craft must still keep out of the nebula itself.
#[test]
fn a_craft_at_rest_beside_an_impassable_nebula_does_not_cut_its_corner() {
    let db = smooth_content(120);
    let mut sim = sim_with(vec![sphere(RegionKind::Nebula, "fx_wall", 0, 650, 400)], db);
    let ship = put(&mut sim, "fx_cruiser", v(0, 0));
    go(&mut sim, ship, v(0, 3000));
    let mut closest = f64::MAX;
    for _ in 0..3500 {
        sim.step(&[]);
        closest = closest.min(gap(sim.unit(ship).unwrap().pos, v(0, 650)));
    }
    assert!(closest > 400.0, "entered the nebula: {closest} from its centre");
    assert!(
        gap(sim.unit(ship).unwrap().pos, v(0, 3000)) < 150.0,
        "ended at {:?}",
        sim.unit(ship).unwrap().pos
    );
}

/// A slow craft's way round a long wall of blocking fields takes longer than
/// both of the stuck-order watch's windows, and never gets nearer
/// the goal on the way: it keeps flying, and the order ends by arrival, not by
/// the watch.
#[test]
fn a_slow_craft_flying_round_a_long_wall_is_not_cut_off() {
    let wall: Vec<Region> = (-10..=10)
        .map(|i| sphere(RegionKind::AsteroidField, "fx_rockwall", i * 400, 500, 400))
        .collect();
    let mut sim = sim_with(wall, smooth_content(32));
    let ship = put(&mut sim, "fx_cruiser", v(0, 0));
    go(&mut sim, ship, v(0, 1500));
    let mut blocked = 0;
    let mut ticks = 0;
    while sim.unit(ship).unwrap().target.is_some() && ticks < 20_000 {
        let out = sim.step(&[]);
        blocked += out.events.iter().filter(|e| matches!(e, crate::SimEvent::OrderBlocked { .. })).count();
        ticks += 1;
    }
    let end = sim.unit(ship).unwrap().pos;
    assert_eq!(blocked, 0, "the order was ended as blocked after {ticks} ticks at {end:?}");
    assert!(gap(end, v(0, 1500)) < 150.0, "ended at {end:?} after {ticks} ticks");
    assert!(ticks > 3600, "the detour should outlast both windows ({ticks} ticks)");
}

fn creep_spec(solid: crate::spatial::Solid) -> super::grid::Spec {
    let mut s = super::grid::Spec {
        origin: (0, 0),
        cell: 32,
        width: 1,
        height: 1,
        default_cost: 1,
        body: Fixed::from_int(50),
        solids: vec![solid.into(), crate::spatial::Solid::Sphere { centre: v(500, 500), radius: Fixed::from_int(80) }.into()],
        hazards: Default::default(),
        area: None,
    };
    super::frame(&mut s, v(0, 0), v(4000, 4000));
    s
}

fn sphere_at(x: Fixed, z: Fixed) -> crate::spatial::Solid {
    crate::spatial::Solid::Sphere { centre: Vec3 { x, y: Fixed::ZERO, z }, radius: Fixed::from_int(100) }
}

/// A solid that creeps (an orbiting station moves a fraction of a unit a tick) changes the
/// grid's spec every tick but its cells only when it crosses a cell centre. While the blocked
/// cells do not change the cache must hand back the same grid, and so the same field, without
/// building a grid (a player's orbital station made every blocked craft build a grid and a field
/// every tick; the tick then cost most of its 33 ms). When the cells do change it must build:
/// never a stale grid. Every grid handed back is what a fresh build gives.
#[test]
fn a_creeping_solid_is_built_once_while_its_cells_hold_and_again_when_they_change() {
    use super::{Cache, grid::Grid};
    let mut cache = Cache::default();
    let (id, grid) = cache.grid(creep_spec(sphere_at(Fixed::from_int(2000), Fixed::from_int(2000))));
    let goal = grid.cell_of(v(3000, 3000));
    let start = grid.cell_of(v(100, 100));
    let field = cache.field(id, &grid, goal, start);
    assert_eq!(cache.builds, 1);
    let mut changed = 0;
    // A drift of 0.05 of a unit a step along x and 0.025 along z, over 4 cell widths in x.
    for step in 1..=2560i64 {
        let at = sphere_at(Fixed::from_int(2000) + Fixed::from_bits(step * 214_748_365), Fixed::from_int(2000) + Fixed::from_bits(step * 107_374_182));
        let spec = creep_spec(at);
        let fresh = Grid::build(spec.clone());
        let before = cache.builds;
        let (again, g) = cache.grid(spec);
        assert!(g.same_cells(&fresh), "step {step}: a stale grid");
        if cache.builds == before {
            if again == id {
                assert!(Arc::ptr_eq(&cache.field(again, &g, goal, start), &field), "step {step}: the field is reused");
            }
        } else {
            changed += 1;
        }
    }
    // The cells changed some times on the way (so the path crossed cell centres), and far
    // fewer times than there were steps.
    assert!(changed >= 1, "the path never crossed a cell centre");
    assert!(cache.builds < 200, "{} builds for 2560 creeping steps", cache.builds);
}

/// More goals than the fields kept (a large group move: each follower has its own) do not search
/// every field again each tick (#2669), and a kept path is the one the field gives, from its
/// start and from every cell on it.
#[test]
fn more_goals_than_kept_fields_are_searched_once() {
    use super::{Cache, FIELD_CELLS, LOOK};
    let mut cache = Cache::default();
    let mut spec = creep_spec(sphere_at(Fixed::from_int(6000), Fixed::from_int(6000)));
    (spec.origin, spec.width, spec.height) = ((0, 0), 512, 512);
    let (id, grid) = cache.grid(spec);
    let start = grid.cell_of(v(100, 100));
    let goals: Vec<u32> = (0..40).map(|i| grid.cell_of(v(16_000, 4000 + i * 100))).collect();
    assert!(goals.len() * grid.len() > FIELD_CELLS, "the fields of these goals do not fit");
    for _tick in 0..5 {
        for &goal in &goals {
            cache.way(id, &grid, goal, start).expect("reached");
        }
    }
    assert_eq!(cache.searches, goals.len() as u64);

    let goal = goals[0];
    let field = Cache::default().field(id, &grid, goal, start);
    let mut k = start;
    for step in 0..LOOK {
        let (way, at) = cache.way(id, &grid, goal, k).expect("reached");
        assert!(way.cells.len() - at > LOOK, "step {step}: a whole look ahead");
        let mut cell = k;
        for &(n, rest) in &way.cells[at + 1..] {
            cell = grid.descend(&field, cell).expect("not at the goal");
            assert_eq!((n, rest), (cell, field.dist(cell)), "step {step}");
        }
        k = grid.descend(&field, k).expect("not at the goal");
    }
    assert_eq!(cache.searches, goals.len() as u64, "the cells on the path need no field");
}

/// The same for a box (axis-aligned, the only other obstacle shape), and a move that changes the
/// cells builds.
#[test]
fn a_moved_box_builds_only_when_its_cells_change() {
    use super::Cache;
    use crate::spatial::Solid;
    let boxed = |dx: Fixed| Solid::Box { min: Vec3 { x: Fixed::from_int(1000) + dx, y: Fixed::ZERO, z: Fixed::from_int(1000) }, max: Vec3 { x: Fixed::from_int(1200) + dx, y: Fixed::ZERO, z: Fixed::from_int(1100) } };
    let mut cache = Cache::default();
    cache.grid(creep_spec(boxed(Fixed::ZERO)));
    cache.grid(creep_spec(boxed(Fixed::from_bits(1000))));
    assert_eq!(cache.builds, 1);
    cache.grid(creep_spec(boxed(Fixed::from_int(64))));
    assert_eq!(cache.builds, 2);
}

/// A moving sphere half inside a fixed bigger one: its own cells change as it drifts but the union
/// of blocked cells does not. The entry kept for the grid must follow the solids (else it is
/// compared against where the sphere began, and every tick after the first change builds).
#[test]
fn a_solid_drifting_inside_a_fixed_one_does_not_build_every_tick() {
    use super::{Cache, grid::Grid};
    use crate::spatial::Solid;
    let spec = |step: i64| {
        let mut s = creep_spec(sphere_at(Fixed::from_int(2000) + Fixed::from_bits(step * 214_748_365), Fixed::from_int(2000)));
        s.solids.push(Solid::Sphere { centre: v(2060, 2000), radius: Fixed::from_int(400) }.into());
        super::frame(&mut s, v(0, 0), v(4000, 4000));
        s
    };
    let mut cache = Cache::default();
    cache.grid(spec(0));
    for step in 1..=2560 {
        let s = spec(step);
        let fresh = Grid::build(s.clone());
        let (_, g) = cache.grid(s);
        assert!(g.same_cells(&fresh), "step {step}: a stale grid");
    }
    assert!(cache.builds < 200, "{} builds for 2560 steps", cache.builds);
}

/// A big match has craft of many radii under way at once, each with its own grid: all of them stay
/// in the cache, and none is built again on a later tick. On maps so large that they do not fit,
/// the cache keeps within its budget.
#[test]
fn the_grids_of_a_match_with_many_body_sizes_are_built_once() {
    use super::{Cache, GRID_CELLS};
    let spec = |body: i32, side: u32| {
        let mut s = creep_spec(sphere_at(Fixed::from_int(2000), Fixed::from_int(2000)));
        s.body = Fixed::from_int(body);
        (s.origin, s.width, s.height) = ((0, 0), side, side);
        s
    };
    let mut cache = Cache::default();
    for _tick in 0..3 {
        for size in 0..100 {
            // Radii a cell width apart, so that no two block the same cells.
            cache.grid(spec(20 + size * 32, 256));
        }
    }
    assert_eq!(cache.builds, 100);

    for size in 0..40 {
        cache.grid(spec(20 + size * 32, 512));
        assert!(cache.grids.iter().map(|(_, g)| g.len()).sum::<usize>() <= GRID_CELLS);
    }
}

/// Equal solids are not enough: any other input of the grid that differs builds, and what comes
/// back is what a fresh build gives.
#[test]
fn a_changed_frame_body_hazard_area_cost_or_solid_count_builds() {
    use super::{Cache, grid::{Area, Grid, Hazard}};
    use crate::spatial::Solid;
    let base = || creep_spec(sphere_at(Fixed::from_int(2000), Fixed::from_int(2000)));
    let mut cache = Cache::default();
    cache.grid(base());
    let mut expected = 1;
    type Change = Box<dyn Fn(&mut super::grid::Spec)>;
    let variants: Vec<(&str, Change)> = vec![
        ("body", Box::new(|s| s.body = Fixed::from_int(90))),
        ("default cost", Box::new(|s| s.default_cost = 3)),
        ("hazard", Box::new(|s| s.hazards.own.push(Hazard { shape: Solid::Sphere { centre: v(1000, 1000), radius: Fixed::from_int(200) }, cost: 50 }))),
        ("area", Box::new(|s| s.area = Some(Area { min: (Fixed::from_int(100), Fixed::from_int(100)), max: (Fixed::from_int(3900), Fixed::from_int(3900)), outside: 9 }))),
        ("solid count", Box::new(|s| s.solids.push(Solid::Sphere { centre: v(3000, 3000), radius: Fixed::from_int(60) }.into()))),
    ];
    for (what, change) in variants {
        let mut s = base();
        change(&mut s);
        let fresh = Grid::build(s.clone());
        let (_, g) = cache.grid(s);
        expected += 1;
        assert_eq!(cache.builds, expected, "{what}: must build");
        assert!(g.same_cells(&fresh), "{what}: not what a fresh build gives");
    }
}

/// `cross` with a `PathPlanning` edit sent first (LUA-41).
fn cross_with_planning(pathing: Option<PathingRules>, planning: bool) -> f64 {
    let mut sim = sim_with(vec![sphere(RegionKind::Nebula, "fx_toxic", 0, 1500, 400)], content(pathing));
    let c = Command {
        player: PlayerId::SCRIPT,
        seq: 0,
        kind: CommandKind::Edit(crate::command::Edit::MissionSwitch(crate::command::MissionSwitch::PathPlanning, planning)),
    };
    sim.step(&[c]);
    let ship = put(&mut sim, "fx_cruiser", v(0, 0));
    go(&mut sim, ship, v(0, 3000));
    let mut closest = f64::MAX;
    for _ in 0..3000 {
        sim.step(&[]);
        closest = closest.min(gap(sim.unit(ship).unwrap().pos, v(0, 1500)));
    }
    closest
}

#[test]
fn the_path_planning_switch_overrides_the_cfg_key_both_ways() {
    let off = PathingRules { enabled: false, ..Default::default() };
    assert!(cross_with_planning(Some(off), true) > 400.0, "Some(true) plans over cfg 0");
    assert!(cross_with_planning(None, false) < 1.0, "Some(false) flies through with cfg 1");
    assert!(cross_with_planning(None, true) > 400.0, "control: planning on routes round");
}

/// SIM-65: an enemy station of radius 400 on the course; `addToPlanner` as given. The
/// cruiser's motion tick by tick from the origin towards (0, 3000).
fn past_a_station(profile: sta_content::Profile, add_to_planner: Option<bool>, footprint: bool) -> Vec<(Vec3, (Fixed, Fixed))> {
    let base = content(None);
    let mut b = ContentDb::builder().profile(profile).features(profile.features());
    for w in base.weapons() {
        b = b.weapon(w.clone());
    }
    for u in base.units() {
        let mut u = u.clone();
        if u.odf == "fx_station" {
            u.radius = Fixed::from_int(400);
            u.scale = Fixed::ONE;
            u.stats.add_to_planner = add_to_planner;
            // A footprint far wider than the collision circle (300).
            u.repair_bounds = footprint.then(|| sta_content::repair_geometry::RepairBounds {
                min: Vec3::from_f32([-900.0, -50.0, -100.0]),
                max: Vec3::from_f32([900.0, 50.0, 100.0]),
            });
        }
        b = b.unit(u);
    }
    let mut sim = sim_with(Vec::new(), Arc::new(b.build().unwrap()));
    let key = sim.content().unwrap().key("fx_station").unwrap();
    sim.spawn_def(key, PlayerId(2), v(0, 1500), (Fixed::ZERO, Fixed::ONE)).unwrap();
    let ship = put(&mut sim, "fx_cruiser", v(0, 0));
    go(&mut sim, ship, v(0, 3000));
    (0..1200)
        .map(|_| {
            sim.step(&[]);
            let u = sim.unit(ship).unwrap();
            (u.pos, u.heading)
        })
        .collect()
}

/// `addToPlanner = 0` leaves a station's footprint out of planning, as the original does, but
/// the planner still goes round the shape the station collides with: the route is the one
/// round a station without a footprint, not the one round its footprint, and not the one with
/// no planning at all.
#[test]
fn add_to_planner_zero_drops_the_footprint_and_keeps_the_collision_shape() {
    use sta_content::Profile::{Native, Sta2Classic};
    let footprint_left_out = past_a_station(Sta2Classic, Some(false), true);
    assert_eq!(footprint_left_out, past_a_station(Sta2Classic, None, false), "the route round the collision shape alone");
    assert_ne!(footprint_left_out, past_a_station(Sta2Classic, None, true), "the footprint is planned round by default");
    assert_eq!(past_a_station(Sta2Classic, Some(true), true), past_a_station(Sta2Classic, None, true), "`addToPlanner = 1` is the default");
    // Without a footprint (Native has none) the key changes nothing: the collision shape stays.
    assert_eq!(past_a_station(Native, Some(false), true), past_a_station(Native, None, true));
}

/// A mission's edit of the nebula `index` (as `RemoveObject` and `SetPosition` send it).
pub(super) fn edit_nebula(sim: &mut Sim, edit: crate::command::RegionEdit) {
    let out = sim.step(&[Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(crate::command::Edit::Region(edit)) }]);
    assert!(!out.events.iter().any(|e| matches!(e, crate::event::SimEvent::Rejected { .. })), "{edit:?} refused");
}

/// Fly a cruiser from the origin to (0, 3000) in `sim`; the closest it came to `centre`.
fn fly_across(sim: &mut Sim, centre: Vec3) -> f64 {
    let ship = put(sim, "fx_cruiser", v(0, 0));
    go(sim, ship, v(0, 3000));
    let mut closest = f64::MAX;
    for _ in 0..3000 {
        sim.step(&[]);
        closest = closest.min(gap(sim.unit(ship).unwrap().pos, centre));
    }
    assert!(gap(sim.unit(ship).unwrap().pos, v(0, 3000)) < 1.0, "ended at {:?}", sim.unit(ship).unwrap().pos);
    closest
}

/// A nebula a mission removed (or a `lifeTimer` took away) has no effect left, so routes no longer
/// go round it.
#[test]
fn a_removed_nebula_no_longer_shapes_the_route() {
    let mut sim = sim(vec![sphere(RegionKind::Nebula, "fx_toxic", 0, 1500, 400)]);
    edit_nebula(&mut sim, crate::command::RegionEdit::Remove(0));
    let closest = fly_across(&mut sim, v(0, 1500));
    assert!(closest < 10.0, "still went round the removed nebula: {closest} from its centre");
}

/// The plan is kept from tick to tick; removing a nebula builds it again, without it.
#[test]
fn removing_a_nebula_rebuilds_the_plan() {
    let mut sim = sim(vec![sphere(RegionKind::Nebula, "fx_toxic", 0, 1500, 400)]);
    let rules = sim.pathing_rules();
    let plan = sim.nebula_plan(&rules);
    assert_eq!(plan.hazards.len(), 1);
    assert!(Arc::ptr_eq(&plan, &sim.nebula_plan(&rules)), "kept while nothing changes");
    edit_nebula(&mut sim, crate::command::RegionEdit::Remove(0));
    let after = sim.nebula_plan(&rules);
    assert!(!Arc::ptr_eq(&plan, &after), "the removal rebuilt the plan");
    assert!(after.hazards.is_empty(), "{:?}", after.hazards);
}

/// A nebula moved and then removed keeps acting unseen at its map position and at its last drawn
/// position (`regions::state`): routes keep going round both.
#[test]
fn the_leftovers_of_a_moved_then_removed_nebula_are_still_planned_round() {
    // Placed off the course, drawn on it, then removed: the leftover on the course is the drawn one.
    let mut sim = sim(vec![sphere(RegionKind::Nebula, "fx_toxic", 3000, 1500, 400)]);
    edit_nebula(&mut sim, crate::command::RegionEdit::Move(0, v(0, 1500)));
    let rules = sim.pathing_rules();
    assert_eq!(sim.nebula_plan(&rules).hazards.len(), 1, "a move leaves the effect, and the plan, at the map position");
    edit_nebula(&mut sim, crate::command::RegionEdit::Remove(0));
    let plan = sim.nebula_plan(&rules);
    let centres: Vec<Vec3> = plan.hazards.iter().map(|h| super::circle(&h.shape).0).collect();
    assert_eq!(centres, [v(3000, 1500), v(0, 1500)]);
    let closest = fly_across(&mut sim, v(0, 1500));
    assert!(closest > 400.0, "entered the unseen leftover: {closest} from its centre");
}

/// A move changes only where the nebula is drawn: the plan, at the map position, is kept.
#[test]
fn moving_a_nebula_keeps_the_plan() {
    let mut sim = sim(vec![sphere(RegionKind::Nebula, "fx_toxic", 0, 1500, 400)]);
    let rules = sim.pathing_rules();
    let plan = sim.nebula_plan(&rules);
    edit_nebula(&mut sim, crate::command::RegionEdit::Move(0, v(2000, 1500)));
    assert!(Arc::ptr_eq(&plan, &sim.nebula_plan(&rules)), "a move rebuilt the plan");
    edit_nebula(&mut sim, crate::command::RegionEdit::Move(0, v(-2000, 1500)));
    assert!(Arc::ptr_eq(&plan, &sim.nebula_plan(&rules)), "a second move rebuilt the plan");
}

/// A nebula whose class has no effects (one the content does not know) leaves no effect behind when
/// moved and removed, so nothing is planned round either.
#[test]
fn a_nebula_without_effects_leaves_nothing_to_plan_round_when_removed() {
    let mut sim = sim(vec![sphere(RegionKind::Nebula, "fx_nebula", 3000, 1500, 400)]);
    let rules = sim.pathing_rules();
    assert_eq!(sim.nebula_plan(&rules).hazards.len(), 1, "planned at its map position while it is there");
    edit_nebula(&mut sim, crate::command::RegionEdit::Move(0, v(0, 1500)));
    edit_nebula(&mut sim, crate::command::RegionEdit::Remove(0));
    assert!(sim.nebula_plan(&rules).hazards.is_empty(), "{:?}", sim.nebula_plan(&rules).hazards);
    let closest = fly_across(&mut sim, v(0, 1500));
    assert!(closest < 10.0, "went round a leftover with no effect: {closest} from its centre");
}

/// A nebula whose `lifeTimer` runs out leaves the plan as a mission's removal takes it.
#[test]
fn a_nebula_whose_life_timer_runs_out_leaves_the_plan() {
    let fading = nebula("fx_fading", "effectRadius = 400\npathing_cost = 400\ndamageValue = 5\nlifeTimer = 2\n");
    let mut sim = sim_with(vec![sphere(RegionKind::Nebula, "fx_fading", 0, 1500, 400)], content_as(sta_content::fake::db().profile(), None, vec![fading]));
    let rules = sim.pathing_rules();
    assert_eq!(sim.nebula_plan(&rules).hazards.len(), 1);
    for _ in 0..90 {
        sim.step(&[]);
    }
    assert!(sim.region_states.is_removed(0), "the timer ran out");
    assert!(sim.nebula_plan(&rules).hazards.is_empty(), "{:?}", sim.nebula_plan(&rules).hazards);
    let closest = fly_across(&mut sim, v(0, 1500));
    assert!(closest < 10.0, "still went round the expired nebula: {closest} from its centre");
}

// Stations as they collide. An invented station at (0, 1500): model circle 200, footprint box
// 200 x 200 round its origin, and (with `shield`) a shield outline of radius 260 round it,
// reaching past the box on every side. A field of 300 at (650, 1500) leaves a gap of 250 beside
// the box but of 90 beside the outline: room for the cruiser's body (75) and SIM-21's margin by
// the box, none by the outline.

fn station_gap_content(profile: sta_content::Profile, shield: bool) -> Arc<ContentDb> {
    let base = content(None);
    let mut b = ContentDb::builder().profile(profile).features(profile.features());
    for w in base.weapons() {
        b = b.weapon(w.clone());
    }
    for u in base.units() {
        let mut u = u.clone();
        if u.odf == "fx_station" {
            u.radius = Fixed::from_int(200);
            u.scale = Fixed::ONE;
            u.repair_bounds = Some(sta_content::repair_geometry::RepairBounds {
                min: Vec3::from_f32([-100.0, -50.0, -100.0]),
                max: Vec3::from_f32([100.0, 50.0, 100.0]),
            });
            u.shield_geometry = shield.then(|| sta_content::def::ShieldGeometry {
                centre: Vec3::ZERO,
                axes: Vec3::from_f32([260.0, 80.0, 260.0]),
            });
        }
        b = b.unit(u);
    }
    // The station-rotation module's switch (on under Roots at launch): the footprint is then
    // what collision pushes a shieldless station's visitors off.
    let rotates = profile == sta_content::Profile::Fo4;
    Arc::new(b.build().unwrap().with_rules(Rules::default().with_a2fo_station_rotation(rotates)))
}

/// A cruiser flown from (225, 0), the middle of the box's gap, to (225, 3000): every X it had
/// while abreast of the station, and where it ended.
fn through_the_station_gap(db: Arc<ContentDb>) -> (Vec<f64>, Vec3) {
    let mut sim = sim_with(vec![sphere(RegionKind::AsteroidField, "fx_asteroids", 650, 1500, 300)], db);
    let key = sim.content().unwrap().key("fx_station").unwrap();
    sim.spawn_def(key, PlayerId(2), v(0, 1500), (Fixed::ZERO, Fixed::ONE)).unwrap();
    let ship = put(&mut sim, "fx_cruiser", v(225, 0));
    go(&mut sim, ship, v(225, 3000));
    let mut abreast = Vec::new();
    for _ in 0..4000 {
        sim.step(&[]);
        let p = sim.unit(ship).unwrap().pos;
        if (p.z - Fixed::from_int(1500)).abs() < Fixed::from_int(50) {
            abreast.push(p.x.to_f32() as f64);
        }
    }
    (abreast, sim.unit(ship).unwrap().pos)
}

/// Stock Armada II: the planner blocks the shield outline the craft collides with as well as
/// the footprint, so it refuses the gap the outline closes and goes round instead of planning
/// into it and being held there.
#[test]
fn a_gap_the_collision_shape_closes_is_refused_and_flown_round() {
    let (abreast, end) = through_the_station_gap(station_gap_content(sta_content::Profile::Sta2Classic, true));
    assert!(!abreast.is_empty());
    assert!(abreast.iter().all(|&x| !(-260.0 - 75.0..=950.0 + 75.0).contains(&x)), "went through the gap: {abreast:?}");
    assert!(gap(end, v(225, 3000)) < 25.0, "ended at {:?}", end.to_f32());
}

/// Where the footprint is the collision shape (the station-rotation module on, a model without
/// a shield), the union is the footprint: the gap beside the box is open and flown through.
#[test]
fn matching_shapes_leave_the_gap_open() {
    let (abreast, end) = through_the_station_gap(station_gap_content(sta_content::Profile::Fo4, false));
    assert!(!abreast.is_empty());
    assert!(abreast.iter().all(|&x| x > 100.0 + 75.0 && x < 350.0 - 75.0), "left the gap: {abreast:?}");
    assert!(gap(end, v(225, 3000)) < 25.0, "ended at {:?}", end.to_f32());
}

/// The blocked-leg test reads a box as itself, not as its bounding circle: a leg that passes a
/// long footprint well clear of its face plans nothing.
#[test]
fn a_leg_clear_of_a_long_box_is_not_planned() {
    let base = station_gap_content(sta_content::Profile::Fo4, false);
    let mut b = ContentDb::builder().profile(base.profile()).features(base.features().clone());
    for w in base.weapons() {
        b = b.weapon(w.clone());
    }
    for u in base.units() {
        let mut u = u.clone();
        if u.odf == "fx_station" {
            u.repair_bounds = Some(sta_content::repair_geometry::RepairBounds {
                min: Vec3::from_f32([-600.0, -50.0, -60.0]),
                max: Vec3::from_f32([600.0, 50.0, 60.0]),
            });
        }
        b = b.unit(u);
    }
    let mut sim = sim_with(Vec::new(), Arc::new(b.build().unwrap().with_rules(Rules::default().with_a2fo_station_rotation(true))));
    let key = sim.content().unwrap().key("fx_station").unwrap();
    sim.spawn_def(key, PlayerId(2), v(0, 0), (Fixed::ZERO, Fixed::ONE)).unwrap();
    // 140 from the face, 200 from the centre line: inside the box's bounding circle.
    let ship = put(&mut sim, "fx_cruiser", v(-800, 200));
    go(&mut sim, ship, v(800, 200));
    for _ in 0..30 {
        sim.step(&[]);
    }
    assert!(sim.unit(ship).unwrap().pos.x > Fixed::from_int(-800), "never moved");
    assert_eq!(sim.nav.builds, 0, "planned a clear leg");
}

/// How far a leg between two neighbouring free cells may still pass inside the clearance at a
/// corner: the grid's own path, which string pulling falls back to when no straight leg keeps
/// clear, steps diagonally round a corner a little inside it.
const GRID_CORNER: f64 = 2.0;

/// String pulling never hands a craft a leg that cuts into a solid's clearance: round a box,
/// from starts all round it (clear of it) to goals beyond it, each aim's leg keeps the body and SIM-21's
/// margin from the box (sampled), less [`GRID_CORNER`]. The grid alone lets a leg pass through
/// a free cell whose centre is just outside the clearance, up to half the cell's diagonal nearer.
#[test]
#[allow(clippy::disallowed_methods)] // platform maths only place the starts and measure the legs
fn a_straightened_leg_keeps_its_clearance_round_a_corner() {
    use super::grid::Spec;
    use crate::spatial::Solid;
    // Faces 47 from the nearest cell centres outside them (cells of 50): those cells are free,
    // and their far halves lie well inside the clearance.
    let (min, max) = (v(1022, 1022), v(1428, 1178));
    let body = Fixed::from_int(40);
    let clearance = 40.0 + crate::avoid::clearance_margin().to_f32() as f64;
    let distance = |x: f64, z: f64| {
        let dx = (1022.0 - x).max(x - 1428.0).max(0.0);
        let dz = (1022.0 - z).max(z - 1178.0).max(0.0);
        (dx * dx + dz * dz).sqrt()
    };
    let at = |angle: f64, r: f64| Vec3 {
        x: Fixed::from_f64(1225.0 + r * angle.cos()),
        y: Fixed::ZERO,
        z: Fixed::from_f64(1100.0 + r * angle.sin()),
    };
    let mut cache = super::Cache::default();
    let (mut checked, mut cut) = (0, Vec::new());
    for k in 0..144 {
        let angle = k as f64 * std::f64::consts::TAU / 144.0;
        for r in [250.0, 285.0, 330.0] {
            for turn in [150.0f64, 180.0, 210.0] {
                let (p, t) = (at(angle, r), at(angle + turn.to_radians(), 600.0));
                // A start already within the clearance leaves it as SIM-21 pushes it out.
                if distance(p.x.to_f32() as f64, p.z.to_f32() as f64) < clearance {
                    continue;
                }
                let mut spec = Spec {
                    origin: (0, 0),
                    cell: 50,
                    width: 1,
                    height: 1,
                    default_cost: 100,
                    body,
                    solids: vec![Solid::Box { min, max }.into()],
                    hazards: Default::default(),
                    area: None,
                };
                super::frame(&mut spec, p, t);
                let super::Plan::Aim(a) = super::plan(&mut cache, spec, p, t, Fixed::ZERO, Fixed::ZERO, super::Costing::none(), &mut None) else { continue };
                let (px, pz, ax, az) = (p.x.to_f32() as f64, p.z.to_f32() as f64, a.x.to_f32() as f64, a.z.to_f32() as f64);
                let nearest = (0..=400)
                    .map(|s| s as f64 / 400.0)
                    .map(|f| distance(px + (ax - px) * f, pz + (az - pz) * f))
                    .fold(f64::MAX, f64::min);
                if nearest < clearance - GRID_CORNER {
                    cut.push((k, r, turn, nearest));
                }
                checked += 1;
            }
        }
    }
    assert!(checked > 200, "only {checked} aims");
    assert!(cut.is_empty(), "{} of {checked} legs cut the clearance: {:?}", cut.len(), &cut[..cut.len().min(5)]);
}

/// A target inside a station's shield outline, behind an asteroid field that makes the craft
/// plan: the outline is the target's own (SIM-21 flies to its edge), so the planner leads the
/// craft round the field to the outline's edge, never into the outline, and it stops there.
#[test]
fn a_target_inside_an_outline_behind_a_field_is_flown_to_the_outline() {
    let db = station_gap_content(sta_content::Profile::Sta2Classic, true);
    let mut sim = sim_with(vec![sphere(RegionKind::AsteroidField, "fx_asteroids", 0, 700, 200)], db);
    let key = sim.content().unwrap().key("fx_station").unwrap();
    sim.spawn_def(key, PlayerId(2), v(0, 1500), (Fixed::ZERO, Fixed::ONE)).unwrap();
    let ship = put(&mut sim, "fx_cruiser", v(0, 0));
    go(&mut sim, ship, v(0, 1500));
    let mut closest = f64::MAX;
    for _ in 0..3000 {
        sim.step(&[]);
        let p = sim.unit(ship).unwrap().pos;
        closest = closest.min(gap(p, v(0, 1500)));
        assert!(gap(p, v(0, 700)) > 200.0 + 75.0 - 1.0, "into the field at {:?}", p.to_f32());
    }
    // The outline (260) plus the cruiser's body (75).
    assert!(closest > 335.0 - 1.0, "into the outline: {closest}");
    let end = sim.unit(ship).unwrap().pos;
    assert!(gap(end, v(0, 1500)) < 335.0 + 60.0, "stopped short at {:?}", end.to_f32());
}

/// The leader route (`plan_points`) takes no leg that cuts into a solid's clearance either:
/// round the same off-lattice box as the string-pulling test, every leg between consecutive
/// route points keeps the clearance (less the grid's own corner step), from starts clear of it.
#[test]
#[allow(clippy::disallowed_methods)] // platform maths only place the starts and measure the legs
fn a_leader_route_keeps_its_clearance_round_a_corner() {
    use super::grid::Spec;
    use crate::spatial::Solid;
    let (min, max) = (v(1022, 1022), v(1428, 1178));
    let body = Fixed::from_int(40);
    let clearance = 40.0 + crate::avoid::clearance_margin().to_f32() as f64;
    let distance = |x: f64, z: f64| {
        let dx = (1022.0 - x).max(x - 1428.0).max(0.0);
        let dz = (1022.0 - z).max(z - 1178.0).max(0.0);
        (dx * dx + dz * dz).sqrt()
    };
    let at = |angle: f64, r: f64| Vec3 {
        x: Fixed::from_f64(1225.0 + r * angle.cos()),
        y: Fixed::ZERO,
        z: Fixed::from_f64(1100.0 + r * angle.sin()),
    };
    let mut cache = super::Cache::default();
    let (mut legs, mut cut) = (0, Vec::new());
    for k in 0..72 {
        let angle = k as f64 * std::f64::consts::TAU / 72.0;
        for r in [250.0, 285.0, 330.0] {
            let (p, t) = (at(angle, r), at(angle + std::f64::consts::PI, 600.0));
            if distance(p.x.to_f32() as f64, p.z.to_f32() as f64) < clearance {
                continue;
            }
            let mut spec = Spec {
                origin: (0, 0),
                cell: 50,
                width: 1,
                height: 1,
                default_cost: 100,
                body,
                solids: vec![Solid::Box { min, max }.into()],
                hazards: Default::default(),
                area: None,
            };
            super::frame(&mut spec, p, t);
            let points = super::plan_points(&mut cache, spec, p, t, t, super::Costing::none());
            let mut from = p;
            for &to in &points {
                let (ax, az, bx, bz) = (from.x.to_f32() as f64, from.z.to_f32() as f64, to.x.to_f32() as f64, to.z.to_f32() as f64);
                let nearest = (0..=400)
                    .map(|s| s as f64 / 400.0)
                    .map(|f| distance(ax + (bx - ax) * f, az + (bz - az) * f))
                    .fold(f64::MAX, f64::min);
                if nearest < clearance - GRID_CORNER {
                    cut.push((k, r, nearest));
                }
                legs += 1;
                from = to;
            }
        }
    }
    assert!(legs > 200, "only {legs} legs");
    assert!(cut.is_empty(), "{} of {legs} legs cut the clearance: {:?}", cut.len(), &cut[..cut.len().min(5)]);
}

/// A long, thin shield outline (invented, 400 by 60) and a large craft (body 150) ordered to a
/// point inside it off its axes, behind an asteroid field that makes it plan: the goal is pushed
/// out to where the craft touches the outline along the line from its centre. The contact region
/// is not convex there, so the outline still counts as blocking while the craft is clear of it
/// (it is led round to the goal, not left at the tip of the outline with no straight way in),
/// and steering flies to a target outside the contact region but inside the outline grown on
/// both axes (it does not circle the grown outline for ever).
#[test]
#[allow(clippy::disallowed_methods)] // platform maths only place the target and measure
fn a_goal_off_a_long_outlines_axes_is_reached() {
    let base = content(None);
    let profile = sta_content::Profile::Sta2Classic;
    let mut b = ContentDb::builder().profile(profile).features(profile.features());
    for w in base.weapons() {
        b = b.weapon(w.clone());
    }
    for u in base.units() {
        let mut u = u.clone();
        if u.odf == "fx_station" {
            u.radius = Fixed::from_int(200);
            u.scale = Fixed::ONE;
            u.shield_geometry = Some(sta_content::def::ShieldGeometry { centre: Vec3::ZERO, axes: Vec3::from_f32([400.0, 80.0, 60.0]) });
            // No goal displacement off it (`avoidanceClass = 0`): the planner alone leads the craft.
            u.stats.avoidance_class = Some(0);
        } else if u.odf == "fx_cruiser" {
            u.radius = Fixed::from_int(200);
            // A tight turn, so its order ends close to the goal (`deploy_reach`).
            u.movement = sta_content::MoveStats::from_f32(140.0, 1.0, 8.0, 1.0, 0.2);
        }
        b = b.unit(u);
    }
    let mut sim = sim_with(vec![sphere(RegionKind::AsteroidField, "fx_asteroids", 0, 1000, 250)], Arc::new(b.build().unwrap()));
    let key = sim.content().unwrap().key("fx_station").unwrap();
    sim.spawn_def(key, PlayerId(2), v(0, 2000), (Fixed::ZERO, Fixed::ONE)).unwrap();
    let ship = put(&mut sim, "fx_cruiser", v(0, 0));
    // 15 degrees off the outline's long axis (world x): the outline lies about 202 out there,
    // the craft touches at about 352; the outline grown by the body on both axes reaches
    // about 467 in that direction.
    let (c, s) = (15f64.to_radians().cos(), 15f64.to_radians().sin());
    let target = Vec3 { x: Fixed::from_f64(100.0 * c), y: Fixed::ZERO, z: Fixed::from_f64(2000.0 + 100.0 * s) };
    go(&mut sim, ship, target);
    for _ in 0..4000 {
        sim.step(&[]);
    }
    let end = sim.unit(ship).unwrap().pos;
    let (dx, dz) = (end.x.to_f32() as f64, end.z.to_f32() as f64 - 2000.0);
    let from_centre = (dx * dx + dz * dz).sqrt();
    assert!(from_centre < 352.0 + 40.0, "stopped short, {from_centre} from the centre at {:?}", end.to_f32());
}

/// The grid blocks the contact region round a shield outline, not the outline grown on both
/// axes: off a long outline's axes the grown outline reaches far beyond it, and blocked the cells
/// round the goal pushed out of the station, so the plan stopped at the nearest free cell short
/// of it. Every cell centre near the outline is blocked exactly where a craft there would touch.
#[test]
fn the_grid_blocks_a_long_outline_where_a_craft_touches_it() {
    use super::grid::{Grid, Spec};
    use crate::spatial::{Ellipse, Shape, clear_of_ellipse, push_from_shape};
    let outline = Shape::Ellipse(Ellipse { centre: v(2000, 2000), radii: (Fixed::from_int(400), Fixed::from_int(60)), heading: (Fixed::ZERO, Fixed::ONE) });
    let mut spec = Spec {
        origin: (0, 0),
        cell: 32,
        width: 1,
        height: 1,
        default_cost: 1,
        body: Fixed::from_int(150),
        solids: vec![outline],
        hazards: Default::default(),
        area: None,
    };
    super::frame(&mut spec, v(0, 0), v(4000, 4000));
    let clearance = spec.clearance();
    let grid = Grid::build(spec);
    // A target just off the centre, 15 degrees off the long axis, pushed out as the planner does.
    let mut goal = Vec3 { x: Fixed::from_int(2097), y: Fixed::ZERO, z: Fixed::from_int(2026) };
    let (dx, dz) = push_from_shape(goal, clearance, &outline);
    goal.x = goal.x + dx;
    goal.z = goal.z + dz;
    let Shape::Ellipse(e) = outline else { unreachable!() };
    let cell = Fixed::from_int(32);
    let mut near_goal = 0;
    for i in 1100..2900 {
        for j in 1700..2300 {
            if i % 16 != 0 || j % 16 != 0 {
                continue;
            }
            let k = grid.cell_of(v(i, j));
            let c = grid.centre(k, Fixed::ZERO);
            assert_eq!(grid.passable(k), clear_of_ellipse(c, clearance, &e), "cell at {:?}", c.to_f32());
            let (gx, gz) = ((c.x - goal.x).abs(), (c.z - goal.z).abs());
            if gx <= cell && gz <= cell && grid.passable(k) {
                near_goal += 1;
            }
        }
    }
    assert!(near_goal > 0, "every cell round the pushed goal {:?} is blocked", goal.to_f32());
}
