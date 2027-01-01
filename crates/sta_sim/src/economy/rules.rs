//! What each game does about freighters, mining and the store, one rule per question. The economy code asks these
//! rules and never the game; a lone difference that one place asks for is a full `match` there.
//!
//! Each value carries its evidence:
//! **S** read from the game's executable or hook, static; **interim** a stand-in until the original is known;
//! **C** from its changelog; **ours** STA64's own choice; **?** kept from before these rules, no evidence written down.
//!
//! How to write such a file for another subject: `docs/ARCHITECTURE.md`, "Rules that differ between the games".

use sta_content::Profile;
use sta_core::Fixed;

// How a freighter runs its job.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FreighterRules {
    pub work: FreighterWork,
    /// A loaded freighter without a node picks one at once instead of unloading first, and when none is left it
    /// stops with its load aboard, unless it remembers a station; one that is dying or no longer takes the load counts
    /// only with a full hold. Else it takes the load to the nearest station that accepts it.
    pub keeps_load_without_node: bool,
    /// An idle freighter of a marked class (`LatinumFreighter::stop_resumes_mining`) goes back to mining, and one
    /// that finds no node goes on looking, where no computer player runs its seat.
    pub marked_freighters_resume_mining: bool,
}

/// How a freighter keeps to its work. One enum for several parts, because an engine does them together or not at
/// all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FreighterWork {
    /// The order fixes the work: the nearest node is chosen then, an empty idle freighter remembers nothing, a Mine
    /// order on a station is refused, and one on a ship is an attack on an enemy craft or station or nothing.
    SetByOrder,
    /// The freighter runs its own work, each part S:
    /// - it picks a node while it mines, and again when its node is no longer worth it;
    /// - idle and empty, it still knows its live node and the last resource it carried;
    /// - a Mine order on a station that takes freight makes it remember that station;
    /// - a Mine order on a ship ends the mining and is an attack on any target, its own side's included.
    RunByFreighter,
}

impl FreighterRules {
    const ARMADA_1: FreighterRules = FreighterRules {
        work: FreighterWork::SetByOrder, // ?
        keeps_load_without_node: false, // no effect: it never looks for a node itself
        marked_freighters_resume_mining: false, // ?
    };

    const ARMADA_2: FreighterRules = FreighterRules {
        work: FreighterWork::RunByFreighter, // S
        keeps_load_without_node: false, // S
        marked_freighters_resume_mining: false, // S
    };

    const ROOTS: FreighterRules = FreighterRules {
        keeps_load_without_node: true, // S
        marked_freighters_resume_mining: true, // S
        ..FreighterRules::ARMADA_2
    };

    /// All ours. `keeps_load_without_node` has no effect, as in Armada I.
    const NATIVE: FreighterRules = FreighterRules {
        work: FreighterWork::SetByOrder,
        keeps_load_without_node: false,
        marked_freighters_resume_mining: false,
    };

    pub fn of(profile: Profile) -> &'static FreighterRules {
        match profile {
            Profile::Sta1Classic => &Self::ARMADA_1,
            Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 => &Self::ARMADA_2,
            Profile::Fo4 => &Self::ROOTS,
            Profile::Native => &Self::NATIVE,
        }
    }
}

/// What a freighter that picks its own node ([`FreighterWork::RunByFreighter`]) goes by. One enum, because the hooks
/// replace the search as a whole.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NodeSearch {
    /// Each part S. A node counts as seen when the freighter's own team has seen it. A computer player's freighter
    /// passes over a node with enough freighters on it, stays away from threatened ones, and one race prefers every
    /// node.
    OwnSightAndFreighterCount,
    /// A node counts as seen when the freighter's team or one with a higher number has: S. A computer player's
    /// freighter passes over a node where the freighters' sizes and its own exceed the limit: S; no race prefers
    /// every node: S; threat moves no node: interim.
    LaterTeamsSightAndFreighterSizes,
}

impl NodeSearch {
    pub fn of(profile: Profile) -> NodeSearch {
        match profile {
            Profile::Sta2Classic => NodeSearch::OwnSightAndFreighterCount,
            Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => NodeSearch::LaterTeamsSightAndFreighterSizes,
            // Not reached: the freighter does not pick.
            Profile::Sta1Classic | Profile::Native => NodeSearch::OwnSightAndFreighterCount,
        }
    }

    /// Whether a node counts as seen; bit `n` of `seen_by` is the team `n` places after the freighter's own.
    pub fn sees(self, seen_by: u64) -> bool {
        match self {
            NodeSearch::OwnSightAndFreighterCount => seen_by & 1 != 0,
            NodeSearch::LaterTeamsSightAndFreighterSizes => seen_by != 0,
        }
    }

