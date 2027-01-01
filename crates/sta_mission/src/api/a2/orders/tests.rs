//! Tests of the order, AI and team calls: authored scenes on fake content
//! (two players), no game files.

use std::sync::Arc;

use sta_content::{ContentDb, MapDef, UnitDef, fake};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};
use sta_sim::command::{Command, CommandKind, Edit, Order};
use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use sta_sim::view::WorldView;
use sta_sim::setup::Controller;
use sta_sim::{Sim, SimEvent, WorldSource};

use crate::api::MissionConfig;
use crate::runtime::MissionRuntime;

struct Scene {
    sim: Sim,
    view: WorldView,
    db: Arc<ContentDb>,
    /// Cruisers of player 0 and 1, a player-0 station, a far player-1 frigate.
    ids: [EntityId; 4],
}

fn setup(db: &Arc<ContentDb>) -> GameSetup {
    let seat = |n| PlayerSetup { id: PlayerId(n), team: TeamId(n), race: "fx".into(), control: Control::Idle };
    GameSetup {
        seed: 3,
        map: Arc::new(MapDef::empty()),
        content: db.clone(),
        players: vec![seat(0), seat(1)],
        options: GameOptions::default(),
    }
}

fn spawn_cmd(db: &ContentDb, seq: u32, odf: &str, player: u8, at: [f32; 3]) -> Command {
    Command {
        player: PlayerId::SCRIPT,
        seq,
        kind: CommandKind::Edit(Edit::Spawn {
            odf: db.key(odf).expect("fake odf"),
            player: PlayerId(player),
            pos: Vec3::from_f32(at),
            heading: (Fixed::ZERO, Fixed::ONE),
        }),
    }
}

fn scene_with(db: Arc<ContentDb>, odfs: [&str; 4], at: [[f32; 3]; 4]) -> Scene {
    scene_owned(db, odfs, at, [0, 1, 0, 1])
}

fn scene_owned(db: Arc<ContentDb>, odfs: [&str; 4], at: [[f32; 3]; 4], players: [u8; 4]) -> Scene {
    let mut sim = Sim::from_setup(&setup(&db));
    let cmds: Vec<Command> =
        (0..4).map(|i| spawn_cmd(&db, i as u32 + 1, odfs[i], players[i], at[i])).collect();
    let out = sim.step(&cmds);
    let find = |p: [f32; 3]| out.view.units.iter().find(|u| u.pos == Vec3::from_f32(p)).expect("scene unit").id;
    let ids = [find(at[0]), find(at[1]), find(at[2]), find(at[3])];
    Scene { sim, view: crate::api::special_forces::flagged_view(&out.view, &db), db, ids }
}

fn scene() -> Scene {
    scene_with(
        Arc::new(fake::db()),
        ["fx_cruiser", "fx_cruiser", "fx_station", "fx_frigate"],
        [[0.0, 0.0, 0.0], [100.0, 0.0, 0.0], [300.0, 0.0, 0.0], [5000.0, 0.0, 0.0]],
    )
}

const PRELUDE: &str = r#"
    A2.paths.P = { {x=10,y=0,z=0}, {x=20,y=0,z=0}, {x=30,y=0,z=0} }
    A2.paths.Q = { {x=500,y=0,z=0} }
    A2.paths.F = { {x=2000,y=0,z=0}, {x=2500,y=0,z=0} }
"#;

fn config(s: &Scene) -> MissionConfig {
    MissionConfig { content: Some(s.db.clone()), view: Some(s.view.clone()), ..MissionConfig::default() }
}

fn runtime(s: &Scene) -> MissionRuntime {
    let rt = MissionRuntime::from_source_with("orders.lua", "", 3, config(s));
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    rt.eval::<()>(&format!(
        "a, b, s, far = {}, {}, {}, {}; {PRELUDE}",
        s.ids[0].0, s.ids[1].0, s.ids[2].0, s.ids[3].0
    ))
    .unwrap();
    rt
}

fn run(s: &Scene, script: &str) -> (MissionRuntime, Vec<Command>) {
    let mut rt = runtime(s);
    rt.eval::<()>(script).unwrap_or_else(|e| panic!("{script}: {e}"));
    let commands = rt.take_commands();
    (rt, commands)
}

fn fails(s: &Scene, script: &str) -> (MissionRuntime, String) {
    let mut rt = runtime(s);
    let err = rt.eval::<()>(script).expect_err(script).to_string();
    assert!(rt.take_commands().is_empty(), "{script} queued commands before failing");
    (rt, err)
}

fn counted(rt: &MissionRuntime, what: &str) -> bool {
    rt.unsupported().iter().any(|(k, _)| k.starts_with(what))
}

fn orders(commands: &[Command]) -> Vec<(PlayerId, Order)> {
    commands
        .iter()
        .map(|c| match &c.kind {
            CommandKind::Order(o) | CommandKind::ScriptOrder(o) => (c.player, o.clone()),
            other => panic!("not an order: {other:?}"),
        })
        .collect()
}

fn at(x: i32) -> Vec3 {
    Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::ZERO }
}

#[test]
fn named_special_attack_queues_the_mounted_slot_for_both_apis() {
    use sta_content::{A2Effect, A2SpecialDef, A2Target, DefRef, Hardpoint, WeaponDef, WeaponKind};
    use sta_sim::command::Target;

    let base = fake::db();
    let mut db = ContentDb::builder().profile(base.profile());
    for unit in base.units() {
        let mut unit = unit.clone();
        if unit.odf == "fx_cruiser" {
            unit.hardpoints.push(Hardpoint { weapon: DefRef::new("fixture_jump"), node: "hp01".into(), arc: None });
        }
        db = db.unit(unit);
    }
    for weapon in base.weapons() {
        db = db.weapon(weapon.clone());
    }
    let mut weapon = WeaponDef::new("fixture_jump", "transwarpdrive", WeaponKind::Beam);
    weapon.a2_special = Some(A2SpecialDef {
        target: A2Target::Point, effect: A2Effect::TranswarpDrive { initial: sta_core::Fixed::ZERO }, duration: 0, flight: 1,
        max_targets: 1, hit_condition: 0, projectile: false,
    });
    let s = scene_with(Arc::new(db.weapon(weapon).build().unwrap()),
        ["fx_cruiser", "fx_cruiser", "fx_station", "fx_frigate"],
        [[0.0, 0.0, 0.0], [100.0, 0.0, 0.0], [300.0, 0.0, 0.0], [5000.0, 0.0, 0.0]]);
    let a = s.ids[0];
    for api in ["A1", "A2"] {
        let (_, commands) = run(&s, &format!("{api}.Special_Attack(a, Vector(20, 0, 0), 'FIXTURE_JUMP.ODF')"));
        assert!(matches!(orders(&commands).as_slice(),
            [(PlayerId::SCRIPT, Order::Special { units, target: Target::Point(p), .. })]
                if units == &[a] && *p == at(20)));
    }
}

