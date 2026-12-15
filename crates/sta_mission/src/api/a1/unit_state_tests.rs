//! B7a (#2028): the Armada I state queries no stock mission imports, the own-sight rule of the
//! Armada I sight checks and the unread trailing integer of the orders. Invented content.

use std::sync::Arc;

use sta_content::{ContentDb, MapDef, Profile, Rules, UnitDef};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};
use sta_sim::command::{Command, CommandKind, Edit};
use sta_sim::setup::{Control, Controller, GameOptions, GameSetup, PlayerSetup};
use sta_sim::view::WorldView;
use sta_sim::{Sim, WorldSource};

use crate::api::MissionConfig;
use crate::runtime::MissionRuntime;

const HP: i32 = 10;

fn db() -> Arc<ContentDb> {
    let mut ship = UnitDef::new("t_ship", "craft");
    ship.race = "testrace".into();
    ship.model = "t_ship".into();
    ship.hull = Fixed::from_int(100);
    ship.radius = Fixed::from_int(10);
    ship.system_hit_points = [Fixed::from_int(HP); 5];
    ship.special_energy_max = Fixed::from_int(100);
    let mut rock = UnitDef::new("t_rock", "background_obj");
    rock.model = "t_rock".into();
    rock.hull = Fixed::from_int(50);
    let (rules, _) = Rules::from_header("int cfgMaxCrew = 500;\nint cfgStartingCrew = 100;\nint cfgMaxOfficers = 7;\n");
    let db = ContentDb::builder().profile(Profile::Sta1Classic).unit(ship).unit(rock).build().expect("content");
    Arc::new(db.with_rules(rules))
}

struct Scene {
    sim: Sim,
    setup: GameSetup,
    rt: MissionRuntime,
    /// A ship of player 0, a ship of player 1, a ship of player 2, a prop.
    ids: [EntityId; 4],
}

fn scene() -> Scene {
    let db = db();
    let seat = |n| PlayerSetup { id: PlayerId(n), team: TeamId(n), race: "testrace".into(), control: Control::Idle };
    let setup = GameSetup { seed: 5, map: Arc::new(MapDef::empty()), content: db.clone(), players: vec![seat(0), seat(1), seat(2)], options: GameOptions::default() };
    let mut sim = Sim::from_setup(&setup);
    let spawn = |seq, odf: &str, player: u8, x: f32| Command {
        player: PlayerId::SCRIPT,
        seq,
        kind: CommandKind::Edit(Edit::Spawn { odf: db.key(odf).expect("odf"), player: PlayerId(player), pos: Vec3::from_f32([x, 0.0, 0.0]), heading: (Fixed::ZERO, Fixed::ONE) }),
    };
    let out = sim.step(&[spawn(1, "t_ship", 0, 0.0), spawn(2, "t_ship", 1, 100.0), spawn(3, "t_ship", 2, 200.0), spawn(4, "t_rock", 0, 300.0)]);
    let at = |x: f32| out.view.units.iter().find(|u| u.pos == Vec3::from_f32([x, 0.0, 0.0])).expect("unit").id;
    let ids = [at(0.0), at(100.0), at(200.0), at(300.0)];
    let cfg = MissionConfig { content: Some(db.clone()), view: Some((*out.view).clone()), ..MissionConfig::default() };
    let rt = MissionRuntime::from_source_with("b7a1.lua", "", 5, cfg);
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    rt.eval::<()>(&format!("a, b, c, rock = {}, {}, {}, {}", ids[0].0, ids[1].0, ids[2].0, ids[3].0)).unwrap();
    Scene { sim, setup, rt, ids }
}

impl Scene {
    fn step(&mut self) -> WorldView {
        let commands = self.rt.take_commands();
        let out = self.sim.step(&commands);
        let mut later = Vec::new();
        self.rt.think(&out.view, &out.events, &mut later);
        (*out.view).clone()
    }

    fn show(&mut self, edit: impl FnOnce(&mut WorldView)) {
        let mut view = self.sim.view().as_ref().clone();
        edit(&mut view);
        let mut later = Vec::new();
        self.rt.think(&view, &[], &mut later);
    }
}

fn eval<T: crate::runtime::EvalResult>(rt: &MissionRuntime, chunk: &str) -> T {
    rt.eval(chunk).unwrap_or_else(|e| panic!("{chunk}: {e}"))
}

