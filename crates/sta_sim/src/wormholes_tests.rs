//! LUA-17: a craft ordered onto a gate comes out of its partner (Armada I pairing); the Armada II
//! family's interim step travels on maps with exactly two gates.

use crate::command::{Command, CommandKind, Order};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{EntityId, Fixed, PlayerId, Sim, TeamId, Vec3, WorldSource};
use sta_content::{ContentDb, UnitDef};
use std::sync::Arc;

/// `a1`: Armada I pairing; otherwise the Armada II family (the Fo4 profile).
fn db(a1: bool) -> Arc<ContentDb> {
    db_of(if a1 { sta_content::Profile::Native } else { sta_content::Profile::Fo4 }, a1)
}

fn db_of(profile: sta_content::Profile, a1: bool) -> Arc<ContentDb> {
    let fake = sta_content::fake::db();
    let mut features = fake.features().clone();
    features.a1_compat = a1;
    let mut b = ContentDb::builder().profile(profile).features(features);
    for w in fake.weapons().cloned() {
        b = b.weapon(w);
    }
    for u in fake.units().cloned() {
        // A copy of the cruiser with `borgPhysics`.
        if a1 && u.odf == "fx_cruiser" {
            let mut cube = u.clone();
            cube.odf = "fx_cube".into();
            cube.a1_borg = Some(sta_content::A1Borg { max_rotation_speed: Fixed::ONE, rotation_acceleration: Fixed::ONE, rotation_stiffness: Fixed::ONE, too_slow_to_turn: Fixed::ONE });
            b = b.unit(cube);
        }
        b = b.unit(u);
    }
    b = b.unit(if a1 || profile == sta_content::Profile::Sta2Classic { gate_def() } else { UnitDef::new("fx_gate", "wormhole_obj") });
    Arc::new(b.build().unwrap())
}

/// A gate with transit keys of its own (authored values, not a stock file's).
fn gate_def() -> UnitDef {
    let mut gate = UnitDef::new("fx_gate", "wormhole_obj");
    let f = |v: f64| Some(Fixed::from_f64(v));
    gate.wormhole_transit = sta_content::WormholeTransitDef {
        animation_time: f(1.0),
        closed_scale: f(0.5),
        open_scale: f(2.0),
        speed_effect_range: f(60.0),
        max_speed_factor: f(3.0),
        scale_effect_range: f(60.0),
        max_scale_factor: f(1.5),
        move_below_combat_area: None,
        expire_on_close: false,
    };
    gate.stats.distance_below_grid = Some(Fixed::from_int(30));
    gate
}

fn v(x: i32, z: i32) -> Vec3 {
    Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::from_int(z) }
}

/// Gates at (1000, 0) and (5000, 5000), a third unpaired one at (-3000, 0), a cruiser of seat 1
/// at the origin and one passing by.
fn world(db: &Arc<ContentDb>) -> (Sim, EntityId, EntityId) {
    let seat = PlayerSetup { id: PlayerId(1), team: TeamId(1), race: "fx".into(), control: Control::Idle };
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 3,
        map: Arc::new(sta_content::MapDef::empty()),
        content: Arc::clone(db),
        players: vec![seat],
        options: GameOptions::default(),
    });
    let gate = db.key("fx_gate").unwrap();
    let cruiser = db.key("fx_cruiser").unwrap();
    let h = (Fixed::ONE, Fixed::ZERO);
    sim.spawn_def(gate, PlayerId(255), v(1000, 0), h).unwrap();
    sim.spawn_def(gate, PlayerId(255), v(5000, 5000), h).unwrap();
    sim.spawn_def(gate, PlayerId(255), v(-3000, 0), h).unwrap();
    let a = sim.spawn_def(cruiser, PlayerId(1), v(0, 0), h).unwrap();
    let b = sim.spawn_def(cruiser, PlayerId(1), v(0, 300), h).unwrap();
    (sim, a, b)
}

/// Armada II-family scene: the map file places `gates` (labelled, in order) and a script adds
/// `scripted` (unlabelled); a cruiser `a` of seat 1 at the origin and `b` 300 north of it.
fn world_of(db: &Arc<ContentDb>, gates: &[(i32, i32)], scripted: &[(i32, i32)]) -> (Sim, EntityId, EntityId) {
    let mut map = sta_content::MapDef::empty();
    let h = (Fixed::ONE, Fixed::ZERO);
    for (i, &(x, z)) in gates.iter().enumerate() {
        map.objects.push(sta_content::MapObject { odf: "fx_gate".into(), owner: None, pos: v(x, z), heading: h, label: Some(format!("G{i}")), initial: None });
    }
    let seat = PlayerSetup { id: PlayerId(1), team: TeamId(1), race: "fx".into(), control: Control::Idle };
    let mut sim = Sim::from_setup(&GameSetup { seed: 3, map: Arc::new(map), content: Arc::clone(db), players: vec![seat], options: GameOptions::default() });
    let gate = db.key("fx_gate").unwrap();
    let cruiser = db.key("fx_cruiser").unwrap();
    for &(x, z) in scripted {
        sim.spawn_def(gate, PlayerId(255), v(x, z), h).unwrap();
    }
    let a = sim.spawn_def(cruiser, PlayerId(1), v(0, 0), h).unwrap();
    let b = sim.spawn_def(cruiser, PlayerId(1), v(0, 300), h).unwrap();
    (sim, a, b)
}

/// Two map gates at (1000, 0) and (5000, 5000).
fn world2(db: &Arc<ContentDb>) -> (Sim, EntityId, EntityId) {
    world_of(db, &[(1000, 0), (5000, 5000)], &[])
}

fn run(sim: &mut Sim, a: EntityId, b: EntityId) {
    let order = |seq, units, to| Command { player: PlayerId(1), seq, kind: CommandKind::Order(Order::Move { units, to, queue: false, mode: None }) };
    // `a` is sent onto the first gate; `b` flies past it to a point beyond.
    sim.step(&[order(1, vec![a], v(1000, 0)), order(2, vec![b], v(2000, 300))]);
    for _ in 0..30 * 30 {
        sim.step(&[]);
    }
}

/// Out of the gate at `(x, z)` along the Armada II exit spline: ahead of the centre by more than
/// the exit's least length (twice `ScaleEffectRange`, the default 50 here), not set down beside it.
fn out_of(p: (f32, f32), x: i32, z: i32) -> bool {
    let (dx, dz) = (p.0 - x as f32, p.1 - z as f32);
    let d2 = dx * dx + dz * dz;
    d2 > 99.0 * 99.0 && d2 < 400.0 * 400.0
}

fn pos(sim: &Sim, id: EntityId) -> (f32, f32) {
    let u = sim.units.get(id).unwrap();
    (u.pos.x.to_f32(), u.pos.z.to_f32())
}

#[test]
fn a_craft_ordered_onto_a_gate_comes_out_of_its_partner_at_rest() {
    let d = db(true);
    let (mut sim, a, b) = world(&d);
    run(&mut sim, a, b);
    let (x, z) = pos(&sim, a);
    assert!((x - 5000.0).abs() < 200.0 && (z - 5000.0).abs() < 200.0, "a at ({x}, {z})");
    let u = sim.units.get(a).unwrap();
    assert!(u.target.is_none() && u.speed == Fixed::ZERO, "idle after the exit");
    // A craft that only passes the gate is not taken.
    let (x, _) = pos(&sim, b);
    assert!(x > 1500.0, "b went on to x {x}");
}

#[test]
fn a_craft_ordered_onto_a_gate_in_the_armada_ii_family_comes_out_ahead_of_the_partner() {
    let d = db(false);
    let (mut sim, a, b) = world2(&d);
    run(&mut sim, a, b);
    let (x, z) = pos(&sim, a);
    assert!(out_of(pos(&sim, a), 5000, 5000), "a at ({x}, {z})");
    let u = sim.units.get(a).unwrap();
    assert!(u.target.is_none() && u.speed == Fixed::ZERO, "order consumed");
    assert!(pos(&sim, b).0 > 1500.0, "a craft only passing the gate does not travel");
}

#[test]
fn an_emerged_craft_stays_until_ordered_onto_the_gate_again() {
    let d = db(false);
    let (mut sim, a, b) = world2(&d);
    run(&mut sim, a, b);
    for _ in 0..30 * 20 {
        sim.step(&[]);
    }
    let (x, z) = pos(&sim, a);
    assert!(out_of((x, z), 5000, 5000), "no travel back by itself: ({x}, {z})");
    let back = Command { player: PlayerId(1), seq: 9, kind: CommandKind::Order(Order::Move { units: vec![a], to: v(5000, 5000), queue: false, mode: None }) };
    sim.step(&[back]);
    for _ in 0..30 * 30 {
        sim.step(&[]);
    }
    let (x, z) = pos(&sim, a);
    assert!(out_of((x, z), 1000, 0), "an explicit order sends it back: ({x}, {z})");
}

#[test]
fn a_group_ordered_onto_one_gate_all_emerge_and_the_separation_spreads_them() {
    let d = db(false);
    let (mut sim, _, _) = world2(&d);
    let cruiser = d.key("fx_cruiser").unwrap();
    let h = (Fixed::ONE, Fixed::ZERO);
    let ids: Vec<EntityId> = (0..3).map(|i| sim.spawn_def(cruiser, PlayerId(1), v(0, 100 * i), h).unwrap()).collect();
    let order = Command { player: PlayerId(1), seq: 1, kind: CommandKind::Order(Order::Move { units: ids.clone(), to: v(1000, 0), queue: false, mode: None }) };
    sim.step(&[order]);
    for _ in 0..30 * 40 {
        sim.step(&[]);
    }
    let at: Vec<(f32, f32)> = ids.iter().map(|&i| pos(&sim, i)).collect();
    for &(x, z) in &at {
        assert!((x - 5000.0).abs() < 450.0 && (z - 5000.0).abs() < 450.0, "emerged near the partner: ({x}, {z})");
    }
    let apart = |p: (f32, f32), q: (f32, f32)| (p.0 - q.0).abs() + (p.1 - q.1).abs();
    eprintln!("group at {at:?}");
    assert!(apart(at[0], at[1]) > 1.0 && apart(at[1], at[2]) > 1.0 && apart(at[0], at[2]) > 1.0, "{at:?}");
}

/// Order `a` onto (x, z) and let it run; where it ends.
fn send_a_onto(sim: &mut Sim, a: EntityId, x: i32, z: i32) -> (f32, f32) {
    let to = Command { player: PlayerId(1), seq: 1, kind: CommandKind::Order(Order::Move { units: vec![a], to: v(x, z), queue: false, mode: None }) };
    sim.step(&[to]);
    for _ in 0..30 * 60 {
        sim.step(&[]);
    }
    pos(sim, a)
}

#[test]
fn a_map_with_three_gates_pairs_nothing_in_the_armada_ii_family() {
    let d = db(false);
    let (mut sim, a, _) = world_of(&d, &[(1000, 0), (5000, 5000), (-3000, 0)], &[]);
    let (x, z) = send_a_onto(&mut sim, a, 1000, 0);
    assert!((x - 1000.0).abs() < 200.0 && z.abs() < 200.0, "no travel: ({x}, {z})");
    let (mut sim, a, _) = world_of(&d, &[(1000, 0)], &[]);
    let (x, z) = send_a_onto(&mut sim, a, 1000, 0);
    assert!((x - 1000.0).abs() < 200.0 && z.abs() < 200.0, "a lone gate does nothing: ({x}, {z})");
}

#[test]
fn a_script_added_third_gate_neither_joins_nor_breaks_the_pair() {
    let d = db(false);
    // The map's pair still works...
    let (mut sim, a, _) = world_of(&d, &[(1000, 0), (5000, 5000)], &[(-3000, 0)]);
    let (x, z) = send_a_onto(&mut sim, a, 1000, 0);
    assert!(out_of((x, z), 5000, 5000), "the pair works: ({x}, {z})");
    // ...and the script's gate goes nowhere.
    let (mut sim, a, _) = world_of(&d, &[(1000, 0), (5000, 5000)], &[(-3000, 0)]);
    let (x, z) = send_a_onto(&mut sim, a, -3000, 0);
    assert!((x + 3000.0).abs() < 200.0 && z.abs() < 200.0, "no travel into a script gate: ({x}, {z})");
}

#[test]
fn a_right_click_move_onto_a_gate_is_still_given_on_a_map_that_pairs_nothing() {
    let d = db(false);
    let (mut sim, _) = gate_world(&d);
    let cruiser = d.key("fx_cruiser").unwrap();
    let c = sim.spawn_def(cruiser, PlayerId(1), v(900, 0), (Fixed::ONE, Fixed::ZERO)).unwrap();
    let g0 = sim.labels.iter().find(|(_, l)| l.as_str() == "Gate0").map(|(id, _)| id).unwrap();
    let order = crate::context::context_order(Some(&d), &sim.view(), PlayerId(1), &[c], g0);
    assert_eq!(order, Some(Order::Move { units: vec![c], to: v(1000, 0), queue: false, mode: None }));
}

/// Whole-state digest after a craft of an Armada II-family scene went through a gate.
#[test]
fn a_travelling_craft_is_pinned_in_the_whole_state_digest() {
    let d = db(false);
    let (mut sim, a, b) = world2(&d);
    run(&mut sim, a, b);
    assert_eq!(sim.digest(), PINNED_TRAVEL_DIGEST, "{:#x}", sim.digest());
}
const PINNED_TRAVEL_DIGEST: u64 = 0xb9be_19cf_9b78_da80;

#[test]
fn the_same_run_gives_the_same_digest() {
    let d = db(true);
    let (mut one, a, b) = world(&d);
    run(&mut one, a, b);
    let (mut two, a, b) = world(&d);
    run(&mut two, a, b);
    assert_eq!(one.digest(), two.digest());
}

