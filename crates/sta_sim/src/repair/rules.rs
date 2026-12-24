//! What each game does about repair. [`RepairRules::of`] is the only place that knows the games; the rest of
//! the repair code asks the rule and never the game.
//!
//! Unless a rule says otherwise it is read from the game's executable or hook, static; **ours** is STA64's own
//! choice.
//!
//! # The next subject's `rules.rs`
//!
//! 1. List every place in the subject that asks for the game, and what each game gets there.
//! 2. Write one field per question, not per place. Name an enum variant for what happens, not for a game. A
//!    number is a number; a bool is only for something a game has or has not.
//! 3. Answers that always change together because one engine does them together are one enum.
//! 4. Write one game out in full, and the others as the difference from their closest relative
//!    (`..ARMADA_2`). The `match` in `of` names every game and has no `_`, so the compiler asks about a new one.
//! 5. Where a few facts decide, the decision is a method here ([`YardAccess::admits`]) and its test names no
//!    game. Where it needs the whole match, `match` on the rule where it is used. Do not build a struct of
//!    facts for one caller.
//! 6. A key a unit or a mod sets stays where it is read, on top of the rule:
//!    `key.unwrap_or(rules.default_side)`.
//! 7. Two places that disagree today get two fields, next to each other, and a line in `docs/todo/`. The
//!    conversion changes no behaviour.

use sta_content::Profile;
use sta_core::{EntityId, Fixed};

use super::service::ROOTS_EXTRA_REACH;
use super::yard::{FLEET_OPS_QUEUE_WEIGHT, STOCK_QUEUE_WEIGHT, YardCandidate, select_repair_yard};
use crate::controller::IdleRoutine;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RepairRules {
    // At a yard.
    /// The yards a ship may repair at: what the simulation does.
    pub yards: YardAccess,
    /// The yards the pointer, the HUD and a right-click offer. It should equal `yards`. In stock Armada II it
    /// does not: a team mate's yard is offered and then refused. Kept as it was until the original is checked.
    pub yards_offered: YardAccess,
    /// Which yard a ship takes when the order names none.
    pub yard_choice: YardChoice,
    /// How much further out a yard serves a ship and lets it wait.
    pub extra_reach: Fixed,
    /// A second repair order leaves a queued ship its yard and its place (changelog, not measured).
    pub reorder_keeps_place: bool,
    /// The yard fills up the special energy of a ship it has finished (changelog, not measured).
    pub refills_energy: bool,
    pub berth: Berth,
    /// The `repairSide` of a yard whose ODF has none (2 the left one, 0 none: [`super::a2_dock_offset`]); only
    /// [`Berth::Beside`] uses it.
    pub default_side: i32,
    pub shields: ShieldRepair,

    // Systems.
    pub system_time: SystemTime,
    /// A system whose ODF has no `<system>RepairTime`, at a yard or under a repair ship's beam.
    pub untimed_system: UntimedSystem,
    pub passive: PassiveRepair,

    // Repair ships.
    pub repair_ships: RepairShips,
    pub own_search: OwnSearch,
    pub beams_while_cloaked: bool,

    // The computer player's damaged ships.
    pub retreat: Retreat,
    pub retreat_measure: RetreatMeasure,
    pub without_yard: WithoutYard,
}

/// Whose yards a ship may repair at. Its own always.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum YardAccess {
    OwnOnly,
    /// Those of every player on the team (ours).
    TeamMates,
    ConfirmedAllies,
    /// A confirmed ally's once its `alliedRepairUpgrade` is built; at a computer player's yard whose class
    /// names one, at once.
    OpenedByAllies,
}

/// What [`YardAccess`] asks about a yard's owner and the ship's.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct YardOwner {
    pub own: bool,
    pub team_mate: bool,
    pub confirmed_ally: bool,
    pub opened: bool,
}

impl YardAccess {
    pub fn admits(self, yard: YardOwner) -> bool {
        yard.own || match self {
            YardAccess::OwnOnly => false,
            YardAccess::TeamMates => yard.team_mate,
            YardAccess::ConfirmedAllies => yard.confirmed_ally,
            YardAccess::OpenedByAllies => yard.confirmed_ally && yard.opened,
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
    /// No berth: a ship is served near the yard (ours).
    None,
    /// The yard's docking buffer behind the hardpoint, and only at a yard that has one.
    Behind,
    /// Beside the hardpoint, on the side `repairSide` names; without a hardpoint, ahead of the yard.
    Beside,
}

/// Shields at a yard and under a beam that restores them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ShieldRepair {
    AtOnce,
    /// The craft's `shieldDelay` runs out first, at the repair's pace.
    AfterShieldDelay,
}

/// What `<system>RepairTime` is the time for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SystemTime {
    PerHitPoint,
    WholeSystem,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum UntimedSystem {
    /// Whole at once (not measured).
    Instant,
    /// The engine's built-in time per point (`super::passive::ABSENT_SECONDS_PER_POINT`).
    BuiltInTime,
}

/// Damaged systems mending on their own, without a yard or a repair ship.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PassiveRepair {
    Never,
    /// Special weapons neither stop it nor speed it up. A system at no hit points that a script left switched
    /// on does not mend (measured).
    IgnoresEffects,
    /// A timed or permanent switch-off stops it, the timed hyper effect speeds it up.
    HeedsEffects,
}

