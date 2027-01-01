//! #2028 B7b: the Armada II actions for mods and the calls accepted and ignored on purpose.
//! Fixtures are authored here (fake content, two players); no installed game data.

use std::sync::Arc;

use sta_content::{ContentDb, MapDef, fake};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};
use sta_sim::a1_hero_flags::Edit as FlagEdit;
use sta_sim::command::{Command, CommandKind, Edit, Order};
use sta_sim::present::{Arg, Presentation};
use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use sta_sim::view::WorldView;
use sta_sim::{Sim, SimEvent, WorldSource};

use crate::api::MissionConfig;
use crate::runtime::MissionRuntime;

struct Scene {
    sim: Sim,
    view: WorldView,
    db: Arc<ContentDb>,
    /// Cruisers of player 0 (x=0) and 1 (x=100), a player-0 station (x=300), a far player-1 frigate.
    ids: [EntityId; 4],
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
    let out = sim.step(&[
        spawn(1, "fx_cruiser", 0, 0.0),
        spawn(2, "fx_cruiser", 1, 100.0),
        spawn(3, "fx_station", 0, 300.0),
        spawn(4, "fx_frigate", 1, 5000.0),
    ]);
    let at = |x: f32| out.view.units.iter().find(|u| u.pos == Vec3::from_f32([x, 0.0, 0.0])).unwrap().id;
    let view = crate::api::special_forces::flagged_view(&out.view, &db);
    Scene { ids: [at(0.0), at(100.0), at(300.0), at(5000.0)], view, db, sim }
}

fn runtime_on(s: &Scene, view: WorldView) -> MissionRuntime {
    let cfg = MissionConfig { content: Some(s.db.clone()), view: Some(view), ..MissionConfig::default() };
    let mut rt = MissionRuntime::from_source_with("b7b.lua", "", 3, cfg);
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    rt.eval::<()>(&format!(
        "a, b, s, far = {}, {}, {}, {}; A2.paths.P = {{ {{x=10,y=0,z=0}}, {{x=20,y=0,z=0}} }}",
        s.ids[0].0, s.ids[1].0, s.ids[2].0, s.ids[3].0
    ))
    .unwrap();
    rt.take_commands();
    rt
}

fn runtime(s: &Scene) -> MissionRuntime {
    runtime_on(s, s.view.clone())
}

fn kinds(rt: &mut MissionRuntime) -> Vec<CommandKind> {
    rt.take_commands().into_iter().map(|c| c.kind).collect()
}

/// Step the queued commands through the sim; none may be rejected.
fn stepped(rt: &mut MissionRuntime, s: &mut Scene) -> WorldView {
    let commands = rt.take_commands();
    let out = s.sim.step(&commands);
    let rejected: Vec<_> = out.events.iter().filter(|e| matches!(e, SimEvent::Rejected { .. })).collect();
    assert!(rejected.is_empty(), "{rejected:?}");
    (*out.view).clone()
}

fn calls(kinds: &[CommandKind]) -> Vec<(String, Vec<Arg>)> {
    kinds
        .iter()
        .filter_map(|k| match k {
            CommandKind::Edit(Edit::Present(Presentation::Call { name, args })) => Some((name.clone(), args.clone())),
            _ => None,
        })
        .collect()
}

#[test]
fn the_calls_the_original_ignores_are_accepted_and_change_nothing() {
    let s = scene();
    let mut rt = runtime(&s);
    rt.eval::<()>("A2.ClearFog(); A2.SetStarbaseUpgrades(1, 2)").unwrap();
    assert!(rt.eval::<bool>("return A2['in'](nil, 0, 4)").unwrap());
    assert!(rt.eval::<bool>("return A2.out(nil, 0, 4, 'x')").unwrap());
    assert!(kinds(&mut rt).is_empty());
    assert!(rt.unsupported().is_empty(), "{:?}", rt.unsupported());
    // Their arguments are still checked where the call has a fixed shape.
    assert!(rt.eval::<()>("A2.ClearFog(1)").is_err());
    assert!(rt.eval::<()>("A2.SetStarbaseUpgrades(1)").is_err());
}

#[test]
fn stop_all_ships_is_command_all_ships_with_stop() {
    let s = scene();
    let mut rt = runtime(&s);
    rt.eval::<()>("A2.StopAllShips(1, nil, false, false)").unwrap();
    let stop = kinds(&mut rt);
    rt.eval::<()>("A2.CommandAllShips(3, 1, nil, false, false)").unwrap();
    assert_eq!(stop, kinds(&mut rt));
    assert!(stop.iter().any(|k| matches!(k, CommandKind::ScriptOrder(Order::Stop { units }) if units.contains(&s.ids[1]))), "{stop:?}");
    let err = rt.eval::<()>("A2.StopAllShips(1, nil, false)").unwrap_err().to_string();
    assert!(err.contains("A2.StopAllShips"), "{err}");
}

