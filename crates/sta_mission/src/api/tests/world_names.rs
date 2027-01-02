//! The freighter, resource node, planet, orbital station, storm, nebula and wormhole names of
//! MMM's loader (#2028 batch R3, part 2), as the Roots loader (`mmm_loader.dll`, read from its
//! source and binary, static) gives them. Made-up names and values; the sim rows are written into
//! the view by hand (the sim side is tested in `sta_sim`: `economy::script_world_tests`,
//! `specials::a2_tests`, `production::orbit_tests`).

use sta_content::stock_special::Hazard;
use sta_content::{ContentDb, MapDef, NebulaPathing, Profile, UnitDef};
use sta_sim::command::{FreighterHold, ScriptObjectWrite};
use sta_sim::mission_objects::{FieldKind, FieldRow, FreighterRow, NodeRow, OrbitalRow};

use super::*;

const NAMES: [&str; 8] = ["w_hauler", "w_rock", "w_globe", "w_ring", "w_storm", "w_ball", "w_cloud", "w_gate"];

struct Scene {
    rt: MissionRuntime,
    /// hauler, rock, globe, ring, storm, ball, cloud, gate
    ids: [EntityId; 8],
}

fn unit(name: &str, class: &str) -> UnitDef {
    let mut d = UnitDef::new(name, class);
    d.hull = Fixed::from_int(100);
    d.radius = Fixed::from_int(10);
    d
}

fn scene(owner_of_globe: PlayerId) -> Scene {
    scene_with(owner_of_globe, false)
}

/// `written`: the view carries a gate name and a nebula switch the sim kept from earlier writes.
fn scene_with(owner_of_globe: PlayerId, written: bool) -> Scene {
    let mut rock = unit("w_rock", "moon");
    rock.resource = Some(0);
    let mut globe = unit("w_globe", "planet");
    globe.resource = Some(1);
    let mut ring = unit("w_ring", "mining");
    ring.orbit_time = Some(Fixed::from_int(60));
    let mut storm = unit("w_storm", "ionstorm_obj");
    storm.special_hazard = Some(Hazard { radius: Fixed::from_int(50), damage: Fixed::ONE, lifetime: 90, storm: None });
    let mut cloud = unit("w_cloud", "nebula_obj");
    cloud.nebula_pathing = Some(NebulaPathing { cost: None, planned: true, build_inside: true, cost_authoritative: false });
    let mut hauler = unit("w_hauler", "freighter");
    hauler.race = "zeta".into();
    let mut b = ContentDb::builder().profile(Profile::Fo4);
    for d in [hauler, rock, globe, ring, storm, unit("w_ball", "u_ball_obj"), cloud, unit("w_gate", "wormhole_obj")] {
        b = b.unit(d);
    }
    let db = Arc::new(b.build().unwrap());
    let seat = |n| PlayerSetup { id: PlayerId(n), team: TeamId(n), race: "zeta".into(), control: Control::Idle };
    let setup = GameSetup { seed: 3, map: Arc::new(MapDef::empty()), content: db.clone(), players: vec![seat(0)], options: GameOptions::default() };
    let mut sim = Sim::from_setup(&setup);
    let ids = NAMES.map(|odf| {
        let key = db.key(odf).unwrap();
        let owner = match odf {
            "w_hauler" | "w_ring" => PlayerId(0),
            _ => sta_sim::world::NEUTRAL,
        };
        sim.spawn_def(key, owner, Vec3::from_f32([key.0 as f32 * 500.0, 0.0, 0.0]), (Fixed::ONE, Fixed::ZERO)).unwrap()
    });
    let [hauler, rock, globe, ring, storm, ball, cloud, gate] = ids;
    let mut view = (*sim.view()).clone();
    // A planet spawns neutral; a colony's owner is the planet unit's.
    view.units.iter_mut().find(|u| u.id == globe).unwrap().owner = owner_of_globe;
    let o = &mut view.mission_objects;
    o.freighters = vec![FreighterRow {
        id: hauler,
        resource: 1,
        amount: Fixed::from_int(30),
        holds: [100, 80, 0, 0].map(Fixed::from_int),
        source: Some(rock),
        station: Some(ring),
        dropping_off: true,
    }];
    o.nodes = vec![NodeRow { id: rock, infinite: false, miner: Some(hauler), orbital: None }, NodeRow { id: globe, infinite: true, miner: None, orbital: Some(ring) }];
    o.nodes.sort_by_key(|r| r.id);
    o.fields = vec![
        FieldRow { id: storm, kind: FieldKind::IonStorm, state: 3, time_left: Fixed::from_int(4), owner: None },
        FieldRow { id: ball, kind: FieldKind::UtritiumBall, state: 0, time_left: Fixed::from_int(7), owner: None },
    ];
    o.orbitals = vec![OrbitalRow { id: ring, planet: globe, bearing: Fixed::from_f64(0.5) }];
    o.holding_beams = vec![(ring, 2)];
    if owner_of_globe != sta_sim::world::NEUTRAL {
        // Taken from another race, whose people are still leaving.
        o.last_races = vec![(globe, "eta".into())];
    }
    if written {
        o.gate_names = vec![(gate, b"Old Gate".to_vec())];
        o.nebula_build = vec![(cloud, false)];
    }
    let cfg = MissionConfig { content: Some(db), view: Some(view), ..MissionConfig::default() };
    let rt = MissionRuntime::from_source_with(
        "missions/T.lua",
        "function U(odf) return EntityFinder(function(e) return e.odf == odf .. '.odf' end):findOne() end",
        1,
        cfg,
    );
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    Scene { rt, ids }
}

