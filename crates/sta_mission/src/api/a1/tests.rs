//! Per-function tests of the `A1` table. A shared scene (fake content, two
//! players) backs a table of valid calls, one per imported signature, and
//! behaviour tests for what each family queues. Not stock-mission tests.

use std::collections::BTreeSet;
use std::sync::Arc;

use sta_content::{ContentDb, MapDef, fake};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};
use sta_sim::command::{AlertState, Command, CommandKind, Edit, Order, Subsystem};
use sta_sim::present::{Arg, Presentation};
use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use sta_sim::view::{Relation, WorldView};
use sta_sim::{Sim, SimEvent, WorldSource};

use crate::api::{MissionConfig, PlayerNumbering};
use crate::runtime::MissionRuntime;

#[path = "warp_tests.rs"]
mod warp_tests;
#[path = "searches_tests.rs"]
mod searches_tests;

struct Scene {
    view: WorldView,
    db: Arc<ContentDb>,
    /// Cruisers of player 0 and 1, a player-0 station, a far player-1 frigate.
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
    let units: Vec<EntityId> = out.view.units.iter().map(|u| u.id).collect();
    assert_eq!(units.len(), 4, "scene units");
    let at = |x: f32| out.view.units.iter().find(|u| u.pos == Vec3::from_f32([x, 0.0, 0.0])).unwrap().id;
    Scene { ids: [at(0.0), at(100.0), at(300.0), at(5000.0)], view: crate::api::special_forces::flagged_view(&out.view, &db), db }
}

const PRELUDE: &str = r#"
    A1.paths.P = { {x=10,y=0,z=0}, {x=20,y=0,z=0}, {x=30,y=0,z=0} }
    A1.paths.Q = { {x=500,y=0,z=0} }
    f = A1.CreateSpecialFlag(a, 'Hero')
"#;

fn runtime(s: &Scene) -> MissionRuntime {
    let cfg = MissionConfig {
        content: Some(s.db.clone()),
        view: Some(s.view.clone()),
        labels: [(s.ids[0], "hero".to_owned())].into_iter().collect(),
        ..MissionConfig::default()
    };
    let mut rt = MissionRuntime::from_source_with("a1.lua", "", 3, cfg);
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    rt.eval::<()>(&format!(
        "a, b, s, far = {}, {}, {}, {}; {PRELUDE}",
        s.ids[0].0, s.ids[1].0, s.ids[2].0, s.ids[3].0
    ))
    .unwrap();
    rt.take_commands();
    rt
}

fn run(s: &Scene, script: &str) -> (MissionRuntime, Vec<Command>) {
    let mut rt = runtime(s);
    rt.eval::<()>(script).unwrap_or_else(|e| panic!("{script}: {e}"));
    let commands = rt.take_commands();
    (rt, commands)
}

fn fails(s: &Scene, script: &str) -> String {
    let mut rt = runtime(s);
    let err = rt.eval::<()>(script).expect_err(script).to_string();
    assert!(rt.take_commands().is_empty(), "{script} queued commands before failing");
    err
}

fn presented(commands: &[Command]) -> Vec<Presentation> {
    commands
        .iter()
        .map(|c| match &c.kind {
            CommandKind::Edit(Edit::Present(p)) => {
                assert_eq!(c.player, PlayerId::SCRIPT);
                p.clone()
            }
            other => panic!("not a presentation: {other:?}"),
        })
        .collect()
}

fn call(name: &str, args: Vec<Arg>) -> Presentation {
    Presentation::Call { name: format!("A1.{name}"), args }
}

#[derive(Clone, Copy)]
enum Expect {
    Ok,
    /// A documented error (query without data, or a missing precondition).
    Err,
    /// The A2 binding it reuses depends on content the scene may lack.
    Either,
}
use Expect::{Either, Err as Fail, Ok as Fine};

