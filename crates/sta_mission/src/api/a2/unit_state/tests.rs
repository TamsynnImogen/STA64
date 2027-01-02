//! B7a (#2028): the Armada II state queries no stock mission calls, against invented content,
//! a real sim and, where the sim's state is hard to reach in a unit test, an edited view.

use std::sync::Arc;

use sta_content::{ContentDb, MapDef, Profile, Rules, UnitDef};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};
use sta_sim::command::{Command, CommandKind, Edit, Subsystem};
use sta_sim::orders::A1OrderMode;
use sta_sim::setup::{Control, Controller, GameOptions, GameSetup, PlayerSetup};
use sta_sim::view::{TransitPhase, TransitRow, WorldView};
use sta_sim::{Sim, SimEvent, WorldSource};

use crate::api::MissionConfig;
use crate::runtime::MissionRuntime;

const HP: i32 = 10;

fn db(profile: Profile) -> Arc<ContentDb> {
    db_with(profile, |_| {})
}

/// [`db`] with the ship class (and the scout, a copy of it) changed by `edit`.
fn db_with(profile: Profile, edit: impl Fn(&mut UnitDef)) -> Arc<ContentDb> {
    let mut ship = UnitDef::new("t_ship", "craft");
    ship.race = "testrace".into();
    ship.hull = Fixed::from_int(100);
    ship.shields.max = Fixed::from_int(200);
    ship.system_hit_points = [Fixed::from_int(HP); 5];
    ship.special_energy_max = Fixed::from_int(100);
    ship.movement.combat_speed = Fixed::from_int(70);
    ship.stats.ship_type = Some("A".into());
    edit(&mut ship);
    let mut scout = ship.clone();
    scout.odf = "t_scout".into();
    scout.stats.ship_type = Some("E".into());
    let mut hauler = UnitDef::new("t_hauler", "freighter");
    hauler.race = "testrace".into();
    hauler.hull = Fixed::from_int(50);
    let mut rock = UnitDef::new("t_rock", "background_obj");
    rock.hull = Fixed::from_int(50);
    let (rules, _) = Rules::from_header("int MAX_DILITHIUM = 4321;\nint MAX_METAL = 765;\nint MAX_LATINUM = 99;\n");
    let db = ContentDb::builder().profile(profile).unit(ship).unit(scout).unit(hauler).unit(rock).build().expect("content");
    Arc::new(db.with_rules(rules))
}

struct Scene {
    sim: Sim,
    setup: GameSetup,
    rt: MissionRuntime,
    /// A ship of player 0, a ship of player 1, a freighter of player 0, a prop, a scout of player 1.
    ids: [EntityId; 5],
}

fn scene_with(profile: Profile) -> Scene {
    scene_of(db(profile))
}

fn scene_of(db: Arc<ContentDb>) -> Scene {
    let seat = |n| PlayerSetup { id: PlayerId(n), team: TeamId(n), race: "testrace".into(), control: Control::Idle };
    let setup = GameSetup { seed: 3, map: Arc::new(MapDef::empty()), content: db.clone(), players: vec![seat(0), seat(1)], options: GameOptions::default() };
    let mut sim = Sim::from_setup(&setup);
    let spawn = |seq, odf: &str, player: u8, x: f32| Command {
        player: PlayerId::SCRIPT,
        seq,
        kind: CommandKind::Edit(Edit::Spawn { odf: db.key(odf).expect("odf"), player: PlayerId(player), pos: Vec3::from_f32([x, 0.0, 0.0]), heading: (Fixed::ZERO, Fixed::ONE) }),
    };
    let out = sim.step(&[spawn(1, "t_ship", 0, 0.0), spawn(2, "t_ship", 1, 100.0), spawn(3, "t_hauler", 0, 200.0), spawn(4, "t_rock", 0, 300.0), spawn(5, "t_scout", 1, 400.0)]);
    let at = |x: f32| out.view.units.iter().find(|u| u.pos == Vec3::from_f32([x, 0.0, 0.0])).expect("unit").id;
    let ids = [at(0.0), at(100.0), at(200.0), at(300.0), at(400.0)];
    let cfg = MissionConfig { content: Some(db.clone()), view: Some((*out.view).clone()), ..MissionConfig::default() };
    let rt = MissionRuntime::from_source_with("b7a.lua", "", 3, cfg);
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    rt.eval::<()>(&format!("a, b, f, rock, scout = {}, {}, {}, {}, {}", ids[0].0, ids[1].0, ids[2].0, ids[3].0, ids[4].0)).unwrap();
    Scene { sim, setup, rt, ids }
}

