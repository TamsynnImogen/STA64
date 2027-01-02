//! Engine fields missions write (#2028 batch R3 part 2): kept,
//! saved, hashed once written and dropped with their unit. Invented names and values.

use sta_content::{ContentDb, MapDef, UnitDef};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};
use std::sync::Arc;

use crate::command::{Command, CommandKind, Edit, ScriptObjectWrite};
use crate::mission_objects::{ScriptObjectRows, GATE_NAME_BYTES};
use crate::snapshot::SnapshotError;
use crate::view::UnitFlags;
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, WorldSource};

fn sim() -> (Sim, [EntityId; 4]) {
    let mut ring = UnitDef::new("t_ring", "p_mining");
    ring.orbit_time = Some(Fixed::from_int(60));
    let mut b = ContentDb::builder();
    for d in [UnitDef::new("t_gate", "Wormhole_Obj"), UnitDef::new("t_cloud", "nebula_obj"), ring, UnitDef::new("t_rock", "moon")] {
        b = b.unit(d);
    }
    let db = Arc::new(b.build().unwrap());
    let seat = PlayerSetup { id: PlayerId(0), team: TeamId(0), race: "t".into(), control: Control::Idle };
    let mut sim = Sim::from_setup(&GameSetup { seed: 1, map: Arc::new(MapDef::empty()), content: db.clone(), players: vec![seat], options: GameOptions::default() });
    let ids = ["t_gate", "t_cloud", "t_ring", "t_rock"].map(|odf| {
        let key = db.key(odf).unwrap();
        sim.spawn_def(key, PlayerId(0), Vec3::from_f32([key.0 as f32 * 900.0, 0.0, 0.0]), (Fixed::ONE, Fixed::ZERO)).unwrap()
    });
    (sim, ids)
}

fn write(sim: &mut Sim, from: PlayerId, id: EntityId, w: ScriptObjectWrite) -> bool {
    sim.apply_edit(from, &Edit::ScriptObject(id, w))
}

fn reload(sim: &Sim) -> Sim {
    let back = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
    assert_eq!(back.digest(), sim.digest());
    back
}

#[test]
fn script_written_objects_are_kept_saved_and_hashed() {
    let (mut sim, [gate, cloud, ring, rock]) = sim();
    let before = sim.digest();
    assert!(!write(&mut sim, PlayerId(0), gate, ScriptObjectWrite::GateName(b"Far".to_vec())), "scripts and the bench only");
    assert!(!write(&mut sim, PlayerId::SCRIPT, rock, ScriptObjectWrite::GateName(b"Far".to_vec())), "no wormhole");
    assert!(!write(&mut sim, PlayerId::SCRIPT, rock, ScriptObjectWrite::HoldingBeams(2)), "no orbital station");
    assert!(!write(&mut sim, PlayerId::SCRIPT, gate, ScriptObjectWrite::AllowConstruction(true)), "no nebula");
    assert_eq!(sim.digest(), before, "nothing written, nothing hashed");
    assert!(write(&mut sim, PlayerId::SCRIPT, gate, ScriptObjectWrite::GateName("é".repeat(70).into_bytes())));
    assert!(write(&mut sim, PlayerId::SCRIPT, ring, ScriptObjectWrite::HoldingBeams(3)));
    assert!(write(&mut sim, PlayerId::BENCH, cloud, ScriptObjectWrite::AllowConstruction(true)));
    assert_ne!(sim.digest(), before);
    sim.step(&[]);
    let sim = reload(&sim);
    let view = sim.view();
    let o = &view.mission_objects;
    // Cut byte-exact at the engine's 127 bytes: the 64th two-byte character keeps its first byte.
    assert_eq!(o.gate_name(gate), Some(&"é".repeat(70).as_bytes()[..GATE_NAME_BYTES]));
    assert_eq!((o.holding_beams(ring), o.nebula_build(cloud), o.nebula_build(gate)), (3, Some(true), None));
}