/// LUA-24: gates placed by a map are entities that missions find by label.
fn map_with_gates() -> sta_content::MapDef {
    let mut map = sta_content::MapDef::empty();
    let h = (Fixed::ONE, Fixed::ZERO);
    for (i, (x, z)) in [(1000, 0), (5000, 5000), (-3000, 0), (-3000, 4000)].into_iter().enumerate() {
        map.objects.push(sta_content::MapObject { odf: "fx_gate".into(), owner: None, pos: v(x, z), heading: h, label: Some(format!("Gate{i}")), initial: None });
    }
    map
}

fn gate_world(d: &Arc<ContentDb>) -> (Sim, Vec<EntityId>) {
    let seat = PlayerSetup { id: PlayerId(1), team: TeamId(1), race: "fx".into(), control: Control::Idle };
    let sim = Sim::from_setup(&GameSetup { seed: 3, map: Arc::new(map_with_gates()), content: Arc::clone(d), players: vec![seat], options: GameOptions::default() });
    let ids = (0..4).map(|i| sim.labels.iter().find(|(_, l)| l.as_str() == format!("Gate{i}")).map(|(id, _)| id).expect("label resolves")).collect();
    (sim, ids)
}

#[test]
fn map_gates_are_neutral_props_found_by_label() {
    let d = db(true);
    let (sim, ids) = gate_world(&d);
    for &id in &ids {
        let u = sim.units.get(id).unwrap();
        assert_eq!((u.kind, u.owner), (crate::world::EntityKind::Prop, crate::world::NEUTRAL));
    }
}

#[test]
fn an_explicit_attack_does_not_hurt_a_stock_shaped_gate() {
    // Stock wormhole ODFs carry no hull key (read from data), so the gate has hull 0. A gate ODF
    // with a hull would be destroyable by an explicit attack (tried; not in stock data).
    let d = db(true);
    let (mut sim, ids) = gate_world(&d);
    let cruiser = d.key("fx_cruiser").unwrap();
    let c = sim.spawn_def(cruiser, PlayerId(1), v(1100, 0), (Fixed::ONE, Fixed::ZERO)).unwrap();
    let hull = sim.units.get(ids[0]).unwrap().hull;
    assert_eq!(hull[1], Fixed::ZERO);
    let attack = Command { player: PlayerId(1), seq: 1, kind: CommandKind::Order(Order::Attack { units: vec![c], target: ids[0] }) };
    sim.step(&[attack]);
    for _ in 0..30 * 20 {
        sim.step(&[]);
    }
    assert_eq!(sim.units.get(ids[0]).map(|u| u.hull), Some(hull));
}

#[test]
fn map_gates_pair_in_map_order() {
    let d = db(true);
    let (sim, g) = gate_world(&d);
    assert_eq!(sim.gate_pairs(), [(g[0], g[1]), (g[1], g[0]), (g[2], g[3]), (g[3], g[2])]);
}

#[test]
fn a_right_click_on_a_gate_moves_the_mobile_units_onto_its_centre() {
    let d = db(false);
    let (mut sim, g) = gate_world(&d);
    let cruiser = d.key("fx_cruiser").unwrap();
    let c = sim.spawn_def(cruiser, PlayerId(1), v(900, 0), (Fixed::ONE, Fixed::ZERO)).unwrap();
    let view = sim.view();
    let order = crate::context::context_order(Some(&d), &view, PlayerId(1), &[c], g[0]);
    assert_eq!(order, Some(Order::Move { units: vec![c], to: v(1000, 0), queue: false, mode: None }));
    // Not a gate, not this rule.
    assert_eq!(crate::context::context_order(Some(&d), &view, PlayerId(1), &[c], c), None);
}

#[test]
fn nothing_travels_under_the_native_profile() {
    let d = db_of(sta_content::Profile::Native, false);
    let (mut sim, a, _) = world_of(&d, &[(1000, 0), (5000, 5000)], &[]);
    let (x, z) = send_a_onto(&mut sim, a, 1000, 0);
    assert!((x - 1000.0).abs() < 200.0 && z.abs() < 200.0, "gates move nothing under Native: ({x}, {z})");
}

#[test]
fn a_move_onto_an_emerged_craft_does_not_travel() {
    // A scripted goto onto a unit is the same move onto its position.
    let d = db(false);
    let (mut sim, a, b) = world2(&d);
    let (ax, az) = send_a_onto(&mut sim, a, 1000, 0);
    assert!(out_of((ax, az), 5000, 5000), "a emerged: ({ax}, {az})");
    let to = sim.units.get(a).unwrap().pos;
    let go = Command { player: PlayerId(1), seq: 5, kind: CommandKind::Order(Order::Move { units: vec![b], to, queue: false, mode: None }) };
    sim.step(&[go]);
    for _ in 0..30 * 90 {
        sim.step(&[]);
    }
    let (bx, bz) = pos(&sim, b);
    assert!((bx - 5000.0).abs() < 400.0 && (bz - 5000.0).abs() < 400.0, "b went to a and did not pass a gate: ({bx}, {bz})");
}

#[test]
fn two_map_gates_without_labels_do_not_pair() {
    // Gates are counted among the labelled map entities; an unlabelled map gate is not counted.
    let d = db(false);
    let mut map = sta_content::MapDef::empty();
    let h = (Fixed::ONE, Fixed::ZERO);
    for (x, z) in [(1000, 0), (5000, 5000)] {
        map.objects.push(sta_content::MapObject { odf: "fx_gate".into(), owner: None, pos: v(x, z), heading: h, label: None, initial: None });
    }
    let seat = PlayerSetup { id: PlayerId(1), team: TeamId(1), race: "fx".into(), control: Control::Idle };
    let mut sim = Sim::from_setup(&GameSetup { seed: 3, map: Arc::new(map), content: Arc::clone(&d), players: vec![seat], options: GameOptions::default() });
    let a = sim.spawn_def(d.key("fx_cruiser").unwrap(), PlayerId(1), v(0, 0), h).unwrap();
    let (x, z) = send_a_onto(&mut sim, a, 1000, 0);
    assert!((x - 1000.0).abs() < 200.0 && z.abs() < 200.0, "no travel: ({x}, {z})");
}

#[test]
fn a_craft_is_never_set_down_outside_the_map() {
    let d = db(false);
    // The partner gate sits at the map's corner: the ring spots on its far side are outside.
    let (mut sim, a, _) = world_of(&d, &[(1000, 0), (8190, 8190)], &[]);
    let (x, z) = send_a_onto(&mut sim, a, 1000, 0);
    assert!(x <= 8192.0 && z <= 8192.0, "inside the bounds: ({x}, {z})");
    assert!((x - 8190.0).abs() <= 150.0 && (z - 8190.0).abs() <= 150.0, "next to the gate (the map edge may push it in): ({x}, {z})");
}

// #1480: Armada I wormhole links (map partners, `LinkWormHoles`, removal).

/// Armada I scene: the map places the four `gate_world` gates with the given partner links; a
/// cruiser `a` of seat 1 at the origin.
fn linked_world(d: &Arc<ContentDb>, links: &[(u32, Option<u32>)]) -> (Sim, Vec<EntityId>, EntityId) {
    let mut map = map_with_gates();
    map.wormhole_links = links.iter().map(|&(gate, partner)| sta_content::WormholeLink { gate, partner }).collect();
    let seat = PlayerSetup { id: PlayerId(1), team: TeamId(1), race: "fx".into(), control: Control::Idle };
    let mut sim = Sim::from_setup(&GameSetup { seed: 3, map: Arc::new(map), content: Arc::clone(d), players: vec![seat], options: GameOptions::default() });
    let g = (0..4).map(|i| sim.labels.iter().find(|(_, l)| l.as_str() == format!("Gate{i}")).map(|(id, _)| id).unwrap()).collect();
    let a = sim.spawn_def(d.key("fx_cruiser").unwrap(), PlayerId(1), v(0, 0), (Fixed::ONE, Fixed::ZERO)).unwrap();
    (sim, g, a)
}

fn script(sim: &mut Sim, e: crate::command::WormholeEdit) {
    sim.step(&[Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(crate::command::Edit::Wormhole(e)) }]);
}

fn near(p: (f32, f32), x: i32, z: i32) -> bool {
    (p.0 - x as f32).abs() < 200.0 && (p.1 - z as f32).abs() < 200.0
}

#[test]
fn a_map_partner_wins_over_the_creation_order_neighbour() {
    let d = db(true);
    // The file pairs the first gate with the third and the second with the fourth.
    let (mut sim, g, a) = linked_world(&d, &[(0, Some(2)), (1, Some(3)), (2, Some(0)), (3, Some(1))]);
    assert_eq!(sim.gate_pairs(), [(g[0], g[2]), (g[1], g[3]), (g[2], g[0]), (g[3], g[1])]);
    let at = send_a_onto(&mut sim, a, 1000, 0);
    assert!(near(at, -3000, 0), "out of the map's partner, not the next gate: {at:?}");
}

#[test]
fn armada_two_uses_both_authored_pairs_and_keeps_them_on_load() {
    let d = db_of(sta_content::Profile::Sta2Classic, false);
    let (mut sim, g, a) = linked_world(&d, &[(0, Some(2)), (1, Some(3)), (2, Some(0)), (3, Some(1))]);
    let expected = [(g[0], g[2]), (g[1], g[3]), (g[2], g[0]), (g[3], g[1])];
    assert_eq!(sim.gate_pairs(), expected);
    let loaded = Sim::from_snapshot(&sim.snapshot(), Some(d)).unwrap();
    assert_eq!(loaded.gate_pairs(), expected);
    let at = send_a_onto(&mut sim, a, 1000, 0);
    assert!((at.0 + 3000.0).abs() < 350.0 && at.1.abs() < 350.0, "actual exit: {at:?}");
    sim.despawn(g[2], None);
    assert_eq!(sim.gate_pairs(), [(g[1], g[3]), (g[3], g[1])]);
}

#[test]
fn installed_armada_two_mission_loads_multiple_pairs() {
    let Ok(root) = std::env::var("STA64_TEST_A2_STOCK_INSTALL") else { return };
    let vfs = sta_vfs::Vfs::mount_install(std::path::Path::new(&root), None).unwrap();
    let (index, _) = sta_content::OdfIndex::build(&vfs);
    let (db, _) = ContentDb::load(&vfs, &index).unwrap();
    let bytes = vfs.read("bzn/a2_kling10.bzn").unwrap().unwrap();
    let bzn = sta_bzn::parse(&bytes).unwrap();
    let (map, _) = sta_content::MapDef::from_bzn_in(&bzn, &db, &vfs, &index);
    assert_eq!(map.wormhole_links.len(), 4);
    let db = Arc::new(db);
    let mut sim = Sim::from_setup(&GameSetup { seed: 1, map: Arc::new(map), content: Arc::clone(&db),
        players: Vec::new(), options: GameOptions::default() });
    let pairs = sim.gate_pairs();
    assert_eq!(pairs.len(), 4);
    let (gate, exit) = pairs[0];
    let gate_pos = sim.unit(gate).unwrap().pos;
    let exit_pos = sim.unit(exit).unwrap().pos;
    let scout = db.units().find(|d| d.class.0 == "scout" && d.movement.max_speed > Fixed::ZERO)
        .or_else(|| db.units().find(|d| d.class.0 == "craft" && d.movement.max_speed > Fixed::ZERO)).unwrap();
    let start = Vec3 { x: gate_pos.x + Fixed::from_int(15), ..gate_pos };
    let ship = sim.spawn_def(scout.key, PlayerId(1), start, (-Fixed::ONE, Fixed::ZERO)).unwrap();
    let order = Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Order(Order::move_to(vec![ship], gate_pos, false)) };
    let mut out = sim.step(&[order]);
    let crossed = (0..sta_core::TICK_HZ * 20).any(|_| {
        if out.events.iter().any(|e| matches!(e, crate::SimEvent::WormholeTransported { craft, from, to } if (*craft, *from, *to) == (ship, gate, exit))) {
            return true;
        }
        out = sim.step(&[]);
        false
    });
    assert!(crossed);
    assert_eq!(sim.unit(ship).unwrap().pos, exit_pos);
}

#[test]
fn a_one_way_or_null_map_partner_is_kept_as_the_file_gives_it() {
    let d = db(true);
    // The fourth names the first, which still names the second (creation order); the third names
    // none and sends a craft out of itself.
    let (sim, g, _) = linked_world(&d, &[(3, Some(0)), (2, None)]);
    assert_eq!(sim.gate_pairs(), [(g[0], g[1]), (g[1], g[0]), (g[2], g[2]), (g[3], g[0])]);
}

#[test]
fn a_scripted_link_sends_a_craft_to_the_named_gate_and_old_partners_keep_naming_theirs() {
    let d = db(true);
    let (mut sim, g, a) = linked_world(&d, &[]);
    script(&mut sim, crate::command::WormholeEdit::Link(g[0], g[2]));
    assert_eq!(sim.gate_pairs(), [(g[0], g[2]), (g[1], g[0]), (g[2], g[0]), (g[3], g[2])]);
    let at = send_a_onto(&mut sim, a, 1000, 0);
    assert!(near(at, -3000, 0), "out of the linked gate: {at:?}");
    // The first gate's old partner still sends a craft to it.
    let b = sim.spawn_def(d.key("fx_cruiser").unwrap(), PlayerId(1), v(4500, 5000), (Fixed::ONE, Fixed::ZERO)).unwrap();
    let at = send_a_onto(&mut sim, b, 5000, 5000);
    let first = sim.units.get(g[0]).unwrap().pos;
    let (fx, fz) = (first.x.to_f32(), first.z.to_f32());
    assert!(near(at, fx as i32, fz as i32), "the stale partner sends it to the first gate: {at:?}");
    // Re-linking moves the first gate on; the third keeps naming it.
    script(&mut sim, crate::command::WormholeEdit::Link(g[0], g[3]));
    assert_eq!(sim.gate_pairs(), [(g[0], g[3]), (g[1], g[0]), (g[2], g[0]), (g[3], g[0])]);
}