#[test]
fn the_script_cargo_commands_use_the_named_station_and_native_resource_number() {
    use sta_content::TradeStationDef;
    use sta_sim::command::{TradeAction, TradeResource};

    let mut station = UnitDef::new("market", "trading_station");
    station.hull = Fixed::from_int(100);
    station.trade_station = Some(TradeStationDef {
        transfer_rate: Fixed::ONE,
        profit_share: Fixed::ZERO,
        goods: Vec::new(),
    });
    let mut cargo = UnitDef::new("merchant", "cargo_ship");
    cargo.hull = Fixed::from_int(100);
    cargo.trade_cargo_capacity = Some(Fixed::from_int(40));
    let db = Arc::new(ContentDb::builder().unit(station).unit(cargo).build().unwrap());
    let s = scene_with(db, ["merchant", "market", "market", "merchant"],
        [[0.0, 0.0, 0.0], [300.0, 0.0, 0.0], [700.0, 0.0, 0.0], [1000.0, 0.0, 0.0]]);
    let (rt, commands) = run(&s, "A2.SetCommandWhatWhoParamVO(a, 37, b, 4, false); A2.SetCommandWhatWhoVO(a, 35, s, false); A2.SetCommandWhatWhoVO(a, 35, far, false)");
    let action = |action| (PlayerId(0), Order::Trade { units: vec![s.ids[0]], action });
    assert_eq!(orders(&commands), [
        action(TradeAction::LoadAt { station: s.ids[1], resource: TradeResource::Metal }),
        action(TradeAction::Destination(s.ids[2])),
    ]);
    assert!(rt.unsupported().is_empty());
}

#[test]
fn goto_a_path_moves_through_its_points_in_order_as_the_owner() {
    let s = scene();
    let (_, commands) = run(&s, "A2.Goto(a, 'P', false, 1)");
    let a = s.ids[0];
    assert_eq!(
        orders(&commands),
        vec![
            (PlayerId(0), Order::Move { units: vec![a], to: at(10), queue: false, mode: None }),
            (PlayerId(0), Order::Move { units: vec![a], to: at(20), queue: true, mode: None }),
            (PlayerId(0), Order::Move { units: vec![a], to: at(30), queue: true, mode: None }),
        ]
    );
}

#[test]
fn goto_an_object_moves_to_its_position_and_ignores_the_trailing_int() {
    let s = scene();
    let (rt, commands) = run(&s, "A2.Goto(a, b, false, 1); A2.Goto(a, s, false, 99)");
    let a = s.ids[0];
    assert_eq!(
        orders(&commands),
        vec![
            (PlayerId(0), Order::Move { units: vec![a], to: at(100), queue: false, mode: None }),
            (PlayerId(0), Order::Move { units: vec![a], to: at(300), queue: false, mode: None }),
        ]
    );
    assert!(rt.unsupported().is_empty());
}

#[test]
fn goto_with_the_warp_flag_is_a_warp_move_on_the_first_leg() {
    let s = scene();
    let a = s.ids[0];
    let (_, commands) = run(&s, "A2.Goto(a, 'P', true, 1); A2.Goto(a, b, true, 1)");
    assert_eq!(
        orders(&commands),
        vec![
            (PlayerId(0), Order::MoveWarp { units: vec![a], to: at(10), queue: false, mode: None }),
            (PlayerId(0), Order::Move { units: vec![a], to: at(20), queue: true, mode: None }),
            (PlayerId(0), Order::Move { units: vec![a], to: at(30), queue: true, mode: None }),
            (PlayerId(0), Order::MoveWarp { units: vec![a], to: at(100), queue: false, mode: None }),
        ]
    );
}

#[test]
fn a_path_the_map_does_not_have_does_nothing_like_the_engines_null_lookup() {
    // LUA-18: the engine's name lookup is null; Goto, Patrol and PointAt do nothing, uncounted.
    let s = scene();
    let (rt, commands) = run(&s, "A2.Goto(a, 'NOPE', false, 1); A2.Patrol(a, 'NOPE'); A2.PointAt(a, 'NOPE')");
    assert!(commands.is_empty(), "{commands:?}");
    assert!(rt.unsupported().is_empty(), "{:?}", rt.unsupported());
    let noted: Vec<String> = rt.absent_paths().into_iter().map(|(k, _)| k).collect();
    assert_eq!(noted, ["absent path 'NOPE' (A2.Goto)", "absent path 'NOPE' (A2.Patrol)", "absent path 'NOPE' (A2.PointAt)"]);
    // a missing path table is still a host gap
    let (rt, err) = fails(&s, "A2.paths = nil; A2.Goto(a, 'P', false, 1)");
    assert!(err.contains("A2.paths"), "{err}");
    assert!(counted(&rt, "A2.Goto"));
}

