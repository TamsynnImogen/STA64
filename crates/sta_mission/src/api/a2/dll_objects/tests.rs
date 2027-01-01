//! Tests of the object-creation, search and flag calls. Fixtures are authored
//! here (fake content, two players); no installed game data.

use std::sync::Arc;

use sta_content::{ContentDb, MapDef, fake};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};
use sta_sim::command::{Command, CommandKind, Edit, Order, Subsystem};
use sta_sim::setup::{Control, Controller, GameOptions, GameSetup, PlayerSetup};
use sta_sim::view::WorldView;
use sta_sim::{Sim, SimEvent, WorldSource};

use crate::api::MissionConfig;
use crate::runtime::MissionRuntime;

struct Scene {
    view: WorldView,
    db: Arc<ContentDb>,
    /// Cruisers of player 0 (x=0) and 1 (x=100), a player-0 station (x=300),
    /// a far player-1 frigate (x=5000).
    ids: [EntityId; 4],
}

fn game(db: &Arc<ContentDb>) -> GameSetup {
    let seat = |n| PlayerSetup { id: PlayerId(n), team: TeamId(n), race: "fx".into(), control: Control::Idle };
    GameSetup {
        seed: 3,
        map: Arc::new(MapDef::empty()),
        content: db.clone(),
        players: vec![seat(0), seat(1)],
        options: GameOptions::default(),
    }
}

fn scene() -> Scene {
    let db = Arc::new(fake::db());
    let mut sim = Sim::from_setup(&game(&db));
    let spawn = |seq, odf: &str, player, x: f32| Command {
        player: PlayerId::SCRIPT,
        seq,
        kind: CommandKind::Edit(Edit::Spawn {
            odf: db.key(odf).expect("fake odf"),
            player: PlayerId(player),
            pos: Vec3::from_f32([x, 0.0, 0.0]),
            heading: (Fixed::ZERO, Fixed::ONE),
        }),
    };
    let out = sim.step(&[
        spawn(1, "fx_cruiser", 0, 0.0),
        spawn(2, "fx_cruiser", 1, 100.0),
        spawn(3, "fx_station", 0, 300.0),
        spawn(4, "fx_frigate", 1, 5000.0),
    ]);
    let at = |x: f32| out.view.units.iter().find(|u| u.pos == Vec3::from_f32([x, 0.0, 0.0])).unwrap().id;
    Scene { ids: [at(0.0), at(100.0), at(300.0), at(5000.0)], view: (*out.view).clone(), db }
}

fn runtime(s: &Scene) -> MissionRuntime {
    let cfg = MissionConfig {
        content: Some(s.db.clone()),
        view: Some(s.view.clone()),
        ..MissionConfig::default()
    };
    let rt = MissionRuntime::from_source_with("dll_objects.lua", "", 3, cfg);
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    rt.eval::<()>(&format!(
        "a, b, s, far = {}, {}, {}, {}; A2.paths.P = {{ {{x=10,y=0,z=0}}, {{x=20,y=0,z=0}} }}",
        s.ids[0].0, s.ids[1].0, s.ids[2].0, s.ids[3].0
    ))
    .unwrap();
    rt
}

fn unsupported(rt: &MissionRuntime, needle: &str) -> u32 {
    rt.unsupported().iter().filter(|(k, _)| k.contains(needle)).map(|(_, n)| *n).sum()
}

/// Deliver a step's receipts to the mission, as the host does.
fn advance(rt: &mut MissionRuntime, sim: &mut Sim) -> Vec<SimEvent> {
    let commands = rt.take_commands();
    let out = sim.step(&commands);
    rt.think(&out.view, &out.events, &mut Vec::new());
    out.events
}

#[test]
fn special_forces_flag_returns_the_handle_and_ignores_invalid_objects() {
    let s = scene();
    let mut rt = runtime(&s);
    assert_eq!(rt.eval::<i64>("return A2.SetSpecialForcesFlag(a, true)").unwrap(), i64::from(s.ids[0].0));
    assert_eq!(rt.eval::<i64>("return A2.SetSpecialForcesFlag(a, false)").unwrap(), i64::from(s.ids[0].0));
    // Native: absent objects return 0 and change nothing.
    assert_eq!(rt.eval::<i64>("return A2.SetSpecialForcesFlag(0, true)").unwrap(), 0);
    assert_eq!(rt.eval::<i64>("return A2.SetSpecialForcesFlag(999999, true)").unwrap(), 0);
    // The flag is the sim's switch: each valid call is one `Edit::SpecialForces`; an absent object queues nothing.
    let flags: Vec<_> = rt.take_commands().into_iter().map(|c| c.kind).collect();
    assert_eq!(
        flags,
        vec![
            CommandKind::Edit(Edit::SpecialForces(s.ids[0], true)),
            CommandKind::Edit(Edit::SpecialForces(s.ids[0], false)),
        ]
    );
    for bad in ["", "a", "a, 1", "a, true, 1", "'a', true", "-1, true", "a, 1"] {
        assert!(rt.eval::<()>(&format!("A2.SetSpecialForcesFlag({bad})")).is_err(), "{bad}");
    }
}

#[test]
fn recruit_takes_the_first_unflagged_craft_of_that_team_and_odf() {
    let s = scene();
    let mut rt = runtime(&s);
    // Team 1 owns the second cruiser and the frigate.
    let r: (bool, i64) = rt.eval("return A2.RecruitSpecialForces('fx_cruiser', 1, 0)").unwrap();
    assert_eq!(r, (true, i64::from(s.ids[1].0)));
    // Now flagged: the same request finds nothing and reports 0.
    let r: (bool, i64) = rt.eval("return A2.RecruitSpecialForces('fx_cruiser.odf', 1)").unwrap();
    assert_eq!(r, (false, 0));
    // A script flag has the same effect; clearing it frees the craft.
    rt.eval::<()>("A2.SetSpecialForcesFlag(far, true)").unwrap();
    let r: (bool, i64) = rt.eval("return A2.RecruitSpecialForces('fx_frigate', 1, 0)").unwrap();
    assert!(!r.0);
    rt.eval::<()>("A2.SetSpecialForcesFlag(far, false)").unwrap();
    let r: (bool, i64) = rt.eval("return A2.RecruitSpecialForces('FX_FRIGATE', 1, 0)").unwrap();
    assert_eq!(r, (true, i64::from(s.ids[3].0)));
    // Wrong team, null and unknown ODF: false and handle 0.
    for call in ["('fx_cruiser', 5, 0)", "(nil, 1, 0)", "('nothing', 1, 0)", "('', 1, 0)"] {
        let r: (bool, i64) = rt.eval(&format!("return A2.RecruitSpecialForces{call}")).unwrap();
        assert_eq!(r, (false, 0), "{call}");
    }
    assert!(rt.eval::<()>("A2.RecruitSpecialForces('fx_cruiser')").is_err());
    assert!(rt.eval::<()>("A2.RecruitSpecialForces('fx_cruiser', 'x', 0)").is_err());
    assert!(rt.take_commands().iter().all(|c| matches!(c.kind, CommandKind::Edit(Edit::SpecialForces(..)))), "recruiting only flags");
}