#[test]
fn a_link_naming_something_that_is_not_a_gate_is_rejected() {
    let d = db(true);
    let (mut sim, g, a) = linked_world(&d, &[]);
    let before = sim.gate_pairs();
    script(&mut sim, crate::command::WormholeEdit::Link(g[0], a));
    script(&mut sim, crate::command::WormholeEdit::Team(a, None));
    assert_eq!(sim.gate_pairs(), before);
    assert!(!sim.apply_edit(PlayerId::SCRIPT, &crate::command::Edit::Wormhole(crate::command::WormholeEdit::Link(a, g[1]))));
    assert!(!sim.apply_edit(PlayerId(1), &crate::command::Edit::Wormhole(crate::command::WormholeEdit::Link(g[0], g[1]))), "players may not edit");
}

#[test]
fn a_removed_gate_leaves_its_partner_waiting_for_the_next_new_gate() {
    let d = db(true);
    let (mut sim, g, _) = linked_world(&d, &[]);
    assert_eq!(sim.wormhole_links.waiting(), None, "four gates: none waits");
    assert!(sim.despawn(g[1], None));
    assert_eq!(sim.gate_pairs(), [(g[0], g[0]), (g[2], g[3]), (g[3], g[2])], "the first gate is unpaired");
    assert_eq!(sim.wormhole_links.waiting(), Some(g[0]));
    let new = sim.spawn_def(d.key("fx_gate").unwrap(), PlayerId(255), v(0, 3000), (Fixed::ONE, Fixed::ZERO)).unwrap();
    assert_eq!(sim.gate_pairs(), [(g[0], new), (g[2], g[3]), (g[3], g[2]), (new, g[0])]);
    assert_eq!(sim.wormhole_links.waiting(), None);
}

#[test]
fn gates_a_script_builds_pair_with_the_gate_left_waiting() {
    let d = db(true);
    // Three map gates: the third waits; the script's first gate pairs with it, its second waits.
    let (mut sim, a, _) = world(&d);
    let gate = d.key("fx_gate").unwrap();
    let ids: Vec<EntityId> = sim.wormhole_links.gates().map(|(id, _)| id).collect();
    assert_eq!(sim.wormhole_links.waiting(), Some(ids[2]));
    let x = sim.spawn_def(gate, PlayerId(255), v(-3000, 4000), (Fixed::ONE, Fixed::ZERO)).unwrap();
    let y = sim.spawn_def(gate, PlayerId(255), v(3000, -4000), (Fixed::ONE, Fixed::ZERO)).unwrap();
    assert!(sim.gate_pairs().contains(&(ids[2], x)) && sim.gate_pairs().contains(&(x, ids[2])));
    assert_eq!(sim.wormhole_links.waiting(), Some(y));
    let at = send_a_onto(&mut sim, a, -3000, 0);
    assert!(near(at, -3000, 4000), "the third map gate now leads to the script's gate: {at:?}");
}

#[test]
fn the_links_survive_a_snapshot_and_a_replay() {
    let d = db(true);
    let (sim, g, a) = linked_world(&d, &[(3, Some(0))]);
    let setup = GameSetup { seed: 3, map: Arc::new(map_with_gates()), content: Arc::clone(&d), players: vec![PlayerSetup { id: PlayerId(1), team: TeamId(1), race: "fx".into(), control: Control::Idle }], options: GameOptions::default() };
    // Snapshot: the restored sim has the same links and digest, and travels the same way.
    let mut sim = sim;
    script(&mut sim, crate::command::WormholeEdit::Link(g[0], g[2]));
    script(&mut sim, crate::command::WormholeEdit::Team(g[1], Some(PlayerId(1))));
    script(&mut sim, crate::command::WormholeEdit::Travel(PlayerId(1), false));
    let mut restored = Sim::from_snapshot(&sim.snapshot(), Some(Arc::clone(&d))).unwrap();
    assert_eq!(restored.wormhole_links, sim.wormhole_links);
    assert_eq!(restored.wormhole_links.travel(PlayerId(1)), Some(false));
    assert_eq!(restored.digest(), sim.digest());
    let (one, two) = (send_a_onto(&mut sim, a, 1000, 0), send_a_onto(&mut restored, a, 1000, 0));
    assert_eq!(one, two);
    assert_eq!(restored.digest(), sim.digest());
    // Replay: a recorded link replays to the same digests.
    let mut map = map_with_gates();
    map.wormhole_links = vec![sta_content::WormholeLink { gate: 3, partner: Some(0) }];
    let setup = GameSetup { map: Arc::new(map), ..setup };
    let mut rec = crate::replay::Recorder::new(&setup);
    let edit = |e| Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(crate::command::Edit::Wormhole(e)) };
    let (g0, g2) = (g[0], g[2]);
    rec.step(&[edit(crate::command::WormholeEdit::Link(g0, g2))]);
    for _ in 0..60 {
        rec.step(&[]);
    }
    let digest = rec.sim().digest();
    let replay = crate::replay::Replay::decode(&rec.finish().encode()).unwrap();
    assert_eq!(replay.map.wormhole_links, [sta_content::WormholeLink { gate: 3, partner: Some(0) }]);
    let played = replay.play(Arc::clone(&d)).unwrap();
    assert_eq!(played.digest(), digest);
    assert_eq!(played.wormhole_links, Sim::from_snapshot(&played.snapshot(), Some(Arc::clone(&d))).unwrap().wormhole_links);
}

#[test]
fn an_older_snapshot_links_its_gates_in_creation_order() {
    let d = db(true);
    let (sim, g, _) = linked_world(&d, &[]);
    let bytes = crate::snapshot::without_wormhole_links(&sim.snapshot());
    let old = Sim::from_snapshot(&bytes, Some(Arc::clone(&d))).unwrap();
    assert_eq!(old.gate_pairs(), [(g[0], g[1]), (g[1], g[0]), (g[2], g[3]), (g[3], g[2])]);
}

/// Install-gated (`STA64_TEST_A1_INSTALL`, an Armada I root; skipped when unset): on every map of
/// the install, each wormhole whose file entry carries a partner reference leads where it says,
/// one-way references included; a null reference leads out of the gate itself. Gates without a
/// reference (none in the stock maps) keep the creation-order pairing and are not compared.
#[test]
fn every_installed_map_links_its_wormholes_as_its_file_names_them() {
    let Ok(root) = std::env::var("STA64_TEST_A1_INSTALL") else {
        eprintln!("SKIP: set STA64_TEST_A1_INSTALL to the stock Armada I folder");
        return;
    };
    let root = std::path::Path::new(&root);
    let vfs = sta_vfs::Vfs::mount_install(root, None).unwrap();
    let (index, _) = sta_content::OdfIndex::build(&vfs);
    let (db, _) = ContentDb::load(&vfs, &index).unwrap();
    assert_eq!(db.profile(), sta_content::Profile::Sta1Classic, "STA64_TEST_A1_INSTALL must name an Armada I install");
    let db = Arc::new(db);
    let (mut maps, mut links) = (0, 0);
    for entry in std::fs::read_dir(root.join("bzn")).unwrap() {
        let path = entry.unwrap().path();
        if !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("bzn")) {
            continue;
        }
        let Ok(m) = sta_bzn::parse(&std::fs::read(&path).unwrap()) else { continue };
        let (map, _) = sta_content::MapDef::from_bzn_in(&m, &db, &vfs, &index);
        if map.wormhole_links.is_empty() {
            continue;
        }
        let sim = Sim::from_setup(&GameSetup { seed: 1, map: Arc::new(map.clone()), content: Arc::clone(&db), players: Vec::new(), options: GameOptions::default() });
        let at = |id: EntityId| sim.units.get(id).map(|u| u.pos);
        // A null partner sends a craft out of the gate itself.
        let pos = |i: u32| map.objects[i as usize].pos;
        let mut want: Vec<(Vec3, Vec3)> = map.wormhole_links.iter().map(|l| (pos(l.gate), pos(l.partner.unwrap_or(l.gate)))).collect();
        // Only the gates the file links: one without a reference keeps the creation-order pairing.
        let linked: Vec<Vec3> = want.iter().map(|w| w.0).collect();
        let mut got: Vec<(Vec3, Vec3)> = sim.gate_pairs().into_iter().map(|(g, p)| (at(g).unwrap(), at(p).unwrap())).filter(|(g, _)| linked.contains(g)).collect();
        let key = |p: &(Vec3, Vec3)| (p.0.x, p.0.z, p.1.x, p.1.z);
        want.sort_by_key(key);
        got.sort_by_key(key);
        assert_eq!(got, want, "{}", path.display());
        maps += 1;
        links += want.len();
    }
    eprintln!("{maps} maps, {links} wormhole links");
    assert!(maps > 0, "no map with wormholes");
}

#[test]
fn a_craft_ordered_into_an_unpaired_gate_comes_out_of_that_gate() {
    let d = db(true);
    // `world`'s third gate is left waiting for a partner.
    let (mut sim, a, _) = world(&d);
    let at = send_a_onto(&mut sim, a, -3000, 0);
    assert!(near(at, -3000, 0) && (at.0 + 3000.0).abs() > 50.0, "set down ahead of the same gate: {at:?}");
    let u = sim.units.get(a).unwrap();
    assert!(u.target.is_none() && u.speed == Fixed::ZERO, "idle after the exit");
}

#[test]
fn neither_the_owner_team_nor_the_travel_switch_stops_an_ordered_craft() {
    let d = db(true);
    let (mut sim, g, a) = linked_world(&d, &[]);
    script(&mut sim, crate::command::WormholeEdit::Team(g[0], Some(PlayerId(2))));
    script(&mut sim, crate::command::WormholeEdit::Travel(PlayerId(1), false));
    let at = send_a_onto(&mut sim, a, 1000, 0);
    assert!(near(at, 5000, 5000), "through to the partner: {at:?}");
}

// #1481: Armada I transit (gates opening and closing, the splines, follow and chase through).

use crate::event::SimEvent;
use crate::view::{GateState, TransitPhase};

fn move_order(player: PlayerId, seq: u32, units: Vec<EntityId>, to: Vec3) -> Command {
    Command { player, seq, kind: CommandKind::Order(Order::Move { units, to, queue: false, mode: None }) }
}

/// Two seats at war (1 and 2), the `world` gates turned to face +z (so the exit heading tells the
/// craft's own heading from the gate's facing), a cruiser of each seat; the cruisers' hulls are
/// made too strong to die in the run.
fn duel_world(d: &Arc<ContentDb>, a_at: (i32, i32), b_owner: u8, b_at: (i32, i32)) -> (Sim, Vec<EntityId>, EntityId, EntityId) {
    let seat = |id: u8| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control: Control::Idle };
    let mut sim = Sim::from_setup(&GameSetup { seed: 3, map: Arc::new(sta_content::MapDef::empty()), content: Arc::clone(d), players: vec![seat(1), seat(2)], options: GameOptions::default() });
    let gate = d.key("fx_gate").unwrap();
    let cruiser = d.key("fx_cruiser").unwrap();
    let north = (Fixed::ZERO, Fixed::ONE);
    let g = [v(1000, 0), v(5000, 5000)].map(|p| sim.spawn_def(gate, PlayerId(255), p, north).unwrap()).to_vec();
    let east = (Fixed::ONE, Fixed::ZERO);
    let a = sim.spawn_def(cruiser, PlayerId(1), v(a_at.0, a_at.1), east).unwrap();
    let b = sim.spawn_def(cruiser, PlayerId(b_owner), v(b_at.0, b_at.1), east).unwrap();
    for id in [a, b] {
        let u = sim.units.get_mut(id).unwrap();
        u.hull = [Fixed::from_int(1_000_000); 2];
    }
    (sim, g, a, b)
}

#[test]
fn a_gate_opens_over_its_animation_time_and_closes_that_long_after_the_last_exit() {
    let d = db(true);
    let (mut sim, g, a, _) = duel_world(&d, (0, 0), 1, (0, 3000));
    let closed = |sim: &Sim, gate| sim.view().wormhole_gate(gate).copied();
    sim.step(&[move_order(PlayerId(1), 1, vec![a], v(1000, 0))]);
    let (mut opened, mut open, mut left, mut shut, mut closing_events) = (None, None, None, None, 0);
    for tick in 0..30 * 40 {
        let out = sim.step(&[]);
        for e in &out.events {
            match e {
                SimEvent::WormholeOpening { gate } => {
                    assert_eq!(*gate, g[0], "the entry gate sounds its opening");
                    assert!(opened.is_none(), "opens once");
                    opened = Some(tick);
                }
                SimEvent::WormholeClosing { .. } => closing_events += 1,
                _ => {}
            }
        }
        let row = closed(&sim, g[0]).unwrap();
        let far = closed(&sim, g[1]).unwrap();
        assert_eq!((row.state, row.scale), (far.state, far.scale), "both ends move together");
        if open.is_none() && row.state == GateState::Open {
            open = Some(tick);
            assert_eq!(row.scale, Fixed::from_int(2));
        }
        if opened.is_some() && left.is_none() && out.view.transit(a).is_none() {
            left = Some(tick);
        }
        if left.is_some() && shut.is_none() && row.state == GateState::Closed {
            shut = Some(tick);
            assert_eq!(row.scale, Fixed::from_int(1) / Fixed::from_int(2));
        }
    }
    let (opened, open, left, shut) = (opened.unwrap(), open.unwrap(), left.unwrap(), shut.unwrap());
    // The tick a change starts is its first step: 30 steps of a 30 Hz tick are one second.
    assert_eq!(open - opened, 29, "AnimationTime (one second) from closed to open");
    assert_eq!(shut - left, 29, "closing starts as the last craft leaves and takes AnimationTime");
    assert_eq!(closing_events, 1);
}