/// One valid call per imported signature (overloads separately).
const CASES: &[(&str, &str, Expect)] = &[
    // Bridge scenes and movies.
    ("PreLoadBridgeScene", "A1.PreLoadBridgeScene(1)", Fine),
    ("SetBridgeSceneRace", "A1.SetBridgeSceneRace(4)", Fine),
    ("ShowBridgeScene", "A1.ShowBridgeScene(true)", Fine),
    ("ShowBridgeOnScreen", "A1.ShowBridgeOnScreen(false)", Fine),
    ("PlayBridgeMovie", "A1.PlayBridgeMovie('intro_a.bik', 1)", Fine),
    ("PlayCinematicMovie", "A1.PlayCinematicMovie('intro_a.bik', 1)", Fine),
    ("StopMovie", "A1.StopMovie()", Fine),
    ("IsMoviePlaying", "assert(A1.IsMoviePlaying() == false)", Fine),
    // Cineractives and camera.
    ("CineractiveStart", "A1.CineractiveStart()", Fine),
    ("CineractiveEnd", "A1.CineractiveEnd()", Fine),
    ("CineractiveShot", "A1.CineractiveShot(a, b)", Fine),
    ("CineractiveShot", "A1.CineractiveShot('P', 0.5, b)", Fine),
    ("CineractiveShot", "A1.CineractiveShot('P', 1, b)", Fine),
    ("CineractiveShot", "A1.CineractiveShot('P', 0.5, 'Q', 1)", Fine),
    ("CineractiveShot", "A1.CineractiveShot('P', 1, 'Q', 1)", Fine),
    ("CineractiveShot", "A1.CineractiveShot('P', 0.5, 'Q', 0.25)", Fine),
    ("CineractiveShot", "A1.CineractiveShot('P', 1, 'Q', 0.25)", Fine),
    ("FadeIn", "A1.FadeIn(1, 0, 0)", Fine),
    ("FadeOut", "A1.FadeOut(2, 0.5, 0)", Fine),
    ("CineractiveCameraOffset", "A1.CineractiveCameraOffset('P', 0.3, true)", Fine),
    ("CineractiveCameraOffset", "A1.CineractiveCameraOffset(60, 80, 80, true)", Fine),
    ("CineractiveTargetOffset", "A1.CineractiveTargetOffset(0, 10, 0, false)", Fine),
    ("CineractiveShotTrackLeft", "A1.CineractiveShotTrackLeft('P', 0, 'Q', 0, b)", Fine),
    ("CenterCamera", "A1.CenterCamera('cam_path', 0)", Fine),
    // Titles, audio, objectives.
    ("AudioMessage", "assert(A1.AudioMessage('m.wav') == 1)", Fine),
    ("StopAudioMessage", "A1.StopAudioMessage(A1.AudioMessage('m.wav'))", Fine),
    ("IsAudioMessageDone", "assert(A1.IsAudioMessageDone(7) == true)", Fine),
    ("ObjectivesDisplay_Set_Visibility", "A1.ObjectivesDisplay_Set_Visibility(false)", Fine),
    ("ObjectivesDisplay_Set_Text_From_File", "A1.ObjectivesDisplay_Set_Text_From_File('none.txt')", Fine),
    ("ShowTitle", "assert(A1.ShowTitle(1, 2, 3, 4, 'T', true) == 1)", Fine),
    ("RemoveTitle", "A1.RemoveTitle(A1.ShowTitle(1, 2, 3, 4, 'T', true), true)", Fine),
    ("ShowSubtitle", "assert(A1.ShowSubtitle(5, 10, 300, 20, 'S', true) == 1)", Fine),
    ("RemoveSubtitle", "A1.RemoveSubtitle(A1.ShowSubtitle(5, 10, 300, 20, 'S', true), true)", Fine),
    ("RemoveSubtitle", "A1.RemoveSubtitle(0, true)", Fine),
    ("MinimapMessage", "A1.MinimapMessage(1, 2, 3.0)", Fine),
    ("MinimapMessage", "A1.MinimapMessage('m', 1, 2.0, 3)", Fine),
    // Orders and AI.
    ("Goto", "A1.Goto(a, 'P', 1)", Fine),
    ("Goto", "A1.Goto(a, b, 1)", Fine),
    ("BuildObject", "assert(A1.BuildObject('fx_cruiser', 0, 'Q', 0) >= 0x40000000)", Fine),
    ("BuildObject", "assert(A1.BuildObject('fx_cruiser', 0, 0, 1.0, 2.0, 3.0) >= 0x40000000)", Fine),
    ("SetWarpSpeed", "A1.SetWarpSpeed(a, 30)", Fine),
    ("ResetWarpSpeed", "A1.ResetWarpSpeed(a)", Fine),
    ("GetWarpSpeed", "assert(A1.GetWarpSpeed(a) >= 0)", Fine),
    ("GetImpulseSpeed", "assert(A1.GetImpulseSpeed(a) > 0)", Fine),
    ("Stop", "A1.Stop(a, 1)", Fine),
    ("AI_Team_Load_AIP", "A1.AI_Team_Load_AIP(1, 'team.aip')", Fine),
    ("Attack", "A1.Attack(a, b, 1)", Fine),
    ("Attack", "A1.Attack(a, Vector(1, 2, 3))", Fine),
    ("AI_Attack", "A1.AI_Attack(1, 0)", Fine),
    ("AI_Attack", "A1.AI_Attack(1, Vector(1, 2, 3))", Fine),
    ("AI_Attack", "A1.AI_Attack(1)", Fine),
    ("SetImpulseSpeed", "A1.SetImpulseSpeed(a, 20)", Fine),
    ("SetSpecialWeaponAttackInterval", "A1.SetSpecialWeaponAttackInterval(2, 1.0)", Fine),
    ("Build", "A1.Build(s, 'fx_cruiser')", Fine),
    ("Patrol", "A1.Patrol(a, 'P')", Fine),
    ("Special_Attack", "A1.Special_Attack(a, Vector(1, 2, 3), 'quantum')", Fine),
    ("Special_Attack", "A1.Special_Attack(a, b, 'quantum')", Fine),
    ("Special_Attack", "A1.Special_Attack(a, 'quantum')", Fine),
    ("StopAllShips", "A1.StopAllShips(1, nil, true, true)", Fine),
    ("InStopMode", "A1.InStopMode(a)", Fine),
    ("OutOfSpecialAttackMode", "A1.OutOfSpecialAttackMode(a)", Fine),
    ("Mine", "A1.Mine(a, b)", Fine),
    ("GetAttackLocation", "A1.GetAttackLocation(a, b)", Fail),
    ("InAttackMode", "assert(A1.InAttackMode(a) == false)", Fine),
    ("UnderAttack", "assert(A1.UnderAttack(a, 5.0) == false)", Fine),
    ("GetAllyShipAttacks", "assert(A1.GetAllyShipAttacks(4, 1) == 0)", Fine),
    ("GetAllyStationAttacks", "assert(A1.GetAllyStationAttacks(4, 1) == 0)", Fine),
    ("AttackMainEnemyBase", "A1.AttackMainEnemyBase(a, true)", Fine),
    ("InQueue", "assert(A1.InQueue(a) == false)", Fine),
    ("SearchAndDestroy", "A1.SearchAndDestroy(a)", Fine),
    // Resources and crew.
    ("SetDilithium", "assert(A1.SetDilithium(0, 500) == 500)", Fine),
    ("AddDilithium", "assert(A1.AddDilithium(0, 10) >= 10)", Fine),
    ("GetDilithium", "A1.SetDilithium(0, 25); assert(A1.GetDilithium(0) == 25)", Fine),
    ("GetMaxDilithium", "assert(A1.GetMaxDilithium(0) == 0)", Fine),
    // The returned count is clamped to the cap in the view (none in this world).
    ("SetOfficers", "assert(A1.SetOfficers(0, 100.0) <= 100.0)", Fine),
    ("AddOfficers", "A1.AddOfficers(0, 1.0)", Fine),
    ("SetTeamCrew", "A1.SetTeamCrew(0, 10.0)", Fine),
    ("AddCrew", "assert(A1.AddCrew(0, 5.0) <= 5.0)", Fine),
    ("GetCrew", "A1.GetCrew(a)", Either),
    ("SetCrew", "A1.SetCrew(a, 5.0)", Fine),
    ("GetDilithiumOnFreighter", "assert(A1.GetDilithiumOnFreighter(a) == -1)", Fine),
    ("StartCredits", "A1.StartCredits()", Fine),
    ("EndCredits", "A1.EndCredits()", Fine),
    // Teams, players and relations.
    ("SetRelation", "A1.SetRelation(0, 1, 0)", Fine),
    ("DisableAllAITeams", "A1.DisableAllAITeams()", Fine),
    ("EnableAllAITeams", "A1.EnableAllAITeams()", Fine),
    ("GetNearestEnemy", "assert(A1.GetNearestEnemy(a, 500) == b)", Fine),
    ("GetRealTeam", "assert(A1.GetRealTeam(a) == 0)", Fine),
    ("SetRealTeam", "A1.SetRealTeam(a, 1)", Fine),
    ("SetPerceivedTeam", "A1.SetPerceivedTeam(a, 1)", Fine),
    ("SetRace", "A1.SetRace(a, 'borg')", Fine),
    ("DisableTeam", "A1.DisableTeam(1)", Fine),
    ("EnableTeam", "A1.EnableTeam(1)", Fine),
    ("SetIsAITeam", "A1.SetIsAITeam(1, true)", Fine),
    ("IsVisibleToTeam", "A1.IsVisibleToTeam(a, 0)", Fine),
    ("GetPercievedTeamOfFlag", "assert(A1.GetPercievedTeamOfFlag(f) == 0)", Fine),
    ("GetRealTeamOfFlag", "assert(A1.GetRealTeamOfFlag(f) == 0)", Fine),
    ("IsRaceOfFlag", "assert(A1.IsRaceOfFlag(f, 'fx'))", Fine),
    ("SetWormholeTeam", "A1.SetWormholeTeam(a, 1)", Fine),
    // Objects.
    ("GetHandle", "assert(A1.GetHandle('hero') == a)", Fine),
    ("GridVisible", "A1.GridVisible(false)", Fine),
    ("SetPosition", "A1.SetPosition(a, 'P')", Fine),
    ("Load_Rules", "assert(A1.Load_Rules('r') == -1)", Fine),
    ("Load_Action_Scripts", "assert(A1.Load_Action_Scripts('s') == -1)", Fine),
    ("GroupNew", "assert(A1.GroupNew('g') == 1)", Fine),
    ("GroupDelete", "A1.GroupDelete(A1.GroupNew('g'))", Fine),
    ("Add_Team_To_Group", "A1.Add_Team_To_Group(1, A1.GroupNew('g'))", Fine),
    ("strength_team_1", "assert(A1.strength_team_1() > 0)", Fine),
    ("strength_team_2", "assert(A1.strength_team_2() == 0)", Fine),
    // #2028 B7b: calls for mods and documented no-ops (`mod_actions.rs`).
    ("Log_Message", "A1.Log_Message('m')", Fine),
    ("Trash_Rules", "A1.Trash_Rules(A1.Load_Rules('r'))", Fine),
    ("Trash_Action_Scripts", "A1.Trash_Action_Scripts(3)", Fine),
    ("LoadScriptUtils", "assert(A1.LoadScriptUtils(0) == true)", Fine),
    ("SaveScriptUtils", "assert(A1.SaveScriptUtils(0) == true)", Fine),
    ("PostLoadScriptUtils", "assert(A1.PostLoadScriptUtils() == true)", Fine),
    ("in", "assert(A1['in'](0, 1, 4) == true)", Fine),
    ("out", "assert(A1.out(0, 1, 4, 'x') == true)", Fine),
    ("add_unit_to_group", "A1.add_unit_to_group(0, 0)", Fine),
    ("remove_unit_from_group", "A1.remove_unit_from_group(0, 0)", Fine),
    ("DisableLifeSupport", "A1.DisableLifeSupport(a, true)", Fine),
    ("DisableSensors", "A1.DisableSensors(a, true)", Fine),
    ("GetRepair", "A1.GetRepair(a)", Fine),
    ("Scout", "A1.Scout(a)", Fine),
    ("HideObject", "A1.HideObject(a, true)", Fine),
    ("SetPathType", "A1.SetPathType('P', 2)", Fine),
    ("CommandAllShips", "A1.CommandAllShips(2, 1, nil, false, false)", Fine),
    ("AddBillboardEffect", "A1.AddBillboardEffect(a, 'glow')", Fine),
    ("TriggerGameEvent", "A1.TriggerGameEvent(0, a)", Fine),
    ("hot_float_value", "A1.hot_float_value()", Fail),
    ("SetSpecialForcesFlag", "A1.SetSpecialForcesFlag(a, true)", Fine),
    ("RemoveObject", "A1.RemoveObject(a)", Fine),
    ("CountUnits", "assert(A1.CountUnits(0, nil) == 2)", Fine),
    ("GetLocation", "assert(A1.GetLocation(b).x == 100)", Fine),
    ("GetLocation", "assert(A1.GetLocation('P', 2).x == 30)", Fine),
    ("GetDistance", "assert(A1.GetDistance(a, b) == 100)", Fine),
    ("GetDistance", "assert(A1.GetDistance(a, 'P', 1) == 20)", Fine),
    ("CraftCannotDie", "A1.CraftCannotDie(a, true)", Fine),
    ("CraftCannotDie", "A1.CraftCannotDie(nil, true)", Fine),
    ("SetShieldPercent", "A1.SetShieldPercent(a, 0.5)", Fine),
    ("GetShieldPercent", "A1.GetShieldPercent(a)", Fine),
    ("CountUnitsNearPoint", "assert(A1.CountUnitsNearPoint('P', 50, 0, nil, 0) == 1)", Fine),
    ("DestroyCritical", "A1.DestroyCritical(a)", Fine),
    ("IsAlive", "assert(A1.IsAlive(a))", Fine),
    ("CountUnitsNearObject", "assert(A1.CountUnitsNearObject(a, 1000, 1, nil) == 1)", Fine),
    ("GetNearestStarbase", "A1.GetNearestStarbase(a, 0)", Fine),
    // B7a (#2028): searches and counts no stock mission imports; their rules are in searches_tests.rs.
    ("GetNearestObject", "assert(A1.GetNearestObject(a) == b)", Fine),
    ("GetNearestVehicle", "assert(A1.GetNearestVehicle(s) == b)", Fine),
    ("GetNearestVehicle", "assert(A1.GetNearestVehicle('Q', 0) == b)", Fine),
    ("GetNearestShipyard", "assert(A1.GetNearestShipyard(a, 0, false) == 0)", Fine),
    ("GetNearestRepairFacility", "assert(A1.GetNearestRepairFacility(a, 0) == 0)", Fine),
    ("CountUnitsInRectangle", "assert(A1.CountUnitsInRectangle('P', -1, nil, 0, 2) == 0)", Fine),
    ("CountVisibleUnitsNearPoint", "assert(A1.CountVisibleUnitsNearPoint(0, 'P', 100, -1, false, nil, 0) >= 1)", Fine),
    ("FindGameEvent", "assert(A1.FindGameEvent('none') == 0)", Fine),
    ("Cloak", "A1.Cloak(a)", Fine),
    ("DisableWeapons", "A1.DisableWeapons(a, true)", Fine),
    ("ImmediateCloak", "A1.ImmediateCloak(a)", Fine),
    ("RecruitSpecialForces", "local ok, out = A1.RecruitSpecialForces('x', 0, 7); assert(ok == false and out == 0)", Fine),
    ("FadeRemove", "A1.FadeRemove()", Fine),
    ("RemoveAllCraft", "A1.RemoveAllCraft(true, -1)", Fine),
    ("DestroyShieldGenerator", "A1.DestroyShieldGenerator(a)", Fine),
    ("SetSpecialEnergy", "A1.SetSpecialEnergy(a, 10)", Either),
    ("GetRealShieldPercent", "A1.GetRealShieldPercent(a)", Fine),
    ("CreateSpecialFlag", "assert(A1.CreateSpecialFlag(b, 'Other') == 2)", Fine),
    ("GetLocationOfFlag", "assert(A1.GetLocationOfFlag(f) == a)", Fine),
    ("DestroyLifeSupport", "A1.DestroyLifeSupport(a)", Fine),
    ("DestroyWeapons", "A1.DestroyWeapons(a)", Fine),
    ("SetMaxShields", "A1.SetMaxShields(a, 1200)", Fine),
    ("Exists", "assert(A1.Exists(a))", Fine),
    ("CountVisibleUnits", "A1.CountVisibleUnits(0, 1, true, nil)", Fine),
    ("CountVisibleUnitsNearObject", "A1.CountVisibleUnitsNearObject(a, 1000, 1, true, nil)", Fine),
    ("GetNearestObjectNearMe", "assert(A1.GetNearestObjectNearMe(a, 1000, 1, nil, -1, false) == b)", Fine),
    ("ReplaceObject", "assert(A1.ReplaceObject(a, 'fx_frigate') >= 0x40000000)", Fine),
    ("DestroyEngines", "A1.DestroyEngines(a)", Fine),
    ("DisableShieldGenerator", "A1.DisableShieldGenerator(a, true)", Fine),
    ("RemoveAllObjects", "A1.RemoveAllObjects()", Fine),
    ("RestrictSpecialFlag", "A1.RestrictSpecialFlag(f, 1)", Fine),
    ("RestrictSpecialFlag", "A1.RestrictSpecialFlag(f, 2, 0)", Fine),
    ("GetNearestObjectNearPosition", "assert(A1.GetNearestObjectNearPosition(Vector(95, 0, 0), 20, 1, nil, -1, false, 0) == b)", Fine),
    ("GetNearestTranswarpGate", "assert(A1.GetNearestTranswarpGate(a) == 0)", Fine),
    ("AllowMultipleSpecialWeaponFire", "A1.AllowMultipleSpecialWeaponFire(2, true)", Fine),
    ("DestroySensors", "A1.DestroySensors(a)", Fine),
    ("RemoveBillboardEffect", "A1.RemoveBillboardEffect(1)", Fine),
    // Other.
    ("GetTime", "assert(A1.GetTime() >= 0)", Fine),
    ("FailMission", "A1.FailMission(1.0, 'lost')", Fine),
    ("SucceedMission", "A1.SucceedMission(1.0, 'won')", Fine),
    ("SucceedMission", "A1.SucceedMission(1.0, nil)", Fine),
    ("FailMission", "A1.FailMission(1.0, nil)", Fine),
    ("IsCompromised", "A1.IsCompromised(a, 1)", Fine),
    ("ObstacleAvoidence", "A1.ObstacleAvoidence(true)", Fine),
    ("PointAt", "A1.PointAt(a, b)", Fine),
    ("PointAt", "A1.PointAt(a, 'P')", Fine),
    ("IsValid", "assert(A1.IsValid(a) and not A1.IsValid(0))", Fine),
    ("UnpauseSimulation", "A1.UnpauseSimulation()", Fine),
    ("PauseSimulation", "A1.PauseSimulation()", Fine),
    ("Decloak", "A1.Decloak(a)", Fine),
    ("LinkWormHoles", "A1.LinkWormHoles(a, b)", Fine),
    ("SetRedAlert", "A1.SetRedAlert(a)", Fine),
    ("EnableLight", "A1.EnableLight(a, true)", Fine),
    ("SetGreenAlert", "A1.SetGreenAlert(a)", Fine),
    ("IsExploding", "assert(A1.IsExploding(a) == false and A1.IsExploding(0) == false)", Fine),
    ("Starfield_Load_Background_Geometry", "A1.Starfield_Load_Background_Geometry('bg_a.sod')", Fine),
    ("DisableEngines", "A1.DisableEngines(a, true)", Fine),
    ("TransferFlag", "A1.TransferFlag(f, b); assert(A1.GetLocationOfFlag(f) == b)", Fine),
    ("DoesNotExist", "assert(A1.DoesNotExist(0))", Fine),
    ("SetYellowAlert", "A1.SetYellowAlert(a)", Fine),
    ("IsRedAlert", "assert(A1.IsRedAlert(a) == true)", Fine),
    ("IsYellowAlert", "assert(A1.IsYellowAlert(a) == false)", Fine),
    ("IsGreenAlert", "assert(A1.IsGreenAlert(a) == false)", Fine),
    ("IsDerelict", "assert(A1.IsDerelict(a) == false and A1.IsDerelict(0) == true)", Fine),
    ("IsThereARomulanSpyOnShip", "assert(not A1.IsThereARomulanSpyOnShip(a))", Fine),
    ("GetTranswarpExitWormhole", "assert(A1.GetTranswarpExitWormhole(a) == 0)", Fine),
    ("AddTransporterEffect", "A1.AddTransporterEffect(a)", Fine),
    ("ClearRestrictions", "A1.ClearRestrictions(f)", Fine),
    ("EnableWormholeTravel", "A1.EnableWormholeTravel(1, true)", Fine),
    // B7a (#2028): state queries no stock mission imports; their rules are in unit_state_tests.rs.
    ("EnginesActive", "assert(A1.EnginesActive(a) == true)", Fine),
    ("EnginesDisabled", "assert(A1.EnginesDisabled(a) == false)", Fine),
    ("EnginesDestroyed", "assert(A1.EnginesDestroyed(a) == false)", Fine),
    ("WeaponsActive", "assert(A1.WeaponsActive(a) == true)", Fine),
    ("WeaponsDisabled", "assert(A1.WeaponsDisabled(a) == false)", Fine),
    ("WeaponsDestroyed", "assert(A1.WeaponsDestroyed(a) == false)", Fine),
    ("ShieldGeneratorActive", "assert(A1.ShieldGeneratorActive(a) == true)", Fine),
    ("ShieldGeneratorDisabled", "assert(A1.ShieldGeneratorDisabled(a) == false)", Fine),
    ("ShieldGeneratorDestroyed", "assert(A1.ShieldGeneratorDestroyed(a) == false)", Fine),
    ("LifeSupportActive", "assert(A1.LifeSupportActive(a) == true)", Fine),
    ("LifeSupportDisabled", "assert(A1.LifeSupportDisabled(a) == false)", Fine),
    ("LifeSupportDestroyed", "assert(A1.LifeSupportDestroyed(a) == false)", Fine),
    ("SensorsActive", "assert(A1.SensorsActive(a) == true)", Fine),
    ("SensorsDisabled", "assert(A1.SensorsDisabled(a) == false)", Fine),
    ("SensorsDestroyed", "assert(A1.SensorsDestroyed(a) == false)", Fine),
    ("IsUnconfirmedAlly", "assert(type(A1.IsUnconfirmedAlly(1, 2)) == 'boolean')", Fine),
    ("IsUnconfirmedNeutral", "assert(type(A1.IsUnconfirmedNeutral(1, 2)) == 'boolean')", Fine),
    ("IsUnconfirmedEnemy", "assert(type(A1.IsUnconfirmedEnemy(1, 2)) == 'boolean')", Fine),
    ("IsConfirmedAlly", "assert(type(A1.IsConfirmedAlly(1, 2)) == 'boolean')", Fine),
    ("IsConfirmedNeutral", "assert(type(A1.IsConfirmedNeutral(1, 2)) == 'boolean')", Fine),
    ("IsConfirmedEnemy", "assert(type(A1.IsConfirmedEnemy(1, 2)) == 'boolean')", Fine),
    ("GetPerceivedTeam", "assert(A1.GetPerceivedTeam(0) == 0)", Fine),
    ("IsAITeam", "assert(A1.IsAITeam(1) == false)", Fine),
    ("IsEnabled", "assert(A1.IsEnabled(1) == false)", Fine),
    ("GetTeamCrew", "assert(type(A1.GetTeamCrew(1)) == 'number')", Fine),
    ("GetMaxCrew", "assert(type(A1.GetMaxCrew(1)) == 'number')", Fine),
    ("GetOfficers", "assert(type(A1.GetOfficers(1)) == 'number')", Fine),
    ("GetMaxOfficers", "assert(type(A1.GetMaxOfficers(1)) == 'number')", Fine),
    ("IsOdf", "assert(A1.IsOdf(0, 'x') == false)", Fine),
    ("IsRace", "assert(A1.IsRace(0, 'x') == false)", Fine),
    ("GetSpecialEnergy", "assert(A1.GetSpecialEnergy(0) == -1)", Fine),
];

