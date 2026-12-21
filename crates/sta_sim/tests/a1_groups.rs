//! SIM-80 (ADR 0011 G2, G3, G6, G7, G8): Armada I group rules.
//!
//! Authored data only (`fake::db()` under `Profile::Sta1Classic` with
//! synthetic fast/slow units and authored `RTS_CFG.h` keys; no game files,
//! ADR 0003). Evidence grade: read from the executable, static, partly
//! inferred (which member leads), not measured (TOOL-27).

use std::sync::Arc;

use sta_content::{ContentDb, MapDef, MoveStats, Profile, Region, RegionKind, RegionShape, Rules, UnitDef};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};
use sta_sim::command::{Command, CommandKind, MoveMode, Order};
use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use sta_sim::{Sim, WorldSource};

fn fx(n: i32) -> Fixed {
    Fixed::from_int(n)
}

fn v(x: i32, z: i32) -> Vec3 {
    Vec3 { x: fx(x), y: Fixed::ZERO, z: fx(z) }
}

fn dist_xz(a: Vec3, b: Vec3) -> f32 {
    let dx = a.x - b.x;
    let dz = a.z - b.z;
    (dx * dx + dz * dz).sqrt().to_f32()
}

fn seat(id: u8) -> PlayerSetup {
    PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control: Control::Human }
}

fn a1_db(cfg_header: &str) -> Arc<ContentDb> {
    a1_db_with(cfg_header, &[])
}

/// [`a1_db`] with further definitions.
fn a1_db_with(cfg_header: &str, extra: &[UnitDef]) -> Arc<ContentDb> {
    let base = sta_content::fake::db();
    let mut b = ContentDb::builder()
        .profile(Profile::Sta1Classic)
        .features(Profile::Sta1Classic.features());
    for w in base.weapons() {
        b = b.weapon(w.clone());
    }
    for u in base.units() {
        b = b.unit(u.clone());
    }

    let mut fast = UnitDef::new("fx_a1_fast", "craft");
    fast.race = "fx".into();
    fast.movement = MoveStats::from_f32(200.0, 2.0, 2.0, 1.5, 0.3);
    fast.movement.warp_speed = fx(600);
    fast.hull = fx(300);
    fast.radius = fx(25);

    let mut slow = UnitDef::new("fx_a1_slow", "craft");
    slow.race = "fx".into();
    slow.movement = MoveStats::from_f32(100.0, 2.0, 2.0, 1.5, 0.3);
    slow.movement.warp_speed = fx(300);
    slow.hull = fx(600);
    slow.radius = fx(40);

    let mut b = b.unit(fast).unit(slow);
    for u in extra {
        b = b.unit(u.clone());
    }
    let mut db = b.build().expect("builds");
    let (rules, warnings) = Rules::from_header(cfg_header);
    assert!(warnings.is_empty(), "{warnings:?}");
    db = db.with_rules(rules);
    Arc::new(db)
}

fn sim_with(db: Arc<ContentDb>) -> Sim {
    sim_on(db, Vec::new())
}

fn sim_on(db: Arc<ContentDb>, regions: Vec<Region>) -> Sim {
    let mut map = MapDef::empty();
    map.regions = regions;
    Sim::from_setup(&GameSetup {
        seed: 31,
        map: Arc::new(map),
        content: db,
        players: vec![seat(0), seat(1)],
        options: GameOptions::default(),
    })
}

fn order(seq: u32, o: Order) -> Command {
    Command { player: PlayerId(0), seq, kind: CommandKind::Order(o) }
}

fn mv(seq: u32, units: &[EntityId], to: Vec3, mode: Option<MoveMode>) -> Command {
    order(seq, Order::Move { units: units.to_vec(), to, queue: false, mode })
}

fn spawn(sim: &mut Sim, odf: &str, pos: Vec3, heading: (Fixed, Fixed)) -> EntityId {
    let key = sim.content().expect("content").key(odf).expect("unit defined");
    sim.spawn_def(key, PlayerId(0), pos, heading).expect("spawns")
}