#[test]
fn a_craft_flies_down_into_the_gate_stretched_and_still_there_to_be_shot() {
    let d = db(true);
    let (mut sim, g, a, _) = duel_world(&d, (0, 0), 1, (0, 3000));
    sim.step(&[move_order(PlayerId(1), 1, vec![a], v(1000, 0))]);
    let mut joined = None;
    let (mut deepest, mut most_stretch) = (Fixed::ZERO, Fixed::ONE);
    let (mut steepest, mut climb) = (Fixed::ZERO, None);
    for tick in 0..30 * 30 {
        let out = sim.step(&[]);
        let Some(row) = out.view.transit(a).copied() else { continue };
        let u = out.view.units.iter().find(|u| u.id == a).expect("the craft stays in the view");
        if joined.is_none() {
            joined = Some(tick);
            assert_eq!((row.gate, row.phase), (g[0], TransitPhase::Entering));
            let (x, z) = (u.pos.x.to_f32(), u.pos.z.to_f32());
            assert!(x < 1000.0 - 50.0 && z.abs() < 20.0, "mid-transit on the near side the tick after joining, not at the far gate: ({x}, {z})");
        }
        deepest = deepest.min(u.pos.y);
        most_stretch = most_stretch.max(row.stretch);
        if row.phase == TransitPhase::Entering {
            assert!(row.pitch <= Fixed::ZERO, "nose down on the way in");
            steepest = steepest.min(row.pitch);
        } else if climb.is_none() {
            climb = Some(row.pitch);
        }
    }
    assert!(joined.is_some(), "joined the entry queue");
    // Half the combat area's height (the executable's 0 to 80) and the gate's own 30.
    assert_eq!(deepest, Fixed::from_int(-70), "down to the gate centre under the combat area");
    let (steepest, climb) = (steepest.to_f32(), climb.expect("came out").to_f32());
    assert!((-0.7..-0.2).contains(&steepest), "nose partly down, never straight down: {steepest}");
    assert!((0.2..0.7).contains(&climb), "nose up on the way out, the arrival mirrored: {climb}");
    assert!(most_stretch > Fixed::from_int(14) / Fixed::from_int(10), "stretched near the centre: {}", most_stretch.to_f32());
}

#[test]
fn a_craft_comes_out_ahead_along_its_own_entry_heading_at_plane_height() {
    let d = db(true);
    let (mut sim, _, a, _) = duel_world(&d, (0, 0), 1, (0, 3000));
    sim.step(&[move_order(PlayerId(1), 1, vec![a], v(1000, 0))]);
    let mut transported = false;
    for _ in 0..30 * 30 {
        let out = sim.step(&[]);
        transported |= out.events.iter().any(|e| matches!(e, SimEvent::WormholeTransported { craft, .. } if *craft == a));
    }
    assert!(transported);
    let u = sim.units.get(a).unwrap();
    let (x, z) = (u.pos.x.to_f32(), u.pos.z.to_f32());
    // It flew east into the gate: it leaves east of the partner, though the gates face north.
    assert!((x - 5100.0).abs() < 15.0 && (z - 5000.0).abs() < 15.0, "at ({x}, {z})");
    assert_eq!(u.pos.y, Fixed::ZERO, "back on the plane");
    assert!(u.target.is_none() && u.speed == Fixed::ZERO && sim.view().transit(a).is_none(), "idle after the exit");
}

#[test]
fn a_borg_physics_craft_stays_level_through_a_gate() {
    let d = db(true);
    let (mut sim, _, _, _) = duel_world(&d, (0, 600), 1, (0, 3000));
    let cube = sim.spawn_def(d.key("fx_cube").unwrap(), PlayerId(1), v(0, 0), (Fixed::ONE, Fixed::ZERO)).unwrap();
    sim.step(&[move_order(PlayerId(1), 1, vec![cube], v(1000, 0))]);
    let (mut entering, mut exiting, mut deepest) = (false, false, Fixed::ZERO);
    for _ in 0..30 * 30 {
        let out = sim.step(&[]);
        let Some(row) = out.view.transit(cube) else { continue };
        assert_eq!(row.pitch, Fixed::ZERO, "yaw only");
        entering |= row.phase == TransitPhase::Entering;
        exiting |= row.phase == TransitPhase::Exiting;
        deepest = deepest.min(sim.units.get(cube).unwrap().pos.y);
    }
    assert!(entering && exiting && deepest == Fixed::from_int(-70), "it still dives to the centre");
}

/// Seat 1's `a` goes into the first gate; seat 2's `b`, ordered to attack it, is to its south.
/// Whether `b` went through a gate and where it ends.
fn chase(travel: bool) -> (bool, (f32, f32), Option<EntityId>, EntityId) {
    let d = db(true);
    let (mut sim, _, a, b) = duel_world(&d, (0, 0), 2, (0, -800));
    script(&mut sim, crate::command::WormholeEdit::Travel(PlayerId(2), travel));
    let attack = Command { player: PlayerId(2), seq: 2, kind: CommandKind::Order(Order::Attack { units: vec![b], target: a }) };
    sim.step(&[move_order(PlayerId(1), 1, vec![a], v(1000, 0)), attack]);
    let mut through = false;
    for _ in 0..30 * 60 {
        let out = sim.step(&[]);
        through |= out.view.transit(b).is_some();
    }
    (through, pos(&sim, b), sim.weapons.attack_of(b), a)
}

#[test]
fn an_attacker_whose_team_may_travel_follows_its_target_through_and_attacks_again() {
    let (through, at, attack, a) = chase(true);
    assert!(through, "went through the gate");
    assert!((at.0 - 5000.0).abs() < 1500.0 && (at.1 - 5000.0).abs() < 1500.0, "on the far side: {at:?}");
    assert_eq!(attack, Some(a), "attacks again after the exit");
}

#[test]
fn an_attacker_whose_team_may_not_travel_crosses_open_space_after_its_target() {
    let (through, _, attack, a) = chase(false);
    assert!(!through, "never in a gate");
    assert_eq!(attack, Some(a), "still chasing");
}

#[test]
fn a_follower_takes_its_leaders_gate_whatever_the_travel_switch_and_follows_again() {
    let d = db(true);
    let (mut sim, _, a, b) = duel_world(&d, (0, 0), 1, (-200, 0));
    script(&mut sim, crate::command::WormholeEdit::Travel(PlayerId(1), false));
    let guard = Command { player: PlayerId(1), seq: 2, kind: CommandKind::Order(Order::Guard { units: vec![b], ward: a }) };
    sim.step(&[guard]);
    sim.step(&[move_order(PlayerId(1), 1, vec![a], v(1000, 0))]);
    let mut through = false;
    for _ in 0..30 * 60 {
        let out = sim.step(&[]);
        through |= out.view.transit(b).is_some();
    }
    assert!(through, "the follower went through");
    let at = pos(&sim, b);
    assert!((at.0 - 5000.0).abs() < 500.0 && (at.1 - 5000.0).abs() < 500.0, "beside its leader on the far side: {at:?}");
    assert!(matches!(sim.scripted.job(b), Some(crate::orders::Job::Guard { ward, .. }) if *ward == a), "follows again");
}

/// Seat 1's `a` is ordered to a point beyond the second gate. Whether it went through a gate and
/// where it ends.
fn routed_move(travel: bool) -> (bool, (f32, f32)) {
    let d = db(true);
    let (mut sim, _, a, _) = duel_world(&d, (0, 0), 1, (0, 3000));
    script(&mut sim, crate::command::WormholeEdit::Travel(PlayerId(1), travel));
    sim.step(&[move_order(PlayerId(1), 1, vec![a], v(5300, 5300))]);
    let mut through = false;
    for _ in 0..30 * 30 {
        let out = sim.step(&[]);
        through |= out.view.transit(a).is_some();
    }
    (through, pos(&sim, a))
}

#[test]
fn a_move_of_a_team_that_may_travel_goes_through_the_shorter_way_and_ends_where_ordered() {
    let (through, at) = routed_move(true);
    assert!(through);
    assert!((at.0 - 5300.0).abs() < 60.0 && (at.1 - 5300.0).abs() < 60.0, "finished the move on the far side: {at:?}");
}

#[test]
fn a_move_of_a_team_that_may_not_travel_flies_straight() {
    let (through, at) = routed_move(false);
    assert!(!through);
    assert!(at.0 < 5000.0 && at.0 > 1500.0, "still on its way across open space: {at:?}");
}

#[test]
fn a_new_order_drops_what_a_craft_carried_through_the_gate() {
    let d = db(true);
    let (mut sim, _, a, b) = duel_world(&d, (0, 0), 1, (-200, 0));
    let guard = Command { player: PlayerId(1), seq: 2, kind: CommandKind::Order(Order::Guard { units: vec![b], ward: a }) };
    sim.step(&[guard]);
    sim.step(&[move_order(PlayerId(1), 1, vec![a], v(1000, 0))]);
    // Wait until the follower is in the queue, then stop it: it comes out idle.
    for _ in 0..30 * 60 {
        if sim.view().transit(b).is_some() {
            break;
        }
        sim.step(&[]);
    }
    assert!(sim.view().transit(b).is_some());
    sim.step(&[Command { player: PlayerId(1), seq: 3, kind: CommandKind::Order(Order::Stop { units: vec![b] }) }]);
    for _ in 0..30 * 30 {
        sim.step(&[]);
    }
    assert!(sim.view().transit(b).is_none() && sim.scripted.job(b).is_none(), "no follow resumed");
}

#[test]
fn a_craft_mid_transit_survives_a_snapshot_and_both_runs_stay_alike() {
    let d = db(true);
    let (mut sim, _, a, b) = duel_world(&d, (0, 0), 1, (-200, 0));
    let guard = Command { player: PlayerId(1), seq: 2, kind: CommandKind::Order(Order::Guard { units: vec![b], ward: a }) };
    sim.step(&[guard, move_order(PlayerId(1), 1, vec![a], v(1000, 0))]);
    while sim.view().transit(a).is_none() {
        sim.step(&[]);
    }
    for _ in 0..10 {
        sim.step(&[]);
    }
    let mut restored = Sim::from_snapshot(&sim.snapshot(), Some(Arc::clone(&d))).unwrap();
    assert_eq!(restored.wormhole_transit, sim.wormhole_transit);
    assert_eq!(restored.digest(), sim.digest());
    for _ in 0..30 * 20 {
        let (x, y) = (sim.step(&[]), restored.step(&[]));
        assert_eq!(x.events, y.events);
        assert_eq!(sim.digest(), restored.digest());
    }
}

#[test]
fn an_older_snapshot_loads_with_every_gate_closed_and_nobody_in_a_queue() {
    let d = db(true);
    let (mut sim, _, a, _) = duel_world(&d, (0, 0), 1, (0, 3000));
    sim.step(&[]);
    let bytes = crate::snapshot::without_wormhole_transit(&sim.snapshot());
    let mut old = Sim::from_snapshot(&bytes, Some(Arc::clone(&d))).unwrap();
    assert!(old.wormhole_transit.is_empty());
    old.step(&[move_order(PlayerId(1), 1, vec![a], v(1000, 0))]);
    for _ in 0..30 * 30 {
        old.step(&[]);
    }
    assert!(near(pos(&old, a), 5100, 5000), "travels as a new game does");
}

#[test]
fn stock_a2_sends_a_group_through_both_queues_and_closes_afterward() {
    use crate::view::{GateState, TransitPhase};
    use crate::SimEvent;

    let db = db_of(sta_content::Profile::Sta2Classic, false);
    let (mut sim, a, b) = world_of(&db, &[(1000, 0), (5000, 5000)], &[]);
    let (gate, exit) = sim.gate_pairs()[0];
    let ships = vec![a, b];
    let send = Command {
        player: PlayerId(1),
        seq: 1,
        kind: CommandKind::Order(Order::move_to(ships.clone(), v(1000, 0), false)),
    };
    let mut phases = [Vec::new(), Vec::new()];
    let mut transported = Vec::new();
    let mut restored = None;
    for tick in 0..(sta_core::TICK_HZ * 30) {
        let cmds = if tick == 0 { std::slice::from_ref(&send) } else { &[] };
        let out = sim.step(cmds);
        if let Some(back) = &mut restored {
            let restored_out = WorldSource::step(back, cmds);
            assert_eq!(out.events, restored_out.events);
            assert_eq!(out.view.digest, restored_out.view.digest);
        }
        for (ship, sequence) in ships.iter().zip(phases.iter_mut()) {
            if let Some(row) = out.view.transit(*ship) {
                assert!(matches!(out.view.wormhole_gate(row.gate).unwrap().state, GateState::Opening | GateState::Open));
                if sequence.last() != Some(&row.phase) {
                    sequence.push(row.phase);
                }
            }
        }
        for event in out.events {
            if let SimEvent::WormholeTransported { craft, from, to } = event {
                assert_eq!((from, to), (gate, exit));
                assert_eq!(sim.unit(craft).unwrap().pos, sim.unit(exit).unwrap().pos, "the ship starts its exit at the gate");
                transported.push(craft);
            }
        }
        if restored.is_none() && out.view.transit(a).is_some() {
            restored = Some(Sim::from_snapshot(&sim.snapshot(), Some(Arc::clone(&db))).unwrap());
        }
    }
    transported.sort();
    assert_eq!(transported, ships);
    for sequence in phases {
        assert_eq!(sequence, [TransitPhase::Entering, TransitPhase::Exiting]);
    }
    assert_eq!(sim.view().wormhole_gate(gate).unwrap().state, GateState::Closed);
    assert_eq!(sim.view().wormhole_gate(exit).unwrap().state, GateState::Closed);
    assert_ne!(pos(&sim, a), pos(&sim, b));
    for ship in ships {
        let (x, z) = pos(&sim, ship);
        assert!((x - 5000.0).abs() < 350.0 && (z - 5000.0).abs() < 350.0);
    }
}

