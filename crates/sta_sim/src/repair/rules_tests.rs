//! What each game gets, and what each rule means. The behaviour in a running match is tested beside the code
//! that asks the rule.

use sta_content::Profile::{self, *};
use sta_core::{EntityId, Fixed};

use super::rules::*;
use super::YardCandidate;
use crate::controller::IdleRoutine;

/// The games whose rules pass `test`, in the order of [`Profile::ALL`].
fn games(test: impl Fn(&RepairRules) -> bool) -> Vec<Profile> {
    Profile::ALL.into_iter().filter(|&p| test(RepairRules::of(p))).collect()
}

const FLEET_OPS_HOOKS: [Profile; 3] = [Fo4, FleetOps4, Fo3];
const ARMADA_2_FAMILY: [Profile; 4] = [Fo4, FleetOps4, Fo3, Sta2Classic];

#[test]
fn each_game_gets_its_yard_rules() {
    assert_eq!(games(|r| r.yards == YardAccess::OwnOnly), [Sta2Classic]);
    assert_eq!(games(|r| r.yards == YardAccess::TeamMates), [Native]);
    assert_eq!(games(|r| r.yards == YardAccess::ConfirmedAllies), [Sta1Classic]);
    assert_eq!(games(|r| r.yards == YardAccess::OpenedByAllies), FLEET_OPS_HOOKS);
    // Stock Armada II offers a yard it then refuses (docs/todo/refactor-repair-rules.md).
    assert_eq!(games(|r| r.yards_offered != r.yards), [Sta2Classic]);
    assert_eq!(games(|r| r.yards_offered == YardAccess::TeamMates), [Native, Sta2Classic]);

    assert_eq!(games(|r| r.yard_choice == YardChoice::Nearest), [Sta1Classic]);
    assert_eq!(games(|r| r.yard_choice == YardChoice::ShortestWait { queue_weight: 5 }), [Native, Sta2Classic]);
    assert_eq!(games(|r| r.yard_choice == YardChoice::ShortestWait { queue_weight: 2 }), FLEET_OPS_HOOKS);

    assert_eq!(games(|r| r.extra_reach == Fixed::from_int(50)), [Fo4]);
    assert_eq!(games(|r| r.extra_reach == Fixed::ZERO), [Native, FleetOps4, Fo3, Sta2Classic, Sta1Classic]);
    assert_eq!(games(|r| r.reorder_keeps_place), [Fo4]);
    assert_eq!(games(|r| r.refills_energy), [Fo4]);

    assert_eq!(games(|r| r.berth == Berth::None), [Native]);
    assert_eq!(games(|r| r.berth == Berth::Behind), [Sta1Classic]);
    assert_eq!(games(|r| r.berth == Berth::Beside), ARMADA_2_FAMILY);
    assert_eq!(games(|r| r.default_side == 0), [Fo4]);
    assert_eq!(games(|r| r.default_side == 2), [Native, FleetOps4, Fo3, Sta2Classic, Sta1Classic]);
    assert_eq!(games(|r| r.shields == ShieldRepair::AtOnce), [Native, Sta1Classic]);
    assert_eq!(games(|r| r.shields == ShieldRepair::AfterShieldDelay), ARMADA_2_FAMILY);
}

#[test]
fn each_game_gets_its_system_repair() {
    assert_eq!(games(|r| r.system_time == SystemTime::WholeSystem), [Sta1Classic]);
    assert_eq!(games(|r| r.untimed_system == UntimedSystem::Instant), [Native, Sta1Classic]);
    assert_eq!(games(|r| r.passive == PassiveRepair::Never), [Native]);
    assert_eq!(games(|r| r.passive == PassiveRepair::IgnoresEffects), [Sta1Classic]);
    assert_eq!(games(|r| r.passive == PassiveRepair::HeedsEffects), ARMADA_2_FAMILY);
}

