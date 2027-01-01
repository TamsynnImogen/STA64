//! The Armada II family goals and scheduler (planner part 3), on hand-built maps, invented plans
//! and the fake content (made up for tests: no game data).

use std::sync::Arc;

use sta_content::{Aip, ContentDb, MapDef, Profile, StrategicMap as Settings};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};
use sta_sim::setup::Controller;
use sta_sim::view::{PlayerView, Relation, UnitFlags, UnitView, WorldView};

use super::*;
use crate::skirmish::plan::{MapConfig, Plan};
use crate::skirmish::strategic_map::{Loss, MapUnit, Side};
use crate::skirmish::{PERIOD, Params, SkirmishConfig};

fn n(v: i32) -> Fixed {
    Fixed::from_int(v)
}

fn at(x: i32, z: i32) -> Vec3 {
    Vec3 { x: n(x), y: Fixed::ZERO, z: n(z) }
}

fn plan(text: &str) -> Plan {
    let mut plan = Plan::new(None);
    plan.load(&Aip::parse("invented.aip", text).0);
    plan
}

/// An 8 by 8 thousand-unit map from -4000 to 4000 in x and z.
const BOUNDS: (Vec3, Vec3) = (
    Vec3 { x: Fixed::from_int(-4000), y: Fixed::ZERO, z: Fixed::from_int(-4000) },
    Vec3 { x: Fixed::from_int(4000), y: Fixed::ZERO, z: Fixed::from_int(4000) },
);

fn config(width: i32) -> MapConfig {
    MapConfig {
        threat_resolution: width,
        death_resolution: width,
        empire_resolution: width,
        exploration_resolution: width,
        goal_resolution: 2000,
        relaxation_coefficient: Fixed::ZERO,
        relaxation_cycles: 0,
    }
}

fn unit(side: Side, pos: Vec3, station: bool) -> MapUnit {
    MapUnit {
        side, pos, station, max_hull: n(100), max_shields: n(50), attack_power: n(2), intrinsic_value: n(3),
        hook_skips: false,
    }
}

#[test]
fn each_goal_kind_adds_its_terms_with_its_signs() {
    let p = plan(
        "int distance_from_enemy_priority_modifier = -3;\nint distance_from_home_priority_modifier = -2;\n\
         int avoid_danger_priority_modifier = 2;\nint attack_enemy_base_priority = 100;\nint resource_priority = 10;\n\
         int attack_troops_priority = 7;\nint intrinsic_value_bonus = 5;\ndouble threatModifier = 0.5;\n\
         int defend_priority = 11;\nint exploration_priority = 40;\nint explorationFailurePenalty = 6;\n\
         int escort_priority = 9;\nint perimeter_priority = 1000;\n",
    );
    let v = p.values();
    let mut map = StrategicMap::new(BOUNDS, &config(1000)).unwrap();
    // Cell A (row 3, column 4): an enemy station, two enemy craft, a resource, a lost enemy.
    let a = at(500, 500);
    // Cell C (row 3, column 6): one enemy craft. B, between them, is unexplored.
    let (b, c) = (at(1500, 500), at(2500, 500));
    // The own station in the corner cell (row 0, column 0); its neighbour (row 0, column 1).
    let (home, next) = (at(-3500, 3500), at(-2500, 3500));
    for pos in [a, c, home, next] {
        map.mark_explored(pos);
    }
    map.add_exploration_failure(b);
    map.add_exploration_failure(b);
    map.log_loss(a, n(30), Loss::Theirs);
    let units = [unit(Side::Other, a, true), unit(Side::Other, a, false), unit(Side::Other, a, false),
        unit(Side::Other, c, false), unit(Side::Own, home, true)];
    map.update(&units, &[a], false, Fixed::ZERO);

    // At A: 0 cells to the enemy, 4 home: -8. Danger 30, threat 600, worth 9.
    assert_eq!(raw_priority(GoalKind::AttackBase, a, &map, v), -8 + 60 + 100 + 10 - 14 + 45, "minus the craft");
    assert_eq!(raw_priority(GoalKind::Attack, a, &map, v), BAD, "no attack where enemy stations stand");
    assert_eq!(raw_priority(GoalKind::Defend, a, &map, v), -8 - 60 + 10 + 14 + 300, "minus the danger");
    assert_eq!(raw_priority(GoalKind::Resource, a, &map, v), -8 + 60 + 10 + 14);
    assert_eq!(raw_priority(GoalKind::Explore, a, &map, v), BAD, "explored");
    assert_eq!(raw_priority(GoalKind::Escort, a, &map, v), -8 + 9);
    // At C: 2 to the enemy, 6 home: -18. Threat 200, worth 3.
    assert_eq!(raw_priority(GoalKind::Attack, c, &map, v), -18 + 7 + 100 + 15);
    // B is next to explored ground: -13, two failures.
    assert_eq!(raw_priority(GoalKind::Explore, b, &map, v), -13 + 40 - 12);
    assert_eq!(raw_priority(GoalKind::AttackBase, b, &map, v), BAD, "unexplored");
    // The home cell: 4 to the enemy; one own station.
    assert_eq!(raw_priority(GoalKind::Defend, home, &map, v), -12 + 11);
    // A cell next to the own empire takes the perimeter priority.
    assert_eq!(raw_priority(GoalKind::Resource, next, &map, v), -9 - 2 + 1000);
}

