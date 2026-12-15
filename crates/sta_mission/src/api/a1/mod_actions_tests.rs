//! #2028 B7b: the Armada I exports for mods and the plumbing accepted and ignored on purpose.
//! Fixtures are authored here (fake content, two players); no installed game data.

use std::sync::Arc;

use sta_content::{ContentDb, MapDef, fake};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};
use sta_sim::command::{Command, CommandKind, Edit, Order, Subsystem};
use sta_sim::present::Presentation;
use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use sta_sim::view::WorldView;
use sta_sim::{Sim, WorldSource};

use crate::api::MissionConfig;
use crate::runtime::MissionRuntime;

struct Scene {
    view: WorldView,
    db: Arc<ContentDb>,
    /// Cruisers of player 0 (x=0) and 1 (x=100), a player-0 station (x=300).
    ids: [EntityId; 3],
}

fn scene() -> Scene {
    let db = Arc::new(fake::db());
    let seat = |n| PlayerSetup { id: PlayerId(n), team: TeamId(n), race: "fx".into(), control: Control::Idle };
    let setup = GameSetup {
        seed: 3,
        map: Arc::new(MapDef::empty()),
        content: db.clone(),
        players: vec![seat(0), seat(1)],
        options: GameOptions::default(),
    };
    let mut sim = Sim::from_setup(&setup);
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
    let out = sim.step(&[spawn(1, "fx_cruiser", 0, 0.0), spawn(2, "fx_cruiser", 1, 100.0), spawn(3, "fx_station", 0, 300.0)]);
    let at = |x: f32| out.view.units.iter().find(|u| u.pos == Vec3::from_f32([x, 0.0, 0.0])).unwrap().id;
    let view = crate::api::special_forces::flagged_view(&out.view, &db);
    Scene { ids: [at(0.0), at(100.0), at(300.0)], view, db }
}

fn runtime(s: &Scene) -> MissionRuntime {
    let cfg = MissionConfig { content: Some(s.db.clone()), view: Some(s.view.clone()), ..MissionConfig::default() };
    let mut rt = MissionRuntime::from_source_with("b7b_a1.lua", "", 3, cfg);
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    rt.eval::<()>(&format!(
        "a, b, s = {}, {}, {}; A1.paths.P = {{ {{x=10,y=0,z=0}}, {{x=20,y=0,z=0}} }}",
        s.ids[0].0, s.ids[1].0, s.ids[2].0
    ))
    .unwrap();
    rt.take_commands();
    rt
}

fn kinds(rt: &mut MissionRuntime) -> Vec<CommandKind> {
    rt.take_commands().into_iter().map(|c| c.kind).collect()
}

#[test]
fn the_plumbing_the_original_keeps_to_itself_is_accepted_and_changes_nothing() {
    let s = scene();
    let mut rt = runtime(&s);
    rt.eval::<()>(
        "A1.Log_Message('m'); A1.Trash_Rules(-1); A1.Trash_Action_Scripts(4); \
         A1.add_unit_to_group(0, 0); A1.remove_unit_from_group(0, 0)",
    )
    .unwrap();
    for call in ["A1.LoadScriptUtils(0)", "A1.SaveScriptUtils(0)", "A1.PostLoadScriptUtils()", "A1['in'](0, 0, 4)", "A1.out(0, 0, 4, 'x')"] {
        assert!(rt.eval::<bool>(&format!("return {call}")).unwrap(), "{call}");
    }
    assert!(kinds(&mut rt).is_empty());
    assert!(rt.unsupported().is_empty(), "{:?}", rt.unsupported());
    assert!(rt.eval::<()>("A1.Log_Message()").is_err(), "the message is still checked");
    // Loading a rule or action DLL fails with the original's failure status.
    assert_eq!(rt.eval::<i64>("return A1.Load_Rules('r')").unwrap(), -1);
}

#[test]
fn command_all_ships_takes_armada_one_command_numbers() {
    let s = scene();
    let mut rt = runtime(&s);
    rt.eval::<()>("A1.CommandAllShips(2, 1, nil, false, false)").unwrap();
    let sent = kinds(&mut rt);
    assert!(matches!(sent.as_slice(), [CommandKind::ScriptOrder(Order::Stop { units })] if *units == [s.ids[1]]), "{sent:?}");
    rt.eval::<()>("A1.CommandAllShips(7, 0, 'fx_cruiser', false, false)").unwrap();
    let sent = kinds(&mut rt);
    assert!(matches!(sent.as_slice(), [CommandKind::ScriptOrder(Order::AttackAny { units })] if *units == [s.ids[0]]), "{sent:?}");
    // Armada II's STOP number is Armada I's GO: no order without a target.
    let err = rt.eval::<()>("A1.CommandAllShips(3, 1, nil, false, false)").unwrap_err().to_string();
    assert!(err.contains("A1.CommandAllShips"), "{err}");
    assert!(kinds(&mut rt).is_empty());
}

