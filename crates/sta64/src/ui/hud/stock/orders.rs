//! Immediate orders from the stock command palette.

use sta_sim::command::{AlertState, AttackMode, AutonomyKind, AutonomyLevel, CommandKind, Order, TradeAction, TradeResource};
use sta_sim::world::EntityKind;
use sta_sim::{EntityId, Fixed, UnitView, view::UnitFlags};

use crate::ui::hud::commands::can_move;
use super::commands::NativeCommand;
use super::model::{HudFeed, finished};

/// Armada II's `CommandInfoClass::ExistsFor` (0x00519540) checks the negative
/// mask first, then requires all or any source bits according to `sourceTypeOr`.
pub(super) fn source_allowed(feed: &HudFeed, record: &NativeCommand, unit: &UnitView) -> bool {
    let Some(def) = feed.def(unit) else { return false };
    let kind = EntityKind::of_def(def);
    let legacy_odf = def.raw.class_label().is_some()
        && feed.content.as_deref().is_some_and(|db| db.profile().is_armada2());
    let flag = |key: &String| {
        def.raw.bool(key).or_else(|| def.raw.i64(key).map(|value| value != 0)).unwrap_or_else(|| match key.as_str() {
            // ProducerClass (0x004aa3a0) defaults alert to on. An explicit zero still wins.
            "alert" => matches!(def.class.0.as_str(), "constructionrig" | "evolver" | "shipyard"
                | "starbase" | "buildyard" | "research" | "mining" | "trading_station" | "planet"),
            // GameObjectClass (0x004cc480) seeds these three bits before applying ODF flags.
            "can_guard" | "can_repair" => true,
            "show_sw_autonomy" => def.special_energy_max > Fixed::from_f64(0.1),
            "mobile" => can_move(def, unit),
            _ if legacy_odf => false,
            // Class roles also cover definitions created directly by native mods and fixtures.
            "ship" => EntityKind::orderable_def(def) || kind == EntityKind::Craft,
            "facility" => kind == EntityKind::Station,
            "builder_ship" => matches!(def.class.0.as_str(), "shipyard" | "starbase" | "buildyard")
                && !def.build.list.is_empty(),
            "builder_facility" => def.class.0 == "constructionrig",
            "repair_ship" => def.class.0 == "repairship",
            "miner" => def.mines(),
            "colony_ship" => def.class.0 == "colony",
            "cargo_ship" => feed.cargo_ship(unit),
            "trade_station" => def.trade_station.is_some(),
            "recycler" => def.repair.recycle_exchange_rate.is_some(),
            "has_crew" => def.has_crew.unwrap_or_else(|| unit.crew.is_some_and(|crew| crew[1] > Fixed::ZERO)),
            "transporter" => unit.crew.is_some_and(|crew| crew[1] > Fixed::ZERO),
            "planet" => def.planet_role.is_some() || matches!(def.class.0.as_str(), "planet" | "planet_obj"),
            _ => false,
        })
    };
    !record.source_not.iter().any(flag)
        && if record.source_any { record.source.iter().any(flag) } else { record.source.iter().all(flag) }
}

#[derive(Clone, Copy)]
pub(super) enum Kind {
    Scout,
    SearchAndDestroy,
    Repair,
    PriorityRepair,
    AttackMode(AttackMode),
    Recycle(TradeResource),
    Decommission,
    Alert(AlertState),
    Autonomy(AutonomyKind, AutonomyLevel),
    Load(TradeResource),
    Buy(TradeResource),
    Sell(TradeResource),
}

impl Kind {
    pub(super) fn read(record: &NativeCommand) -> Option<Self> {
        use {AlertState as A, AutonomyKind as K, AutonomyLevel as L};
        Some(match record.command.to_ascii_uppercase().as_str() {
            "SCOUT" => Self::Scout,
            "SEARCH_AND_DESTROY" => Self::SearchAndDestroy,
            "GET_REPAIR" if !record.needs_target => Self::Repair,
            "GET_SUPER_REPAIR" if !record.needs_target => Self::PriorityRepair,
            "SET_ATTACK_MODE" => Self::AttackMode(AttackMode::from_native(record.param?)?),
            "RECYCLE_METAL" => Self::Recycle(TradeResource::Metal),
            "RECYCLE_DILITHIUM" => Self::Recycle(TradeResource::Dilithium),
            "DECOMMISSION" if !record.needs_target => Self::Decommission,
            "GREEN_ALERT" => Self::Alert(A::Green),
            "YELLOW_ALERT" => Self::Alert(A::Yellow),
            "RED_ALERT" => Self::Alert(A::Red),
            "MOVE_LOW" => Self::Autonomy(K::Movement, L::Low),
            "MOVE_MED" => Self::Autonomy(K::Movement, L::Medium),
            "MOVE_HIGH" => Self::Autonomy(K::Movement, L::High),
            "SPECIAL_WEAPON_AUTONOMY_NONE" => Self::Autonomy(K::SpecialWeapon, L::Low),
            "SPECIAL_WEAPON_AUTONOMY_MED" => Self::Autonomy(K::SpecialWeapon, L::Medium),
            "SPECIAL_WEAPON_AUTONOMY_HIGH" => Self::Autonomy(K::SpecialWeapon, L::High),
            "GIVE_RESOURCE" => Self::Load(TradeResource::from_native(record.param?)?),
            "BUY_RESOURCE" => Self::Buy(TradeResource::from_native(record.param?)?),
            "SELL_RESOURCE" => Self::Sell(TradeResource::from_native(record.param?)?),
            _ => return None,
        })
    }