#[test]
fn a_priority_out_of_range_has_none_and_a_match_adds_the_distance_term() {
    let p = plan("int attack_enemy_base_priority = 2000000000;\nint resource_priority = 2000000000;\n");
    let mut map = StrategicMap::new(BOUNDS, &config(1000)).unwrap();
    map.mark_explored(at(500, 500));
    map.update(&[unit(Side::Other, at(500, 500), true)], &[at(500, 500)], false, Fixed::ZERO);
    assert_eq!(raw_priority(GoalKind::AttackBase, at(500, 500), &map, p.values()), BAD);
    // A hundredth per unit of distance, cut toward zero, plus one.
    let modifier = Fixed::from_f64(-0.01);
    assert_eq!(match_value(100, at(0, 0), at(1000, -2050), modifier), 100 - 30 + 1);
    assert_eq!(match_value(100, at(0, 0), Vec3 { y: n(150), ..at(0, 0) }, modifier), 100 - 1 + 1, "y counts");
    // A goal without priority: taken where the distance term is zero, not where it is negative.
    assert_eq!(match_value(BAD, at(0, 0), at(0, 0), modifier), BAD + 1);
    assert_eq!(match_value(BAD, at(0, 0), at(500, 0), modifier), BAD);
}

#[test]
fn goals_lie_on_the_goal_grid_from_the_smallest_z() {
    // 2500 deep: two goal rows of 2000. The goals' rows count from the smallest z, the map's from
    // the largest, so both goal rows read the map's first row, and its second row has no goal.
    let bounds = (at(0, 0), at(4000, 2500));
    let map = StrategicMap::new(bounds, &config(1000)).unwrap();
    let goals = Goals::new(&map);
    let all: Vec<(GoalKind, Vec3)> = goals.goals().map(|(_, g)| (g.kind, g.pos)).collect();
    assert_eq!(all.len(), 2 * 2 * 5);
    let kinds: Vec<GoalKind> = all[..5].iter().map(|g| g.0).collect();
    assert_eq!(kinds, CELL_KINDS.to_vec(), "five per cell in the engines' order");
    assert!(all[..5].iter().all(|g| g.1 == at(1000, 1000)));
    assert_eq!(all[5].1, at(3000, 1000), "columns inside rows");
    assert_eq!(all[10].1, at(1000, 3000), "then the next row up, past the map's edge");
    let grid = map.goal_grid();
    assert_eq!((grid.cell(all[0].1).0, grid.cell(all[10].1).0), (0, 0));
}

// --- the scheduler on a small map: 4 by 4 cells of 2000, goal cell (i, j) reads map cell (3 - i, j) ---

fn sight(ships: &[(u32, Vec3)]) -> Sight {
    ships.iter().map(|&(id, pos)| (EntityId(id), Seen { pos, live: true, ours: true, free: true })).collect()
}

fn ship() -> Arrival {
    Arrival::Agent { bids: true, strength: Strength { count: 1, defense: n(10), value: n(1) } }
}