/// LUA-21: a `BuildObject` token with no object yet is no dead handle (the original's handle is usable
/// at once): the changed calls keep raising, and the raise taints the read, so a later end is blocked.
#[test]
fn a_pending_build_token_keeps_raising_in_the_dead_handle_calls_and_blocks_an_end() {
    let s = scene();
    let sim = Sim::from_setup(&game(&s.db));
    let cfg = MissionConfig { content: Some(s.db.clone()), view: Some((*sim.view()).clone()), ..MissionConfig::default() };
    let src = "A2.paths.Q = { {x=40,y=0,z=0}, {x=50,y=0,z=0} }; h = A2.BuildObject('fx_cruiser.odf', 1, 'Q', 1)";
    let rt = MissionRuntime::from_source_with("pending.lua", src, 3, cfg);
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    for call in ["GetDistance(h, h)", "GetDistance(0, h)", "GetDistance(99999, h)", "GetCrew(h)", "GetLocation(h)"] {
        let err = rt.eval::<()>(&format!("local _ = A2.{call}")).unwrap_err();
        assert!(err.to_string().contains("not alive"), "{call}: {err}");
    }
    rt.eval::<()>("A2.FailMission(0, 0)").unwrap();
    assert!(matches!(rt.mission_end(100), crate::runtime::MissionEndState::Blocked(_)));
}

/// #1445: the health of a `BuildObject` token whose object is not spawned yet is the hull the
/// object is built with; the read is no gap, so a later end stands.
#[test]
fn spawn_offsets_follow_the_reference_heading_and_face_it() {
    let mut s = scene();
    let reference = s.ids[1];
    let b = s.view.units.iter_mut().find(|unit| unit.id == reference).unwrap();
    b.heading = (Fixed::ONE, Fixed::ZERO);
    let mut rt = runtime(&s);
    assert!(rt.eval::<bool>("return A2.BuildObject('fx_cruiser', 0, b, 25, 13, 0) > 0").unwrap());
    let commands = rt.take_commands();
    assert!(matches!(&commands[..], [Command { kind: CommandKind::Edit(Edit::SpawnRequest { pos, heading, .. }), .. }]
        if *pos == Vec3::from_f32([100.0, 13.0, -25.0]) && *heading == (Fixed::ZERO, Fixed::ONE)), "{commands:?}");
}

#[test]
fn same_step_type_and_speed_queries_can_order_a_newly_built_ship() {
    let db = Arc::new(fake::db());
    let mut sim = Sim::from_setup(&game(&db));
    let cfg = MissionConfig { content: Some(db.clone()), view: Some((*sim.view()).clone()), ..MissionConfig::default() };
    let src = "
        assert(SI == A2)
        A2.paths.Q = {{x=400,y=0,z=0}, {x=600,y=0,z=0}}
        h = A2.BuildObject('fx_cruiser', 1, 'Q', 0)
        assert(A2.IsOdf(h, 'FX_CRUISER.ODF'))
        assert(not A2.IsOdf(h, 'fx_frigate'))
        A2.SetSpecialForcesFlag(h, true)
        A2.Patrol(h, 'Q')
        A2.SetImpulseSpeed(h, A2.GetImpulseSpeed(h) / 2)
    ";
    let mut rt = MissionRuntime::from_source_with("same_step.lua", src, 3, cfg);
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    let out = sim.step(&rt.take_commands());
    let id = out.events.iter().find_map(|event| match event {
        SimEvent::ScriptSpawned { id, .. } => Some(*id),
        _ => None,
    }).expect("the ship spawned");
    let mut resumed = Vec::new();
    rt.think(&out.view, &out.events, &mut resumed);
    sim.step(&resumed);
    let def = db.unit(db.key("fx_cruiser").unwrap()).unwrap();
    let expected = def.movement.max_speed / Fixed::from_int(2);
    assert!(expected > Fixed::ZERO);
    assert_eq!(sim.unit(id).unwrap().stats.max_speed, expected, "{resumed:?}, {:?}", rt.unsupported());
    assert_ne!(sim.unit(id).unwrap().target, None);
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    assert!(rt.unsupported().is_empty(), "{:?}", rt.unsupported());
}

#[test]
fn a_pending_build_token_answers_its_health_from_its_definition() {
    let s = scene();
    let sim = Sim::from_setup(&game(&s.db));
    let cfg = MissionConfig { content: Some(s.db.clone()), view: Some((*sim.view()).clone()), ..MissionConfig::default() };
    let src = "A2.paths.Q = { {x=40,y=0,z=0}, {x=50,y=0,z=0} }; h = A2.BuildObject('fx_cruiser.odf', 1, 'Q', 1)";
    let rt = MissionRuntime::from_source_with("pending_health.lua", src, 3, cfg);
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    let def = s.db.unit(s.db.key("fx_cruiser").expect("key")).expect("def");
    let max = def.hull.to_f32() as f64;
    let current = def.initial_hull.unwrap_or(def.hull).to_f32() as f64;
    assert!(max > 0.0);
    assert_eq!(rt.eval::<f64>("return A2.GetMaxHealth(h)").unwrap(), max);
    assert_eq!(rt.eval::<f64>("return A2.GetCurrentHealth(h)").unwrap(), current);
    rt.eval::<()>("A2.FailMission(0, 0)").unwrap();
    assert_eq!(rt.mission_end(100), crate::runtime::MissionEndState::Ended { won: false });
}

#[test]
fn build_object_queues_a_spawn_and_its_handle_resolves_after_the_receipt() {
    let s = scene();
    let mut sim = Sim::from_setup(&game(&s.db));
    let cfg = MissionConfig { content: Some(s.db.clone()), view: Some((*sim.view()).clone()), ..MissionConfig::default() };
    let src = "A2.paths.Q = { {x=40,y=0,z=0}, {x=50,y=0,z=0} }; h = A2.BuildObject('fx_cruiser.odf', 1, 'Q', 1); \
               f = A2.SetSpecialForcesFlag(h, true)";
    let mut rt = MissionRuntime::from_source_with("build.lua", src, 3, cfg);
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    let token: u32 = rt.eval("return h").unwrap();
    assert!(token >= super::TOKEN_BASE);
    // The pending token is flagged at once and is no object yet.
    assert_eq!(rt.eval::<u32>("return f").unwrap(), token);
    assert!(!rt.eval::<bool>("return A2.Exists(h)").unwrap());
    let commands = rt.take_commands();
    assert!(matches!(&commands[0].kind, CommandKind::Edit(Edit::SpawnRequest { player, pos, .. })
        if *player == PlayerId(1) && *pos == Vec3::from_f32([50.0, 0.0, 0.0])));
    let out = sim.step(&commands);
    let id = out.events.iter().find_map(|e| match e { SimEvent::ScriptSpawned { id, .. } => Some(*id), _ => None }).unwrap();
    let mut resumed = Vec::new();
    rt.think(&out.view, &out.events, &mut resumed);
    let flagged = sim.step(&resumed);
    rt.think(&flagged.view, &flagged.events, &mut Vec::new());
    // Every A2 call now accepts the token as the real object.
    assert!(rt.eval::<bool>("return A2.Exists(h) and A2.IsAlive(h)").unwrap());
    assert_eq!(rt.eval::<f64>("return A2.GetLocation(h).x").unwrap(), 50.0);
    // The flag followed the object: recruiting skips it.
    let r: (bool, i64) = rt.eval("return A2.RecruitSpecialForces('fx_cruiser', 1, 0)").unwrap();
    assert_eq!(r, (false, 0));
    rt.eval::<()>("A2.SetSpecialForcesFlag(h, false)").unwrap();
    let r: (bool, i64) = rt.eval("return A2.RecruitSpecialForces('fx_cruiser', 1, 0)").unwrap();
    assert_eq!(r, (true, i64::from(id.0)));
    rt.eval::<()>("A2.RemoveObject(h)").unwrap();
    assert!(matches!(rt.take_commands().last().unwrap().kind, CommandKind::Edit(Edit::Remove(k)) if k == id));
}

