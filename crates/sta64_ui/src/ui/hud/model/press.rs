//! What a button's press puts in the command queue.

use sta_sim::command::{CommandKind, Order};
use sta_sim::{EntityId, Fixed};

use super::build_page::{build_enabled, builder};
use super::grid::special_targeted;
use super::super::commands;
use super::{Act, HudFeed, UnitOrder};

/// The command a button's press puts in the queue, with the units it speaks
/// for (for the voice ack). `None` for the page buttons and for a build that
/// needs a site.
pub(in crate::ui::hud) fn command(feed: &HudFeed, act: &Act) -> Option<(CommandKind, Vec<EntityId>)> {
    let own = feed.own_selection();
    let caps = commands::shared(feed);
    match act {
        Act::Order(UnitOrder::SearchAndDestroy) if caps.attack && caps.move_order => {
            Some((CommandKind::Order(Order::SearchAndDestroy { units: own.clone() }), own))
        }
        Act::Order(UnitOrder::StandDown) if caps.move_order && feed.content.as_deref().is_some_and(|db| db.features().a1_compat) => {
            Some((CommandKind::Order(Order::StandDown { units: own.clone() }), own))
        }
        Act::Order(UnitOrder::Scout) if caps.move_order => Some((CommandKind::Order(Order::Scout { units: own.clone() }), own)),
        Act::Order(kind @ (UnitOrder::Repair | UnitOrder::PriorityRepair)) if caps.repair => {
            let ships = commands::repairers(feed, &own);
            (!ships.is_empty()).then(|| {
                let units = ships.clone();
                let order = if *kind == UnitOrder::PriorityRepair {
                    Order::PriorityRepair { units, yard: None }
                } else {
                    Order::Repair { units, yard: None }
                };
                (CommandKind::Order(order), ships)
            })
        }
        Act::GiftUnits(to) => (!own.is_empty()).then(|| (CommandKind::Order(Order::GiftUnits { units: own.clone(), to: *to }), own)),
        Act::SetDiplomacy(to, relation) => Some((CommandKind::Order(Order::SetDiplomacy { to: *to, relation: *relation }), Vec::new())),
        Act::SetAlliedVictory(allow) => Some((CommandKind::Order(Order::SetAlliedVictory(*allow)), Vec::new())),
        Act::GiftResource { to, slot, amount } => Some((CommandKind::Order(Order::GiftResource {
            to: *to, slot: *slot, amount: Fixed::from_int(*amount),
        }), Vec::new())),
        Act::Refit { source, what } => {
            let ship = feed.view.unit(*source)?;
            (own.as_slice() == [*source] && feed.def(ship)?.refit_items.iter().any(|i| i.key == *what))
                .then(|| (CommandKind::Order(Order::Refit { source: *source, what: *what }), vec![*source]))
        }
        Act::OpenRefit(_) | Act::VesselLog | Act::LogVessel(_) | Act::Communications(_) | Act::ChatTarget(_) | Act::OpenBuild | Act::ConfigureModules(_) | Act::OpenFormations | Act::OpenNativeMenu(_) | Act::OpenOrders | Act::Order(_) | Act::Back | Act::Target(_) | Act::NativeFormation(_) | Act::NativeOrder(_) => None,
        Act::Alert(level) => {
            let units = commands::alert_units(feed, &own);
            (!units.is_empty()).then(|| (CommandKind::Order(Order::Alert { units: units.clone(), level: *level }), units))
        }
        Act::Recrew => {
            let units = commands::recrew_stations(feed, &own);
            (!units.is_empty()).then(|| (CommandKind::Order(Order::Recrew { units: units.clone(), on: None }), units))
        }
        Act::Stop if caps.stop => {
            Some((CommandKind::Order(Order::Stop { units: own.clone() }), own))
        }
        Act::Formation(kind) if caps.move_order => Some((
            CommandKind::Order(Order::Formation {
                units: own.clone(),
                kind: *kind,
            }),
            own,
        )),
        Act::Special(key) if caps.specials.iter().any(|s| s.0 == *key) => {
            let mut orders = special_press(feed, *key, commands::SpecialPress::Plain);
            // The one that switches or fires, not the word to the craft it leaves alone.
            orders.retain(|(kind, _)| matches!(kind, CommandKind::Order(Order::Special { .. })));
            (orders.len() == 1).then(|| orders.remove(0))
        }
        Act::Cancel(b) if super::super::cancel::one_at_a_time(feed) => own.contains(b)
            .then(|| super::super::cancel::order(&feed.production, *b)).flatten().map(|kind| (kind, vec![*b])),
        Act::Cancel(b) if build_enabled(feed, &caps) && builder(feed).is_some_and(|u| u.id == *b) => Some((
            CommandKind::Order(Order::Stop { units: vec![*b] }),
            vec![*b],
        )),
        Act::Build {
            builder: b,
            what,
            site: false,
            ..
        } if build_enabled(feed, &caps)
            && builder(feed).is_some_and(|u| {
                u.id == *b
                    && feed.def(u).is_some_and(|d| {
                        feed.production.iter().find(|row| row.builder == *b)
                            .and_then(|row| row.research.as_ref())
                            .and_then(|research| research.build_slots.as_ref())
                            .map_or_else(|| d.build.list.iter().any(|i| i.key == *what), |slots| slots.iter().any(|(_, key)| key == what))
                    })
                    && feed.content.as_deref().is_some_and(|db| {
                        if !db.a1_officers() || db.unit(*what).is_none_or(|d| d.a1_officer_upgrade_gain.is_none()) {
                            return true;
                        }
                        db.unit(u.def).and_then(|d| d.a1_base_officers.as_ref())
                            .is_some_and(|policy| policy.upgrade == Some(*what))
                            && feed.production.iter().find(|row| row.builder == *b)
                                .and_then(|row| row.officer_upgrades.as_ref())
                                .is_some_and(|state| state.remaining > 0)
                    })
            }) =>
        {
            Some((
                CommandKind::Order(Order::Build {
                    builder: *b,
                    what: *what,
                    at: None,
                }),
                vec![*b],
            ))
        }
        _ => None,
    }
}