/// What makes a unit of the repair ship class act as one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RepairShips {
    /// The class label is enough.
    ByClass,
    /// Only the repair ship controller carries out a repair order and looks for work, the latter with
    /// special-weapon autonomy above the lowest. Any other controller accepts the order and does nothing.
    ByController,
}

impl RepairShips {
    pub fn follows_order(self, routine: IdleRoutine) -> bool {
        self == RepairShips::ByClass || routine == IdleRoutine::Repair
    }

    pub fn looks_for_work(self, routine: IdleRoutine, special_autonomy: u8) -> bool {
        match self {
            RepairShips::ByClass => routine == IdleRoutine::Craft,
            RepairShips::ByController => routine == IdleRoutine::Repair && special_autonomy > 0,
        }
    }
}

/// The movement autonomy (0 to 2) at which an idle repair ship looks for work.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OwnSearch {
    High,
    /// At medium too, where it does not move for what it found: it beams while the target is in range.
    MediumInPlace,
}

impl OwnSearch {
    pub fn runs_at(self, autonomy: u8) -> bool {
        autonomy >= 2 || self.stays_put_at(autonomy)
    }

    /// Whether the ship keeps its place for a target it found itself.
    pub fn stays_put_at(self, autonomy: u8) -> bool {
        self == OwnSearch::MediumInPlace && autonomy == 1
    }
}

/// When a computer player's damaged ship leaves for repair.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Retreat {
    Never,
    WhileAttacking,
    AttackingOrIdle,
}

/// Which pool tells that a ship is damaged enough to retreat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RetreatMeasure {
    Shields,
    /// The shields when they are the larger pool, else the hull.
    LargerPool,
}

impl RetreatMeasure {
    pub fn is_hull(self, max_shields: Fixed, max_hull: Fixed) -> bool {
        self == RetreatMeasure::LargerPool && max_shields <= max_hull
    }
}

/// What a retreating ship does when no yard takes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WithoutYard {
    CarryOn,
    WarpToBase,
}

const ARMADA_2: RepairRules = RepairRules {
    yards: YardAccess::OwnOnly,
    yards_offered: YardAccess::TeamMates, // Not what `yards` says: see the field.
    yard_choice: YardChoice::ShortestWait { queue_weight: STOCK_QUEUE_WEIGHT },
    extra_reach: Fixed::ZERO,
    reorder_keeps_place: false,
    refills_energy: false,
    berth: Berth::Beside,
    default_side: 2,
    shields: ShieldRepair::AfterShieldDelay,
    system_time: SystemTime::PerHitPoint,
    untimed_system: UntimedSystem::BuiltInTime,
    passive: PassiveRepair::HeedsEffects,
    repair_ships: RepairShips::ByController,
    own_search: OwnSearch::High,
    beams_while_cloaked: true,
    retreat: Retreat::AttackingOrIdle,
    retreat_measure: RetreatMeasure::Shields,
    without_yard: WithoutYard::CarryOn,
};

const FLEET_OPS: RepairRules = RepairRules {
    yards: YardAccess::OpenedByAllies,
    yards_offered: YardAccess::OpenedByAllies,
    yard_choice: YardChoice::ShortestWait { queue_weight: FLEET_OPS_QUEUE_WEIGHT },
    beams_while_cloaked: false,
    retreat_measure: RetreatMeasure::LargerPool,
    without_yard: WithoutYard::WarpToBase,
    ..ARMADA_2
};

const ROOTS: RepairRules = RepairRules {
    extra_reach: ROOTS_EXTRA_REACH,
    reorder_keeps_place: true,
    refills_energy: true,
    default_side: 0,
    own_search: OwnSearch::MediumInPlace,
    ..FLEET_OPS
};

const ARMADA_1: RepairRules = RepairRules {
    yards: YardAccess::ConfirmedAllies,
    yards_offered: YardAccess::ConfirmedAllies,
    yard_choice: YardChoice::Nearest,
    berth: Berth::Behind,
    shields: ShieldRepair::AtOnce,
    system_time: SystemTime::WholeSystem,
    untimed_system: UntimedSystem::Instant,
    passive: PassiveRepair::IgnoresEffects,
    repair_ships: RepairShips::ByClass,
    retreat: Retreat::WhileAttacking,
    ..ARMADA_2
};

/// STA64's own profile (ours).
const NATIVE: RepairRules = RepairRules {
    yards: YardAccess::TeamMates,
    berth: Berth::None,
    shields: ShieldRepair::AtOnce,
    untimed_system: UntimedSystem::Instant,
    passive: PassiveRepair::Never,
    repair_ships: RepairShips::ByClass,
    retreat: Retreat::Never,
    ..ARMADA_2
};

impl RepairRules {
    pub fn of(profile: Profile) -> &'static RepairRules {
        match profile {
            Profile::Sta1Classic => &ARMADA_1,
            Profile::Sta2Classic => &ARMADA_2,
            Profile::Fo3 | Profile::FleetOps4 => &FLEET_OPS,
            Profile::Fo4 => &ROOTS,
            Profile::Native => &NATIVE,
        }
    }
}