#[test]
fn subsystem_switches_repair_scout_and_hide_reuse_the_armada_two_calls() {
    let s = scene();
    let mut rt = runtime(&s);
    rt.eval::<()>("A1.DisableLifeSupport(a, true); A1.DisableSensors(a, true); A1.GetRepair(a); A1.Scout(a); A1.HideObject(a, true)")
        .unwrap();
    let sent = kinds(&mut rt);
    let a = s.ids[0];
    assert!(matches!(sent[0], CommandKind::Edit(Edit::Subsystem(id, Subsystem::LifeSupport, false)) if id == a), "{sent:?}");
    assert!(matches!(sent[1], CommandKind::Edit(Edit::Subsystem(id, Subsystem::Sensors, false)) if id == a));
    assert!(matches!(&sent[2], CommandKind::ScriptOrder(Order::Repair { units, yard: None }) if *units == [a]));
    assert!(matches!(&sent[3], CommandKind::ScriptOrder(Order::Scout { units }) if *units == [a]));
    assert!(matches!(sent[4], CommandKind::Edit(Edit::Hidden(id, true)) if id == a));
    assert_eq!(sent.len(), 5);
}

#[test]
fn a_looping_path_makes_goto_a_patrol() {
    let s = scene();
    let mut rt = runtime(&s);
    rt.eval::<()>("A1.SetPathType('P', 2); A1.Goto(a, 'P', 0)").unwrap();
    assert!(matches!(kinds(&mut rt).as_slice(), [CommandKind::ScriptOrder(Order::Patrol { .. })]));
    rt.eval::<()>("A1.SetPathType('P', 1); A1.Goto(a, 'P', 0)").unwrap();
    assert!(kinds(&mut rt).iter().all(|k| matches!(k, CommandKind::ScriptOrder(Order::Move { .. }))));
    // `Patrol` makes the path loop before it looks at its unit.
    rt.eval::<()>("pcall(A1.Patrol, 99999, 'P'); A1.Goto(a, 'P', 0)").unwrap();
    assert!(matches!(kinds(&mut rt).as_slice(), [CommandKind::ScriptOrder(Order::Patrol { .. })]));
}

#[test]
fn a_billboard_slot_takes_one_effect_and_a_game_event_is_retained() {
    let s = scene();
    let mut rt = runtime(&s);
    rt.eval::<()>(
        "A1.AddBillboardEffect(a, 'one'); A1.AddBillboardEffect(a, 'two'); A1.RemoveBillboardEffect(a); \
         A1.AddBillboardEffect(a, 'three'); A1.TriggerGameEvent(2, a); A1.TriggerGameEvent(-1, a)",
    )
    .unwrap();
    let names: Vec<String> = kinds(&mut rt)
        .into_iter()
        .filter_map(|k| match k {
            CommandKind::Edit(Edit::Present(Presentation::Call { name, .. })) => Some(name),
            _ => None,
        })
        .collect();
    assert_eq!(names, ["A1.AddBillboardEffect", "A1.RemoveBillboardEffect", "A1.AddBillboardEffect", "A1.TriggerGameEvent"]);
    assert!(rt.unsupported().is_empty(), "{:?}", rt.unsupported());
}