/// A loss in a mission that calls `ObstacleAvoidence` stays a loss: the host marks a run
/// blocked when anything is listed as unsupported (#1478).
#[test]
fn obstacle_avoidence_is_not_a_gap() {
    let s = scene();
    let rt = runtime(&s);
    rt.eval::<()>("A1.ObstacleAvoidence(false); A1.ObstacleAvoidence(true)").unwrap();
    assert!(rt.unsupported().is_empty(), "{:?}", rt.unsupported());
    assert!(rt.eval::<()>("A1.ObstacleAvoidence(0)").is_err(), "the argument is still checked");
}

#[test]
fn transwarp_queries_find_the_marked_sensor_and_its_active_exit() {
    use sta_content::{ContentDb, Profile, UnitDef};

    let mut transwarp = UnitDef::new("transwarp_sensor", "sensor");
    transwarp.is_transwarp_gate = true;
    let db = Arc::new(ContentDb::builder().profile(Profile::Sta1Classic)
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
    // Sensor 1 holds an exit too, but its class has no `isTranswarpGate`: the query answers 0.
    view.a1_specials.transwarp_exits = vec![(EntityId(1), EntityId(2)), (EntityId(3), EntityId(2))];
    let cfg = MissionConfig { content: Some(db), view: Some(view), ..MissionConfig::default() };
    let rt = MissionRuntime::from_source_with("exit.lua", "", 1, cfg);
    rt.eval::<()>("assert(A1.GetNearestTranswarpGate(1) == 3); assert(A1.GetNearestTranswarpGate(3) == 4); \
        assert(A1.GetTranswarpExitWormhole(3) == 2); assert(A1.GetTranswarpExitWormhole(2) == 0); \
        assert(A1.GetTranswarpExitWormhole(1) == 0); assert(A1.GetTranswarpExitWormhole(0) == 0)").unwrap();
}

#[test]
fn freighter_query_reads_dilithium_and_returns_the_native_absent_value() {
    let db = Arc::new(sta_content::fake::db());
    let mut sim = Sim::from_setup(&game(&db));
    let miner = sim.spawn_def(db.key("fx_miner").unwrap(), PlayerId(1), Vec3::ZERO, (Fixed::ONE, Fixed::ZERO)).unwrap();
    let other = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(1), Vec3::ZERO, (Fixed::ONE, Fixed::ZERO)).unwrap();
    let view = (*sim.view()).clone();
    for (resource, expected) in [(0, 22), (2, 0)] {
        let mut view = view.clone();
        view.mission_cargo.holds = vec![sta_sim::economy::view::CargoView {
            entity: miner, amount: Fixed::from_int(22), capacity: Fixed::from_int(70), resource: Some(resource),
            carried: Some(resource), crew: false,
        }];
        let cfg = MissionConfig { content: Some(db.clone()), view: Some(view), ..MissionConfig::default() };
        let rt = MissionRuntime::from_source_with("freighter.lua", "", 3, cfg);
        rt.eval::<()>(&format!("assert(A1.GetDilithiumOnFreighter({}) == {expected}); assert(A1.GetDilithiumOnFreighter({}) == -1)", miner.0, other.0)).unwrap();
    }
}

#[test]
fn mine_targets_a_freighter_and_keeps_the_null_target() {
    let db = Arc::new(fake::db());
    let mut sim = Sim::from_setup(&game(&db));
    let heading = (Fixed::ONE, Fixed::ZERO);
    let miner = sim.spawn_def(db.key("fx_miner").unwrap(), PlayerId(1), Vec3::ZERO, heading).unwrap();
    let moon = sim.spawn_def(db.key("fx_moon").unwrap(), sta_sim::world::NEUTRAL, Vec3::ZERO, heading).unwrap();
    let other = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(1), Vec3::ZERO, heading).unwrap();
    let out = sim.step(&[]);
    let view = crate::api::special_forces::flagged_view(&out.view, &db);
    let cfg = MissionConfig { content: Some(db), view: Some(view), ..MissionConfig::default() };
    let mut rt = MissionRuntime::from_source_with("mine.lua", "", 3, cfg);
    rt.eval::<()>(&format!("A1.Mine({}, 0); A1.Mine({}, {}); A1.Mine({}, 0); A1.Mine(0, {})",
        miner.0, miner.0, moon.0, other.0, moon.0)).unwrap();
    let commands = rt.take_commands();
    assert_eq!(commands.len(), 2, "{commands:?}");
    for (command, node) in commands.iter().zip([EntityId::NONE, moon]) {
        assert_eq!(command.player, PlayerId(1));
        assert_eq!(command.kind, CommandKind::ScriptOrder(Order::Mine { units: vec![miner], node }));
    }
}

#[test]
fn absent_camera_endpoints_reset_completion_and_absent_unit_edits_are_ignored() {
    let s = scene();
    let (_, commands) = run(&s, "A1.PointAt(a, 0); A1.PointAt(0, 'P'); \
        A1.CineractiveShot(a, 0); A1.CineractiveShot('P', 1, 0); \
        A1.SetRealTeam(0, 1); A1.SetRedAlert(0); A1.SetShieldPercent(0, 0.5)");
    let shot = call("CineractiveShot", vec![Arg::Entity(EntityId::NONE)]);
    assert_eq!(presented(&commands), vec![shot.clone(), shot]);
    assert_eq!(commands.len(), 2, "{commands:?}");
}

#[test]
fn every_imported_function_has_a_valid_call() {
    let s = scene();
    for (name, script, expect) in CASES {
        let rt = runtime(&s);
        let result = rt.eval::<()>(script);
        match (expect, &result) {
            (Fine, Ok(())) | (Fail, Err(_)) | (Either, _) => {}
            (Fine, Err(e)) => panic!("{name}: `{script}` failed: {e}"),
            (Fail, Ok(())) => panic!("{name}: `{script}` should report a missing seam"),
        }
        if let (Fail | Either, Err(e)) = (expect, &result) {
            assert!(e.to_string().contains(&format!("A1.{name}")), "{name}: error must name the A1 call: {e}");
        }
    }
}

#[test]
fn the_table_and_the_cases_name_the_same_functions() {
    let s = scene();
    let rt = runtime(&s);
    let bound: BTreeSet<String> = rt
        .eval::<Vec<String>>("local t = {}; for k, v in pairs(A1) do if type(v) == 'function' then t[#t + 1] = k end end; return t")
        .unwrap()
        .into_iter()
        // Host-side completion reports, tested below, are not DLL calls.
        .filter(|k| k != "MovieDone" && k != "AudioMessageDone" && k != "HostPending")
        .collect();
    let cased: BTreeSet<String> = CASES.iter().map(|c| c.0.to_owned()).collect();
    assert_eq!(bound, cased);
}

#[test]
fn malformed_calls_are_errors_that_queue_nothing() {
    let s = scene();
    for script in [
        "A1.StopMovie(1)",
        "A1.ShowBridgeScene(1)",
        "A1.PreLoadBridgeScene(9)",
        "A1.PreLoadBridgeScene('a')",
        "A1.PlayBridgeMovie('x')",
        "A1.PlayBridgeMovie(1, 1)",
        "A1.RemoveObject()",
        "A1.RemoveObject(a, b)",
        "A1.RemoveObject(1.5)",
        "A1.RemoveObject(-1)",
        "A1.SetImpulseSpeed(a, 0/0)",
        "A1.SetImpulseSpeed(a, -1)",
        "A1.ShowTitle(0, 0, 200, 70, 'T')",
        "A1.RemoveTitle(9, true)",
        "A1.SetRelation(0, 1, 7)",
        "A1.SetDilithium(9, 1)",
        "A1.BuildObject('nope', 0, 'Q', 0)",
        "A1.BuildObject('fx_cruiser', 0, 'Missing', 0)",
        "A1.CineractiveShot(a, -1)",
        "A1.FadeIn(1, 0)",
        "A1.SetPosition(a, 'Missing')",
    ] {
        fails(&s, script);
    }
}

#[test]
fn errors_from_reused_a2_calls_name_the_a1_table() {
    let s = scene();
    let message = fails(&s, "A1.CraftCannotDie(a, 1)");
    assert!(message.contains("A1.CraftCannotDie") && !message.contains("A2."), "{message}");
    let message = fails(&s, "A1.RemoveObject(-1)");
    assert!(message.contains("A1.RemoveObject"), "{message}");
}

#[test]
fn bridge_scene_calls_are_presentation_events_in_call_order() {
    let s = scene();
    let (mut rt, commands) = run(
        &s,
        "A1.PreLoadBridgeScene(1); A1.SetBridgeSceneRace(4); A1.ShowBridgeScene(true); A1.ShowBridgeOnScreen(true); \
         A1.PlayBridgeMovie('intro_b.bik', 2); A1.PlayCinematicMovie('other.bik', 0); playing = A1.IsMoviePlaying()",
    );
    assert_eq!(
        presented(&commands),
        vec![
            call("PreLoadBridgeScene", vec![Arg::Int(1), Arg::Text("federation".into())]),
            call("SetBridgeSceneRace", vec![Arg::Int(4), Arg::Text("borg".into())]),
            call("ShowBridgeScene", vec![Arg::Bool(true)]),
            call("ShowBridgeOnScreen", vec![Arg::Bool(true)]),
            Presentation::BridgeMovie { name: "intro_b.bik".into(), plays: 2 },
        ]
    );
    assert!(rt.eval::<bool>("return playing").unwrap());
    assert_eq!(rt.eval::<i32>("return A1.HostPending()[1].plays").unwrap(), 2);
    // The host reports completion; a stop request also ends it.
    rt.eval::<()>("A1.MovieDone()").unwrap();
    assert!(!rt.eval::<bool>("return A1.IsMoviePlaying()").unwrap());
    rt.eval::<()>("A1.PlayCinematicMovie('talk_a.bik', -1); A1.StopMovie(); A1.PlayBridgeMovie('still.bik', 0)").unwrap();
    assert!(rt.eval::<bool>("return A1.IsMoviePlaying()").unwrap());
    assert_eq!(rt.eval::<i32>("return A1.HostPending()[1].plays").unwrap(), 0);
    assert_eq!(
        presented(&rt.take_commands()),
        vec![
            call("PlayCinematicMovie", vec![Arg::Text("talk_a.bik".into()), Arg::Int(-1)]),
            Presentation::StopBridgeMovie,
            Presentation::BridgeMovie { name: "still.bik".into(), plays: 0 },
        ]
    );
    let (_, commands) = run(&s, "A1.SetBridgeSceneRace(0)");
    assert_eq!(presented(&commands), vec![call("SetBridgeSceneRace", vec![Arg::Int(0)])]);
}

#[test]
fn a_version_one_trace_keeps_its_original_bridge_commands() {
    let trace = crate::catch_up::Trace::default().with_legacy_bridge_movies(true).save().unwrap();
    assert_eq!(trace.version, 1);
    let restored = crate::catch_up::Trace::read(trace.version, &trace.data).unwrap();
    let cfg = crate::api::MissionConfig { legacy_bridge_movies: restored.legacy_bridge_movies(), ..Default::default() };
    let mut rt = MissionRuntime::from_source_with("test.lua", "", 3, cfg);
    rt.eval::<()>("A1.PlayBridgeMovie('talk.bik', -1); A1.PlayBridgeMovie('still.bik', 0); A1.StopMovie()").unwrap();
    assert_eq!(presented(&rt.take_commands()), [
        Presentation::Movie { name: "talk.bik".into(), in_panel: true, skippable: true },
        Presentation::Movie { name: "still.bik".into(), in_panel: true, skippable: true },
        Presentation::StopMovie,
    ]);
    assert_eq!(restored.save().unwrap().version, 1);
}

#[test]
fn cineractive_calls_drive_the_shared_mode_and_retain_shots() {
    let s = scene();
    let (rt, commands) = run(&s, "A1.CineractiveStart(); A1.CineractiveShot('P', 0.5, b); A1.FadeOut(2, 0, 0); A1.CineractiveEnd()");
    let events = presented(&commands);
    // The skip key always works on an A1 cineractive (static): a start is skippable.
    assert_eq!(events[0], Presentation::Cineractive { on: true, skippable: true });
    assert_eq!(
        events[1],
        call("CineractiveShot", vec![Arg::Text("P".into()), Arg::Num(Fixed::from_f64(0.5)), Arg::Entity(s.ids[1])])
    );
    assert_eq!(
        events[2],
        call("FadeOut", vec![Arg::Num(Fixed::from_int(2)), Arg::Num(Fixed::ZERO), Arg::Num(Fixed::ZERO)])
    );
    // A fade out starts from a clear screen.
    assert_eq!(events[3], Presentation::Fade { out: false, seconds: Fixed::ZERO, rgb: [0, 0, 0] });
    assert_eq!(events[4], Presentation::Fade { out: true, seconds: Fixed::from_int(2), rgb: [0, 0, 0] });
    assert_eq!(events[5], Presentation::Cineractive { on: false, skippable: true });
    assert!(rt.unsupported().is_empty());
}

/// `FadeOut(seconds, delay, _)`: a delayed fade is presented when it starts (LUA-17).
#[test]
fn a_delayed_fade_is_presented_when_it_starts() {
    use sta_sim::setup::Controller;
    let s = scene();
    let (mut rt, commands) = run(&s, "A1.FadeOut(2, 25, 0)");
    let now = presented(&commands);
    // At once: the retained call and the clear screen the fade starts from.
    assert_eq!(now.len(), 2, "{now:?}");
    assert_eq!(now[1], Presentation::Fade { out: false, seconds: Fixed::ZERO, rgb: [0, 0, 0] });
    let mut view = s.view.clone();
    let base = view.tick + 25 * 30;
    let fade = Presentation::Fade { out: true, seconds: Fixed::from_int(2), rgb: [0, 0, 0] };
    let mut at = |tick: u64, rt: &mut MissionRuntime| {
        view.tick = tick;
        let mut out = Vec::new();
        rt.think(&view, &[], &mut out);
        presented(&out)
    };
    assert!(!at(base - 1, &mut rt).contains(&fade));
    assert_eq!(at(base, &mut rt), vec![fade.clone()]);
    assert!(!at(base + 1, &mut rt).contains(&fade));
}