/// Explored around the first goal cell: its three neighbouring goals explore.
fn explore_map() -> StrategicMap {
    let mut map = StrategicMap::new(BOUNDS, &config(2000)).unwrap();
    map.mark_explored(at(-3000, -3000));
    map.update(&[], &[], false, Fixed::ZERO);
    map
}

const EXPLORE: &str = "int exploration_priority = 100;\nint min_exploration_force = 2;\n\
    double distance_from_goal_match_modifier = -0.01;\n";

fn limits(eval: i32, exec: i32) -> String {
    GoalKind::ALL.iter().map(|k| format!("int MAX_EVAL_{0} = {eval};\nint MAX_EXEC_{0} = {exec};\n", k.suffix())).collect()
}

fn scheduler(map: &StrategicMap, ships: &[(u32, Vec3)]) -> Goals {
    let mut goals = Goals::new(map);
    goals.note_units(ships.iter().map(|&(id, pos)| (EntityId(id), true, pos, Some(ship()))));
    goals
}

fn goal_at(goals: &Goals, kind: GoalKind, pos: Vec3) -> u32 {
    goals.goals().find(|(_, g)| g.kind == kind && g.pos == pos).unwrap().0
}

#[test]
fn whole_squads_join_and_a_satisfied_goal_is_carried_out_within_the_execution_limit() {
    let map = explore_map();
    let p = plan(&format!("{EXPLORE}{}int MAX_EXEC_EXPLORE = 1;\n", limits(1000, 1000)));
    // Two ships in the middle, one in the explored corner.
    let ships = [(10, at(0, 0)), (11, at(0, 0)), (12, at(-3000, -3000))];
    let sight = sight(&ships);
    let cx = Ctx { map: &map, plan: &p, sight: &sight, clock: 0 };
    let mut goals = scheduler(&map, &ships);
    goals.plan(&cx);
    let (e01, e10, e11) =
        (goal_at(&goals, GoalKind::Explore, at(-1000, -3000)), goal_at(&goals, GoalKind::Explore, at(-3000, -1000)),
         goal_at(&goals, GoalKind::Explore, at(-1000, -1000)));
    assert_eq!(goals.kept().collect::<Vec<_>>(), vec![e01, e10, e11], "equal priorities keep creation order");
    // Values: 100, minus a hundredth of the distance, plus one. Ties: the newer pairing first.
    let order: Vec<(u32, Vec<EntityId>, i32)> = goals.pairings().collect();
    assert_eq!(order[..4].iter().map(|p| (p.0, p.1[0], p.2)).collect::<Vec<_>>(),
        vec![(e11, EntityId(11), 81), (e11, EntityId(10), 81), (e10, EntityId(12), 81), (e01, EntityId(12), 81)]);
    goals.match_ships(&cx);
    // The nearest goal takes both middle ships and goes; the execution limit holds the others.
    assert_eq!(goals.executions().len(), 1);
    let done = &goals.executions()[0];
    assert_eq!((done.goal, done.kind, done.to), (e11, GoalKind::Explore, at(-1000, -1000)));
    assert_eq!(done.ships, vec![EntityId(11), EntityId(10)], "in the order they joined");
    assert!(goals.goal(e10).unwrap().ships().is_empty() && goals.goal(e01).unwrap().ships().is_empty());
    // Later steps of the window add nothing: the goal is satisfied, the others still held.
    goals.match_ships(&cx);
    assert_eq!(goals.executions().len(), 1);
}

#[test]
fn the_lowest_partly_filled_goal_releases_its_ships_after_each_walk() {
    let map = explore_map();
    let p = plan(&format!("{EXPLORE}{}", limits(1000, 1000)));
    let ships = [(10, at(0, 0)), (11, at(0, 0)), (12, at(-3000, -3000))];
    let mut sight = sight(&ships);
    // Ship 10 may take no goal (unfinished, say).
    sight.get_mut(&EntityId(10)).unwrap().free = false;
    let cx = Ctx { map: &map, plan: &p, sight: &sight, clock: 0 };
    let mut goals = scheduler(&map, &ships);
    goals.plan(&cx);
    let (e10, e11) = (goal_at(&goals, GoalKind::Explore, at(-3000, -1000)), goal_at(&goals, GoalKind::Explore, at(-1000, -1000)));
    goals.match_ships(&cx);
    assert!(goals.executions().is_empty(), "no goal reaches two ships");
    // Ship 11 joined the middle goal, ship 12 the one above the corner; both priorities are equal,
    // and of the partly filled goals the first in the list (the older) lets go.
    assert_eq!(goals.goal(e11).unwrap().ships(), &[EntityId(11)]);
    assert!(goals.goal(e10).unwrap().ships().is_empty());
}