#[test]
fn stock_a2_pair_sounds_one_opening_and_one_closing() {
    use crate::SimEvent;

    let db = db_of(sta_content::Profile::Sta2Classic, false);
    let (mut sim, a, _) = world_of(&db, &[(1000, 0), (5000, 5000)], &[]);
    let (gate, exit) = sim.gate_pairs()[0];
    let send = Command { player: PlayerId(1), seq: 1, kind: CommandKind::Order(Order::move_to(vec![a], v(1000, 0), false)) };
    let (mut opening, mut closing) = (Vec::new(), Vec::new());
    for tick in 0..(sta_core::TICK_HZ * 30) {
        let cmds = if tick == 0 { std::slice::from_ref(&send) } else { &[] };
        for event in sim.step(cmds).events {
            match event {
                SimEvent::WormholeOpening { gate } => opening.push(gate),
                SimEvent::WormholeClosing { gate } => closing.push(gate),
                _ => {}
            }
        }
    }
    assert_eq!(opening.len(), 1, "one opening sound per pair, got {opening:?}");
    assert_eq!(closing.len(), 1, "one closing sound per pair, got {closing:?}");
    assert!([gate, exit].contains(&opening[0]) && [gate, exit].contains(&closing[0]));
}

#[test]
fn stock_a2_gate_removal_releases_a_ship_and_leaves_a_valid_snapshot() {
    use crate::view::TransitPhase;

    let db = db_of(sta_content::Profile::Sta2Classic, false);
    let (mut sim, ship, _) = world_of(&db, &[(1000, 0), (5000, 5000)], &[]);
    let (_, exit) = sim.gate_pairs()[0];
    sim.step(&[Command {
        player: PlayerId(1),
        seq: 1,
        kind: CommandKind::Order(Order::move_to(vec![ship], v(1000, 0), false)),
    }]);
    for _ in 0..(sta_core::TICK_HZ * 15) {
        if sim.view().transit(ship).is_some_and(|r| r.phase == TransitPhase::Exiting) {
            break;
        }
        sim.step(&[]);
    }
    assert_eq!(sim.view().transit(ship).unwrap().phase, TransitPhase::Exiting);
    sim.despawn(exit, None);
    assert!(sim.view().transit(ship).is_none());
    assert_eq!(sim.unit(ship).unwrap().pos.y, Fixed::ZERO);
    assert_eq!(Sim::from_snapshot(&sim.snapshot(), Some(db)).unwrap().digest(), sim.digest());
}

#[test]
fn stock_a2_relink_clears_the_first_old_exit_and_routes_to_the_new_one() {
    use crate::command::WormholeEdit;

    let db = db_of(sta_content::Profile::Sta2Classic, false);
    let (mut sim, ship, _) = world_of(&db, &[(1000, 0), (5000, 5000)], &[]);
    let (entry, old_exit) = sim.gate_pairs()[0];
    let new_exit = sim.spawn_def(db.key("fx_gate").unwrap(), PlayerId(255), v(-4000, 2500), (Fixed::ONE, Fixed::ZERO)).unwrap();
    assert!(!sim.edit_wormhole(WormholeEdit::Link(entry, ship)));
    assert_eq!(sim.gate_pairs(), [(entry, old_exit), (old_exit, entry)]);
    script(&mut sim, WormholeEdit::Link(entry, new_exit));
    assert_eq!(sim.gate_pairs(), [(entry, new_exit), (new_exit, entry)]);
    let mut loaded = Sim::from_snapshot(&sim.snapshot(), Some(db)).unwrap();
    assert_eq!(loaded.gate_pairs(), sim.gate_pairs());
    let send = Command { player: PlayerId(1), seq: 1, kind: CommandKind::Order(Order::move_to(vec![ship], v(1000, 0), false)) };
    for tick in 0..sta_core::TICK_HZ * 20 {
        let cmds = if tick == 0 { std::slice::from_ref(&send) } else { &[] };
        let actual = sim.step(cmds);
        let copied = loaded.step(cmds);
        assert_eq!(actual.view.digest, copied.view.digest);
        if actual.events.iter().any(|event| matches!(event,
            crate::SimEvent::WormholeTransported { craft, from, to } if (*craft, *from, *to) == (ship, entry, new_exit)))
        {
            return;
        }
    }
    panic!("the craft never reached the scripted exit");
}

#[test]
fn stock_a2_delete_on_transport_removes_craft_at_the_entrance_after_restore() {
    use crate::command::WormholeEdit;
    use crate::view::TransitPhase;

    let db = db_of(sta_content::Profile::Sta2Classic, false);
    let (mut sim, ship, _) = world_of(&db, &[(1000, 0), (5000, 5000)], &[]);
    let (entry, exit) = sim.gate_pairs()[0];
    assert!(!sim.edit_wormhole(WormholeEdit::DeleteOnTransport(ship, true)));
    script(&mut sim, WormholeEdit::DeleteOnTransport(entry, true));
    let mut restored = Sim::from_snapshot(&sim.snapshot(), Some(db)).unwrap();
    let send = Command { player: PlayerId(1), seq: 1,
        kind: CommandKind::Order(Order::move_to(vec![ship], v(1000, 0), false)) };
    let mut entered = false;
    for tick in 0..sta_core::TICK_HZ * 20 {
        let commands = if tick == 0 { std::slice::from_ref(&send) } else { &[] };
        let frame = sim.step(commands);
        assert_eq!(frame.view.digest, restored.step(commands).view.digest);
        assert!(!frame.events.iter().any(|event| matches!(event, crate::SimEvent::WormholeTransported { craft, .. } if *craft == ship)));
        entered |= frame.view.transit(ship).is_some_and(|row| row.phase == TransitPhase::Entering);
        if frame.view.unit(ship).is_none() {
            assert!(entered);
            assert!(frame.view.unit(entry).is_some());
            assert!(frame.view.unit(exit).is_some());
            return;
        }
    }
    panic!("the craft never reached the transfer point");
}

#[test]
fn stock_a2_gate_team_limits_entry_without_changing_the_partner() {
    use crate::command::WormholeEdit;
    let db = db_of(sta_content::Profile::Sta2Classic, false);
    let (mut sim, ship, _) = world2(&db);
    let pairs = sim.gate_pairs();
    let (entry, _) = pairs[0];
    script(&mut sim, WormholeEdit::Team(entry, Some(PlayerId(2))));
    assert_eq!(sim.gate_pairs(), pairs);
    sim.units.get_mut(ship).unwrap().target = Some(v(1000, 0));
    assert!(sim.wormhole_goers(&pairs).is_empty());
    let mut restored = Sim::from_snapshot(&sim.snapshot(), Some(db)).unwrap();
    assert!(restored.wormhole_goers(&pairs).is_empty());
    restored.edit_wormhole(WormholeEdit::Team(entry, None));
    assert_eq!(restored.wormhole_goers(&pairs), [(ship, entry, pairs[0].1)]);
}

#[test]
fn scripted_a2_gate_expires_after_closing_and_preserves_the_exit() {
    let db = db_of(sta_content::Profile::Sta2Classic, false);
    gate_expires_after_closing(&db, true);
}

/// A gate class with `expireOnClose` expires the same way without any script call (Armada II
/// family; the class value seeds the gate's flag at creation, read from the executable, static).
#[test]
fn odf_expire_on_close_gate_expires_after_closing_without_a_script() {
    let fake = db_of(sta_content::Profile::Sta2Classic, false);
    let mut b = ContentDb::builder().profile(sta_content::Profile::Sta2Classic).features(fake.features().clone());
    for w in fake.weapons().cloned() {
        b = b.weapon(w);
    }
    for mut u in fake.units().cloned() {
        if u.odf == "fx_gate" {
            u.wormhole_transit.expire_on_close = true;
        }
        b = b.unit(u);
    }
    let db = Arc::new(b.build().unwrap());
    assert_ne!(db.hash(), fake.hash(), "the flag is in the content digest");
    gate_expires_after_closing(&db, false);
}

/// Without the class flag and without the script call the gate stays after it closes.
#[test]
fn a2_gate_without_expire_on_close_stays_after_closing() {
    use crate::view::GateState;
    let db = db_of(sta_content::Profile::Sta2Classic, false);
    let (mut sim, ship, _) = world2(&db);
    let (entry, _) = sim.gate_pairs()[0];
    let send = Command { player: PlayerId(1), seq: 1,
        kind: CommandKind::Order(Order::move_to(vec![ship], v(1000, 0), false)) };
    let mut closed = false;
    for tick in 0..sta_core::TICK_HZ * 30 {
        let commands = if tick == 0 { std::slice::from_ref(&send) } else { &[] };
        let frame = sim.step(commands);
        assert!(frame.view.unit(entry).is_some(), "a gate without the flag never expires");
        closed |= frame.view.wormhole_gate(entry).is_some_and(|gate| gate.state == GateState::Closing);
    }
    assert!(closed, "the gate went through a closing animation");
}

fn gate_expires_after_closing(db: &Arc<ContentDb>, scripted: bool) {
    use crate::command::WormholeEdit;
    use crate::view::GateState;

    let db = db.clone();
    let (mut sim, ship, _) = world2(&db);
    let (entry, exit) = sim.gate_pairs()[0];
    if scripted {
        script(&mut sim, WormholeEdit::ExpireOnClose(entry));
    }
    sim.step(&[]);
    assert!(sim.view().unit(entry).is_some());
    let mut restored = Sim::from_snapshot(&sim.snapshot(), Some(db)).unwrap();
    let send = Command { player: PlayerId(1), seq: 1,
        kind: CommandKind::Order(Order::move_to(vec![ship], v(1000, 0), false)) };
    let mut started_closing = false;
    let mut transported = false;
    for tick in 0..sta_core::TICK_HZ * 30 {
        let commands = if tick == 0 { std::slice::from_ref(&send) } else { &[] };
        let frame = sim.step(commands);
        assert_eq!(frame.view.digest, restored.step(commands).view.digest);
        transported |= frame.events.iter().any(|event| matches!(event, crate::SimEvent::WormholeTransported { craft, from, to }
            if (*craft, *from, *to) == (ship, entry, exit)));
        started_closing |= frame.view.wormhole_gate(entry).is_some_and(|gate| gate.state == GateState::Closing);
        if frame.view.unit(entry).is_none() {
            assert!(transported && started_closing);
            // A scripted flag is the entry's own; a class flag also marks the exit, which is of the
            // same class and expires when it closes in turn.
            if scripted {
                assert!(frame.view.unit(exit).is_some());
            }
            assert!(frame.view.unit(ship).is_some());
            return;
        }
    }
    panic!("the marked gate did not disappear after its closing animation");
}

#[test]
fn stock_a2_travel_switch_routes_a_move_and_preserves_its_destination() {
    use crate::command::WormholeEdit;
    let db = db_of(sta_content::Profile::Sta2Classic, false);
    let owner = PlayerId(1);
    let goal = v(5300, 5300);
    for enabled in [false, true] {
        let (mut sim, ship, _) = world2(&db);
        let (entry, _) = sim.gate_pairs()[0];
        script(&mut sim, WormholeEdit::Travel(owner, enabled));
        sim.step(&[move_order(owner, 1, vec![ship], goal)]);
        assert_eq!(sim.wormhole_transit.going_into(ship), enabled.then_some(entry));
        let mut loaded = Sim::from_snapshot(&sim.snapshot(), Some(db.clone())).unwrap();
        let mut crossed = false;
        for _ in 0..(sta_core::TICK_HZ * 30) {
            let out = sim.step(&[]);
            assert_eq!(out.view.digest, loaded.step(&[]).view.digest);
            crossed |= out.events.iter().any(|event| matches!(event, crate::SimEvent::WormholeTransported { craft, .. } if *craft == ship));
        }
        assert_eq!(crossed, enabled);
        if enabled {
            let (x, z) = pos(&sim, ship);
            assert!((x - 5300.0).abs() < 60.0 && (z - 5300.0).abs() < 60.0, "{x}, {z}");
        }
    }
}

#[test]
fn script_stuffs_craft_in_call_order_and_the_queue_survives_a_snapshot() {
    use crate::command::{Edit, WormholeEdit};
    use crate::view::{GateState, TransitPhase, UnitFlags};

    let db = db_of(sta_content::Profile::Sta2Classic, false);
    let (mut sim, first_spawned, second_spawned) = world_of(&db, &[(1000, 0)], &[]);
    let gate = sim.labels.iter().find(|(_, label)| label.as_str() == "G0").map(|(id, _)| id).unwrap();
    let stuff = |seq, craft| Command {
        player: PlayerId::SCRIPT,
        seq,
        kind: CommandKind::Edit(Edit::Wormhole(WormholeEdit::Stuff(gate, craft))),
    };
    let start = sim.step(&[stuff(0, second_spawned), stuff(1, first_spawned), stuff(2, second_spawned)]);
    for craft in [first_spawned, second_spawned] {
        let unit = start.view.unit(craft).unwrap();
        assert_eq!(unit.pos, v(-10000, -10000));
        assert!(!unit.flags.contains(UnitFlags::SELECTABLE));
    }
    assert_eq!(sim.wormhole_transit.stuffed.len(), 2);
    let mut restored = Sim::from_snapshot(&sim.snapshot(), Some(db)).unwrap();
    let mut exiting = Vec::new();
    for _ in 0..sta_core::TICK_HZ * 30 {
        let frame = sim.step(&[]);
        assert_eq!(frame.view.digest, restored.step(&[]).view.digest);
        for craft in [first_spawned, second_spawned] {
            if let Some(transit) = frame.view.transit(craft) {
                assert_eq!((transit.gate, transit.phase), (gate, TransitPhase::Exiting));
                if !exiting.contains(&craft) {
                    exiting.push(craft);
                }
            }
        }
        if exiting.len() == 2 && frame.view.wormhole_gate(gate).unwrap().state == GateState::Closed {
            break;
        }
    }
    assert_eq!(exiting, [second_spawned, first_spawned]);
    assert_eq!(sim.view().wormhole_gate(gate).unwrap().state, GateState::Closed);
    for craft in exiting {
        assert!(near(pos(&sim, craft), 1000, 0));
        assert!(sim.view().unit(craft).unwrap().flags.contains(UnitFlags::SELECTABLE));
    }
}

