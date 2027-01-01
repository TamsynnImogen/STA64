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

    /// Whether a team holding `pool` (`None`: no crew pool) may start a build of `def`.
    pub fn admits(self, def: &UnitDef, pool: Option<Fixed>) -> bool {
        let crew = self.of_build(def);
        match self {
            CrewCharge::OfficerQuartersOnly => crew == Fixed::ZERO || pool.is_some_and(|pool| pool >= crew),
            CrewCharge::WholeCrewCost => pool.is_none_or(|pool| pool >= crew),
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

    /// All ours. Content has officer quarters here only with the `a1_compat` feature.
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

// Where a builder begins.

/// How near a builder must be to begin. A construction rig is measured from where it stands beside the site
/// ([`super::stand_ring`]), a craft that turns into its station from the site itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum BuildReach {
    /// As near as its own movement data brings it ([`super::steered_reach`]).
    Steered,
    Fixed(FixedReach),
}

/// Whole units.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct FixedReach {
    pub rig: i32,
    pub evolver: i32,
    /// A rig whose class has this `avoidanceClass` reaches as far as the second number. An evolver does not.
    pub far_class: Option<(i32, i32)>,
}

impl BuildReach {
    const ARMADA_2: BuildReach = BuildReach::Fixed(FixedReach {
        rig: 15, // S
        evolver: 15, // S
        far_class: None, // S
    });

    const ROOTS: BuildReach = BuildReach::Fixed(FixedReach {
        rig: 150, // S
        evolver: 10, // S
        far_class: Some((99, 90_000)), // S; farther than any map is wide
    });

    pub fn of(profile: Profile) -> BuildReach {
        match profile {
            Profile::Sta1Classic => BuildReach::Steered, // interim: not read
            Profile::Sta2Classic => Self::ARMADA_2,
            // S: both run the stock routine, which their hooks leave as it is here.
            Profile::Fo3 | Profile::FleetOps4 => Self::ARMADA_2,
            Profile::Fo4 => Self::ROOTS,
            Profile::Native => BuildReach::Steered, // ours
        }
    }
}

impl FixedReach {
    pub fn of_builder(self, builder: &UnitDef) -> Fixed {
        Fixed::from_int(match self.far_class {
            _ if builder.is_evolver() => self.evolver,
            Some((class, far)) if builder.stats.avoidance_class == Some(class) => far,
            _ => self.rig,
        })
    }
}

// Where a station may stand.

/// How a station's site is tested. One enum for several parts, because an engine does them together or not at all;
/// the evidence stands at each part.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SiteRule {
    /// Footprints must not overlap or leave the map. A footprint is a square round the model, unless the match lets
    /// the player turn stations, which needs the box in every game. Every nebula's bounding square blocks like an
    /// object, a starbase is an object like any other, and the deep map depth counts as the normal one.
    OverlapOnly,
    /// The map edge, the station grid and other objects, each with its own box (see [`super::site`]):
    /// - the footprint is the model box with the class's side margins: S;
    /// - `footprintBuffer`, the edge margin and the grid's whole cells: S;
    /// - the deep map depth compares heights: S;
    /// - below the deep map depth a starbase blocks through the grid only: S;
    /// - a nebula blocks as its class says, up to its `effectRadius` or its class radius: S.
    ThreeLayers,
}

impl SiteRule {
    pub fn of(profile: Profile) -> SiteRule {
        match profile {
            // S that `footprintBuffer` and the deep map depth do not count; ? for the rest.
            Profile::Sta1Classic => SiteRule::OverlapOnly,
            Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => SiteRule::ThreeLayers,
            Profile::Native => SiteRule::OverlapOnly, // ours
        }
    }
}

/// Whose objects count beside a site for `beneficialBuild`, as seen by the player who builds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum BeneficialOwners {
    Own,
    /// The player's own and those of confirmed allies.
    Allied,
}

impl BeneficialOwners {
    /// `None`: the game has no such rule.
    pub fn of(profile: Profile) -> Option<BeneficialOwners> {
        match profile {
            Profile::Sta1Classic | Profile::Sta2Classic => None, // S
            // S, but the hooks compare with the player at the screen, whoever builds (docs/DIFFERENCES.md).
            Profile::Fo3 | Profile::FleetOps4 => Some(BeneficialOwners::Own),
            Profile::Fo4 => Some(BeneficialOwners::Allied),
            Profile::Native => None, // ours
        }
    }
}

/// Which objects standing near a site block it. The station grid asks its own question.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SiteObjects {
    /// Every object the game's site rule knows.
    All,
    /// The Fleet Operations hooks pass over an object that moves under its own power (a class with engine hit points; their stations write `enginesHitPoints = 0`),
    /// one that others need not avoid (`avoidMe`, which some classes switch off themselves) and every `u_ball_obj`.
    StandingInTheWay,
}

impl SiteObjects {
    pub fn of(profile: Profile) -> SiteObjects {
        match profile {
            Profile::Sta1Classic => SiteObjects::All, // ?
            Profile::Sta2Classic => SiteObjects::All, // S
            // S, the same in the three hooks. INTERIM: whether a ship whose engines are destroyed blocks is not read.
            Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => SiteObjects::StandingInTheWay,
            Profile::Native => SiteObjects::All, // ours
        }
    }

    pub fn passes_over(self, unit: &UnitDef) -> bool {
        match self {
            SiteObjects::All => false,
            SiteObjects::StandingInTheWay => {
                // The classes whose own default for `avoidMe` is off (S).
                let off = matches!(unit.class.0.as_str(), "scrap" | "wormhole_obj" | "nebula_obj" | "latinum" | "background_obj");
                unit.class.0 == sta_content::lifecycle::U_BALL_CLASS
                    || unit.skip_craft_separation
                    || off && !unit.avoid_me
                    || unit.system_hit_points[0] > Fixed::ZERO
            }
        }
    }
}