    pub(super) fn eligible(self, feed: &HudFeed, record: &NativeCommand, u: &UnitView) -> bool {
        if u.owner != feed.player || !finished(u) || u.hull[0] <= Fixed::ZERO || u.flags.contains(UnitFlags::DYING) {
            return false;
        }
        let Some(def) = feed.def(u) else { return false };
        let kind = EntityKind::of_def(def);
        let can_order = match self {
            Self::Scout | Self::SearchAndDestroy => can_move(def, u),
            Self::Repair | Self::PriorityRepair => kind == EntityKind::Craft && can_move(def, u) && def.repair.can_shipyard_repair != Some(false),
            Self::AttackMode(_) => kind == EntityKind::Craft && can_move(def, u)
                && feed.content.as_deref().is_some_and(|db| sta_sim::movement::approach::can_set_attack_mode(db, def)),
            Self::Recycle(_) => kind == EntityKind::Station && def.repair.recycle_exchange_rate.is_some(),
            Self::Decommission => matches!(kind, EntityKind::Craft | EntityKind::Station)
                && !u.flags.contains(UnitFlags::BUILDING),
            Self::Alert(_) | Self::Autonomy(..) => matches!(kind, EntityKind::Craft | EntityKind::Station),
            Self::Load(_) => feed.cargo_ship(u),
            Self::Buy(_) | Self::Sell(_) => feed.can_trade(u) && def.trade_station.is_some(),
        };
        can_order && source_allowed(feed, record, u)
    }

    pub(super) fn command(self, feed: &HudFeed, record: &NativeCommand) -> Option<(CommandKind, Vec<EntityId>)> {
        let units: Vec<_> = feed.selected_units().into_iter()
            .filter(|u| self.eligible(feed, record, u))
            .map(|u| u.id)
            .collect();
        if units.is_empty() {
            return None;
        }
        let ids = units.clone();
        let order = match self {
            Self::Scout => Order::Scout { units: ids },
            Self::SearchAndDestroy => Order::SearchAndDestroy { units: ids },
            Self::Repair => Order::Repair { units: ids, yard: None },
            Self::PriorityRepair => Order::PriorityRepair { units: ids, yard: None },
            Self::AttackMode(mode) => Order::AttackMode { units: ids, mode },
            Self::Recycle(from) => Order::RecycleResources { units: ids, from },
            Self::Decommission => Order::Decommission { units: ids, yard: None },
            Self::Alert(level) => Order::Alert { units: ids, level },
            Self::Autonomy(kind, level) => Order::Autonomy { units: ids, kind, level },
            Self::Load(resource) => Order::Trade { units: ids, action: TradeAction::Load(resource) },
            Self::Buy(resource) => Order::Trade { units: ids, action: TradeAction::Buy(resource) },
            Self::Sell(resource) => Order::Trade { units: ids, action: TradeAction::Sell(resource) },
        };
        Some((CommandKind::Order(order), units))
    }

    pub(super) fn active(self, feed: &HudFeed, record: &NativeCommand) -> bool {
        let mut units = feed.selected_units().into_iter().filter(|u| self.eligible(feed, record, u)).peekable();
        units.peek().is_some() && units.all(|u| match self {
            Self::Alert(level) => crate::ui::hud::commands::alert_level(feed, u.id) == level,
            Self::Autonomy(kind, level) => {
                let slot = usize::from(kind == AutonomyKind::SpecialWeapon);
                u.autonomy.is_some_and(|levels| levels[slot] == level as u8)
            }
            Self::AttackMode(mode) => feed.view.attrs.attack_modes.binary_search_by_key(&u.id, |row| row.0)
                .is_ok_and(|index| feed.view.attrs.attack_modes[index].1 == mode),
            Self::PriorityRepair => feed.view.attrs.priority_repairs.binary_search(&u.id).is_ok(),
            Self::Scout | Self::SearchAndDestroy | Self::Repair | Self::Recycle(_) | Self::Decommission | Self::Load(_) | Self::Buy(_) | Self::Sell(_) => false,
        })
    }
}
