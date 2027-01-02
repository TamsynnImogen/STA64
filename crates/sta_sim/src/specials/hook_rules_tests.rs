//! What each game gets. What a rule does in a running match is tested beside the code that asks for it.

use sta_content::Profile::{self, *};

use super::*;

/// The games that pass `test`, in the order of [`Profile::ALL`].
fn games(test: impl Fn(Profile) -> bool) -> Vec<Profile> {
    Profile::ALL.into_iter().filter(|&p| test(p)).collect()
}

const FLEET_OPS_HOOKS: [Profile; 3] = [Fo4, FleetOps4, Fo3];

#[test]
fn only_the_hooks_games_get_what_the_hooks_add() {
    assert_eq!(games(has_the_hooks_weapons), FLEET_OPS_HOOKS);
    assert_eq!(games(has_an_effect_bar), FLEET_OPS_HOOKS);
    assert_eq!(games(a_taken_craft_is_invulnerable), FLEET_OPS_HOOKS);
    assert_eq!(games(an_outage_switches_off_once), FLEET_OPS_HOOKS);
}

#[test]
fn only_roots_has_a_value_for_every_effect() {
    assert_eq!(games(|p| every_effect_value(p).is_some()), [Fo4]);
}
