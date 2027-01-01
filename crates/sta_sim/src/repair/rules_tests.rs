//! What each game gets, and the decisions the rules make themselves. What a rule does in a running match is
//! tested beside the code that asks for it.

use sta_content::Profile::{self, *};
use sta_core::{EntityId, Fixed};

use super::rules::*;
use super::YardCandidate;

/// The games that pass `test`, in the order of [`Profile::ALL`].
fn games(test: impl Fn(Profile) -> bool) -> Vec<Profile> {
    Profile::ALL.into_iter().filter(|&p| test(p)).collect()
}

const FLEET_OPS_HOOKS: [Profile; 3] = [Fo4, FleetOps4, Fo3];
const ARMADA_2_FAMILY: [Profile; 4] = [Fo4, FleetOps4, Fo3, Sta2Classic];

#[test]
fn each_game_gets_its_yard_rules() {
    let yard = |test: fn(&YardRules) -> bool| games(|p| test(YardRules::of(p)));
    assert_eq!(yard(|r| r.access == YardAccess::OwnOnly), [Sta2Classic]);
    assert_eq!(yard(|r| r.access == YardAccess::TeamMates), [Native]);
    assert_eq!(yard(|r| r.access == YardAccess::ConfirmedAllies), [Sta1Classic]);
    assert_eq!(yard(|r| r.access == YardAccess::AlliesWithUpgrade), FLEET_OPS_HOOKS);

    assert_eq!(yard(|r| r.choice == YardChoice::Nearest), [Sta1Classic]);
    assert_eq!(yard(|r| r.choice == YardChoice::ShortestWait { queue_weight: 5 }), [Native, Sta2Classic]);
    assert_eq!(yard(|r| r.choice == YardChoice::ShortestWait { queue_weight: 2 }), FLEET_OPS_HOOKS);

    assert_eq!(yard(|r| r.extra_reach == Fixed::from_int(50)), [Fo4]);
    assert_eq!(yard(|r| r.extra_reach == Fixed::ZERO), [Native, FleetOps4, Fo3, Sta2Classic, Sta1Classic]);
    assert_eq!(yard(|r| r.second_order_keeps_place), [Fo4]);
    assert_eq!(yard(|r| r.refills_special_energy), [Fo4]);
    assert_eq!(yard(|r| r.goal_stays_put), ARMADA_2_FAMILY);

    assert_eq!(yard(|r| r.berth == Berth::None), [Native]);
    assert_eq!(yard(|r| r.berth == Berth::Behind), [Sta1Classic]);
    assert_eq!(yard(|r| r.berth == Berth::Beside), ARMADA_2_FAMILY);
    assert_eq!(yard(|r| r.default_side == 0), [Fo4]);
    assert_eq!(yard(|r| r.default_side == 2), [Native, FleetOps4, Fo3, Sta2Classic, Sta1Classic]);
    assert_eq!(yard(|r| r.shields == ShieldRepair::AtOnce), [Native, Sta1Classic]);
    assert_eq!(yard(|r| r.hull == HullRepair::PoolByShieldRate { pace: 15 }), [Sta1Classic]);
    assert_eq!(games(a_repair_ends_special_forces), ARMADA_2_FAMILY);
}

#[test]
fn each_game_gets_its_system_repair() {
    let system = |test: fn(&SystemRules) -> bool| games(|p| test(SystemRules::of(p)));
    assert_eq!(system(|r| r.repair_time == RepairTime::WholeSystem), [Sta1Classic]);
    assert_eq!(system(|r| r.untimed_systems_whole_at_once), [Native, Sta1Classic]);
    assert_eq!(system(|r| r.passive == PassiveRepair::Never), [Native]);
    assert_eq!(system(|r| r.passive == PassiveRepair::IgnoresEffects), [Sta1Classic]);
    assert_eq!(system(|r| r.passive == PassiveRepair::HeedsEffects), ARMADA_2_FAMILY);
}

#[test]
fn each_game_gets_its_repair_ships() {
    let ship = |test: fn(&RepairShipRules) -> bool| games(|p| test(RepairShipRules::of(p)));
    assert_eq!(ship(|r| r.needs_repair_controller), ARMADA_2_FAMILY);
    assert_eq!(ship(|r| r.searches_in_place_at_medium_autonomy), [Fo4]);
    assert_eq!(ship(|r| r.beams_while_cloaked), [Native, Sta2Classic, Sta1Classic]);
    assert_eq!(ship(|r| r.repairs_stations), ARMADA_2_FAMILY);
    assert_eq!(ship(|r| r.absent_rate > Fixed::ZERO), ARMADA_2_FAMILY);
}