#[test]
fn only_the_evaluation_limit_s_first_goals_of_a_kind_are_kept() {
    let map = explore_map();
    let p = plan(&format!("{EXPLORE}{}int MAX_EVAL_EXPLORE = 2;\nint MAX_EXEC_EXPLORE = 2;\n", limits(1000, 1000)));
    let ships = [(10, at(0, 0))];
    let sight = sight(&ships);
    let cx = Ctx { map: &map, plan: &p, sight: &sight, clock: 0 };
    let mut goals = scheduler(&map, &ships);
    goals.plan(&cx);
    let (e01, e10, e11) =
        (goal_at(&goals, GoalKind::Explore, at(-1000, -3000)), goal_at(&goals, GoalKind::Explore, at(-3000, -1000)),
         goal_at(&goals, GoalKind::Explore, at(-1000, -1000)));
    assert_eq!(goals.kept().collect::<Vec<_>>(), vec![e01, e10]);
    assert!(goals.pairings().all(|p| p.0 != e11), "a goal not kept has no pairing");
    // The header's documented unlimited value stops the kind.
    let never = plan(&format!("{EXPLORE}{}int MAX_EVAL_EXPLORE = -999999;\n", limits(1000, 1000)));
    let cx = Ctx { plan: &never, ..cx };
    let mut goals = scheduler(&map, &ships);
    goals.plan(&cx);
    assert_eq!(goals.kept().count(), 0);
}

#[test]
fn attack_goals_need_the_threat_times_the_ratio_and_a_negative_worth_never_satisfies() {
    let mut map = StrategicMap::new(BOUNDS, &config(2000)).unwrap();
    // One enemy craft (threat 200) in the explored map cell of goal cell (0, 0).
    map.mark_explored(at(-3000, -3000));
    map.update(&[unit(Side::Other, at(-3000, -3000), false)], &[], false, Fixed::ZERO);
    let p = plan(&format!("int attack_troops_priority = 50;\nint min_attack_force = 1;\ndouble max_matching_force_ratio = 1.5;\n{}",
        limits(1000, 1000)));
    let weak = Arrival::Agent { bids: true, strength: Strength { count: 1, defense: n(150), value: n(1) } };
    let ships = [(10, at(-3000, -3000)), (11, at(-3000, -3000)), (12, at(-3000, -3000))];
    let sight = sight(&ships);
    let cx = Ctx { map: &map, plan: &p, sight: &sight, clock: 0 };
    let attack = |goals: &Goals| goal_at(goals, GoalKind::Attack, at(-3000, -3000));

    let mut goals = Goals::new(&map);
    goals.note_units([(EntityId(10), true, at(-3000, -3000), Some(weak)), (EntityId(11), true, at(-3000, -3000), Some(weak))].into_iter());
    goals.plan(&cx);
    let id = attack(&goals);
    assert_eq!(goals.goal(id).unwrap().needed(), Strength { count: 1, defense: n(300), value: Fixed::ZERO });
    goals.match_ships(&cx);
    assert_eq!(goals.executions().len(), 1, "two ships of 150 each reach 200 x 1.5");
    assert_eq!(goals.executions()[0].ships.len(), 2);

    let mut goals = Goals::new(&map);
    let negative = Arrival::Agent { bids: true, strength: Strength { count: 1, defense: n(300), value: n(-1) } };
    goals.note_units([(EntityId(12), true, at(-3000, -3000), Some(negative))].into_iter());
    goals.plan(&cx);
    goals.match_ships(&cx);
    assert!(goals.executions().is_empty(), "the summed worth stays below the needed zero");
}

