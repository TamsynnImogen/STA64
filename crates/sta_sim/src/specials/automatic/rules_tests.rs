//! What each game gets. What a rule does in a running match is tested beside the code that asks for it.

use sta_content::Profile::{self, *};

use super::*;

/// The games that pass `test`, in the order of [`Profile::ALL`].
fn games(test: impl Fn(Profile) -> bool) -> Vec<Profile> {
    Profile::ALL.into_iter().filter(|&p| test(p)).collect()
}

const ARMADA_2_FAMILY: [Profile; 4] = [Fo4, FleetOps4, Fo3, Sta2Classic];
const FLEET_OPS_HOOKS: [Profile; 3] = [Fo4, FleetOps4, Fo3];

#[test]
fn each_game_gets_its_choice() {
    assert_eq!(games(|p| Choice::of(p) == Choice::None), [Native]);
    assert_eq!(games(|p| Choice::of(p) == Choice::Armada1), [Sta1Classic]);
    assert_eq!(games(|p| Choice::of(p) == Choice::Armada2), ARMADA_2_FAMILY);
}

#[test]
fn each_game_gets_who_chooses() {
    assert_eq!(games(|p| !not_in_use_classes(p).is_empty()), FLEET_OPS_HOOKS);
    assert_eq!(games(every_idle_station_chooses), FLEET_OPS_HOOKS);
    assert_eq!(games(the_weakest_ally_is_uncloaked_and_shielded), [Fo4]);
}

#[test]
fn each_game_gets_its_scores() {
    assert_eq!(games(scores_damage_specials), ARMADA_2_FAMILY);
    assert_eq!(games(enemy_special_asks_centre_reach), ARMADA_2_FAMILY);
    assert_eq!(games(a_targetless_remodulation_scores_its_caster), [Fo4]);
    assert_eq!(games(|p| growing_field_power_weight(p) == Fixed::from_f64(0.2)), [Fo4]);
    assert_eq!(games(|p| growing_field_power_weight(p) == Fixed::from_f64(0.1)), [Native, FleetOps4, Fo3, Sta2Classic, Sta1Classic]);

    let holding = |test: fn(HoldingBeamScore) -> bool| games(|p| test(HoldingBeamScore::of(p)));
    assert_eq!(holding(|s| s == HoldingBeamScore::TargetsWorth), [Native, Fo3, Sta2Classic, Sta1Classic]);
    assert_eq!(holding(|s| matches!(s, HoldingBeamScore::PartyAgainstCrew { for_a_human: Some(_) })), [FleetOps4]);
    assert_eq!(holding(|s| s == HoldingBeamScore::PartyAgainstCrew { for_a_human: None }), [Fo4]);
}

#[test]
fn each_game_gets_its_point_defence_choice() {
    let scores = |score| games(|p| point_defence_score(p) == score);
    assert_eq!(scores(PointDefenceScore::NotChosen), [Native]);
    assert_eq!(scores(PointDefenceScore::HitOrEnemyPower), [Sta1Classic]);
    assert_eq!(scores(PointDefenceScore::DrawnAfterHit), ARMADA_2_FAMILY);
    assert_eq!(games(free_ordnance_defence_always_on), [Fo4]);
}