#[test]
fn build_object_edge_cases() {
    let s = scene();
    let mut rt = runtime(&s);
    // A point beyond the path returns 0 and queues nothing.
    assert_eq!(rt.eval::<i64>("return A2.BuildObject('fx_cruiser', 0, 'P', 2)").unwrap(), 0);
    assert_eq!(rt.eval::<i64>("return A2.BuildObject('fx_cruiser', 0, 'P', -1)").unwrap(), 0);
    // An unknown ODF returns 0 and is counted.
    assert_eq!(rt.eval::<i64>("return A2.BuildObject('no_such_odf', 0, 'P', 0)").unwrap(), 0);
    assert_eq!(unsupported(&rt, "BuildObject: unknown ODF"), 1);
    assert!(rt.take_commands().is_empty());
    // A path the map does not have: the engine's lookup is null, the call returns 0 (LUA-18).
    assert_eq!(rt.eval::<i64>("return A2.BuildObject('fx_cruiser', 0, 'NOPE', 0)").unwrap(), 0);
    assert_eq!(unsupported(&rt, "not in A2.paths"), 0);
    assert!(rt.take_commands().is_empty());
    // Path names match exactly: a name that differs in case finds nothing (read from the
    // executable, static).
    assert_eq!(rt.eval::<i64>("return A2.BuildObject('fx_cruiser', 0, 'p', 0)").unwrap(), 0);
    // Object form: at the object's position; an offset is not measured.
    rt.take_commands();
    assert!(rt.eval::<i64>("return A2.BuildObject('fx_cruiser', 1, b, 0, 0, 0)").unwrap() >= i64::from(super::TOKEN_BASE));
    let spawned = rt.take_commands();
    assert!(matches!(&spawned[0].kind, CommandKind::Edit(Edit::SpawnRequest { pos, .. }) if *pos == Vec3::from_f32([100.0, 0.0, 0.0])));
    assert_eq!(rt.eval::<i64>("return A2.BuildObject('fx_cruiser', 1, 999999, 0, 0, 0)").unwrap(), 0);
    // Bad shapes.
    for bad in ["", "'fx_cruiser', 0", "'fx_cruiser', 0, 'P'", "nil, 0, 'P', 0", "'fx_cruiser', 9, 'P', 0", "'fx_cruiser', 0, 'P', 'x'"] {
        assert!(rt.eval::<()>(&format!("A2.BuildObject({bad})")).is_err(), "{bad}");
    }
}

#[test]
fn nearest_searches_follow_the_native_filters() {
    let s = scene();
    let mut rt = runtime(&s);
    let near = |rt: &mut MissionRuntime, call: &str| rt.eval::<i64>(&format!("return {call}")).unwrap();
    let (a, b, st, far) = (i64::from(s.ids[0].0), i64::from(s.ids[1].0), i64::from(s.ids[2].0), i64::from(s.ids[3].0));
    let v = |x: i32| format!("Vector({x}, 0, 0)");
    // Nearest of any team, then by team and ODF.
    assert_eq!(near(&mut rt, &format!("A2.GetNearestObjectNearPosition({}, 50, -1, nil, -1, false, 0)", v(90))), b);
    assert_eq!(near(&mut rt, &format!("A2.GetNearestObjectNearPosition({}, 500, 0, nil, -1, false, 0)", v(90))), a);
    assert_eq!(near(&mut rt, &format!("A2.GetNearestObjectNearPosition({}, 500, 0, 'fx_station.odf', -1, false, 0)", v(90))), st);
    // Radius is inclusive; nothing within returns 0; negative is unlimited.
    assert_eq!(near(&mut rt, &format!("A2.GetNearestObjectNearPosition({}, 10, -1, nil, -1, false, 0)", v(90))), b);
    assert_eq!(near(&mut rt, &format!("A2.GetNearestObjectNearPosition({}, 9.9, -1, nil, -1, false, 0)", v(90))), 0);
    assert_eq!(near(&mut rt, &format!("A2.GetNearestObjectNearPosition({}, -1, 1, 'fx_frigate', -1, false, 0)", v(0))), far);
    // Exclusion by handle; a tie goes to the later unit (b and s are 100 from x=200).
    assert_eq!(near(&mut rt, &format!("A2.GetNearestObjectNearPosition({}, 150, -1, nil, -1, false, b)", v(100))), a);
    assert_eq!(near(&mut rt, &format!("A2.GetNearestObjectNearPosition({}, 150, -1, nil, -1, false, 0)", v(200))), st);
    // NearMe never returns the object itself.
    assert_eq!(near(&mut rt, "A2.GetNearestObjectNearMe(a, 500, -1, nil, -1, false)"), b);
    assert_eq!(near(&mut rt, "A2.GetNearestObjectNearMe(a, 50, -1, nil, -1, false)"), 0);
    assert_eq!(near(&mut rt, "A2.GetNearestObjectNearMe(999999, 50, -1, nil, -1, false)"), 0);
    // A mask other than -1 is a team the object must be visible to (`lua36_tests`).
    // Shapes.
    assert!(rt.eval::<()>("A2.GetNearestObjectNearMe(a, 50, -1, nil, -1)").is_err());
    assert!(rt.eval::<()>("A2.GetNearestObjectNearPosition(1, 50, -1, nil, -1, false, 0)").is_err());
    assert!(rt.take_commands().is_empty());
}

#[test]
fn the_perceived_flag_also_requires_the_perceived_team() {
    let s = scene();
    let mut sim = Sim::from_setup(&game(&s.db));
    let spawn = Command {
        player: PlayerId::SCRIPT,
        seq: 1,
        kind: CommandKind::Edit(Edit::Spawn {
            odf: s.db.key("fx_cruiser").unwrap(),
            player: PlayerId(0),
            pos: Vec3::from_f32([0.0, 0.0, 0.0]),
            heading: (Fixed::ZERO, Fixed::ONE),
        }),
    };
    let first = sim.step(&[spawn]);
    let id = first.view.units[0].id;
    let cfg = MissionConfig { content: Some(s.db.clone()), view: Some((*first.view).clone()), ..MissionConfig::default() };
    let mut rt = MissionRuntime::from_source_with("p.lua", "", 3, cfg);
    rt.eval::<()>(&format!("u = {}", id.0)).unwrap();
    // Real team 0, perceived 0: matches team 0 either way, never team 1.
    let q = |rt: &mut MissionRuntime, team: i32, perceived: bool| {
        rt.eval::<i64>(&format!("return A2.GetNearestObjectNearPosition(Vector(0,0,0), -1, {team}, nil, -1, {perceived}, 0)")).unwrap()
    };
    assert_eq!(q(&mut rt, 0, false), i64::from(id.0));
    assert_eq!(q(&mut rt, 0, true), i64::from(id.0));
    rt.eval::<()>("A2.SetPerceivedTeam(u, 1)").unwrap();
    let out = sim.step(&rt.take_commands());
    rt.think(&out.view, &out.events, &mut Vec::new());
    assert_eq!(q(&mut rt, 0, false), i64::from(id.0));
    assert_eq!(q(&mut rt, 0, true), 0, "perceived team differs");
    assert_eq!(q(&mut rt, 1, true), 0, "real team differs");
}

