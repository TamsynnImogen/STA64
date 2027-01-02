//! The behaviour controller's idle routine (`aiName`, #2400).
//!
//! Rules (Armada II family: stock Armada II, Fleet Operations 3.x, 4.0 and Roots, the same
//! dispatch in every engine; read from the executables, static):
//!
//! - The controller an object's `aiName` attaches runs its orders and its idle routine. The idle
//!   routine is the only place an idle object picks a target and fires on its own. An object
//!   without a controller ([`sta_content::UnitDef::orders_refused`]) is **passive**: it picks no
//!   target, fires nothing, casts no automatic special, joins no fight and repairs no one on its
//!   own, and the select-next-ship cycle passes over it (the cycle's list keeps only objects that
//!   have a controller). Click and box selection still pick it.
//! - The idle routine is the controller's, not the class label's: the starbase controller fires
//!   in place at what the target choice gives it and runs neither the idle assist (the chase of
//!   a fight nearby) nor the idle repair; the craft controller runs both. A station that names the
//!   craft controller runs the craft's routine, a craft that names the starbase controller the
//!   starbase's. Both share the target choice and the alert gate (green never, yellow within
//!   [`crate::alert::YELLOW_WINDOW_TICKS`] of an enemy hit, red always), which STA64 already
//!   applies to every unit (`alert`).
//! - The other controllers run the craft controller's idle routine with changes of their own
//!   (#2400, read from the executables, static):
//!   - colony ship, cargo ship, missile and salvage: the craft's routine, whatever the class label
//!     (a station naming one does not take the starbase's routine). Their own states (colonizing,
//!     trading, the missile's special attack, an unowned scavenger's towing) are their roles'.
//!   - repair ship: the craft's routine, and the idle repair search is this controller's alone
//!     (`repair::ship`; Roots' craft routine adds none): it runs with a special-weapon autonomy
//!     above the lowest at high movement autonomy, under Roots at medium too. Only this
//!     controller carries out a repair order; the craft controller accepts it and does nothing.
//!   - Roots' craft routine also sends an idle freighter of a seat no computer player runs, whose
//!     class carries the marker, mining on every update (`economy::freight_rules`).
//!   - trader: never fights. It picks no target, fires nothing and casts no special on its own,
//!     joins no fight and repairs no one; it still carries out the orders it is given.
//!   - mine: carries out no order (the order is stored and never acted on, as without a
//!     controller), and neither fires through the craft's routine nor casts on its own; the mine
//!     array's chase and return home are this controller's (`mine_array`), so a mine array that
//!     names another controller never chases. It is no craft process: it never takes up a
//!     command, so the mission queries see it in no mode and its current command stays none.
//!   - fighter (the Fleet Operations hooks'): the craft's routine plus its guard
//!     of the carrier, which reads the carrier table and threat range from the fighter class's
//!     own record (read from the hooks, static). On another class those places hold that class's
//!     other data or lie past its record, so the original has no defined guard there; STA64 runs
//!     the guard (`fleet_ops4`) only for the fighter class and the craft's routine for the rest.
//!     An idle fighter with a carrier circles it and joins no fight but its carrier's; it fires on
//!     its own under Roots only, while the carrier allows it (`Sim::fighters_holding_idle_fire`).
//! - A hidden helper object of class `pod` that names a controller (the original's research pod is
//!   a craft) runs it: its specials are cast on its own as that routine allows (the starbase
//!   controller's only for a computer player, `specials::automatic`).
//!
//! Armada I (whose engine registers only the craft, starbase and salvage controllers) and STA64's
//! own profile keep the class label's routine, and a unit without a controller there is not
//! passive beyond refusing orders (Armada I's idle routine not traced).

use sta_content::{ContentDb, Controller, UnitDef};

use crate::world::EntityKind;

