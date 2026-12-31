//! LUA-38: the engine's team strength variables on a tiny converted-shaped mission.
//!
//! The mission text wraps the prelude and engine emitted by the Rust converter, with the
//! variables bound as the converted Armada II missions bind them and rules shaped as the stock AI
//! plan switches are (a strength comparison against 2.0, a flag per plan, one load per switch).
use sta_core::{EntityId, Fixed, PlayerId, Vec3};
use sta_mission::api::{MissionConfig, PlayerNumbering};
use sta_mission::runtime::MissionRuntime;
use sta_mission_convert::prelude::{ENGINE, PRELUDE};
use sta_sim::setup::Controller;
use sta_sim::view::{UnitFlags, UnitView, WorldView};

fn mission() -> String {
    mission_of("")
}

fn mission_of(game: &str) -> String {
    let head = r#"Mission_ = {
    name = 'tiny',{game}
    vars = {}, state = {}, objects = {}, globals = {}, timers = {}, scripts = {},
    rules = {}, affected = {}, satisfied = {}, fired = {}, fireCount = {}, ran = {},
    calls = {}, missing = {}, failed = {}, notDecoded = {}, stepErrors = {},
    conditionErrors = {}, engineVars = {}, engineWritten = {}, engineReads = {}, stepCount = 0, callFailed = false,
    problems = {}, problemOrder = {}, blocked = {}, invalid = {}, unresolved = {},
}
"#;
    let body = r#"
for n = 1, 8 do BindVar('p_strength_team_' .. n, 'hot_float', EngineVar('strength_team_' .. n, 'hot_float')) end
BindVar('p_other_engine', 'hot_float', EngineVar('other_engine', 'hot_float'))
Mission.loads = {}
Mission.gated = 0
local function plan(name)
    return function()
        Mission.loads[#Mission.loads + 1] = name
        VarOp('p_AGGRESSIVE_AIP', 'set', name == 'aggressive' and 1 or 0)
        VarOp('p_DEFENSIVE_AIP', 'set', name == 'defensive' and 1 or 0)
        VarOp('p_EXPLORATION_AIP', 'set', name == 'exploration' and 1 or 0)
    end
end
M.aggressive, M.defensive, M.exploration = plan('aggressive'), plan('defensive'), plan('exploration')
function M.gated() Mission.gated = Mission.gated + 1 end
function M.ScriptExtendInterface(...)
    for _, f in ipairs({ 'AGGRESSIVE_AIP', 'DEFENSIVE_AIP', 'EXPLORATION_AIP' }) do BindVar('p_' .. f, 'hot_int', NewVar('hot_int', f)) end
    do return 51 end
end
function M.ScriptInit(...)
    for _, f in ipairs({ 'AGGRESSIVE_AIP', 'DEFENSIVE_AIP', 'EXPLORATION_AIP' }) do VarOp('p_' .. f, 'set', 0) end
    do return 0 end
end
local deps = { 'p_strength_team_1', 'p_strength_team_2', 'p_AGGRESSIVE_AIP', 'p_DEFENSIVE_AIP', 'p_EXPLORATION_AIP' }
Mission.rules[#Mission.rules + 1] = { name = 'AggressivePlanRule', action = 'aggressive', deps = deps,
    when = function(S, O) return (not T(S.p_AGGRESSIVE_AIP)) and 2.0 * S.p_strength_team_1 < S.p_strength_team_2 end }
Mission.rules[#Mission.rules + 1] = { name = 'DefensivePlanRule', action = 'defensive', deps = deps,
    when = function(S, O) return (not T(S.p_DEFENSIVE_AIP)) and S.p_strength_team_1 > 2.0 * S.p_strength_team_2 end }
Mission.rules[#Mission.rules + 1] = { name = 'ExplorationPlanRule', action = 'exploration', deps = deps,
    when = function(S, O) return (not T(S.p_EXPLORATION_AIP)) and S.p_strength_team_1 <= 2.0 * S.p_strength_team_2
        and 2.0 * S.p_strength_team_1 >= S.p_strength_team_2 end }
-- depends on the strengths only, gated by game time: it fires only when a recompute re-runs it
Mission.rules[#Mission.rules + 1] = { name = 'TimeGatedRule', action = 'gated', deps = { 'p_strength_team_1' },
    when = function(S, O) return Mission.time ~= nil and Mission.time > 60.0 end }
"#;
    let head = head.replace("{game}", game);
    format!("{head}{PRELUDE}\n{body}\n{ENGINE}\n")
}