fn systems(rt: &MissionRuntime, system: &str, unit: &str) -> [bool; 3] {
    ["Active", "Disabled", "Destroyed"].map(|verb| eval(rt, &format!("return A1.{system}{verb}({unit})")))
}

#[test]
fn subsystem_queries_tell_a_switch_from_destruction() {
    let mut s = scene();
    for name in ["Engines", "Weapons", "ShieldGenerator", "LifeSupport", "Sensors"] {
        assert_eq!(systems(&s.rt, name, "a"), [true, false, false], "{name}");
        assert_eq!(systems(&s.rt, name, "0"), [false, false, false], "{name}: no object");
        assert_eq!(systems(&s.rt, name, "rock"), [false, false, false], "{name}: a prop");
    }
    s.rt.eval::<()>("A1.DisableShieldGenerator(a, true); A1.DestroySensors(b)").unwrap();
    s.step();
    assert_eq!(systems(&s.rt, "ShieldGenerator", "a"), [false, true, false]);
    assert_eq!(systems(&s.rt, "Sensors", "b"), [false, false, true]);
    assert_eq!(systems(&s.rt, "Engines", "b"), [true, false, false]);
}

#[test]
fn relations_read_one_side_or_the_lower_of_both() {
    let s = scene();
    s.rt.eval::<()>("A1.SetRelation(1, 2, 2); A1.SetRelation(2, 1, 0)").unwrap();
    assert!(eval::<bool>(&s.rt, "return A1.IsUnconfirmedAlly(1, 2)"));
    assert!(eval::<bool>(&s.rt, "return A1.IsUnconfirmedEnemy(2, 1)"));
    assert!(eval::<bool>(&s.rt, "return A1.IsConfirmedEnemy(1, 2)"));
    assert!(!eval::<bool>(&s.rt, "return A1.IsConfirmedAlly(1, 2)"));
    assert!(!eval::<bool>(&s.rt, "return A1.IsUnconfirmedNeutral(1, 2)"));
    s.rt.eval::<()>("A1.SetRelation(2, 1, 1)").unwrap();
    assert!(eval::<bool>(&s.rt, "return A1.IsConfirmedNeutral(1, 2)"));
    assert!(s.rt.eval::<bool>("return A1.IsConfirmedNeutral(1, 99)").is_err(), "not a team");
}

#[test]
fn perceived_team_ai_flags_and_team_pools() {
    let mut s = scene();
    s.rt.eval::<()>("A1.SetPerceivedTeam(a, 2); A1.SetTeamCrew(1, 50.5)").unwrap();
    let view = s.step();
    assert_eq!(eval::<i64>(&s.rt, "return A1.GetPerceivedTeam(a)"), 2);
    assert_eq!(eval::<i64>(&s.rt, "return A1.GetPerceivedTeam(b)"), 1);
    assert_eq!(eval::<i64>(&s.rt, "return A1.GetPerceivedTeam(0)"), 0);
    assert_eq!(eval::<f64>(&s.rt, "return A1.GetTeamCrew(1)"), 50.5);
    assert_eq!(eval::<f64>(&s.rt, "return A1.GetMaxCrew(1)"), 500.0);
    let [used, cap] = view.player(PlayerId(1)).expect("seat").officers;
    assert_eq!(eval::<f64>(&s.rt, "return A1.GetMaxOfficers(1)"), f64::from(cap.to_f32()));
    assert_eq!(eval::<f64>(&s.rt, "return A1.GetOfficers(1)"), f64::from((cap - used).to_f32()));
    assert!(cap > Fixed::ZERO);

    let hub = sta_ai::MissionAiHub::new(sta_ai::AipLibrary::default());
    let _seat = hub.controller(&s.setup, PlayerId(2));
    s.rt.attach_ai_hub(hub);
    assert!(eval::<bool>(&s.rt, "return A1.IsAITeam(2)"));
    assert!(!eval::<bool>(&s.rt, "return A1.IsAITeam(1)"));
    s.rt.eval::<()>("A1.EnableTeam(2)").unwrap();
    assert!(eval::<bool>(&s.rt, "return A1.IsEnabled(2)"));
    s.rt.eval::<()>("A1.DisableTeam(2)").unwrap();
    assert!(!eval::<bool>(&s.rt, "return A1.IsEnabled(2)"));
    assert!(s.rt.eval::<bool>("return A1.IsAITeam(99)").is_err());
}