#[test]
fn first_craft_is_the_first_live_unit_or_zero() {
    let s = scene();
    let rt = runtime(&s);
    assert_eq!(rt.eval::<i64>("return A2.GetFirstCraft()").unwrap(), i64::from(s.ids[0].0));
    assert!(rt.eval::<()>("A2.GetFirstCraft(1)").is_err());
    let sim = Sim::from_setup(&game(&s.db));
    let cfg = MissionConfig { content: Some(s.db.clone()), view: Some((*sim.view()).clone()), ..MissionConfig::default() };
    let empty = MissionRuntime::from_source_with("e.lua", "", 3, cfg);
    assert_eq!(empty.eval::<i64>("return A2.GetFirstCraft()").unwrap(), 0);
}

#[test]
fn path_locations_read_the_host_path_table() {
    let s = scene();
    let rt = runtime(&s);
    assert_eq!(rt.eval::<(f64, f64)>("local p = A2.GetLocation('P', 1); return p.x, p.z").unwrap(), (20.0, 0.0));
    // The handle form is unchanged.
    assert_eq!(rt.eval::<f64>("return A2.GetLocation(b).x").unwrap(), 100.0);
    // LUA-18: an absent path or point (the engine's lookup or bounds test fails): the default vector.
    for call in ["A2.GetLocation('P', 2)", "A2.GetLocation('P', -1)", "A2.GetLocation('NOPE', 0)"] {
        let v: (f64, f64, f64) = rt.eval(&format!("local p = {call}; return p.x, p.y, p.z")).unwrap();
        assert_eq!(v, (0.0, 0.0, 0.0), "{call}");
    }
    assert_eq!(unsupported(&rt, "A2.GetLocation"), 0);
    let noted: Vec<String> = rt.absent_paths().into_iter().map(|(k, _)| k).collect();
    assert!(noted.contains(&"absent path 'NOPE' (A2.GetLocation)".to_owned()), "{noted:?}");
    assert!(noted.contains(&"path 'P' point 2 out of range (A2.GetLocation)".to_owned()), "{noted:?}");
    // A path of no points has no point at any index: the default vector, not a gap (read from
    // the executable, static).
    rt.eval::<()>("A2.paths.E = {}").unwrap();
    let v: (f64, f64, f64) = rt.eval("local p = A2.GetLocation('E', 0); return p.x, p.y, p.z").unwrap();
    assert_eq!(v, (0.0, 0.0, 0.0));
    assert_eq!(unsupported(&rt, "has no points"), 0);
    // BuildObject treats it like any index out of range: 0, as before LUA-18.
    assert_eq!(rt.eval::<i64>("return A2.BuildObject('fx_cruiser', 0, 'E', 0)").unwrap(), 0);
    assert_eq!(unsupported(&rt, "has no points"), 0);
    // A point entry that is not a table is malformed, not out of range.
    rt.eval::<()>("A2.paths.M = { 5 }").unwrap();
    assert!(rt.eval::<()>("A2.GetLocation('M', 0)").is_err());
    assert!(rt.eval::<()>("A2.GetLocation('P', 'x')").is_err());
}

#[test]
fn destroy_critical_explode_and_switches_queue_typed_edits() {
    let s = scene();
    let mut rt = runtime(&s);
    rt.eval::<()>("A2.DestroyCritical(a); A2.ExplodeNow(b); A2.SetCanBeDecommissioned(s, false); A2.DisableShieldGenerator(far, true)")
        .unwrap();
    let kinds: Vec<_> = rt.take_commands().into_iter().map(|c| (c.player, c.kind)).collect();
    let edit = |e| (PlayerId::SCRIPT, CommandKind::Edit(e));
    assert_eq!(kinds, vec![
        edit(Edit::Damage(s.ids[0], Fixed::from_f64(100_000.0))),
        edit(Edit::Kill(s.ids[1])),
        edit(Edit::Decommissionable(s.ids[2], false)),
        edit(Edit::Subsystem(s.ids[3], Subsystem::Shields, false)),
    ]);
    // Bad shapes raise without queuing.
    for bad in ["A2.ExplodeNow()", "A2.SetCanBeDecommissioned(a, 0)", "A2.DisableShieldGenerator(a)", "A2.DestroyCritical(a, 1)"] {
        assert!(rt.eval::<()>(bad).is_err(), "{bad}");
    }
    assert!(rt.take_commands().is_empty());
}

#[test]
fn a_scripts_system_damage_takes_the_campaign_levels_factor_of_its_owner() {
    let mut s = scene();
    s.view.script_reads.damage_taken = vec![(PlayerId(0), Fixed::from_int(3))];
    let mut rt = runtime(&s);
    rt.eval::<()>("A2.DamageEngines(a, 10); A2.DamageWeapons(b, 10); A2.DamageShieldGenerator(a, -10)").unwrap();
    let kinds: Vec<_> = rt.take_commands().into_iter().map(|c| c.kind).collect();
    let damage = |id, system, points| CommandKind::Edit(Edit::SubsystemDamage(id, system, Fixed::from_int(points)));
    assert_eq!(kinds, vec![
        damage(s.ids[0], Subsystem::Engines, 30),
        damage(s.ids[1], Subsystem::Weapons, 10),
        damage(s.ids[0], Subsystem::Shields, -10),
    ]);
}

#[test]
fn explode_now_ends_a_dying_craft_and_does_nothing_on_a_gone_handle() {
    // Measured on the original: a dying craft is gone within a frame; a removed handle does nothing.
    let mut s = scene();
    let (dying, removed) = (s.ids[0], s.ids[1]);
    s.view.units.iter_mut().find(|u| u.id == dying).unwrap().flags = sta_sim::view::UnitFlags::DYING;
    s.view.units.retain(|u| u.id != removed);
    let mut rt = runtime(&s);
    rt.eval::<()>("A2.ExplodeNow(a); A2.ExplodeNow(b); A2.ExplodeNow(0); A2.ExplodeNow(999999)").unwrap();
    let kinds: Vec<_> = rt.take_commands().into_iter().map(|c| c.kind).collect();
    assert_eq!(kinds, vec![CommandKind::Edit(Edit::Kill(dying))]);
    assert!(rt.unsupported().is_empty(), "{:?}", rt.unsupported());
}