/// The engine asks a nebula's building switch only as it registers the new nebula's ground: a script's later
/// write is read back and moves no building site (read from the executable, static).
#[test]
fn a_written_building_switch_changes_no_building_site() {
    use crate::production::site::{obstacle, FORWARD};
    let mut nebula = UnitDef::new("t_cloud", "nebula_obj");
    nebula.special_hazard = Some(sta_content::stock_special::Hazard { radius: Fixed::from_int(100), damage: Fixed::ZERO, lifetime: 300, storm: None });
    nebula.nebula_pathing = Some(sta_content::NebulaPathing { cost: None, planned: true, build_inside: false, cost_authoritative: false });
    let db = Arc::new(ContentDb::builder().profile(sta_content::Profile::Fo4).unit(nebula).build().unwrap());
    let seat = PlayerSetup { id: PlayerId(0), team: TeamId(0), race: "t".into(), control: Control::Idle };
    let mut sim = Sim::from_setup(&GameSetup { seed: 1, map: Arc::new(MapDef::empty()), content: db.clone(), players: vec![seat], options: GameOptions::default() });
    let key = db.key("t_cloud").unwrap();
    let cloud = sim.spawn_def(key, PlayerId(0), Vec3::ZERO, FORWARD).unwrap();
    let held = |sim: &Sim| {
        sim.production.site_obstacles(&db, &sim.units, |_| false, std::iter::empty(), &[], sta_content::MapDepth::Normal)
    };
    let before = held(&sim);
    assert_eq!(before, [obstacle(&db, key, Vec3::ZERO, FORWARD, sta_content::MapDepth::Normal).unwrap()]);
    assert!(before[0].grid.is_some(), "its class lets no one build inside");
    assert!(write(&mut sim, PlayerId::SCRIPT, cloud, ScriptObjectWrite::AllowConstruction(true)));
    assert_eq!(sim.view().mission_objects.nebula_build(cloud), Some(true), "read back");
    assert_eq!(held(&sim), before, "the ground stays taken");
}

#[test]
fn a_removed_unit_takes_what_a_script_wrote_with_it() {
    let remove = |gate| [Command { player: PlayerId::BENCH, seq: 1, kind: CommandKind::Edit(Edit::Remove(gate)) }];
    let (mut plain, [gate, ..]) = sim();
    plain.step(&remove(gate));
    let (mut sim, _) = sim();
    assert!(write(&mut sim, PlayerId::SCRIPT, gate, ScriptObjectWrite::GateName(b"Far".to_vec())));
    sim.step(&remove(gate));
    assert!(sim.view().mission_objects.gate_names.is_empty());
    assert!(sim.script_objects.is_empty());
    assert_eq!(sim.digest(), plain.digest(), "nothing of the write is left in the digest");
    assert!(reload(&sim).script_objects.is_empty());
}

#[test]
fn a_dying_unit_drops_what_a_script_wrote_at_the_end_of_the_update() {
    let (mut sim, [gate, ..]) = sim();
    assert!(write(&mut sim, PlayerId::SCRIPT, gate, ScriptObjectWrite::GateName(b"Far".to_vec())));
    let f = &mut sim.units.get_mut(gate).unwrap().flags;
    *f = f.with(UnitFlags::DYING, true);
    assert!(!write(&mut sim, PlayerId::SCRIPT, gate, ScriptObjectWrite::GateName("Near".into())), "no write on a dying unit");
    sim.step(&[]);
    assert!(sim.script_objects.is_empty());
}