#[test]
fn a_done_goal_hands_its_ships_back_as_one_squad() {
    let mut map = explore_map();
    let p = plan(&format!("{EXPLORE}{}", limits(1000, 1000)));
    let ships = [(10, at(0, 0)), (11, at(0, 0))];
    let sight = sight(&ships);
    let mut goals = scheduler(&map, &ships);
    goals.plan(&Ctx { map: &map, plan: &p, sight: &sight, clock: 0 });
    goals.match_ships(&Ctx { map: &map, plan: &p, sight: &sight, clock: 0 });
    assert_eq!(goals.executions().len(), 1);
    // The ships reach the goal cell: it is explored, the goal done.
    map.mark_explored(at(-1000, -1000));
    map.update(&[], &[], false, Fixed::ZERO);
    let cx = Ctx { map: &map, plan: &p, sight: &sight, clock: 0 };
    goals.plan(&cx);
    goals.plan(&cx);
    assert_eq!(goals.squads().collect::<Vec<_>>(), vec![&[EntityId(10), EntityId(11)][..]], "one squad of both");
    assert_eq!(goals.tag(EntityId(10)), None, "released ships carry no goal kind");
    // The squad of both takes the next goal whole, and hands both back again once it is done.
    goals.match_ships(&cx);
    let next = goals.executions().last().unwrap().clone();
    assert_eq!(next.ships, vec![EntityId(10), EntityId(11)]);
    assert_eq!(goals.tag(EntityId(11)), Some(GoalKind::Explore));
    map.mark_explored(next.to);
    map.update(&[], &[], false, Fixed::ZERO);
    let cx = Ctx { map: &map, plan: &p, sight: &sight, clock: 0 };
    goals.plan(&cx);
    goals.plan(&cx);
    assert_eq!(goals.squads().collect::<Vec<_>>(), vec![&[EntityId(10), EntityId(11)][..]], "again one squad of both");
}

#[test]
fn matching_falls_on_five_steps_from_five_times_the_team_number() {
    let step = |s: u64| s * AI_STEP_TICKS;
    let me = PlayerId(0);
    assert!(!matching_due(step(4), 100, me));
    assert!((5..10).all(|s| matching_due(step(s), 100, me)));
    assert!(!matching_due(step(10), 100, me) && matching_due(step(105), 100, me));
    assert!(!matching_due(step(5) + 1, 100, me), "first tick of a step only");
    assert!((10..15).all(|s| matching_due(step(s), 100, PlayerId(1))));
    // A period too short to reach the window never matches.
    assert!((0..100).all(|s| !matching_due(step(s), 5, me)));
}

// --- the controller ---

const ME: PlayerId = PlayerId(0);
const FOE: PlayerId = PlayerId(1);

fn content(profile: Profile) -> Arc<ContentDb> {
    content_with_goal_cells(profile, 2000)
}

fn content_with_goal_cells(profile: Profile, goal_width: i64) -> Arc<ContentDb> {
    let fake = sta_content::fake::db();
    let mut b = ContentDb::builder().profile(profile);
    for w in fake.weapons() {
        b = b.weapon(w.clone());
    }
    for u in fake.units() {
        let mut u = u.clone();
        if u.odf == "fx_frigate" {
            let mut round = u.clone();
            round.odf = "fx_round".into();
            round.stats.collision_radius = Some(n(2));
            b = b.unit(round);
        }
        u.attack_power = Some(n(2));
        if u.odf == "fx_station" {
            u.is_starbase = true;
        }
        b = b.unit(u);
    }
    let settings = Settings {
        threat_map_resolution: Some(2000), relaxation_coefficient: Some(Fixed::ZERO), relaxation_cycles: Some(0),
        death_map_resolution: Some(2000), empire_map_resolution: Some(2000), exploration_map_resolution: Some(2000),
        goal_map_resolution: Some(goal_width),
    };
    Arc::new(b.build().unwrap().with_strategic_map(settings))
}

fn controller(db: &Arc<ContentDb>, text: &str) -> SkirmishController {
    let mut map = MapDef::empty();
    map.bounds = BOUNDS;
    let cfg = SkirmishConfig {
        player: ME, race: "fx".into(), content: Arc::clone(db), home: at(-3000, -3000), enemy_starts: vec![at(3000, 3000)],
        nodes: Vec::new(), map: Some(Arc::new(map)), seed: 3, params: Params::with_plan(plan(text)),
    };
    SkirmishController::with_period(cfg, PERIOD)
}