#[test]
fn destroy_critical_and_the_decommission_switch_do_nothing_on_a_dead_handle() {
    let mut s = scene();
    let (dying, removed) = (s.ids[0], s.ids[1]);
    s.view.units.iter_mut().find(|u| u.id == dying).unwrap().flags = sta_sim::view::UnitFlags::DYING;
    s.view.units.retain(|u| u.id != removed);
    let mut rt = runtime(&s);
    for id in ["0", "a", "b", "999999"] {
        for script in [format!("A2.DestroyCritical({id})"), format!("A2.SetCanBeDecommissioned({id}, false)")] {
            rt.eval::<()>(&script).unwrap_or_else(|e| panic!("{script}: {e}"));
        }
    }
    assert!(rt.take_commands().is_empty());
    assert!(rt.unsupported().is_empty(), "{:?}", rt.unsupported());
}

#[test]
fn edits_the_sim_rejects_are_reported_and_counted() {
    let s = scene();
    let mut sim = Sim::from_setup(&game(&s.db));
    let first = sim.step(&[Command {
        player: PlayerId::SCRIPT,
        seq: 1,
        kind: CommandKind::Edit(Edit::Spawn {
            odf: s.db.key("fx_cruiser").unwrap(),
            player: PlayerId(0),
            pos: Vec3::ZERO,
            heading: (Fixed::ZERO, Fixed::ONE),
        }),
    }]);
    let id = first.view.units[0].id;
    let cfg = MissionConfig { content: Some(s.db.clone()), view: Some((*first.view).clone()), ..MissionConfig::default() };
    let mut rt = MissionRuntime::from_source_with("rej.lua", "", 3, cfg);
    rt.eval::<()>(&format!("A2.SetCanBeDecommissioned({0}, false); A2.DisableShieldGenerator({0}, true)", id.0)).unwrap();
    for _ in 0..3 {
        advance(&mut rt, &mut sim);
    }
    // LUA-32: the sim stores the decommission switch now.
    assert_eq!(unsupported(&rt, "SetCanBeDecommissioned: simulation rejected"), 0);
    // SIM-55: the sim applies the shield generator switch now.
    assert_eq!(unsupported(&rt, "DisableShieldGenerator: simulation rejected"), 0);
}

#[test]
fn life_support_and_sensor_switches_queue_subsystem_edits_the_sim_applies() {
    let s = scene();
    let mut sim = Sim::from_setup(&game(&s.db));
    let first = sim.step(&[Command {
        player: PlayerId::SCRIPT,
        seq: 1,
        kind: CommandKind::Edit(Edit::Spawn {
            odf: s.db.key("fx_cruiser").unwrap(),
            player: PlayerId(0),
            pos: Vec3::ZERO,
            heading: (Fixed::ZERO, Fixed::ONE),
        }),
    }]);
    let id = first.view.units[0].id;
    let cfg = MissionConfig { content: Some(s.db.clone()), view: Some((*first.view).clone()), ..MissionConfig::default() };
    let mut rt = MissionRuntime::from_source_with("ls.lua", "", 3, cfg);
    rt.eval::<()>(&format!("A2.DisableLifeSupport({0}, true); A2.DisableSensors({0}, false)", id.0)).unwrap();
    let kinds: Vec<CommandKind> = rt.take_commands().into_iter().map(|c| c.kind).collect();
    assert_eq!(
        kinds,
        vec![
            CommandKind::Edit(Edit::Subsystem(id, Subsystem::LifeSupport, false)),
            CommandKind::Edit(Edit::Subsystem(id, Subsystem::Sensors, true)),
        ]
    );
    rt.eval::<()>(&format!("A2.DisableLifeSupport({0}, true); A2.DisableSensors({0}, true)", id.0)).unwrap();
    for _ in 0..3 {
        advance(&mut rt, &mut sim);
    }
    assert_eq!(unsupported(&rt, "simulation rejected"), 0, "the sim applies both switches");
    for bad in ["A2.DisableLifeSupport(1)", "A2.DisableSensors(1, 0)"] {
        assert!(rt.eval::<()>(bad).is_err(), "{bad}");
    }
}

#[test]
fn sim58_switch_calls_queue_typed_edits_and_ignore_dead_handles() {
    let s = scene();
    let mut rt = runtime(&s);
    let a = s.ids[0];
    rt.eval::<()>("A2.AllowAsTarget(a, 1, false); A2.CraftCanRepair(a, false); A2.ButItCanBeDerelicted(a, true); A2.CraftCanRecrew(a, false); A2.HideObject(a, true); A2.SetName(a, 'Voyager')").unwrap();
    let kinds: Vec<_> = rt.take_commands().into_iter().map(|c| (c.player, c.kind)).collect();
    let edit = |e| (PlayerId::SCRIPT, CommandKind::Edit(e));
    assert_eq!(
        kinds,
        vec![
            edit(Edit::AllowAsTarget { id: a, player: PlayerId(1), allowed: false }),
            edit(Edit::CraftCanRepair(a, false)),
            edit(Edit::DerelictAllowed(a, true)),
            edit(Edit::CanRecrew(a, false)),
            edit(Edit::Hidden(a, true)),
            edit(Edit::Name(a, "Voyager".into())),
        ]
    );
    rt.eval::<()>("A2.AllowAsTarget(9999, 1, false); A2.CraftCanRepair(9999, true); A2.SetName(9999, 'x'); A2.HideObject(9999, true)").unwrap();
    assert!(rt.take_commands().is_empty());
    assert!(rt.eval::<()>("A2.AllowAsTarget(a, 99, false)").is_err());
    assert!(rt.eval::<()>("A2.CraftCanRepair(a, 1)").is_err());
}

#[test]
fn closest_shipyard_obeys_ownership_scan_and_derelict_filter() {
    use sta_content::{Profile, UnitDef};
    let mut yard = UnitDef::new("yard", "shipyard");
    yard.hull = Fixed::from_int(100);
    yard.crew = Fixed::from_int(25);
    let db = Arc::new(ContentDb::builder().profile(Profile::Sta2Classic)
        .unit(yard).unit(UnitDef::new("station", "starbase")).build().unwrap());
    let mut sim = Sim::from_setup(&game(&db));
    let mut spawn = |odf, team, pos| sim.spawn_def(db.key(odf).unwrap(), PlayerId(team), Vec3::from_f32(pos), (Fixed::ONE, Fixed::ZERO)).unwrap();
    let origin = spawn("station", 0, [0.0, 0.0, 0.0]);
    let rival = spawn("yard", 0, [5.0, 0.0, 0.0]);
    let out_of_scan = spawn("yard", 1, [10.0, 0.0, 0.0]);
    let elevated = spawn("yard", 1, [20.0, 200.0, 0.0]);
    let derelict = spawn("yard", 1, [30.0, 0.0, 0.0]);
    let nearest = spawn("yard", 1, [40.0, 0.0, 0.0]);
    let mut view = (*sim.view()).clone();
    view.units.iter_mut().find(|u| u.id == derelict).unwrap().crew = Some([Fixed::ZERO, Fixed::from_int(25)]);
    view.scanned = vec![(PlayerId(1), vec![origin, rival, elevated, derelict, nearest])];
    assert!(!view.scanned[0].1.contains(&out_of_scan));
    let cfg = MissionConfig { content: Some(db), view: Some(view), ..MissionConfig::default() };
    let rt = MissionRuntime::from_source_with("yard.lua", "", 3, cfg);
    assert_eq!(rt.eval::<u32>(&format!("return A2.GetNearestShipyard({}, 1, false)", origin.0)).unwrap(), nearest.0);
    assert_eq!(rt.eval::<u32>(&format!("return A2.GetNearestShipyard({}, 1, true)", origin.0)).unwrap(), derelict.0);
    assert_eq!(rt.eval::<u32>("return A2.GetNearestShipyard(0, 1, true)").unwrap(), 0);
}