#[test]
fn odf_race_and_special_energy() {
    let mut s = scene();
    assert!(eval::<bool>(&s.rt, "return A1.IsOdf(a, 'T_SHIP')"));
    assert!(!eval::<bool>(&s.rt, "return A1.IsOdf(a, 't_ship.odf')"), "the engine keeps the stem");
    assert!(!eval::<bool>(&s.rt, "return A1.IsOdf(0, 't_ship')"));
    assert!(eval::<bool>(&s.rt, "return A1.IsRace(a, 'TestRace')"));
    assert!(!eval::<bool>(&s.rt, "return A1.IsRace(a, 'other')"));
    s.rt.eval::<()>("A1.SetSpecialEnergy(a, 25)").unwrap();
    s.step();
    assert!((eval::<f64>(&s.rt, "return A1.GetSpecialEnergy(a)") - 0.25).abs() < 1e-6, "a fraction of the maximum");
    assert_eq!(eval::<f64>(&s.rt, "return A1.GetSpecialEnergy(0)"), -1.0);
    assert_eq!(eval::<f64>(&s.rt, "return A1.GetSpecialEnergy(rock)"), -1.0);
}

#[test]
fn sight_checks_use_the_teams_own_scan_only() {
    let mut s = scene();
    let [a, b, c, rock] = s.ids;
    // Teams 0 and 1 are confirmed allies; c (team 2) is in the allied view of team 0 only
    // through team 1's scan.
    s.show(|v| {
        v.visibility = vec![(PlayerId(0), vec![a, b, c, rock]), (PlayerId(1), vec![a, b, c, rock]), (PlayerId(2), vec![c])];
        v.scanned = vec![(PlayerId(0), vec![a, b, rock]), (PlayerId(1), vec![a, b, c, rock]), (PlayerId(2), vec![c])];
    });
    assert!(!eval::<bool>(&s.rt, "return A1.IsVisibleToTeam(c, 0)"));
    assert!(eval::<bool>(&s.rt, "return A1.IsVisibleToTeam(c, 1)"));
    assert_eq!(eval::<i64>(&s.rt, "return A1.CountVisibleUnits(0, 2, false, nil)"), 0);
    assert_eq!(eval::<i64>(&s.rt, "return A1.CountVisibleUnits(1, 2, false, nil)"), 1);
    assert_eq!(eval::<i64>(&s.rt, "return A1.CountVisibleUnitsNearObject(a, -1, 2, false, nil)"), 0);
    assert_eq!(eval::<i64>(&s.rt, "return A1.CountVisibleUnitsNearObject(b, -1, 2, false, nil)"), 1);
}

#[test]
fn count_visible_units_with_perceived_needs_both_teams() {
    let mut s = scene();
    s.rt.eval::<()>("A1.SetPerceivedTeam(c, 1)").unwrap();
    s.step();
    assert_eq!(eval::<i64>(&s.rt, "return A1.CountVisibleUnits(2, 2, false, nil)"), 1);
    assert_eq!(eval::<i64>(&s.rt, "return A1.CountVisibleUnits(2, 2, true, nil)"), 0, "shown as team 1");
    assert_eq!(eval::<i64>(&s.rt, "return A1.CountVisibleUnits(2, 1, true, nil)"), 0, "real team 2");
}

#[test]
fn the_trailing_integer_of_the_orders_changes_nothing() {
    let mut s = scene();
    s.rt.eval::<()>("A1.SetSpecialForcesFlag(a, true); A1.SetSpecialForcesFlag(b, true); A1.SetSpecialForcesFlag(c, true)").unwrap();
    s.step();
    let orders = |s: &mut Scene, n: i64| {
        s.rt.eval::<()>(&format!("A1.Goto(a, b, {n}); A1.Attack(b, c, {n}); A1.Stop(c, {n})")).unwrap();
        s.rt.take_commands().into_iter().map(|c| (c.player, c.kind)).collect::<Vec<_>>()
    };
    let (zero, one) = (orders(&mut s, 0), orders(&mut s, 1));
    assert_eq!(zero.len(), 3);
    assert_eq!(zero, one);
    assert_eq!(orders(&mut s, -7), one);
}