/// The snapshot of `sim` with its script-written record replaced by `rows`, loaded.
fn load_with(sim: &Sim, rows: &ScriptObjectRows) -> Result<Sim, SnapshotError> {
    let bytes = sim.snapshot();
    let (body, trailer) = bytes.split_at(bytes.len() - crate::fingerprint::LEN);
    let own = postcard::to_allocvec(&sim.script_objects.rows()).unwrap();
    // The records appended after it: the crew trade tally, the craft-system fields, the seen nodes and
    // the draw scales and seat colours, the remembered drop-off stations, the resource plans, the invincible flags, the converted Mine attacks, the freight motions, the `HardpointShift` nodes and the build-time modifier.
    let mut after = postcard::to_allocvec(&sim.economy.crew_traded_rows()).unwrap();
    after.extend(postcard::to_allocvec(&sim.craft_systems.rows()).unwrap());
    after.extend(postcard::to_allocvec(&sim.economy.seen_rows()).unwrap());
    after.extend(postcard::to_allocvec(&sim.script_draw.rows()).unwrap());
    after.extend(postcard::to_allocvec(&sim.economy.remembered_rows()).unwrap());
    after.extend(postcard::to_allocvec(&sim.economy.plan_rows()).unwrap());
    after.extend(postcard::to_allocvec(&sim.game_speed_setting).unwrap());
    after.extend(postcard::to_allocvec(&sim.specials.invincible_rows()).unwrap());
    after.extend(postcard::to_allocvec(&sim.economy.ship_attack_rows()).unwrap());
    after.extend(postcard::to_allocvec(&sim.economy.freight_motions()).unwrap());
    after.extend(postcard::to_allocvec(&sim.weapons.shift_nodes_rec()).unwrap());
    after.extend(postcard::to_allocvec(&sim.production.build_time_percent()).unwrap());
    after.extend(postcard::to_allocvec(&sim.economy.beam_rows()).unwrap());
    after.extend(postcard::to_allocvec(&sim.economy.mining_difficulty_rows()).unwrap());
    after.extend(postcard::to_allocvec(&sim.invalid_targets.rows()).unwrap());
    after.extend(postcard::to_allocvec(&sim.specials.probe_rows()).unwrap());
    after.extend(postcard::to_allocvec(&sim.enemy_of_all.rows()).unwrap());
    after.extend(postcard::to_allocvec(&sim.last_special_beneficial.rows()).unwrap());
    after.extend(postcard::to_allocvec(&sim.replacements.pending_rows()).unwrap());
    after.extend(postcard::to_allocvec(&sim.warp_ins.rows()).unwrap());
    after.extend(postcard::to_allocvec(&sim.map_depth).unwrap());
    after.extend(postcard::to_allocvec(sim.production.ai_build_time_rows()).unwrap());
    after.extend(postcard::to_allocvec(sim.economy.ai_cost_rows()).unwrap());
    after.extend(postcard::to_allocvec(&sim.economy.unit_cost()).unwrap());
    after.extend(postcard::to_allocvec(&sim.wormhole_transit.emptied).unwrap());
    after.extend(postcard::to_allocvec(sim.scout_plans.rows()).unwrap());
    after.extend(postcard::to_allocvec(&sim.plan_skips_tech).unwrap());
    after.extend(postcard::to_allocvec(&sim.flyby_runs.iter().map(|(id, run)| (id, *run)).collect::<Vec<_>>()).unwrap());
    after.extend(postcard::to_allocvec(&sim.replacements.point_rows()).unwrap());
    after.extend(postcard::to_allocvec(&sim.scripted_mission).unwrap());
    after.extend(postcard::to_allocvec(&sim.ferengi.salvage_record()).unwrap());
    after.extend(postcard::to_allocvec(&sim.ai_team_rows()).unwrap());
    after.extend(postcard::to_allocvec(&sim.ferengi.homebound_record()).unwrap());
    after.extend(postcard::to_allocvec(sim.base_sites.rows()).unwrap());
    after.extend(postcard::to_allocvec(&sim.threat_peaks.rows()).unwrap());
    after.extend(postcard::to_allocvec(sim.objectives.seats().undecided()).unwrap());
    after.extend(postcard::to_allocvec(sim.specials.a2.rounds()).unwrap());
    after.extend(postcard::to_allocvec(&sim.specials.weapons_dropped).unwrap());
    after.extend(postcard::to_allocvec(&sim.replacements.orders.saved()).unwrap());
    after.extend(postcard::to_allocvec(&sim.retreat_spots.rows()).unwrap());
    after.extend(postcard::to_allocvec(&sim.next_tick_rec()).unwrap());
    after.extend(postcard::to_allocvec(&sim.gone_objects.rows()).unwrap());
    after.extend(postcard::to_allocvec(&sim.specials.ordnance.rows()).unwrap());
    after.extend(postcard::to_allocvec(&sim.groups.filed().collect::<Vec<_>>()).unwrap());
    after.extend(postcard::to_allocvec(&sim.over_stations.rows()).unwrap());
    after.extend(postcard::to_allocvec(&sim.ai_levels).unwrap());
    after.extend(postcard::to_allocvec(&sim.wormhole_transit.ahead).unwrap());
    after.extend(postcard::to_allocvec(&sim.match_switches()).unwrap());
    after.extend(postcard::to_allocvec(&sim.death_rings.rec()).unwrap());
    after.extend(postcard::to_allocvec(&(sim.production.memory_rec(), sim.economy.trade_exit_rows())).unwrap());
    after.extend(postcard::to_allocvec(&sim.last_races.rows()).unwrap());
    after.extend(postcard::to_allocvec(sim.subsystems.difficulty_rows()).unwrap());
    after.extend(postcard::to_allocvec(&sim.weapons.banks_rec()).unwrap());
    after.extend(postcard::to_allocvec(sim.specials.a2.pulses()).unwrap());
    after.extend(postcard::to_allocvec(&sim.script_fields_rec()).unwrap());
    after.extend(postcard::to_allocvec(sim.specials.a2.push_waves()).unwrap());
    let rest = body.strip_suffix(after.as_slice()).expect("the later records are last");
    let mut out = rest.strip_suffix(own.as_slice()).expect("the record is before them").to_vec();
    out.extend(postcard::to_allocvec(rows).unwrap());
    out.extend(after);
    out.extend_from_slice(trailer);
    Sim::from_snapshot(&out, sim.content.clone())
}

