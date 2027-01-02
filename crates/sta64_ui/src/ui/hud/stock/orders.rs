//! Immediate orders from the stock command palette.

use sta_sim::command::{AlertState, AttackMode, AutonomyKind, AutonomyLevel, CommandKind, Order, TradeAction, TradeResource};
use sta_sim::world::EntityKind;
use sta_sim::{EntityId, Fixed, UnitView, view::UnitFlags};

use crate::ui::hud::commands::can_move;
use super::commands::NativeCommand;
use super::model::{HudFeed, finished};

/// The names of the Armada II family's object flag word, in bit order: the only names a command ODF's `source`,
/// `sourceNot` and `dest` lists can name (read from the executable, static; the same in every Armada II family
/// profile). Any other name is dropped when the lists are read, so it neither requires nor excludes anything.
/// Armada I has no command ODFs and reads none of them.
const TYPE_BITS: [&str; 29] = [
    "combat", "ship", "facility", "alert", "transporter", "self_destruct", "builder_ship", "builder_facility",
    "miner", "spatial_object", "has_resource", "has_hitpoints", "has_crew", "research", "cargo_ship",
    "trade_station", "colony_ship", "repair_ship", "planet", "evolve", "assault", "show_sw_autonomy",
    "show_movement_autonomy", "can_repair", "recycler", "can_guard", "can_sandd", "can_explore", "species_mine",
];

/// STA64's own source name for native commands: the unit can be ordered to move. Native content only: the Armada II
/// family has no such flag and reads no `mobile` key, so there the name is dropped like any other unknown name and is
/// ignored on purpose (read from the executable, static).
const MOBILE: &str = "mobile";

/// A name a source or dest list keeps (see [`TYPE_BITS`]; [`MOBILE`] outside the Armada II family only).
fn known(feed: &HudFeed, name: &str) -> bool {
    TYPE_BITS.contains(&name) || name == MOBILE && !engine_seeds_flags(feed)
}

/// Whether the game's flags are the engine's own, as in the Armada II family: a flag an original ODF leaves out takes
/// the engine's default, and [`MOBILE`] is no flag (read from the executable, static).
fn engine_seeds_flags(feed: &HudFeed) -> bool {
    feed.profile().is_some_and(sta_content::Profile::is_armada2)
}

/// Whether `unit` carries the flag `key` (a lower-case name of [`TYPE_BITS`] or [`MOBILE`]).
///
/// An Armada II family ODF (one with a classLabel) takes the flag from its own key, else the engine default: the
/// object class constructor seeds `can_repair`, `can_guard` and, with at least one whole point of
/// `maxSpecialEnergy` (read as an integer), `show_sw_autonomy`; the producer constructor defaults `alert` to on
/// for producer classes; an explicit zero still wins; every other flag is off (read from the executable, static).
/// Definitions STA64's native content creates fall back to class roles.
pub(super) fn has_flag(feed: &HudFeed, unit: &UnitView, key: &str) -> bool {
    let Some(def) = feed.def(unit) else { return false };
    if let Some(value) = def.raw.bool(key).or_else(|| def.raw.i64(key).map(|value| value != 0)) {
        return value;
    }
    if def.breeder_default_flag(key) { return true; }
    let kind = EntityKind::of_def(def);
    let legacy_odf = def.raw.class_label().is_some() && engine_seeds_flags(feed);
    match key {
        // The producer classes default alert to on.
        "alert" => matches!(def.class.0.as_str(), "producer" | "constructionrig" | "evolver" | "shipyard"
            | "starbase" | "buildyard" | "research" | "mining" | "trading_station" | "planet"),
        // Every object starts with these before its ODF flags apply.
        "can_guard" | "can_repair" => true,
        "show_sw_autonomy" => def.special_energy_max >= Fixed::ONE,
        MOBILE => can_move(def, unit),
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
    }
}

/// Whether no flag of the object's flag word is set. The defaults are tried first: most objects stop there.
fn no_flags(feed: &HudFeed, unit: &UnitView) -> bool {
    !TYPE_BITS.iter().rev().any(|key| has_flag(feed, unit, key))
}

/// Whether the palette offers `record` to `unit`, the Armada II family's rule: an object whose flag word is
/// empty gets no command unless the command names a `sourceNot`; then the negative flags, then all source flags,
/// or any of them with `sourceTypeOr` (an empty list then passes only an object with no flags). Names the engine
/// does not know are dropped (read from the executable, static).
pub(super) fn source_allowed(feed: &HudFeed, record: &NativeCommand, unit: &UnitView) -> bool {
    if feed.def(unit).is_none() {
        return false;
    }
    let flag = |key: &&String| has_flag(feed, unit, key);
    let source: Vec<&String> = record.source.iter().filter(|key| known(feed, key)).collect();
    let source_not: Vec<&String> = record.source_not.iter().filter(|key| known(feed, key)).collect();
    if source_not.is_empty() && no_flags(feed, unit) {
        return false;
    }
    !source_not.iter().any(flag)
        && if record.source_any {
            source.iter().any(flag) || source.is_empty() && no_flags(feed, unit)
        } else {
            source.iter().all(flag)
        }
}

/// Whether the object under the cursor (`None`: empty space, which counts as `spatial_object`) is a target of
/// `record`, the Armada II family's rule: it carries a flag the command's `dest` names, or both are empty (read
/// from the executable, static).
pub(super) fn dest_allowed(feed: &HudFeed, record: &NativeCommand, target: Option<&UnitView>) -> bool {
    let dest: Vec<&String> = record.dest.iter().filter(|key| known(feed, key)).collect();
    let Some(target) = target else { return dest.iter().any(|key| key.as_str() == "spatial_object") };
    if dest.is_empty() {
        return no_flags(feed, target);
    }
    dest.iter().any(|key| has_flag(feed, target, key))
}

/// Whether a command key pressed over `target` passes for `unit`, the Armada II family's rule (the order goes out
/// at once when it passes for every unit, else the command waits for a click; read from the executable, static):
/// a command that takes no target passes from the keyboard; the unit itself is no target of a command that takes
/// one; anything else follows `dest`.
pub(super) fn executes_at_once(feed: &HudFeed, record: &NativeCommand, unit: &UnitView, target: Option<&UnitView>) -> bool {
    if !record.needs_target {
        return true;
    }
    if target.is_some_and(|target| target.id == unit.id) {
        return false;
    }
    dest_allowed(feed, record, target)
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
