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
        b = b.unit(u);
    }
    b = b.unit(UnitDef::new("fx_gate", "wormhole_obj"));
    Arc::new(b.build().unwrap())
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
fn a_craft_ordered_onto_a_gate_in_the_armada_ii_family_emerges_at_the_partner_centre() {
    let d = db(false);
    let (mut sim, a, b) = world2(&d);
    run(&mut sim, a, b);
    let (x, z) = pos(&sim, a);
    assert!((x - 5000.0).abs() <= 61.0 && (z - 5000.0).abs() <= 61.0, "a at ({x}, {z})");
    assert!((x - 5000.0).abs() + (z - 5000.0).abs() > 1.0, "never on the exact centre: ({x}, {z})");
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
    assert!((x - 5000.0).abs() <= 61.0 && (z - 5000.0).abs() <= 61.0, "no travel back by itself: ({x}, {z})");
    let back = Command { player: PlayerId(1), seq: 9, kind: CommandKind::Order(Order::Move { units: vec![a], to: v(5000, 5000), queue: false, mode: None }) };
    sim.step(&[back]);
    for _ in 0..30 * 5 {
        sim.step(&[]);
    }
    let (x, z) = pos(&sim, a);
    assert!((x - 1000.0).abs() <= 61.0 && z.abs() <= 61.0, "an explicit order sends it back: ({x}, {z})");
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
        assert!((x - 5000.0).abs() < 200.0 && (z - 5000.0).abs() < 200.0, "emerged near the partner: ({x}, {z})");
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
    assert!((x - 5000.0).abs() <= 61.0 && (z - 5000.0).abs() <= 61.0, "the pair works: ({x}, {z})");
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
const PINNED_TRAVEL_DIGEST: u64 = 0x951b_5fd7_0836_057b;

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
    assert!((ax - 5000.0).abs() <= 61.0, "a emerged: ({ax}, {az})");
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
    let d = db(false);
    let (mut sim, g, a) = linked_world(&d, &[(0, Some(2)), (1, Some(3)), (2, Some(0)), (3, Some(1))]);
    let expected = [(g[0], g[2]), (g[1], g[3]), (g[2], g[0]), (g[3], g[1])];
    assert_eq!(sim.gate_pairs(), expected);
    let loaded = Sim::from_snapshot(&sim.snapshot(), Some(d)).unwrap();
    assert_eq!(loaded.gate_pairs(), expected);
    let at = send_a_onto(&mut sim, a, 1000, 0);
    assert!(near(at, -3000, 0), "actual exit: {at:?}");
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
    let sim = Sim::from_setup(&GameSetup { seed: 1, map: Arc::new(map), content: Arc::new(db),
        players: Vec::new(), options: GameOptions::default() });
    assert_eq!(sim.gate_pairs().len(), 4);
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
