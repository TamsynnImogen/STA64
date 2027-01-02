//! What each game gets. What a rule does in a running match is tested beside the code that asks for it.

use sta_content::Profile::{self, *};
use sta_core::Fixed;

use super::rules::*;
use super::recycle::recycle_ticks;
use super::{Cfg, mining_rate, node_rate, per_tick};

/// The games that pass `test`, in the order of [`Profile::ALL`].
fn games(test: impl Fn(Profile) -> bool) -> Vec<Profile> {
    Profile::ALL.into_iter().filter(|&p| test(p)).collect()
}

const ARMADA_2_FAMILY: [Profile; 4] = [Fo4, FleetOps4, Fo3, Sta2Classic];

#[test]
fn each_game_gets_its_freighters() {
    let freighter = |test: fn(&FreighterRules) -> bool| games(|p| test(FreighterRules::of(p)));
    assert_eq!(freighter(|r| r.work == FreighterWork::RunByFreighter), ARMADA_2_FAMILY);
    assert_eq!(freighter(|r| r.work == FreighterWork::SetByOrder), [Native, Sta1Classic]);
    assert_eq!(freighter(|r| r.keeps_load_without_node), [Fo4]);
    assert_eq!(freighter(|r| r.marked_freighters_resume_mining), [Fo4]);
}

#[test]
fn each_game_gets_its_node_search() {
    assert_eq!(games(|p| NodeSearch::of(p) == NodeSearch::LaterTeamsSightAndFreighterSizes), [Fo4, FleetOps4, Fo3]);
}

#[test]
fn each_game_gets_its_mining_yield() {
    let mining = |yields: MiningYield| games(|p| MiningYield::of(p) == yields);
    assert_eq!(mining(MiningYield::LumpPerBeamShot), [Sta1Classic]);
    assert_eq!(mining(MiningYield::NodeRatePerBeamShot), ARMADA_2_FAMILY);
    assert_eq!(mining(MiningYield::FreighterRateEveryTick), [Native]);
}

#[test]
fn each_game_gets_its_orbital_yield() {
    assert_eq!(games(|p| OrbitalYield::of(p) == OrbitalYield::FirstHandledAsMetalPerShot), ARMADA_2_FAMILY);
}

#[test]
fn each_game_gets_its_way_to_the_berth() {
    let approach = |a: BerthApproach| games(|p| BerthApproach::of(p) == a);
    assert_eq!(approach(BerthApproach::GuidedWithBuffer), [Sta1Classic]);
    assert_eq!(approach(BerthApproach::GuidedToNode), ARMADA_2_FAMILY);
    assert_eq!(approach(BerthApproach::SteeredToNode), [Native]);
}

#[test]
fn each_game_gets_its_recycling() {
    let recycle = |test: fn(&RecycleRules) -> bool| games(|p| test(RecycleRules::of(p)));
    assert_eq!(recycle(|r| r.cost == RecycleCost::Listed), [Native, Fo3, Sta1Classic]);
    assert_eq!(recycle(|r| r.cost == RecycleCost::PricePaid), [Sta2Classic]);
    assert_eq!(recycle(|r| r.cost == RecycleCost::PricePaidWithoutAmounts), [Fo4, FleetOps4]);
    assert_eq!(recycle(|r| !r.pays_fractions), [Fo3]);
    assert_eq!(recycle(|r| r.time == RecycleTime::ScaledAfterwards), [Fo4, FleetOps4, Fo3]);
    assert_eq!(recycle(|r| r.boarding_party_blocks_order), [Fo4]);
}

#[test]
fn scripts_of_the_armada_two_family_work_with_cargo_ships() {
    assert_eq!(games(scripts_work_with_cargo_ships), ARMADA_2_FAMILY);
}

#[test]
fn each_game_gets_its_store_limit() {
    let limit = |l: StoreLimit| games(|p| StoreLimit::of(p) == l);
    assert_eq!(limit(StoreLimit::DilithiumWaits), [Sta1Classic]);
    assert_eq!(limit(StoreLimit::EveryResourceSpills), ARMADA_2_FAMILY);
    assert_eq!(limit(StoreLimit::Unlimited), [Native]);
}