#[test]
fn an_unowned_unit_is_ordered_as_the_script_seat_and_the_path_lookup_still_runs() {
    // LUA-36: the engine's script order calls test no owner (read from the executable, static).
    let s = scene_owned(
        Arc::new(fake::db()),
        ["fx_cruiser", "fx_cruiser", "fx_station", "fx_frigate"],
        [[0.0, 0.0, 0.0], [100.0, 0.0, 0.0], [300.0, 0.0, 0.0], [5000.0, 0.0, 0.0]],
        [sta_sim::world::NEUTRAL.0, 1, 0, 1],
    );
    for script in ["A2.Goto(a, 'NOPE', false, 1)", "A2.Patrol(a, 'NOPE')"] {
        let (rt, commands) = run(&s, script);
        assert!(commands.is_empty(), "{script}");
        assert!(rt.unsupported().is_empty(), "{script}");
        assert_eq!(rt.absent_paths().len(), 1, "{script}");
    }
    let (_, commands) = run(&s, "A2.Goto(a, 'P', false, 1)");
    assert!(orders(&commands).iter().all(|(p, _)| *p == PlayerId::SCRIPT), "{commands:?}");
    assert_eq!(commands.len(), 3);
}

/// `SetPosition` on a path the map lacks does nothing, as the engine's null lookup does (read
/// from the executable, static): no error, no count, an absent-path note.
#[test]
fn set_position_on_an_absent_path_does_nothing() {
    let s = scene();
    let (rt, commands) = run(&s, "A2.SetPosition(a, 'Nope'); A2.SetPosition(a, 'Nope', 2)");
    assert!(commands.is_empty(), "{commands:?}");
    assert!(rt.unsupported().is_empty(), "{:?}", rt.unsupported());
    let noted: Vec<String> = rt.absent_paths().into_iter().map(|(k, _)| k).collect();
    assert_eq!(noted, ["absent path 'Nope' (A2.SetPosition)"]);
}

#[test]
fn malformed_calls_fail_before_anything_is_queued() {
    let s = scene();
    for script in [
        "A2.Goto(a, 'P', false)",
        "A2.Goto(a, 'P', 0, 1)",
        "A2.Goto('a', 'P', false, 1)",
        "A2.Goto(a, 'P', false, 1.5)",
        "A2.Stop(a)",
        "A2.Stop(a, 1, 2)",
        "A2.Attack(a, b)",
        "A2.AI_Attack(a, 'b')",
        "A2.Mine(a)",
        "A2.SetImpulseSpeed(a, 'fast')",
        "A2.SetImpulseSpeed(a, 0/0)",
        "A2.SetRedAlert()",
        "A2.GetNearestEnemy(a)",
        "A2.BuildObject('fx_frigate', 1, 'P')",
    ] {
        fails(&s, script);
    }
    // No range check in the engine (read from the executable, static): a negative speed is
    // passed on, and the sim holds the craft as it does for 0.
    let (_, commands) = run(&s, "A2.SetImpulseSpeed(a, -1)");
    assert!(matches!(&commands[..], [c] if matches!(c.kind, CommandKind::Edit(Edit::MaxSpeed(_, Some(v))) if v < Fixed::ZERO)), "{commands:?}");
}

#[test]
fn an_absent_or_dying_unit_is_left_alone_like_the_engine_does() {
    let mut s = scene();
    let dying = s.ids[1];
    s.view.units.iter_mut().find(|u| u.id == dying).unwrap().flags = sta_sim::view::UnitFlags::DYING;
    let (rt, commands) = run(
        &s,
        "A2.Goto(9999, 'P', false, 1); A2.Goto(0, b, false, 1); A2.Goto(a, 9999, false, 1); \
         A2.Stop(9999, 1); A2.Attack(a, b, 1); A2.Attack(b, a, 1); A2.AI_Attack(9999, a); \
         A2.Mine(9999, a); A2.SetImpulseSpeed(9999, 5); A2.ResetImpulseSpeed(9999); \
         A2.SetRedAlert(9999); A2.SetGreenAlert(b); assert(A2.GetImpulseSpeed(9999) == 0); \
         assert(A2.GetNearestEnemy(9999, 100) == 0)",
    );
    assert!(commands.is_empty(), "{commands:?}");
    assert!(rt.unsupported().is_empty(), "{:?}", rt.unsupported());
}

#[test]
fn stop_attack_and_ai_attack_are_owner_orders_and_ignore_the_extra_int() {
    let s = scene();
    let (a, b) = (s.ids[0], s.ids[1]);
    let (_, commands) = run(&s, "A2.Stop(a, 1); A2.Attack(a, b, 1); A2.AI_Attack(a, b); A2.Attack(b, a, 77)");
    assert_eq!(
        orders(&commands),
        vec![
            (PlayerId(0), Order::Stop { units: vec![a] }),
            (PlayerId(0), Order::Attack { units: vec![a], target: b }),
            (PlayerId(0), Order::Attack { units: vec![a], target: b }),
            (PlayerId(1), Order::Attack { units: vec![b], target: a }),
        ]
    );
}

#[test]
fn ai_attack_without_a_target_or_toward_a_point_and_the_scripted_orders_are_orders() {
    let s = scene();
    let a = s.ids[0];
    let (rt, commands) = run(&s, "A2.AI_Attack(a); A2.AI_Attack(a, {x=1,y=2,z=3}); A2.Patrol(a, 'P'); A2.SearchAndDestroy(a); A2.Scout(a)");
    assert_eq!(
        orders(&commands),
        vec![
            (PlayerId(0), Order::AttackAny { units: vec![a] }),
            (PlayerId(0), Order::AttackPoint { units: vec![a], at: Vec3::from_f32([1.0, 2.0, 3.0]) }),
            (PlayerId(0), Order::Patrol { units: vec![a], points: vec![at(10), at(20), at(30)] }),
            (PlayerId(0), Order::SearchAndDestroy { units: vec![a] }),
            (PlayerId(0), Order::Scout { units: vec![a] }),
        ]
    );
    assert!(rt.unsupported().is_empty());
    // A dead or absent unit does nothing, no error.
    let (rt, commands) = run(&s, "A2.Patrol(9999, 'P'); A2.Scout(9999); A2.SearchAndDestroy(0)");
    assert!(commands.is_empty() && rt.unsupported().is_empty());
}