/// An authored opening: a voice line followed by a delayed `FadeOut`, then the cineractive ends.
/// A delayed fade is dropped with the cineractive, so it cannot black out the game after the
/// hand-over; the voice line's done flag is the host's to report.
#[test]
fn a_delayed_fade_does_not_outlive_its_cineractive() {
    use sta_sim::setup::Controller;
    let s = scene();
    let (mut rt, commands) = run(
        &s,
        "A1.CineractiveStart(); A1.FadeIn(3, 0, 0); log = A1.AudioMessage('log.wav'); A1.FadeOut(4, 40, 0); \
         function done() return A1.IsAudioMessageDone(log) end",
    );
    let first = presented(&commands);
    assert!(first.contains(&Presentation::Sound { id: 1, name: "log.wav".into(), at: None }), "{first:?}");
    assert!(!rt.eval::<bool>("return done()").unwrap(), "the line is playing until the host says it is done");
    let mut view = s.view.clone();
    let tick0 = view.tick;
    let mut at = |secs: u64, rt: &mut MissionRuntime| {
        view.tick = tick0 + secs * 30;
        let mut out = Vec::new();
        rt.think(&view, &[], &mut out);
        presented(&out)
    };
    assert!(at(20, &mut rt).is_empty() && !rt.eval::<bool>("return done()").unwrap());
    // The host reports the clip's end; the script's condition turns true and it ends the opening.
    rt.eval::<()>("A1.AudioMessageDone(1)").unwrap();
    assert!(rt.eval::<bool>("return done()").unwrap());
    rt.eval::<()>("A1.CineractiveEnd()").unwrap();
    // The fade scheduled for 40 s is gone: nothing darkens the game at 40 s or later.
    assert!(at(41, &mut rt).iter().all(|p| !matches!(p, Presentation::Fade { .. })));
    assert!(at(60, &mut rt).iter().all(|p| !matches!(p, Presentation::Fade { .. })));
}

#[test]
fn titles_keep_their_rectangle_and_ids_are_per_mission() {
    let s = scene();
    let (_, commands) = run(&s, "t = A1.ShowTitle(7, 8, 9, 10, 'Title A', true); u = A1.ShowSubtitle(5, 10, 300, 20, 'Sub A', true); A1.RemoveTitle(t, true); A1.RemoveSubtitle(u, true)");
    assert_eq!(
        presented(&commands),
        vec![
            Presentation::Title { id: 1, text: "Title A".into(), subtitle: false, seconds: None },
            call("ShowTitle", vec![Arg::Int(1), Arg::Int(7), Arg::Int(8), Arg::Int(9), Arg::Int(10), Arg::Bool(true)]),
            Presentation::Title { id: 2, text: "Sub A".into(), subtitle: true, seconds: None },
            call("ShowSubtitle", vec![Arg::Int(2), Arg::Int(5), Arg::Int(10), Arg::Int(300), Arg::Int(20), Arg::Bool(true)]),
            call("RemoveTitleFade", vec![Arg::Int(1)]),
            call("RemoveTitleFade", vec![Arg::Int(2)]),
        ]
    );
    // The plain form goes at once.
    let (_, commands) = run(&s, "t = A1.ShowTitle(7, 8, 9, 10, 'Title A', true); A1.RemoveTitle(t, false)");
    assert_eq!(presented(&commands).last(), Some(&Presentation::RemoveTitle { id: 1 }));
}

#[test]
fn audio_messages_are_done_when_stopped_or_reported() {
    let s = scene();
    let (rt, commands) = run(&s, "m = A1.AudioMessage('briefing.wav'); n = A1.AudioMessage('b2.wav'); A1.StopAudioMessage(n)");
    assert_eq!(
        presented(&commands),
        vec![
            Presentation::Sound { id: 1, name: "briefing.wav".into(), at: None },
            Presentation::Sound { id: 2, name: "b2.wav".into(), at: None },
            Presentation::StopSound { id: 2 },
        ]
    );
    assert!(!rt.eval::<bool>("return A1.IsAudioMessageDone(m)").unwrap());
    assert!(rt.eval::<bool>("return A1.IsAudioMessageDone(n)").unwrap());
    let pending = "local o = {} for i, p in ipairs(A1.HostPending()) do o[i] = p.kind .. ':' .. p.id .. ':' .. p.name end return o";
    assert_eq!(rt.eval::<Vec<String>>(pending).unwrap(), vec!["sound:1:briefing.wav".to_owned()]);
    rt.eval::<()>("A1.AudioMessageDone(m)").unwrap();
    assert!(rt.eval::<bool>("return A1.IsAudioMessageDone(m)").unwrap());
    assert!(rt.eval::<Vec<String>>(pending).unwrap().is_empty());
    rt.eval::<()>("A1.PlayBridgeMovie('m.bik', 0)").unwrap();
    assert_eq!(rt.eval::<Vec<String>>(pending).unwrap(), vec!["movie:0:m.bik".to_owned()]);
    rt.eval::<()>("A1.MovieDone()").unwrap();
    assert!(rt.eval::<Vec<String>>(pending).unwrap().is_empty());
    // a handle still at its -1 start value, or an id not playing: the engine finds no such sound
    let (_, commands) = run(&s, "A1.StopAudioMessage(-1); A1.StopAudioMessage(77)");
    assert!(commands.is_empty(), "{commands:?}");
}

#[test]
fn object_calls_reuse_the_a2_commands() {
    let s = scene();
    let [a, b, ..] = s.ids;
    let (_, commands) = run(&s, "A1.RemoveObject(b); A1.CraftCannotDie(a, true); A1.DisableEngines(a, true); A1.Cloak(a)");
    let kinds: Vec<_> = commands.iter().map(|c| c.kind.clone()).collect();
    assert_eq!(
        kinds,
        vec![
            CommandKind::Edit(Edit::Remove(b)),
            CommandKind::Edit(Edit::Immortal(a, true)),
            CommandKind::Edit(Edit::Engines(a, false)),
            CommandKind::ScriptOrder(Order::Cloak { units: vec![a], on: true }),
        ]
    );
}

#[test]
fn switches_alerts_speed_and_resources_become_edits() {
    let s = scene();
    let a = s.ids[0];
    let (_, commands) = run(
        &s,
        "A1.SetImpulseSpeed(a, 20); A1.SetRedAlert(a); A1.SetYellowAlert(a); A1.SetGreenAlert(a); \
         A1.DisableShieldGenerator(a, true); A1.SetDilithium(1, 750)",
    );
    let kinds: Vec<_> = commands.iter().map(|c| c.kind.clone()).collect();
    assert_eq!(
        kinds,
        vec![
            CommandKind::Edit(Edit::MaxSpeed(a, Some(Fixed::from_int(20)))),
            CommandKind::Edit(Edit::Alert(a, AlertState::Red)),
            CommandKind::Edit(Edit::Alert(a, AlertState::Yellow)),
            CommandKind::Edit(Edit::Alert(a, AlertState::Green)),
            CommandKind::Edit(Edit::Subsystem(a, Subsystem::Shields, false)),
            CommandKind::Edit(Edit::Cargo(PlayerId(1), 0, Fixed::from_int(750))),
        ]
    );
}

/// A craft under way is in no queue; one flying a wormhole spline is, at any speed (#1548).
#[test]
fn in_queue_means_in_a_wormhole_queue_not_under_way() {
    use sta_sim::view::{TransitPhase, TransitRow};
    let mut s = scene();
    let [a, b, ..] = s.ids;
    s.view.units.iter_mut().find(|u| u.id == a).unwrap().speed = Fixed::from_int(20);
    s.view.transit_rows = vec![TransitRow { id: b, gate: b, phase: TransitPhase::Exiting, stretch: Fixed::ONE, pitch: Fixed::ZERO }];
    run(&s, "assert(A1.InQueue(a) == false, 'under way'); assert(A1.InQueue(b) == true, 'leaving a gate')");
}

/// A craft in a repair yard's or a transfer berth's line is in a queue too (read from the
/// executable, static: every queue the engine keeps sets the same stage).
#[test]
fn in_queue_counts_a_docking_line() {
    let mut s = scene();
    let [_, b, ..] = s.ids;
    s.view.dock_queued = vec![b];
    run(&s, "assert(A1.InQueue(a) == false, 'not queued'); assert(A1.InQueue(b) == true, 'in a docking line')");
}

#[test]
fn a1_impulse_speed_on_an_absent_handle_does_nothing() {
    let s = scene();
    let (_, commands) = run(&s, "A1.SetImpulseSpeed(123456, 20)");
    assert!(commands.is_empty(), "{commands:?}");
}

#[test]
fn a1_impulse_speed_on_a_station_does_nothing() {
    let s = scene();
    let (_, commands) = run(&s, "A1.SetImpulseSpeed(s, 20)");
    assert!(commands.is_empty(), "{commands:?}");
}

#[test]
fn orders_are_sent_as_the_owner() {
    let s = scene();
    let [a, b, st, _] = s.ids;
    let (_, commands) = run(&s, "A1.Goto(a, 'P', 1); A1.Goto(a, b, 1); A1.Stop(a, 1); A1.Attack(a, b, 1); A1.Build(s, 'fx_frigate')");
    let to = |x: f32| Vec3::from_f32([x, 0.0, 0.0]);
    let orders: Vec<_> = commands
        .iter()
        .map(|c| match &c.kind {
            CommandKind::Order(o) | CommandKind::ScriptOrder(o) => (c.player, o.clone()),
            other => panic!("{other:?}"),
        })
        .collect();
    let frigate = s.db.key("fx_frigate").unwrap();
    assert_eq!(
        orders,
        vec![
            (PlayerId(0), Order::Move { units: vec![a], to: to(10.0), queue: false, mode: None }),
            (PlayerId(0), Order::Move { units: vec![a], to: to(20.0), queue: true, mode: None }),
            (PlayerId(0), Order::Move { units: vec![a], to: to(30.0), queue: true, mode: None }),
            (PlayerId(0), Order::Move { units: vec![a], to: to(100.0), queue: false, mode: None }),
            (PlayerId(0), Order::Stop { units: vec![a] }),
            (PlayerId(0), Order::Attack { units: vec![a], target: b }),
            (PlayerId(0), Order::Build { builder: st, what: frigate, at: None }),
        ]
    );
}

#[test]
fn ai_attack_on_a_handle_queues_the_tactical_order() {
    let s = scene();
    let (_, commands) = run(&s, "A1.AI_Attack(a, b)");
    assert_eq!(commands.len(), 1);
    assert_eq!(commands[0].kind, CommandKind::ScriptOrder(Order::TacticalAttack {
        units: vec![s.ids[0]], target: s.ids[1],
    }));
}

#[test]
fn pause_and_unpause_simulation_queue_the_sims_script_pause() {
    use sta_sim::command::Edit;
    let s = scene();
    let (rt, commands) = run(&s, "A1.PauseSimulation(); A1.UnpauseSimulation()");
    assert!(matches!(commands[0].kind, CommandKind::Edit(Edit::ScriptPause(true))), "{commands:?}");
    assert!(matches!(commands[1].kind, CommandKind::Edit(Edit::ScriptPause(false))), "{commands:?}");
    assert!(rt.unsupported().is_empty(), "{:?}", rt.unsupported());
}

#[test]
fn get_time_reads_the_game_clock_which_a_pause_holds() {
    let mut s = scene();
    s.view.tick = 3 * u64::from(sta_core::TICK_HZ);
    s.view.clock = u64::from(sta_core::TICK_HZ);
    let rt = runtime(&s);
    assert_eq!(rt.eval::<f64>("return A1.GetTime()").unwrap(), 1.0);
}

#[test]
fn goto_and_attack_on_a_destroyed_ship_follow_the_original() {
    use sta_sim::command::Order;
    let mut s = scene();
    let dying = s.ids[1];
    s.view.units.iter_mut().find(|u| u.id == dying).unwrap().flags = sta_sim::view::UnitFlags::DYING;
    // Gone, never there, or dying as the ordered unit; gone as the target: nothing at all.
    for dead in ["0", "99999", "b"] {
        let script = format!(
            "A1.Goto({dead}, 'P', 1); A1.Goto({dead}, a, 1); A1.Attack({dead}, a, 1); A1.Attack({dead}, A1.GetLocation(a))"
        );
        let (rt, commands) = run(&s, &script);
        assert!(commands.is_empty(), "{dead}: {commands:?}");
        assert!(rt.unsupported().is_empty(), "{dead}: {:?}", rt.unsupported());
    }
    for gone in ["0", "99999"] {
        let (rt, commands) = run(&s, &format!("A1.Goto(a, {gone}, 1); A1.Attack(a, {gone}, 1)"));
        assert!(commands.is_empty(), "{gone}: {commands:?}");
        assert!(rt.unsupported().is_empty(), "{gone}: {:?}", rt.unsupported());
    }
    // A dying target: Attack does nothing, Goto ends the unit's order (it stops).
    let (rt, commands) = run(&s, "A1.Attack(a, b, 1); A1.Goto(a, b, 1)");
    assert!(rt.unsupported().is_empty(), "{:?}", rt.unsupported());
    assert_eq!(commands.len(), 1, "{commands:?}");
    assert!(matches!(&commands[0].kind, CommandKind::ScriptOrder(Order::Stop { units }) if units == &vec![s.ids[0]]), "{commands:?}");
}

#[test]
fn stop_all_ships_stops_the_team_and_filters_by_odf() {
    let s = scene();
    let [a, _, st, _] = s.ids;
    let stopped = |commands: &[Command]| -> BTreeSet<EntityId> {
        commands
            .iter()
            .flat_map(|c| match &c.kind {
                CommandKind::ScriptOrder(Order::Stop { units }) => units.clone(),
                other => panic!("{other:?}"),
            })
            .collect()
    };
    // The first bool keeps only special-forces craft: the station carries no flag.
    let (_, commands) = run(&s, "A1.StopAllShips(0, nil, true, true)");
    assert_eq!(stopped(&commands), BTreeSet::from([a]));
    let (_, commands) = run(&s, "A1.StopAllShips(0, nil, false, false)");
    assert_eq!(stopped(&commands), BTreeSet::from([a, st]));
    let (_, commands) = run(&s, "A1.StopAllShips(0, 'fx_station.odf', false, true)");
    assert_eq!(commands.len(), 1);
    // Team -1 is every team.
    let (rt, commands) = run(&s, "A1.StopAllShips(-1, nil, true, true)");
    assert_eq!(commands.len(), 3);
    assert!(rt.unsupported().is_empty(), "{:?}", rt.unsupported());
}