/// An array slot the script never set reaches a call as nil, where the engine reads the null
/// handle: the call answers for no object, and the mission goes on.
#[test]
fn a_nil_handle_is_the_null_handle() {
    let src = mission().replacen("Mission.gated = 0\n", "Mission.gated = 0\nMission.ask = function(...) return A(...) end\n", 1);
    let rt = runtime_of(&src);
    let ask = |args: &str| rt.eval::<f64>(&format!("local v = Mission_.ask({args}) return v == false and 0 or v")).unwrap();
    assert_eq!(ask("'GetCrew', nil"), ask("'GetCrew', 0"), "the call's own answer for no object");
    assert_eq!(ask("'GetCrew', nil"), -1.0);
    assert_eq!(ask("'IsAlive', nil"), 0.0);
    rt.eval::<()>("Mission_.ask('SetSpecialEnergy', nil, 5)").unwrap();
    assert!(!rt.eval::<bool>("return Mission_.callFailed").unwrap());
    assert!(rt.eval::<bool>("return next(Mission_.failed) == nil").unwrap());
    // Each answer for no object is counted, so a report still shows the unset handle.
    assert_eq!(rt.eval::<i64>("return Mission_.invalid.GetCrew").unwrap(), 2);
    assert_eq!(rt.eval::<i64>("return Mission_.invalid.SetSpecialEnergy").unwrap(), 1);
    // A wrong argument that is not nil still fails.
    rt.eval::<()>("Mission_.ask('GetCrew', 'x')").unwrap();
    assert!(rt.eval::<bool>("return Mission_.callFailed").unwrap());
}

fn unit(id: u32, owner: PlayerId, now: i32, max: i32, dying: bool) -> UnitView {
    UnitView {
        id: EntityId(id),
        def: sta_content::ContentKey::NONE,
        owner,
        pos: Vec3::default(),
        heading: (Fixed::ONE, Fixed::ZERO),
        speed: Fixed::ZERO,
        hull: [Fixed::from_int(now), Fixed::from_int(max)],
        shields: [[Fixed::ZERO; 2]; 4],
        flags: if dying { UnitFlags::DYING } else { UnitFlags::default() },
        progress: None,
        crew: None,
        energy: None,
        autonomy: None,
    }
}

fn seat(n: u8) -> PlayerId {
    PlayerId(n - 1)
}

fn view(tick: u64, units: Vec<UnitView>) -> WorldView {
    WorldView { tick, units, ..WorldView::default() }
}

fn runtime() -> MissionRuntime {
    runtime_of(&mission())
}

fn runtime_of(src: &str) -> MissionRuntime {
    let cfg = MissionConfig { player_numbering: PlayerNumbering::ArmadaTeams, ..MissionConfig::default() };
    let rt = MissionRuntime::from_source_with("missions/T.lua", src, 1, cfg);
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    rt
}

fn value(rt: &MissionRuntime, n: u8) -> f64 {
    rt.eval::<f64>(&format!("return Mission_.vars.p_strength_team_{n}.value")).unwrap()
}

fn loads(rt: &MissionRuntime) -> String {
    rt.eval::<String>("return table.concat(Mission_.loads, ',')").unwrap()
}

/// Team 1 and team 2 craft of the given maximum hulls (and a neutral craft that never counts).
fn fleet(a: &[i32], b: &[i32]) -> Vec<UnitView> {
    let mut id = 0;
    let mut out = Vec::new();
    for (n, hulls) in [(1, a), (2, b)] {
        for &m in hulls {
            id += 1;
            out.push(unit(id, seat(n), m / 2, m, false));
        }
    }
    out.push(unit(900, sta_sim::world::NEUTRAL, 500, 5000, false));
    out
}

fn run(rt: &mut MissionRuntime, from: u64, to: u64, units: &dyn Fn(u64) -> Vec<UnitView>) {
    let mut out = Vec::new();
    for t in from..to {
        rt.think(&view(t, units(t)), &[], &mut out);
    }
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
}