#[test]
fn mine_without_a_live_resource_node_orders_mine_without_a_node() {
    let s = scene();
    let a = s.ids[0];
    // No resource in this scene: a handle that is no resource node, or none, is MINE without a
    // node, and the freighter picks its own in the sim's mining step (as the engine does).
    for call in ["A2.Mine(a, s)", "A2.Mine(a, 0)"] {
        let (_, commands) = run(&s, call);
        assert_eq!(orders(&commands), vec![(PlayerId(0), Order::Mine { units: vec![a], node: EntityId::NONE })], "{call}");
    }
}

#[test]
fn impulse_speed_is_a_typed_edit_and_the_getter_follows_it() {
    let s = scene();
    let a = s.ids[0];
    let class = s.db.unit(s.db.key("fx_cruiser").unwrap()).unwrap().movement.max_speed.to_f32();
    let (mut rt, commands) = run(&s, "A2.SetImpulseSpeed(a, 28); assert(A2.GetImpulseSpeed(a) == 28.0)");
    assert_eq!(commands.len(), 1);
    assert_eq!(commands[0].player, PlayerId::SCRIPT);
    assert_eq!(commands[0].kind, CommandKind::Edit(Edit::MaxSpeed(a, Some(Fixed::from_int(28)))));
    rt.eval::<()>("A2.ResetImpulseSpeed(a)").unwrap();
    let reset = rt.take_commands();
    assert_eq!(reset[0].kind, CommandKind::Edit(Edit::MaxSpeed(a, None)));
    let got: f64 = rt.eval("return A2.GetImpulseSpeed(a)").unwrap();
    assert_eq!(got, f64::from(class));
}

#[test]
fn alert_calls_are_applied_by_the_sim_and_read_back_in_the_same_tick_and_from_the_view() {
    let mut s = scene();
    let mut rt = runtime(&s);
    // A new unit is red; a call of this tick shows at once (no voice, no other effect).
    rt.eval::<()>("assert(A2.IsRedAlert(a) and not A2.IsYellowAlert(a) and not A2.IsGreenAlert(a))").unwrap();
    rt.eval::<()>("A2.SetGreenAlert(b); assert(A2.IsGreenAlert(b) and not A2.IsRedAlert(b)); A2.SetYellowAlert(a); assert(A2.IsYellowAlert(a))").unwrap();
    // Gone and non-existent handles read false for every level.
    rt.eval::<()>("assert(not A2.IsRedAlert(123456) and not A2.IsGreenAlert(123456)); A2.SetGreenAlert(123456)").unwrap();
    driven(&mut s, &mut rt, 5);
    assert!(rt.unsupported().is_empty(), "{:?}", rt.unsupported());
    assert_eq!(s.view.attrs.alerts, vec![(s.ids[0], sta_sim::command::AlertState::Yellow), (s.ids[1], sta_sim::command::AlertState::Green)]);
    rt.eval::<()>("assert(A2.IsYellowAlert(a) and A2.IsGreenAlert(b)); A2.SetRedAlert(a); assert(A2.IsRedAlert(a))").unwrap();
    driven(&mut s, &mut rt, 3);
    assert_eq!(s.view.attrs.alerts, vec![(s.ids[1], sta_sim::command::AlertState::Green)]);
}

#[test]
fn alert_calls_do_not_queue_or_answer_for_a_dying_unit() {
    let mut s = scene();
    s.view.units.iter_mut().find(|u| u.id == s.ids[1]).unwrap().flags = sta_sim::view::UnitFlags::DYING;
    let (rt, commands) = run(&s, "A2.SetGreenAlert(b); assert(not A2.IsGreenAlert(b) and not A2.IsRedAlert(b)); A2.SetYellowAlert(a); assert(A2.IsYellowAlert(a))");
    assert_eq!(commands.len(), 1, "{commands:?}: only the live unit's call is queued");
    assert!(rt.unsupported().is_empty());
}

#[test]
fn ally_attack_counters_read_the_views_rows_by_team_number() {
    let mut s = scene();
    s.view.attrs.ally_attacks = vec![(0, 1, 3, 1)];
    let rt = runtime(&s);
    rt.eval::<()>("assert(A2.GetAllyShipAttacks(0, 1) == 3 and A2.GetAllyStationAttacks(0, 1) == 1 and A2.GetAllyShipAttacks(1, 0) == 0 and A2.GetAllyShipAttacks(7, 1) == 0)").unwrap();
}

#[test]
fn latinum_traded_reads_the_views_tally_by_team_number() {
    // #1445: what team 0's cargo ships unloaded at team 1's stations; 0 the other way round and
    // for a number no seat has. A read with an answer is no gap.
    let mut s = scene();
    s.view.attrs.latinum_traded = vec![(sta_core::PlayerId(0), sta_core::PlayerId(1), sta_core::Fixed::from_int(250))];
    let rt = runtime(&s);
    rt.eval::<()>("assert(A2.GetLatinumTraded(0, 1) == 250 and A2.GetLatinumTraded(1, 0) == 0 and A2.GetLatinumTraded(7, 1) == 0)").unwrap();
    assert!(rt.unsupported().is_empty());
    rt.eval::<()>("if A2.GetLatinumTraded(0, 1) >= 250 then A2.SucceedMission(0, 0) end").unwrap();
    assert_eq!(rt.mission_end(100), crate::runtime::MissionEndState::Ended { won: true });
}

#[test]
fn impulse_speed_is_applied_by_the_sim_and_read_back_from_the_view() {
    let mut s = scene();
    let a = s.ids[0];
    let class = s.db.unit(s.db.key("fx_cruiser").unwrap()).unwrap().movement.max_speed.to_f32();
    let mut rt = runtime(&s);
    rt.eval::<()>("A2.SetImpulseSpeed(a, 28)").unwrap();
    driven(&mut s, &mut rt, 3);
    assert_eq!(s.sim.unit(a).unwrap().stats.max_speed, Fixed::from_int(28));
    assert!(!rt.unsupported().iter().any(|(k, _)| k.contains("SetImpulseSpeed")), "{:?}", rt.unsupported());
    let got: f64 = rt.eval("return A2.GetImpulseSpeed(a)").unwrap();
    assert_eq!(got, 28.0);
    // The end of a cineractive resets every craft (the sim's rule); the getter follows the view.
    let end = Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(Edit::Present(sta_sim::present::Presentation::Cineractive { on: false, skippable: false })) };
    s.view = (*s.sim.step(&[end]).view).clone();
    driven(&mut s, &mut rt, 2);
    let got: f64 = rt.eval("return A2.GetImpulseSpeed(a)").unwrap();
    assert_eq!(got, f64::from(class));
    // Set then Reset in one tick: the queued reset wins.
    rt.eval::<()>("A2.SetImpulseSpeed(a, 50); A2.ResetImpulseSpeed(a)").unwrap();
    let got: f64 = rt.eval("return A2.GetImpulseSpeed(a)").unwrap();
    assert_eq!(got, f64::from(class));
}

