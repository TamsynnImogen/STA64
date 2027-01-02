//! The Armada II engine's command handler, as the calls that hand it a raw `AiCommand` number reach
//! it (#2028 batch C2, #2942): `CommandAllShips` (no target), `SetCommandWhatWhoVO` and
//! `SetCommandWhatWhoParamVO` (the target object), and MMM's `unit:giveOrder(Order.X, ...)` in Roots,
//! which calls the engine's command setter with the point, object or path, and
//! `SetCommandWhatWhoParamVO` with the unit itself as the object when no target is given (MMM loader
//! source, read).
//!
//! Rules, from the craft command handler of the stock executable (read from the executable,
//! static; the Fleet Operations hooks and Roots' patched executable leave these cases as they are,
//! apart from the fleet membership rules of #2028 C3):
//!
//! - STOP (3), RECREW (15), GET_REPAIR (17), DECOMMISSION (20), SEARCH_AND_DESTROY (22), SCOUT (24)
//!   and GET_SUPER_REPAIR (53) read only the command number: a target given with them is ignored.
//!   They are the orders of the player's buttons.
//! - RED_ALERT, YELLOW_ALERT and GREEN_ALERT (27 to 29) set the craft's alert level, as the player's
//!   alert buttons do (`Order::Alert`, which also makes the craft forget its ordered target).
//! - SPECIAL_WEAPON_AUTONOMY_NONE/MED/HIGH (46 to 48) and MOVE_LOW/MED/HIGH (49 to 51) set the
//!   autonomy level and then give the craft STOP (the existing `giveOrder` rule, LUA-36).
//! - Without a target ([`without_target`]): the move commands (GO, GO_SINGLE, GO_WARP,
//!   GO_WARP_SINGLE, WORMHOLE, GO_RALLY_POINT) plan a move to where the craft is and stop on the
//!   next update, FOLLOW and GUARD stop at once, and a producer given BUILD stops: all four are a
//!   stop. ATTACK engages what the craft sees, MINE leaves the node to the freighter's own mining
//!   step, PATROL is a patrol of the one point the craft stands on, SET_RALLY_POINT puts a yard's
//!   rally point on the yard itself, and TRANSPORT ends a transport.
//! - BUILD with a target object and COLONIZE (which needs a planet, and the calls pass craft only)
//!   do nothing.
//! - The other commands are the engine's own (the queue state, formation slots, trading lots, the
//!   weapon queue, a follow whose offset is the target's map position): no stock mission gives
//!   them through these calls, and STA64 counts the call and gives no order ([`Given::Unsupported`]).
//!
//! The commands that use their target (GO, ATTACK, MINE, GUARD, PATROL, the rally point and the
//! trade commands) are mapped by each call, which knows what kind of target it has.

use sta_core::{EntityId, Vec3};
use sta_sim::command::{AlertState, AutonomyKind, AutonomyLevel, Order, Target};

/// `AiCommand` numbers of the Armada II family (the executable's name table).
pub(crate) mod cmd {
    pub const STOP: i64 = 3;
    pub const GO: i64 = 4;
    pub const GO_SINGLE: i64 = 5;
    pub const ATTACK: i64 = 6;
    pub const FOLLOW: i64 = 11;
    pub const TRANSPORT: i64 = 13;
    pub const RECREW: i64 = 15;
    pub const SET_RALLY_POINT: i64 = 16;
    pub const GET_REPAIR: i64 = 17;
    pub const DECOMMISSION: i64 = 20;
    pub const MINE: i64 = 21;
    pub const SEARCH_AND_DESTROY: i64 = 22;
    pub const GUARD: i64 = 23;
    pub const SCOUT: i64 = 24;
    pub const BUILD: i64 = 25;
    pub const PATROL: i64 = 26;
    pub const RED_ALERT: i64 = 27;
    pub const YELLOW_ALERT: i64 = 28;
    pub const GREEN_ALERT: i64 = 29;
    pub const WORMHOLE: i64 = 31;
    pub const GO_RALLY_POINT: i64 = 33;
    pub const START_TRADE: i64 = 34;
    pub const END_TRADE: i64 = 35;
    pub const GIVE_RESOURCE: i64 = 37;
    pub const COLONIZE: i64 = 38;
    pub const GO_WARP: i64 = 43;
    pub const GO_WARP_SINGLE: i64 = 44;
    pub const SPECIAL_WEAPON_NONE: i64 = 46;
    pub const SPECIAL_WEAPON_MED: i64 = 47;
    pub const SPECIAL_WEAPON_HIGH: i64 = 48;
    pub const MOVE_LOW: i64 = 49;
    pub const MOVE_MED: i64 = 50;
    pub const MOVE_HIGH: i64 = 51;
    pub const GET_SUPER_REPAIR: i64 = 53;
    /// Highest `AiCommand` value.
    pub const LAST: i64 = 56;
}