// #1791: every Armada II-family engine (stock and Fleet Operations) runs the stock gate transit.

const A2_FAMILY: [sta_content::Profile; 4] = [sta_content::Profile::Sta2Classic, sta_content::Profile::Fo3, sta_content::Profile::FleetOps4, sta_content::Profile::Fo4];

fn label_id(sim: &Sim, label: &str) -> EntityId {
    sim.labels.iter().find(|(_, l)| l.as_str() == label).map(|(id, _)| id).expect("label resolves")
}

/// What a run of `ticks` after `first` shows of the gates and of `craft`.
#[derive(Default)]
struct GateRun {
    opening: Vec<EntityId>,
    closing: Vec<EntityId>,
    transported: Vec<(EntityId, EntityId)>,
    phases: Vec<TransitPhase>,
    held_in_transit: bool,
}

fn gate_run(sim: &mut Sim, first: &[Command], craft: EntityId, ticks: u32) -> GateRun {
    let mut run = GateRun::default();
    for tick in 0..ticks {
        let out = sim.step(if tick == 0 { first } else { &[] });
        for e in &out.events {
            match *e {
                SimEvent::WormholeOpening { gate } => run.opening.push(gate),
                SimEvent::WormholeClosing { gate } => run.closing.push(gate),
                SimEvent::WormholeTransported { craft: c, from, to } if c == craft => run.transported.push((from, to)),
                _ => {}
            }
        }
        if let Some(row) = out.view.transit(craft) {
            if run.phases.last() != Some(&row.phase) {
                run.phases.push(row.phase);
            }
            run.held_in_transit |= sim.weapons.holds_fire(craft);
        }
    }
    run
}

#[test]
fn every_armada_two_engine_flies_the_stock_splines_and_sounds_at_the_entry_gate() {
    let ends = [(1000, 0), (5000, 5000)];
    for profile in A2_FAMILY {
        // The entry gate is the earlier-created one, then the later one.
        for entry in [0usize, 1] {
            let d = db_of(profile, false);
            let (mut sim, _, _) = world_of(&d, &ends, &[]);
            let gates = [label_id(&sim, "G0"), label_id(&sim, "G1")];
            let (at, out) = (ends[entry], ends[1 - entry]);
            let craft = sim.spawn_def(d.key("fx_cruiser").unwrap(), PlayerId(1), v(at.0 - 300, at.1), (Fixed::ONE, Fixed::ZERO)).unwrap();
            let run = gate_run(&mut sim, &[move_order(PlayerId(1), 1, vec![craft], v(at.0, at.1))], craft, 30 * 40);
            let tag = format!("{profile:?}, entry G{entry}");
            assert_eq!(run.phases, [TransitPhase::Entering, TransitPhase::Exiting], "{tag}: the entry and exit splines");
            assert_eq!(run.transported, [(gates[entry], gates[1 - entry])], "{tag}");
            assert_eq!(run.opening, [gates[entry]], "{tag}: the gate the craft goes into sounds its opening");
            assert_eq!(run.closing, [gates[entry]], "{tag}: the end that did not hold the last craft sounds the closing");
            assert!(run.held_in_transit, "{tag}: no fire in transit");
            let p = pos(&sim, craft);
            // The exit spline ends twice (ScaleEffectRange + radius) + radius ahead: never a ring spot next to the centre.
            assert!(out_of(p, out.0, out.1), "{tag}: out ahead of the partner, at {p:?}");
            let u = sim.units.get(craft).unwrap();
            assert!(u.target.is_none() && u.speed == Fixed::ZERO && u.pos.y == Fixed::ZERO, "{tag}: idle on the plane");
            for g in gates {
                assert_eq!(sim.view().wormhole_gate(g).unwrap().state, GateState::Closed, "{tag}");
            }
        }
        // A lone map gate pairs with nothing: it neither opens nor takes the craft in.
        let d = db_of(profile, false);
        let (mut sim, a, _) = world_of(&d, &[(1000, 0)], &[]);
        let run = gate_run(&mut sim, &[move_order(PlayerId(1), 1, vec![a], v(1000, 0))], a, 30 * 40);
        assert!(run.opening.is_empty() && run.phases.is_empty(), "{profile:?}: an unpaired gate stays shut");
    }
}

#[test]
fn a_stuffed_craft_opens_its_gate_and_the_partner_sounds_the_closing() {
    use crate::command::WormholeEdit;
    for profile in [sta_content::Profile::Sta2Classic, sta_content::Profile::Fo4] {
        let d = db_of(profile, false);
        let (mut sim, a, _) = world_of(&d, &[(1000, 0), (5000, 5000)], &[]);
        let gates = [label_id(&sim, "G0"), label_id(&sim, "G1")];
        // The stuffed gate is the earlier-created one: its partner sounds the closing by the queue rule,
        // which the creation order would give too; the tie rule is tested apart.
        let stuff = Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(crate::command::Edit::Wormhole(WormholeEdit::Stuff(gates[0], a))) };
        let run = gate_run(&mut sim, &[stuff], a, 30 * 30);
        assert_eq!(run.phases, [TransitPhase::Exiting], "{profile:?}");
        assert_eq!(run.opening, [gates[0]], "{profile:?}: the stuffed gate opens");
        assert_eq!(run.closing, [gates[1]], "{profile:?}: the craft left the stuffed gate's queue, so its partner sounds");
    }
}

/// Two craft that go into both gates of a pair on the same tick: the original steps the newest
/// object first, so the later-created gate (STA64's higher id) sounds the opening.
#[test]
fn a_tie_between_both_gates_sounds_the_later_created_one() {
    let ends = [(1000, 0), (5000, 5000)];
    for profile in A2_FAMILY {
        let d = db_of(profile, false);
        let (mut sim, _, _) = world_of(&d, &ends, &[]);
        let gates = [label_id(&sim, "G0"), label_id(&sim, "G1")];
        assert!(gates[0] < gates[1], "{profile:?}: G0 is created first");
        let craft = ends.map(|at| sim.spawn_def(d.key("fx_cruiser").unwrap(), PlayerId(1), v(at.0 - 300, at.1), (Fixed::ONE, Fixed::ZERO)).unwrap());
        let orders = [move_order(PlayerId(1), 1, vec![craft[0]], v(ends[0].0, ends[0].1)), move_order(PlayerId(1), 2, vec![craft[1]], v(ends[1].0, ends[1].1))];
        let run = gate_run(&mut sim, &orders, craft[0], 30 * 40);
        assert_eq!(run.opening, [gates[1]], "{profile:?}: one opening, at the later-created gate");
    }
}

#[test]
fn a_gate_that_emptied_its_queue_keeps_its_closing_end_through_a_snapshot() {
    use crate::command::WormholeEdit;
    for profile in [sta_content::Profile::Sta2Classic, sta_content::Profile::Fo4] {
        let d = db_of(profile, false);
        let (mut sim, a, _) = world_of(&d, &[(1000, 0), (5000, 5000)], &[]);
        let gates = [label_id(&sim, "G0"), label_id(&sim, "G1")];
        let stuff = Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(crate::command::Edit::Wormhole(WormholeEdit::Stuff(gates[0], a))) };
        sim.step(&[stuff]);
        // Save once the stuffed gate's queue has emptied and the pair is still open.
        let mut waited = 0;
        while sim.wormhole_transit.emptied.is_empty() {
            assert!(waited < 30 * 30, "{profile:?}: the queue never emptied");
            sim.step(&[]);
            waited += 1;
        }
        assert!(sim.wormhole_transit.emptied.contains_key(&gates[0]), "{profile:?}");
        let mut restored = Sim::from_snapshot(&sim.snapshot(), Some(Arc::clone(&d))).unwrap();
        assert_eq!(restored.wormhole_transit, sim.wormhole_transit, "{profile:?}");
        assert_eq!(restored.digest(), sim.digest(), "{profile:?}");
        let (mut closing, mut restored_closing) = (Vec::new(), Vec::new());
        for _ in 0..30 * 30 {
            let (x, y) = (sim.step(&[]), restored.step(&[]));
            assert_eq!(x.events, y.events, "{profile:?}");
            assert_eq!(sim.digest(), restored.digest(), "{profile:?}");
            for (events, into) in [(&x.events, &mut closing), (&y.events, &mut restored_closing)] {
                into.extend(events.iter().filter_map(|e| match *e {
                    SimEvent::WormholeClosing { gate } => Some(gate),
                    _ => None,
                }));
            }
        }
        assert_eq!(closing, [gates[1]], "{profile:?}: the partner of the emptied gate sounds the closing");
        assert_eq!(restored_closing, closing, "{profile:?}: and does so after the load too");
    }
}

/// The fake content under `profile` with `fx_drone`, a cruiser whose class Roots refuses automatic
/// ways through gates (what the content gives a Roots class with `percentNebulaWarn = 0`; the
/// other games never set it).
fn drone_db(profile: sta_content::Profile) -> Arc<ContentDb> {
    let base = db_of(profile, false);
    let mut b = ContentDb::builder().profile(profile).features(base.features().clone());
    for w in base.weapons().cloned() {
        b = b.weapon(w);
    }
    for u in base.units().cloned() {
        if u.odf == "fx_cruiser" {
            let mut drone = u.clone();
            drone.odf = "fx_drone".into();
            drone.stats.gate_routes_refused = profile == sta_content::Profile::Fo4;
            b = b.unit(drone);
        }
        b = b.unit(u);
    }
    Arc::new(b.build().unwrap())
}

#[test]
fn roots_routes_no_zero_warning_craft_through_a_gate_but_a_move_onto_it_still_enters() {
    use crate::command::WormholeEdit;
    let goal = v(5300, 5300);
    for profile in A2_FAMILY {
        let d = drone_db(profile);
        let (mut sim, skiff, _) = world_of(&d, &[(1000, 0), (5000, 5000)], &[]);
        let entry = label_id(&sim, "G0");
        let drone = sim.spawn_def(d.key("fx_drone").unwrap(), PlayerId(1), v(0, -300), (Fixed::ONE, Fixed::ZERO)).unwrap();
        script(&mut sim, WormholeEdit::Travel(PlayerId(1), true));
        sim.step(&[move_order(PlayerId(1), 1, vec![skiff], goal), move_order(PlayerId(1), 2, vec![drone], goal)]);
        let roots = profile == sta_content::Profile::Fo4;
        assert_eq!(sim.wormhole_transit.going_into(skiff), Some(entry), "{profile:?}: the way through the pair is shorter");
        assert_eq!(sim.wormhole_transit.going_into(drone), (!roots).then_some(entry), "{profile:?}: Roots refuses the drone the route");
        // Ordered onto the gate, the drone goes through in every engine.
        let (mut sim, _, _) = world_of(&d, &[(1000, 0), (5000, 5000)], &[]);
        let drone = sim.spawn_def(d.key("fx_drone").unwrap(), PlayerId(1), v(700, 0), (Fixed::ONE, Fixed::ZERO)).unwrap();
        let run = gate_run(&mut sim, &[move_order(PlayerId(1), 1, vec![drone], v(1000, 0))], drone, 30 * 30);
        assert_eq!(run.transported.len(), 1, "{profile:?}: a move onto the gate takes the drone in");
        // The gate cursor: Roots offers the plain one to a selection of drones only.
        let view = sim.view();
        let gate = label_id(&sim, "G0");
        let order = crate::context::context_order(Some(&d), &view, PlayerId(1), &[drone], gate);
        assert_eq!(order, Some(Order::Move { units: vec![drone], to: v(1000, 0), queue: false, mode: None }), "{profile:?}: the same move");
        assert_eq!(crate::context::gate_action_on_offer(Some(&d), &view, &[drone], gate), !roots, "{profile:?}");
    }
}

/// The gate's own action (its cursor) asks where the gate leads: none with the partner gone or for another team's gate.
#[test]
fn a_gate_that_leads_nowhere_offers_no_action_of_its_own() {
    use crate::command::WormholeEdit;
    for profile in A2_FAMILY {
        let d = db_of(profile, false);
        let (mut sim, craft, _) = world_of(&d, &[(1000, 0), (5000, 5000)], &[]);
        let (gate, partner) = (label_id(&sim, "G0"), label_id(&sim, "G1"));
        let offered = |sim: &Sim| crate::context::gate_action_on_offer(Some(&d), &sim.view(), &[craft], gate);
        assert!(offered(&sim), "{profile:?}");
        script(&mut sim, WormholeEdit::Team(gate, Some(PlayerId(2))));
        assert!(!offered(&sim), "{profile:?}: another team's gate");
        script(&mut sim, WormholeEdit::Team(gate, None));
        assert!(offered(&sim), "{profile:?}");
        sim.despawn_removed(partner);
        assert!(!offered(&sim), "{profile:?}: the partner is gone");
        assert!(matches!(crate::context::context_order(Some(&d), &sim.view(), PlayerId(1), &[craft], gate), Some(Order::Move { .. })), "{profile:?}: the click still moves onto it");
    }
}

