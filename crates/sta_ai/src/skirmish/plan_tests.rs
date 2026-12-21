use super::*;

fn aip(text: &str) -> Aip {
    Aip::parse("invented.aip", text).0
}

#[test]
fn a_plan_without_files_holds_the_initial_values() {
    let plan = Plan::new(None);
    let v = plan.values();
    assert_eq!(v.recompute_strategy_period, INITIAL_RECOMPUTE_PERIOD);
    assert_eq!((v.attack_troops_priority, v.patrol_one_in_n, v.max_matching_force_ratio), (0, 0, Fixed::ZERO));
    assert_eq!((v.max_eval, v.max_exec), ([NO_LIMIT; 6], [NO_LIMIT; 6]));
    for kind in GoalKind::ALL {
        assert!(plan.may_evaluate(kind, 1_000_000), "{kind:?}: no evaluation limit");
        assert!(!plan.may_execute(kind, 0), "{kind:?}: the execution limit has no unlimited value");
    }
}

#[test]
fn the_base_plan_fills_every_key_it_defines() {
    let base = aip("int attack_troops_priority = 7;\ndouble fleetAIRatio = 0.25;\nint recompute_strategy_period = 33;\n\
                    int MAX_EXEC_EXPLORE = 2;\n");
    let plan = Plan::new(Some(&base));
    let v = plan.values();
    assert_eq!((v.attack_troops_priority, v.fleet_ai_ratio, v.recompute_strategy_period), (7, Fixed::from_f64(0.25), 33));
    assert_eq!(v.max_exec[GoalKind::Explore.index()], 2);
    assert_eq!(v.defend_priority, 0, "a key the base leaves out keeps its initial value");
}

#[test]
fn a_loaded_file_changes_only_the_keys_it_defines() {
    let base = aip("int defend_priority = 4;\nint resource_priority = 5;\ndouble threatModifier = 0.5;\n");
    let mut plan = Plan::new(Some(&base));
    plan.load(&aip("int defend_priority = 40;\n"));
    plan.load(&aip("int resource_priority = 50;\n"));
    let v = plan.values();
    assert_eq!((v.defend_priority, v.resource_priority), (40, 50), "the first file's value survives the second");
    assert_eq!(v.threat_modifier, Fixed::from_f64(0.5), "the base plan's value stays where no file sets the key");
    // A file that includes another defines what the other defines (textual include).
    let mut files = std::collections::BTreeMap::from([
        ("outer.aip", "#include \"inner.aip\"\nint escort_priority = 9;\n"),
        ("inner.aip", "int defend_priority = 3;\n"),
    ]);
    let (outer, _) = Aip::load("outer.aip", &mut |n| files.remove(n).map(str::to_owned));
    plan.load(&outer);
    assert_eq!((plan.values().defend_priority, plan.values().escort_priority), (3, 9));
    assert_eq!(plan.restarted().values().defend_priority, 4, "restarting goes back to the base plan");
}

#[test]
fn any_limit_but_the_no_limit_value_at_or_below_the_count_stops_a_goal_kind() {
    let base = aip("int MAX_EVAL_ATTACK = 3;\nint MAX_EXEC_ATTACK = 2;\n");
    let mut plan = Plan::new(Some(&base));
    assert!(plan.may_evaluate(GoalKind::Attack, 2) && !plan.may_evaluate(GoalKind::Attack, 3));
    assert!(plan.may_execute(GoalKind::Attack, 1) && !plan.may_execute(GoalKind::Attack, 2));
    // A negative evaluation limit other than the no-limit value: the kind is never evaluated.
    plan.load(&aip("int MAX_EVAL_ATTACK = -7;\n"));
    assert!(!plan.may_evaluate(GoalKind::Attack, 0));
    plan.load(&aip("int MAX_EVAL_ATTACK = 0;\n"));
    assert!(!plan.may_evaluate(GoalKind::Attack, 0));
    // The no-limit value is not copied into the team: its limit stays.
    plan.load(&aip(&format!("int MAX_EVAL_ATTACK = {NO_LIMIT};\nint MAX_EXEC_ATTACK = {NO_LIMIT};\n")));
    assert_eq!(plan.values().max_eval[GoalKind::Attack.index()], 0);
    assert!(plan.may_execute(GoalKind::Attack, 1), "the execution limit stays at the base plan's");
    // Other kinds keep the initial no-limit evaluation.
    assert!(plan.may_evaluate(GoalKind::Defend, 1_000));
}

