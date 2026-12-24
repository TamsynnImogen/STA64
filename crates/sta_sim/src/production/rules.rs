//! What each game does about building, one struct per question. The production code asks these rules and never the
//! game; a lone difference that one place asks for is a full `match` there. Four answers per game come from the
//! content layer, which needs them too: `UnitDef::station_placement_margins`, `station_vertical_margins`,
//! `aligned_site` and `hosts_yards`.
//!
//! Each value carries its evidence:
//! **S** read from the game's executable or hook, static; **M** measured on the running game;
//! **interim** a stand-in until the original is known; **ours** STA64's own choice;
//! **?** kept from before these rules, no evidence written down.
//!
//! How to write such a file for another subject: `docs/ARCHITECTURE.md`, "Rules that differ between the games".

use sta_content::{Profile, UnitDef};
use sta_core::Fixed;

// Team crew.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct BuildCrewRules {
    pub charge: CrewCharge,
    /// Crew given back stops at the team's crew capacity. Else it is added in full.
    pub refund_stops_at_capacity: bool,
}

/// Which builds take crew from the team.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CrewCharge {
    /// Armada I's officer quarters take their crew, nothing else takes any.
    OfficerQuartersOnly,
    /// Every build takes its class's `crewCost`, and none starts while the team has less, 0 included.
    WholeCrewCost,
}

impl CrewCharge {
    /// The crew a build of `def` takes, and what a refund owes.
    pub fn of_build(self, def: &UnitDef) -> Fixed {
        match self {
            CrewCharge::OfficerQuartersOnly => super::officer_upgrades::crew_cost(def),
            CrewCharge::WholeCrewCost => def.crew,
        }
    }
}

impl BuildCrewRules {
    const ARMADA_1: BuildCrewRules = BuildCrewRules {
        charge: CrewCharge::OfficerQuartersOnly, // ?
        refund_stops_at_capacity: false, // S says yes: docs/todo/economy-rules-1.md
    };

    const ARMADA_2: BuildCrewRules = BuildCrewRules {
        charge: CrewCharge::WholeCrewCost, // S
        refund_stops_at_capacity: true, // S for a cancel, interim for a capture
    };

    /// All ours. No Native content has officer quarters.
    const NATIVE: BuildCrewRules =
        BuildCrewRules { charge: CrewCharge::OfficerQuartersOnly, refund_stops_at_capacity: false };

    pub fn of(profile: Profile) -> &'static BuildCrewRules {
        match profile {
            Profile::Sta1Classic => &Self::ARMADA_1,
            Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => &Self::ARMADA_2,
            Profile::Native => &Self::NATIVE,
        }
    }
}

// A ship leaving the yard that built it.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct LaunchRules {
    pub way_out: WayOut,
    /// The ship is steered along its way out of a yard with a build hardpoint before it follows orders.
    pub guided_out: bool,
}

/// Where a new ship appears and the first point it flies to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum WayOut {
    /// At the build hardpoint but on the yard's own level, and out of its clear circle there.
    OnYardLevel,
    /// At the hardpoint's height, and out of the clear circle on the yard's level.
    FromNodeToYardLevel,
    /// At the hardpoint's height, and straight along the hardpoint's axis, up or down included.
    AlongNodeAxis,
}

impl LaunchRules {
    const ARMADA_1: LaunchRules = LaunchRules {
        way_out: WayOut::FromNodeToYardLevel, // M
        guided_out: true, // ?
    };

    const ARMADA_2: LaunchRules = LaunchRules {
        way_out: WayOut::AlongNodeAxis, // S
        guided_out: true, // S
    };

    /// All ours.
    const NATIVE: LaunchRules = LaunchRules { way_out: WayOut::OnYardLevel, guided_out: false };

    pub fn of(profile: Profile) -> &'static LaunchRules {
        match profile {
            Profile::Sta1Classic => &Self::ARMADA_1,
            Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => &Self::ARMADA_2,
            Profile::Native => &Self::NATIVE,
        }
    }
}

/// Which ships fly to the point ahead of a station ([`super::launch::default_rally`]) when it has no rally point.
/// One question, three places: they should agree, and in Armada I they do not. Kept as they were until the original
/// is checked (docs/todo/economy-rules-1.md).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct DefaultRallyRules {
    pub new_ship: bool,
    pub repaired_ship: bool,
    pub loaded_cargo_ship: bool,
}

impl DefaultRallyRules {
    const ARMADA_1: DefaultRallyRules = DefaultRallyRules {
        new_ship: false, // ?
        repaired_ship: true, // ?; contradicts `new_ship`
        loaded_cargo_ship: false, // not reached: no trade
    };

    const ARMADA_2: DefaultRallyRules = DefaultRallyRules {
        new_ship: true, // S
        repaired_ship: true, // S
        loaded_cargo_ship: true, // S
    };

    /// All ours.
    const NATIVE: DefaultRallyRules = DefaultRallyRules {
        new_ship: false,
        repaired_ship: true, // not reached: no repair berth
        loaded_cargo_ship: false,
    };

    pub fn of(profile: Profile) -> &'static DefaultRallyRules {
        match profile {
            Profile::Sta1Classic => &Self::ARMADA_1,
            Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => &Self::ARMADA_2,
            Profile::Native => &Self::NATIVE,
        }
    }
}

// Where a station may stand.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct SiteRules {
    /// A station's footprint is its model box with the class's side margins. Else it is a square round the model,
    /// unless the match lets the player turn stations, which needs the box in every game.
    pub footprint_is_model_box: bool,
    /// A new station keeps its `footprintBuffer` and the map's edge margin clear, and stations block each other in
    /// whole cells of the station grid. Else footprints only must not overlap or leave the map.
    pub stations_keep_clearance: bool,
    /// The deep map depth compares heights. Else it counts as the normal depth.
    pub deep_maps_compare_heights: bool,
    /// Below the deep map depth a starbase blocks through the station grid only, not as an object.
    pub starbases_block_as_grid_only: bool,
    /// A nebula blocks as its class says. Else every nebula's bounding square blocks like an object.
    pub nebula_class_decides_block: bool,
}

impl SiteRules {
    const ARMADA_1: SiteRules = SiteRules {
        footprint_is_model_box: false, // ?
        stations_keep_clearance: false, // S for `footprintBuffer`, ? for the edge margin and the grid
        deep_maps_compare_heights: false, // S
        starbases_block_as_grid_only: false, // ?
        nebula_class_decides_block: false, // ?
    };

    const ARMADA_2: SiteRules = SiteRules {
        footprint_is_model_box: true, // S
        stations_keep_clearance: true, // S; without `MAP_EDGE_BUFFER` interim
        deep_maps_compare_heights: true, // S
        starbases_block_as_grid_only: true, // S
        nebula_class_decides_block: true, // S; the nebula's radius and the search's rounding interim
    };

    /// All ours.
    const NATIVE: SiteRules = SiteRules {
        footprint_is_model_box: false,
        stations_keep_clearance: false,
        deep_maps_compare_heights: false,
        starbases_block_as_grid_only: false,
        nebula_class_decides_block: false,
    };

    pub fn of(profile: Profile) -> &'static SiteRules {
        match profile {
            Profile::Sta1Classic => &Self::ARMADA_1,
            Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => &Self::ARMADA_2,
            Profile::Native => &Self::NATIVE,
        }
    }
}