#[test]
fn queries_read_the_view() {
    let s = scene();
    let (rt, _) = run(&s, "");
    let r: (i64, i64, i64, i64, i64, bool) = rt
        .eval(
            "return A1.CountUnits(1, 'fx_cruiser'), A1.CountUnits(-1, nil), A1.CountUnitsNearObject(a, 400, -1, nil), \
             A1.GetNearestObjectNearMe(a, 400, 0, 'fx_station', -1, false), A1.GetNearestStarbase(b, 0), A1.GetShieldPercent(a) >= 0",
        )
        .unwrap();
    // The centre object is counted (#1485).
    assert_eq!((r.0, r.1, r.2, r.3), (1, 4, 3, i64::from(s.ids[2].0)));
    // The fake station has no `is_starbase` flag, so the A2 station
    // classification (reused here) finds none.
    assert_eq!(r.4, 0);
    assert!(r.5);
    let distance: f64 = rt.eval("return A1.GetDistance(a, 'Q', 0)").unwrap();
    assert_eq!(distance, 500.0);
    assert_eq!(rt.eval::<i64>("return A1.GetHandle('missing')").unwrap(), 0);
}

#[test]
fn distance_uses_the_map_plane_and_clamps_a_path_point() {
    let mut s = scene();
    s.view.units.iter_mut().find(|u| u.id == s.ids[1]).unwrap().pos.y = Fixed::from_int(900);
    let rt = runtime(&s);
    let distances: (f64, f64, f64, f64) = rt.eval(
        "A1.paths.High = {{x=30,y=600,z=40}, {x=60,y=-600,z=80}}; \
         return A1.GetDistance(a, b), A1.GetDistance(a, 'High', -5), \
                A1.GetDistance(a, 'High', 50), A1.GetDistance(a, 'absent', 0)",
    ).unwrap();
    assert_eq!(distances, (100.0, 50.0, 100.0, crate::api::ABSENT_DISTANCE));
    assert_eq!(rt.absent_paths(), [("absent path 'absent' (A1.GetDistance)".into(), 1)]);
    assert!(rt.unsupported().is_empty());
}

#[test]
fn path_seam_is_a_documented_error_when_unfilled() {
    let s = scene();
    let message = fails(&s, "A1.paths = nil; A1.Goto(a, 'P', 1)");
    assert!(message.contains("A1.paths"), "{message}");
}

#[test]
fn absent_path_names_do_nothing_like_the_engines_null_lookup() {
    // LUA-18: Goto, Patrol and PointAt on a path the map does not have queue
    // nothing and are not counted; GetLocation answers a default vector.
    let s = scene();
    let (rt, commands) = run(&s, "A1.Goto(a, 'NOPE', 1); A1.Patrol(a, 'NOPE'); A1.PointAt(a, 'NOPE')");
    assert!(commands.is_empty(), "{commands:?}");
    assert!(rt.unsupported().is_empty(), "{:?}", rt.unsupported());
    // ...but each is noted, uncounted, so a typo or partial map fill stays visible
    let noted: Vec<String> = rt.absent_paths().into_iter().map(|(k, _)| k).collect();
    assert_eq!(noted, ["absent path 'NOPE' (A1.Goto)", "absent path 'NOPE' (A1.Patrol)", "absent path 'NOPE' (A1.PointAt)"]);
    let (rt, _) = run(&s, "");
    let v: (f64, f64, f64) = rt.eval("local p = A1.GetLocation('NOPE', 0); return p.x, p.y, p.z").unwrap();
    assert_eq!(v, (0.0, 0.0, 0.0));
    // a point beyond the path is the same default
    let v: f64 = rt.eval("return A1.GetLocation('P', 9).x").unwrap();
    assert_eq!(v, 0.0);
    assert!(rt.absent_paths().iter().any(|(k, _)| k == "path 'P' point 9 out of range (A1.GetLocation)"), "{:?}", rt.absent_paths());
    let v: f64 = rt.eval("return A1.GetLocation('P', 1).x").unwrap();
    assert_eq!(v, 20.0);
    assert!(rt.unsupported().is_empty(), "{:?}", rt.unsupported());
}

#[test]
fn strict_path_calls_leave_no_absent_note() {
    let s = scene();
    let rt = runtime(&s);
    assert!(rt.eval::<()>("A1.SetPosition(a, 'NOPE')").is_err());
    assert!(rt.unsupported().iter().any(|(k, _)| k.contains("NOPE")));
    assert!(rt.absent_paths().is_empty(), "{:?}", rt.absent_paths());
}

#[test]
fn paths_are_the_maps_and_match_ignoring_case() {
    let s = scene();
    let (rt, _) = run(&s, "");
    assert!(rt.eval::<bool>("return rawequal(A1.paths, A2.paths)").unwrap());
    let (_, commands) = run(&s, "A1.Goto(a, 'q', 1)");
    assert_eq!(commands.len(), 1, "{commands:?}");
    let message = fails(&s, "A1.paths.Ab = { {x=1,y=0,z=0} }; A1.paths.aB = A1.paths.Ab; A1.Goto(a, 'AB', 1)");
    assert!(message.contains("ambiguous"), "{message}");
    // an exact name wins over its case variants
    let (_, commands) = run(&s, "A1.paths.Ab = { {x=1,y=0,z=0} }; A1.paths.aB = A1.paths.Ab; A1.Goto(a, 'Ab', 1)");
    assert_eq!(commands.len(), 1, "{commands:?}");
}

#[test]
fn set_relation_sends_a_one_directional_edit_with_the_engines_codes() {
    use sta_sim::command::{CommandKind, Edit};
    let s = scene();
    let (rt, commands) = run(&s, "A1.SetRelation(1, 2, 2); A1.SetRelation(2, 1, 1); A1.SetRelation(1, 2, 0)");
    let edits: Vec<_> = commands
        .iter()
        .filter_map(|c| match &c.kind {
            CommandKind::Edit(Edit::SetRelation { from, to, relation }) => Some((from.0, to.0, *relation)),
            _ => None,
        })
        .collect();
    // Codes are the engine's: 2 Ally, 1 Neutral, 0 Enemy.
    assert_eq!(edits.len(), 3, "{commands:?}");
    assert_eq!((edits[0].2, edits[1].2, edits[2].2), (Relation::Ally, Relation::Neutral, Relation::Enemy));
    assert_eq!((edits[0].0, edits[0].1), (edits[2].0, edits[2].1));
    assert_eq!((edits[1].0, edits[1].1), (edits[0].1, edits[0].0), "the reverse call is its own edit");
    assert_eq!(rt.relation(PlayerId(edits[1].0), PlayerId(edits[1].1)), Relation::Neutral);
}

#[test]
fn enabling_a_light_ignores_handles_to_other_objects() {
    let s = scene();
    let (rt, commands) = run(&s, "A1.EnableLight(a, true); A1.EnableLight(0, false)");
    assert!(commands.is_empty());
    assert!(rt.unsupported().is_empty());
}

#[test]
fn set_position_and_point_at_queue_typed_edits_and_are_not_counted() {
    let s = scene();
    let (rt, commands) = run(&s, "A1.SetPosition(a, 'P'); A1.PointAt(a, b); A1.PointAt(a, 'Q')");
    let edits: Vec<_> = commands.iter().map(|c| (c.player, c.kind.clone())).collect();
    let edit = |e| (PlayerId::SCRIPT, CommandKind::Edit(e));
    assert_eq!(
        edits,
        vec![
            edit(Edit::Position(s.ids[0], Vec3::from_f32([10.0, 0.0, 0.0]))),
            // From where the unit now is (10, after its queued SetPosition).
            edit(Edit::Heading(s.ids[0], (Fixed::from_int(90), Fixed::ZERO))),
            edit(Edit::Heading(s.ids[0], (Fixed::from_int(490), Fixed::ZERO))),
        ]
    );
    assert!(rt.unsupported().iter().all(|(k, _)| !k.contains("SetPosition") && !k.contains("PointAt")));
    // A target at the unit's own place has no direction: counted, nothing queued.
    let (rt, commands) = run(&s, "A1.PointAt(a, a)");
    assert!(commands.is_empty());
    assert!(rt.unsupported().iter().any(|(k, _)| k.starts_with("A1.PointAt")));
    // A path the host did not fill is an error (host data missing).
    assert!(fails(&s, "A1.SetPosition(a, 'Nope')").contains("Nope"));
}

#[test]
fn shield_writes_queue_typed_edits_and_are_not_counted() {
    let s = scene();
    let (rt, commands) = run(&s, "A1.SetShieldPercent(a, 0.5); A1.SetMaxShields(a, 900)");
    let edits: Vec<_> = commands.iter().map(|c| c.kind.clone()).collect();
    assert_eq!(
        edits,
        vec![
            CommandKind::Edit(Edit::ShieldPercent(s.ids[0], Fixed::from_f64(0.5))),
            CommandKind::Edit(Edit::MaxShields(s.ids[0], Fixed::from_int(900))),
        ]
    );
    assert!(rt.unsupported().iter().all(|(k, _)| !k.contains("Shield")));
}

#[test]
fn reserved_queries_do_not_invent_a_live_process_or_spy() {
    let s = scene();
    let rt = runtime(&s);
    assert!(!rt.eval::<bool>("return A1.OutOfSpecialAttackMode(0)").unwrap());
    assert!(!rt.eval::<bool>("return A1.IsThereARomulanSpyOnShip(a)").unwrap());
}

#[test]
fn stock_starbase_lookup_ignores_a_closer_mining_station() {
    use sta_content::{Profile, UnitDef};
    let db = Arc::new(ContentDb::builder().profile(Profile::Sta1Classic)
        .unit(UnitDef::new("mine", "mining"))
        .unit(UnitDef::new("base", "starbase"))
        .build().unwrap());
    let mut sim = Sim::from_setup(&game(&db));
    let heading = (Fixed::ZERO, Fixed::ONE);
    let mine = sim.spawn_def(db.key("mine").unwrap(), PlayerId(0), Vec3::ZERO, heading).unwrap();
    let base = sim.spawn_def(db.key("base").unwrap(), PlayerId(0), Vec3::from_f32([250.0, 300.0, 0.0]), heading).unwrap();
    let cfg = MissionConfig {
        content: Some(db),
        view: Some((*sim.view()).clone()),
        ..MissionConfig::default()
    };
    let rt = MissionRuntime::from_source_with("starbase.lua", "", 7, cfg);
    let result = rt.eval::<i64>(&format!("return A1.GetNearestStarbase({}, -1)", mine.0)).unwrap();
    assert_eq!(result, i64::from(base.0));
}

#[test]
fn recruited_armada_one_sensor_station_opens_its_scripted_transwarp_tunnel() {
    use sta_sim::setup::Controller;
    use sta_content::{A2Effect, A2SpecialDef, A2Target, DefRef, FederationWeaponDef, Hardpoint, Profile, UnitDef, WeaponDef, WeaponKind};
    let mut station = UnitDef::new("gate_station", "sensor");
    station.is_transwarp_gate = true;
    station.hull = Fixed::from_int(500);
    station.hardpoints.push(Hardpoint { weapon: DefRef::new("gate"), node: "hp01".into(), arc: None });
    let mut gate = WeaponDef::new("gate", "wormholegen", WeaponKind::Beam);
    gate.range = Fixed::from_int(1000);
    gate.federation = Some(FederationWeaponDef::Gate { portal: "portal".into(), drain: sta_content::Fixed::ZERO });
    gate.a2_special = Some(A2SpecialDef {
        target: A2Target::Point, effect: A2Effect::TranswarpGate, duration: 100, flight: 0,
        max_targets: 1, hit_condition: 0, projectile: false,
    });
    let db = Arc::new(ContentDb::builder().profile(Profile::Sta1Classic)
        .unit(station).unit(UnitDef::new("portal", "wormhole_obj")).weapon(gate)
        .build().unwrap());
    let mut setup = game(&db);
    Arc::make_mut(&mut setup.map).bounds = (
        Vec3::from_f32([-500.0, -50.0, -500.0]),
        Vec3::from_f32([500.0, 50.0, 500.0]),
    );
    let mut sim = Sim::from_setup(&setup);
    let config = MissionConfig {
        content: Some(db),
        view: Some((*sim.view()).clone()),
        ..MissionConfig::default()
    };
    let mut rt = MissionRuntime::from_source_with("recruit.lua", "", 7, config);
    rt.eval::<()>("built = A1.BuildObject('gate_station', 0, 0, 0, 0, 0)").unwrap();
    let spawned = sim.step(&rt.take_commands());
    let station = spawned.view.units.first().unwrap().id;
    rt.think(&spawned.view, &spawned.events, &mut Vec::new());
    rt.eval::<()>(
        "ok, gate = A1.RecruitSpecialForces('gate_station', 0, 0)
         assert(ok and gate == built)
         A1.Special_Attack(gate, Vector(750, 0, 0), 'gate')",
    ).unwrap();
    let result = sim.step(&rt.take_commands());
    assert!(result.view.is_special_forces(station));
    assert!(result.events.iter().any(|event| matches!(event, SimEvent::Fired { shooter, .. } if *shooter == station)));
    rt.think(&result.view, &result.events, &mut Vec::new());
    assert!(rt.eval::<bool>("return A1.OutOfSpecialAttackMode(gate)").unwrap());
    let exit = rt.eval::<u32>("return A1.GetTranswarpExitWormhole(gate)").unwrap();
    assert_eq!(result.view.unit(EntityId(exit)).unwrap().pos.x, Fixed::from_int(750));
}

#[test]
fn stock_attack_location_observes_same_tick_placement_and_missing_objects() {
    use sta_content::{Profile, UnitDef};
    let mut unit = UnitDef::new("ship", "craft");
    unit.hull = Fixed::from_int(100);
    unit.radius = Fixed::from_int(20);
    let db = Arc::new(ContentDb::builder().profile(Profile::Sta1Classic).unit(unit).build().unwrap());
    let mut sim = Sim::from_setup(&game(&db));
    let ship = db.key("ship").unwrap();
    let heading = (Fixed::ZERO, Fixed::ONE);
    let a = sim.spawn_def(ship, PlayerId(0), Vec3::ZERO, heading).unwrap();
    let b = sim.spawn_def(ship, PlayerId(1), Vec3::from_f32([0.0, 0.0, 900.0]), heading).unwrap();
    let cfg = MissionConfig {
        content: Some(db),
        view: Some((*sim.view()).clone()),
        paths: vec![("raised".into(), vec![[350.0, 15.0, 7.0]])],
        ..MissionConfig::default()
    };
    let rt = MissionRuntime::from_source_with("attack-location.lua", &format!("a = {}; b = {}", a.0, b.0), 7, cfg);
    assert!(rt.eval::<bool>(
        "local absent = A1.GetAttackLocation(0, b)
         local before = A1.GetAttackLocation(a, b)
         A1.SetPosition(a, 'raised')
         local after = A1.GetAttackLocation(a, 0)
         return absent.x == 0 and absent.y == 0 and absent.z == 0
            and before.z == 20 and after.x == 370 and after.y == 15 and after.z == 7",
    ).unwrap());
}

