//! What each game does about repair, one struct per question. The repair code asks these rules and never the
//! game. One repair answer per game lives elsewhere, because the content layer needs it too: whether a station
//! is a repair yard at all, `UnitDef::is_repair_facility` in `sta_content`.
//!
//! Each value carries its evidence:
//! **S** read from the game's executable or hook, static; **M** measured on the running game;
//! **C** from the mod's changelog, not measured; **interim** a stand-in until the original is known;
//! **ours** STA64's own choice; **?** kept from before these rules, no evidence written down.
//!
//! # The next subject's `rules.rs`
//!
//! 1. List every place in the subject that asks for the game, and what each game gets there.
//! 2. **Split by question.** Several small structs, each with its own `match` that names every game and has no
//!    `_`, so the compiler asks about a new one.
//! 3. **Inherit only from a real relative.** `..FLEET_OPS` for Roots, which is built on it. A game that is
//!    nobody's variant is written out in full, so that a new field makes someone choose for it.
//! 4. **Grade each value where it is set**, never for the whole file: weak evidence must not look strong.
//! 5. Name fields and variants for what happens, so that the line that asks reads without this file. A bool is
//!    fine where the question is yes or no. Compare where the rule is used; write a method only where two
//!    callers share it or the test would otherwise need a whole match ([`YardAccess::allows`]).
//! 6. A value that only one behaviour uses belongs into that variant ([`Berth::Beside`]).
//! 7. A key that a unit or a mod sets stays where it is read, on top of the rule.
//! 8. Two places that disagree today get two fields next to each other, a test at each place, and a line in
//!    `docs/todo/`. The conversion changes no behaviour.

use sta_content::Profile;
use sta_core::{EntityId, Fixed};

use super::service::ROOTS_EXTRA_REACH;
use super::yard::{FLEET_OPS_QUEUE_WEIGHT, STOCK_QUEUE_WEIGHT, YardCandidate, select_repair_yard};

// At a yard.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct YardRules {
    /// Whose yards take a ship in: what the simulation does.
    pub access: YardAccess,
    /// Whose yards the pointer, the HUD and a right-click offer. It should equal `access`; in stock Armada II it
    /// does not. Kept as it was until the original is checked.
    pub offered_access: YardAccess,
    /// Which yard a ship takes when the order names none.
    pub choice: YardChoice,
    /// How much further out a yard serves a ship and lets it wait.
    pub extra_reach: Fixed,
    pub second_order_keeps_place: bool,
    pub refills_special_energy: bool,
    pub berth: Berth,
    pub shields: ShieldRepair,
}

/// Whose yards a ship may repair at. Its own always.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum YardAccess {
    OwnOnly,
    TeamMates,
    ConfirmedAllies,
    /// A confirmed ally's once its `alliedRepairUpgrade` is built; at a computer player's yard whose class
    /// names one, at once.
    AlliesWithUpgrade,
}

/// The yard's owner as the ship's owner sees them.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct YardOwner {
    pub own: bool,
    pub team_mate: bool,
    pub confirmed_ally: bool,
    pub upgrade_opens: bool,
}

impl YardAccess {
    pub fn allows(self, yard: YardOwner) -> bool {
        yard.own || match self {
            YardAccess::OwnOnly => false,
            YardAccess::TeamMates => yard.team_mate,
            YardAccess::ConfirmedAllies => yard.confirmed_ally,
            YardAccess::AlliesWithUpgrade => yard.confirmed_ally && yard.upgrade_opens,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum YardChoice {
    Nearest,
    /// The least travel time, each ship already queued counting as `queue_weight` seconds.
    ShortestWait { queue_weight: u32 },
}

impl YardChoice {
    pub fn pick(self, yards: &[YardCandidate], speed: Fixed) -> Option<EntityId> {
        match self {
            YardChoice::Nearest => yards.iter().min_by_key(|y| (y.surface_distance, y.id)).map(|y| y.id),
            YardChoice::ShortestWait { queue_weight } => select_repair_yard(yards, speed, queue_weight),
        }
    }
}

/// How a ship lies at the yard's repair hardpoint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Berth {
    /// No berth: a ship is served near the yard.
    None,
    /// The yard's docking buffer behind the hardpoint, and only at a yard that has one.
    Behind,
    /// Beside the hardpoint, on the side `repairSide` names, else `default_side` ([`super::a2_dock_offset`]'s
    /// mask: 2 left, 0 no side); without a hardpoint, ahead of the yard.
    Beside { default_side: i32 },
}

/// Shields at a yard and under a beam that restores them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ShieldRepair {
    AtOnce,
    /// The craft's `shieldDelay` runs out first, at the repair's pace.
    AfterShieldDelay,
}

impl YardRules {
    const ARMADA_1: YardRules = YardRules {
        access: YardAccess::ConfirmedAllies, // ?
        offered_access: YardAccess::ConfirmedAllies, // ?
        choice: YardChoice::Nearest, // ?
        extra_reach: Fixed::ZERO, // ours, as the reach itself
        second_order_keeps_place: false, // ?
        refills_special_energy: false, // ?
        berth: Berth::Behind, // S; without `dockingBuffer` interim
        shields: ShieldRepair::AtOnce, // ?
    };

