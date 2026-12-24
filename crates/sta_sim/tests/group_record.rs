//! SIM-76 (ADR 0011 G1, G2, G3, G4): movement group record tests.
//!
//! Authored data only (`fake::db()`, `fake::db_with_formations()`, and synthetic
//! formation/unit definitions built in code; no game files, ADR 0003). Evidence
//! grade of the group rules: read from the executable, static, not measured
//! (TOOL-26); formation and config keys read from data (CON-59).

use std::sync::Arc;

use sta_content::{ContentDb, Formations, MapDef, MoveStats, Profile, Rules, UnitDef};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};
use sta_sim::command::{Command, CommandKind, Edit, MoveMode, Order};
use sta_sim::group::{
    FORMATION_RADIUS_FLOOR, GroupFormation, GroupId, content_formation_kind, rotate_offset,
};
use sta_sim::movement::{FORM_COLUMN, FORM_LINE, FORM_NONE, FORM_WEDGE};
use sta_sim::replay::{Recorder, Replay};
use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use sta_sim::snapshot::{FORMAT_VERSION, PRE_GROUPS_FORMAT, SnapshotError};
use sta_sim::{Sim, SimEvent, WorldSource};

#[path = "fixtures/empty_snapshot_sections.rs"]
mod empty_snapshot_sections;
use empty_snapshot_sections::{FROM_EMPTY_MOVE_MODE_TO_FORMAT_59, before_groups, before_move_mode};

fn fx(n: i32) -> Fixed {
    Fixed::from_int(n)
}

fn v(x: i32, z: i32) -> Vec3 {
    Vec3 { x: fx(x), y: Fixed::ZERO, z: fx(z) }
}

fn seat(id: u8) -> PlayerSetup {
    PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control: Control::Human }
}

