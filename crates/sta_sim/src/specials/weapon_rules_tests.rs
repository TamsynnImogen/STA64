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
fn each_game_gets_its_mine_flight() {
    let flies = |flight| games(|p| MineFlight::of(p) == flight);
    assert_eq!(flies(MineFlight::Plain), [Native]);
    assert_eq!(flies(MineFlight::PlainToALocation), FLEET_OPS_HOOKS);
    assert_eq!(flies(MineFlight::Turning), [Sta1Classic]);
    assert_eq!(flies(MineFlight::SpeedingUp), [Sta2Classic]);
    assert_eq!(games(|p| MineFlight::of(p).is_an_engines()), [Sta2Classic, Sta1Classic]);
}

#[test]
fn each_game_gets_its_drive_at_an_object() {
    let does = |drive| games(|p| DriveAtAnObject::of(p) == drive);
    assert_eq!(does(DriveAtAnObject::Refused), [Sta1Classic]);
    assert_eq!(does(DriveAtAnObject::JumpsToTheOrigin), [Sta2Classic]);
    assert_eq!(does(DriveAtAnObject::FollowsIt), [Native, Fo4, FleetOps4, Fo3]);
}

#[test]
fn each_game_gets_its_shots_and_beams() {
    assert_eq!(games(a_micro_drain_flies_its_own_way), ARMADA_2_FAMILY);
    assert_eq!(games(follows_artillery), [Fo4]);
    assert_eq!(games(|p| holding_beam_party_flight(p) > 0), [Fo4]);
    assert_eq!(games(a_tow_takes_the_crafts_motion), [Native, Fo4, FleetOps4, Fo3, Sta2Classic]);
}

#[test]
fn each_game_gets_its_orders_and_reloads() {
    assert_eq!(games(|p| ToggleOrders::of(p).taken_while_on), ARMADA_2_FAMILY);
    assert_eq!(games(|p| ToggleOrders::of(p).switch_off_waits_for_the_reload), ARMADA_2_FAMILY);
    assert_eq!(games(a_special_reloads_as_a_shot), ARMADA_2_FAMILY);
    assert_eq!(games(a_special_delays_point_defence), [Fo4]);
    assert_eq!(games(a_targetless_remodulation_takes_its_carrier), [Fo4]);
    assert_eq!(games(a_script_may_place_a_gate_off_the_map), [Sta1Classic]);
}

#[test]
fn each_game_gets_its_running_specials() {
    let affector = |test: fn(&AffectorRules) -> bool| games(|p| test(&AffectorRules::of(p)));
    assert_eq!(affector(|r| r.hurries_to_its_pulse), [Fo4]);
    assert_eq!(affector(|r| r.auto_off_mode.is_some()), [Fo4]);
    assert_eq!(affector(|r| !r.enhancer_skips.is_empty()), [Fo4]);
    assert_eq!(affector(|r| !r.scrambler_skips.is_empty()), [Fo4]);
    assert_eq!(games(a_zero_reflector_is_a_switch), [Fo4]);
    assert_eq!(games(a_negative_boost_speeds_building), [Fo4]);
    assert_eq!(games(stations_may_boost), ARMADA_2_FAMILY);
    assert_eq!(games(an_utritium_ball_is_scaled), [Sta1Classic]);
}

#[test]
fn an_explosions_kill_goes_by_blame_in_the_armada_2_family() {
    assert_eq!(games(|p| crate::combat::rules::explosion_credit(p).goes_by_blame), ARMADA_2_FAMILY);
}

#[test]
fn fields_and_storms_follow_each_game() {
    use crate::specials::rules::{a_new_storm_closes_others, every_storm_runs_its_life, repulsion_field_damages_stations};
    assert_eq!(games(|p| !repulsion_field_damages_stations(p)), ARMADA_2_FAMILY);
    assert_eq!(games(|p| !every_storm_runs_its_life(p)), [Sta1Classic]);
    assert_eq!(games(|p| !a_new_storm_closes_others(p)), [Sta1Classic]);
}