#[test]
fn each_game_gets_its_retreat() {
    let retreat = |test: fn(&RetreatRules) -> bool| games(|p| test(RetreatRules::of(p)));
    assert_eq!(retreat(|r| r.retreats == Retreats::Never), [Native]);
    assert_eq!(retreat(|r| r.retreats == Retreats::WhileAttacking), [Sta1Classic]);
    assert_eq!(retreat(|r| r.retreats == Retreats::WhileAttackingOrIdle), ARMADA_2_FAMILY);
    assert_eq!(retreat(|r| r.measured_by == RetreatMeasure::LargerPool), FLEET_OPS_HOOKS);
    assert_eq!(retreat(|r| r.measured_by == RetreatMeasure::OnePool), [Sta1Classic]);
    assert_eq!(retreat(|r| r.warps_to_base_without_yard), FLEET_OPS_HOOKS);
    assert_eq!(retreat(|r| r.marks_the_trip), ARMADA_2_FAMILY);
}

#[test]
fn each_game_lets_stop_end_a_priority_repair_or_not() {
    assert_eq!(games(stop_ends_a_priority_repair), [Fo4]);
}

#[test]
fn each_game_keeps_downed_shields_or_not() {
    let downed = |test: fn(&DownedShieldRules) -> bool| games(|p| test(DownedShieldRules::of(p)));
    assert_eq!(downed(|r| r.keeps_points), [Fo4, FleetOps4, Fo3, Sta2Classic, Sta1Classic]);
    assert_eq!(downed(|r| r.timed_effect == TimedShieldEffect::Records), FLEET_OPS_HOOKS);
    assert_eq!(downed(|r| r.timed_effect == TimedShieldEffect::LeavesNoRecord), [Sta2Classic]);
    assert_eq!(downed(|r| r.record_hides_the_damage), FLEET_OPS_HOOKS);
}

/// Every access rule that lets a ship into a yard like this.
fn allowing(yard: YardOwner) -> Vec<YardAccess> {
    use YardAccess::*;
    [OwnOnly, TeamMates, ConfirmedAllies, AlliesWithUpgrade].into_iter().filter(|access| access.allows(yard)).collect()
}

#[test]
fn whose_yards_take_a_ship_in() {
    use YardAccess::*;
    let stranger = YardOwner::default();
    let ally = YardOwner { confirmed_ally: true, ..stranger };
    assert_eq!(allowing(YardOwner { own: true, ..stranger }), [OwnOnly, TeamMates, ConfirmedAllies, AlliesWithUpgrade]);
    assert!(allowing(YardOwner { upgrade_opens: true, ..stranger }).is_empty());
    assert_eq!(allowing(YardOwner { team_mate: true, ..stranger }), [TeamMates]);
    assert_eq!(allowing(ally), [ConfirmedAllies]);
    assert_eq!(allowing(YardOwner { upgrade_opens: true, ..ally }), [ConfirmedAllies, AlliesWithUpgrade]);
}

#[test]
fn a_ship_takes_the_nearest_yard_or_the_one_it_waits_least_for() {
    let yard = |id, distance, queued| YardCandidate { id: EntityId(id), surface_distance: Fixed::from_int(distance), queued };
    // At 10 a second the near yard is 1 s away with three ships queued, the far one 11 s with none.
    let (yards, speed) = ([yard(1, 110, 0), yard(2, 10, 3)], Fixed::from_int(10));
    assert_eq!(YardChoice::Nearest.pick(&yards, speed), Some(EntityId(2)));
    assert_eq!(YardChoice::ShortestWait { queue_weight: 5 }.pick(&yards, speed), Some(EntityId(1)));
    assert_eq!(YardChoice::ShortestWait { queue_weight: 2 }.pick(&yards, speed), Some(EntityId(2)));
    assert_eq!(YardChoice::Nearest.pick(&[yard(4, 10, 0), yard(3, 10, 0)], speed), Some(EntityId(3)), "a tie: the lowest id");
}