fn sim_with(db: Arc<ContentDb>) -> Sim {
    Sim::from_setup(&GameSetup {
        seed: 11,
        map: Arc::new(MapDef::empty()),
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

fn spawn(sim: &mut Sim, odf: &str, player: u8, pos: Vec3, heading: (Fixed, Fixed)) -> EntityId {
    let key = sim.content().expect("content").key(odf).expect("unit defined");
    sim.spawn_def(key, PlayerId(player), pos, heading).expect("spawns")
}

/// Custom authored content with typed `shipType` letters, radii, speeds, rules and formations.
fn custom_db(profile: Profile, cfg_header: &str, frm_files: &[(&str, &str)]) -> Arc<ContentDb> {
    let base = sta_content::fake::db();
    let mut b = ContentDb::builder().profile(profile).features(profile.features());
    for w in base.weapons() {
        b = b.weapon(w.clone());
    }
    for u in base.units() {
        b = b.unit(u.clone());
    }

    let mut battleship = UnitDef::new("fx_type_a", "craft");
    battleship.race = "fx".into();
    battleship.movement = MoveStats::from_f32(120.0, 1.0, 1.0, 1.0, 0.2);
    battleship.movement.warp_speed = fx(400);
    battleship.hull = fx(1000);
    battleship.radius = fx(100);
    battleship.stats.ship_type = Some("a".into());

    let mut escort = UnitDef::new("fx_type_b", "craft");
    escort.race = "fx".into();
    escort.movement = MoveStats::from_f32(200.0, 1.5, 1.5, 1.5, 0.3);
    escort.movement.warp_speed = fx(600);
    escort.hull = fx(400);
    escort.radius = fx(50);
    escort.stats.ship_type = Some("b".into());
    escort.hardpoints = base.unit(base.key("fx_frigate").unwrap()).unwrap().hardpoints.clone();

    let mut scout = UnitDef::new("fx_type_c", "craft");
    scout.race = "fx".into();
    scout.movement = MoveStats::from_f32(260.0, 2.0, 2.0, 2.0, 0.4);
    scout.hull = fx(200);
    scout.radius = fx(20);
    scout.stats.ship_type = Some("c".into());

    b = b.unit(battleship).unit(escort).unit(scout);
    let mut db = b.build().expect("builds");
    if !cfg_header.is_empty() {
        let (rules, warnings) = Rules::from_header(cfg_header);
        assert!(warnings.is_empty(), "{warnings:?}");
        db = db.with_rules(rules);
    }
    if !frm_files.is_empty() {
        let (formations, warnings) = Formations::from_texts(frm_files.iter().copied());
        assert!(warnings.is_empty(), "{warnings:?}");
        db = db.with_formations(formations);
    }
    Arc::new(db)
}

#[test]
fn two_sets_farther_apart_than_cluster_radius_give_two_clusters_side_by_side() {
    let db = Arc::new(sta_content::fake::db_with_formations());
    let mut sim = sim_with(db);
    let ahead = (Fixed::ZERO, Fixed::ONE);
    // Set 1 around x = -1000, Set 2 around x = +1000 (2000 apart > 1200 cluster_radius).
    let a = spawn(&mut sim, "fx_cruiser", 0, v(-1050, 0), ahead);
    let b = spawn(&mut sim, "fx_cruiser", 0, v(-950, 0), ahead);
    let c = spawn(&mut sim, "fx_cruiser", 0, v(950, 0), ahead);
    let d = spawn(&mut sim, "fx_cruiser", 0, v(1050, 0), ahead);

    sim.step(&[mv(0, &[a, b, c, d], v(0, 3000), None)]);
    assert_eq!(sim.groups().len(), 2, "two sets beyond 1200 split into two clusters");

    let g1 = sim.group_of(a).expect("a in group");
    let g2 = sim.group_of(c).expect("c in group");
    assert_ne!(g1.id, g2.id);
    assert_eq!(sim.group_of(b).unwrap().id, g1.id);
    assert_eq!(sim.group_of(d).unwrap().id, g2.id);

    // Mean bearing is +Z -> across the bearing is X.
    // Each cluster has n = 2 -> width = FORMATION_SPACING (100) * ceil(sqrt(2)) (2) = 200.
    // Centred on (0, 3000): left cluster at (-100, 3000), right cluster at (+100, 3000).
    assert_eq!(g1.destination, v(-100, 3000));
    assert_eq!(g2.destination, v(100, 3000));
}

#[test]
fn different_formations_split_even_within_cluster_radius() {
    let db = Arc::new(sta_content::fake::db_with_formations());
    let mut sim = sim_with(db);
    let ahead = (Fixed::ZERO, Fixed::ONE);
    let a = spawn(&mut sim, "fx_cruiser", 0, v(-50, 0), ahead);
    let b = spawn(&mut sim, "fx_cruiser", 0, v(50, 0), ahead);
    let c = spawn(&mut sim, "fx_cruiser", 0, v(-50, 100), ahead);
    let d = spawn(&mut sim, "fx_cruiser", 0, v(50, 100), ahead);

    sim.step(&[
        order(0, Order::Formation { units: vec![a, b], kind: content_formation_kind(0).unwrap() }),
        order(1, Order::Formation { units: vec![c, d], kind: content_formation_kind(1).unwrap() }),
        mv(2, &[a, b, c, d], v(0, 3000), None),
    ]);
    assert_eq!(sim.groups().len(), 2, "craft with different formations never share a cluster");
    let g0 = sim.group_of(a).unwrap();
    let g1 = sim.group_of(c).unwrap();
    assert_eq!(g0.formation, GroupFormation::Content(0));
    assert_eq!(g1.formation, GroupFormation::Content(1));
    assert_ne!(g0.destination, g1.destination);
}

#[test]
fn slots_go_by_priority_list_then_distance_and_scale_by_largest_radius() {
    // Slot 0 (rank 0): prefers 'A', at (0, 0, 0)
    // Slot 1 (rank 1): prefers 'B', at (1, 0, -1)
    // Slot 2 (rank 2): prefers 'B', at (-1, 0, -1)
    const FRM: &str = "char formationName[16] = \"PriTest\";\n\
        int m_formationID = 0;\n\
        float m_shipRadius = 0.5;\n\
        Row formationSpec[8] = {\n\
            0,  0.0, 0.0,  0.0, 'A', 'B', '?', '-', '-', '-', '-',\n\
            1,  1.0, 0.0, -1.0, 'B', 'A', '?', '-', '-', '-', '-',\n\
            2, -1.0, 0.0, -1.0, 'B', 'A', '?', '-', '-', '-', '-',\n\
        };\n";
    let db = custom_db(Profile::Sta2Classic, "float FORMATION_SPACING = 100.0;\n", &[("ai/formations/pri.frm", FRM)]);
    let mut sim = sim_with(db);
    let ahead = (Fixed::ZERO, Fixed::ONE);

    // Put 'B' crafts right on slot 0 and on the left/right flanks, and put 'A' far behind.
    // Centroid is around (0, -200). Mean heading is +Z.
    // Slot 0 world ~ (0, -200); Slot 1 (+x, -z) ~ (+200, -400); Slot 2 (-x, -z) ~ (-200, -400).
    let b_right = spawn(&mut sim, "fx_type_b", 0, v(250, -350), ahead);
    let b_left = spawn(&mut sim, "fx_type_b", 0, v(-250, -350), ahead);
    let a_far = spawn(&mut sim, "fx_type_a", 0, v(0, 100), ahead);

    sim.step(&[mv(0, &[b_right, b_left, a_far], v(0, 3000), None)]);
    let g = sim.group_of(a_far).expect("group exists");
    assert_eq!(g.formation, GroupFormation::Content(0));

    // 'A' takes slot 0 because 'A' comes before 'B' in slot 0's priority list.
    assert_eq!(g.member(a_far).unwrap().slot, 0);
    // Between the two 'B' crafts, the one nearer (+200, -400) takes slot 1, the other slot 2.
    assert_eq!(g.member(b_right).unwrap().slot, 1);
    assert_eq!(g.member(b_left).unwrap().slot, 2);

    // Largest member radius is 100 (fx_type_a); m_shipRadius * spacing = 0.5 * 100 = 50 -> scale = 2.0.
    // Slot 1 raw offset (1, 0, -1) * spacing 100 * scale 2.0 = (200, 0, -200).
    assert_eq!(g.member(a_far).unwrap().offset, Vec3::ZERO);
    assert_eq!(g.member(b_right).unwrap().offset, v(200, -200));
    assert_eq!(g.member(b_left).unwrap().offset, v(-200, -200));
    assert_eq!(g.leader, a_far);
    assert_eq!(g.min_cruise_speed, fx(120));
    assert_eq!(g.min_warp_speed, fx(400));
}

/// `db` with the engine's class radius set on the named units, as loading gives it from their models
/// in the Armada II family.
fn with_class_radii(db: &ContentDb, radii: &[(&str, Fixed)]) -> Arc<ContentDb> {
    let mut b = ContentDb::builder().profile(db.profile()).features(db.features().clone());
    for w in db.weapons() {
        b = b.weapon(w.clone());
    }
    for u in db.units() {
        let mut u = u.clone();
        if let Some((_, r)) = radii.iter().find(|(odf, _)| *odf == u.odf) {
            u.build_radius = *r;
        }
        b = b.unit(u);
    }
    Arc::new(b.build().expect("builds").with_rules(db.rules().clone()).with_formations(db.formations().clone()))
}

/// The formation is scaled by the largest *class* radius of the members (the fitted and padded
/// one), whether it is above or below the collision radius, and by the collision radius where the
/// content has no class radius (as on every profile outside the Armada II family). A class radius
/// that a negative `shieldPad` padded down to next to nothing does not widen the formation, and
/// the floor holds.
#[test]
fn the_formation_scale_is_the_largest_class_radius() {
    const FRM: &str = "char formationName[16] = \"Pair\";\n\
        int m_formationID = 0;\n\
        float m_shipRadius = 0.5;\n\
        Row formationSpec[8] = {\n\
            0,  0.0, 0.0,  0.0, 'A', 'B', '?', '-', '-', '-', '-',\n\
            1,  1.0, 0.0, -1.0, 'B', 'A', '?', '-', '-', '-', '-',\n\
        };\n";
    let sliver = Fixed::from_f64(0.05);
    // (class radius of the large craft, of the small one, the scale radius expected); the collision
    // radii are 100 and 50.
    let cases: [(&[(&str, Fixed)], Fixed); 6] = [
        (&[], fx(100)),
        (&[("fx_type_a", fx(150)), ("fx_type_b", fx(60))], fx(150)),
        (&[("fx_type_a", fx(80)), ("fx_type_b", fx(60))], fx(80)),
        (&[("fx_type_a", fx(60)), ("fx_type_b", fx(90))], fx(90)),
        (&[("fx_type_a", sliver), ("fx_type_b", fx(60))], fx(60)),
        (&[("fx_type_a", sliver), ("fx_type_b", sliver)], FORMATION_RADIUS_FLOOR),
    ];
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let db = custom_db(profile, "float FORMATION_SPACING = 100.0;\n", &[("ai/formations/pair.frm", FRM)]);
        for (radii, expected) in cases {
            let mut sim = sim_with(with_class_radii(&db, radii));
            let ahead = (Fixed::ZERO, Fixed::ONE);
            let a = spawn(&mut sim, "fx_type_a", 0, v(0, 0), ahead);
            let b = spawn(&mut sim, "fx_type_b", 0, v(200, -200), ahead);
            sim.step(&[mv(0, &[a, b], v(0, 3000), None)]);
            let g = sim.group_of(a).expect("group");
            let side = expected * fx(2);
            assert_eq!(g.member(b).unwrap().offset, Vec3 { x: side, y: Fixed::ZERO, z: -side }, "{profile:?} {radii:?}");
        }
    }
}

#[test]
fn zero_radius_authored_units_use_the_floor_for_formation_scale() {
    // fake::db_with_formations() units have radius 0 -> floor of 28 applies.
    // FxLine has m_shipRadius = 0.5, spacing = 100 -> ship_r = 50 -> scale = 28 / 50 = 0.56.
    // Slot 1 offset = (1, 0, -1) * 100 * (28 / 50) = (56, 0, -56).
    let db = Arc::new(sta_content::fake::db_with_formations());
    let mut sim = sim_with(db);
    let ahead = (Fixed::ZERO, Fixed::ONE);
    let a = spawn(&mut sim, "fx_cruiser", 0, v(0, 0), ahead);
    let b = spawn(&mut sim, "fx_cruiser", 0, v(60, -60), ahead);
    sim.step(&[mv(0, &[a, b], v(0, 2000), None)]);
    let g = sim.group_of(a).unwrap();
    let expected = FORMATION_RADIUS_FLOOR * fx(2); // 28 / 0.5 = 56
    assert_eq!(g.member(b).unwrap().offset, Vec3 { x: expected, y: Fixed::ZERO, z: -expected });
}

#[test]
fn leader_is_lowest_rank_slot_taken_and_first_in_file_order_on_tie() {
    // Ranks in file order: [2, 0, 1] -> slot 1 leads when 2 or 3 craft are present.
    const RANKED: &str = "char formationName[16] = \"Ranked\";\n\
        int m_formationID = 0;\n\
        float m_shipRadius = 0.5;\n\
        Row formationSpec[8] = {\n\
            2,  0.0, 0.0,  0.0, 'A', '?', '-', '-', '-', '-', '-',\n\
            0,  1.0, 0.0,  0.0, 'B', '?', '-', '-', '-', '-', '-',\n\
            1, -1.0, 0.0,  0.0, 'C', '?', '-', '-', '-', '-', '-',\n\
        };\n";
    // Tie: ranks [1, 0, 0] -> slot 1 leads (first rank 0 in file order).
    const TIED: &str = "char formationName[16] = \"Tied\";\n\
        int m_formationID = 1;\n\
        float m_shipRadius = 0.5;\n\
        Row formationSpec[8] = {\n\
            1,  0.0, 0.0,  0.0, 'A', '?', '-', '-', '-', '-', '-',\n\
            0,  1.0, 0.0,  0.0, 'B', '?', '-', '-', '-', '-', '-',\n\
            0, -1.0, 0.0,  0.0, 'C', '?', '-', '-', '-', '-', '-',\n\
        };\n";
    // Lowest rank in slot 2, which is NOT taken when only 2 craft are ordered.
    const LATE_ZERO: &str = "char formationName[16] = \"LateZero\";\n\
        int m_formationID = 2;\n\
        float m_shipRadius = 0.5;\n\
        Row formationSpec[8] = {\n\
            2,  0.0, 0.0,  0.0, 'A', '?', '-', '-', '-', '-', '-',\n\
            5,  1.0, 0.0,  0.0, 'B', '?', '-', '-', '-', '-', '-',\n\
            0, -1.0, 0.0,  0.0, 'C', '?', '-', '-', '-', '-', '-',\n\
        };\n";

    let db = custom_db(
        Profile::Sta2Classic,
        "",
        &[
            ("ai/formations/ranked.frm", RANKED),
            ("ai/formations/tied.frm", TIED),
            ("ai/formations/late.frm", LATE_ZERO),
        ],
    );
    let mut sim = sim_with(db);
    let ahead = (Fixed::ZERO, Fixed::ONE);
    let a = spawn(&mut sim, "fx_type_a", 0, v(0, 0), ahead);
    let b = spawn(&mut sim, "fx_type_b", 0, v(100, 0), ahead);
    let c = spawn(&mut sim, "fx_type_c", 0, v(-100, 0), ahead);

    sim.step(&[
        order(0, Order::Formation { units: vec![a, b, c], kind: content_formation_kind(0).unwrap() }),
        mv(1, &[a, b, c], v(0, 2000), None),
    ]);
    assert_eq!(sim.group_of(a).unwrap().leader, b, "rank 0 (slot 1) beats rank 2 (slot 0) and rank 1 (slot 2)");

    sim.step(&[
        order(2, Order::Formation { units: vec![a, b, c], kind: content_formation_kind(1).unwrap() }),
        mv(3, &[a, b, c], v(0, 3000), None),
    ]);
    assert_eq!(sim.group_of(a).unwrap().leader, b, "first rank 0 in file order wins a tie");

    sim.step(&[
        order(4, Order::Formation { units: vec![a, b], kind: content_formation_kind(2).unwrap() }),
        mv(5, &[a, b], v(0, 4000), None),
    ]);
    assert_eq!(sim.group_of(a).unwrap().leader, a, "unfilled slot 2 (rank 0) cannot lead");
}

#[test]
fn one_craft_gets_no_group_and_leaves_any_previous_group() {
    let db = Arc::new(sta_content::fake::db_with_formations());
    let mut sim = sim_with(db);
    let ahead = (Fixed::ZERO, Fixed::ONE);
    let a = spawn(&mut sim, "fx_cruiser", 0, v(0, 0), ahead);
    let b = spawn(&mut sim, "fx_cruiser", 0, v(100, 0), ahead);
    let c = spawn(&mut sim, "fx_cruiser", 0, v(200, 0), ahead);

    sim.step(&[mv(0, &[a], v(0, 2000), Some(MoveMode::Formation))]);
    assert!(sim.groups().is_empty(), "a single craft ordered alone gets no group");

    sim.step(&[mv(1, &[a, b, c], v(0, 2000), Some(MoveMode::Formation))]);
    assert_eq!(sim.groups().len(), 1);
    let gid = sim.group_of(a).unwrap().id;
    assert_eq!(sim.group_of(a).unwrap().members.len(), 3);

    // Ordering `a` alone removes it from the group and creates no new group.
    sim.step(&[mv(2, &[a], v(2000, 0), Some(MoveMode::Group))]);
    assert!(sim.group_of(a).is_none());
    assert_eq!(sim.groups().len(), 1);
    let g = sim.groups().get(gid).unwrap();
    assert_eq!(g.members.len(), 2);
    assert!(!g.contains(a) && g.contains(b) && g.contains(c));
}

#[test]
fn content_without_formation_data_falls_back_to_sim02_kinds() {
    let db = Arc::new(sta_content::fake::db());
    assert!(db.formations().is_empty());
    let mut sim = sim_with(db);
    let ahead = (Fixed::ZERO, Fixed::ONE);
    let a = spawn(&mut sim, "fx_frigate", 0, v(-100, 0), ahead);
    let b = spawn(&mut sim, "fx_frigate", 0, v(0, 0), ahead);
    let c = spawn(&mut sim, "fx_frigate", 0, v(100, 0), ahead);

    // Flush spawn events first, then check that unknown kind 4 is rejected and SIM-02's 0..=3 are accepted.
    sim.step(&[]);
    let out = sim.step(&[
        order(0, Order::Formation { units: vec![a, b, c], kind: 4 }),
        order(1, Order::Formation { units: vec![a, b, c], kind: FORM_LINE }),
        mv(2, &[a, b, c], v(0, 1000), None),
    ]);
    assert_eq!(out.events, [SimEvent::Rejected { player: PlayerId(0), seq: 0 }]);

    let g = sim.group_of(a).expect("fallback group created");
    assert_eq!(g.formation, GroupFormation::Fallback(FORM_LINE));
    assert_eq!(g.leader, a);
    assert_eq!(g.member(a).unwrap().offset, v(-60, 0));
    assert_eq!(g.member(b).unwrap().offset, v(0, 0));
    assert_eq!(g.member(c).unwrap().offset, v(60, 0));
    assert_eq!(sim.unit(a).unwrap().target, Some(v(-60, 1000)));
    assert_eq!(sim.unit(b).unwrap().target, Some(v(0, 1000)));
    assert_eq!(sim.unit(c).unwrap().target, Some(v(60, 1000)));

    for kind in [FORM_NONE, FORM_COLUMN, FORM_WEDGE] {
        let out = sim.step(&[order(10 + u32::from(kind), Order::Formation { units: vec![a, b, c], kind })]);
        assert!(!out.events.iter().any(|e| matches!(e, SimEvent::Rejected { .. })), "kind {kind}");
    }
}

#[test]
fn plain_move_without_frm_files_and_multi_craft_move_warp_spread_into_groups() {
    // 1. Non-A1 content without formation files spreads FORM_NONE via BuiltIn::Sheet.
    let db = Arc::new(sta_content::fake::db());
    assert!(db.formations().is_empty());
    let mut sim = sim_with(Arc::clone(&db));
    let ahead = (Fixed::ZERO, Fixed::ONE);
    let a = spawn(&mut sim, "fx_frigate", 0, v(-100, 0), ahead);
    let b = spawn(&mut sim, "fx_frigate", 0, v(0, 0), ahead);
    let c = spawn(&mut sim, "fx_frigate", 0, v(100, 0), ahead);
    sim.step(&[mv(0, &[a, b, c], v(0, 1500), None)]);
    let g = sim.group_of(a).expect("group created");
    assert_ne!(g.member(a).unwrap().offset, g.member(b).unwrap().offset);
    assert_ne!(g.member(b).unwrap().offset, g.member(c).unwrap().offset);

    // 2. Multi-craft Order::MoveWarp creates a group with distinct slot targets.
    let mut sim_w = sim_with(db);
    let wa = spawn(&mut sim_w, "fx_cruiser", 0, v(-100, 0), ahead);
    let wb = spawn(&mut sim_w, "fx_cruiser", 0, v(100, 0), ahead);
    sim_w.step(&[order(0, Order::MoveWarp { units: vec![wa, wb], to: v(0, 4000), queue: false })]);
    let gw = sim_w.group_of(wa).expect("MoveWarp creates a group");
    assert_eq!(gw.members.len(), 2);
    assert_ne!(
        sim_w.unit(wa).unwrap().target,
        sim_w.unit(wb).unwrap().target,
        "MoveWarp group members must not stack on one point"
    );
}

#[test]
fn member_given_another_order_or_destroyed_leaves_group_and_updates_leader_and_pace() {
    let db = custom_db(Profile::Sta2Classic, "", &sta_content::fake::FORMATION_FILES);
    let mut sim = sim_with(db);
    let ahead = (Fixed::ZERO, Fixed::ONE);
    // fx_type_a (speed 120, warp 400) takes slot 0 (rank 0, leader).
    // fx_type_b (speed 200, warp 600) takes slots 1 and 2 (ranks 1 and 2).
    let a = spawn(&mut sim, "fx_type_a", 0, v(0, 0), ahead);
    let b1 = spawn(&mut sim, "fx_type_b", 0, v(100, -100), ahead);
    let b2 = spawn(&mut sim, "fx_type_b", 0, v(-100, -100), ahead);
    let enemy = spawn(&mut sim, "fx_cruiser", 1, v(0, 400), ahead);

    sim.step(&[mv(0, &[a, b1, b2], v(0, 3000), Some(MoveMode::Formation))]);
    let g = sim.group_of(a).unwrap().clone();
    assert_eq!(g.leader, a);
    assert_eq!(g.min_cruise_speed, fx(120));
    assert_eq!(g.min_warp_speed, fx(400));
    let b1_offset = g.member(b1).unwrap().offset;
    let b2_offset = g.member(b2).unwrap().offset;

    // Leader gets a Stop order: leaves group; slot 1 (rank 1) takes over, offsets stay, pace rises.
    sim.step(&[order(1, Order::Stop { units: vec![a] })]);
    assert!(sim.group_of(a).is_none());
    let g = sim.group_of(b1).unwrap();
    assert_eq!(g.members.len(), 2);
    assert_eq!(g.leader, b1, "lowest-rank surviving member becomes leader (G9)");
    assert_eq!(g.member(b1).unwrap().offset, b1_offset, "offsets are not recomputed");
    assert_eq!(g.member(b2).unwrap().offset, b2_offset);
    assert_eq!(g.min_cruise_speed, fx(200), "pace minimum recomputed (G7, G10)");
    assert_eq!(g.min_warp_speed, fx(600));

    // b2 gets an Attack order (another order): leaves group.
    sim.step(&[order(2, Order::Attack { units: vec![b2], target: enemy })]);
    assert!(sim.group_of(b2).is_none());
    assert_eq!(sim.group_of(b1).unwrap().members.len(), 1);

    // Despawning the last member drops the group cleanly.
    assert!(sim.despawn(b1, None));
    assert!(sim.groups().is_empty());
}

#[test]
fn command_log_without_mode_replays_with_content_default_for_both_cfg_values() {
    for (cfg_val, want) in [("1", MoveMode::Formation), ("0", MoveMode::Group)] {
        let db = custom_db(
            Profile::Sta2Classic,
            &format!("int cfgDEFAULT_TO_FORMATION_MOVE = {cfg_val};\n"),
            &sta_content::fake::FORMATION_FILES,
        );
        let setup = GameSetup {
            seed: 23,
            map: Arc::new(MapDef::empty()),
            content: Arc::clone(&db),
            players: vec![seat(0), seat(1)],
            options: GameOptions::default(),
        };
        let cruiser = db.key("fx_cruiser").unwrap();
        let spawn_req = |seq, x| Command {
            player: PlayerId::SCRIPT,
            seq,
            kind: CommandKind::Edit(Edit::SpawnRequest {
                request: u64::from(seq),
                odf: cruiser,
                player: PlayerId(0),
                pos: v(x, 0),
                heading: (Fixed::ZERO, Fixed::ONE),
            }),
        };

        let mut rec = Recorder::with_interval(&setup, 10);
        rec.step(&[spawn_req(0, 0), spawn_req(1, 200)]);
        rec.step(&[]);
        let mine: Vec<EntityId> = rec.sim().view().units.iter().map(|u| u.id).collect();
        rec.step(&[mv(0, &mine, v(0, 2500), None)]);
        for _ in 0..45 {
            rec.step(&[]);
        }
        assert_eq!(rec.sim().group_of(mine[0]).unwrap().mode, want, "cfg={cfg_val}");
        let replay = Replay::decode(&rec.finish().encode()).expect("decodes");
        let played = replay.play(Arc::clone(&db)).expect("replays with matching digests");
        assert_eq!(played.group_of(mine[0]).unwrap().mode, want);

        // Matches an explicit command naming the default mode, bit for bit.
        let mut explicit = Sim::from_setup(&setup);
        explicit.step(&[spawn_req(0, 0), spawn_req(1, 200)]);
        explicit.step(&[]);
        explicit.step(&[mv(0, &mine, v(0, 2500), Some(want))]);
        for _ in 0..45 {
            explicit.step(&[]);
        }
        assert_eq!(played.digest(), explicit.digest());
    }
}

#[test]
fn group_record_round_trips_through_snapshot_and_continues_on_same_digests() {
    let db = custom_db(Profile::Sta2Classic, "", &sta_content::fake::FORMATION_FILES);
    let mut sim = sim_with(Arc::clone(&db));
    let ahead = (Fixed::ZERO, Fixed::ONE);
    let a = spawn(&mut sim, "fx_type_a", 0, v(-1500, 0), ahead);
    let b = spawn(&mut sim, "fx_type_b", 0, v(-1400, 0), ahead);
    let c = spawn(&mut sim, "fx_type_b", 0, v(1400, 0), ahead);
    let d = spawn(&mut sim, "fx_type_c", 0, v(1500, 0), ahead);

    // Create two clusters, then dissolve one so active group ids stay compact.
    sim.step(&[mv(0, &[a, b, c, d], v(0, 3000), Some(MoveMode::Group))]);
    assert_eq!(sim.groups().len(), 2);
    sim.step(&[order(1, Order::Stop { units: vec![c, d] })]);
    assert_eq!(sim.groups().len(), 1);
    for _ in 0..20 {
        sim.step(&[]);
    }

    let bytes = sim.snapshot();
    assert_eq!(u16::from_le_bytes([bytes[4], bytes[5]]), FORMAT_VERSION);
    let mut loaded = Sim::from_snapshot(&bytes, Some(Arc::clone(&db))).expect("loads");
    assert_eq!(loaded.digest(), sim.digest());
    assert_eq!(loaded.section_digests(), sim.section_digests());
    assert_eq!(loaded.snapshot(), bytes, "save, load, save");
    assert_eq!(loaded.group_of(a), sim.group_of(a));

    // Create a new group after load to verify group id allocation stays identical.
    let new_group_cmd = [mv(2, &[c, d], v(1500, 3000), Some(MoveMode::Formation))];
    let out_live = sim.step(&new_group_cmd);
    let out_loaded = loaded.step(&new_group_cmd);
    assert_eq!(out_live.view.digest, out_loaded.view.digest);
    assert_eq!(sim.group_of(c).unwrap().id, GroupId(2));
    assert_eq!(loaded.group_of(c).unwrap().id, GroupId(2));

    for tick in 0..100 {
        let x = sim.step(&[]);
        let y = loaded.step(&[]);
        assert_eq!(x.view.digest, y.view.digest, "tick {tick}");
    }
    assert_eq!(loaded.snapshot(), sim.snapshot());
}

#[test]
fn corrupt_groups_snapshot_records_are_refused() {
    let db = Arc::new(sta_content::fake::db_with_formations());
    let mut sim = sim_with(Arc::clone(&db));
    let ahead = (Fixed::ZERO, Fixed::ONE);
    let _a = spawn(&mut sim, "fx_cruiser", 0, v(0, 0), ahead);
    let _b = spawn(&mut sim, "fx_cruiser", 0, v(100, 0), ahead);
    let bytes = sim.snapshot();
    let prefix = before_groups(&bytes);

    // Format 59 loads cleanly with no groups.
    let mut v59 = prefix.to_vec();
    v59[4..6].copy_from_slice(&PRE_GROUPS_FORMAT.to_le_bytes());
    let back = Sim::from_snapshot(&v59, Some(Arc::clone(&db))).expect("format 59 loads");
    assert!(back.groups().is_empty());
    assert_eq!(back.snapshot(), bytes);

    // Unknown GroupsRec version (3) is refused.
    let mut bad_ver = bytes.clone();
    bad_ver[prefix.len()] = 3;
    assert!(matches!(Sim::from_snapshot(&bad_ver, Some(Arc::clone(&db))), Err(SnapshotError::Corrupt(why)) if why.contains("group")));

    // Non-empty MoveModeRec in the current format is refused.
    let at = before_move_mode(&bytes).len();
    let mut bad_mm = bytes.clone();
    bad_mm.splice(at..at + 2, [1, 1, 1, 0]); // MoveModeRec: version 1, 1 row (unit 1, Formation)
    let refused = Sim::from_snapshot(&bad_mm, Some(Arc::clone(&db)));
    assert!(matches!(&refused, Err(SnapshotError::Corrupt(why)) if why.contains("move")), "{:?}", refused.err());
}

#[test]
fn rotate_offset_matches_left_handed_xz_convention() {
    // Facing +Z: identity.
    assert_eq!(rotate_offset(v(10, -20), (Fixed::ZERO, Fixed::ONE)), v(10, -20));
    // Facing +X: +Z forward maps to +X, +X right maps to -Z.
    assert_eq!(rotate_offset(v(10, 20), (Fixed::ONE, Fixed::ZERO)), v(20, -10));
}

#[test]
fn sim02_hud_formations_keep_working_with_formation_content() {
    // F1: until UI-54 replaces the HUD formations page, the client still sends
    // SIM-02's FORM_LINE/FORM_COLUMN/FORM_WEDGE (1..=3) even on content that
    // ships `.frm` files. They must be accepted and lay out as before.
    let db = Arc::new(sta_content::fake::db_with_formations());
    assert!(!db.formations().is_empty());
    let mut sim = sim_with(db);
    let ahead = (Fixed::ZERO, Fixed::ONE);
    let a = spawn(&mut sim, "fx_frigate", 0, v(-100, 0), ahead);
    let b = spawn(&mut sim, "fx_frigate", 0, v(0, 0), ahead);
    let c = spawn(&mut sim, "fx_frigate", 0, v(100, 0), ahead);
    sim.step(&[]);

    // FORM_WEDGE (3) is accepted and lays out apex + flanks at 60 spacing.
    let out = sim.step(&[
        order(0, Order::Formation { units: vec![a, b, c], kind: FORM_WEDGE }),
        mv(1, &[a, b, c], v(0, 1000), None),
    ]);
    assert!(out.events.is_empty(), "FORM_WEDGE accepted: {:?}", out.events);
    let g = sim.group_of(a).expect("group exists");
    assert_eq!(g.formation, GroupFormation::Fallback(FORM_WEDGE));
    assert_eq!(sim.unit(a).unwrap().target, Some(v(0, 1000)));
    assert_eq!(sim.unit(b).unwrap().target, Some(v(-60, 940)));
    assert_eq!(sim.unit(c).unwrap().target, Some(v(60, 940)));

    // FORM_LINE (1) and FORM_COLUMN (2) likewise; unassigned range 4..128 is rejected.
    let out = sim.step(&[
        order(2, Order::Formation { units: vec![a, b, c], kind: FORM_LINE }),
        order(3, Order::Formation { units: vec![a, b, c], kind: FORM_COLUMN }),
        order(4, Order::Formation { units: vec![a, b, c], kind: 9 }),
    ]);
    assert_eq!(out.events, [SimEvent::Rejected { player: PlayerId(0), seq: 4 }]);
}

#[test]
fn format_59_snapshot_with_valid_move_mode_row_loads_without_groups_and_steps_on() {
    let db = Arc::new(sta_content::fake::db_with_formations());
    let mut sim = sim_with(Arc::clone(&db));
    let ahead = (Fixed::ZERO, Fixed::ONE);
    let a = spawn(&mut sim, "fx_cruiser", 0, v(0, 0), ahead);
    sim.step(&[mv(0, &[a], v(0, 2000), None)]);
    let bytes = sim.snapshot();
    // Build a format 59 snapshot whose format-52 MoveModeRec has a valid row `(a, MoveMode::Group)`.
    let mut v59 = before_move_mode(&bytes).to_vec();
    v59[4..6].copy_from_slice(&PRE_GROUPS_FORMAT.to_le_bytes());
    v59.extend_from_slice(&[1, 1, a.0 as u8, 1]); // MoveModeRec: version 1, 1 row (a, Group)
    v59.extend_from_slice(&FROM_EMPTY_MOVE_MODE_TO_FORMAT_59[2..]); // beams, dying, ramps, warp_on, flights

    let mut loaded = Sim::from_snapshot(&v59, Some(Arc::clone(&db))).expect("format 59 loads");
    assert!(loaded.groups().is_empty(), "interim move-mode rows are discarded on load");
    assert_eq!(loaded.digest(), sim.digest());
    for tick in 0..30 {
        let x = sim.step(&[]);
        let y = loaded.step(&[]);
        assert_eq!(x.view.digest, y.view.digest, "tick {tick}");
    }
}

#[test]
fn overflow_craft_beyond_formation_slots_get_distinct_offsets_behind_formation() {
    // FxBox (m_formationID = 1) defines 4 slots; order 7 craft so 3 overflow.
    let db = Arc::new(sta_content::fake::db_with_formations());
    let mut sim = sim_with(db);
    let ahead = (Fixed::ZERO, Fixed::ONE);
    let ids: Vec<EntityId> = (0..7)
        .map(|i| spawn(&mut sim, "fx_cruiser", 0, v((i - 3) * 80, 0), ahead))
        .collect();
    sim.step(&[
        order(0, Order::Formation { units: ids.clone(), kind: content_formation_kind(1).unwrap() }),
        mv(1, &ids, v(0, 2500), None),
    ]);
    let g = sim.group_of(ids[0]).expect("group exists");
    assert_eq!(g.formation, GroupFormation::Content(1));
    assert_eq!(g.members.len(), 7);

    // Every member has a distinct offset and overflow slots (slot >= 4) lie strictly behind the defined slots.
    let mut offsets = std::collections::BTreeSet::new();
    let max_defined_min_z = g
        .members
        .iter()
        .filter(|m| m.slot < 4)
        .map(|m| m.offset.z)
        .min()
        .unwrap();
    for m in &g.members {
        let key = (m.offset.x.to_bits(), m.offset.y.to_bits(), m.offset.z.to_bits());
        assert!(offsets.insert(key), "duplicate slot offset {:?}", m.offset);
        if m.slot >= 4 {
            assert!(m.offset.z < max_defined_min_z, "overflow slot {} should lie behind defined slots", m.slot);
        }
    }
}

#[test]
fn formation_with_nonzero_leader_slot_offset_still_routes_leader_to_destination() {
    let frm = "char formationName[16] = \"BackRow\";\nint m_formationID = 0;\nfloat m_shipRadius = 0.5;\nRow formationSpec[4] = {\n  0, 0.0, 0.0, -4.0, 'B', 'C', '?', '-', '-', '-', '-',\n  1, 1.0, 0.0, -4.0, 'B', 'C', '?', '-', '-', '-', '-',\n};\n";
    let (formations, warnings) = sta_content::Formations::from_texts([("ai/formations/backrow.frm", frm)]);
    assert!(warnings.is_empty(), "{warnings:?}");
    let db = Arc::new(sta_content::fake::db().with_formations(formations));
    for mode in [MoveMode::Formation, MoveMode::Group] {
        let mut sim = sim_with(db.clone());
        let a = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(0), v(-50, 0), (Fixed::ZERO, Fixed::ONE)).unwrap();
        let b = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(0), v(50, 0), (Fixed::ZERO, Fixed::ONE)).unwrap();
        let dest = v(0, 1500);
        sim.step(&[Command {
            player: PlayerId(0),
            seq: 0,
            kind: CommandKind::Order(Order::Move { units: vec![a, b], to: dest, queue: false, mode: Some(mode) }),
        }]);
        let g = sim.group_of(a).expect("group formed");
        let leader_target = sim.unit(g.leader).unwrap().target.expect("leader has target");
        assert_eq!(leader_target.z, dest.z, "{mode:?}: taken slots centred on dest.z, not shifted by -4 spacings");
        let follower = g.members.iter().find(|m| m.entity != g.leader).unwrap().entity;
        assert_ne!(sim.unit(follower).unwrap().target, Some(leader_target), "{mode:?}: follower keeps relative offset");
    }
}