/// Player 0's craft `ship` x3 (flagged, derelict, plain), an `is_starbase` class and a station
/// class without the key; one player-1 craft.
fn fleet() -> (Scene, [EntityId; 6]) {
    use sta_content::{Profile, UnitDef};
    let mut base = UnitDef::new("base", "starbase");
    base.is_starbase = true;
    let db = Arc::new(
        ContentDb::builder()
            .profile(Profile::Sta1Classic)
            .unit(UnitDef::new("ship", "craft"))
            .unit(base)
            .unit(UnitDef::new("post", "starbase"))
            .build()
            .unwrap(),
    );
    let seat = |n| PlayerSetup { id: PlayerId(n), team: TeamId(n), race: "fx".into(), control: Control::Idle };
    let setup = GameSetup { seed: 3, map: Arc::new(MapDef::empty()), content: db.clone(), players: vec![seat(0), seat(1)], options: GameOptions::default() };
    let mut sim = Sim::from_setup(&setup);
    let units = [("ship", 0), ("ship", 0), ("ship", 0), ("base", 0), ("post", 0), ("ship", 1)];
    let spawns: Vec<Command> = units
        .iter()
        .enumerate()
        .map(|(i, (odf, owner))| Command {
            player: PlayerId::SCRIPT,
            seq: i as u32,
            kind: CommandKind::Edit(Edit::Spawn {
                odf: db.key(odf).unwrap(),
                player: PlayerId(*owner),
                pos: Vec3::from_f32([i as f32 * 100.0, 0.0, 0.0]),
                heading: (Fixed::ZERO, Fixed::ONE),
            }),
        })
        .collect();
    let mut view = (*sim.step(&spawns).view).clone();
    let id = |i: usize| view.units.iter().find(|u| u.pos == Vec3::from_f32([i as f32 * 100.0, 0.0, 0.0])).unwrap().id;
    let ids = [id(0), id(1), id(2), id(3), id(4), id(5)];
    view.attrs.special_forces = vec![ids[0]];
    view.units.iter_mut().find(|u| u.id == ids[1]).unwrap().crew = Some([Fixed::ZERO, Fixed::from_int(10)]);
    (Scene { view, db, ids: [ids[0], ids[5], ids[3]] }, ids)
}

fn stopped(rt: &mut MissionRuntime) -> Vec<EntityId> {
    let mut ids: Vec<EntityId> = kinds(rt)
        .into_iter()
        .flat_map(|k| match k {
            CommandKind::ScriptOrder(Order::Stop { units }) => units,
            other => panic!("{other:?}"),
        })
        .collect();
    ids.sort();
    ids
}

#[test]
fn stop_all_ships_is_command_all_ships_stop_with_the_flag_and_starbase_filters() {
    let (s, [flagged, _derelict, plain, base, post, _]) = fleet();
    let mut rt = runtime(&s);
    let sorted = |mut v: Vec<EntityId>| {
        v.sort();
        v
    };
    // Never a derelict; the first bool keeps special-forces craft only.
    rt.eval::<()>("A1.StopAllShips(0, nil, false, false)").unwrap();
    assert_eq!(stopped(&mut rt), sorted(vec![flagged, plain, base, post]));
    rt.eval::<()>("A1.StopAllShips(0, nil, true, false)").unwrap();
    assert_eq!(stopped(&mut rt), vec![flagged]);
    // The second skips classes marked `is_starbase`, not every station.
    rt.eval::<()>("A1.StopAllShips(0, nil, false, true)").unwrap();
    assert_eq!(stopped(&mut rt), sorted(vec![flagged, plain, post]));
    rt.eval::<()>("A1.CommandAllShips(2, 0, nil, false, true)").unwrap();
    assert_eq!(stopped(&mut rt), sorted(vec![flagged, plain, post]));
    rt.eval::<()>("A1.StopAllShips(0, 'post', false, false)").unwrap();
    assert_eq!(stopped(&mut rt), vec![post]);
    assert!(rt.unsupported().is_empty(), "{:?}", rt.unsupported());
}

#[test]
fn in_queue_is_false_for_a_handle_that_names_nothing_live() {
    let s = scene();
    let mut rt = runtime(&s);
    assert!(!rt.eval::<bool>("return A1.InQueue(99999)").unwrap());
    assert!(!rt.eval::<bool>("return A1.InQueue(a)").unwrap(), "not in a gate queue");
    assert!(kinds(&mut rt).is_empty());
}

#[test]
fn is_compromised_is_lost_to_the_team_named() {
    // Armada I's rule is Armada II's: gone, dying, not a craft or station, derelict, or owned by
    // another team (read from the executable, static).
    let (s, [flagged, derelict, _, base, _, other]) = fleet();
    let rt = runtime(&s);
    let ask = |id: EntityId, team: i64| rt.eval::<bool>(&format!("return A1.IsCompromised({}, {team})", id.0)).unwrap();
    assert!(!ask(flagged, 0) && !ask(base, 0));
    assert!(ask(flagged, 1), "another team's");
    assert!(ask(derelict, 0), "a derelict");
    assert!(!ask(other, 1) && ask(other, 0));
    assert!(ask(EntityId(99999), 0), "gone");
}