/// Nine cruisers in three rows west of the first gate of two (at (-3000, 0) and (2000, 0)), wide
/// enough apart that one move order makes several clusters of them (ADR 0011 G1).
fn fleet_world(profile: sta_content::Profile) -> (Arc<ContentDb>, Sim, Vec<EntityId>) {
    let d = db_of(profile, false);
    let (mut sim, a, b) = world_of(&d, &[(-3000, 0), (2000, 0)], &[]);
    for id in [a, b] {
        sim.despawn_removed(id);
    }
    let cruiser = d.key("fx_cruiser").unwrap();
    let h = (Fixed::ONE, Fixed::ZERO);
    let ids = (0..9).map(|i| sim.spawn_def(cruiser, PlayerId(1), v(-6000 - 300 * (i % 3), 900 * (i / 3 - 1)), h).unwrap()).collect();
    (d, sim, ids)
}

const FLEET_PROFILES: [sta_content::Profile; 3] = [sta_content::Profile::Sta2Classic, sta_content::Profile::Fo3, sta_content::Profile::Fo4];

fn fleet_move(ids: &[EntityId], to: Vec3, mode: crate::command::MoveMode) -> Command {
    Command { player: PlayerId(1), seq: 1, kind: CommandKind::Order(Order::move_to(ids.to_vec(), to, false).with_move_mode(mode)) }
}

/// Step `ticks` ticks; the craft that went through a gate, in the order they did.
fn step_through(sim: &mut Sim, ticks: u32) -> Vec<EntityId> {
    let mut out = Vec::new();
    for _ in 0..ticks {
        for e in sim.step(&[]).events {
            if let SimEvent::WormholeTransported { craft, .. } = e {
                out.push(craft);
            }
        }
    }
    out
}

/// No ship of `ids` still has somewhere to go, and no two stand in one another.
fn at_rest_apart(sim: &Sim, ids: &[EntityId]) {
    for (i, &id) in ids.iter().enumerate() {
        let u = sim.unit(id).unwrap();
        assert!(u.target.is_none() && !sim.wormhole_transit.in_transit(id), "{id:?} still under way at {:?}", pos(sim, id));
        for &other in &ids[i + 1..] {
            let gap = super::flat_distance(u.pos, sim.unit(other).unwrap().pos);
            assert!(gap >= Fixed::from_int(super::MIN_SPACING), "{id:?} and {other:?} stand {gap:?} apart");
        }
    }
}

const FLEET_TICKS: u32 = sta_core::TICK_HZ * 240;

#[test]
fn every_craft_of_a_wide_fleet_goes_through_the_gate_in_both_move_modes() {
    use crate::command::MoveMode;
    for profile in FLEET_PROFILES {
        for mode in [MoveMode::Formation, MoveMode::Group] {
            let (_, mut sim, ids) = fleet_world(profile);
            sim.step(&[fleet_move(&ids, v(-3000, 0), mode)]);
            assert_eq!(sim.groups.iter().count(), 0, "each flies to the gate by itself");
            let mut through = step_through(&mut sim, FLEET_TICKS);
            through.sort_unstable();
            assert_eq!(through, ids, "{profile:?} {mode:?}");
            at_rest_apart(&sim, &ids);
            assert!(ids.iter().all(|&id| pos(&sim, id).0 > 1000.0));
        }
    }
}

/// A gate that belongs to another team takes none of them in: the order is an ordinary group move to its place.
#[test]
fn a_fleet_ordered_onto_a_gate_closed_to_it_moves_there_as_a_group() {
    use crate::command::MoveMode;
    for profile in FLEET_PROFILES {
        for mode in [MoveMode::Formation, MoveMode::Group] {
            let (_, mut sim, ids) = fleet_world(profile);
            let gate = sim.gate_pairs()[0].0;
            script(&mut sim, crate::command::WormholeEdit::Team(gate, Some(PlayerId(2))));
            sim.step(&[fleet_move(&ids, v(-3000, 0), mode)]);
            assert!(sim.groups.iter().count() > 0, "{profile:?} {mode:?}");
            assert!(step_through(&mut sim, FLEET_TICKS).is_empty());
            at_rest_apart(&sim, &ids);
        }
    }
}

#[test]
fn a_fleet_whose_gate_closes_to_it_on_the_way_comes_to_rest() {
    let (_, mut sim, ids) = fleet_world(sta_content::Profile::Sta2Classic);
    let gate = sim.gate_pairs()[0].0;
    sim.step(&[fleet_move(&ids, v(-3000, 0), crate::command::MoveMode::Formation)]);
    assert!(step_through(&mut sim, sta_core::TICK_HZ * 5).is_empty());
    script(&mut sim, crate::command::WormholeEdit::Team(gate, Some(PlayerId(1))));
    assert_eq!(sim.groups.iter().count(), 0, "still open to them");
    script(&mut sim, crate::command::WormholeEdit::Team(gate, Some(PlayerId(2))));
    step_through(&mut sim, FLEET_TICKS);
    at_rest_apart(&sim, &ids);
}

#[test]
fn a_craft_the_gate_refuses_does_not_hold_the_others() {
    let (_, mut sim, ids) = fleet_world(sta_content::Profile::Sta2Classic);
    // Without engines no gate takes it into its queue.
    sim.units.get_mut(ids[0]).unwrap().stats.max_speed = Fixed::ZERO;
    sim.step(&[fleet_move(&ids, v(-3000, 0), crate::command::MoveMode::Formation)]);
    let mut through = step_through(&mut sim, FLEET_TICKS);
    through.sort_unstable();
    assert_eq!(through, ids[1..]);
    at_rest_apart(&sim, &ids[1..]);
}

#[test]
fn a_craft_stopped_on_the_way_leaves_the_gate_to_the_others() {
    let (_, mut sim, ids) = fleet_world(sta_content::Profile::Sta2Classic);
    sim.step(&[fleet_move(&ids, v(-3000, 0), crate::command::MoveMode::Formation)]);
    let mut through = step_through(&mut sim, sta_core::TICK_HZ * 5);
    let one = ids[4];
    let stop = Command { player: PlayerId(1), seq: 2, kind: CommandKind::Order(Order::Stop { units: vec![one] }) };
    sim.step(&[stop]);
    through.extend(step_through(&mut sim, FLEET_TICKS));
    through.sort_unstable();
    let others: Vec<EntityId> = ids.iter().copied().filter(|&id| id != one).collect();
    assert_eq!(through, others);
    at_rest_apart(&sim, &ids);
}

#[test]
fn a_craft_an_enemy_disables_on_the_way_does_not_hold_the_others() {
    let (_, mut sim, ids) = fleet_world(sta_content::Profile::Sta2Classic);
    sim.step(&[fleet_move(&ids, v(-3000, 0), crate::command::MoveMode::Formation)]);
    let mut through = step_through(&mut sim, sta_core::TICK_HZ * 5);
    let one = ids[4];
    sim.units.get_mut(one).unwrap().stats.max_speed = Fixed::ZERO;
    through.extend(step_through(&mut sim, FLEET_TICKS));
    through.sort_unstable();
    let others: Vec<EntityId> = ids.iter().copied().filter(|&id| id != one).collect();
    assert_eq!(through, others);
}

#[test]
fn a_fleet_whose_gate_goes_half_way_through_comes_to_rest() {
    let (_, mut sim, ids) = fleet_world(sta_content::Profile::Sta2Classic);
    let gate = sim.gate_pairs()[0].0;
    sim.step(&[fleet_move(&ids, v(-3000, 0), crate::command::MoveMode::Formation)]);
    let mut through = 0;
    while through < 4 {
        through += step_through(&mut sim, 1).len();
        assert!(sim.tick < u64::from(FLEET_TICKS));
    }
    sim.despawn_removed(gate);
    assert!(step_through(&mut sim, FLEET_TICKS).is_empty());
    at_rest_apart(&sim, &ids);
}

#[test]
fn a_save_while_half_the_fleet_is_through_plays_on_the_same() {
    let (d, mut sim, ids) = fleet_world(sta_content::Profile::Fo4);
    script(&mut sim, crate::command::WormholeEdit::Travel(PlayerId(1), true));
    sim.step(&[Command { player: PlayerId(1), seq: 1, kind: CommandKind::Order(Order::move_to(ids.clone(), v(7000, 0), false)) }]);
    let mut through = 0;
    while through < 4 {
        through += step_through(&mut sim, 1).len();
        assert!(sim.tick < u64::from(FLEET_TICKS));
    }
    let mut loaded = Sim::from_snapshot(&sim.snapshot(), Some(d)).unwrap();
    for _ in 0..FLEET_TICKS {
        let (x, y) = (sim.step(&[]), loaded.step(&[]));
        assert_eq!(x.events, y.events);
        assert_eq!(x.view.digest, y.view.digest);
    }
}

/// A craft on its way into a gate or between the two changes sides.
#[test]
fn a_craft_in_a_gate_changes_sides() {
    for profile in [sta_content::Profile::Sta2Classic, sta_content::Profile::Fo4] {
        let (mut sim, a, _) = world2(&db_of(profile, false));
        let to = v(1000, 0);
        sim.step(&[Command { player: PlayerId(1), seq: 1, kind: CommandKind::Order(Order::Move { units: vec![a], to, queue: false, mode: None }) }]);
        let inside = |s: &Sim| s.wormhole_transit.in_transit(a);
        crate::snapshot::hand_over::Scene { what: &format!("gate, {profile:?}"), units: &[a], state: &inside, ticks: [900, 200], after: 3 }.hand_over(sim);
    }
}

/// Nine large craft ordered onto a gate all come out of its partner, also when parked craft take every exit spot and the
/// match is saved and loaded while some are inside. Armada II family before: a craft without a free exit spot stayed in
/// the entry gate for good. Armada I exits by its own spline and never asked for a spot.
#[test]
fn no_craft_stays_in_a_gate_whose_exit_is_full_of_parked_craft() {
    use sta_content::Profile;
    let far = (6000, 6000);
    for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let fake = db_of(profile, profile == Profile::Sta1Classic);
        let mut b = ContentDb::builder().profile(profile).features(fake.features().clone());
        for w in fake.weapons().cloned() {
            b = b.weapon(w);
        }
        for mut u in fake.units().cloned() {
            if u.odf == "fx_cruiser" {
                (u.radius, u.build_radius) = (Fixed::from_int(60), Fixed::from_int(60));
            }
            b = b.unit(u);
        }
        let db = Arc::new(b.build().unwrap());
        let (mut sim, a, b) = world_of(&db, &[(0, 0), far], &[]);
        for other in [a, b] {
            sim.despawn(other, None);
        }
        let cruiser = db.key("fx_cruiser").unwrap();
        // So close that no spot between them has room for one more, out past the last ring.
        for i in 0..121 {
            sim.spawn_def(cruiser, PlayerId(1), v(far.0 + (i % 11 - 5) * 130, far.1 + (i / 11 - 5) * 130), (Fixed::ONE, Fixed::ZERO)).unwrap();
        }
        let ships: Vec<_> = (0..9).map(|i| sim.spawn_def(cruiser, PlayerId(1), v(-900 - i / 3 * 200, i % 3 * 200 - 200), (Fixed::ONE, Fixed::ZERO)).unwrap()).collect();
        assert!(sim.free_exit_spot(ships[0], v(far.0, far.1), Some(v(far.0 + 240, far.1))).is_none(), "{profile:?}: the exit is full");
        let (mut through, mut loaded) = (std::collections::BTreeSet::new(), false);
        for tick in 0..240 * 30 {
            // Again for those that stopped beside the gate: only the way out is asked about here.
            let orders: Vec<_> = if tick % 600 == 0 {
                ships.iter().zip(1..).filter(|(id, _)| !through.contains(*id) && !sim.wormhole_transit.in_transit(**id))
                    .map(|(&id, i)| move_order(PlayerId(1), tick + i, vec![id], v(0, 0))).collect()
            } else {
                Vec::new()
            };
            let out = sim.step(&orders);
            through.extend(out.events.iter().filter_map(|e| match e {
                SimEvent::WormholeTransported { craft, .. } => Some(*craft),
                _ => None,
            }));
            if !loaded && ships.iter().any(|&id| sim.wormhole_transit.in_transit(id) && !through.contains(&id)) {
                sim = Sim::from_snapshot(&sim.snapshot(), Some(db.clone())).unwrap();
                loaded = true;
            }
            if through.len() == ships.len() && ships.iter().all(|&id| !sim.wormhole_transit.in_transit(id)) {
                break;
            }
        }
        assert!(loaded, "{profile:?}: no craft was seen in the gate");
        assert_eq!(through.len(), ships.len(), "{profile:?}: some never came through");
        assert!(ships.iter().all(|&id| !sim.wormhole_transit.in_transit(id)), "{profile:?}: one still in a gate");
    }
}

