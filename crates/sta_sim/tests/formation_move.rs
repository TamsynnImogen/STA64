//! SIM-77 (ADR 0011 G5, G6, G8, G10): formation move and the group's route.
//!
//! Authored data only (`fake::db()`, `fake::db_with_formations()`, and synthetic
//! unit/map definitions built in code; no game files, ADR 0003). Evidence grade
//! of the group rules: read from the executable, static, not measured (TOOL-26);
//! the leader's largest-body-radius grid choice is STA64's.

use std::sync::Arc;

use sta_content::{ContentDb, MapDef, MoveStats, Profile, Rules, UnitDef};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};
use sta_sim::command::{Command, CommandKind, MoveMode, Order};
use sta_sim::group::rotate_offset;
use sta_sim::movement::FORM_LINE;
use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use sta_sim::snapshot::FORMAT_VERSION;
use sta_sim::{Sim, SimEvent, WorldSource};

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

fn sim_with(db: Arc<ContentDb>) -> Sim {
    Sim::from_setup(&GameSetup {
        seed: 17,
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

/// Authored Armada II content with a large ship (radius 120), small escorts
/// (radius 25), and a planet obstacle (radius 300).
fn authored_a2_db() -> Arc<ContentDb> {
    let base = sta_content::fake::db_with_formations();
    let mut b = ContentDb::builder()
        .profile(Profile::Sta2Classic)
        .features(Profile::Sta2Classic.features());
    for w in base.weapons() {
        b = b.weapon(w.clone());
    }
    for u in base.units() {
        let mut u = u.clone();
        if u.odf == "fx_moon" {
            u.radius = fx(300);
        }
        b = b.unit(u);
    }

    let mut heavy = UnitDef::new("fx_heavy", "craft");
    heavy.race = "fx".into();
    heavy.movement = MoveStats::from_f32(160.0, 1.5, 1.5, 1.2, 0.3);
    heavy.hull = fx(1000);
    heavy.radius = fx(120);
    heavy.stats.ship_type = Some("a".into());

    let mut light = UnitDef::new("fx_light", "craft");
    light.race = "fx".into();
    light.movement = MoveStats::from_f32(160.0, 1.5, 1.5, 1.2, 0.3);
    light.hull = fx(300);
    light.radius = fx(25);
    light.stats.ship_type = Some("b".into());

    let mut db = b.unit(heavy).unit(light).build().expect("builds");
    db = db.with_formations(base.formations().clone());
    db = db.with_rules(Rules::default());
    Arc::new(db)
}

#[test]
fn mixed_group_passes_planet_on_leaders_side_without_entering_solid() {
    let db = authored_a2_db();
    let mut sim = sim_with(db);
    let ahead = (Fixed::ZERO, Fixed::ONE);

    // Planet sits squarely across the dividing line at (0, 1500), radius 300.
    let planet = spawn(&mut sim, "fx_moon", 1, v(0, 1500), ahead);
    let planet_pos = sim.unit(planet).unwrap().pos;

    // Heavy leader slightly to the right (+40) and two light followers to the left (-200, -100)
    // that on their own would pass on the negative-X side of the planet.
    let leader = spawn(&mut sim, "fx_heavy", 0, v(40, 0), ahead);
    let f1 = spawn(&mut sim, "fx_light", 0, v(-200, -50), ahead);
    let f2 = spawn(&mut sim, "fx_light", 0, v(-100, -50), ahead);

    sim.step(&[mv(0, &[leader, f1, f2], v(0, 3000), Some(MoveMode::Formation))]);
    let g = sim.group_of(leader).expect("group exists");
    assert_eq!(g.leader, leader);

    let mut leader_side: Option<bool> = None;
    let mut f1_side: Option<bool> = None;
    let mut f2_side: Option<bool> = None;

    for _ in 0..1200 {
        sim.step(&[]);
        for &id in &[leader, f1, f2] {
            let u = sim.unit(id).unwrap();
            let d = dist_xz(u.pos, planet_pos);
            // fx_moon solid radius is 3/4 * 300 = 225; unit body_radius is 18.75..90.
            assert!(d >= 225.0, "unit {id:?} entered planet solid: dist={d}");
            if (u.pos.z - planet_pos.z).abs() < fx(100) {
                let side = u.pos.x >= planet_pos.x;
                if id == leader {
                    leader_side.get_or_insert(side);
                } else if id == f1 {
                    f1_side.get_or_insert(side);
                } else {
                    f2_side.get_or_insert(side);
                }
            }
        }
        if [leader, f1, f2].iter().all(|&id| sim.unit(id).unwrap().target.is_none()) {
            break;
        }
    }

    let ls = leader_side.expect("leader passed planet");
    assert_eq!(f1_side, Some(ls), "follower 1 must pass on leader's side");
    assert_eq!(f2_side, Some(ls), "follower 2 must pass on leader's side");
}

#[test]
fn leader_plans_on_largest_body_radius_in_group() {
    let db = authored_a2_db();
    let mut sim = sim_with(db);
    let ahead = (Fixed::ZERO, Fixed::ONE);

    // Two planets whose solid radii are 225 (3/4 * 300), placed at -280 and +280
    // (gap centre-to-half = 280): light (body ~19, 225+19=244 < 280) fits through,
    // heavy (body ~90, 225+90=315 > 280) cannot.
    // Leader is a light craft, follower is heavy: the leader must still plan with the heavy's radius
    // and route the whole group around the outside.
    let _p_left = spawn(&mut sim, "fx_moon", 1, v(-280, 1500), ahead);
    let _p_right = spawn(&mut sim, "fx_moon", 1, v(280, 1500), ahead);

    // Put heavy in a lower-priority slot so light leads (FxBox slot 0 prefers 'b' if we order,
    // or use BuiltIn::Sheet / Fallback where lowest EntityId leads: spawn light first).
    let light_leader = spawn(&mut sim, "fx_light", 0, v(0, 0), ahead);
    let heavy_follower = spawn(&mut sim, "fx_heavy", 0, v(0, -100), ahead);
    sim.step(&[
        order(0, Order::Formation { units: vec![light_leader, heavy_follower], kind: FORM_LINE }),
        mv(1, &[light_leader, heavy_follower], v(0, 3000), Some(MoveMode::Formation)),
    ]);
    assert_eq!(sim.group_of(light_leader).unwrap().leader, light_leader);

    let mut crossed_gap = false;
    for _ in 0..1200 {
        sim.step(&[]);
        let lp = sim.unit(light_leader).unwrap().pos;
        if (lp.z - fx(1500)).abs() < fx(100) && lp.x.abs() < fx(280) {
            crossed_gap = true;
        }
        if sim.unit(light_leader).unwrap().target.is_none()
            && sim.unit(heavy_follower).unwrap().target.is_none()
        {
            break;
        }
    }
    assert!(!crossed_gap, "group must route around the narrow gap because of heavy member");
    assert!(sim.unit(light_leader).unwrap().pos.z > fx(2500));
    assert!(sim.unit(heavy_follower).unwrap().pos.z > fx(2500));
}

#[test]
fn straight_leg_slot_error_and_arrival_on_last_waypoint_plus_offsets() {
    let db = authored_a2_db();
    let mut sim = sim_with(db);
    let ahead = (Fixed::ZERO, Fixed::ONE);

    // Spawn in FORM_LINE order (-60, 0, +60) so slots start aligned without crossing.
    let a = spawn(&mut sim, "fx_light", 0, v(-60, 0), ahead);
    let b = spawn(&mut sim, "fx_light", 0, v(0, 0), ahead);
    let c = spawn(&mut sim, "fx_light", 0, v(60, 0), ahead);

    sim.step(&[
        order(0, Order::Formation { units: vec![a, b, c], kind: FORM_LINE }),
        mv(1, &[a, b, c], v(0, 3000), Some(MoveMode::Formation)),
    ]);
    let view = sim.view();
    assert_eq!(view.attrs.group_targets.len(), 3, "view exposes assigned slot targets");
    assert_ne!(view.attrs.group_targets[0].1, view.attrs.group_targets[1].1);
    let g = sim.group_of(a).unwrap().clone();
    let off_b = g.offset_from_leader(b).unwrap();
    let off_c = g.offset_from_leader(c).unwrap();

    // After settling into straight-leg cruise (tick 180), slot error is small.
    for _ in 0..180 {
        sim.step(&[]);
    }
    let lu = sim.unit(g.leader).unwrap();
    let exp_b = Vec3 {
        x: lu.pos.x + rotate_offset(off_b, lu.heading).x,
        y: lu.pos.y,
        z: lu.pos.z + rotate_offset(off_b, lu.heading).z,
    };
    let exp_c = Vec3 {
        x: lu.pos.x + rotate_offset(off_c, lu.heading).x,
        y: lu.pos.y,
        z: lu.pos.z + rotate_offset(off_c, lu.heading).z,
    };
    assert!(dist_xz(sim.unit(b).unwrap().pos, exp_b) < 25.0);
    assert!(dist_xz(sim.unit(c).unwrap().pos, exp_c) < 25.0);

    // Run to arrival: every unit arrives at leader's last waypoint + rotated offset.
    for _ in 0..1200 {
        sim.step(&[]);
        if [a, b, c].iter().all(|&id| sim.unit(id).unwrap().target.is_none()) {
            break;
        }
    }
    let lu = sim.unit(g.leader).unwrap();
    assert_eq!(lu.target, None);
    let final_b = Vec3 {
        x: lu.pos.x + rotate_offset(off_b, lu.heading).x,
        y: lu.pos.y,
        z: lu.pos.z + rotate_offset(off_b, lu.heading).z,
    };
    let final_c = Vec3 {
        x: lu.pos.x + rotate_offset(off_c, lu.heading).x,
        y: lu.pos.y,
        z: lu.pos.z + rotate_offset(off_c, lu.heading).z,
    };
    assert!(dist_xz(sim.unit(b).unwrap().pos, final_b) < 10.0);
    assert!(dist_xz(sim.unit(c).unwrap().pos, final_c) < 10.0);
}

#[test]
fn slots_rotate_with_leader_through_120_degree_turn() {
    let db = authored_a2_db();
    let mut sim = sim_with(db);
    let ahead = (Fixed::ZERO, Fixed::ONE);

    let a = spawn(&mut sim, "fx_light", 0, v(0, 0), ahead);
    let b = spawn(&mut sim, "fx_light", 0, v(60, 0), ahead);

    sim.step(&[
        order(0, Order::Formation { units: vec![a, b], kind: FORM_LINE }),
        // 120-degree turn from +Z: direction (-sqrt(3)/2, -1/2) -> (-2600, -1500)
        mv(1, &[a, b], v(-2600, -1500), Some(MoveMode::Formation)),
    ]);
    let g = sim.group_of(a).unwrap().clone();
    let off_b = g.offset_from_leader(b).unwrap();

    for _ in 0..900 {
        sim.step(&[]);
        if sim.unit(a).unwrap().target.is_none() && sim.unit(b).unwrap().target.is_none() {
            break;
        }
    }
    let lu = sim.unit(g.leader).unwrap();
    // Leader turned ~120 degrees (heading.z < 0, heading.x < 0).
    assert!(lu.heading.0 < Fixed::ZERO && lu.heading.1 < Fixed::ZERO, "heading {:?}", lu.heading);
    let rot = rotate_offset(off_b, lu.heading);
    let exp_b = Vec3 { x: lu.pos.x + rot.x, y: lu.pos.y, z: lu.pos.z + rot.z };
    assert!(dist_xz(sim.unit(b).unwrap().pos, exp_b) < 10.0);
}

#[test]
fn boxed_in_follower_plans_alone_after_g6_ticks_and_rejoins() {
    let db = authored_a2_db();
    let mut sim = sim_with(db);
    let ahead = (Fixed::ZERO, Fixed::ONE);

    // Box the follower in on the front (+Z) and both sides (-X, +X) with a deep
    // U-shape of planets (open only toward -Z), so SIM-21's single-obstacle
    // steering cannot escape the pocket and makes < 100 progress for 8s (240 ticks).
    let _front = spawn(&mut sim, "fx_moon", 1, v(0, 0), ahead);
    let _left_1 = spawn(&mut sim, "fx_moon", 1, v(-280, -300), ahead);
    let _right_1 = spawn(&mut sim, "fx_moon", 1, v(280, -300), ahead);
    let _left_2 = spawn(&mut sim, "fx_moon", 1, v(-280, -700), ahead);
    let _right_2 = spawn(&mut sim, "fx_moon", 1, v(280, -700), ahead);
    let leader = spawn(&mut sim, "fx_light", 0, v(0, 800), ahead);
    let follower = spawn(&mut sim, "fx_light", 0, v(0, -350), ahead);

    sim.step(&[
        order(0, Order::Formation { units: vec![leader, follower], kind: FORM_LINE }),
        mv(1, &[leader, follower], v(0, 3000), Some(MoveMode::Formation)),
    ]);
    assert_eq!(sim.group_of(follower).unwrap().members.len(), 2);
    assert!(sim.group_of(follower).unwrap().member(follower).unwrap().state.solo_target.is_none());

    // Step up to 230 ticks (< 8s * 30 = 240 ticks): solo_target must still be None.
    for _ in 0..230 {
        sim.step(&[]);
    }
    let m_mid = sim.group_of(follower).unwrap().member(follower).unwrap().clone();
    assert!(m_mid.state.solo_target.is_none(), "must not trigger before 8s");
    assert!(m_mid.state.far_ticks > 0, "far watch should be counting");

    // Step another 40 ticks (past 240 ticks): follower enters G6 solo-plan mode.
    let mut triggered = false;
    for _ in 0..40 {
        sim.step(&[]);
        if let Some(g) = sim.group_of(follower)
            && g.member(follower).is_some_and(|m| m.state.solo_target.is_some())
        {
            triggered = true;
            break;
        }
    }
    assert!(triggered, "boxed-in follower should enter G6 solo-plan mode after 8s");

    // Continue stepping: follower plans around the planet and rejoins (solo_target clears).
    let mut rejoined = false;
    for _ in 0..1800 {
        sim.step(&[]);
        if let Some(g) = sim.group_of(follower) {
            if g.member(follower).is_some_and(|m| m.state.solo_target.is_none()) {
                rejoined = true;
                break;
            }
        } else {
            // Group dissolved once 75% arrived at destination.
            rejoined = true;
            break;
        }
    }
    assert!(rejoined, "follower should navigate around planet and rejoin");
}

#[test]
fn group_dissolves_at_75_percent_within_700_of_destination() {
    let ahead = (Fixed::ZERO, Fixed::ONE);

    // Put all 4 within 1200 of each other so they form 1 cluster, ordered to (0, 2000):
    // a, b, c near (0, 1100) -> reach within 700 of (0, 2000) before d (at (0, 200)).
    let mut sim = sim_with(authored_a2_db());
    let a = spawn(&mut sim, "fx_light", 0, v(0, 1100), ahead);
    let b = spawn(&mut sim, "fx_light", 0, v(60, 1100), ahead);
    let c = spawn(&mut sim, "fx_light", 0, v(-60, 1100), ahead);
    let d = spawn(&mut sim, "fx_light", 0, v(0, 200), ahead);
    sim.step(&[mv(0, &[a, b, c, d], v(0, 2000), Some(MoveMode::Formation))]);
    assert_eq!(sim.groups().len(), 1);

    // Run until group dissolves and check that at least 3 of 4 (75%) are within 700 of (0, 2000).
    let mut dissolved_at = None;
    for t in 1..=600 {
        sim.step(&[]);
        if sim.groups().is_empty() {
            dissolved_at = Some(t);
            break;
        }
        let near = [a, b, c, d]
            .iter()
            .filter(|&&id| dist_xz(sim.unit(id).unwrap().pos, v(0, 2000)) <= 700.0)
            .count();
        assert!(near < 3, "group should have dissolved once 3/4 (75%) were within 700");
    }
    assert!(dissolved_at.is_some(), "group must dissolve at 75% within 700");
    let near = [a, b, c, d]
        .iter()
        .filter(|&&id| dist_xz(sim.unit(id).unwrap().pos, v(0, 2000)) <= 700.0)
        .count();
    assert!(near >= 3);
}

#[test]
fn mid_route_snapshot_preserves_determinism() {
    let db = authored_a2_db();
    let mut sim = sim_with(Arc::clone(&db));
    let ahead = (Fixed::ZERO, Fixed::ONE);

    let _planet = spawn(&mut sim, "fx_moon", 1, v(0, 1500), ahead);
    let a = spawn(&mut sim, "fx_heavy", 0, v(40, 0), ahead);
    let b = spawn(&mut sim, "fx_light", 0, v(-100, -50), ahead);

    sim.step(&[mv(0, &[a, b], v(0, 3000), Some(MoveMode::Formation))]);
    for _ in 0..80 {
        sim.step(&[]);
    }

    // Format 61 round trip mid-route continues on exact same digests.
    let bytes = sim.snapshot();
    assert_eq!(u16::from_le_bytes([bytes[4], bytes[5]]), FORMAT_VERSION);
    let mut loaded = Sim::from_snapshot(&bytes, Some(Arc::clone(&db))).expect("loads format 61");
    assert_eq!(loaded.digest(), sim.digest());
    for tick in 0..60 {
        let x = sim.step(&[]);
        let y = loaded.step(&[]);
        assert_eq!(x.view.digest, y.view.digest, "tick {tick}");
    }
}

#[test]
fn leader_held_short_of_destination_keeps_followers_in_formation_past_window() {
    let db = authored_a2_db();
    let mut sim = sim_with(db);
    let ahead = (Fixed::ZERO, Fixed::ONE);

    // Place a large planet directly ahead of the leader while the destination is
    // far beyond (0, 5000). `route_orders` gives the leader a near aim point
    // around the planet; because the G6 watch measures against that live slot
    // point (not the far final destination), followers stay in formation past
    // the 8s (240-tick) window.
    let _planet = spawn(&mut sim, "fx_moon", 1, v(0, 600), ahead);
    let leader = spawn(&mut sim, "fx_light", 0, v(-30, 0), ahead);
    let follower = spawn(&mut sim, "fx_light", 0, v(30, 0), ahead);
    sim.step(&[
        order(0, Order::Formation { units: vec![leader, follower], kind: FORM_LINE }),
        mv(1, &[leader, follower], v(0, 5000), Some(MoveMode::Formation)),
    ]);
    for _ in 0..260 {
        sim.step(&[]);
        let g = sim.group_of(follower).expect("group still active");
        let m = g.member(follower).unwrap();
        assert!(m.state.solo_target.is_none(), "follower must not trigger G6 while on its live slot");
    }
}

#[test]
fn eight_line_eight_column_and_six_bunch_arrive_without_crossing() {
    let db = authored_a2_db();
    let ahead = (Fixed::ZERO, Fixed::ONE);

    // 1. Line abreast of 8 ordered straight ahead.
    let mut sim = sim_with(Arc::clone(&db));
    let line: Vec<_> = (0..8).map(|i| spawn(&mut sim, "fx_light", 0, v((i - 4) * 100, 0), ahead)).collect();
    sim.step(&[
        order(0, Order::Formation { units: line.clone(), kind: FORM_LINE }),
        mv(1, &line, v(0, 2000), Some(MoveMode::Formation)),
    ]);
    for _ in 0..600 {
        sim.step(&[]);
        for i in 0..line.len() {
            for j in (i + 1)..line.len() {
                let d = dist_xz(sim.unit(line[i]).unwrap().pos, sim.unit(line[j]).unwrap().pos);
                assert!(d > 30.0, "line pair ({i},{j}) too close: {d}");
            }
        }
    }

    // 2. Column of 8 ordered straight ahead.
    let mut sim = sim_with(Arc::clone(&db));
    let col: Vec<_> = (0..8).map(|i| spawn(&mut sim, "fx_light", 0, v(0, (4 - i) * 100), ahead)).collect();
    sim.step(&[
        order(0, Order::Formation { units: col.clone(), kind: sta_sim::movement::FORM_COLUMN }),
        mv(1, &col, v(0, 2000), Some(MoveMode::Formation)),
    ]);
    for _ in 0..600 {
        sim.step(&[]);
        for i in 0..col.len() {
            for j in (i + 1)..col.len() {
                let d = dist_xz(sim.unit(col[i]).unwrap().pos, sim.unit(col[j]).unwrap().pos);
                assert!(d > 30.0, "column pair ({i},{j}) too close: {d}");
            }
        }
    }

    // 3. Tight bunch of 6 ordered straight ahead with default formation: arrives cleanly.
    let mut sim = sim_with(db);
    let bunch: Vec<_> = (0..6)
        .map(|i| spawn(&mut sim, "fx_light", 0, v((i % 3) * 100 - 100, (i / 3) * 100), ahead))
        .collect();
    sim.step(&[mv(0, &bunch, v(0, 2000), Some(MoveMode::Formation))]);
    for _ in 0..600 {
        sim.step(&[]);
    }
    for &id in &bunch {
        assert!(sim.unit(id).unwrap().pos.z > fx(1700), "bunch member {id:?} arrived");
    }
}

/// Four escorts under way in one group on `profile`, the leader first, and a friend and an enemy off the course.
fn group_under_way(profile: Profile, mode: MoveMode) -> (Sim, Vec<EntityId>, [EntityId; 2]) {
    let base = authored_a2_db();
    let mut b = ContentDb::builder().profile(profile).features(profile.features());
    for w in base.weapons() {
        b = b.weapon(w.clone());
    }
    let armed = base.units().find(|u| u.odf == "fx_frigate").expect("an armed class").hardpoints.clone();
    for u in base.units() {
        let mut u = u.clone();
        if u.odf == "fx_light" {
            u.hardpoints = armed.clone();
            u.sensor = fx(20_000);
        }
        b = b.unit(u);
    }
    let db = b.build().expect("builds").with_formations(base.formations().clone()).with_rules(Rules::default());
    let mut sim = sim_with(Arc::new(db));
    let ahead = (Fixed::ZERO, Fixed::ONE);
    let mut ids: Vec<EntityId> = (0..4).map(|i| spawn(&mut sim, "fx_light", 0, v(i * 100, 0), ahead)).collect();
    let others = [spawn(&mut sim, "fx_light", 0, v(-6000, 0), ahead), spawn(&mut sim, "fx_light", 1, v(-6000, -5000), ahead)];
    sim.step(&[mv(0, &ids, OLD_GOAL, Some(mode))]);
    for _ in 0..30 {
        sim.step(&[]);
    }
    let group = sim.group_of(ids[0]).expect("one group").clone();
    assert_eq!(group.members.len(), 4, "{profile:?}");
    ids.sort_by_key(|&id| (id != group.leader, id));
    (sim, ids, others)
}

const OLD_GOAL: Vec3 = Vec3 { x: Fixed::ZERO, y: Fixed::ZERO, z: Fixed::from_int(7000) };

/// Whether `id` is on its way to its place at the old goal.
fn flies_on(sim: &Sim, id: EntityId) -> bool {
    sim.unit(id).unwrap().target.is_some_and(|to| dist_xz(to, OLD_GOAL) < 1500.0)
}

/// An order for these units, given a friend, an enemy and a place.
type MakeOrder = fn(Vec<EntityId>, [EntityId; 2], Vec3) -> Order;

/// An order given to a whole group ends the old move for every craft: none is handed the old
/// destination as the next leader. A player's order and a script's, in both move modes.
#[test]
fn an_order_to_the_whole_group_ends_its_move_for_every_craft() {
    let goal = v(-3000, -3000);
    for profile in Profile::ALL {
        for mode in [MoveMode::Formation, MoveMode::Group] {
            for by_script in [false, true] {
                let orders: [MakeOrder; 8] = [
                    |units, _, _| Order::Stop { units },
                    |units, _, _| Order::StandDown { units },
                    |units, _, to| Order::Move { units, to, queue: false, mode: None },
                    |units, _, to| Order::Patrol { units, points: vec![to, Vec3::ZERO] },
                    |units, [_, target], _| Order::Attack { units, target },
                    |units, [ward, _], _| Order::Guard { units, ward },
                    |units, _, _| Order::SearchAndDestroy { units },
                    |units, _, _| Order::Scout { units },
                ];
                for make in orders {
                    let (mut sim, ids, others) = group_under_way(profile, mode);
                    let given = make(ids.clone(), others, goal);
                    // Only the Armada I family knows the order to stand down.
                    if matches!(given, Order::StandDown { .. }) && !profile.features().a1_compat {
                        continue;
                    }
                    let what = format!("{profile:?} {mode:?}, script {by_script}: {given:?}");
                    let stop = matches!(given, Order::Stop { .. });
                    let kind = if by_script { CommandKind::ScriptOrder(given) } else { CommandKind::Order(given) };
                    let out = sim.step(&[Command { player: PlayerId(0), seq: 1, kind }]);
                    assert!(!out.events.iter().any(|e| matches!(e, SimEvent::Rejected { .. })), "{what}: taken");
                    // The course of an attack is set by its approach, some ticks after the order.
                    for _ in 0..30 {
                        sim.step(&[]);
                    }
                    for &id in &ids {
                        assert!(!flies_on(&sim, id), "{what}");
                    }
                    if stop {
                        for _ in 0..200 {
                            sim.step(&[]);
                        }
                        for &id in &ids {
                            let unit = sim.unit(id).unwrap();
                            assert!(unit.target.is_none() && unit.speed == Fixed::ZERO, "{what}: at rest");
                        }
                    }
                }
            }
        }
    }
}

/// When the leader and the ship next in line are stopped, the others fly on under a new leader.
#[test]
fn the_rest_of_a_group_flies_on_when_some_are_stopped() {
    for profile in Profile::ALL {
        for mode in [MoveMode::Formation, MoveMode::Group] {
            // The next in line: who leads when only the leader is stopped, in a run of its own.
            let (mut sim, ids, _) = group_under_way(profile, mode);
            sim.step(&[order(1, Order::Stop { units: vec![ids[0]] })]);
            let next = sim.group_of(ids[1]).expect("the rest stay a group").leader;
            assert_ne!(next, ids[0], "{profile:?} {mode:?}");

            let (mut sim, ids, _) = group_under_way(profile, mode);
            let stopped = [ids[0], next];
            let others: Vec<EntityId> = ids.iter().copied().filter(|id| !stopped.contains(id)).collect();
            sim.step(&[order(1, Order::Stop { units: stopped.to_vec() })]);
            for _ in 0..60 {
                sim.step(&[]);
            }
            for id in stopped {
                assert_eq!(sim.unit(id).unwrap().target, None, "{profile:?} {mode:?}: stopped");
            }
            let leader = sim.group_of(others[0]).expect("the rest stay a group").leader;
            assert!(others.contains(&leader), "{profile:?} {mode:?}");
            for &id in &others {
                assert!(flies_on(&sim, id), "{profile:?} {mode:?}: flies on");
            }
        }
    }
}