#[test]
fn a1_grid_is_axis_aligned_for_orders_from_several_headings_and_offsets_do_not_turn() {
    let db = a1_db("float FORMATION_SPACING = 100.0;\n");
    let ahead = (Fixed::ZERO, Fixed::ONE);

    // Order 4 craft in a 2x2 grid from several headings (+Z, +X, diagonal).
    for (dest_idx, dest) in [v(0, 2500), v(2500, 0), v(-1800, -1800)].into_iter().enumerate() {
        let mut sim = sim_with(Arc::clone(&db));
        let u0 = spawn(&mut sim, "fx_a1_fast", v(-50, 50), ahead);
        let u1 = spawn(&mut sim, "fx_a1_fast", v(50, 50), ahead);
        let u2 = spawn(&mut sim, "fx_a1_fast", v(-50, -50), ahead);
        let u3 = spawn(&mut sim, "fx_a1_fast", v(50, -50), ahead);

        sim.step(&[mv(0, &[u0, u1, u2, u3], dest, Some(MoveMode::Formation))]);
        let g = sim.group_of(u0).expect("group exists");
        assert_eq!(g.members.len(), 4);

        // The 2x2 grid stays axis aligned and puts its second cell at the click.
        assert_eq!(g.member(u0).unwrap().offset, v(-100, 0));
        assert_eq!(g.member(u1).unwrap().offset, v(0, 0));
        assert_eq!(g.member(u2).unwrap().offset, v(-100, -100));
        assert_eq!(g.member(u3).unwrap().offset, v(0, -100));

        for _ in 0..900 {
            sim.step(&[]);
            if [u0, u1, u2, u3].iter().all(|&id| sim.unit(id).unwrap().target.is_none()) {
                break;
            }
        }
        // On arrival, offsets remain axis-aligned (unrotated by leader heading!).
        let p0 = sim.unit(u0).unwrap().pos;
        let p1 = sim.unit(u1).unwrap().pos;
        let p2 = sim.unit(u2).unwrap().pos;
        let p3 = sim.unit(u3).unwrap().pos;
        let diff = |a: Vec3, b: Vec3| Vec3 { x: a.x - b.x, y: Fixed::ZERO, z: a.z - b.z };
        assert!(dist_xz(diff(p1, p0), v(100, 0)) < 15.0, "dest {dest_idx}");
        assert!(dist_xz(diff(p2, p0), v(0, -100)) < 15.0, "dest {dest_idx}");
        assert!(dist_xz(diff(p3, p0), v(100, -100)) < 15.0, "dest {dest_idx}");
    }
}

#[test]
fn lowest_class_warp_speed_leads_and_slowdown_applies_only_in_formation_move() {
    let db = a1_db("float FORMATION_LEADER_SLOWDOWN = 0.9;\n");
    let ahead = (Fixed::ZERO, Fixed::ONE);

    // 1. Slowest member leads, even when spawned last; 0.9 slowdown applies in Formation move.
    let mut sim = sim_with(Arc::clone(&db));
    let fast1 = spawn(&mut sim, "fx_a1_fast", v(-50, 0), ahead);
    let fast2 = spawn(&mut sim, "fx_a1_fast", v(50, 0), ahead);
    let slow = spawn(&mut sim, "fx_a1_slow", v(0, -50), ahead);

    sim.step(&[mv(0, &[fast1, fast2, slow], v(0, 3000), Some(MoveMode::Formation))]);
    assert_eq!(sim.group_of(slow).unwrap().leader, slow, "slowest member leads");

    for _ in 0..120 {
        sim.step(&[]);
        assert!(sim.unit(slow).unwrap().speed <= fx(90), "leader capped at 100 * 0.9 = 90");
    }
    assert!(sim.unit(slow).unwrap().speed >= fx(89), "leader cruises at ~90");

    // 2. Group move: 0.9 slowdown does NOT apply (slow leader flies full 100).
    let mut sim_gm = sim_with(db);
    let f_gm = spawn(&mut sim_gm, "fx_a1_fast", v(-50, 0), ahead);
    let s_gm = spawn(&mut sim_gm, "fx_a1_slow", v(50, 0), ahead);
    sim_gm.step(&[mv(0, &[f_gm, s_gm], v(0, 3000), Some(MoveMode::Group))]);
    assert_eq!(sim_gm.group_of(s_gm).unwrap().leader, s_gm);
    for _ in 0..120 {
        sim_gm.step(&[]);
    }
    assert!(sim_gm.unit(s_gm).unwrap().speed >= fx(99), "group-move leader flies full 100");
}