    const ARMADA_2: YardRules = YardRules {
        access: YardAccess::OwnOnly, // S
        offered_access: YardAccess::TeamMates, // ?; contradicts `access`
        choice: YardChoice::ShortestWait { queue_weight: STOCK_QUEUE_WEIGHT }, // S
        extra_reach: Fixed::ZERO, // ours, as the reach itself
        second_order_keeps_place: false, // ?
        refills_special_energy: false, // ?
        berth: Berth::Beside { default_side: 2 }, // S
        shields: ShieldRepair::AfterShieldDelay, // S
    };

    const FLEET_OPS: YardRules = YardRules {
        access: YardAccess::AlliesWithUpgrade, // S
        offered_access: YardAccess::AlliesWithUpgrade, // S
        choice: YardChoice::ShortestWait { queue_weight: FLEET_OPS_QUEUE_WEIGHT }, // S
        ..YardRules::ARMADA_2
    };

    const ROOTS: YardRules = YardRules {
        extra_reach: ROOTS_EXTRA_REACH, // C
        second_order_keeps_place: true, // C
        refills_special_energy: true, // C
        berth: Berth::Beside { default_side: 0 }, // S
        ..YardRules::FLEET_OPS
    };

    /// All ours.
    const NATIVE: YardRules = YardRules {
        access: YardAccess::TeamMates,
        offered_access: YardAccess::TeamMates,
        choice: YardChoice::ShortestWait { queue_weight: STOCK_QUEUE_WEIGHT },
        extra_reach: Fixed::ZERO,
        second_order_keeps_place: false,
        refills_special_energy: false,
        berth: Berth::None,
        shields: ShieldRepair::AtOnce,
    };

    pub fn of(profile: Profile) -> &'static YardRules {
        match profile {
            Profile::Sta1Classic => &Self::ARMADA_1,
            Profile::Sta2Classic => &Self::ARMADA_2,
            Profile::Fo3 | Profile::FleetOps4 => &Self::FLEET_OPS,
            Profile::Fo4 => &Self::ROOTS,
            Profile::Native => &Self::NATIVE,
        }
    }
}

// Damaged systems, wherever they are repaired.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SystemRules {
    /// What `<system>RepairTime` is the time for.
    pub repair_time: RepairTime,
    /// A system whose ODF has no `<system>RepairTime`, at a yard or under a repair ship's beam.
    pub without_repair_time: WithoutRepairTime,
    pub passive: PassiveRepair,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RepairTime {
    PerHitPoint,
    WholeSystem,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WithoutRepairTime {
    WholeAtOnce,
    /// The engine's built-in time per point (`super::passive::ABSENT_SECONDS_PER_POINT`).
    BuiltInTime,
}

/// Damaged systems mending on their own, without a yard or a repair ship.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PassiveRepair {
    Never,
    /// Special weapons neither stop it nor speed it up. A system at no hit points that a script left switched
    /// on does not mend.
    IgnoresEffects,
    /// A timed or permanent switch-off stops it, the timed hyper effect speeds it up.
    HeedsEffects,
}

impl SystemRules {
    const ARMADA_1: SystemRules = SystemRules {
        repair_time: RepairTime::WholeSystem, // S
        without_repair_time: WithoutRepairTime::WholeAtOnce, // ?
        passive: PassiveRepair::IgnoresEffects, // M
    };

    const ARMADA_2: SystemRules = SystemRules {
        repair_time: RepairTime::PerHitPoint, // S
        without_repair_time: WithoutRepairTime::BuiltInTime, // S
        passive: PassiveRepair::HeedsEffects, // S
    };

    /// All ours.
    const NATIVE: SystemRules = SystemRules {
        repair_time: RepairTime::PerHitPoint,
        without_repair_time: WithoutRepairTime::WholeAtOnce,
        passive: PassiveRepair::Never,
    };