    /// Whether a node with `count` other freighters, `sizes` their summed sizes, has no room for one of `own_size`.
    pub fn is_full(self, count: i64, sizes: i64, own_size: i64, limit: i64) -> bool {
        match self {
            NodeSearch::OwnSightAndFreighterCount => count >= limit,
            NodeSearch::LaterTeamsSightAndFreighterSizes => own_size.saturating_add(sizes) > limit,
        }
    }
}

// What mining yields.

/// One enum for several parts, because an engine does them together or not at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MiningYield {
    /// Every tick at the node, at the freighter's own rate or the built-in one. Only a planet with both trickle keys
    /// and a floor above zero trickles, and campaign difficulty does not count.
    FreighterRateEveryTick,
    /// Each part S:
    /// - each shot of the mining beam moves one fixed amount, the ordnance's `damageBase`, and nothing between shots;
    /// - neither the race nor campaign difficulty counts, and no node trickles.
    ///
    /// The amount moves on the tick of the shot: interim, in the original when the beam hits. A freighter without a
    /// mining beam mines as under [`Self::FreighterRateEveryTick`]: interim.
    LumpPerBeamShot,
    /// Each part S:
    /// - a freighter mines while its mining-beam shots live, those in flight after it left the node included;
    /// - each shot takes the node's `miningRate`, times the race's modifier;
    /// - campaign difficulty scales the human player's mining;
    /// - any node with a `trickleAmount` trickles.
    NodeRatePerBeamShot,
}

impl MiningYield {
    pub fn of(profile: Profile) -> MiningYield {
        match profile {
            Profile::Sta1Classic => MiningYield::LumpPerBeamShot,
            Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => MiningYield::NodeRatePerBeamShot,
            Profile::Native => MiningYield::FreighterRateEveryTick, // ours
        }
    }
}

/// What a finished mining station in a planet's orbit yields. One enum for several parts, because an engine does them
/// together or not at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OrbitalYield {
    /// The station mines the planet's own resource into that resource, during one beam pulse a shot delay, and only
    /// from a planet with its own `miningRate`.
    OwnResourcePerPulse,
    /// Each part S:
    /// - every living shot of the station's mining beam yields the rate, so shots that outlive the delay add up;
    /// - it drains the first resource, in the engine's order, that it handles and the planet still holds;
    /// - whatever it drains, its owner gets metal;
    /// - a planet without `miningRate` counts as one with the engine's default.
    FirstHandledAsMetalPerShot,
}

impl OrbitalYield {
    pub fn of(profile: Profile) -> OrbitalYield {
        match profile {
            // No effect: the game does not read the keys that make a station mine.
            Profile::Sta1Classic => OrbitalYield::OwnResourcePerPulse,
            Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => OrbitalYield::FirstHandledAsMetalPerShot,
            Profile::Native => OrbitalYield::OwnResourcePerPulse, // ours
        }
    }
}

// Unloading.

/// How a freighter gets to the berth of a station whose model has a node for it. One enum, because an engine has one
/// way in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BerthApproach {
    /// The berth lies the station's `dockingBuffer` behind the node: S, and so is the distance without the key. The
    /// last leg is guided: interim, its length and motion too. Its speed is the freighter's own docking speed: S; its
    /// turn limit without the key: ?
    GuidedWithBuffer,
    /// The berth is the node: S (no engine of the family reads `dockingBuffer`). The last leg is guided: interim, its
    /// length and motion too.
    GuidedToNode,
    /// The berth is the node, and the freighter steers there itself.
    SteeredToNode,
}

impl BerthApproach {
    pub fn of(profile: Profile) -> BerthApproach {
        match profile {
            Profile::Sta1Classic => BerthApproach::GuidedWithBuffer,
            Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => BerthApproach::GuidedToNode,
            Profile::Native => BerthApproach::SteeredToNode, // ours
        }
    }

    /// How far behind the node the berth lies, for a station with this `dockingBuffer`.
    pub fn behind_node(self, docking_buffer: Option<Fixed>) -> Fixed {
        match self {
            BerthApproach::GuidedWithBuffer => docking_buffer.unwrap_or(Fixed::from_int(70)), // S
            BerthApproach::GuidedToNode | BerthApproach::SteeredToNode => Fixed::ZERO,
        }
    }
}

// Recycling.