fn view(db: &ContentDb, clock: u64, units: &[(u32, PlayerId, &str, Vec3)]) -> WorldView {
    let unit = |&(id, owner, def, pos): &(u32, PlayerId, &str, Vec3)| UnitView {
        id: EntityId(id), def: db.key(def).unwrap(), owner, pos, heading: (Fixed::ONE, Fixed::ZERO), speed: Fixed::ZERO,
        hull: [n(300); 2], shields: [[n(150); 2]; 4], crew: None, energy: None, autonomy: None,
        flags: UnitFlags::SELECTABLE, progress: None,
    };
    let player = |id: PlayerId, other: PlayerId| PlayerView {
        crew: None, id, team: TeamId(id.0), resources: vec![Fixed::ZERO; 4], officers: [Fixed::ZERO; 2], eliminated: false,
        relations: vec![(other, Relation::Enemy)],
    };
    WorldView {
        tick: clock,
        clock,
        units: units.iter().map(unit).collect(),
        players: vec![player(ME, FOE), player(FOE, ME)],
        ..WorldView::default()
    }
}

#[test]
fn own_craft_become_agents_freighters_escort_goals_and_taken_over_units_neither() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let db = content(profile);
        let mut ai = controller(&db, "");
        let cells = ai.goals().unwrap().goals().count();
        assert_eq!(cells, 4 * 4 * 5, "{profile:?}");
        let mut units = vec![(1, ME, "fx_frigate", at(-3000, -3000)), (2, ME, "fx_miner", at(-3000, -3000)),
            (3, ME, "fx_station", at(-3000, -3000)), (4, FOE, "fx_frigate", at(3000, 3000)),
            (5, ME, "fx_round", at(-3000, -3000))];
        ai.think(&view(&db, 1, &units), &[], &mut Vec::new());
        // The foe's frigate comes over to the seat: no agent.
        units[3].1 = ME;
        ai.think(&view(&db, 2, &units), &[], &mut Vec::new());
        let goals = ai.goals().unwrap();
        let escorts: Vec<Option<EntityId>> = goals.goals().filter(|(_, g)| g.kind == GoalKind::Escort).map(|(_, g)| g.escorted).collect();
        assert_eq!(escorts, vec![Some(EntityId(2))], "{profile:?}");
        let mut agents: Vec<EntityId> = goals.fresh_squads.iter().flat_map(|q| q.ships.clone()).collect();
        agents.sort();
        // Roots leaves out a class whose radius float has a zero low byte.
        let expected = if profile == Profile::Fo4 { vec![EntityId(1)] } else { vec![EntityId(1), EntityId(5)] };
        assert_eq!(agents, expected, "{profile:?}: the starbase and the taken-over frigate are no agents");
    }
    for profile in [Profile::Sta1Classic, Profile::Native] {
        assert!(controller(&content(profile), "").goals().is_none(), "{profile:?}");
    }
}

#[test]
fn an_escort_goal_goes_with_its_craft() {
    let db = content(Profile::Sta2Classic);
    let mut ai = controller(&db, &format!("int escort_priority = 5;\nint min_escort_force = 1;\n{}", limits(1000, 1000)));
    let slot = AI_STEP_TICKS;
    let units = [(1, ME, "fx_frigate", at(-3000, -3000)), (2, ME, "fx_miner", at(-3000, -3000))];
    ai.think(&view(&db, slot, &units), &[], &mut Vec::new());
    let escort = |ai: &SkirmishController| ai.goals().unwrap().goals().find(|(_, g)| g.kind == GoalKind::Escort).map(|(id, _)| id);
    let id = escort(&ai).unwrap();
    assert!(ai.goals().unwrap().kept().any(|g| g == id));
    // Matching: the frigate joins at once (escorts go with any ships).
    for clock in slot + 1..=10 * AI_STEP_TICKS {
        ai.think(&view(&db, clock, &units), &[], &mut Vec::new());
    }
    let carried = ai.goals().unwrap().executions();
    assert_eq!((carried[0].goal, carried[0].escorted, carried[0].ships.clone()), (id, Some(EntityId(2)), vec![EntityId(1)]));
    // The freighter is gone: the goal goes at the next planning pass.
    ai.think(&view(&db, 101 * AI_STEP_TICKS, &units[..1]), &[], &mut Vec::new());
    assert_eq!(escort(&ai), None);
}