#[test]
fn follower_nearer_target_than_leader_is_capped_at_leader_speed() {
    let db = a1_db("float FORMATION_LEADER_SLOWDOWN = 0.9;\n");
    let ahead = (Fixed::ZERO, Fixed::ONE);
    let mut sim = sim_with(db);

    // Slow leader (100 * 0.9 = 90) at z = 0; fast follower (200) ahead at z = 400
    // (nearer target than leader is to its aim point -> capped at 90).
    let slow = spawn(&mut sim, "fx_a1_slow", v(-50, 0), ahead);
    let fast_ahead = spawn(&mut sim, "fx_a1_fast", v(50, 400), ahead);
    sim.step(&[mv(0, &[slow, fast_ahead], v(0, 4000), Some(MoveMode::Formation))]);
    for _ in 0..120 {
        sim.step(&[]);
    }
    let spd = sim.unit(fast_ahead).unwrap().speed;
    assert!(spd <= fx(91), "follower nearer target than leader must be capped at ~90, got {spd:?}");
}

#[test]
fn formations_relative_to_ship_one_warns_once_and_keeps_unrotated_behaviour() {
    let db = a1_db("int FORMATIONS_RELATIVE_TO_SHIP = 1;\n");
    let mut sim = sim_with(db);
    let ahead = (Fixed::ZERO, Fixed::ONE);

    let a = spawn(&mut sim, "fx_a1_fast", v(-50, 0), ahead);
    let b = spawn(&mut sim, "fx_a1_fast", v(50, 0), ahead);
    assert!(!sim.groups().warned_a1_relative_to_ship());

    // Order sideways (+X): offsets stay unrotated and warning fires once.
    sim.step(&[mv(0, &[a, b], v(2500, 0), Some(MoveMode::Formation))]);
    assert!(sim.groups().warned_a1_relative_to_ship());
    let g = sim.group_of(a).unwrap();
    assert_eq!(g.member(a).unwrap().offset, v(-100, 0));
    assert_eq!(g.member(b).unwrap().offset, Vec3::ZERO);
}

/// An authored hazard nebula definition (`nebula_obj`, `pathing_cost` 2000), as the content
/// loader makes one.
fn hazard_nebula() -> UnitDef {
    let text = "classLabel = \"nebula_obj\"\nunitName = \"fx_hazard\"\neffectRadius = 200\npathing_cost = 2000\ndisableCrew = 1\n".to_owned();
    let stems = ["fx_hazard".to_owned()];
    let (db, _) = sta_content::odf::load_with(Default::default(), &Default::default(), &stems, &mut |_, version| (version == 0).then(|| text.clone())).unwrap();
    db.units().next().expect("a nebula_obj definition").clone()
}

/// #1543: nine craft in Armada I's 3x3 grid (spacing 200, the slow leader in the middle) are
/// ordered past a hazard nebula straight ahead. The leader's route goes round it; the outer
/// column on that side would take its points, shifted by 200, into the nebula. In both move
/// modes no member enters it.
#[test]
fn outer_members_of_a_group_keep_out_of_a_hazard_nebula_the_leader_passes() {
    let db = a1_db_with("float FORMATION_SPACING = 200.0;\n", &[hazard_nebula()]);
    let ahead = (Fixed::ZERO, Fixed::ONE);
    let (centre, radius) = (v(0, 1500), 200);
    let nebula = Region { kind: RegionKind::Nebula, odf: "fx_hazard".into(), shape: RegionShape::Sphere { centre, radius: fx(radius) } };
    for mode in [MoveMode::Group, MoveMode::Formation] {
        let mut sim = sim_on(Arc::clone(&db), vec![nebula.clone()]);
        let mut ids = Vec::new();
        for row in -1..=1 {
            for col in -1..=1 {
                let odf = if (row, col) == (0, 0) { "fx_a1_slow" } else { "fx_a1_fast" };
                ids.push(spawn(&mut sim, odf, v(col * 200, row * 200), ahead));
            }
        }
        sim.step(&[mv(0, &ids, v(0, 3200), Some(mode))]);
        assert_eq!(sim.group_of(ids[4]).expect("group").leader, ids[4], "{mode:?}: the slow craft leads");
        let mut closest = f32::MAX;
        for _ in 0..3000 {
            sim.step(&[]);
            for &id in &ids {
                closest = closest.min(dist_xz(sim.unit(id).unwrap().pos, centre));
            }
        }
        assert!(closest > radius as f32, "{mode:?}: a member entered the nebula ({closest} from its centre)");
        for &id in &ids {
            let p = sim.unit(id).unwrap().pos;
            assert!(p.z > fx(2700), "{mode:?}: {id:?} did not arrive, at {:?}", p.to_f32());
        }
    }
}

