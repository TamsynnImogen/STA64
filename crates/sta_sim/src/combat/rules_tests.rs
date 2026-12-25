//! What each game gets. What a rule does in a running match is tested beside the code that asks for it.

use sta_content::Profile::{self, *};

use super::flight;
use super::rules::*;

/// The games that pass `test`, in the order of [`Profile::ALL`].
fn games(test: impl Fn(Profile) -> bool) -> Vec<Profile> {
    Profile::ALL.into_iter().filter(|&p| test(p)).collect()
}

const ARMADA_2_FAMILY: [Profile; 4] = [Fo4, FleetOps4, Fo3, Sta2Classic];

#[test]
fn every_original_flies_its_torpedoes_by_the_missile_routine() {
    assert_eq!(games(flight::stock), [Fo4, FleetOps4, Fo3, Sta2Classic, Sta1Classic]);
}

#[test]
fn each_game_gets_its_shot_origin() {
    assert_eq!(games(|p| ShotOrigin::of(p) == ShotOrigin::ClearNode), ARMADA_2_FAMILY);
}

#[test]
fn each_game_gets_its_hit_roll() {
    let roll = |test: fn(&HitRollRules) -> bool| games(|p| test(HitRollRules::of(p)));
    assert_eq!(roll(|r| r.speed == SpeedShare::OfCombatSpeed), ARMADA_2_FAMILY);
    assert_eq!(roll(|r| r.reads_hit_chance_mod), [Fo4]);
}

#[test]
fn each_game_gets_its_transporter() {
    assert_eq!(games(|p| Transporter::of(p) == Transporter::RacesOnly), [Sta1Classic]);
    assert_eq!(games(captured_starbase_shares_its_sight), ARMADA_2_FAMILY);
}

#[test]
fn each_game_gets_its_objects_without_a_controller() {
    let objects = |rule| games(|p| OrdersWithoutController::of(p) == rule);
    assert_eq!(objects(OrdersWithoutController::Taken), [Native]);
    assert_eq!(objects(OrdersWithoutController::Refused), [Sta1Classic]);
    assert_eq!(objects(OrdersWithoutController::OnlyAScriptsCloak), ARMADA_2_FAMILY);
}

#[test]
fn each_game_gets_its_dying_drift() {
    assert_eq!(games(|p| DyingDrift::of(p) == DyingDrift::KeepsSpeed), [Sta1Classic]);
}

#[test]
fn each_game_gets_its_shield_return() {
    let shields = |rule| games(|p| ShieldReturn::of(p) == rule);
    assert_eq!(shields(ShieldReturn::HealthPoolAtOnce), [Sta1Classic]);
    assert_eq!(shields(ShieldReturn::AfterShieldDelay), ARMADA_2_FAMILY);
    assert_eq!(shields(ShieldReturn::AfterFixedWait), [Native]);
}