#[test]
fn saved_goals_restore_and_continue_as_before() {
    let db = content(Profile::Fo3);
    let text = format!("{EXPLORE}int min_exploration_force = 1;\n{}", limits(1000, 1000));
    let mut ai = controller(&db, &text);
    let units = [(1, ME, "fx_frigate", at(-3000, -3000)), (2, ME, "fx_frigate", at(-2500, -3000)),
        (3, FOE, "fx_frigate", at(3000, 3000))];
    for clock in 0..=7 * AI_STEP_TICKS {
        ai.think(&view(&db, clock, &units), &[], &mut Vec::new());
    }
    assert!(!ai.goals().unwrap().executions().is_empty(), "something was carried out before the save");
    let saved = ai.save_state().unwrap();
    let mut restored = controller(&db, &text);
    restored.restore_state(&saved).unwrap();
    assert_eq!(restored.goals(), ai.goals());
    for clock in 7 * AI_STEP_TICKS + 1..=210 * AI_STEP_TICKS {
        let v = view(&db, clock, &units);
        ai.think(&v, &[], &mut Vec::new());
        restored.think(&v, &[], &mut Vec::new());
    }
    assert_eq!(restored.goals(), ai.goals());
}

#[test]
fn a_version_7_record_restores_with_fresh_goals_and_a_record_whose_grid_does_not_fit_is_refused() {
    let db = content(Profile::Sta2Classic);
    let text = format!("{EXPLORE}int min_exploration_force = 1;\n{}", limits(1000, 1000));
    let mut ai = controller(&db, &text);
    let units = [(1, ME, "fx_frigate", at(-3000, -3000)), (2, ME, "fx_frigate", at(-2500, -3000)),
        (3, FOE, "fx_frigate", at(3000, 3000))];
    for clock in 0..=7 * AI_STEP_TICKS {
        ai.think(&view(&db, clock, &units), &[], &mut Vec::new());
    }
    let fresh = controller(&db, &text);
    assert_ne!(ai.goals(), fresh.goals(), "the goals moved on before the save");
    let saved = ai.save_state().unwrap();
    // A version 7 record ends with the strategic map: no goals, no fleets.
    let tail = postcard::to_allocvec(&ai.goals).unwrap().len() + postcard::to_allocvec(&ai.fleets).unwrap().len();
    let mut old = saved.clone();
    old.data.truncate(old.data.len() - tail);
    old.version = 7;
    let mut restored = controller(&db, &text);
    restored.restore_state(&old).unwrap();
    assert_eq!(restored.goals(), fresh.goals(), "fresh goals");
    assert_eq!(restored.fleets(), fresh.fleets(), "fresh fleets");
    assert_eq!(restored.strategic_map(), ai.strategic_map(), "the map is kept");
    // Another goal cell width: the saved goals do not fit, and the record is refused.
    let other = content_with_goal_cells(Profile::Sta2Classic, 1000);
    let err = controller(&other, &text).restore_state(&saved).unwrap_err();
    assert!(err.contains("goals do not fit"), "{err}");
}

/// Stock Armada II, Fleet Operations 3 and 4, Roots: a ship that carries the mark of a repair trip takes no new goal,
/// also when it is no longer on its way to the yard.
#[test]
fn a_ship_with_the_mark_of_a_repair_trip_takes_no_goal() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let db = content(profile);
        let ai = controller(&db, "");
        let mut v = view(&db, 1, &[(1, ME, "fx_frigate", at(0, 0)), (2, ME, "fx_frigate", at(0, 100))]);
        v.trip_marked = vec![EntityId(2)];
        let sight = ai.sight(&v);
        assert!(sight[&EntityId(1)].free, "{profile:?}");
        assert!(!sight[&EntityId(2)].free, "{profile:?}");
    }
}
