//! What each game gets. What a rule does in a running match is tested beside the code that asks for it.

use sta_content::Profile::{self, *};

use super::*;

/// The games that pass `test`, in the order of [`Profile::ALL`].
fn games(test: impl Fn(Profile) -> bool) -> Vec<Profile> {
    Profile::ALL.into_iter().filter(|&p| test(p)).collect()
}

#[test]
fn each_game_gets_what_its_computer_craft_do_at_red() {
    let at_red = |rule| games(|p| ComputerAtRed::of(p) == rule);
    assert_eq!(at_red(ComputerAtRed::Nothing), [Native]);
    assert_eq!(at_red(ComputerAtRed::Engages), [Sta1Classic]);
    assert_eq!(at_red(ComputerAtRed::Pursues), [FleetOps4, Fo3, Sta2Classic]);
    assert_eq!(at_red(ComputerAtRed::PursuesCloakedToo), [Fo4]);
}

#[test]
fn only_armada_one_ties_these_to_the_alert() {
    assert_eq!(games(a_lower_alert_ends_the_attack), [Sta1Classic]);
    assert_eq!(games(idle_green_craft_flee), [Sta1Classic]);
    assert_eq!(games(a_guard_order_sets_red), [Sta1Classic]);
    assert_eq!(games(a_wary_unit_returns_fire_only), [Sta1Classic]);
}

#[test]
fn the_armada_two_family_forgets_the_ordered_target_on_an_alert_order() {
    assert_eq!(games(an_alert_order_forgets_the_ordered_target), [Fo4, FleetOps4, Fo3, Sta2Classic]);
}
