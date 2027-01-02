//! What each game gets. What a rule does in a running match is tested beside the code that asks for it.

use sta_content::Profile::{self, *};

use super::*;

/// The games that pass `test`, in the order of [`Profile::ALL`].
fn games(test: impl Fn(Profile) -> bool) -> Vec<Profile> {
    Profile::ALL.into_iter().filter(|&p| test(p)).collect()
}

#[test]
fn each_engine_runs_its_own_planner() {
    assert_eq!(games(|p| Planner::of(p) == Planner::Plain), [Native]);
    assert_eq!(games(|p| Planner::of(p) == Planner::ArmadaOne), [Sta1Classic]);
    assert_eq!(games(|p| Planner::of(p) == Planner::Strategic), [Fo4, FleetOps4, Fo3, Sta2Classic]);
}

#[test]
fn the_hooks_and_roots_change_the_strategic_planner() {
    assert_eq!(games(has_the_hooks_planner_changes), [Fo4, FleetOps4, Fo3]);
    assert_eq!(games(|p| Tuning::of(p) == Tuning::Roots), [Fo4]);
    assert_eq!(games(scuttles_the_unfit), [FleetOps4, Fo3, Sta2Classic]);
}

#[test]
fn the_armada_two_family_takes_its_freighters_from_the_build_list() {
    assert_eq!(games(lists_its_freighters), [Fo4, FleetOps4, Fo3, Sta2Classic]);
}

#[test]
fn the_armada_two_family_flags_the_computers_special_forces() {
    assert_eq!(games(flags_its_special_forces), [Fo4, FleetOps4, Fo3, Sta2Classic]);
}

#[test]
fn the_armada_two_familys_scripts_order_after_the_computer_player() {
    assert_eq!(games(a_scripts_order_stands), [Fo4, FleetOps4, Fo3, Sta2Classic]);
}