fn corrupt(r: Result<Sim, SnapshotError>) -> bool {
    matches!(r, Err(SnapshotError::Corrupt(_)))
}

#[test]
fn a_snapshot_with_bad_script_written_rows_is_refused() {
    let (sim, [gate, cloud, ring, rock]) = sim();
    let name = |id, n: usize| (vec![(id, vec![b'x'; n])], vec![], vec![]);
    assert!(load_with(&sim, &name(gate, GATE_NAME_BYTES)).is_ok(), "the longest name loads");
    assert!(corrupt(load_with(&sim, &name(gate, GATE_NAME_BYTES + 1))), "a name past what the engine keeps");
    assert!(load_with(&sim, &(vec![], vec![(ring, 2_000_000_000)], vec![])).is_ok(), "the widest offset loads");
    assert!(corrupt(load_with(&sim, &(vec![], vec![(ring, 2_000_000_001)], vec![]))), "a beam count past the bound");
    let (sim2, [gate2, ..]) = self::sim();
    let mut two = sim2;
    let other = two.spawn_def(two.unit(gate2).unwrap().def, PlayerId(0), Vec3::from_f32([5000.0, 0.0, 0.0]), (Fixed::ONE, Fixed::ZERO)).unwrap();
    let out_of_order = (vec![(other, b"b".to_vec()), (gate2, b"a".to_vec())], vec![], vec![]);
    assert!(corrupt(load_with(&two, &out_of_order)), "rows out of order");
    assert!(corrupt(load_with(&sim, &name(EntityId(9999), 3))), "a unit that is gone");
    assert!(corrupt(load_with(&sim, &(vec![(cloud, b"a".to_vec())], vec![], vec![]))), "a name on a nebula");
    assert!(corrupt(load_with(&sim, &(vec![], vec![(gate, 1)], vec![]))), "beams on a wormhole");
    assert!(corrupt(load_with(&sim, &(vec![], vec![], vec![(ring, true)]))), "a building switch on a station");
    assert!(corrupt(load_with(&sim, &(vec![], vec![], vec![(rock, true)]))), "a building switch on a moon");
    let mut dying = self::sim().0;
    let f = &mut dying.units.get_mut(gate).unwrap().flags;
    *f = f.with(UnitFlags::DYING, true);
    assert!(corrupt(load_with(&dying, &name(gate, 3))), "a dying unit");
}