fn scene() -> Scene {
    scene_with(Profile::Sta2Classic)
}

impl Scene {
    /// The script's commands (and `extra`) go to the sim; the runtime sees the next view.
    fn step(&mut self, extra: &[Command]) -> WorldView {
        let mut commands = self.rt.take_commands();
        commands.extend_from_slice(extra);
        let out = self.sim.step(&commands);
        let mut later = Vec::new();
        self.rt.think(&out.view, &out.events, &mut later);
        (*out.view).clone()
    }

    /// The runtime sees `edit` applied to the current view (state a unit test cannot easily reach).
    fn show(&mut self, edit: impl FnOnce(&mut WorldView)) {
        let mut view = self.sim.view().as_ref().clone();
        edit(&mut view);
        let mut later = Vec::new();
        self.rt.think(&view, &[], &mut later);
    }
}

fn script(seq: u32, e: Edit) -> Command {
    Command { player: PlayerId::SCRIPT, seq: 1000 + seq, kind: CommandKind::Edit(e) }
}

fn eval<T: crate::runtime::EvalResult>(rt: &MissionRuntime, chunk: &str) -> T {
    rt.eval(chunk).unwrap_or_else(|e| panic!("{chunk}: {e}"))
}

fn systems(rt: &MissionRuntime, system: &str, unit: &str) -> [bool; 3] {
    ["Active", "Disabled", "Destroyed"].map(|verb| eval(rt, &format!("return A2.{system}{verb}({unit})")))
}

const SYSTEM_NAMES: [&str; 5] = ["Engines", "Weapons", "ShieldGenerator", "LifeSupport", "Sensors"];

#[test]
fn a_whole_ship_has_every_system_active_and_a_dead_handle_none() {
    let s = scene();
    for name in SYSTEM_NAMES {
        assert_eq!(systems(&s.rt, name, "a"), [true, false, false], "{name}");
        assert_eq!(systems(&s.rt, name, "0"), [false, false, false], "{name} on no object");
        assert_eq!(systems(&s.rt, name, "rock"), [false, false, false], "{name} on a prop");
    }
}

#[test]
fn a_switched_off_system_is_disabled_not_destroyed() {
    let mut s = scene();
    s.rt.eval::<()>("A2.DisableEngines(a, true)").unwrap();
    s.step(&[script(1, Edit::Subsystem(s.ids[0], Subsystem::Sensors, false))]);
    assert_eq!(systems(&s.rt, "Engines", "a"), [false, true, false]);
    assert_eq!(systems(&s.rt, "Sensors", "a"), [false, true, false]);
    assert_eq!(systems(&s.rt, "Weapons", "a"), [true, false, false]);
    // A damaged, switched-off system is both: offline below full hit points, and held off.
    s.step(&[script(2, Edit::SubsystemDamage(s.ids[0], Subsystem::Sensors, Fixed::from_int(3)))]);
    assert_eq!(systems(&s.rt, "Sensors", "a"), [false, true, true]);
    s.rt.eval::<()>("A2.DisableEngines(a, false)").unwrap();
    s.step(&[]);
    // The enable call only clears the flag: the engines are back at the next update.
    assert_eq!(systems(&s.rt, "Engines", "a"), [false, false, false]);
    s.step(&[]);
    assert_eq!(systems(&s.rt, "Engines", "a"), [true, false, false]);
}

#[test]
fn a_system_without_hit_points_left_is_destroyed_and_a_damaged_one_working_is_not() {
    let mut s = scene();
    s.step(&[
        script(1, Edit::SubsystemDamage(s.ids[0], Subsystem::LifeSupport, Fixed::from_int(HP))),
        script(2, Edit::SubsystemDamage(s.ids[0], Subsystem::Weapons, Fixed::from_int(4))),
    ]);
    assert_eq!(systems(&s.rt, "LifeSupport", "a"), [false, false, true], "no hit points left: offline");
    assert_eq!(systems(&s.rt, "Weapons", "a"), [true, false, false], "online but damaged");
}