fn presents(commands: &[Command]) -> usize {
    commands.iter().filter(|c| matches!(c.kind, CommandKind::Edit(Edit::Present(sta_sim::present::Presentation::Cineractive { .. })))).count()
}

#[test]
fn only_a_running_cineractive_sends_the_end_request_that_resets_speeds() {
    let s = scene();
    // No cineractive runs: neither setter nor the release asks the sim to end one.
    let (mut rt, commands) = run(&s, "Cineractive.active = false; Cineractive.skippable = true; Cineractive.skippable = false");
    assert_eq!(presents(&commands), 0, "{commands:?}");
    rt.release_cineractive();
    assert_eq!(presents(&rt.take_commands()), 0);
    // One runs: the skippable setter reports, the end is sent once, a second end is not.
    let (_rt, commands) = run(&s, "Cineractive.active = true; Cineractive.skippable = false; Cineractive.active = false; Cineractive.active = false");
    let kinds: Vec<_> = commands.iter().filter_map(|c| match &c.kind {
        CommandKind::Edit(Edit::Present(sta_sim::present::Presentation::Cineractive { on, .. })) => Some(*on),
        _ => None,
    }).collect();
    assert_eq!(kinds, vec![true, true, false], "{commands:?}");
    // A fault or the mission's end releases a running one (the end is sent), not an idle one.
    let (mut rt2, _) = run(&s, "Cineractive.active = true");
    rt2.release_cineractive();
    assert_eq!(presents(&rt2.take_commands()), 1);
}

#[test]
fn a_set_of_zero_reads_back_as_zero_from_the_view() {
    let mut s = scene();
    let a = s.ids[0];
    let mut rt = runtime(&s);
    rt.eval::<()>("A2.SetImpulseSpeed(a, 0)").unwrap();
    driven(&mut s, &mut rt, 4);
    assert_eq!(s.sim.unit(a).unwrap().stats.max_speed, sta_sim::speed_override::HELD_SPEED);
    let got: f64 = rt.eval("return A2.GetImpulseSpeed(a)").unwrap();
    assert_eq!(got, 0.0);
}

#[test]
fn the_getter_sees_an_edit_the_host_took_before_the_sim_answered() {
    let mut s = scene();
    let a = s.ids[0];
    let mut rt = runtime(&s);
    rt.eval::<()>("A2.SetImpulseSpeed(a, 28)").unwrap();
    driven(&mut s, &mut rt, 1);
    assert_eq!(s.sim.unit(a).unwrap().stats.max_speed, Fixed::from_int(28));
    let got: f64 = rt.eval("return A2.GetImpulseSpeed(a)").unwrap();
    assert_eq!(got, 28.0);
}

#[test]
fn impulse_speed_calls_on_a_station_or_an_absent_unit_do_nothing() {
    let s = scene();
    let (rt, commands) = run(&s, "A2.SetImpulseSpeed(s, 28); A2.ResetImpulseSpeed(s); A2.SetImpulseSpeed(123456, 28); assert(A2.GetImpulseSpeed(s) == 0.0); assert(A2.GetImpulseSpeed(123456) == 0.0)");
    assert!(commands.is_empty(), "{commands:?}");
    assert!(rt.unsupported().is_empty(), "{:?}", rt.unsupported());
}

#[test]
fn the_main_enemy_base_is_the_grid_cell_with_the_most_enemy_stations() {
    let s = scene_with(
        Arc::new(fake::db()),
        ["fx_cruiser", "fx_station", "fx_station", "fx_station"],
        [[0.0, 0.0, 0.0], [550.0, 0.0, 500.0], [-750.0, 0.0, 500.0], [600.0, 0.0, 510.0]],
    );
    let cfg = MissionConfig {
        map_bounds: Some((Vec3::from_f32([-800.0, -500.0, -800.0]), Vec3::from_f32([800.0, 500.0, 800.0]))),
        ..config(&s)
    };
    let mut rt = MissionRuntime::from_source_with("base.lua", "", 3, cfg);
    let point: (f64, f64, f64) = rt.eval("local p = A2.GetMainEnemyBaseLocation(0); return p.x, p.y, p.z").unwrap();
    assert_eq!(point, (400.0, 0.0, 400.0));
    let id = s.ids[0];
    rt.eval::<()>(&format!(
        "A1.AttackMainEnemyBase({0}, false); A1.AttackMainEnemyBase({0}, true); A2.AttackMainEnemyBase({0}, true)",
        id.0,
    )).unwrap();
    let a1_point = Vec3::from_f32([600.0, 0.0, 600.0]);
    let a2_point = Vec3::from_f32([400.0, 0.0, 400.0]);
    assert_eq!(orders(&rt.take_commands()), [
        (PlayerId(0), Order::AttackPoint { units: vec![id], at: a1_point }),
        (PlayerId(0), Order::TacticalAttackPoint { units: vec![id], at: a1_point }),
        (PlayerId(0), Order::AttackPoint { units: vec![id], at: a2_point }),
    ]);
    assert!(rt.unsupported().is_empty());

    let (rt, err) = fails(&s, "A2.Scout()");
    assert!(err.contains("exactly 1"), "{err}");
    assert!(rt.unsupported().is_empty());
}

