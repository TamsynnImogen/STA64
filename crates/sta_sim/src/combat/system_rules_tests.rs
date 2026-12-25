//! What each game gets. What a rule does in a running match is tested beside the code that asks for it.

use sta_content::Profile::{self, *};

use super::*;

/// The games that pass `test`, in the order of [`Profile::ALL`].
fn games(test: impl Fn(Profile) -> bool) -> Vec<Profile> {
    Profile::ALL.into_iter().filter(|&p| test(p)).collect()
}

const ARMADA_2_FAMILY: [Profile; 4] = [Fo4, FleetOps4, Fo3, Sta2Classic];

#[test]
fn the_armada_2_family_shares_its_system_rules() {
    assert_eq!(games(|p| Regeneration::of(p) == Regeneration::HullAndShields), ARMADA_2_FAMILY);
    assert_eq!(games(|p| ScriptSystemDamage::of(p) == ScriptSystemDamage::AsAHit), ARMADA_2_FAMILY);
    assert_eq!(games(|p| SystemSwitch::of(p) == SystemSwitch::OnlineAndPermanent), ARMADA_2_FAMILY);
}

#[test]
fn armada_1_mends_and_drains_its_own_way() {
    assert_eq!(games(the_first_mended_point_revives), [Native, Fo4, FleetOps4, Fo3, Sta2Classic]);
    assert_eq!(games(life_support_drains_at_a_zero_rate), [Native, Sta1Classic]);
}