#[test]
fn each_game_gets_its_repair_ships() {
    assert_eq!(games(|r| r.repair_ships == RepairShips::ByClass), [Native, Sta1Classic]);
    assert_eq!(games(|r| r.repair_ships == RepairShips::ByController), ARMADA_2_FAMILY);
    assert_eq!(games(|r| r.own_search == OwnSearch::MediumInPlace), [Fo4]);
    assert_eq!(games(|r| r.beams_while_cloaked), [Native, Sta2Classic, Sta1Classic]);
}

#[test]
fn each_game_gets_its_retreat() {
    assert_eq!(games(|r| r.retreat == Retreat::Never), [Native]);
    assert_eq!(games(|r| r.retreat == Retreat::WhileAttacking), [Sta1Classic]);
    assert_eq!(games(|r| r.retreat == Retreat::AttackingOrIdle), ARMADA_2_FAMILY);
    assert_eq!(games(|r| r.retreat_measure == RetreatMeasure::LargerPool), FLEET_OPS_HOOKS);
    assert_eq!(games(|r| r.without_yard == WithoutYard::WarpToBase), FLEET_OPS_HOOKS);
}

const EVERY_ACCESS: [YardAccess; 4] =
    [YardAccess::OwnOnly, YardAccess::TeamMates, YardAccess::ConfirmedAllies, YardAccess::OpenedByAllies];

/// Who admits a yard like this.
fn admitting(yard: YardOwner) -> Vec<YardAccess> {
    EVERY_ACCESS.into_iter().filter(|access| access.admits(yard)).collect()
}

#[test]
fn an_own_yard_is_always_open_and_a_strangers_never() {
    assert_eq!(admitting(YardOwner { own: true, ..YardOwner::default() }), EVERY_ACCESS);
    assert_eq!(admitting(YardOwner { opened: true, ..YardOwner::default() }), []);
}

#[test]
fn a_team_mates_yard_needs_no_treaty_only_for_team_mates() {
    assert_eq!(admitting(YardOwner { team_mate: true, ..YardOwner::default() }), [YardAccess::TeamMates]);
}

#[test]
fn an_allys_yard_may_have_to_be_opened_first() {
    let ally = YardOwner { confirmed_ally: true, ..YardOwner::default() };
    assert_eq!(admitting(ally), [YardAccess::ConfirmedAllies]);
    assert_eq!(admitting(YardOwner { opened: true, ..ally }), [YardAccess::ConfirmedAllies, YardAccess::OpenedByAllies]);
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

#[test]
fn a_repair_ship_goes_by_its_class_or_by_its_controller() {
    use RepairShips::*;
    assert!(ByClass.follows_order(IdleRoutine::Craft) && ByClass.follows_order(IdleRoutine::Repair));
    assert!(ByController.follows_order(IdleRoutine::Repair) && !ByController.follows_order(IdleRoutine::Craft));

    assert!(ByClass.looks_for_work(IdleRoutine::Craft, 0));
    assert!(!ByClass.looks_for_work(IdleRoutine::Repair, 2));
    assert!(ByController.looks_for_work(IdleRoutine::Repair, 1));
    assert!(!ByController.looks_for_work(IdleRoutine::Repair, 0), "special-weapon autonomy at its lowest");
    assert!(!ByController.looks_for_work(IdleRoutine::Craft, 2));
}

#[test]
fn a_repair_ship_looks_for_work_at_high_autonomy_or_at_medium_without_moving() {
    let at = |search: OwnSearch| [0, 1, 2].map(|autonomy| (search.runs_at(autonomy), search.stays_put_at(autonomy)));
    assert_eq!(at(OwnSearch::High), [(false, false), (false, false), (true, false)]);
    assert_eq!(at(OwnSearch::MediumInPlace), [(false, false), (true, true), (true, false)]);
}

#[test]
fn a_retreat_is_measured_on_the_shields_or_on_the_larger_pool() {
    let (small, large) = (Fixed::from_int(100), Fixed::from_int(200));
    assert!(!RetreatMeasure::Shields.is_hull(small, large));
    assert!(!RetreatMeasure::LargerPool.is_hull(large, small));
    assert!(RetreatMeasure::LargerPool.is_hull(small, large));
    assert!(RetreatMeasure::LargerPool.is_hull(small, small), "equal pools: the hull");
}