fn driven(s: &mut Scene, rt: &mut MissionRuntime, ticks: u32) {
    let mut view = Arc::new(s.view.clone());
    let mut events: Vec<SimEvent> = Vec::new();
    for _ in 0..ticks {
        let mut out = Vec::new();
        rt.think(&view, &events, &mut out);
        let o = s.sim.step(&out);
        view = o.view;
        events = o.events;
    }
    s.view = (*view).clone();
}

#[test]
fn get_nearest_enemy_uses_the_xz_square_the_relation_and_visibility() {
    let s = scene();
    let (b, far) = (s.ids[1], s.ids[3]);
    let _ = far;
    run(&s, "assert(A2.GetNearestEnemy(a, 150) == b); assert(A2.GetNearestEnemy(a, 99) == 0)");
    // The station is an ally and the far frigate is outside the square until it is wide enough.
    run(&s, "assert(A2.GetNearestEnemy(a, 400) == b); assert(A2.GetNearestEnemy(s, 6000) == b)");
    // Height is ignored: a candidate 1000 above the unit is still inside the square.
    let mut high = scene();
    high.view.units.iter_mut().find(|u| u.id == b).unwrap().pos.y = Fixed::from_int(1000);
    run(&high, "assert(A2.GetNearestEnemy(a, 150) == b)");
    // Nearest first: move the far frigate (also an enemy) closer than the cruiser.
    let mut near = scene();
    near.view.units.iter_mut().find(|u| u.id == far).unwrap().pos = at(40);
    run(&near, &format!("assert(A2.GetNearestEnemy(a, 150) == {})", far.0));
    // Visibility: with data saying player 1 cannot see the unit, it is not found.
    let mut blind = scene();
    blind.view.visibility = vec![(PlayerId(0), vec![blind.ids[0], b]), (PlayerId(1), vec![b])];
    run(&blind, "assert(A2.GetNearestEnemy(a, 150) == 0)");
    let mut seen = scene();
    seen.view.visibility = vec![(PlayerId(0), vec![seen.ids[0]]), (PlayerId(1), vec![b, seen.ids[0]])];
    run(&seen, "assert(A2.GetNearestEnemy(a, 150) == b)");
}

fn radius_db(radius: i32) -> Arc<ContentDb> {
    let mut ship = UnitDef::new("t_ship", "craft");
    ship.race = "fx".into();
    ship.model = "t_ship".into();
    ship.hull = Fixed::from_int(100);
    ship.radius = Fixed::from_int(radius);
    Arc::new(ContentDb::builder().unit(ship).build().expect("one-unit content"))
}

#[test]
fn get_attack_location_is_the_point_on_the_bounding_sphere_toward_the_other_object() {
    let s = scene_with(
        radius_db(10),
        ["t_ship", "t_ship", "t_ship", "t_ship"],
        [[0.0, 0.0, 0.0], [0.0, 0.0, 100.0], [-100.0, 0.0, 0.0], [5000.0, 0.0, 0.0]],
    );
    let (a, b) = (s.ids[0], s.ids[1]);
    let rt = runtime(&s);
    let toward: (f64, f64, f64) =
        rt.eval(&format!("local v = A2.GetAttackLocation({}, {}); return v.x, v.y, v.z", a.0, b.0)).unwrap();
    assert_eq!(toward, (0.0, 0.0, 10.0));
    // No second object: one radius along +x.
    let alone: (f64, f64, f64) =
        rt.eval(&format!("local v = A2.GetAttackLocation({}, 0); return v.x, v.y, v.z", a.0)).unwrap();
    assert_eq!(alone, (10.0, 0.0, 0.0));
    let up: (f64, f64, f64) =
        rt.eval(&format!("local v = A2.GetAttackLocation({}, {}); return v.x, v.y, v.z", a.0, s.ids[2].0)).unwrap();
    assert_eq!(up, (-10.0, 0.0, 0.0));
    // No first object: the engine's zero vector, whatever the second.
    let absent: (f64, f64, f64) =
        rt.eval(&format!("local v = A2.GetAttackLocation(0, {}); return v.x, v.y, v.z", b.0)).unwrap();
    assert_eq!(absent, (0.0, 0.0, 0.0));
    assert!(!counted(&rt, "A2.GetAttackLocation"), "not a gap");
    // No radius in the content: counted, never guessed.
    let plain = scene();
    let (rt, err) = fails(&plain, "A2.GetAttackLocation(a, b)");
    assert!(err.contains("bounding radius"), "{err}");
    assert!(counted(&rt, "A2.GetAttackLocation: the unit's bounding radius"));
}