#[test]
fn a_freighter_picks_nodes_by_its_own_sight_and_count_or_by_later_teams_sight_and_sizes() {
    use NodeSearch::*;
    let own = |search: NodeSearch| [0b00, 0b01, 0b10].map(|seen_by| search.sees(seen_by));
    assert_eq!(own(OwnSightAndFreighterCount), [false, true, false]);
    assert_eq!(own(LaterTeamsSightAndFreighterSizes), [false, true, true]);
    // Two others of size 1 each where the limit is 3, then a third of size 2.
    let full = |search: NodeSearch| [search.is_full(2, 2, 1, 3), search.is_full(2, 2, 2, 3), search.is_full(3, 0, 1, 3)];
    assert_eq!(full(OwnSightAndFreighterCount), [false, false, true]);
    assert_eq!(full(LaterTeamsSightAndFreighterSizes), [false, true, false]);
}

#[test]
fn mining_yields_the_freighters_rate_or_the_nodes() {
    let db = sta_content::fake::db();
    let node = db.key("fx_moon").expect("a moon");
    let cfg = Cfg { capacity: Fixed::ONE, rate: Fixed::from_int(3), unload: Fixed::ONE };
    let rate = |mining, factor: Option<Fixed>| mining_rate(mining, &db, &cfg, node, factor, factor);
    let two = Some(Fixed::from_int(2));
    for own in [MiningYield::FreighterRateEveryTick, MiningYield::LumpPerBeamShot] {
        assert_eq!(rate(own, two), cfg.rate);
    }
    let shot = rate(MiningYield::NodeRatePerBeamShot, None);
    assert_eq!(shot, per_tick(node_rate(&db, node)));
    assert_eq!(rate(MiningYield::NodeRatePerBeamShot, two), per_tick(node_rate(&db, node) * Fixed::from_int(4)));
}

#[test]
fn only_a_berth_behind_the_node_reads_the_docking_buffer() {
    use BerthApproach::*;
    let keys = [Some(Fixed::from_int(20)), Some(Fixed::ZERO)];
    let behind = |a: BerthApproach| keys.map(|k| a.behind_node(k));
    assert_eq!(behind(GuidedWithBuffer), [Fixed::from_int(20), Fixed::ZERO]);
    assert!(GuidedWithBuffer.behind_node(None) > Fixed::ZERO, "a station without the key keeps a distance");
    for at_node in [GuidedToNode, SteeredToNode] {
        assert_eq!(behind(at_node), [Fixed::ZERO; 2]);
        assert_eq!(at_node.behind_node(None), Fixed::ZERO);
    }
}

#[test]
fn the_build_time_options_scale_the_build_time_or_the_recycling_time() {
    use RecycleTime::*;
    let half = Fixed::from_bits(1 << 31);
    let mut def = sta_content::UnitDef::new("o_ship", "cruiser");
    def.build.ticks = 300;
    def.build.setup_scale = sta_content::build_time::SetupScale { build: true, recycle: false };
    let ticks = |def: &sta_content::UnitDef, time, ai, setup| (recycle_ticks(time, def, half, ai, setup).to_bits() >> 32) as i32;
    for time in [ShareOfScaledBuildTime, ScaledAfterwards] {
        assert_eq!(ticks(&def, time, None, None), 150, "{time:?}");
        assert_eq!(ticks(&def, time, Some(2.0), None), 300, "{time:?}");
    }
    // Each asks its own test of the class.
    assert_eq!(ticks(&def, ShareOfScaledBuildTime, None, Some(2.0)), 300);
    assert_eq!(ticks(&def, ScaledAfterwards, None, Some(2.0)), 150);
    // Four seconds of its own.
    def.repair.recycle_time = Some(Fixed::from_int(4));
    def.build.setup_scale.recycle = true;
    let own = 4 * sta_core::TICK_HZ as i32;
    assert_eq!(ticks(&def, ShareOfScaledBuildTime, Some(2.0), Some(2.0)), own);
    assert_eq!(ticks(&def, ScaledAfterwards, Some(2.0), Some(2.0)), own * 4);
}