/// Which idle routine a unit runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdleRoutine {
    /// No controller: nothing happens on the unit's own initiative.
    Passive,
    /// The craft controller's: idle fire, assist and repair (and the colony ship, cargo ship,
    /// missile, salvage and fighter controllers').
    Craft,
    /// The starbase controller's: idle fire in place only.
    Starbase,
    /// The repair ship controller's: the craft's, plus the idle repair search.
    Repair,
    /// The trader controller's: never fights.
    Trader,
    /// The mine controller's: takes no orders and fires nothing through the craft's routine.
    Mine,
}

impl IdleRoutine {
    /// Whether the unit picks targets, fires and casts specials on its own.
    pub fn fights_on_its_own(self) -> bool {
        matches!(self, IdleRoutine::Craft | IdleRoutine::Starbase | IdleRoutine::Repair)
    }

    /// Whether the unit runs the craft's idle assist (the chase of a fight nearby).
    pub fn assists(self) -> bool {
        matches!(self, IdleRoutine::Craft | IdleRoutine::Repair)
    }
}

/// The idle routine `def` runs (see the module docs).
pub fn idle_routine(db: &ContentDb, def: &UnitDef) -> IdleRoutine {
    let by_controller = db.profile().is_armada2();
    if by_controller && def.orders_refused {
        return IdleRoutine::Passive;
    }
    match def.controller.filter(|_| by_controller) {
        Some(Controller::Starbase) => IdleRoutine::Starbase,
        Some(Controller::RepairShip) => IdleRoutine::Repair,
        Some(Controller::Trader) => IdleRoutine::Trader,
        Some(Controller::Mine) => IdleRoutine::Mine,
        Some(Controller::Craft | Controller::ColonyShip | Controller::CargoShip | Controller::Missile
            | Controller::Salvage | Controller::Fighter) => IdleRoutine::Craft,
        None if EntityKind::of_def(def) == EntityKind::Station => IdleRoutine::Starbase,
        None => IdleRoutine::Craft,
    }
}

/// Whether `def` has a controller that acts at all: false only for a [`IdleRoutine::Passive`]
/// unit (the select-next-ship cycle's test).
pub fn acts_on_its_own(db: &ContentDb, def: &UnitDef) -> bool {
    idle_routine(db, def) != IdleRoutine::Passive
}

/// Whether `def` picks targets, fires and casts specials on its own
/// ([`IdleRoutine::fights_on_its_own`]).
pub fn fights_on_its_own(db: &ContentDb, def: &UnitDef) -> bool {
    idle_routine(db, def).fights_on_its_own()
}

/// Whether `def` carries out the orders it is given: false without a controller and for the mine
/// controller in the Armada II family (the order is stored and never acted on); Armada I refuses
/// orders only without a controller. STA64's own profile takes every order.
pub fn refuses_orders(db: &ContentDb, def: &UnitDef) -> bool {
    def.orders_refused || idle_routine(db, def) == IdleRoutine::Mine
}

/// Whether `def` takes up the commands it is given as its current command, as every craft-type
/// controller does. Armada II family: false without a controller and for the mine controller,
/// whose current command stays the none it was created with (read from the executable, static;
/// Roots' executable leaves both as stock), so the mission queries see such an object in no
/// mode. Armada I and STA64's own profile: always true.
pub fn takes_up_commands(db: &ContentDb, def: &UnitDef) -> bool {
    !db.profile().is_armada2() || !matches!(idle_routine(db, def), IdleRoutine::Passive | IdleRoutine::Mine)
}

/// Rule: the class label of the helper object the Armada II family places as a craft (its research
/// pod), whose controller runs like any craft's (read from the executable, static).
const POD_CLASS: &str = "pod";

/// Armada II family: whether `def` is a helper pod that names a controller, which then runs
/// although STA64 keeps the pod as a prop (see the module docs).
pub fn pod_runs_controller(db: &ContentDb, def: &UnitDef) -> bool {
    db.profile().is_armada2() && def.class.0 == POD_CLASS && def.controller.is_some()
}

/// Armada II family: whether `def` has no controller at all, so that its alert, autonomy and
/// mode read the engine's fixed answers (`alert`, `orders`).
pub fn without_controller(db: &ContentDb, def: &UnitDef) -> bool {
    db.profile().is_armada2() && def.orders_refused
}