/// A command the engine carries out without reading its target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Untargeted {
    Stop,
    Recrew,
    Repair,
    SuperRepair,
    Decommission,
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
            cmd::RECREW => Self::Recrew,
            cmd::GET_REPAIR => Self::Repair,
            cmd::GET_SUPER_REPAIR => Self::SuperRepair,
            cmd::DECOMMISSION => Self::Decommission,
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
            Self::Recrew => vec![Order::Recrew { units, on: None }],
            Self::Repair => vec![Order::Repair { units, yard: None }],
            Self::SuperRepair => vec![Order::PriorityRepair { units, yard: None }],
            Self::Decommission => vec![Order::Decommission { units, yard: None }],
            Self::SearchAndDestroy => vec![Order::SearchAndDestroy { units }],
            Self::Scout => vec![Order::Scout { units }],
            Self::Alert(level) => vec![Order::Alert { units, level }],
            Self::Autonomy(kind, level) => vec![Order::Autonomy { units, kind, level }, Order::Stop { units: vec![id] }],
        }
    }
}

/// What the engine's command intake does with a command.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Given {
    /// These orders, in the order they are sent (none: the engine does nothing either).
    Orders(Vec<Order>),
    /// One of the engine's own commands: counted, no order.
    Unsupported,
}

/// Whether `command` is one of the move commands.
pub(crate) fn moves(command: i64) -> bool {
    matches!(command, cmd::GO | cmd::GO_SINGLE | cmd::GO_WARP | cmd::GO_WARP_SINGLE | cmd::WORMHOLE | cmd::GO_RALLY_POINT)
}

/// `command` given to the craft `id` at `at` with no target (module docs). `producer`: it builds.
pub(crate) fn without_target(command: i64, id: EntityId, at: Vec3, producer: bool) -> Given {
    let units = vec![id];
    if let Some(command) = Untargeted::of(command) {
        return Given::Orders(command.orders(id));
    }
    Given::Orders(match command {
        n if moves(n) || n == cmd::FOLLOW || n == cmd::GUARD => vec![Order::Stop { units }],
        cmd::BUILD if producer => vec![Order::Stop { units }],
        cmd::BUILD | cmd::COLONIZE => Vec::new(),
        cmd::ATTACK => vec![Order::AttackAny { units }],
        cmd::MINE => vec![Order::Mine { units, node: EntityId::NONE }],
        cmd::PATROL => vec![Order::Patrol { units, points: vec![at] }],
        cmd::SET_RALLY_POINT => vec![Order::Rally { builders: units, at: Target::Point(at) }],
        cmd::TRANSPORT => vec![Order::StopTransport { units }],
        _ => return Given::Unsupported,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_commands_that_ignore_their_target_map() {
        let mapped: Vec<i64> = (0..=cmd::LAST).filter(|&n| Untargeted::of(n).is_some()).collect();
        assert_eq!(mapped, [3, 15, 17, 20, 22, 24, 27, 28, 29, 46, 47, 48, 49, 50, 51, 53]);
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

    #[test]
    fn a_command_without_a_target_is_a_stop_an_order_of_its_own_or_one_of_the_engines_own() {
        let (id, at) = (EntityId(7), Vec3::ZERO);
        let stop = Given::Orders(vec![Order::Stop { units: vec![id] }]);
        for n in [cmd::GO, cmd::GO_SINGLE, cmd::GO_WARP, cmd::GO_WARP_SINGLE, cmd::WORMHOLE, cmd::GO_RALLY_POINT, cmd::FOLLOW, cmd::GUARD] {
            assert_eq!(without_target(n, id, at, false), stop, "{n}");
        }
        assert_eq!(without_target(cmd::BUILD, id, at, true), stop);
        assert_eq!(without_target(cmd::BUILD, id, at, false), Given::Orders(Vec::new()));
        assert_eq!(without_target(cmd::ATTACK, id, at, false), Given::Orders(vec![Order::AttackAny { units: vec![id] }]));
        assert_eq!(without_target(cmd::PATROL, id, at, false), Given::Orders(vec![Order::Patrol { units: vec![id], points: vec![at] }]));
        assert_eq!(without_target(cmd::TRANSPORT, id, at, false), Given::Orders(vec![Order::StopTransport { units: vec![id] }]));
        // The engine's own commands: the queue state, a formation slot, the weapon queue.
        for n in [10, 12, 52] {
            assert_eq!(without_target(n, id, at, false), Given::Unsupported, "{n}");
        }
    }
}
