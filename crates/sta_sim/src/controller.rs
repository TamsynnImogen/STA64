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
//! - The other controllers (colony ship, trader, salvage, repair ship, cargo ship, mine, missile,
//!   fighter) are not traced as to their idle routine: STA64 keeps the class label's routine for
//!   them.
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
    /// The craft controller's: idle fire, assist and repair.
    Craft,
    /// The starbase controller's: idle fire in place only.
    Starbase,
}

/// The idle routine `def` runs (see the module docs).
pub fn idle_routine(db: &ContentDb, def: &UnitDef) -> IdleRoutine {
    let by_controller = db.profile().is_armada2();
    if by_controller && def.orders_refused {
        return IdleRoutine::Passive;
    }
    match def.controller.filter(|_| by_controller) {
        Some(Controller::Starbase) => IdleRoutine::Starbase,
        Some(Controller::Craft) => IdleRoutine::Craft,
        _ if EntityKind::of_def(def) == EntityKind::Station => IdleRoutine::Starbase,
        _ => IdleRoutine::Craft,
    }
}

/// Whether `def` acts on its own at all: false only for a [`IdleRoutine::Passive`] unit.
pub fn acts_on_its_own(db: &ContentDb, def: &UnitDef) -> bool {
    idle_routine(db, def) != IdleRoutine::Passive
}
