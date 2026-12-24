//! What each game gets. What a rule does in a running match is tested beside the code that asks for it.

use sta_content::Profile::{self, *};

use super::rules::*;

/// The games that pass `test`, in the order of [`Profile::ALL`].
fn games(test: impl Fn(Profile) -> bool) -> Vec<Profile> {
    Profile::ALL.into_iter().filter(|&p| test(p)).collect()
}

const ARMADA_2_FAMILY: [Profile; 4] = [Fo4, FleetOps4, Fo3, Sta2Classic];

#[test]
fn each_game_gets_its_build_crew() {
    let crew = |test: fn(&BuildCrewRules) -> bool| games(|p| test(BuildCrewRules::of(p)));
    assert_eq!(crew(|r| r.charge == CrewCharge::WholeCrewCost), ARMADA_2_FAMILY);
    assert_eq!(crew(|r| r.charge == CrewCharge::OfficerQuartersOnly), [Native, Sta1Classic]);
    assert_eq!(crew(|r| r.refund_stops_at_capacity), ARMADA_2_FAMILY);
}

#[test]
fn each_game_gets_its_launch() {
    let launch = |test: fn(&LaunchRules) -> bool| games(|p| test(LaunchRules::of(p)));
    assert_eq!(launch(|r| r.way_out == WayOut::OnYardLevel), [Native]);
    assert_eq!(launch(|r| r.way_out == WayOut::FromNodeToYardLevel), [Sta1Classic]);
    assert_eq!(launch(|r| r.way_out == WayOut::AlongNodeAxis), ARMADA_2_FAMILY);
    assert_eq!(launch(|r| r.guided_out), [Fo4, FleetOps4, Fo3, Sta2Classic, Sta1Classic]);
}

#[test]
fn each_game_gets_its_default_rally() {
    let rally = |test: fn(&DefaultRallyRules) -> bool| games(|p| test(DefaultRallyRules::of(p)));
    assert_eq!(rally(|r| r.new_ship), ARMADA_2_FAMILY);
    assert_eq!(rally(|r| r.loaded_cargo_ship), ARMADA_2_FAMILY);
    // In Armada I a repaired ship flies ahead and a new one does not (docs/todo/economy-rules-1.md). Native has
    // no repair berth to leave.
    assert_eq!(rally(|r| r.repaired_ship), Profile::ALL);
}

#[test]
fn each_game_gets_its_building_sites() {
    let site = |test: fn(&SiteRules) -> bool| games(|p| test(SiteRules::of(p)));
    assert_eq!(site(|r| r.footprint_is_model_box), ARMADA_2_FAMILY);
    assert_eq!(site(|r| r.stations_keep_clearance), ARMADA_2_FAMILY);
    assert_eq!(site(|r| r.deep_maps_compare_heights), ARMADA_2_FAMILY);
    assert_eq!(site(|r| r.starbases_block_as_grid_only), ARMADA_2_FAMILY);
    assert_eq!(site(|r| r.nebula_class_decides_block), ARMADA_2_FAMILY);
}
