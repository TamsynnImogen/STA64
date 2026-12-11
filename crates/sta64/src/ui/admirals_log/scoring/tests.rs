//! Invented weights and counts throughout; none of the engine's own or any install's values.

use super::*;

fn cfg(text: &str) -> Weights {
    Weights::from_cfg(&CfgH::parse(text))
}

fn facts() -> Facts {
    Facts { race: "fx".into(), ..Facts::default() }
}

#[test]
fn a_missing_key_keeps_the_built_in_and_a_defined_one_replaces_it() {
    let w = cfg("float cfgShipsKilled = 7;\nint cfgShipsLost = -3;\nfloat cfgWINNERS_BONUS = 2.5;");
    assert_eq!(w.get(W::ShipsKilled), 7.0);
    assert_eq!(w.get(W::ShipsLost), -3.0);
    assert_eq!(w.get(W::WinnersBonus), 2.5);
    assert_eq!(w.get(W::ShipsBuilt), f64::from(TABLE[W::ShipsBuilt as usize].1));
    assert_eq!(Weights::builtin().get(W::WinnersBonus), 0.0);
    assert!(TABLE.iter().take(21).all(|&(_, v)| v != 0.0), "every scored weight has a nonzero built-in");
}

#[test]
fn a_wrong_typed_key_keeps_the_built_in() {
    let w = cfg("string cfgShipsKilled = \"many\";\nfloat cfgShipsBuilt = nan;\nfloat cfgStationsKilled = inf;");
    for key in [W::ShipsKilled, W::ShipsBuilt, W::StationsKilled] {
        assert_eq!(w.get(key), f64::from(Weights::builtin().0[key as usize]));
    }
}

#[test]
fn names_are_case_sensitive() {
    let w = cfg("float cfgshipskilled = 7;\nfloat CFGSHIPSKILLED = 7;");
    assert_eq!(w.get(W::ShipsKilled), f64::from(TABLE[0].1));
}

#[test]
fn the_unread_keys_are_not_weights() {
    for key in ["cfgCrewEnlisted", "cfgCrewAssigned", "cfgCrewLost", "cfgTradeStations", "cfgCargoShips", "cfgShipsSent", "cfgShipsReceived"] {
        assert!(TABLE.iter().all(|&(k, _)| k != key), "{key}");
    }
}

#[test]
fn amounts_are_cut_before_weighting_and_columns_toward_zero() {
    // 2.9 gathered counts as 2 before the weight 1.5.
    let w = cfg(&(zero_weights() + "float cfgDilithiumGathered = 1.5;"));
    let mut f = facts();
    f.gathered[0] = 2.9;
    let mut carried = 0;
    assert_eq!(score(&w, &f, &mut carried).economy, 3);
    // A negative column is cut toward zero as well: -0.4 * 3 = -1.2 becomes -1, -0.5 becomes 0.
    assert_eq!(column(0, &[(3.0, -0.4)]), -1);
    assert_eq!(column(0, &[(1.0, -0.5)]), 0);
    // The running total is whole before the next column adds to it.
    assert_eq!(column(column(0, &[(1.0, 0.9)]), &[(1.0, 0.9)]), 0);
}

fn zero_weights() -> String {
    TABLE.iter().map(|(key, _)| format!("float {key} = 0;\n")).collect()
}

#[test]
fn military_adds_ships_stations_and_planets_with_signed_weights() {
    let text = zero_weights() + "float cfgShipsKilled = 10;\nfloat cfgShipsLost = -3;\nfloat cfgShipsBuilt = 2;\n\
        float cfgStationsKilled = 100;\nfloat cfgStationsLost = -40;\nfloat cfgStationsBuilt = 20;\n\
        float cfgPlanetsColonized = 1000;\nfloat cfgPlanetsLost = -250;";
    // The later definition of a name wins in this reader; the zero lines come first.
    let w = cfg(&text);
    let mut f = facts();
    f.ships = Counts { killed: 4, lost: 5, built: 6 };
    f.stations = Counts { killed: 1, lost: 2, built: 3 };
    f.colonized = 2;
    f.planets_lost = 1;
    let ships = 40 - 15 + 12;
    let stations = 100 - 80 + 60;
    assert_eq!(military(&w, &f), ships + stations + 2000 - 250);
}

#[test]
fn the_biomatter_race_scores_biomatter_and_not_metal() {
    let text = zero_weights() + "float cfgMetalGathered = 50;\nfloat cfgBiomatterGathered = 3;\nfloat cfgBiomatterSpent = 2;\nfloat cfgDilithiumGathered = 9;";
    let w = cfg(&text);
    let mut f = facts();
    f.race = "SPECIES8472".into();
    f.gathered = [10.0, 10.0, 10.0, 7.0];
    f.spent[3] = 5.0;
    assert!(f.biomatter_race());
    let mut carried = 0;
    assert_eq!(score(&w, &f, &mut carried).economy, 7 * 3 + 5 * 2);
    // Another race of the same data uses the dilithium and metal weights instead.
    f.race = "fx".into();
    let mut carried = 0;
    assert_eq!(score(&w, &f, &mut carried).economy, 10 * 9 + 10 * 50);
}

#[test]
fn the_biomatter_race_total_is_never_reset_and_grows_with_each_log() {
    let w = cfg(&(zero_weights() + "float cfgBiomatterGathered = 3;"));
    let mut f = facts();
    f.race = "species8472".into();
    f.gathered[3] = 4.0;
    let mut carried = 0;
    assert_eq!(score(&w, &f, &mut carried).economy, 12);
    assert_eq!(score(&w, &f, &mut carried).economy, 24);
    // A seat of another race resets the slot.
    f.race = "fx".into();
    assert_eq!(score(&w, &f, &mut carried).economy, 0);
}

#[test]
fn the_crew_weights_never_score() {
    let w = cfg(&(zero_weights() + "float cfgCrewEnlisted = 99;\nfloat cfgCrewAssigned = 99;\nfloat cfgCrewLost = 99;\nfloat cfgTradeStations = 99;"));
    let mut carried = 0;
    assert_eq!(score(&w, &facts(), &mut carried), Score::default());
}

#[test]
fn the_winners_bonus_goes_to_winners_only_and_science_is_pods_times_the_factor() {
    let w = cfg(&(zero_weights() + "float cfgWINNERS_BONUS = 700;"));
    let mut f = facts();
    f.pods = 3.0;
    let mut carried = 0;
    let loser = score(&w, &f, &mut carried);
    assert_eq!((loser.game_points, loser.science, loser.total), (0, 300, 300));
    f.winner = true;
    let winner = score(&w, &f, &mut carried);
    assert_eq!((winner.game_points, winner.total), (700, 1000));
}

#[test]
fn the_total_sums_the_points_military_economy_and_science() {
    let w = cfg(&(zero_weights() + "float cfgShipsKilled = 5;\nfloat cfgTradeProfit = 2;\nfloat cfgWINNERS_BONUS = 10;"));
    let mut f = facts();
    f.winner = true;
    f.ships.killed = 3;
    f.trade_profit = 4.0;
    f.pods = 1.0;
    let mut carried = 0;
    let s = score(&w, &f, &mut carried);
    assert_eq!(s, Score { military: 15, economy: 8, game_points: 10, science: 100, total: 133 });
}