#[test]
fn a_timed_hold_counts_as_disabled() {
    let mut s = scene();
    let id = s.ids[1];
    s.show(|v| v.attrs.held_systems = vec![(id, 1 << 4)]);
    assert_eq!(systems(&s.rt, "Sensors", "b"), [true, true, false], "the view's hold row alone");
}

#[test]
fn relations_read_one_side_or_the_lower_of_both() {
    let s = scene();
    s.rt.eval::<()>("A2.SetRelation(0, 1, 2); A2.SetRelation(1, 0, 0)").unwrap();
    let ask = |call: &str, a: u8, b: u8| eval::<bool>(&s.rt, &format!("return A2.{call}({a}, {b})"));
    assert!(ask("IsUnconfirmedAlly", 0, 1));
    assert!(ask("IsUnconfirmedEnemy", 1, 0));
    assert!(!ask("IsUnconfirmedNeutral", 0, 1));
    assert!(ask("IsConfirmedEnemy", 0, 1) && ask("IsConfirmedEnemy", 1, 0));
    assert!(!ask("IsConfirmedAlly", 0, 1));
    s.rt.eval::<()>("A2.SetRelation(1, 0, 1)").unwrap();
    assert!(ask("IsConfirmedNeutral", 0, 1));
    assert!(!ask("IsConfirmedNeutral", 0, 0), "a team is its own ally");
    assert!(ask("IsConfirmedAlly", 1, 1));
    assert!(s.rt.eval::<bool>("return A2.IsConfirmedAlly(0, 300)").is_err());
}

#[test]
fn ai_flags_come_from_the_hub_with_this_ticks_switches() {
    let s = scene();
    assert!(!eval::<bool>(&s.rt, "return A2.IsAITeam(1)"));
    assert!(s.rt.unsupported().iter().any(|(k, _)| k.contains("A2.IsAITeam")), "no hub: counted");
    let hub = sta_ai::MissionAiHub::new(sta_ai::AipLibrary::default());
    let _seat = hub.controller(&s.setup, PlayerId(1));
    s.rt.attach_ai_hub(hub.clone());
    assert!(eval::<bool>(&s.rt, "return A2.IsAITeam(1)"));
    assert!(!eval::<bool>(&s.rt, "return A2.IsAITeam(0)"));
    assert!(!eval::<bool>(&s.rt, "return A2.IsAITeam(77)"), "no such seat: not an AI team");
    assert!(!eval::<bool>(&s.rt, "return A2.IsEnabled(1)"));
    s.rt.eval::<()>("A2.EnableTeam(1); A2.EnableTeam(0)").unwrap();
    assert!(eval::<bool>(&s.rt, "return A2.IsEnabled(1)"), "this tick's switch");
    assert!(!eval::<bool>(&s.rt, "return A2.IsEnabled(0)"), "a human team is never enabled");
    hub.submit_requests(s.rt.take_ai_requests());
    assert!(eval::<bool>(&s.rt, "return A2.IsEnabled(1)"));
    s.rt.eval::<()>("A2.DisableAllAITeams()").unwrap();
    assert!(!eval::<bool>(&s.rt, "return A2.IsEnabled(1)"));
}

#[test]
fn flag_queries_name_the_carrier_its_teams_and_race() {
    let mut s = scene_with(Profile::Sta1Classic);
    let flag: i64 = eval(&s.rt, "return A1.CreateSpecialFlag(b, 'f')");
    s.step(&[]);
    assert_eq!(eval::<i64>(&s.rt, &format!("return A2.GetLocationOfFlag({flag})")), i64::from(s.ids[1].0), "the carrier's handle");
    assert_eq!(eval::<i64>(&s.rt, &format!("return A2.GetRealTeamOfFlag({flag})")), 1);
    assert_eq!(eval::<i64>(&s.rt, &format!("return A2.GetPercievedTeamOfFlag({flag})")), 1);
    assert!(eval::<bool>(&s.rt, &format!("return A2.IsRaceOfFlag({flag}, 'testrace')")));
    assert!(!eval::<bool>(&s.rt, &format!("return A2.IsRaceOfFlag({flag}, 'TestRace')")), "case counts");
    assert!(eval::<bool>(&s.rt, "return A2.ObjectHasFlag(b)"));
    assert!(!eval::<bool>(&s.rt, "return A2.ObjectHasFlag(a)"));
    assert_eq!(eval::<i64>(&s.rt, "return A2.GetLocationOfFlag(999)"), 0);
    assert_eq!(eval::<i64>(&s.rt, "return A2.GetRealTeamOfFlag(999)"), -1);
    assert_eq!(eval::<i64>(&s.rt, "return A2.GetPercievedTeamOfFlag(999)"), -1);
    assert!(!eval::<bool>(&s.rt, "return A2.IsRaceOfFlag(999, 'testrace')"));
}