#[test]
fn command_calls_map_the_supported_commands_to_orders() {
    let s = scene();
    let (a, b) = (s.ids[0], s.ids[1]);
    // 3 STOP, 4 GO, 6 ATTACK, 21 MINE, 25 BUILD, 35 END_TRADE (values read from the executable).
    let (_, commands) = run(
        &s,
        "A2.SetCommandWhatWhoVO(a, 6, b, false); A2.SetCommandWhatWhoVO(a, 4, b, true); \
         A2.SetCommandWhatWhoVO(a, 21, s, false); \
         A2.SetCommandWhatWhoWhereVO(a, 25, 'fx_station.odf', {x=7,y=0,z=9}, false)",
    );
    let build = sta_sim::command::Order::Build {
        builder: a,
        what: s.db.key("fx_station").unwrap(),
        at: Some(Vec3 { x: Fixed::from_int(7), y: Fixed::ZERO, z: Fixed::from_int(9) }),
    };
    assert_eq!(
        orders(&commands),
        vec![
            (PlayerId(0), Order::Attack { units: vec![a], target: b }),
            (PlayerId(0), Order::Move { units: vec![a], to: at(100), queue: false, mode: None }),
            (PlayerId(0), Order::Mine { units: vec![a], node: s.ids[2] }),
            (PlayerId(0), build),
        ]
    );
    // An absent object means nothing happens (the engine needs both).
    let (rt, commands) = run(&s, "A2.SetCommandWhatWhoVO(a, 46, 0, false); A2.SetCommandWhatWhoParamVO(a, 37, 0, 4, false)");
    assert!(commands.is_empty() && rt.unsupported().is_empty());
    // One of the engine's own commands (a special attack with the weapon class the calls never
    // set) is counted and gives no order; the script goes on.
    let (rt, commands) = run(&s, "A2.SetCommandWhatWhoVO(a, 7, b, false)");
    assert!(commands.is_empty() && counted(&rt, "A2.SetCommandWhatWhoVO: command 7"));
    // The parameter form's parameter is not read by GO, and the position form is always BUILD.
    let (rt, commands) = run(
        &s,
        "A2.SetCommandWhatWhoParamVO(a, 4, b, 4, false); A2.SetCommandWhatWhoWhereVO(a, 4, 'fx_station', {x=7,y=0,z=9}, false)",
    );
    assert!(rt.unsupported().is_empty(), "{:?}", rt.unsupported());
    let station = s.db.key("fx_station").unwrap();
    assert_eq!(
        orders(&commands),
        [
            (PlayerId(0), Order::Move { units: vec![a], to: at(100), queue: false, mode: None }),
            (PlayerId(0), Order::Build { builder: a, what: station, at: Some(Vec3::from_f32([7.0, 0.0, 9.0])) }),
        ]
    );
    // A patrol between the unit and the object, a rally point on the object, and nothing for BUILD
    // and COLONIZE with a craft as target.
    let (rt, commands) = run(
        &s,
        "A2.SetCommandWhatWhoVO(a, 26, b, false); A2.SetCommandWhatWhoVO(s, 16, b, false); \
         A2.SetCommandWhatWhoVO(a, 25, b, false); A2.SetCommandWhatWhoVO(a, 38, b, false); A2.SetCommandWhatWhoVO(a, 31, b, false)",
    );
    assert!(rt.unsupported().is_empty(), "{:?}", rt.unsupported());
    assert_eq!(
        orders(&commands),
        [
            (PlayerId(0), Order::Patrol { units: vec![a], points: vec![at(0), at(100)] }),
            (PlayerId(0), Order::Rally { builders: vec![s.ids[2]], at: sta_sim::command::Target::Point(at(100)) }),
            (PlayerId(0), Order::Move { units: vec![a], to: at(100), queue: false, mode: None }),
        ]
    );
    let (_, err) = fails(&s, "A2.SetCommandWhatWhoVO(a, 57, b, false)");
    assert!(err.contains("AiCommand"), "{err}");
    // A class the engine does not find: nothing, silently (read from the executable, static).
    let (rt, commands) = run(&s, "A2.SetCommandWhatWhoWhereVO(a, 25, 'no_such', {x=1,y=0,z=1}, false)");
    assert!(commands.is_empty() && rt.unsupported().is_empty(), "{commands:?}");
}

/// The commands the engine carries out without reading the target are given whatever the object
/// (it must still be live); GO_WARP toward an object is `Goto(unit, object, true)`.
#[test]
fn command_calls_give_the_commands_that_ignore_their_target() {
    use sta_sim::command::{AlertState, AutonomyKind, AutonomyLevel};
    let s = scene();
    let a = s.ids[0];
    // 3 STOP, 24 SCOUT, 22 SEARCH_AND_DESTROY, 17 GET_REPAIR, 28 YELLOW_ALERT, 43 GO_WARP,
    // and through the parameter form 48 SPECIAL_WEAPON_AUTONOMY_HIGH (values read from the executable).
    let (rt, commands) = run(
        &s,
        "A2.SetCommandWhatWhoVO(a, 3, b, false); A2.SetCommandWhatWhoVO(a, 24, b, false); \
         A2.SetCommandWhatWhoVO(a, 22, a, false); A2.SetCommandWhatWhoVO(a, 17, b, false); \
         A2.SetCommandWhatWhoVO(a, 28, b, false); A2.SetCommandWhatWhoVO(a, 43, b, false); \
         A2.SetCommandWhatWhoParamVO(a, 48, a, 0, false)",
    );
    assert!(rt.unsupported().is_empty(), "{:?}", rt.unsupported());
    let p0 = |o| (PlayerId(0), o);
    assert_eq!(
        orders(&commands),
        vec![
            p0(Order::Stop { units: vec![a] }),
            p0(Order::Scout { units: vec![a] }),
            p0(Order::SearchAndDestroy { units: vec![a] }),
            p0(Order::Repair { units: vec![a], yard: None }),
            p0(Order::Alert { units: vec![a], level: AlertState::Yellow }),
            p0(Order::MoveWarp { units: vec![a], to: at(100), queue: false, mode: None }),
            p0(Order::Autonomy { units: vec![a], kind: AutonomyKind::SpecialWeapon, level: AutonomyLevel::High }),
            p0(Order::Stop { units: vec![a] }),
        ]
    );
}

#[test]
fn other_a2_calls_still_work_and_keep_their_errors() {
    let s = scene();
    let (rt, commands) = run(&s, "assert(A2.GetRealTeam(a) == 0 and A2.GetRealTeam(b) == 1)");
    assert!(commands.is_empty());
    assert_eq!(rt.eval::<i64>("return A2.GetRealTeam(9999)").unwrap(), 0, "the engine's dead-handle team");
    let err = rt.eval::<()>("A2.GetRealTeam()").unwrap_err().to_string();
    assert!(err.contains("A2.GetRealTeam"), "{err}");
    // An integer that is not a pending handle is passed through untouched.
    rt.eval::<()>("assert(not A2.Exists(0x7ffffff0))").unwrap();
}

fn edits(commands: &[Command]) -> Vec<Edit> {
    commands
        .iter()
        .map(|c| match &c.kind {
            CommandKind::Edit(e) => {
                assert_eq!(c.player, PlayerId::SCRIPT);
                e.clone()
            }
            other => panic!("not an edit: {other:?}"),
        })
        .collect()
}

