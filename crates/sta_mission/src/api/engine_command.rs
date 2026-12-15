//! The Armada II engine's command handler for the commands it gives without reading the target
//! (#2028, batch C2). Every Armada II family call that hands the engine a raw `AiCommand` number
//! ends there: `CommandAllShips` (no target), `SetCommandWhatWhoVO` and `SetCommandWhatWhoParamVO`
//! (the target object), and MMM's `unit:giveOrder(Order.X, ...)` in Roots, which calls the engine's
//! command setter with the point, object or path, and `SetCommandWhatWhoParamVO` with the unit
//! itself as the object when no target is given (MMM loader source, read).
//!
//! Rules, from the craft command handler of the stock executable (read from the executable,
//! static; the Fleet Operations hooks and Roots' patched executable leave these cases as they are,
//! apart from the fleet membership rules of #2028 C3):
//!
//! - STOP (3), GET_REPAIR (17), SEARCH_AND_DESTROY (22) and SCOUT (24) read only the command
//!   number: a target given with them is ignored. They are the orders of `Stop(unit)`,
//!   `GetRepair(unit)`, `SearchAndDestroy(unit)` and `Scout(unit)`.
//! - RED_ALERT, YELLOW_ALERT and GREEN_ALERT (27 to 29) set the craft's alert level, as the player's
//!   alert buttons do. Yellow and green also drop the craft's current target in the original; the
//!   sim's Armada II alert order does not yet (TODO in `docs/todo/mission-script-commands.md`).
//! - SPECIAL_WEAPON_AUTONOMY_NONE/MED/HIGH (46 to 48) and MOVE_LOW/MED/HIGH (49 to 51) set the
//!   autonomy level and then give the craft STOP (the existing `giveOrder` rule, LUA-36).
//!
//! The commands that use their target (GO, ATTACK, MINE, GUARD, BUILD, the trade and colony
//! commands) are mapped by each call, which knows what kind of target it has.

use sta_core::EntityId;
use sta_sim::command::{AlertState, AutonomyKind, AutonomyLevel, Order};

/// `AiCommand` numbers of the Armada II family (the executable's name table).
pub(crate) mod cmd {
    pub const STOP: i64 = 3;
    pub const GO: i64 = 4;
    pub const GO_SINGLE: i64 = 5;
    pub const ATTACK: i64 = 6;
    pub const GET_REPAIR: i64 = 17;
    pub const MINE: i64 = 21;
    pub const SEARCH_AND_DESTROY: i64 = 22;
    pub const GUARD: i64 = 23;
    pub const SCOUT: i64 = 24;
    pub const BUILD: i64 = 25;
    pub const RED_ALERT: i64 = 27;
    pub const YELLOW_ALERT: i64 = 28;
    pub const GREEN_ALERT: i64 = 29;
    pub const START_TRADE: i64 = 34;
    pub const END_TRADE: i64 = 35;
    pub const GIVE_RESOURCE: i64 = 37;
    pub const GO_WARP: i64 = 43;
    pub const GO_WARP_SINGLE: i64 = 44;
    pub const SPECIAL_WEAPON_NONE: i64 = 46;
    pub const SPECIAL_WEAPON_MED: i64 = 47;
    pub const SPECIAL_WEAPON_HIGH: i64 = 48;
    pub const MOVE_LOW: i64 = 49;
    pub const MOVE_MED: i64 = 50;
    pub const MOVE_HIGH: i64 = 51;
    /// Highest `AiCommand` value.
    pub const LAST: i64 = 56;
}

/// A command the engine carries out without reading its target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Untargeted {
    Stop,
    Repair,
    SearchAndDestroy,
    Scout,
    Alert(AlertState),
    /// The level, then STOP.
    Autonomy(AutonomyKind, AutonomyLevel),
}

impl Untargeted {
    /// The engine command `command`, when it is one that ignores its target.
    pub(crate) fn of(command: i64) -> Option<Self> {
        use AutonomyKind::{Movement, SpecialWeapon};
        use AutonomyLevel::{High, Low, Medium};
        Some(match command {
            cmd::STOP => Self::Stop,
            cmd::GET_REPAIR => Self::Repair,
            cmd::SEARCH_AND_DESTROY => Self::SearchAndDestroy,
            cmd::SCOUT => Self::Scout,
            cmd::RED_ALERT => Self::Alert(AlertState::Red),
            cmd::YELLOW_ALERT => Self::Alert(AlertState::Yellow),
            cmd::GREEN_ALERT => Self::Alert(AlertState::Green),
            cmd::SPECIAL_WEAPON_NONE => Self::Autonomy(SpecialWeapon, Low),
            cmd::SPECIAL_WEAPON_MED => Self::Autonomy(SpecialWeapon, Medium),
            cmd::SPECIAL_WEAPON_HIGH => Self::Autonomy(SpecialWeapon, High),
            cmd::MOVE_LOW => Self::Autonomy(Movement, Low),
            cmd::MOVE_MED => Self::Autonomy(Movement, Medium),
            cmd::MOVE_HIGH => Self::Autonomy(Movement, High),
            _ => return None,
        })
    }

    /// The sim orders for one unit, in the order they are sent.
    pub(crate) fn orders(self, id: EntityId) -> Vec<Order> {
        let units = vec![id];
        match self {
            Self::Stop => vec![Order::Stop { units }],
            Self::Repair => vec![Order::Repair { units, yard: None }],
            Self::SearchAndDestroy => vec![Order::SearchAndDestroy { units }],
            Self::Scout => vec![Order::Scout { units }],
            Self::Alert(level) => vec![Order::Alert { units, level }],
            Self::Autonomy(kind, level) => vec![Order::Autonomy { units, kind, level }, Order::Stop { units: vec![id] }],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_commands_that_ignore_their_target_map() {
        let mapped: Vec<i64> = (0..=cmd::LAST).filter(|&n| Untargeted::of(n).is_some()).collect();
        assert_eq!(mapped, [3, 17, 22, 24, 27, 28, 29, 46, 47, 48, 49, 50, 51]);
    }

    #[test]
    fn autonomy_sets_the_level_then_stops() {
        let id = EntityId(7);
        let orders = Untargeted::of(cmd::MOVE_MED).unwrap().orders(id);
        assert_eq!(
            orders,
            [
                Order::Autonomy { units: vec![id], kind: AutonomyKind::Movement, level: AutonomyLevel::Medium },
                Order::Stop { units: vec![id] },
            ]
        );
        assert_eq!(Untargeted::of(cmd::GREEN_ALERT).unwrap().orders(id), [Order::Alert { units: vec![id], level: AlertState::Green }]);
    }
}