#[test]
fn shields_energy_cargo_and_combat_speed() {
    let mut s = scene();
    s.rt.eval::<()>("A2.SetSpecialEnergy(a, 40)").unwrap();
    s.step(&[script(1, Edit::ShieldPercent(s.ids[0], Fixed::from_f64(0.25)))]);
    assert!((eval::<f64>(&s.rt, "return A2.GetShieldPercent(a)") - 0.25).abs() < 1e-6, "a fraction");
    assert!((eval::<f64>(&s.rt, "return A2.GetRealShieldPercent(a)") - 0.25).abs() < 1e-6);
    assert_eq!(eval::<f64>(&s.rt, "return A2.GetShieldPercent(0)"), -33.0);
    assert_eq!(eval::<f64>(&s.rt, "return A2.GetRealShieldPercent(rock)"), -33.0);
    assert_eq!(eval::<f64>(&s.rt, "return A2.GetSpecialEnergy(a)"), 40.0, "absolute energy");
    assert_eq!(eval::<f64>(&s.rt, "return A2.GetSpecialEnergy(0)"), -1.0);
    assert_eq!(eval::<f64>(&s.rt, "return A2.GetDilithiumOnFreighter(f)"), 0.0);
    assert_eq!(eval::<f64>(&s.rt, "return A2.GetDilithiumOnFreighter(a)"), -1.0);
    assert_eq!(eval::<f64>(&s.rt, "return A2.GetCombatSpeed(a)"), 70.0);
    assert_eq!(eval::<f64>(&s.rt, "return A2.GetCombatSpeed(0)"), 0.0);
}

#[test]
fn a_line_of_sight_effect_answers_the_spy_query() {
    let mut s = scene();
    assert!(!eval::<bool>(&s.rt, "return A2.IsThereARomulanSpyOnShip(a)"));
    let id = s.ids[0];
    s.show(|v| v.a1_specials.line_of_sight = vec![id]);
    assert!(eval::<bool>(&s.rt, "return A2.IsThereARomulanSpyOnShip(a)"));
    assert!(!eval::<bool>(&s.rt, "return A2.IsThereARomulanSpyOnShip(b)"));
}

#[test]
fn mode_queries_read_the_process_state_in_armada_two() {
    let mut s = scene();
    s.step(&[]);
    // The sim lists the mode for every profile now: an idle ship is in stop mode.
    assert!(eval::<bool>(&s.rt, "return A2.InStopMode(a)"));
    assert_eq!(eval::<i64>(&s.rt, "return A2.GetCurrentCommand(a)"), 3);
    assert!(eval::<bool>(&s.rt, "return A2.OutOfSpecialAttackMode(a)"));
    assert!(!eval::<bool>(&s.rt, "return A2.InAttackMode(a)"));
    let (a, b, scout) = (s.ids[0], s.ids[1], s.ids[4]);
    s.show(|v| {
        v.attrs.a1_order_modes = vec![(a, A1OrderMode::Attack), (b, A1OrderMode::SpecialAttack), (scout, A1OrderMode::Other)];
        v.attrs.a1_order_modes.sort_by_key(|r| r.0);
        v.transit_rows = vec![TransitRow { id: scout, gate: a, phase: TransitPhase::Entering, stretch: Fixed::ZERO, pitch: Fixed::ZERO }];
    });
    assert!(eval::<bool>(&s.rt, "return A2.InAttackMode(a)"));
    assert_eq!(eval::<i64>(&s.rt, "return A2.GetCurrentCommand(a)"), 6);
    assert!(!eval::<bool>(&s.rt, "return A2.OutOfSpecialAttackMode(b)"));
    assert_eq!(eval::<i64>(&s.rt, "return A2.GetCurrentCommand(b)"), 7);
    assert!(eval::<bool>(&s.rt, "return A2.InQueue(scout)"));
    assert!(!eval::<bool>(&s.rt, "return A2.InQueue(a)"));
    assert_eq!(eval::<i64>(&s.rt, "return A2.GetCurrentCommand(scout)"), 31);
    // Any other order in force reads as go, a ship at rest beside the one it was sent after included.
    s.show(|v| v.attrs.a1_order_modes = vec![(a, A1OrderMode::Other)]);
    assert_eq!(eval::<i64>(&s.rt, "return A2.GetCurrentCommand(a)"), 4);
    assert!(!eval::<bool>(&s.rt, "return A2.InStopMode(a)"));
    // A dead unit is in no mode, and not "out of" special attack either.
    for call in ["InStopMode", "InAttackMode", "OutOfSpecialAttackMode", "InQueue"] {
        assert!(!eval::<bool>(&s.rt, &format!("return A2.{call}(0)")), "{call}");
    }
    assert_eq!(eval::<i64>(&s.rt, "return A2.GetCurrentCommand(0)"), 0);
}