/// What a decommissioned unit returns and how long it takes. The keys a unit sets itself (`recycleTime`, the
/// `recycle*` amounts) come on top.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RecycleRules {
    /// The cost the recycling fractions are taken of, to choose the yard and to pay.
    pub cost: RecycleCost,
    /// A unit without `recycle*` amounts returns the fractions of its cost. Else it returns its crew alone.
    pub pays_fractions: bool,
    pub time: RecycleTime,
    /// A ship or station refuses the order while a hostile boarding party is on its way to it.
    pub boarding_party_blocks_order: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RecycleCost {
    /// The unit's own cost keys.
    Listed,
    /// What the owner would pay for the unit now.
    PricePaid,
    /// What the owner would pay for the unit now: S; of a unit with `recycle*` amounts, where the cost only chooses
    /// the yard, its own cost keys: interim. Older recordings always use the cost keys.
    PricePaidWithoutAmounts,
}

/// How the match's build time options scale the recycling time. One enum for several parts, because an engine does
/// them together or not at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RecycleTime {
    /// Recycling takes its share of the build time that the options have already scaled. They do not scale a unit's
    /// own `recycleTime`.
    ShareOfScaledBuildTime,
    /// Each part S:
    /// - the options scale the recycling time itself, a unit's own `recycleTime` included;
    /// - a computer player's factor counts for every class, the match's option only for some.
    ScaledAfterwards,
}

impl RecycleRules {
    /// The game's own rule is another one and not built.
    const ARMADA_1: RecycleRules = RecycleRules {
        cost: RecycleCost::Listed, // ?
        pays_fractions: true, // ?
        time: RecycleTime::ShareOfScaledBuildTime, // ?
        boarding_party_blocks_order: false, // ?
    };

    const ARMADA_2: RecycleRules = RecycleRules {
        cost: RecycleCost::PricePaid, // S
        pays_fractions: true, // S
        time: RecycleTime::ShareOfScaledBuildTime, // S
        boarding_party_blocks_order: false, // ?
    };

    const FLEET_OPS_3: RecycleRules = RecycleRules {
        cost: RecycleCost::Listed, // interim; it only chooses the yard
        pays_fractions: false, // S
        time: RecycleTime::ScaledAfterwards, // S
        ..RecycleRules::ARMADA_2
    };

    const FLEET_OPS_4: RecycleRules = RecycleRules {
        cost: RecycleCost::PricePaidWithoutAmounts,
        pays_fractions: true, // S
        ..RecycleRules::FLEET_OPS_3
    };

    const ROOTS: RecycleRules = RecycleRules {
        boarding_party_blocks_order: true, // S
        ..RecycleRules::FLEET_OPS_4
    };

    /// All ours.
    const NATIVE: RecycleRules = RecycleRules {
        cost: RecycleCost::Listed,
        pays_fractions: true,
        time: RecycleTime::ShareOfScaledBuildTime,
        boarding_party_blocks_order: false,
    };

    pub fn of(profile: Profile) -> &'static RecycleRules {
        match profile {
            Profile::Sta1Classic => &Self::ARMADA_1,
            Profile::Sta2Classic => &Self::ARMADA_2,
            Profile::Fo3 => &Self::FLEET_OPS_3,
            Profile::FleetOps4 => &Self::FLEET_OPS_4,
            Profile::Fo4 => &Self::ROOTS,
            Profile::Native => &Self::NATIVE,
        }
    }
}

// Trade.

/// Whether a mission script can load a cargo ship, and is told which ones have stopped or are full.
pub(super) fn scripts_work_with_cargo_ships(profile: Profile) -> bool {
    match profile {
        Profile::Sta1Classic => false, // ?; the game has no trade
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true, // ?
        Profile::Native => false, // ours
    }
}

// The store.

/// Where a team's store stops growing. One enum, because each engine keeps one maximum and treats a full store in one
/// way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum StoreLimit {
    Unlimited,
    /// Each part S:
    /// - only dilithium has a maximum, which a script or the map can set for a team;
    /// - a freighter does not unload into a full store: it keeps the rest and waits.
    DilithiumWaits,
    /// Each part S:
    /// - every resource has a maximum, the same for all teams;
    /// - a freighter unloads into a full store too, and what does not fit is lost.
    EveryResourceSpills,
}

impl StoreLimit {
    pub fn of(profile: Profile) -> StoreLimit {
        match profile {
            Profile::Sta1Classic => StoreLimit::DilithiumWaits, // S
            Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => StoreLimit::EveryResourceSpills, // S
            Profile::Native => StoreLimit::Unlimited, // ours
        }
    }
}