#[test]
fn a_snapshot_cut_inside_the_script_written_record_is_refused() {
    let (mut sim, [gate, ..]) = sim();
    assert!(write(&mut sim, PlayerId::SCRIPT, gate, ScriptObjectWrite::GateName(b"Far".to_vec())));
    let bytes = sim.snapshot();
    let (body, trailer) = bytes.split_at(bytes.len() - crate::fingerprint::LEN);
    let mut cut = body[..body.len() - 4].to_vec();
    cut.extend_from_slice(trailer);
    assert!(corrupt(Sim::from_snapshot(&cut, sim.content.clone())));
}

/// A map with a moon then three wormholes: the first and third named by the map, the second not.
fn named_gates_world() -> (Sim, [EntityId; 3]) {
    let mut b = ContentDb::builder();
    for d in [UnitDef::new("t_gate", "Wormhole_Obj"), UnitDef::new("t_rock", "moon")] {
        b = b.unit(d);
    }
    let db = Arc::new(b.build().unwrap());
    let mut map = MapDef::empty();
    let at = |x: i32| Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::ZERO };
    for (i, odf) in ["t_rock", "t_gate", "t_gate", "t_gate"].into_iter().enumerate() {
        let label = Some(format!("obj{i}"));
        map.objects.push(sta_content::MapObject { odf: odf.into(), owner: None, pos: at(i as i32 * 900), heading: (Fixed::ONE, Fixed::ZERO), label, initial: None });
    }
    map.wormhole_names = vec![
        sta_content::WormholeName { gate: 0, name: b"Not A Gate".to_vec() },
        sta_content::WormholeName { gate: 1, name: b" Quux\xFF Rift ".to_vec() },
        sta_content::WormholeName { gate: 3, name: vec![b'x'; 200] },
    ];
    let seat = PlayerSetup { id: PlayerId(0), team: TeamId(0), race: "t".into(), control: Control::Idle };
    let sim = Sim::from_setup(&GameSetup { seed: 1, map: Arc::new(map), content: db, players: vec![seat], options: GameOptions::default() });
    let id = |l: &str| sim.labels.iter().find(|(_, x)| x.as_str() == l).map(|(id, _)| id).unwrap();
    let ids = [id("obj1"), id("obj2"), id("obj3")];
    (sim, ids)
}

#[test]
fn a_map_wormhole_starts_with_the_name_its_map_gives_it() {
    let (sim, [named, _, long]) = named_gates_world();
    let view = sim.view();
    let o = &view.mission_objects;
    assert_eq!(o.gate_name(named), Some(&b" Quux\xFF Rift "[..]));
    // Cut to what the engine's buffer keeps.
    assert_eq!(o.gate_name(long), Some(&[b'x'; GATE_NAME_BYTES][..]));
    // A name on an object that is no wormhole is not kept.
    assert_eq!(o.gate_names.len(), 2);
    let back = reload(&sim);
    assert_eq!(back.view().mission_objects.gate_name(named), Some(&b" Quux\xFF Rift "[..]));
}

#[test]
fn a_map_wormhole_without_a_name_has_none_beside_a_named_one() {
    let (sim, [named, plain, _]) = named_gates_world();
    let view = sim.view();
    assert_eq!(view.mission_objects.gate_name(named), Some(&b" Quux\xFF Rift "[..]));
    assert_eq!(view.mission_objects.gate_name(plain), None);
}

#[test]
fn a_script_name_replaces_the_map_name() {
    let (mut sim, [named, plain, _]) = named_gates_world();
    assert_eq!(sim.view().mission_objects.gate_name(named), Some(&b" Quux\xFF Rift "[..]));
    assert!(write(&mut sim, PlayerId::SCRIPT, named, ScriptObjectWrite::GateName(b"Corge".to_vec())));
    assert!(write(&mut sim, PlayerId::SCRIPT, plain, ScriptObjectWrite::GateName(b"Grault".to_vec())));
    sim.step(&[]);
    let sim = reload(&sim);
    let view = sim.view();
    assert_eq!((view.mission_objects.gate_name(named), view.mission_objects.gate_name(plain)), (Some(&b"Corge"[..]), Some(&b"Grault"[..])));
}