/// A repair yard's or transfer berth's line is a queue too: the engine's queue managers all set
/// the stage `InQueue` reads (read from the executable, static).
#[test]
fn in_queue_counts_a_docking_line() {
    let mut s = scene();
    let id = s.ids[0];
    assert!(!eval::<bool>(&s.rt, "return A2.InQueue(a)"));
    s.show(|v| v.dock_queued = vec![id]);
    assert!(eval::<bool>(&s.rt, "return A2.InQueue(a)"));
}

#[test]
fn is_valid_tests_the_number_only_and_race_reads_the_one_in_force() {
    let mut s = scene();
    assert!(!eval::<bool>(&s.rt, "return A2.IsValid(0)"));
    assert!(eval::<bool>(&s.rt, "return A2.IsValid(a)"));
    assert!(eval::<bool>(&s.rt, "return A2.IsValid(999999)"), "no lookup");
    assert_eq!(eval::<String>(&s.rt, "return A2.GetRace(a)"), "testrace");
    let id = s.ids[0];
    s.show(|v| v.attrs.races = vec![(id, "otherrace".into())]);
    assert_eq!(eval::<String>(&s.rt, "return A2.GetRace(a)"), "otherrace");
    assert!(eval::<bool>(&s.rt, "return A2.GetRace(0) == nil"));
}

#[test]
fn resource_maxima_ignore_the_team_and_biomatter_truncates() {
    let mut s = scene();
    assert_eq!(eval::<i64>(&s.rt, "return A2.GetMaxDilithium(0)"), 4321);
    assert_eq!(eval::<i64>(&s.rt, "return A2.GetMaxDilithium(5)"), 4321);
    assert_eq!(eval::<i64>(&s.rt, "return A2.GetMaxMetal(1)"), 765);
    assert_eq!(eval::<i64>(&s.rt, "return A2.GetMaxLatinum(-1)"), 99);
    s.step(&[script(1, Edit::Cargo(PlayerId(1), 3, Fixed::from_f64(500.75)))]);
    assert_eq!(eval::<i64>(&s.rt, "return A2.GetBiomatter(1)"), 500);
    assert!(s.rt.eval::<i64>("return A2.GetBiomatter(300)").is_err());
}

#[test]
fn capital_ships_destroyed_is_a_count_of_none() {
    let mut s = scene();
    assert!(!eval::<bool>(&s.rt, "return A2.AllCapitalShipsDestroyed(0)"));
    s.step(&[script(1, Edit::Remove(s.ids[1]))]);
    assert!(eval::<bool>(&s.rt, "return A2.AllCapitalShipsDestroyed(1)"), "the scout is no capital ship");
}

/// The runtime sees the current view without the units `gone`, with `events`.
fn think_without(s: &mut Scene, gone: &[EntityId], events: &[SimEvent]) {
    let mut view = s.sim.view().as_ref().clone();
    view.units.retain(|u| !gone.contains(&u.id));
    let mut later = Vec::new();
    s.rt.think(&view, events, &mut later);
}

fn child(s: &Scene, h: EntityId) -> i64 {
    eval(&s.rt, &format!("return A2.GetReplacementChild({})", h.0))
}