#[test]
fn get_repair_and_build_are_orders_of_a_flagged_craft() {
    let mut s = scene();
    let mut rt = runtime(&s);
    rt.eval::<()>("A2.GetRepair(a); A2.Build(s, 'fx_miner'); A2.Build(s, 'nope')").unwrap();
    let sent = kinds(&mut rt);
    assert!(matches!(&sent[0], CommandKind::ScriptOrder(Order::Repair { units, yard: None }) if *units == [s.ids[0]]), "{sent:?}");
    let miner = s.db.key("fx_miner").unwrap();
    assert!(matches!(&sent[1], CommandKind::ScriptOrder(Order::Build { builder, what, at: None }) if *builder == s.ids[2] && *what == miner));
    assert_eq!(sent.len(), 2, "an unknown ODF builds nothing: {sent:?}");
    // The sim takes both.
    rt.eval::<()>("A2.Build(s, 'fx_miner')").unwrap();
    stepped(&mut rt, &mut s);
    // Without the special-forces flag the craft ignores the order.
    let mut unflagged = s.view.clone();
    unflagged.attrs.special_forces.clear();
    let mut rt = runtime_on(&s, unflagged);
    rt.eval::<()>("A2.GetRepair(a)").unwrap();
    assert!(kinds(&mut rt).is_empty());
}

#[test]
fn pause_and_unpause_stop_and_restart_the_world() {
    let s = scene();
    let mut rt = runtime(&s);
    rt.eval::<()>("A2.PauseSimulation(); A2.UnpauseSimulation()").unwrap();
    let sent = kinds(&mut rt);
    assert!(matches!(sent.as_slice(), [CommandKind::Edit(Edit::ScriptPause(true)), CommandKind::Edit(Edit::ScriptPause(false))]), "{sent:?}");
}

#[test]
fn a_looping_path_makes_goto_a_patrol_and_patrol_marks_the_path_for_everyone() {
    let s = scene();
    let mut rt = runtime(&s);
    rt.eval::<()>("A2.SetPathType('P', 2); A2.Goto(a, 'P', false, 1)").unwrap();
    let sent = kinds(&mut rt);
    assert!(matches!(sent.as_slice(), [CommandKind::ScriptOrder(Order::Patrol { .. })]), "{sent:?}");
    rt.eval::<()>("A2.SetPathType('P', 0); A2.Goto(a, 'P', false, 1)").unwrap();
    let sent = kinds(&mut rt);
    assert!(sent.iter().all(|k| matches!(k, CommandKind::ScriptOrder(Order::Move { .. }))) && sent.len() == 2, "{sent:?}");
    // A path the map lacks is left alone; a case variant is another name.
    rt.eval::<()>("A2.SetPathType('Nope', 2); A2.SetPathType('p', 2); A2.Goto(a, 'P', false, 1)").unwrap();
    assert!(kinds(&mut rt).iter().all(|k| matches!(k, CommandKind::ScriptOrder(Order::Move { .. }))));
    // `Patrol` of a dead handle still makes the path loop.
    rt.eval::<()>("A2.Patrol(99999, 'P'); A2.Goto(a, 'P', false, 1)").unwrap();
    assert!(matches!(kinds(&mut rt).as_slice(), [CommandKind::ScriptOrder(Order::Patrol { .. })]));
}

/// A path the map marks as a loop is one from the start, for both games' calls, until the script
/// sets another type.
#[test]
fn a_path_the_map_marks_as_a_loop_makes_goto_a_patrol() {
    let s = scene();
    let cfg = MissionConfig {
        content: Some(s.db.clone()),
        view: Some(s.view.clone()),
        paths: ["Ring", "Way"].map(|label| (label.to_owned(), vec![[10.0, 0.0, 0.0], [20.0, 0.0, 0.0]])).to_vec(),
        looped_paths: vec!["Ring".into()],
        ..MissionConfig::default()
    };
    let mut rt = MissionRuntime::from_source_with("loop.lua", "", 3, cfg);
    rt.eval::<()>(&format!("a = {}", s.ids[0].0)).unwrap();
    for (call, patrols) in [
        ("A2.Goto(a, 'Ring', false, 1)", true),
        ("A1.Goto(a, 'Ring', 0)", true),
        ("A2.Goto(a, 'Way', false, 1)", false),
        ("A2.SetPathType('Ring', 0); A2.Goto(a, 'Ring', false, 1)", false),
    ] {
        rt.eval::<()>(call).unwrap();
        let sent = kinds(&mut rt);
        assert_eq!(sent.iter().any(|k| matches!(k.order(), Some(Order::Patrol { .. }))), patrols, "{call}: {sent:?}");
    }
}