#[test]
fn armada_one_orders_report_stop_and_attack_before_a_shot_is_fired() {
    use sta_content::{DefRef, Hardpoint, MoveStats, Profile, UnitDef, WeaponDef, WeaponKind};
    use sta_sim::setup::Controller;

    let mut craft = UnitDef::new("ship", "craft");
    craft.movement = MoveStats::from_f32(20.0, 1.5, 1.6, 1.6, 0.3);
    craft.hull = Fixed::from_int(200);
    craft.sensor = Fixed::from_int(1000);
    craft.crew = Fixed::from_int(20);
    craft.hardpoints = vec![Hardpoint { weapon: DefRef::new("gun"), node: "hp01".into(), arc: None }];
    let mut gun = WeaponDef::new("gun", "phaser", WeaponKind::Beam);
    gun.range = Fixed::from_int(30);
    gun.damage = Fixed::ONE;
    let db = Arc::new(ContentDb::builder().profile(Profile::Sta1Classic).unit(craft).weapon(gun).build().unwrap());
    let mut setup = game(&db);
    setup.players[0].control = Control::Human;
    setup.players[1].control = Control::Remote;
    let mut sim = Sim::from_setup(&setup);
    let key = db.key("ship").unwrap();
    let heading = (Fixed::ZERO, Fixed::ONE);
    let a = sim.spawn_def(key, PlayerId(0), Vec3::ZERO, heading).unwrap();
    let b = sim.spawn_def(key, PlayerId(1), Vec3::from_f32([0.0, 0.0, 800.0]), heading).unwrap();
    sim.step(&[]);
    let cfg = MissionConfig { content: Some(db.clone()), view: Some((*sim.view()).clone()), ..MissionConfig::default() };
    let mut rt = MissionRuntime::from_source_with("order-mode.lua", &format!("a = {}; b = {}", a.0, b.0), 7, cfg);
    assert!(rt.eval::<bool>("return A1.InStopMode(a) and not A1.InAttackMode(a) and not A1.InStopMode(0)").unwrap());
    let mut pending = Vec::new();
    rt.eval::<()>("A1.SetSpecialForcesFlag(a, true); A1.Attack(a, b, 1)").unwrap();
    let issued = rt.take_commands();
    assert!(issued.iter().any(|command| matches!(&command.kind,
        CommandKind::ScriptOrder(Order::Attack { units, target }) if units == &[a] && *target == b)), "{issued:?}");
    let attack = sim.step(&issued);
    assert!(!attack.events.iter().any(|event| matches!(event, SimEvent::Fired { .. })));
    assert!(attack.view.attrs.a1_order_modes.contains(&(a, sta_sim::orders::A1OrderMode::Attack)), "modes {:?} events {:?}", attack.view.attrs.a1_order_modes, attack.events);
    rt.think(&attack.view, &attack.events, &mut pending);
    assert!(rt.eval::<bool>("return A1.InAttackMode(a) and not A1.InStopMode(a)").unwrap(), "{:?}", attack.events);
    rt.eval::<()>("A1.Stop(a, 1)").unwrap();
    let stop = sim.step(&rt.take_commands());
    rt.think(&stop.view, &stop.events, &mut pending);
    assert!(rt.eval::<bool>("return A1.InStopMode(a) and not A1.InAttackMode(a)").unwrap());
}

#[test]
fn mission_end_comes_once_the_game_clock_is_past_the_time_given() {
    use crate::runtime::MissionEndState::{Ended, Pending};
    use sta_sim::setup::Controller;
    let s = scene();
    let view = |tick: u64, clock: u64| WorldView { tick, clock, ..s.view.clone() };
    let (mut rt, commands) = run(&s, "A1.SucceedMission(3.0, 'victory')");
    assert_eq!(
        presented(&commands),
        vec![call("SucceedMission", vec![Arg::Num(Fixed::from_int(3)), Arg::Text("victory".into())])]
    );
    assert!(!rt.finished(), "the script keeps running until the end is due");
    assert_eq!(rt.mission_end(s.view.tick + 1), Pending, "3 s is a time still ahead: no end yet");
    // Four seconds of ticks, but the world stood paused for two of them: the clock reads two.
    rt.think(&view(120, 60), &[], &mut Vec::new());
    assert_eq!(rt.mission_end(120), Pending, "the clock, not the tick, decides");
    rt.think(&view(151, 91), &[], &mut Vec::new());
    assert_eq!(rt.mission_end(151), Ended { won: true });
    // A time already past (the stock scripts pass the current time) ends on the next tick.
    let (rt, _) = run(&s, "A1.FailMission(0, 'lost')");
    assert_eq!(rt.mission_end(s.view.tick + 1), Ended { won: false });
}

#[test]
fn special_flags_follow_their_unit() {
    let s = scene();
    let (rt, _) = run(&s, "g = A1.CreateSpecialFlag(b, 'Hero2'); A1.RestrictSpecialFlag(g, 1); A1.SetPerceivedTeam(b, 0)");
    assert_eq!(rt.eval::<i64>("return A1.GetLocationOfFlag(g)").unwrap(), i64::from(s.ids[1].0));
    assert_eq!(rt.eval::<i64>("return A1.GetRealTeamOfFlag(g)").unwrap(), 1);
    rt.eval::<()>("A1.ClearRestrictions(g)").unwrap();
    rt.eval::<()>(
        "A1.ClearRestrictions(99); A1.RestrictSpecialFlag(99, 1); A1.TransferFlag(99, a);
         assert(A1.GetLocationOfFlag(99) == 0 and not A1.IsExploding(A1.GetLocationOfFlag(99)));
         assert(A1.GetRealTeamOfFlag(99) == -1 and A1.GetPercievedTeamOfFlag(99) == -1);
         assert(A1.IsRaceOfFlag(g, 'fx') and not A1.IsRaceOfFlag(99, 'fx'));
         assert(A1.CreateSpecialFlag(0, 'Missing') == 0);
         A1.TransferFlag(g, 0); assert(A1.GetLocationOfFlag(g) == b);
         A1.TransferFlag(g, a); assert(A1.GetLocationOfFlag(g) == a and A1.GetRealTeamOfFlag(g) == 0)",
    ).unwrap();
}

#[test]
fn special_flag_queries_follow_the_player_transport_after_scripted_odf_restrictions() {
    use sta_content::{Profile, UnitDef};
    use sta_sim::setup::Controller;

    let ship = |name| UnitDef { hull: Fixed::from_int(100), ..UnitDef::new(name, "craft") };
    let db = Arc::new(ContentDb::builder().profile(Profile::Sta1Classic)
        .unit(ship("carrier")).unit(ship("passenger")).build().unwrap());
    let mut sim = Sim::from_setup(&game(&db));
    let spawn = |sim: &mut Sim, name, x| sim.spawn_def(db.key(name).unwrap(), PlayerId(0),
        Vec3::from_f32([x, 0.0, 0.0]), (Fixed::ZERO, Fixed::ONE)).unwrap();
    let source = spawn(&mut sim, "carrier", 0.0);
    let destination = spawn(&mut sim, "passenger", 100.0);
    let cfg = MissionConfig { content: Some(db.clone()), view: Some((*sim.view()).clone()), ..MissionConfig::default() };
    let script = format!("f = A1.CreateSpecialFlag({}, 'Envoy'); A1.RestrictSpecialFlag(f, 16, 'passenger.odf')", source.0);
    let mut rt = MissionRuntime::from_source_with("flags.lua", &script, 3, cfg);
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    let mut commands = rt.take_commands();
    assert_eq!(commands.len(), 2);
    let out = sim.step(&commands);
    commands.clear();
    rt.think(&out.view, &out.events, &mut commands);
    assert_eq!(rt.eval::<u32>("return A1.GetLocationOfFlag(f)").unwrap(), source.0);
    let order = Command { player: PlayerId(0), seq: 0, kind: CommandKind::ScriptOrder(Order::TransportHero { source, destination }) };
    let out = sim.step(&[order]);
    rt.think(&out.view, &out.events, &mut commands);
    assert_eq!(rt.eval::<u32>("return A1.GetLocationOfFlag(f)").unwrap(), destination.0);
}

#[test]
fn a_flag_restriction_and_carrier_query_keep_the_handle_of_a_new_ship() {
    use sta_content::{Profile, UnitDef};
    use sta_sim::setup::Controller;

    let ship = |name| UnitDef { hull: Fixed::from_int(100), ..UnitDef::new(name, "craft") };
    let db = Arc::new(ContentDb::builder().profile(Profile::Sta1Classic)
        .unit(ship("carrier")).unit(ship("passenger")).build().unwrap());
    let mut sim = Sim::from_setup(&game(&db));
    let spawn = |sim: &mut Sim, name, x| sim.spawn_def(db.key(name).unwrap(), PlayerId(0),
        Vec3::from_f32([x, 0.0, 0.0]), (Fixed::ZERO, Fixed::ONE)).unwrap();
    let source = spawn(&mut sim, "carrier", 0.0);
    let decoy = spawn(&mut sim, "passenger", 200.0);
    let cfg = MissionConfig { content: Some(db.clone()), view: Some((*sim.view()).clone()), ..MissionConfig::default() };
    let script = format!("f = A1.CreateSpecialFlag({}, 'Envoy'); h = A1.BuildObject('passenger', 0, 0, 100, 0, 0); \
                         A1.RestrictSpecialFlag(f, 32, h)", source.0);
    let mut rt = MissionRuntime::from_source_with("flag-in-new-ship.lua", &script, 3, cfg);
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    let out = sim.step(&rt.take_commands());
    let receiver = out.events.iter().find_map(|event| match event {
        SimEvent::ScriptSpawned { id, .. } => Some(*id),
        _ => None,
    }).unwrap();
    let mut commands = Vec::new();
    rt.think(&out.view, &out.events, &mut commands);
    assert!(matches!(commands.as_slice(), [Command { kind: CommandKind::Edit(Edit::A1HeroFlag(
        sta_sim::a1_hero_flags::Edit::Restrict { recipient: Some(sta_sim::a1_hero_flags::Recipient::Handle(id)), .. })), .. }]
        if *id == receiver));
    sim.step(&commands);
    commands.clear();

    for (seq, destination) in [decoy, receiver].into_iter().enumerate() {
        let out = sim.step(&[Command { player: PlayerId(0), seq: seq as u32,
            kind: CommandKind::ScriptOrder(Order::TransportHero { source, destination }) }]);
        rt.think(&out.view, &out.events, &mut commands);
        let carrier = if destination == decoy { source } else { receiver };
        assert_eq!(out.view.a1_hero_flags.flag(1).unwrap().carrier, Some(carrier));
    }
    assert!(rt.eval::<bool>("return A1.GetLocationOfFlag(f) == h").unwrap());
}

/// BuildObject returns a pending handle that every A1 call resolves once the
/// host has delivered the spawn receipt.
#[test]
fn build_object_handles_resolve_after_the_receipt() {
    let s = scene();
    let mut sim = Sim::from_setup(&game(&s.db));
    let cfg = MissionConfig { content: Some(s.db.clone()), view: Some((*sim.view()).clone()), ..MissionConfig::default() };
    let mut rt = MissionRuntime::from_source_with("build.lua", "A1.paths.Q = { {x=40,y=0,z=0} }; h = A1.BuildObject('fx_cruiser', 1, 'Q', 0)", 3, cfg);
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    let token: u32 = rt.eval("return h").unwrap();
    assert!(token >= super::TOKEN_BASE);
    // Before the receipt the object does not exist: queries cannot use it, a void order
    // is held (LUA-17: the original's handle is usable at once).
    assert!(!rt.eval::<bool>("return A1.Exists(h)").unwrap());
    assert!(rt.eval::<()>("A1.GetLocation(h)").is_err());
    // A script flags what it orders (LUA-28): the flag is held with the order.
    rt.eval::<()>("A1.SetSpecialForcesFlag(h, true); A1.SetPerceivedTeam(h, 0); A1.SetRedAlert(h); A1.SetGreenAlert(h); A1.SetYellowAlert(h); A1.Stop(h, 1)").expect("held");
    // IsValid is a non-zero test of the handle, also for a spawn that is still pending.
    assert!(rt.eval::<bool>("return A1.IsValid(h)").unwrap());
    let first = rt.take_commands();
    assert!(matches!(&first[0].kind, CommandKind::Edit(Edit::SpawnRequest { player, .. }) if *player == PlayerId(1)));
    let out = sim.step(&first);
    let id = out
        .events
        .iter()
        .find_map(|e| match e {
            SimEvent::ScriptSpawned { id, .. } => Some(*id),
            _ => None,
        })
        .expect("receipt");
    let mut later = Vec::new();
    use sta_sim::setup::Controller;
    rt.think(&out.view, &out.events, &mut later);
    assert!(rt.eval::<bool>("return A1.IsAlive(h) and A1.Exists(h)").unwrap());
    assert!(rt.take_commands().is_empty());
    let held = later;
    assert_eq!(held.iter().filter(|c| c.kind == CommandKind::Edit(Edit::PerceivedTeam(id, PlayerId(0)))).count(), 1);
    assert_eq!(held.iter().filter(|c| c.kind == CommandKind::ScriptOrder(Order::Stop { units: vec![id] })).count(), 1, "{held:?}");
    for state in [AlertState::Red, AlertState::Green, AlertState::Yellow] {
        assert_eq!(held.iter().filter(|c| c.kind == CommandKind::Edit(Edit::Alert(id, state))).count(), 1, "{state:?}: {held:?}");
    }
    assert_eq!(rt.eval::<f64>("return A1.GetLocation(h).x").unwrap(), 40.0);
    // The sim has not seen the flag edit yet: flag again in the same tick, as a script would.
    rt.eval::<()>("A1.SetSpecialForcesFlag(h, true); A1.Stop(h, 1)").unwrap();
    let commands = rt.take_commands();
    assert_eq!(commands[1].kind, CommandKind::ScriptOrder(Order::Stop { units: vec![id] }));
    assert_eq!(commands[1].player, PlayerId(1));
}