fn counted(rt: &MissionRuntime, name: &str) -> bool {
    rt.unsupported().iter().any(|(k, _)| k.contains(name))
}

fn edits(rt: &mut MissionRuntime) -> Vec<CommandKind> {
    rt.take_commands().into_iter().map(|c| c.kind).collect()
}

#[test]
fn a_freighter_reads_its_hold_its_job_and_its_station() {
    let s = scene(PlayerId(0));
    let [hauler, rock, _, ring, ..] = s.ids;
    let read: (f64, i64, f64, f64, f64, f64, f64, f64) = s.rt.eval(
        "local f = U('w_hauler')
         return f.amount, f.resource, f.spaceRemaining, f.maxAmount, f:getMaxAmount(Container.Type.Dilithium),
                f:getMaxAmount(Container.Type.Crew), f:getMaxAmount(6), f:getMaxAmount(-1)",
    ).unwrap();
    // Holding 30 of the second stock resource (number 3), whose hold is 80.
    assert_eq!(read, (30.0, 3, 50.0, 80.0, 100.0, 0.0, 0.0, 0.0));
    let job: (bool, u32, u32) = s.rt.eval("local f = U('w_hauler'); return f.droppingOff, f.source.id, f.station.id").unwrap();
    assert_eq!(job, (true, rock.0, ring.0));
    assert!(s.rt.unsupported().is_empty(), "{:?}", s.rt.unsupported());
    let _ = hauler;
}

#[test]
fn a_freighter_hold_write_is_a_sim_edit_read_back_at_once() {
    let mut s = scene(PlayerId(0));
    let [hauler, ..] = s.ids;
    let read: (f64, i64, f64) = s.rt.eval(
        "local f = U('w_hauler'); f.amount = 12; f.resource = Container.Type.Dilithium
         return f.amount, f.resource, f.spaceRemaining",
    ).unwrap();
    assert_eq!(read, (12.0, 2, 88.0));
    assert_eq!(edits(&mut s.rt), [
        CommandKind::Edit(Edit::FreighterHold(hauler, FreighterHold::Amount(Fixed::from_int(12)))),
        CommandKind::Edit(Edit::FreighterHold(hauler, FreighterHold::Resource(0))),
    ]);
    s.rt.eval::<()>("U('w_hauler').resource = Container.Type.Crew").unwrap();
    assert!(edits(&mut s.rt).is_empty());
    assert!(counted(&s.rt, "Freighter.resource"), "crew in a hold: counted");
    let stored: f64 = s.rt.eval("local r = U('w_rock'); r.amount = 4; return r.amount").unwrap();
    assert_eq!(stored, 4.0, "a name the class does not have is kept on the handle");
    assert!(edits(&mut s.rt).is_empty());
}