#[test]
fn scripted_armada_two_cargo_fills_without_spending_stock_and_waits_for_stop() {
    use sta_content::{MoveStats, Profile, UnitDef};
    let mut cargo = UnitDef::new("merchant", "cargo_ship");
    cargo.hull = Fixed::from_int(100);
    cargo.movement = MoveStats::from_f32(140.0, 1.0, 1.0, 1.0, 0.2);
    cargo.trade_cargo_capacity = Some(Fixed::from_int(40));
    let db = Arc::new(ContentDb::builder().profile(Profile::Sta2Classic)
        .unit(cargo).unit(UnitDef::new("other", "craft")).build().unwrap());
    let mut sim = Sim::from_setup(&game(&db));
    let spawn = |sim: &mut Sim, odf, pos| sim.spawn_def(db.key(odf).unwrap(), PlayerId(1), pos, (Fixed::ONE, Fixed::ZERO)).unwrap();
    let id = spawn(&mut sim, "merchant", Vec3::ZERO);
    let other = spawn(&mut sim, "other", Vec3::from_f32([-200.0, 0.0, 0.0]));
    let cfg = MissionConfig { content: Some(db.clone()), view: Some((*sim.view()).clone()), ..MissionConfig::default() };
    let mut rt = MissionRuntime::from_source_with("cargo.lua", "", 3, cfg);
    rt.eval::<()>(&format!("ship = {}; other = {}", id.0, other.0)).unwrap();
    let vacant = "return A2.IsCargoShipReadyToLoad(ship), A2.IsCargoShipFullAndReadyToSend(ship)";
    assert_eq!(rt.eval::<(bool, bool)>(vacant).unwrap(), (true, false));
    assert!(!rt.eval::<bool>("return A2.IsCargoShipReadyToLoad(other) or A2.IsCargoShipFullAndReadyToSend(0)").unwrap());
    assert!(rt.eval::<()>("A2.LoadCargoShip(ship, 'latinum')").is_err());
    rt.eval::<()>("A2.LoadCargoShip(other, 3); A2.LoadCargoShip(ship, 3)").unwrap();
    assert_eq!(rt.eval::<(bool, bool)>(vacant).unwrap(), (false, true));
    let commands = rt.take_commands();
    assert_eq!(commands.len(), 1);
    let stock_before = sim.view().player(PlayerId(1)).unwrap().resources.clone();
    let loaded = sim.step(&commands);
    assert_eq!(loaded.view.player(PlayerId(1)).unwrap().resources, stock_before);
    let cargo = loaded.view.mission_cargo.hold(id).unwrap();
    assert_eq!((cargo.amount, cargo.resource), (Fixed::from_int(40), Some(1)));
    let restored = Sim::from_snapshot(&sim.snapshot(), Some(db)).unwrap();
    assert_eq!(restored.view().mission_cargo, loaded.view.mission_cargo);
    let player = PlayerId(1);
    let heading = Order::move_to(vec![id], Vec3::from_f32([900.0, 0.0, 0.0]), false);
    let moving = sim.step(&[Command { player, seq: 1, kind: CommandKind::Order(heading) }]);
    rt.think(&moving.view, &moving.events, &mut Vec::new());
    assert_eq!(rt.eval::<(bool, bool)>(vacant).unwrap(), (false, false));
    let stopped = sim.step(&[Command { player, seq: 2, kind: CommandKind::Order(Order::Stop { units: vec![id] }) }]);
    rt.think(&stopped.view, &stopped.events, &mut Vec::new());
    assert_eq!(rt.eval::<(bool, bool)>(vacant).unwrap(), (false, true));
}

#[test]
fn armada_two_wormhole_edits_validate_gate_and_craft_handles() {
    use sta_sim::command::WormholeEdit;

    let db = Arc::new(sta_content::ContentDb::builder().profile(sta_content::Profile::Sta2Classic)
        .unit(sta_content::UnitDef::new("gateway", "wormhole_obj"))
        .unit(sta_content::UnitDef::new("shuttle", "craft")).build().unwrap());
    let setup = game(&db);
    let mut sim = Sim::from_setup(&setup);
    let first = sim.spawn_def(db.key("gateway").unwrap(), PlayerId(0), Vec3::ZERO, (Fixed::ONE, Fixed::ZERO)).unwrap();
    let second = sim.spawn_def(db.key("gateway").unwrap(), PlayerId(0), Vec3::ZERO, (Fixed::ONE, Fixed::ZERO)).unwrap();
    let ship = sim.spawn_def(db.key("shuttle").unwrap(), PlayerId(1), Vec3::ZERO, (Fixed::ONE, Fixed::ZERO)).unwrap();
    let cfg = MissionConfig { content: Some(db), view: Some((*sim.view()).clone()), ..MissionConfig::default() };
    let mut rt = MissionRuntime::from_source_with("link.lua", "", 3, cfg);
    let calls = format!("A2.LinkWormholes({0}, 0); A2.LinkWormholes({0}, {1}); A2.SetWormholeDeleteOnTransport(0, true); \
        A2.SetWormholeDeleteOnTransport({0}, true); A2.SetWormholeTeam({0}, 1); A2.SetWormholeExpireOnClose({1}); \
        A2.EnableWormholeTravel(1, true); A2.StuffIntoWormhole({0}, {1}); \
        A2.StuffIntoWormhole({2}, {0}); A2.StuffIntoWormhole({0}, {2})", first.0, second.0, ship.0);
    rt.eval::<()>(&calls).unwrap();
    assert_eq!(rt.take_commands().into_iter().map(|c| c.kind).collect::<Vec<_>>(), [
        CommandKind::Edit(Edit::Wormhole(WormholeEdit::Link(first, second))),
        CommandKind::Edit(Edit::Wormhole(WormholeEdit::DeleteOnTransport(first, true))),
        CommandKind::Edit(Edit::Wormhole(WormholeEdit::Team(first, Some(PlayerId(1))))),
        CommandKind::Edit(Edit::Wormhole(WormholeEdit::ExpireOnClose(second))),
        CommandKind::Edit(Edit::Wormhole(WormholeEdit::Travel(PlayerId(1), true))),
        CommandKind::Edit(Edit::Wormhole(WormholeEdit::Stuff(first, ship))),
    ]);
}