    pub fn of(profile: Profile) -> &'static SystemRules {
        match profile {
            Profile::Sta1Classic => &Self::ARMADA_1,
            Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => &Self::ARMADA_2,
            Profile::Native => &Self::NATIVE,
        }
    }
}

// Repair ships.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RepairShipRules {
    /// Only the repair ship controller carries out a repair order and looks for work, and it looks for work
    /// only with special-weapon autonomy above the lowest. Else the class label is enough for an order, and
    /// the craft controller looks for work.
    pub needs_repair_controller: bool,
    /// What an idle repair ship does at medium movement autonomy. At high it looks for work, at low never.
    pub at_medium_autonomy: AtMediumAutonomy,
    pub beams_while_cloaked: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AtMediumAutonomy {
    NoSearch,
    /// It looks for work but does not move for what it found: it beams while the target is in range.
    SearchesInPlace,
}

impl RepairShipRules {
    const ARMADA_1: RepairShipRules = RepairShipRules {
        needs_repair_controller: false, // ?
        at_medium_autonomy: AtMediumAutonomy::NoSearch, // ?
        beams_while_cloaked: true, // ?
    };

    const ARMADA_2: RepairShipRules = RepairShipRules {
        needs_repair_controller: true, // S
        at_medium_autonomy: AtMediumAutonomy::NoSearch, // S
        beams_while_cloaked: true, // ?
    };

    const FLEET_OPS: RepairShipRules = RepairShipRules {
        beams_while_cloaked: false, // S
        ..RepairShipRules::ARMADA_2
    };

    const ROOTS: RepairShipRules = RepairShipRules {
        at_medium_autonomy: AtMediumAutonomy::SearchesInPlace, // S
        ..RepairShipRules::FLEET_OPS
    };

    /// All ours.
    const NATIVE: RepairShipRules = RepairShipRules {
        needs_repair_controller: false,
        at_medium_autonomy: AtMediumAutonomy::NoSearch,
        beams_while_cloaked: true,
    };

    pub fn of(profile: Profile) -> &'static RepairShipRules {
        match profile {
            Profile::Sta1Classic => &Self::ARMADA_1,
            Profile::Sta2Classic => &Self::ARMADA_2,
            Profile::Fo3 | Profile::FleetOps4 => &Self::FLEET_OPS,
            Profile::Fo4 => &Self::ROOTS,
            Profile::Native => &Self::NATIVE,
        }
    }
}

// The computer player's damaged ships.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RetreatRules {
    pub retreats: Retreats,
    pub measured_by: RetreatMeasure,
    pub without_yard: WithoutYard,
}

/// When a computer player's damaged ship leaves for repair.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Retreats {
    Never,
    WhileAttacking,
    WhileAttackingOrIdle,
}

/// Which pool tells that a ship is damaged enough.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RetreatMeasure {
    Shields,
    /// The shields when they are the larger pool, else the hull.
    LargerPool,
}

/// What a retreating ship does when no yard takes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WithoutYard {
    CarriesOn,
    WarpsToBase,
}

impl RetreatRules {
    const ARMADA_1: RetreatRules = RetreatRules {
        retreats: Retreats::WhileAttacking, // S
        measured_by: RetreatMeasure::Shields, // S
        without_yard: WithoutYard::CarriesOn, // S
    };

    const ARMADA_2: RetreatRules = RetreatRules {
        retreats: Retreats::WhileAttackingOrIdle, // S
        measured_by: RetreatMeasure::Shields, // S
        without_yard: WithoutYard::CarriesOn, // S
    };

    const FLEET_OPS: RetreatRules = RetreatRules {
        measured_by: RetreatMeasure::LargerPool, // S
        without_yard: WithoutYard::WarpsToBase, // S that it warps; interim which point it warps to
        ..RetreatRules::ARMADA_2
    };

    /// All ours. With `Never`, the other two are not asked.
    const NATIVE: RetreatRules = RetreatRules {
        retreats: Retreats::Never,
        measured_by: RetreatMeasure::Shields,
        without_yard: WithoutYard::CarriesOn,
    };

    pub fn of(profile: Profile) -> &'static RetreatRules {
        match profile {
            Profile::Sta1Classic => &Self::ARMADA_1,
            Profile::Sta2Classic => &Self::ARMADA_2,
            Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => &Self::FLEET_OPS,
            Profile::Native => &Self::NATIVE,
        }
    }
}