#[test]
fn a_resource_node_reads_its_flag_its_miner_and_its_orbital_station() {
    let mut s = scene(PlayerId(0));
    let [hauler, rock, _, ring, ..] = s.ids;
    let read: (bool, u32, bool, bool, u32, bool) = s.rt.eval(
        "local r, g = U('w_rock'), U('w_globe')
         return r.infinite, r.miner.id, r.orbitalStation == nil, g.infinite, g.orbitalStation.id, g.miner == nil",
    ).unwrap();
    assert_eq!(read, (false, hauler.0, true, true, ring.0, true));
    assert!(s.rt.unsupported().is_empty(), "{:?}", s.rt.unsupported());
    let back: bool = s.rt.eval("local r = U('w_rock'); r.infinite = true; return r.infinite").unwrap();
    assert!(back);
    assert_eq!(edits(&mut s.rt), [CommandKind::Edit(Edit::NodeInfinite(rock, true))]);
    let none: bool = s.rt.eval("return U('w_hauler').miner == nil").unwrap();
    assert!(none);
    assert!(counted(&s.rt, "ResourceInterface.miner"), "the original crashes on anything but a node");
}

#[test]
fn a_planet_reads_the_race_it_last_lived_under_and_its_shield_flag() {
    let mut s = scene(PlayerId(0));
    let [_, _, globe, ..] = s.ids;
    let read: (String, bool) = s.rt.eval("local g = U('w_globe'); return g.oldRace.name, g.hasShields").unwrap();
    assert_eq!(read, ("eta".into(), false), "not its new holder's yet");
    assert!(s.rt.eval::<bool>("local g = U('w_globe'); g.hasShields = true; return g.hasShields").unwrap(), "the raw flag reads back");
    assert_eq!(edits(&mut s.rt), [CommandKind::Edit(Edit::ScriptObject(globe, ScriptObjectWrite::PlanetShields(true)))]);
    let neutral = scene(sta_sim::world::NEUTRAL);
    let none: bool = neutral.rt.eval("return U('w_globe').oldRace == nil").unwrap();
    assert!(none, "a planet no one holds has had no race");
}

#[test]
fn an_orbital_station_reads_and_writes_its_bearing_and_holding_beams() {
    let mut s = scene(PlayerId(0));
    let [.., ring, _, _, _, _] = s.ids;
    let read: (f64, i64) = s.rt.eval("local o = U('w_ring'); return o.orbitalOmega, o.numberOfHoldingBeams").unwrap();
    assert_eq!(read, (f64::from(Fixed::from_f64(0.5).to_f32()), 2));
    let back: (f64, i64) = s.rt.eval("local o = U('w_ring'); o.orbitalOmega = 2; o.numberOfHoldingBeams = 5; return o.orbitalOmega, o.numberOfHoldingBeams").unwrap();
    assert_eq!(back, (2.0, 5));
    assert_eq!(edits(&mut s.rt), [
        CommandKind::Edit(Edit::OrbitBearing(ring, Fixed::from_int(2))),
        CommandKind::Edit(Edit::ScriptObject(ring, ScriptObjectWrite::HoldingBeams(5))),
    ]);
    let turned: f64 = s.rt.eval("local o = U('w_ring'); o.orbitalOmega = 7; return o.orbitalOmega").unwrap();
    assert!((turned - (7.0 - std::f64::consts::TAU)).abs() < 1e-9, "read back as the sim keeps it, -pi to pi: {turned}");
    s.rt.eval::<()>("local _ = U('w_hauler').orbitalOmega").unwrap();
    assert!(counted(&s.rt, "orbitalOmega"), "a freighter has no such name");
}