/// An order for a unit of an eliminated seat goes in as the script's own (the sim rejects every
/// command of an eliminated seat); a seat still in the game keeps ordering as its owner.
#[test]
fn orders_for_an_eliminated_seat_are_sent_as_the_scripts() {
    let mut s = scene();
    let [a, b, ..] = s.ids;
    let (_, commands) = run(&s, "A1.SetSpecialForcesFlag(b, true); A1.Stop(b, 1); A1.Stop(a, 1)");
    let stop = |id: EntityId| Command { player: PlayerId(0), seq: 0, kind: CommandKind::ScriptOrder(Order::Stop { units: vec![id] }) };
    let player_of = |commands: &[Command], id: EntityId| commands.iter().find(|c| c.kind.order() == stop(id).kind.order()).map(|c| c.player);
    assert_eq!(player_of(&commands, b), Some(PlayerId(1)));
    for p in &mut s.view.players {
        p.eliminated = p.id == PlayerId(1);
    }
    let (_, commands) = run(&s, "A1.SetSpecialForcesFlag(b, true); A1.Stop(b, 1); A1.Stop(a, 1)");
    assert_eq!(player_of(&commands, b), Some(PlayerId::SCRIPT));
    assert_eq!(player_of(&commands, a), Some(PlayerId(0)));
}

/// `IsValid` tests the handle value only (Armada.exe): a handle of a unit that is gone stays
/// valid, 0 is not.
#[test]
fn is_valid_does_not_look_the_object_up() {
    let s = scene();
    let (rt, _) = run(&s, "gone = 4242");
    assert!(rt.eval::<bool>("return A1.IsValid(gone) and A1.IsValid(a) and not A1.IsValid(0)").unwrap());
    assert!(rt.eval::<bool>("return A1.IsCompromised(gone, 1)").unwrap());
    // Not a handle value: an error that names what is accepted.
    assert!(rt.eval::<bool>("return A1.IsValid(0/0)").is_err());
    assert!(rt.eval::<bool>("return A1.IsValid('x')").is_err());
    assert!(!rt.eval::<bool>("return A1.IsValid(0.0)").unwrap());
}

/// `IsValid` for the four states of a spawned handle: pending and live and dead answer true, a
/// failed spawn answers false (STA64 rule; the original's answer is not read).
#[test]
fn is_valid_by_spawn_state() {
    use sta_sim::setup::Controller;
    let s = scene();
    let mut sim = Sim::from_setup(&game(&s.db));
    let cfg = MissionConfig { content: Some(s.db.clone()), view: Some((*sim.view()).clone()), ..MissionConfig::default() };
    let src = "A1.paths.Q = { {x=40,y=0,z=0} }; ok = A1.BuildObject('fx_cruiser', 1, 'Q', 0); bad = A1.BuildObject('fx_cruiser', 1, 'Q', 0)";
    let mut rt = MissionRuntime::from_source_with("valid.lua", src, 3, cfg);
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    // Pending.
    assert!(rt.eval::<bool>("return A1.IsValid(ok) and A1.IsValid(bad)").unwrap());
    let cmds = rt.take_commands();
    // Deliver only the first request: the second gets no receipt and fails.
    let first: Vec<_> = cmds.iter().take(1).cloned().collect();
    let out = sim.step(&first);
    let mut later = Vec::new();
    rt.think(&out.view, &out.events, &mut later);
    let out = sim.step(&[]);
    rt.think(&out.view, &out.events, &mut later);
    // Live.
    assert!(rt.eval::<bool>("return A1.Exists(ok) and A1.IsValid(ok)").unwrap());
    // Failed.
    assert!(!rt.eval::<bool>("return A1.IsValid(bad)").unwrap());
    assert!(!rt.eval::<bool>("return A1.IsValid(bad)").unwrap(), "stays failed on a second ask");
    // Dead: a handle that names nothing live.
    assert!(rt.eval::<bool>("return A1.IsValid(4242)").unwrap());
}

/// A victory cutscene builds its story objects for team 0 whatever their class (#1556): they
/// must reach the sim and the view as neutral units, not fail the step.
#[test]
fn build_object_puts_a_craft_or_station_on_team_0() {
    use sta_sim::setup::Controller;
    let s = scene();
    let mut sim = Sim::from_setup(&game(&s.db));
    let cfg = MissionConfig {
        content: Some(s.db.clone()),
        view: Some((*sim.view()).clone()),
        player_numbering: PlayerNumbering::ArmadaTeams,
        ..MissionConfig::default()
    };
    let src = "A1.paths.Q = { {x=40,y=0,z=0} }; yard = A1.BuildObject('fx_yard', 0, 'Q', 0); ship = A1.BuildObject('fx_cruiser', 0, 'Q', 0)";
    let mut rt = MissionRuntime::from_source_with("neutral.lua", src, 3, cfg);
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    let out = sim.step(&rt.take_commands());
    let mut later = Vec::new();
    rt.think(&out.view, &out.events, &mut later);
    assert!(rt.eval::<bool>("return A1.Exists(yard) and A1.Exists(ship)").unwrap());
    for odf in ["fx_yard", "fx_cruiser"] {
        let key = s.db.key(odf).unwrap();
        assert!(out.view.units.iter().any(|u| u.def == key && u.owner == sta_sim::world::NEUTRAL), "{odf}");
    }
}