#[test]
fn armada_two_bulk_cleanup_filters_craft_and_sees_earlier_spawns() {
    use sta_content::{PlanetRole, Profile, UnitDef};
    let mut yard = UnitDef::new("yard", "shipyard");
    yard.is_starbase = true;
    let mut planet = UnitDef::new("colony_world", "planet");
    planet.planet_role = Some(PlanetRole::Producer);
    planet.hull = Fixed::from_int(100);
    let mut shuttle = UnitDef::new("shuttle", "craft");
    shuttle.hull = Fixed::from_int(100);
    let db = Arc::new(ContentDb::builder().profile(Profile::Sta2Classic)
        .unit(shuttle).unit(yard).unit(planet)
        .unit(UnitDef::new("dlight", "background_obj"))
        .unit(UnitDef::new("fixture", "background_obj")).build().unwrap());
    let mut sim = Sim::from_setup(&game(&db));
    let mut spawn = |odf, owner| sim.spawn_def(db.key(odf).unwrap(), PlayerId(owner), Vec3::ZERO, (Fixed::ONE, Fixed::ZERO)).unwrap();
    let ship = spawn("shuttle", 1);
    let own = spawn("shuttle", 0);
    let starbase = spawn("yard", 1);
    let colony = spawn("colony_world", 1);
    let light = spawn("dlight", 0);
    let fixture = spawn("fixture", 0);
    let cfg = MissionConfig { content: Some(db), view: Some((*sim.view()).clone()), ..MissionConfig::default() };
    let mut mission = MissionRuntime::from_source_with("cleanup.lua", "", 3, cfg);
    mission.eval::<()>("A2.RemoveAllCraft(false, 1)").unwrap();
    let first = sim.step(&mission.take_commands());
    assert!(first.view.unit(ship).is_none());
    assert_eq!(first.view.unit(colony).unwrap().owner, sta_sim::world::NEUTRAL);
    for id in [starbase, own, light, fixture] { assert!(first.view.unit(id).is_some()); }
    let mut emitted = Vec::new();
    mission.think(&first.view, &first.events, &mut emitted);
    mission.eval::<()>("A2.paths.P = {{x=100,y=0,z=0}}; A2.BuildObject('shuttle', 1, 'P', 0); A2.RemoveAllObjects()").unwrap();
    let second = sim.step(&mission.take_commands());
    assert!(second.events.iter().any(|event| matches!(event, SimEvent::ScriptSpawned { .. })));
    assert_eq!(second.view.units.iter().map(|u| u.id).collect::<Vec<_>>(), [light]);
}

#[test]
fn unresolved_and_failed_tokens_name_no_object() {
    let s = scene();
    let mut sim = Sim::new(3); // no content: the spawn request is rejected
    let cfg = MissionConfig { content: Some(s.db.clone()), view: Some((*sim.view()).clone()), ..MissionConfig::default() };
    let mut rt = MissionRuntime::from_source_with("fail.lua", "A2.paths.Q = { {x=1,y=0,z=0} }; h = A2.BuildObject('fx_cruiser', 0, 'Q', 0)", 3, cfg);
    let _ = advance(&mut rt, &mut sim);
    assert!(!rt.eval::<bool>("return A2.Exists(h) or A2.IsAlive(h)").unwrap());
    assert!(rt.eval::<bool>("return A2.DoesNotExist(h)").unwrap());
    assert_eq!(rt.eval::<i64>("return A2.SetSpecialForcesFlag(h, true)").unwrap(), 0);
    assert!(rt.eval::<()>("A2.RemoveObject(h)").is_err());
}

#[test]
fn orders_to_a_pending_or_failed_token_raise_and_are_counted() {
    let s = scene();
    // Pending: the spawn is queued but no tick delivered the receipt.
    let sim = Sim::from_setup(&game(&s.db));
    let cfg = MissionConfig { content: Some(s.db.clone()), view: Some((*sim.view()).clone()), ..MissionConfig::default() };
    let rt = MissionRuntime::from_source_with(
        "pending.lua",
        "A2.paths.Q = { {x=1,y=0,z=0} }; h = A2.BuildObject('fx_cruiser', 0, 'Q', 0)",
        3,
        cfg,
    );
    // Calls that need the object itself raise; void orders and setters are held (see the next test).
    let err = rt.eval::<()>("A2.GetAttackLocation(h, 0)").expect_err("query").to_string();
    assert!(err.contains("still being built"), "{err}");
    assert!(unsupported(&rt, "still being built") >= 1);
    for call in ["A2.Goto(h, 'Q', false, 0)", "A2.Stop(h, 0)", "A2.SetImpulseSpeed(h, 1.0)", "A2.SetRedAlert(h)"] {
        rt.eval::<()>(call).expect(call);
    }
    // A real but absent handle stays a silent no-op.
    rt.eval::<()>("A2.Stop(123456, 0); A2.SetRedAlert(123456)").unwrap();

    // Failed: the sim has no content, so it rejects the request.
    let mut sim = Sim::new(3);
    let cfg = MissionConfig { content: Some(s.db.clone()), view: Some((*sim.view()).clone()), ..MissionConfig::default() };
    let mut rt = MissionRuntime::from_source_with(
        "fail.lua",
        "A2.paths.Q = { {x=1,y=0,z=0} }; h = A2.BuildObject('fx_cruiser', 0, 'Q', 0)",
        3,
        cfg,
    );
    let _ = advance(&mut rt, &mut sim);
    let err = rt.eval::<()>("A2.Stop(h, 0)").expect_err("failed token").to_string();
    assert!(err.contains("spawn failed"), "{err}");
    assert_eq!(unsupported(&rt, "A2.Stop: handle names no object: spawn failed"), 1);
}

#[test]
fn an_order_given_to_a_handle_built_this_tick_is_held_and_replayed_after_the_receipt() {
    // Rule (exe, static): BuildObject returns a usable handle at once. Here the spawn is queued
    // and its receipt is one tick later, so a void order on the pending handle waits for it.
    let s = scene();
    let mut sim = Sim::from_setup(&game(&s.db));
    let cfg = MissionConfig { content: Some(s.db.clone()), view: Some((*sim.view()).clone()), ..MissionConfig::default() };
    let src = "A2.paths.Q = { {x=40,y=0,z=0}, {x=50,y=0,z=0} }; h = A2.BuildObject('fx_cruiser', 1, 'Q', 1); \
               A2.PointAt(h, 'Q'); A2.SetAngularVelocity(h, Vector(0, 0.5, 0)); A2.SetImpulseSpeed(h, 2.0)";
    let mut rt = MissionRuntime::from_source_with("held.lua", src, 3, cfg);
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    let commands = rt.take_commands();
    assert_eq!(commands.len(), 1, "only the spawn request is queued: {commands:?}");
    assert_eq!(unsupported(&rt, "still being built"), 0, "holding is not a failure");
    let out = sim.step(&commands);
    let id = out.events.iter().find_map(|e| match e { SimEvent::ScriptSpawned { id, .. } => Some(*id), _ => None }).unwrap();
    let mut resumed = Vec::new();
    rt.think(&out.view, &out.events, &mut resumed);
    let kinds: Vec<_> = resumed.into_iter().map(|c| c.kind).collect();
    assert!(matches!(kinds[0], CommandKind::Edit(Edit::Heading(i, _)) if i == id), "{kinds:?}");
    assert!(matches!(kinds[1], CommandKind::Edit(Edit::AngularVelocity(i, _)) if i == id), "{kinds:?}");
    assert!(matches!(kinds[2], CommandKind::Edit(Edit::MaxSpeed(i, Some(_))) if i == id), "{kinds:?}");
    assert_eq!(kinds.len(), 3);
    // Nothing is replayed twice.
    assert!(rt.eval::<bool>("return A2.Exists(h)").unwrap());
    assert!(rt.take_commands().is_empty());
}