#[test]
fn storms_and_balls_read_their_phase_and_time_left_and_take_a_write() {
    let mut s = scene(PlayerId(0));
    let [.., storm, ball, _, _] = s.ids;
    let read: (i64, bool, f64, f64) = s.rt.eval(
        "local t = U('w_storm'); return t.state, t.state == IonStorm.State.Opening, t.timeLeft, U('w_ball').timeLeft",
    ).unwrap();
    assert_eq!(read, (3, true, 4.0, 7.0));
    let states: (i64, i64, i64, i64, i64, i64, i64) = s.rt.eval(
        "local i, m = IonStorm.State, Mine.State; return i.Closed, i.Closing, i.Open, i.Opening, m.Deploy, m.Detect, m.Chase",
    ).unwrap();
    assert_eq!(states, (0, 1, 2, 3, 0, 1, 2));
    let back: (f64, f64) = s.rt.eval("local t = U('w_storm'); t.timeLeft = 9; local b = U('w_ball'); b.timeLeft = -3; return t.timeLeft, b.timeLeft").unwrap();
    assert_eq!(back, (9.0, 0.0), "none left below zero, as the sim keeps it");
    assert_eq!(edits(&mut s.rt), [
        CommandKind::Edit(Edit::FieldTimeLeft(storm, Fixed::from_int(9))),
        CommandKind::Edit(Edit::FieldTimeLeft(ball, Fixed::from_int(-3))),
    ]);
    assert!(s.rt.unsupported().is_empty(), "{:?}", s.rt.unsupported());
}

#[test]
fn a_nebula_allows_construction_from_its_class_until_a_script_writes_it() {
    let mut s = scene_with(PlayerId(0), true);
    let cloud = s.ids[6];
    // The view row is a write the sim kept; written again, the value reads back at once.
    let read: (bool, bool) = s.rt.eval("local n = U('w_cloud'); local a = n.allowConstruction; n.allowConstruction = true; return a, n.allowConstruction").unwrap();
    assert_eq!(read, (false, true));
    assert_eq!(edits(&mut s.rt), [CommandKind::Edit(Edit::ScriptObject(cloud, ScriptObjectWrite::AllowConstruction(true)))]);
}

#[test]
fn a_nebula_no_script_wrote_reads_its_class() {
    let s = scene(PlayerId(0));
    let read: bool = s.rt.eval("return U('w_cloud').allowConstruction").unwrap();
    assert!(read, "the class's canWeBuildInHere");
}

#[test]
fn a_wormhole_name_is_its_display_name() {
    let s = scene(PlayerId(0));
    let gate = s.ids[7];
    let fresh: String = s.rt.eval("return U('w_gate').name").unwrap();
    assert_eq!(fresh, "", "no name before a script writes one");
    let mut s = scene_with(PlayerId(0), true);
    let read: (String, String) = s.rt.eval(
        "local g = U('w_gate'); local before = g.name; g.name = 'Far Gate'; return before, g.name",
    ).unwrap();
    assert_eq!(read, ("Old Gate".into(), "Far Gate".into()));
    let long: i64 = s.rt.eval("local g = U('w_gate'); g.name = string.rep('x', 200); return #g.name").unwrap();
    assert_eq!(long, 127, "the engine keeps 127 characters");
    assert_eq!(edits(&mut s.rt), [
        CommandKind::Edit(Edit::ScriptObject(gate, ScriptObjectWrite::GateName(b"Far Gate".to_vec()))),
        CommandKind::Edit(Edit::ScriptObject(gate, ScriptObjectWrite::GateName(vec![b'x'; 127]))),
    ], "a gate's name is no unit name edit");
}