/// The `Order::Special`s a press of the immediate special button `key` gives: one per distinct slot among the
/// units the button orders ([`commands::special_members`]), each unit at its own weapon; none when the button may
/// not be pressed now.
pub(in crate::ui::hud) fn special_press(feed: &HudFeed, key: u8, press: commands::SpecialPress) -> Vec<(CommandKind, Vec<EntityId>)> {
    use sta_sim::specials::SpecialKind;
    let Some(special) = commands::palette_specials(feed).into_iter().find(|s| s.key == key) else { return Vec::new() };
    let members = &special.members;
    let kind = special.kind;
    let any = |test: &dyn Fn(EntityId, u8) -> bool| members.iter().any(|&(id, slot)| test(id, slot));
    // The Armada II family presses a button with any giver, ready or not ([`commands::special_usable`]).
    let pressable = any(&|id, slot| commands::special_usable(feed, kind, id, slot))
        && !matches!(kind, SpecialKind::A1(sta_content::A1SpecialKind::Gemini | sta_content::A1SpecialKind::EngineeringTeam | sta_content::A1SpecialKind::Stasis))
        && (!matches!(kind, SpecialKind::A2(sta_content::A2Target::Entity | sta_content::A2Target::Point))
            || any(&|id, slot| sta_sim::specials::a1_special_active(&feed.view, id, slot)))
        && (kind != SpecialKind::Replace || special_targeted(feed, members) == Some(false));
    if !pressable { return Vec::new() }
    commands::special_press_orders(feed, &special, press)
}

/// One `Order::Special` per distinct slot among `members`, in slot order, each naming the units that have the
/// weapon at that slot.
pub(in crate::ui::hud) fn special_orders(members: &[(EntityId, u8)], target: sta_sim::command::Target) -> Vec<Order> {
    let mut by_slot: std::collections::BTreeMap<u8, Vec<EntityId>> = std::collections::BTreeMap::new();
    for &(id, slot) in members {
        by_slot.entry(slot).or_default().push(id);
    }
    by_slot.into_iter().map(|(slot, units)| Order::Special { units, slot, target }).collect()
}

/// [`special_orders`] of a special aimed at `target`. A bio pulse is one order to all its ships, at the slot the main
/// unit has it in: the sim makes the groups from one order (`sta_sim`'s bio pulse).
pub(in crate::ui::hud) fn aimed_special_orders(feed: &HudFeed, members: &[(EntityId, u8)], target: sta_sim::command::Target) -> Vec<Order> {
    let leads = |id: EntityId, slot: u8| {
        let (db, unit) = (feed.content.as_deref()?, feed.view.unit(id)?);
        let (_, _, weapon) = sta_sim::specials::specials_indexed_in_view(db, db.unit(unit.def)?, &feed.view, id).nth(usize::from(slot))?;
        Some(weapon.bio_pulse.as_ref()?.main_class().and_then(|name| db.key(name)) == Some(unit.def))
    };
    if members.iter().all(|&(id, slot)| leads(id, slot).is_some())
        && let Some(&(_, slot)) = members.iter().find(|&&(id, slot)| leads(id, slot) == Some(true))
    {
        return vec![Order::Special { units: members.iter().map(|member| member.0).collect(), slot, target }];
    }
    special_orders(members, target)
}

/// Every command a button's press puts in the queue: [`command`]'s one, or for
/// [`Act::SelfDestruct`] one `Order::Special` per distinct slot among the own selected units
/// that mount a self-destruct and may toggle it now (the sim toggles each unit on its own).
pub fn press_commands(feed: &HudFeed, act: &Act) -> Vec<(CommandKind, Vec<EntityId>)> {
    if let Act::RailSpecial(position) = act {
        return super::super::stock::a1::speed::special_orders(feed, *position, None, None)
            .into_iter().flat_map(|(orders, _)| orders).filter_map(|order| {
                let Order::Special { units, .. } = &order else { return None };
                let units = units.clone();
                Some((CommandKind::Order(order), units))
            }).collect();
    }
    if let Act::Special(key) = act {
        return if commands::shared(feed).specials.iter().any(|s| s.0 == *key) { special_press(feed, *key, commands::SpecialPress::Plain) } else { Vec::new() };
    }
    if *act == Act::CancelBuild {
        return super::super::cancel::orders(feed);
    }
    let Act::SelfDestruct = act else { return command(feed, act).into_iter().collect() };
    let Some(db) = feed.content.as_deref() else { return Vec::new() };
    let mut by_slot: std::collections::BTreeMap<u8, Vec<EntityId>> = std::collections::BTreeMap::new();
    for (id, slot) in commands::self_destruct_units(feed) {
        if sta_sim::specials::a2_special_ready(&feed.view, db, id, slot) {
            by_slot.entry(slot).or_default().push(id);
        }
    }
    by_slot.into_iter().map(|(slot, units)| (
        CommandKind::Order(Order::Special { units: units.clone(), slot, target: sta_sim::command::Target::None }),
        units,
    )).collect()
}