#[test]
fn built_in_formation_kinds_round_trip_and_plan_through_content_slots() {
    use sta_content::BuiltIn;
    use sta_sim::group::{
        BuiltInFormation, GroupFormation, built_in_formation_kind,
        decode_built_in_formation_kind,
    };

    let db = Arc::new(sta_content::fake::db_with_formations());
    for (built, expected_tag) in [
        (BuiltIn::X, BuiltInFormation::X),
        (BuiltIn::Cross, BuiltInFormation::Cross),
        (BuiltIn::Sheet, BuiltInFormation::Sheet),
    ] {
        let kind = built_in_formation_kind(built);
        assert_eq!(decode_built_in_formation_kind(kind), Some(built));

        let mut sim = sim_with(db.clone());
        let a = spawn(&mut sim, "fx_cruiser", 0, v(-80, 0), (Fixed::ZERO, Fixed::ONE));
        let b = spawn(&mut sim, "fx_cruiser", 0, v(0, 0), (Fixed::ZERO, Fixed::ONE));
        let c = spawn(&mut sim, "fx_cruiser", 0, v(80, 0), (Fixed::ZERO, Fixed::ONE));
        let d = spawn(&mut sim, "fx_cruiser", 0, v(160, 0), (Fixed::ZERO, Fixed::ONE));
        let units = vec![a, b, c, d];
        sim.step(&[
            order(0, Order::Formation { units: units.clone(), kind }),
            mv(1, &units, v(0, 2000), Some(MoveMode::Formation)),
        ]);
        let g = sim.group_of(a).expect("group formed");
        assert_eq!(g.formation, GroupFormation::BuiltIn(expected_tag));
        let offsets: Vec<_> = g.members.iter().map(|m| m.offset).collect();
        assert!(offsets.iter().any(|&o| o != Vec3::ZERO), "{built:?}: members spread into slots");

        let snap = sim.snapshot();
        let restored = Sim::from_snapshot(&snap, Some(db.clone())).expect("snapshot round-trips");
        assert_eq!(restored.group_of(a).unwrap().formation, GroupFormation::BuiltIn(expected_tag));
    }

    // Without formation files, built-in kinds 4..=6 are rejected by formation_kind_valid.
    let no_frm_db = Arc::new(sta_content::fake::db());
    let mut sim = sim_with(no_frm_db);
    let a = spawn(&mut sim, "fx_cruiser", 0, v(-40, 0), (Fixed::ZERO, Fixed::ONE));
    let b = spawn(&mut sim, "fx_cruiser", 0, v(40, 0), (Fixed::ZERO, Fixed::ONE));
    sim.step(&[
        order(0, Order::Formation { units: vec![a, b], kind: built_in_formation_kind(BuiltIn::X) }),
        mv(1, &[a, b], v(0, 2000), Some(MoveMode::Formation)),
    ]);
    assert_eq!(
        sim.group_of(a).unwrap().formation,
        GroupFormation::Fallback(sta_sim::movement::FORM_NONE)
    );
}