#[test]
fn the_variables_read_zero_before_the_first_recompute_and_other_engine_floats_keep_their_start() {
    let rt = runtime();
    for n in 1..=8 {
        assert_eq!(value(&rt, n), 0.0, "team {n}");
    }
    assert_eq!(rt.eval::<f64>("return Mission_.vars.p_other_engine.value").unwrap(), -1.0);
}

#[test]
fn the_sum_is_the_max_hull_of_the_teams_craft_every_20_seconds_of_game_time() {
    let period = 20 * sta_core::TICK_HZ as u64;
    let mut rt = runtime();
    let mut units = fleet(&[100, 150], &[300]);
    // The first step already holds the sums: neutral craft and damage play no part.
    run(&mut rt, 0, 1, &|_| units.clone());
    assert_eq!((value(&rt, 1), value(&rt, 2), value(&rt, 3)), (250.0, 300.0, 0.0));
    // A new craft is not seen before the next recompute.
    units.push(unit(50, seat(1), 10, 50, false));
    units.sort_by_key(|u| u.id);
    run(&mut rt, 1, period, &|_| units.clone());
    assert_eq!(value(&rt, 1), 250.0);
    run(&mut rt, period, period + 1, &|_| units.clone());
    assert_eq!(value(&rt, 1), 300.0);
    // A dead craft (dying) leaves the sum at the next recompute, not before.
    units[0].flags = UnitFlags::DYING;
    run(&mut rt, period + 1, 2 * period, &|_| units.clone());
    assert_eq!(value(&rt, 1), 300.0);
    run(&mut rt, 2 * period, 2 * period + 1, &|_| units.clone());
    assert_eq!(value(&rt, 1), 200.0);
    // A team with no craft left reads 0 again.
    let none: Vec<UnitView> = Vec::new();
    run(&mut rt, 2 * period + 1, 3 * period + 1, &|t| if t < 3 * period { units.clone() } else { none.clone() });
    assert_eq!((value(&rt, 1), value(&rt, 2)), (0.0, 0.0));
}

/// `moons_team_N` counts the resource objects a team owns, on the strengths' cycle; an Armada I
/// mission's are not fed.
#[test]
fn the_moon_variables_count_the_teams_resource_objects() {
    let period = 20 * sta_core::TICK_HZ as u64;
    let mut content = sta_content::ContentDb::builder();
    let mut node = sta_content::UnitDef::new("fx_node", "planet");
    node.resource = Some(0);
    content = content.unit(node).unit(sta_content::UnitDef::new("fx_boat", "craft"));
    let db = std::sync::Arc::new(content.build().unwrap());
    let moon = |id, owner| UnitView { def: db.key("fx_node").unwrap(), ..unit(id, owner, 1, 1, false) };
    let ship = |id, owner| UnitView { def: db.key("fx_boat").unwrap(), ..unit(id, owner, 1, 1, false) };
    let bind = "for n = 1, 8 do BindVar('p_strength_team_' .. n, 'hot_float', EngineVar('strength_team_' .. n, 'hot_float')) end\n";
    for (game, want) in [("", [2i64, 0]), (" game = 'a1',", [-1, -1])] {
        let src = mission_of(game).replacen(bind, &format!("{bind}for n = 1, 2 do BindVar('p_moons_team_' .. n, 'hot_int', EngineVar('moons_team_' .. n, 'hot_int')) end\n"), 1);
        let cfg = MissionConfig { player_numbering: PlayerNumbering::ArmadaTeams, content: Some(db.clone()), ..MissionConfig::default() };
        let mut rt = MissionRuntime::from_source_with("missions/T.lua", &src, 1, cfg);
        let count = |rt: &MissionRuntime| [1, 2].map(|n| rt.eval::<i64>(&format!("return Mission_.vars.p_moons_team_{n}.value")).unwrap());
        assert_eq!(count(&rt), [-1, -1], "the engine's start value");
        let units = vec![moon(1, seat(1)), moon(2, seat(1)), ship(3, seat(2)), moon(4, sta_sim::world::NEUTRAL)];
        run(&mut rt, 0, 1, &|_| units.clone());
        assert_eq!(count(&rt), want, "{game}");
        // A moon that is gone leaves the count at the next recount.
        run(&mut rt, 1, period, &|_| units[1..].to_vec());
        assert_eq!(count(&rt), want, "{game}");
        run(&mut rt, period, period + 1, &|_| units[1..].to_vec());
        assert_eq!(count(&rt)[0], want[0].min(1), "{game}");
    }
}