#[test]
fn dilithium_writes_in_one_tick_build_on_each_other() {
    let s = scene();
    let (rt, commands) = run(&s, "x = A1.SetDilithium(1, 100); y = A1.AddDilithium(1, 50); z = A1.AddDilithium(1, 25)");
    let amounts: Vec<Fixed> = commands
        .iter()
        .map(|c| match &c.kind {
            CommandKind::Edit(Edit::Cargo(PlayerId(1), 0, v)) => *v,
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(amounts, vec![Fixed::from_int(100), Fixed::from_int(150), Fixed::from_int(175)]);
    assert_eq!(rt.eval::<(i64, i64, i64)>("return x, y, z").unwrap(), (100, 150, 175));
}

#[test]
fn remove_all_craft_filters_by_team() {
    use sta_content::{Profile, UnitDef};
    let mut base = UnitDef::new("base", "starbase");
    base.is_starbase = true;
    let db = Arc::new(ContentDb::builder().profile(Profile::Sta1Classic).unit(base)
        .unit(UnitDef::new("ship", "craft")).unit(UnitDef::new("yard", "shipyard"))
        .unit(UnitDef::new("dlight", "background_obj")).build().unwrap());
    let mut sim = Sim::from_setup(&game(&db));
    let spawns: Vec<_> = [("ship", 0), ("base", 1), ("yard", 1), ("dlight", 0)].into_iter()
        .enumerate().map(|(i, (odf, owner))| Command {
            player: PlayerId::SCRIPT,
            seq: i as u32,
            kind: CommandKind::Edit(Edit::Spawn {
                odf: db.key(odf).unwrap(), player: PlayerId(owner),
                pos: Vec3::from_f32([i as f32 * 100.0, 0.0, 0.0]), heading: (Fixed::ZERO, Fixed::ONE),
            }),
        }).collect();
    sim.step(&spawns);
    let kept = |sim: &Sim| sim.view().units.iter().map(|u| db.name(u.def).unwrap()).collect::<Vec<_>>();
    assert_eq!(kept(&sim), ["ship", "base", "yard", "dlight"]);
    let cfg = MissionConfig {
        content: Some(db.clone()),
        view: Some((*sim.view()).clone()),
        ..MissionConfig::default()
    };
    let src = "A1.paths.P = {{x=800,y=0,z=0}}; A1.BuildObject('ship', 1, 'P', 0); A1.RemoveAllCraft(false, 1)";
    let mut rt = MissionRuntime::from_source_with("cleanup.lua", src, 3, cfg);
    let out = sim.step(&rt.take_commands());
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    assert_eq!(kept(&sim), ["ship", "base", "dlight"]);
    assert!(out.events.iter().any(|event| matches!(event, SimEvent::Destroyed { id, cause: sta_sim::Removal::Removed, .. } if id.0 == 5)));

    rt.eval::<()>("A1.RemoveAllCraft(true, 1)").unwrap();
    sim.step(&rt.take_commands());
    assert_eq!(kept(&sim), ["ship", "dlight"]);

    rt.eval::<()>("A1.RemoveAllObjects()").unwrap();
    sim.step(&rt.take_commands());
    assert_eq!(kept(&sim), ["dlight"]);
}

#[test]
fn failed_spawn_handles_are_no_object_for_queries_and_errors_elsewhere() {
    let s = scene();
    // A sim without content rejects the spawn request.
    let mut sim = Sim::new(3);
    let cfg = MissionConfig { content: Some(s.db.clone()), view: Some((*sim.view()).clone()), ..MissionConfig::default() };
    let mut rt = MissionRuntime::from_source_with("fail.lua", "A1.paths.Q = { {x=1,y=0,z=0} }; h = A1.BuildObject('fx_cruiser', 0, 'Q', 0)", 3, cfg);
    let first = rt.take_commands();
    let out = sim.step(&first);
    let mut later = Vec::new();
    use sta_sim::setup::Controller;
    rt.think(&out.view, &out.events, &mut later);
    assert!(!rt.eval::<bool>("return A1.Exists(h) or A1.IsAlive(h)").unwrap());
    assert!(rt.eval::<bool>("return A1.DoesNotExist(h)").unwrap());
    let err = rt.eval::<()>("A1.RemoveObject(h)").expect_err("failed spawn").to_string();
    assert!(err.contains("A1.RemoveObject"), "{err}");
}

#[test]
fn immediate_cloak_on_no_object_does_nothing() {
    // The engine looks the handle up and does nothing when it names no craft (read from the
    // executable, static).
    let s = scene();
    let (_, commands) = run(&s, "A1.ImmediateCloak(999999)");
    assert!(commands.is_empty(), "{commands:?}");
}

#[test]
fn cloak_and_decloak_on_no_object_do_nothing() {
    // The engine's three cloak wrappers share the look-up and return (read from the executable,
    // static).
    let s = scene();
    let (_, commands) = run(&s, "A1.Cloak(999999); A1.Decloak(999999)");
    assert!(commands.is_empty(), "{commands:?}");
}

/// LUA-17: a held call keeps its place: later orders and the end of a cineractive wait
/// behind it, and all are replayed in call order after the receipt.
#[test]
fn held_calls_keep_the_script_order() {
    use sta_sim::setup::Controller;
    let s = scene();
    let mut sim = Sim::from_setup(&game(&s.db));
    let cfg = MissionConfig { content: Some(s.db.clone()), view: Some((*sim.view()).clone()), ..MissionConfig::default() };
    let src = format!(
        "A1.paths.Q = {{ {{x=40,y=0,z=0}} }}; A1.paths.R = {{ {{x=90,y=0,z=0}} }}; \
         A1.CineractiveStart(); h = A1.BuildObject('fx_cruiser', 1, 'Q', 0); A1.SetSpecialForcesFlag(h, true); \
         A1.Attack({a}, h, 1); A1.Goto({a}, 'R', 1); A1.CineractiveEnd()",
        a = s.ids[0].0
    );
    let mut rt = MissionRuntime::from_source_with("order.lua", &src, 3, cfg);
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    let first = rt.take_commands();
    assert!(!first.iter().any(|c| c.kind.order().is_some()), "nothing ordered before the receipt: {first:?}");
    assert!(!presented_any(&first).contains(&Presentation::Cineractive { on: false, skippable: true }), "the end waits too");
    let out = sim.step(&first);
    let mut resumed = Vec::new();
    rt.think(&out.view, &out.events, &mut resumed);
    let kinds: Vec<CommandKind> = resumed.into_iter().map(|c| c.kind).collect();
    let attack = kinds.iter().position(|k| matches!(k, CommandKind::ScriptOrder(Order::Attack { .. }))).expect("attack");
    let goto = kinds.iter().position(|k| matches!(k, CommandKind::ScriptOrder(Order::Move { .. }))).expect("goto");
    let end = kinds.iter().position(|k| matches!(k, CommandKind::Edit(Edit::Present(Presentation::Cineractive { on: false, .. })))).expect("end");
    assert!(attack < goto && goto < end, "{kinds:?}");
}

fn presented_any(commands: &[Command]) -> Vec<Presentation> {
    commands
        .iter()
        .filter_map(|c| match &c.kind {
            CommandKind::Edit(Edit::Present(p)) => Some(p.clone()),
            _ => None,
        })
        .collect()
}

/// LUA-21: a handle that names nothing live (0, never existed, dying) gets the
/// executable's constant, Armada I; a live handle is unchanged; a call with no
/// established answer still raises "not alive" (the converted prelude answers it
/// 0 as before). A pending `BuildObject` handle keeps raising (not changed).
#[test]
fn dead_handles_get_the_graded_answers_and_live_ones_are_unchanged() {
    use crate::api::{ABSENT_AMOUNT, ABSENT_DISTANCE, ABSENT_SHIELD_PERCENT};
    let mut s = scene();
    let dying = s.ids[1];
    s.view.units.iter_mut().find(|u| u.id == dying).unwrap().flags = sta_sim::view::UnitFlags::DYING;
    let rt = runtime(&s);
    for dead in ["0", "99999", "b"] {
        let d: (f64, f64, f64, f64) = rt
            .eval(&format!(
                "return A1.GetDistance(a, {dead}), A1.GetDistance({dead}, a), A1.GetDistance({dead}, 'P', 1), A1.GetDistance({dead}, {dead})"
            ))
            .unwrap();
        assert_eq!(d, (ABSENT_DISTANCE, ABSENT_DISTANCE, ABSENT_DISTANCE, ABSENT_DISTANCE), "{dead}");
        assert_eq!(ABSENT_DISTANCE as f32, f32::from_bits(0x7149_f2ca));
        let v: (f64, f64) = rt.eval(&format!("return A1.GetRealShieldPercent({dead}), A1.GetCrew({dead})")).unwrap();
        assert_eq!(v, (ABSENT_SHIELD_PERCENT, ABSENT_AMOUNT), "{dead}");
        assert_eq!((ABSENT_SHIELD_PERCENT, ABSENT_AMOUNT), (-33.0, -1.0));
        let p: (f64, f64, f64) = rt.eval(&format!("local p = A1.GetLocation({dead}); return p.x, p.y, p.z")).unwrap();
        assert_eq!(p, (0.0, 0.0, 0.0), "{dead}");
        // A rule "closer than N" no longer holds on a dead handle.
        assert!(!rt.eval::<bool>(&format!("return A1.GetDistance(a, {dead}) < 1000")).unwrap());
    }
    // Live handles answer as before.
    assert_eq!(rt.eval::<f64>("return A1.GetDistance(a, s)").unwrap(), 300.0);
    assert_eq!(rt.eval::<f64>("return A1.GetDistance(a, 'P', 1)").unwrap(), 20.0);
    assert_eq!(rt.eval::<f64>("return A1.GetLocation(s).x").unwrap(), 300.0);
    assert!(rt.eval::<f64>("return A1.GetRealShieldPercent(a)").unwrap() >= 0.0);
    // No established answer: still raises (the prelude's swallow answers 0).
    for call in ["A1.GetShieldPercent(99999)", "A1.GetShieldPercent(b)"] {
        assert!(rt.eval::<()>(call).is_err(), "{call}");
    }
    // A malformed handle is not a dead one.
    assert!(rt.eval::<f64>("return A1.GetDistance(-1, a)").is_err());

    // A pending `BuildObject` token is no dead handle (the original's handle is usable at once): it raises.
    rt.eval::<()>("t = A1.BuildObject('fx_cruiser', 0, 'Q', 0)").unwrap();
    for call in ["GetDistance(a, t)", "GetDistance(t, a)", "GetDistance(0, t)", "GetDistance(99999, t)", "GetRealShieldPercent(t)", "GetCrew(t)", "GetLocation(t)"] {
        assert!(rt.eval::<()>(&format!("local _ = A1.{call}")).is_err(), "{call}");
    }
}

/// #1478: a camera call queued behind a held order, on a handle that names nothing, does
/// nothing when replayed; it is not an unsupported use that would block a later loss.
#[test]
fn a_held_call_on_no_object_is_not_a_gap() {
    let s = scene();
    let mut sim = Sim::from_setup(&game(&s.db));
    let cfg = MissionConfig { content: Some(s.db.clone()), view: Some((*sim.view()).clone()), ..MissionConfig::default() };
    let mut rt = MissionRuntime::from_source_with("held.lua", "A1.paths.Q = { {x=40,y=0,z=0} }; h = A1.BuildObject('fx_cruiser', 1, 'Q', 0)", 3, cfg);
    rt.eval::<()>("A1.Stop(h, 1); A1.CineractiveShot(0, 0)").expect("both held");
    let out = sim.step(&rt.take_commands());
    use sta_sim::setup::Controller;
    rt.think(&out.view, &out.events, &mut Vec::new());
    rt.eval::<()>("A1.GetTime()").unwrap();
    assert!(rt.unsupported().is_empty(), "{:?}", rt.unsupported());
}

/// #1480: the wormhole calls send `Edit::Wormhole`, are not gaps, and take a team (not a
/// handle) as `EnableWormholeTravel`'s first argument; -1 is any team for `SetWormholeTeam`.
#[test]
fn wormhole_calls_queue_wormhole_edits() {
    use sta_sim::command::WormholeEdit;
    let s = scene();
    let (rt, commands) = run(&s, "A1.LinkWormHoles(a, b); A1.SetWormholeTeam(a, -1); A1.SetWormholeTeam(a, 1); A1.EnableWormholeTravel(1, false)");
    let edits: Vec<WormholeEdit> = commands
        .iter()
        .map(|c| match c.kind {
            CommandKind::Edit(Edit::Wormhole(w)) if c.player == PlayerId::SCRIPT => w,
            ref other => panic!("not a wormhole edit: {other:?}"),
        })
        .collect();
    let team = match edits[2] {
        WormholeEdit::Team(_, Some(team)) => team,
        other => panic!("{other:?}"),
    };
    assert_eq!(
        edits,
        [
            WormholeEdit::Link(s.ids[0], s.ids[1]),
            WormholeEdit::Team(s.ids[0], None),
            WormholeEdit::Team(s.ids[0], Some(team)),
            WormholeEdit::Travel(team, false),
        ]
    );
    assert!(rt.unsupported().iter().all(|(k, _)| !k.contains("Wormhole")), "{:?}", rt.unsupported());
    // A dead handle raises; so does a team number that names no team.
    fails(&s, "A1.LinkWormHoles(a, 999999)");
    fails(&s, "A1.EnableWormholeTravel(99, true)");
}

/// A runtime over `s` whose map has the labelled nebulae `labels` (region index, label).
fn runtime_with_nebulae(s: &Scene, labels: &[(u32, &str)]) -> MissionRuntime {
    let cfg = MissionConfig {
        content: Some(s.db.clone()),
        view: Some(s.view.clone()),
        region_labels: labels.iter().map(|&(region, l)| sta_content::RegionLabel { region, label: l.to_owned() }).collect(),
        ..MissionConfig::default()
    };
    let mut rt = MissionRuntime::from_source_with("a1.lua", "", 3, cfg);
    rt.eval::<()>(&format!("a = {}; {PRELUDE}", s.ids[0].0)).unwrap();
    rt.take_commands();
    rt
}

fn region_edits(commands: &[Command]) -> Vec<sta_sim::command::RegionEdit> {
    commands
        .iter()
        .filter_map(|c| match c.kind {
            CommandKind::Edit(Edit::Region(e)) => Some(e),
            _ => None,
        })
        .collect()
}

#[test]
fn distance_to_a_labelled_asteroid_field_tracks_its_belt() {
    use sta_content::{Region, RegionKind, RegionLabel, RegionShape};
    use sta_sim::setup::Controller;

    let s = scene();
    let cfg = MissionConfig {
        content: Some(s.db.clone()),
        view: Some(s.view.clone()),
        region_labels: vec![RegionLabel { region: 0, label: "RockBelt".into() }],
        regions: vec![Region {
            kind: RegionKind::AsteroidField, odf: "fixture".into(),
            shape: RegionShape::Sphere { centre: Vec3::from_f32([700.0, 0.0, 0.0]), radius: Fixed::from_int(50) },
        }],
        ..MissionConfig::default()
    };
    let mut rt = MissionRuntime::from_source_with("a1.lua", "", 3, cfg);
    rt.eval::<()>("A1.paths.Q = {{x=500,y=0,z=0}}; belt = A1.GetHandle('RockBelt'); assert(A1.Exists(belt))").unwrap();
    let measure = "return A1.GetDistance(belt, 'Q', 0)";
    assert_eq!(rt.eval::<f64>(measure).unwrap(), 200.0);
    let mut view = s.view.clone();
    view.tick += 1;
    view.field_centres = vec![(0, Vec3::from_f32([530.0, 0.0, 40.0]))];
    rt.think(&view, &[], &mut Vec::new());
    assert_eq!(rt.eval::<f64>(measure).unwrap(), 50.0);
    let position: (f64, f64, f64) = rt.eval("local p = A1.GetLocation(belt); return p.x, p.y, p.z").unwrap();
    assert_eq!(position, (530.0, 0.0, 40.0));
}

/// #1485: a labelled nebula is found by its exact label after the units; `RemoveObject` and
/// `SetPosition` on its handle send `Edit::Region`, and once it is removed its handle names nothing.
#[test]
fn a_labelled_nebula_can_be_found_moved_and_removed() {
    use sta_sim::command::RegionEdit;
    let s = scene();
    let mut rt = runtime_with_nebulae(&s, &[(2, "Cloud"), (5, "Cloud"), (7, "Other")]);
    let h: i64 = rt.eval("return A1.GetHandle('Cloud')").unwrap();
    assert_ne!(h, 0);
    // The handle is the shared map region number: the region index round-trips through it.
    assert_eq!(h, i64::from(sta_sim::present::map_region_handle(2).unwrap().0));
    assert_eq!(sta_sim::present::map_region_of(sta_core::EntityId(h as u32)), Some(2));
    assert_eq!(rt.eval::<i64>("return A1.GetHandle('cloud')").unwrap(), 0, "the label is matched with its case");
    assert!(rt.eval::<bool>("local h = A1.GetHandle('Cloud') return A1.Exists(h) and A1.IsAlive(h) and not A1.DoesNotExist(h)").unwrap());
    rt.eval::<()>("local h = A1.GetHandle('Cloud') A1.SetPosition(h, 'Q') A1.RemoveObject(h)").unwrap();
    // Queued for removal this tick: the label now finds the next nebula of that label.
    assert_ne!(rt.eval::<i64>("return A1.GetHandle('Cloud')").unwrap(), h);
    assert_eq!(region_edits(&rt.take_commands()), [RegionEdit::Move(2, Vec3::from_f32([500.0, 0.0, 0.0])), RegionEdit::Remove(2)]);
    // Removed in the view: gone for every call.
    let mut view = s.view.clone();
    view.region_rows = vec![(2, sta_sim::RegionState { removed: true, drawn: Vec3::ZERO })];
    use sta_sim::setup::Controller;
    rt.think(&view, &[], &mut Vec::new());
    rt.take_commands();
    rt.eval::<()>(&format!("h = {h}")).unwrap();
    assert!(rt.eval::<bool>("return not A1.Exists(h) and A1.DoesNotExist(h) and not A1.IsAlive(h)").unwrap());
    rt.eval::<()>("A1.RemoveObject(h) A1.SetPosition(h, 'Q')").unwrap();
    assert!(region_edits(&rt.take_commands()).is_empty(), "a removed nebula is not removed or moved again");
    assert!(rt.unsupported().is_empty(), "{:?}", rt.unsupported());
}

/// #1485: the handle-taking calls a removal script makes answer the original's constant for a handle
/// naming nothing live (0, never existed, dying), as calls of the table itself (no converted wrapper).
#[test]
fn void_calls_and_searches_on_dead_handles_answer_without_raising() {
    let mut s = scene();
    let dying = s.ids[1];
    s.view.units.iter_mut().find(|u| u.id == dying).unwrap().flags = sta_sim::view::UnitFlags::DYING;
    let mut rt = runtime(&s);
    for dead in ["0", "99999", "b"] {
        rt.eval::<()>(&format!("A1.RemoveObject({dead}) A1.SetPosition({dead}, 'Q')")).unwrap_or_else(|e| panic!("{dead}: {e}"));
        let n: (i64, i64, i64, i64, i64) = rt
            .eval(&format!(
                "return A1.CountUnitsNearObject({dead}, 1000, -1, nil), A1.CountVisibleUnitsNearObject({dead}, 1000, -1, false, nil), \
                 A1.GetNearestStarbase({dead}, -1), A1.GetNearestEnemy({dead}, 1000), A1.GetNearestObjectNearMe(99999, 1000, -1, nil, -1, false)"
            ))
            .unwrap_or_else(|e| panic!("{dead}: {e}"));
        assert_eq!(n, (0, 0, 0, 0, 0), "{dead}");
    }
    assert!(rt.take_commands().is_empty());
    // A dying object still searches round itself.
    assert_eq!(rt.eval::<i64>("return A1.GetNearestObjectNearMe(b, 150, 0, nil, -1, false)").unwrap(), i64::from(s.ids[0].0));
}

/// #1485: the `...Near...` searches: the centre counted, a point by its index, ground-plane distance,
/// a negative radius unlimited, a derelict left out.
#[test]
fn proximity_searches_follow_the_executable() {
    let mut s = scene();
    // Lift the far frigate: the distance is taken in the ground plane.
    let far = s.ids[3];
    s.view.units.iter_mut().find(|u| u.id == far).unwrap().pos = Vec3::from_f32([5000.0, 900.0, 0.0]);
    let rt = runtime(&s);
    let n: (i64, i64, i64, i64, i64) = rt
        .eval(
            "return A1.CountUnitsNearObject(a, 50, -1, nil), A1.CountUnitsNearPoint('P', 15, -1, nil, 2), \
             A1.CountUnitsNearPoint('P', 15, -1, nil, 3), A1.CountUnitsNearObject(far, 1, -1, nil), A1.CountUnitsNearObject(a, -1, -1, nil)",
        )
        .unwrap();
    // a itself; nothing within 15 of (30, 0, 0); no point 3; the frigate itself; every unit.
    assert_eq!(n, (1, 0, 0, 1, 4));
    assert_eq!(rt.eval::<i64>("return A1.CountUnitsNearPoint('P', 25, -1, nil, 0)").unwrap(), 1, "a within 25 of point 0");
    assert_eq!(rt.eval::<i64>("return A1.CountUnitsNearPoint('Nowhere', 25, -1, nil, 0)").unwrap(), 0, "no such path");

    // A derelict craft is not counted.
    let mut d = scene();
    let b = d.ids[1];
    d.view.units.iter_mut().find(|u| u.id == b).unwrap().crew = Some([Fixed::ZERO, Fixed::from_int(10)]);
    let rt = runtime(&d);
    assert_eq!(rt.eval::<i64>("return A1.CountUnitsNearObject(a, 150, -1, nil)").unwrap(), 1, "only a");
    assert_eq!(rt.eval::<i64>("return A1.GetNearestObjectNearMe(a, 150, -1, nil, -1, false)").unwrap(), 0);
}

#[test]
fn a_minimap_message_names_the_object_or_the_path_point_it_pings() {
    let s = scene();
    let (_, commands) = run(&s, "A1.MinimapMessage(b, 6, 0.5); A1.MinimapMessage('P', 7, 0.25, 2)");
    let half = Fixed::from_f64(0.5);
    let quarter = Fixed::from_f64(0.25);
    assert_eq!(
        presented(&commands),
        [
            call("MinimapMessage", vec![Arg::Entity(s.ids[1]), Arg::Int(6), Arg::Num(half)]),
            call("MinimapMessage", vec![Arg::Text("P".into()), Arg::Int(7), Arg::Num(quarter), Arg::Int(2)]),
        ]
    );
}