#[test]
fn special_flags_follow_the_armada_one_model() {
    let mut s = scene();
    let mut rt = runtime(&s);
    assert_eq!(rt.eval::<i64>("return A2.CreateSpecialFlag(a, 'x')").unwrap(), 1);
    assert_eq!(rt.eval::<i64>("return A2.CreateSpecialFlag(s, 'y')").unwrap(), 2);
    assert_eq!(rt.eval::<i64>("return A2.CreateSpecialFlag(99999, 'z')").unwrap(), 0, "no object, no flag");
    rt.eval::<()>("A2.RestrictSpecialFlag(1, 1024); A2.RestrictSpecialFlag(1, 16, 'fx_cruiser'); A2.RestrictSpecialFlag(1, 32, b)").unwrap();
    rt.eval::<()>("A2.ClearRestrictions(2); A2.RestrictSpecialFlag(7, 1); A2.ClearRestrictions(7)").unwrap();
    // A script transfer ignores the restrictions (1024 locks the flag against players).
    rt.eval::<()>("A2.TransferFlag(1, b)").unwrap();
    let flags: Vec<FlagEdit> = rt
        .take_commands()
        .into_iter()
        .filter_map(|c| match c.kind {
            CommandKind::Edit(Edit::A1HeroFlag(edit)) => Some(edit),
            _ => None,
        })
        .collect();
    assert_eq!(flags.len(), 7, "two creations, three restrictions, one clear, one transfer: {flags:?}");
    assert!(matches!(flags[2], FlagEdit::Restrict { id: 1, mask: 1024, recipient: None }));
    assert!(matches!(flags[6], FlagEdit::Transfer { id: 1, destination } if destination == s.ids[1]));
    let mut rt = runtime(&s);
    rt.eval::<()>("A2.CreateSpecialFlag(a, 'x'); A2.RestrictSpecialFlag(1, 1024); A2.TransferFlag(1, b)").unwrap();
    let view = stepped(&mut rt, &mut s);
    assert_eq!(view.a1_hero_flags.flag(1).and_then(|f| f.carrier), Some(s.ids[1]));
}

#[test]
fn replace_object_queues_a_silent_replacement_and_keeps_the_object_for_an_unknown_odf() {
    let s = scene();
    let mut rt = runtime(&s);
    let token = rt.eval::<i64>("return A2.ReplaceObject(a, 'fx_frigate')").unwrap();
    assert!(token >= i64::from(crate::api::PENDING_TOKEN_BASE), "a pending handle: {token}");
    let sent = kinds(&mut rt);
    assert!(matches!(sent.as_slice(), [CommandKind::Edit(Edit::A1ReplaceRequest { old, .. })] if *old == s.ids[0]), "{sent:?}");
    assert_eq!(rt.eval::<i64>("return A2.ReplaceObject(b, 'nope')").unwrap(), 0);
    assert_eq!(rt.eval::<i64>("return A2.ReplaceObject(99999, 'fx_frigate')").unwrap(), 0);
    assert!(kinds(&mut rt).is_empty());
}

#[test]
fn presentation_requests_are_retained_and_a_billboard_slot_takes_one_effect() {
    let s = scene();
    let mut rt = runtime(&s);
    rt.eval::<()>(
        "A2.AddBillboardEffect(a, 'one'); A2.AddBillboardEffect(a, 'two'); A2.RemoveBillboardEffect(a); \
         A2.AddBillboardEffect(a, 'three'); A2.TriggerGameEvent(0, a); A2.TriggerGameEvent(-1, a); \
         A2.AddToAdLog(a); A2.AddToAdLog(99999); A2.StartCredits(); A2.EndCredits(); A2.EnableLight(a, false)",
    )
    .unwrap();
    let names: Vec<String> = calls(&kinds(&mut rt)).into_iter().map(|(n, _)| n).collect();
    assert_eq!(
        names,
        [
            "A2.AddBillboardEffect",
            "A2.RemoveBillboardEffect",
            "A2.AddBillboardEffect",
            "A2.TriggerGameEvent",
            "A2.AddToAdLog",
            "A2.StartCredits",
            "A2.EndCredits"
        ]
    );
    assert!(rt.unsupported().is_empty(), "{:?}", rt.unsupported());
}

#[test]
fn calls_without_a_sim_seam_are_counted_and_change_nothing() {
    let s = scene();
    let mut rt = runtime(&s);
    rt.eval::<()>("A2.SetVelocity(a, {x=1,y=0,z=0}); A2.SetCombatSpeed(a, 10)").unwrap();
    assert!(kinds(&mut rt).is_empty());
    let counted: Vec<String> = rt.unsupported().into_iter().map(|(k, _)| k).collect();
    for name in ["A2.SetVelocity", "A2.SetCombatSpeed"] {
        assert!(counted.iter().any(|k| k.starts_with(name)), "{name}: {counted:?}");
    }
    assert!(rt.eval::<()>("A2.SetCombatSpeed(a)").is_err(), "the arguments are still checked");
}