/// #1543: a destination slot in a hazard nebula is flown into and held, as stock Armada I's
/// group move does (measured); only the points on the way are kept out.
#[test]
fn a_destination_slot_in_a_hazard_nebula_is_flown_into() {
    let db = a1_db_with("float FORMATION_SPACING = 200.0;\n", &[hazard_nebula()]);
    let ahead = (Fixed::ZERO, Fixed::ONE);
    let (centre, radius) = (v(500, 2000), 150);
    let nebula = Region { kind: RegionKind::Nebula, odf: "fx_hazard".into(), shape: RegionShape::Sphere { centre, radius: fx(radius) } };
    let mut sim = sim_on(db, vec![nebula]);
    let slow = spawn(&mut sim, "fx_a1_slow", v(0, 0), ahead);
    let fast = spawn(&mut sim, "fx_a1_fast", v(200, 0), ahead);
    sim.step(&[mv(0, &[slow, fast], centre, Some(MoveMode::Group))]);
    for _ in 0..2400 {
        sim.step(&[]);
    }
    assert!(dist_xz(sim.unit(slow).unwrap().pos, centre) > radius as f32, "the leader's slot is outside");
    let end = sim.unit(fast).unwrap().pos;
    assert!(dist_xz(end, centre) < radius as f32, "the follower's slot is inside; it ended at {:?}", end.to_f32());
}

/// ADR 0011 G5: the solids rule leaves the hazard nebula rule (#1543) as it is. The nine craft
/// of the test above pass the same nebula with a solid on the map, well off their way: in both
/// move modes no member enters the nebula, and each flies exactly as without the solid.
#[test]
fn the_nebula_rule_is_unchanged_with_a_solid_on_the_map() {
    let db = a1_db_with("float FORMATION_SPACING = 200.0;\n", &[hazard_nebula()]);
    let ahead = (Fixed::ZERO, Fixed::ONE);
    let (centre, radius) = (v(0, 1500), 200);
    let nebula = Region { kind: RegionKind::Nebula, odf: "fx_hazard".into(), shape: RegionShape::Sphere { centre, radius: fx(radius) } };
    let field = Region { kind: RegionKind::AsteroidField, odf: "fx_rocks".into(), shape: RegionShape::Box { min: v(4000, 1400), max: v(4200, 1600) } };
    for mode in [MoveMode::Group, MoveMode::Formation] {
        let run = |regions: Vec<Region>| {
            let mut sim = sim_on(Arc::clone(&db), regions);
            let mut ids = Vec::new();
            for row in -1..=1 {
                for col in -1..=1 {
                    let odf = if (row, col) == (0, 0) { "fx_a1_slow" } else { "fx_a1_fast" };
                    ids.push(spawn(&mut sim, odf, v(col * 200, row * 200), ahead));
                }
            }
            sim.step(&[mv(0, &ids, v(0, 3200), Some(mode))]);
            let mut track = Vec::new();
            let mut closest = f32::MAX;
            for _ in 0..3000 {
                sim.step(&[]);
                for &id in &ids {
                    let p = sim.unit(id).unwrap().pos;
                    closest = closest.min(dist_xz(p, centre));
                    track.push(p);
                }
            }
            (closest, track)
        };
        let (closest, with_field) = run(vec![nebula.clone(), field.clone()]);
        assert!(closest > radius as f32, "{mode:?}: a member entered the nebula ({closest} from its centre)");
        let (_, without) = run(vec![nebula.clone()]);
        assert!(with_field == without, "{mode:?}: a solid off the way changed the group's flight");
    }
}