/// Craft that come out of a gate on top of each other come apart, and those that come out inside a station are not
/// caught there: they stand until ordered away, and then leave.
#[test]
fn craft_out_of_a_crowded_gate_come_apart_and_can_leave_a_station() {
    let apart = |a: Vec3, b: Vec3| ((a.x - b.x) * (a.x - b.x) + (a.z - b.z) * (a.z - b.z)).sqrt();
    let far = (6000, 6000);
    for profile in [sta_content::Profile::Sta2Classic, sta_content::Profile::Fo4] {
        for station in [false, true] {
            let fake = db_of(profile, false);
            let mut b = ContentDb::builder().profile(profile).features(fake.features().clone());
            for w in fake.weapons().cloned() {
                b = b.weapon(w);
            }
            for mut u in fake.units().cloned() {
                if u.odf == "fx_cruiser" {
                    (u.radius, u.build_radius) = (Fixed::from_int(40), Fixed::from_int(40));
                }
                b = b.unit(u);
            }
            // It covers every exit spot.
            let mut fort = UnitDef::new("fx_fort", "starbase");
            (fort.hull, fort.radius, fort.movement) = (Fixed::from_int(100_000), Fixed::from_int(900), sta_content::MoveStats::STATIC);
            let db = Arc::new(b.unit(fort).build().unwrap());
            let (mut sim, a, b) = world_of(&db, &[(0, 0), far], &[]);
            for other in [a, b] {
                sim.despawn(other, None);
            }
            if station {
                sim.spawn_def(db.key("fx_fort").unwrap(), PlayerId(1), v(far.0 + 100, far.1), (Fixed::ONE, Fixed::ZERO)).unwrap();
            }
            let cruiser = db.key("fx_cruiser").unwrap();
            let ships: Vec<_> = (0..4).map(|i| sim.spawn_def(cruiser, PlayerId(1), v(-900, i * 120), (Fixed::ONE, Fixed::ZERO)).unwrap()).collect();
            let orders: Vec<_> = ships.iter().zip(1..).map(|(&id, seq)| move_order(PlayerId(1), seq, vec![id], v(0, 0))).collect();
            sim.step(&orders);
            for _ in 0..180 * 30 {
                sim.step(&[]);
            }
            let at: Vec<Vec3> = ships.iter().map(|&id| sim.unit(id).unwrap().pos).collect();
            for (i, &p) in at.iter().enumerate() {
                let tag = format!("{profile:?}, station {station}, ship {i} of {:?}", at.iter().map(|p| p.to_f32()).collect::<Vec<_>>());
                assert!(apart(p, v(far.0, far.1)) < Fixed::from_int(2500), "{tag}: not through");
                assert!(at[..i].iter().all(|&q| apart(p, q) > Fixed::from_int(60)), "{tag}: still on top of another");
            }
            if station {
                let away: Vec<_> = ships.iter().zip(0..).map(|(&id, i)| move_order(PlayerId(1), 10 + i as u32, vec![id], v(6000 + 300 * i, 4000))).collect();
                sim.step(&away);
                for _ in 0..120 * 30 {
                    sim.step(&[]);
                }
                for &id in &ships {
                    let p = sim.unit(id).unwrap().pos;
                    assert!(apart(p, v(far.0 + 100, far.1)) > Fixed::from_int(900), "{profile:?}: caught in the station at {:?}", p.to_f32());
                }
            }
        }
    }
}

/// Armada II family: a craft joins a gate's queue within its turning reach plus twice both class radii, and comes out
/// twice the larger of `ScaleEffectRange` and the gate's class radius plus its own ahead, from every side and whichever
/// of the class radius and the hull circle is the larger. Before: the hull circles, and the craft's in place of the gate's
/// on the way out.
#[test]
fn a_gate_is_entered_and_left_by_the_class_radii_from_every_side() {
    let far = (6000, 6000);
    let away = |sim: &Sim, ship: EntityId, (x, z): (i32, i32)| {
        let at = sim.unit(ship).unwrap().pos;
        let (dx, dz) = (at.x - Fixed::from_int(x), at.z - Fixed::from_int(z));
        (dx * dx + dz * dz).sqrt().to_f32()
    };
    for profile in [sta_content::Profile::Sta2Classic, sta_content::Profile::Fo3, sta_content::Profile::FleetOps4, sta_content::Profile::Fo4] {
        for (gate, own, hulls) in [(80, 25, (10, 40)), (20, 60, (90, 30))] {
            let fake = db_of(profile, false);
            let mut b = ContentDb::builder().profile(profile).features(fake.features().clone());
            for w in fake.weapons().cloned() {
                b = b.weapon(w);
            }
            for mut u in fake.units().cloned() {
                match u.odf.as_str() {
                    "fx_gate" => {
                        (u.radius, u.build_radius) = (Fixed::from_int(hulls.0), Fixed::from_int(gate));
                        u.wormhole_transit.scale_effect_range = Some(Fixed::from_int(50));
                    }
                    "fx_cruiser" => (u.radius, u.build_radius) = (Fixed::from_int(hulls.1), Fixed::from_int(own)),
                    _ => {}
                }
                b = b.unit(u);
            }
            let db = Arc::new(b.build().unwrap());
            for (x, z) in [(1500, 0), (1100, 1100), (0, 1500), (-1100, 1100), (-1500, 0), (-1100, -1100), (0, -1500), (1100, -1100)] {
                let tag = format!("{profile:?}, gate {gate}, craft {own}, from ({x}, {z})");
                let (mut sim, a, b) = world_of(&db, &[(0, 0), far], &[]);
                for other in [a, b] {
                    sim.despawn(other, None);
                }
                let ship = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(1), v(x, z), (Fixed::ONE, Fixed::ZERO)).unwrap();
                let reach = sim.unit(ship).unwrap().stats.too_close_to_turn.to_f32() + 2.0 * (gate + own) as f32;
                sim.step(&[move_order(PlayerId(1), 1, vec![ship], v(0, 0))]);
                let (mut joined, mut through) = (None, false);
                for _ in 0..30 * 60 {
                    let from = away(&sim, ship, (0, 0));
                    let out = sim.step(&[]);
                    if joined.is_none() && out.view.transit(ship).is_some() {
                        joined = Some(from);
                    }
                    through |= out.events.iter().any(|e| matches!(e, SimEvent::WormholeTransported { craft, .. } if *craft == ship));
                }
                let joined = joined.unwrap_or_else(|| panic!("{tag}: never joined"));
                assert!(joined < reach + 10.0 && joined > reach - 10.0, "{tag}: joined at {joined}, the reach is {reach}");
                let (out, want) = (away(&sim, ship, far), 2.0 * (gate.max(50) + own) as f32);
                assert!(through && (out - want).abs() < 15.0, "{tag}: out at {out}, the exit is {want} long");
            }
        }
    }
}

/// The fixture with a cruiser whose circle covers a gate it stands beside.
fn wide_cruiser_db(profile: sta_content::Profile) -> Arc<ContentDb> {
    let fake = db_of(profile, false);
    let mut b = ContentDb::builder().profile(profile).features(fake.features().clone());
    for w in fake.weapons().cloned() {
        b = b.weapon(w);
    }
    for mut u in fake.units().cloned() {
        if u.odf == "fx_cruiser" {
            (u.radius, u.build_radius) = (Fixed::from_int(60), Fixed::from_int(20));
        }
        b = b.unit(u);
    }
    Arc::new(b.build().unwrap())
}

/// Armada II family: craft standing at a gate do not push another's goal off it (read from the executable, static), so a
/// ship and a formation ordered onto it go in. Before: the goal moved beside the gate, and the ship stopped there.
#[test]
fn a_craft_standing_at_a_gate_does_not_move_the_goal_of_one_bound_for_it() {
    let far = (6000, 6000);
    for profile in [sta_content::Profile::Sta2Classic, sta_content::Profile::Fo3, sta_content::Profile::FleetOps4, sta_content::Profile::Fo4] {
        let db = wide_cruiser_db(profile);
        for count in [1, 3] {
            let tag = format!("{profile:?}, {count} ships");
            let (mut sim, a, b) = world_of(&db, &[(0, 0), far], &[]);
            for other in [a, b] {
                sim.despawn(other, None);
            }
            let cruiser = db.key("fx_cruiser").unwrap();
            // Its circle and a mover's cover the gate.
            let parked = sim.spawn_def(cruiser, PlayerId(1), v(30, 50), (Fixed::ONE, Fixed::ZERO)).unwrap();
            let ships: Vec<_> = (0..count).map(|i| sim.spawn_def(cruiser, PlayerId(1), v(-1200, i * 150), (Fixed::ONE, Fixed::ZERO)).unwrap()).collect();
            let order = Order::Move { units: ships.clone(), to: v(0, 0), queue: false, mode: Some(crate::command::MoveMode::Formation) };
            sim.step(&[Command { player: PlayerId(1), seq: 1, kind: CommandKind::Order(order) }]);
            let lead = sim.groups.of_entity(ships[0]).map_or(ships[0], |g| g.leader);
            let mut through = std::collections::BTreeSet::new();
            for _ in 0..60 * 60 {
                let out = sim.step(&[]);
                through.extend(out.events.iter().filter_map(|e| match e {
                    SimEvent::WormholeTransported { craft, .. } => Some(*craft),
                    _ => None,
                }));
            }
            assert!(through.contains(&lead), "{tag}: the ship bound for the gate did not go in");
            assert!(!through.contains(&parked), "{tag}: the parked craft went in");
        }
    }
}

/// A gate that does not let the owner in is a point in space like any other: the goal on it is moved off a craft standing
/// there. Its own player's gate still takes the ship in.
#[test]
fn a_goal_on_a_gate_shut_to_the_owner_is_moved_off_a_craft_standing_there() {
    for profile in [sta_content::Profile::Sta2Classic, sta_content::Profile::Fo3, sta_content::Profile::FleetOps4, sta_content::Profile::Fo4] {
        let db = wide_cruiser_db(profile);
        for (team, open) in [(PlayerId(1), true), (PlayerId(2), false)] {
            let tag = format!("{profile:?}, gate of {team:?}");
            let (mut sim, a, b) = world_of(&db, &[(0, 0), (6000, 6000)], &[]);
            for other in [a, b] {
                sim.despawn(other, None);
            }
            let gate = sim.units.iter().find(|u| u.pos.x == Fixed::ZERO && u.pos.z == Fixed::ZERO).unwrap().id;
            assert!(sim.edit_wormhole(crate::command::WormholeEdit::Team(gate, Some(team))), "{tag}");
            let cruiser = db.key("fx_cruiser").unwrap();
            let parked = sim.spawn_def(cruiser, PlayerId(1), v(30, 50), (Fixed::ONE, Fixed::ZERO)).unwrap();
            let ship = sim.spawn_def(cruiser, PlayerId(1), v(-1200, 0), (Fixed::ONE, Fixed::ZERO)).unwrap();
            let order = Order::Move { units: vec![ship], to: v(0, 0), queue: false, mode: None };
            sim.step(&[Command { player: PlayerId(1), seq: 1, kind: CommandKind::Order(order) }]);
            let mut through = false;
            for _ in 0..60 * 60 {
                let out = sim.step(&[]);
                through |= out.events.iter().any(|e| matches!(e, SimEvent::WormholeTransported { craft, .. } if *craft == ship));
            }
            assert_eq!(through, open, "{tag}");
            if !open {
                let (at, stands) = (sim.units.get(ship).unwrap(), sim.units.get(parked).unwrap().pos);
                assert!(at.target.is_none(), "{tag}: still on its way");
                assert!(super::flat_distance(at.pos, stands) > Fixed::from_int(100), "{tag}: stopped in the parked craft");
            }
        }
    }
}

/// Craft that go in one behind the other want the same exit point; with the exit covered each still ends on a point of
/// its own. Before: they came out on one point and stayed there, one above the other, until ordered away.
#[test]
fn craft_out_of_a_full_exit_do_not_stay_on_one_point() {
    let far = (6000, 6000);
    for profile in [sta_content::Profile::Sta2Classic, sta_content::Profile::Fo3, sta_content::Profile::FleetOps4, sta_content::Profile::Fo4] {
        let fake = db_of(profile, false);
        let mut b = ContentDb::builder().profile(profile).features(fake.features().clone());
        for w in fake.weapons().cloned() {
            b = b.weapon(w);
        }
        for u in fake.units().cloned() {
            b = b.unit(u);
        }
        // It covers every exit spot.
        let mut fort = UnitDef::new("fx_fort", "starbase");
        (fort.hull, fort.radius, fort.movement) = (Fixed::from_int(100_000), Fixed::from_int(900), sta_content::MoveStats::STATIC);
        let db = Arc::new(b.unit(fort).build().unwrap());
        let (mut sim, a, b) = world_of(&db, &[(0, 0), far], &[]);
        for other in [a, b] {
            sim.despawn(other, None);
        }
        sim.spawn_def(db.key("fx_fort").unwrap(), PlayerId(1), v(far.0 + 100, far.1), (Fixed::ONE, Fixed::ZERO)).unwrap();
        let cruiser = db.key("fx_cruiser").unwrap();
        let ships: Vec<_> = (0..6).map(|i| sim.spawn_def(cruiser, PlayerId(1), v(-900 - i * 200, 0), (Fixed::ONE, Fixed::ZERO)).unwrap()).collect();
        let orders: Vec<_> = ships.iter().zip(1..).map(|(&id, seq)| move_order(PlayerId(1), seq, vec![id], v(0, 0))).collect();
        sim.step(&orders);
        for _ in 0..180 * 30 {
            sim.step(&[]);
        }
        let at: Vec<Vec3> = ships.iter().map(|&id| sim.unit(id).unwrap().pos).collect();
        for (i, &p) in at.iter().enumerate() {
            let tag = format!("{profile:?}, ship {i} of {:?}", at.iter().map(|p| p.to_f32()).collect::<Vec<_>>());
            assert!(super::flat_distance(p, v(far.0, far.1)) < Fixed::from_int(2500), "{tag}: not through");
            assert!(at[..i].iter().all(|&q| super::flat_distance(p, q) >= Fixed::from_int(20)), "{tag}: two on one point");
        }
    }
}

#[path = "wormholes/escort_tests.rs"]
mod escorts;
#[path = "wormholes/follow_tests.rs"]
mod follow;
#[path = "wormholes/edge_tests.rs"]
mod edge;