#[test]
fn the_evaluation_limit_is_raised_to_the_execution_limit_after_each_load() {
    let base = aip("int MAX_EVAL_DEFEND = 4;\nint MAX_EXEC_DEFEND = 6;\nint MAX_EVAL_ESCORT = 4;\nint MAX_EXEC_ESCORT = 1;\n");
    let mut plan = Plan::new(Some(&base));
    assert_eq!(plan.values().max_eval[GoalKind::Defend.index()], 6, "the base plan is tidied too");
    // Both set: the file's execution limit wins.
    plan.load(&aip("int MAX_EVAL_ESCORT = 2;\nint MAX_EXEC_ESCORT = 5;\n"));
    assert_eq!(plan.values().max_eval[GoalKind::Escort.index()], 5);
    // Only the execution limit set: the cached plan raises its evaluation limit, but the team
    // takes only what the file defines.
    let mut plan = Plan::new(Some(&base));
    plan.load(&aip("int MAX_EXEC_ESCORT = 9;\n"));
    assert_eq!((plan.values().max_eval[GoalKind::Escort.index()], plan.values().max_exec[GoalKind::Escort.index()]), (4, 9));
    // Only the evaluation limit set, below the base plan's execution limit: raised to it.
    plan.load(&aip("int MAX_EVAL_DEFEND = 1;\n"));
    assert_eq!(plan.values().max_eval[GoalKind::Defend.index()], 6);
    // Both negative: the lower one wins.
    plan.load(&aip("int MAX_EVAL_RESOURCE = -2;\nint MAX_EXEC_RESOURCE = -5;\n"));
    assert_eq!(plan.values().max_eval[GoalKind::Resource.index()], -5);
}

#[test]
fn the_planet_threat_bonus_follows_the_base_plan_not_the_file() {
    let mut plan = Plan::new(Some(&aip("int defend_priority = 1;\n")));
    plan.load(&aip("int planetThreatBonus = 40;\n"));
    assert_eq!(plan.values().planet_threat_bonus, 0, "a base plan without the key keeps it out of the team");
    let mut plan = Plan::new(Some(&aip("int planetThreatBonus = 3;\n")));
    assert_eq!(plan.values().planet_threat_bonus, 3);
    plan.load(&aip("int planetThreatBonus = 40;\n"));
    assert_eq!(plan.values().planet_threat_bonus, 40);
    plan.load(&aip("int defend_priority = 2;\n"));
    assert_eq!(plan.values().planet_threat_bonus, 3, "copied whether or not the file sets it");
}

#[test]
fn whole_number_keys_are_thirty_two_bits_and_fractions_do_not_set_them() {
    let mut plan = Plan::new(None);
    plan.load(&aip("int attack_troops_priority = 99999999999;\nint defend_priority = 2.5;\nint relaxation_cycles = 4;\n"));
    let v = plan.values();
    assert_eq!((v.attack_troops_priority, v.defend_priority), (i32::MAX, 0));
    assert_eq!(v.relaxation_cycles, 4, "stored though no map reads it");
}

#[test]
fn map_settings_the_file_lacks_take_the_engines_missing_value() {
    let none = MapConfig::from_content(&StrategicMap::default());
    assert_eq!(
        [none.threat_resolution, none.death_resolution, none.empire_resolution, none.exploration_resolution, none.goal_resolution, none.relaxation_cycles],
        [-1; 6],
    );
    assert_eq!(none.relaxation_coefficient, Fixed::from_int(-1));
    let (map, _) = StrategicMap::parse(
        "#define threat_map_resolution 410\n#define death_map_resolution 420\n#define empire_map_resolution 430\n\
         #define exploration_map_resolution 440\n#define goal_map_resolution 450\n\
         double relaxation_coefficient = 0.375;\nint relaxation_cycles = 3;\n",
    );
    assert_eq!(MapConfig::from_content(&map), MapConfig {
        threat_resolution: 410,
        death_resolution: 420,
        empire_resolution: 430,
        exploration_resolution: 440,
        goal_resolution: 450,
        relaxation_coefficient: Fixed::from_f64(0.375),
        relaxation_cycles: 3,
    });
}