#[test]
fn get_replacement_child_follows_the_replacement_links_under_the_hook() {
    let s = scene();
    assert!(eval::<bool>(&s.rt, "return A2.GetReplacementChild == nil"), "stock Armada II has no such call");
    let mut s = scene_with(Profile::Fo3);
    let [a, _, f, _, scout] = s.ids;
    let replaced = |old, new| SimEvent::Replaced { old, new, select: false };
    think_without(&mut s, &[], &[]);
    assert_eq!(child(&s, a), 0, "a live unit: 0");
    // `a` replaced by the scout.
    think_without(&mut s, &[a], &[replaced(a, scout)]);
    assert_eq!((child(&s, a), child(&s, scout)), (i64::from(scout.0), 0));
    // The scout replaced by the freighter: the original resolves through the root, the scout as
    // the parent.
    think_without(&mut s, &[a, scout], &[replaced(scout, f)]);
    assert_eq!((child(&s, a), child(&s, scout)), (i64::from(f.0), i64::from(f.0)));
    // The newest gone: nothing left.
    think_without(&mut s, &[a, scout, f], &[]);
    assert_eq!((child(&s, a), child(&s, scout), child(&s, f)), (0, 0, 0));
    assert!(s.rt.eval::<i64>("return A2.GetReplacementChild('x')").is_err());
}

/// #2400: a unit without a behaviour controller has no process: it is in neither stop nor attack
/// mode, not out of special attack, and at red alert whatever a script sets (read from the
/// executable, static).
#[test]
fn a_unit_without_a_controller_answers_the_engine_s_fixed_mode_and_alert() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let mut s = scene_of(db_with(profile, |u| {
            u.controller = None;
            u.orders_refused = true;
        }));
        s.step(&[]);
        for call in ["InStopMode", "InAttackMode", "OutOfSpecialAttackMode"] {
            assert!(!eval::<bool>(&s.rt, &format!("return A2.{call}(a)")), "{profile:?} {call}");
        }
        assert!(eval::<bool>(&s.rt, "return A2.IsRedAlert(a)"), "{profile:?}");
        s.rt.eval::<()>("A2.SetGreenAlert(a)").unwrap();
        assert!(eval::<bool>(&s.rt, "return A2.IsRedAlert(a)"), "{profile:?}: this tick");
        s.step(&[]);
        assert!(eval::<bool>(&s.rt, "return A2.IsRedAlert(a)"), "{profile:?}: after the step");
        assert!(!eval::<bool>(&s.rt, "return A2.IsGreenAlert(a)"), "{profile:?}");
    }
    // A unit with a controller keeps the stop mode and the level a script sets.
    let mut s = scene_of(db_with(Profile::Sta2Classic, |u| u.controller = Some(sta_content::Controller::Craft)));
    s.step(&[]);
    assert!(eval::<bool>(&s.rt, "return A2.InStopMode(a)"));
    s.rt.eval::<()>("A2.SetGreenAlert(a)").unwrap();
    s.step(&[]);
    assert!(eval::<bool>(&s.rt, "return A2.IsGreenAlert(a)"));
}

/// #2400: an object without a controller, or with the mine controller, never takes up a command,
/// so its current command is the none it was created with. Before: 4 ("go").
#[test]
fn a_unit_that_takes_up_no_command_answers_no_current_command() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let none = scene_of(db_with(profile, |u| {
            u.controller = None;
            u.orders_refused = true;
        }));
        let mine = scene_of(db_with(profile, |u| u.controller = Some(sta_content::Controller::Mine)));
        for (what, mut s) in [("no controller", none), ("mine controller", mine)] {
            s.step(&[]);
            assert_eq!(eval::<i64>(&s.rt, "return A2.GetCurrentCommand(a)"), 0, "{profile:?} {what}");
            assert!(!eval::<bool>(&s.rt, "return A2.InStopMode(a)"), "{profile:?} {what}");
            assert!(!eval::<bool>(&s.rt, "return A2.OutOfSpecialAttackMode(a)"), "{profile:?} {what}");
        }
    }
    let mut s = scene_of(db_with(Profile::Fo4, |u| u.controller = Some(sta_content::Controller::Craft)));
    s.step(&[]);
    assert_eq!(eval::<i64>(&s.rt, "return A2.GetCurrentCommand(a)"), 3, "a craft controller's idle unit stops");
}