#[test]
fn placement_and_facing_calls_queue_typed_script_edits() {
    let s = scene();
    let a = s.ids[0];
    let (rt, commands) = run(
        &s,
        "A2.SetPosition(a, 'P'); A2.SetPosition(a, 'P', 2); A2.PointAt(a, b); A2.PointAt(a, 'F'); \
         A2.SetAngularVelocity(a, Vector(0.1, 0.5, 0.2)); A2.SetPosition(0, 'P'); A2.PointAt(0, b); A2.SetAngularVelocity(0, Vector(0, 1, 0))",
    );
    assert_eq!(
        edits(&commands),
        vec![
            Edit::Position(a, at(10)),
            Edit::Position(a, at(30)),
            // The direction from where the unit now is (30, after its queued SetPosition); the sim normalises it.
            Edit::Heading(a, (Fixed::from_int(70), Fixed::ZERO)),
            Edit::Heading(a, (Fixed::from_int(1970), Fixed::ZERO)),
            // Pitch, yaw, roll: the sim's pitch and yaw rates run the other way from the engine's.
            Edit::Spin(a, [Fixed::from_f64(-0.1), Fixed::from_f64(-0.5), Fixed::from_f64(0.2)]),
        ],
        "an absent unit's calls queue nothing"
    );
    assert!(rt.unsupported().is_empty(), "{:?}", rt.unsupported());
}

#[test]
fn placement_and_facing_calls_reject_bad_input_without_queuing() {
    let s = scene();
    // A point the path does not have still raises and is counted (only an absent path is a no-op).
    let script = "A2.SetPosition(a, 'P', 3)";
    let (rt, err) = fails(&s, script);
    assert!(err.contains("is not available"), "{script}: {err}");
    assert!(counted(&rt, "A2.SetPosition"), "{script}");
    for script in [
        "A2.SetPosition(a)", "A2.SetPosition(a, 5)", "A2.SetPosition(a, 'P', 1.5)", "A2.PointAt(a, nil)",
        "A2.SetAngularVelocity(a, 1)", "A2.SetAngularVelocity(a, Vector(0, 1/0, 0))",
        "A2.SetAngularVelocity(a, Vector(0, 0/0, 0))",
    ] {
        let (_, err) = fails(&s, script);
        assert!(err.contains("A2."), "{script}: {err}");
    }
    // Pointed at itself: the engine's facing is not finite there (measured): counted, nothing
    // queued, no error.
    let (rt, commands) = run(&s, "A2.PointAt(a, a)");
    assert!(commands.is_empty());
    assert!(counted(&rt, "A2.PointAt"));
}

#[test]
fn point_at_the_path_the_unit_was_just_placed_on_is_carried_out() {
    // A mission places a unit on a path's point and points it at the same path. The engine aims
    // from the model's centre, a little off the point, and the unit plays on (measured): the call
    // is carried out, so a later team count is not held back. STA64 keeps the facing.
    let s = scene();
    let a = s.ids[0];
    let (rt, commands) = run(&s, "A2.SetPosition(a, 'P'); A2.PointAt(a, 'P')");
    assert_eq!(edits(&commands), vec![Edit::Position(a, at(10))]);
    assert!(rt.unsupported().is_empty(), "{:?}", rt.unsupported());
}

#[test]
fn queued_placement_edits_land_in_the_sim() {
    let mut s = scene();
    let (a, b) = (s.ids[0], s.ids[1]);
    let (_, commands) = run(&s, "A2.SetPosition(a, 'F', 1); A2.PointAt(a, 'P')");
    let out = s.sim.step(&commands);
    assert!(!out.events.iter().any(|e| matches!(e, sta_sim::SimEvent::Rejected { .. })));
    let u = s.sim.unit(a).unwrap();
    assert_eq!(u.pos, at(2500));
    // From (2500, 0, 0) toward (10, 0, 0): facing -x.
    assert_eq!(u.heading, (-Fixed::ONE, Fixed::ZERO));
    assert_eq!(s.sim.unit(b).unwrap().pos, at(100));
}

#[test]
fn ai_team_load_aip_queues_the_request_for_the_host() {
    let s = scene();
    let (rt, _) = run(&s, "A2.AI_Team_Load_AIP(2, 'x.aip'); A2.AI_Team_Load_AIP(2, 'Y.AIP')");
    assert_eq!(rt.unsupported(), [("Player.loadAIP".to_owned(), 2)], "counted until a host takes them");
    let got = rt.take_ai_requests();
    assert!(rt.unsupported().is_empty());
    let team = PlayerId(2);
    assert_eq!(got, [sta_ai::AiRequest::Load(team, "x.aip".into()), sta_ai::AiRequest::Load(team, "Y.AIP".into())]);
    assert!(rt.take_ai_requests().is_empty(), "taken once");
}

mod guard_tests;

#[test]
fn mine_at_a_transfer_station_passes_it_in_the_armada_ii_family() {
    let base = fake::db();
    let mut builder = ContentDb::builder().profile(sta_content::Profile::Sta2Classic).features(base.features().clone());
    for weapon in base.weapons() {
        builder = builder.weapon(weapon.clone());
    }
    for unit in base.units() {
        builder = builder.unit(unit.clone());
    }
    let s = scene_with(
        Arc::new(builder.build().unwrap()),
        ["fx_miner", "fx_cruiser", "fx_station", "fx_frigate"],
        [[0.0, 0.0, 0.0], [100.0, 0.0, 0.0], [300.0, 0.0, 0.0], [5000.0, 0.0, 0.0]],
    );
    let (a, station) = (s.ids[0], s.ids[2]);
    // The freighter remembers the station as its drop-off (the sim's `economy::remembered`); any
    // other live object passes too (on a craft, the sim's ships-weapon attack), and a dead or
    // absent handle is MINE without a node.
    let (_, commands) = run(&s, "A2.Mine(a, s)");
    assert_eq!(orders(&commands), vec![(PlayerId(0), Order::Mine { units: vec![a], node: station })]);
    let (_, commands) = run(&s, "A2.Mine(a, b)");
    assert_eq!(orders(&commands), vec![(PlayerId(0), Order::Mine { units: vec![a], node: s.ids[1] })]);
    let (_, commands) = run(&s, "A2.Mine(a, 0)");
    assert_eq!(orders(&commands), vec![(PlayerId(0), Order::Mine { units: vec![a], node: EntityId::NONE })]);
}