/// A ship built and taken out of the Admiral's Log in the same step: the call waits for the
/// receipt and names the ship, not its pending handle (which would leave the ship in the log).
#[test]
fn a_log_removal_of_a_handle_built_this_tick_names_the_ship_after_the_receipt() {
    use sta_sim::present::{Arg, Presentation};
    let s = scene();
    let mut sim = Sim::from_setup(&game(&s.db));
    let cfg = MissionConfig { content: Some(s.db.clone()), view: Some((*sim.view()).clone()), ..MissionConfig::default() };
    let src = "A2.paths.Q = { {x=40,y=0,z=0}, {x=50,y=0,z=0} }; h = A2.BuildObject('fx_cruiser', 1, 'Q', 1); A2.RemoveFromAdLog(h)";
    let mut rt = MissionRuntime::from_source_with("held_log.lua", src, 3, cfg);
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    let commands = rt.take_commands();
    assert_eq!(commands.len(), 1, "only the spawn request is queued: {commands:?}");
    let out = sim.step(&commands);
    let id = out.events.iter().find_map(|e| match e { SimEvent::ScriptSpawned { id, .. } => Some(*id), _ => None }).unwrap();
    let mut resumed = Vec::new();
    rt.think(&out.view, &out.events, &mut resumed);
    let kinds: Vec<_> = resumed.into_iter().map(|c| c.kind).collect();
    let [CommandKind::Edit(Edit::Present(Presentation::Call { name, args }))] = kinds.as_slice() else { panic!("{kinds:?}") };
    assert_eq!(name.as_str(), "A2.RemoveFromAdLog");
    assert_eq!(args.as_slice(), [Arg::Int(i64::from(id.0))]);
}

#[test]
fn an_order_held_for_a_failed_spawn_is_dropped() {
    let s = scene();
    let mut sim = Sim::new(3); // no content: the spawn is rejected
    let cfg = MissionConfig { content: Some(s.db.clone()), view: Some((*sim.view()).clone()), ..MissionConfig::default() };
    let mut rt = MissionRuntime::from_source_with(
        "dropped.lua",
        "A2.paths.Q = { {x=40,y=0,z=0}, {x=50,y=0,z=0} }; h = A2.BuildObject('fx_cruiser', 1, 'Q', 1); A2.PointAt(h, 'Q')",
        3,
        cfg,
    );
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    let _ = advance(&mut rt, &mut sim);
    assert!(!rt.eval::<bool>("return A2.Exists(h)").unwrap());
    assert!(rt.take_commands().is_empty(), "no order for an object that was never built");
}

/// The engine's path lookup is exact and case-sensitive (read from the executable, static): a
/// name that differs only in case finds nothing.
#[test]
fn path_lookup_is_exact_and_case_sensitive() {
    let s = scene();
    let rt = runtime(&s);
    rt.eval::<()>("A2.paths.Ab = { {x=1,y=0,z=0} }; A2.paths.aB = { {x=2,y=0,z=0} }; A2.paths.Solo = { {x=3,y=0,z=0} }").unwrap();
    assert_eq!(rt.eval::<f64>("return A2.GetLocation('Ab', 0).x").unwrap(), 1.0);
    assert_eq!(rt.eval::<f64>("return A2.GetLocation('aB', 0).x").unwrap(), 2.0);
    assert_eq!(rt.eval::<f64>("return A2.GetLocation('solo', 0).x").unwrap(), 0.0, "the default vector");
    assert_eq!(rt.eval::<f64>("return A2.GetLocation('AB', 0).x").unwrap(), 0.0, "no error, no match");
    assert_eq!(rt.eval::<i64>("return A2.BuildObject('fx_cruiser', 0, 'solo', 0)").unwrap(), 0);
    assert!(rt.eval::<i64>("return A2.BuildObject('fx_cruiser', 0, 'Solo', 0)").unwrap() >= i64::from(super::TOKEN_BASE));
    assert!(rt.unsupported().is_empty(), "{:?}", rt.unsupported());
}

/// SIM-54: `SetName` and `SetRace` are per-unit sim edits.
#[test]
fn set_name_and_set_race_queue_typed_edits() {
    let s = scene();
    let mut rt = runtime(&s);
    rt.eval::<()>("A2.SetName(a, 'Relay Station'); A2.SetRace(a, 'fx')").unwrap();
    let edits: Vec<_> = rt.take_commands().into_iter().filter_map(|c| match c.kind { CommandKind::Edit(e) => Some(e), _ => None }).collect();
    assert_eq!(edits, [Edit::Name(s.ids[0], "Relay Station".into()), Edit::UnitRace(s.ids[0], "fx".into())]);
    assert_eq!(unsupported(&rt, "SetName"), 0);
}

/// The Armada II family reads `isTranswarpGate` for the same two queries as Armada I (read from the
/// executable, static).
#[test]
fn transwarp_queries_read_is_transwarp_gate_in_the_armada_two_family() {
    use sta_content::{Profile, UnitDef};

    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let mut transwarp = UnitDef::new("transwarp_sensor", "sensor");
        transwarp.is_transwarp_gate = true;
        let db = Arc::new(ContentDb::builder().profile(profile)
            .unit(UnitDef::new("sensor_station", "sensor"))
            .unit(UnitDef::new("exit_gate", "wormhole_obj")).unit(transwarp).build().unwrap());
        let mut view = WorldView::default();
        let make = |name, id, pos| {
            let def = db.unit(db.key(name).unwrap()).unwrap();
            let mut unit = sta_sim::world::Entity::from_def(def, db.features(), PlayerId(1), pos, (Fixed::ONE, Fixed::ZERO));
            unit.id = EntityId(id);
            unit.view()
        };
        view.units = vec![make("sensor_station", 1, Vec3::ZERO), make("exit_gate", 2, Vec3::ZERO),
            make("transwarp_sensor", 3, Vec3::from_f32([20.0, 1000.0, 0.0])), make("transwarp_sensor", 4, Vec3::from_f32([40.0, 0.0, 0.0]))];
        view.a1_specials.transwarp_exits = vec![(EntityId(1), EntityId(2)), (EntityId(3), EntityId(2))];
        let cfg = MissionConfig { content: Some(db), view: Some(view), ..MissionConfig::default() };
        let rt = MissionRuntime::from_source_with("exit.lua", "", 3, cfg);
        rt.eval::<()>("assert(A2.GetNearestTranswarpGate(1) == 3); assert(A2.GetNearestTranswarpGate(3) == 4); \
            assert(A2.GetTranswarpExitWormhole(3) == 2); assert(A2.GetTranswarpExitWormhole(2) == 0); \
            assert(A2.GetTranswarpExitWormhole(1) == 0); assert(A2.GetNearestTranswarpGate(99) == 0)").unwrap();
    }
}