/// Three map wormholes, the first and third named by the map file, run through the sim's view.
fn map_gates() -> (MissionRuntime, Vec<EntityId>) {
    let db = Arc::new(ContentDb::builder().profile(Profile::Fo4).unit(unit("w_gate", "wormhole_obj")).build().unwrap());
    let mut map = MapDef::empty();
    for i in 0..3 {
        let pos = Vec3::from_f32([i as f32 * 900.0, 0.0, 0.0]);
        let label = Some(format!("g{i}"));
        map.objects.push(sta_content::MapObject { odf: "w_gate".into(), owner: None, pos, heading: (Fixed::ONE, Fixed::ZERO), label, initial: None });
    }
    map.wormhole_names = vec![
        sta_content::WormholeName { gate: 0, name: b"Quux Rift".to_vec() },
        // Blanks and a byte that is no UTF-8 are part of the name.
        sta_content::WormholeName { gate: 2, name: b" Corge\xFF ".to_vec() },
    ];
    let seat = PlayerSetup { id: PlayerId(0), team: TeamId(0), race: "zeta".into(), control: Control::Idle };
    let setup = GameSetup { seed: 3, map: Arc::new(map), content: db.clone(), players: vec![seat], options: GameOptions::default() };
    let sim = Sim::from_setup(&setup);
    let ids = (0..3).map(|i| sim.labels.iter().find(|(_, l)| l.as_str() == format!("g{i}")).map(|(id, _)| id).unwrap()).collect();
    let cfg = MissionConfig { content: Some(db), view: Some((*sim.view()).clone()), ..MissionConfig::default() };
    let rt = MissionRuntime::from_source_with(
        "missions/T.lua",
        "function G(i) return EntityFinder(function(e) return e.odf == 'w_gate.odf' and e.position.x > i * 900 - 1 and e.position.x < i * 900 + 1 end):findOne() end",
        1,
        cfg,
    );
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    (rt, ids)
}

#[test]
fn a_map_wormhole_answers_the_name_its_map_gives_it() {
    let (rt, _) = map_gates();
    let read: String = rt.eval("return G(0).name").unwrap();
    assert_eq!(read, "Quux Rift");
}

#[test]
fn a_map_wormhole_without_a_map_name_answers_empty() {
    let (rt, _) = map_gates();
    let read: (Vec<u8>, Vec<u8>) = rt.eval("return {G(1).name:byte(1, -1)}, {G(2).name:byte(1, -1)}").unwrap();
    assert_eq!(read, (Vec::new(), b" Corge\xFF ".to_vec()), "the names stay on their own gates, as stored");
}

#[test]
fn a_script_name_replaces_a_map_wormhole_name() {
    let (mut rt, ids) = map_gates();
    let read: (Vec<u8>, Vec<u8>) =
        rt.eval("local g = G(2); local before = g.name; g.name = ' Gr\\233ault'; return {before:byte(1, -1)}, {g.name:byte(1, -1)}").unwrap();
    assert_eq!(read, (b" Corge\xFF ".to_vec(), b" Gr\xE9ault".to_vec()));
    // The script's bytes as given: a byte that is no UTF-8 is not replaced.
    assert_eq!(edits(&mut rt), [CommandKind::Edit(Edit::ScriptObject(ids[2], ScriptObjectWrite::GateName(b" Gr\xE9ault".to_vec())))]);
}

#[test]
fn a_script_wormhole_name_is_cut_at_the_engine_byte_limit() {
    let (mut rt, ids) = map_gates();
    // 64 two-byte characters: the last one spans bytes 127 and 128, and the cut keeps its first byte,
    // as the engine's byte copy does.
    let len: i64 = rt.eval("local g = G(1); g.name = string.rep('\\195\\169', 64); return #g.name").unwrap();
    assert_eq!(len, 127);
    let mut want = "é".repeat(64).into_bytes();
    want.truncate(127);
    assert_eq!(want.last(), Some(&0xC3));
    // A NUL ends the name, as the engine copies a C string.
    let short: i64 = rt.eval("local g = G(0); g.name = 'ab\\0cd'; return #g.name").unwrap();
    assert_eq!(short, 2);
    assert_eq!(edits(&mut rt), [CommandKind::Edit(Edit::ScriptObject(ids[1], ScriptObjectWrite::GateName(want))),
        CommandKind::Edit(Edit::ScriptObject(ids[0], ScriptObjectWrite::GateName(b"ab".to_vec())))]);
}
