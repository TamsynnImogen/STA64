//! What each game gets, and the decisions the rules make themselves. What a rule does in a running match is tested beside the code that asks for it.

use sta_content::Profile::{self, *};
use sta_content::UnitDef;
use sta_core::Fixed;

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
fn each_game_gets_its_build_reach() {
    let fixed = |test: fn(FixedReach) -> bool| games(|p| matches!(BuildReach::of(p), BuildReach::Fixed(r) if test(r)));
    assert_eq!(games(|p| BuildReach::of(p) == BuildReach::Steered), [Native, Sta1Classic]);
    assert_eq!(fixed(|r| (r.rig, r.evolver, r.far_class) == (15, 15, None)), [FleetOps4, Fo3, Sta2Classic]);
    assert_eq!(fixed(|r| (r.rig, r.evolver) == (150, 10) && r.far_class.is_some_and(|(class, _)| class == 99)), [Fo4]);
}

#[test]
fn each_game_gets_its_building_sites() {
    assert_eq!(games(|p| SiteRule::of(p) == SiteRule::ThreeLayers), ARMADA_2_FAMILY);
    assert_eq!(games(|p| SiteRule::of(p) == SiteRule::OverlapOnly), [Native, Sta1Classic]);
    assert_eq!(games(|p| BeneficialOwners::of(p) == Some(BeneficialOwners::Allied)), [Fo4]);
    assert_eq!(games(|p| BeneficialOwners::of(p) == Some(BeneficialOwners::Own)), [FleetOps4, Fo3]);
}

/// A class with `crew` crew, officer quarters or not.
fn class(crew: i32, quarters: bool) -> UnitDef {
    let mut def = UnitDef::new("fx_product", "craft");
    def.crew = Fixed::from_int(crew);
    def.a1_officer_upgrade_gain = quarters.then_some(5);
    def
}

#[test]
fn a_build_takes_its_whole_crew_cost_or_only_that_of_officer_quarters() {
    let takes = |charge: CrewCharge, quarters| charge.of_build(&class(7, quarters));
    assert_eq!(takes(CrewCharge::WholeCrewCost, false), Fixed::from_int(7));
    assert_eq!(takes(CrewCharge::WholeCrewCost, true), Fixed::from_int(7));
    assert_eq!(takes(CrewCharge::OfficerQuartersOnly, false), Fixed::ZERO);
    assert_eq!(takes(CrewCharge::OfficerQuartersOnly, true), Fixed::from_int(7));
}

#[test]
fn a_team_short_of_crew_starts_no_build_that_takes_some() {
    let admits = |charge: CrewCharge, crew, pool: Option<i32>| charge.admits(&class(crew, true), pool.map(Fixed::from_int));
    for charge in [CrewCharge::WholeCrewCost, CrewCharge::OfficerQuartersOnly] {
        assert!(admits(charge, 7, Some(7)) && !admits(charge, 7, Some(6)), "{charge:?}");
    }
    // Below zero crew a build that takes none starts only where the whole cost is not tested.
    assert!(!admits(CrewCharge::WholeCrewCost, 0, Some(-1)));
    assert!(admits(CrewCharge::OfficerQuartersOnly, 0, Some(-1)));
    // A team without a crew pool.
    assert!(admits(CrewCharge::WholeCrewCost, 7, None));
    assert!(!admits(CrewCharge::OfficerQuartersOnly, 7, None));
}