#[test]
fn the_plan_switch_rules_load_once_and_hold_in_each_band() {
    // (team 1 hulls, team 2 hulls, the plan expected): 2 * 100 < 500; 500 > 2 * 100; evenly matched.
    for (a, b, plan) in [(&[100][..], &[500][..], "aggressive"), (&[500][..], &[100][..], "defensive"), (&[300][..], &[400][..], "exploration")] {
        let mut rt = runtime();
        let units = fleet(a, b);
        run(&mut rt, 0, 3000, &|_| units.clone());
        assert_eq!(loads(&rt), plan, "one load, then the flags hold across 100 s and five recomputes");
    }
}

#[test]
fn a_switch_follows_a_change_of_strength_once() {
    let mut rt = runtime();
    let weak = fleet(&[100], &[500]);
    let strong = fleet(&[600], &[100]);
    run(&mut rt, 0, 600, &|_| weak.clone());
    run(&mut rt, 600, 1800, &|_| strong.clone());
    assert_eq!(loads(&rt), "aggressive,defensive");
}

#[test]
fn every_recompute_re_runs_a_rule_that_depends_on_the_strengths_even_when_they_did_not_change() {
    let period = 20 * sta_core::TICK_HZ as u64;
    let mut rt = runtime();
    let units = fleet(&[100], &[100]);
    // The rule is gated by time > 60 s. Nothing but the recompute wakes it (the sums never move):
    // it is evaluated at 0, 20, 40 and 60 s (false: not later than 60) and fires at the one at 80 s.
    let count = |rt: &MissionRuntime| rt.eval::<i64>("return Mission_.fireCount['TimeGatedRule'] or 0").unwrap();
    run(&mut rt, 0, 4 * period, &|_| units.clone());
    assert_eq!(count(&rt), 0);
    run(&mut rt, 4 * period, 4 * period + 1, &|_| units.clone());
    assert_eq!(count(&rt), 1, "80 s is tick 2400, the fourth recompute after the first");
}

#[test]
fn team_three_and_a_craft_under_construction() {
    let mut rt = runtime();
    let mut units = fleet(&[100], &[300]);
    units.push(unit(60, seat(3), 40, 80, false));
    units.push(unit(61, seat(3), 40, 90, false));
    let mut building = unit(62, seat(1), 1, 777, false);
    building.progress = Some(Fixed::ONE / Fixed::from_int(2));
    units.push(building);
    units.sort_by_key(|u| u.id);
    run(&mut rt, 0, 1, &|_| units.clone());
    assert_eq!((value(&rt, 1), value(&rt, 2), value(&rt, 3), value(&rt, 4)), (100.0, 300.0, 170.0, 0.0), "a construction proxy is not a craft");
}

#[test]
fn an_armada_i_mission_sums_its_pool_maxima_and_counts_dying_craft() {
    let mut rt = runtime_of(&mission_of(" game = 'a1',"));
    let mut units = fleet(&[100, 300], &[50]);
    units.push(unit(70, seat(2), 1, 25, true));
    units.sort_by_key(|u| u.id);
    run(&mut rt, 0, 1, &|_| units.clone());
    assert_eq!((value(&rt, 1), value(&rt, 2), value(&rt, 3)), (400.0, 75.0, 0.0), "the dying team-2 craft counts in Armada I");
    let mut armada2 = runtime();
    run(&mut armada2, 0, 1, &|_| units.clone());
    assert_eq!(value(&armada2, 2), 50.0, "Armada II leaves the dying craft out");
}

#[test]
fn no_recompute_after_the_mission_has_ended() {
    let period = 20 * sta_core::TICK_HZ as u64;
    let mut rt = runtime();
    run(&mut rt, 0, 10, &|_| fleet(&[100], &[300]));
    rt.eval::<()>("A2.SucceedMission(0.0, nil)").unwrap();
    run(&mut rt, 10, period + 5, &|_| fleet(&[900], &[300]));
    assert_eq!(value(&rt, 1), 100.0, "the recompute at 20 s does not happen after the end");
}
