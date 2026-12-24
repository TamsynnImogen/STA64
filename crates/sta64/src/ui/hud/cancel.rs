//! The palette's cancel command (Armada II family).
//!
//! Rules, read from the executable, static; the same in stock Armada II and the Roots engine, and no Fleet
//! Operations hook replaces them:
//! - A cancel ends one build: the item a producer works on, refunded, or, while it works on none, the first item
//!   of its queue. The rest of the queue stays and goes on.
//! - A construction rig drops its build and stands still (a stop).
//! - The command is enabled while a selected producer works on something or has a queue. Its key gives it to every
//!   selected producer, whatever menu is open, and leaves an armed map pick alone.
//! - It closes the build menu, unless the first selected producer had more than one item queued, the one in work
//!   included.
//!
//! Armada I and Native keep the Cancel button that drops the builder's whole queue.

use std::borrow::Cow;

use sta_sim::command::{BuildQueueId, CommandKind, Order};
use sta_sim::production::view::ProductionView;
use sta_sim::{EntityId, Tick};

use super::{Act, HudFeed, HudState, Page, model, stock, yard_routing};

/// How long a given cancel hides its item from the next press, should the view keep showing it (the sim refused it).
const GIVEN_TICKS: Tick = sta_core::TICK_HZ as Tick;

/// The cancels given that the view may not show yet, as (producer, item, tick given).
#[derive(Debug, Default)]
pub(super) struct Given(Vec<(EntityId, BuildQueueId, Tick)>);

impl Given {
    /// `feed` without the items already cancelled, so that a second quick press names the next one.
    fn hide<'a>(&mut self, feed: &'a HudFeed) -> Cow<'a, HudFeed> {
        let shown = |builder, job| feed.production.iter().any(|row| row.builder == builder && row.jobs.iter().any(|j| j.queue_id == Some(job)));
        self.0.retain(|&(builder, job, at)| (at..at.saturating_add(GIVEN_TICKS)).contains(&feed.view.tick) && shown(builder, job));
        if self.0.is_empty() {
            return Cow::Borrowed(feed);
        }
        let mut feed = feed.clone();
        for row in &mut feed.production {
            row.jobs.retain(|j| !self.0.iter().any(|&(builder, job, _)| builder == row.builder && j.queue_id == Some(job)));
        }
        Cow::Owned(feed)
    }

    /// Notes `order` when it takes an item out; one whose class refuses it (`allowBuildQueuePop`) stays the head.
    fn note(&mut self, feed: &HudFeed, order: &CommandKind) {
        let CommandKind::Order(Order::CancelBuild { builder, job, .. }) = order else { return };
        let item = feed.production.iter().filter(|row| row.builder == *builder).flat_map(|row| &row.jobs).find(|j| j.queue_id == Some(*job));
        let refused = item.is_some_and(|j| feed.content.as_deref().and_then(|db| db.unit(j.def)).is_some_and(|def| def.fleet_policy.lock_queue));
        if !refused {
            self.0.push((*builder, *job, feed.view.tick));
        }
    }
}

/// One press of the cancel command by its button (`Act::Cancel`) or its key (`Act::CancelBuild`): the orders it gives.
/// `queued`: the commands not yet handed to the sim.
pub(super) fn press(feed: &HudFeed, stock: Option<&stock::StockState>, act: &Act, state: &mut HudState, queued: &[CommandKind]) -> Vec<(CommandKind, Vec<EntityId>)> {
    let feed = state.cancelled.hide(feed);
    let act = yard_routing::cancel(&feed, act, queued).unwrap_or_else(|| act.clone());
    let orders = model::press_commands(&stock::action_feed(stock, &feed, &act), &act);
    for (order, _) in &orders {
        state.cancelled.note(&feed, order);
    }
    let queued_at_first = model::builder(&feed)
        .and_then(|first| feed.production.iter().find(|row| row.builder == first.id)).map_or(0, |row| row.jobs.len());
    if !orders.is_empty() && state.page == Page::Build && queued_at_first <= 1 {
        state.page = Page::Top;
    }
    orders
}

/// What a producer gets for a stop press the orders system left to the cancel key ([`WithheldStop`]) when the HUD
/// gave it nothing: its cancel, or the stop once it has no build left.
///
/// [`WithheldStop`]: crate::input::input_map::WithheldStop
pub(super) fn owed(feed: &HudFeed, stock: Option<&stock::StockState>, withheld: &[EntityId], given: &[EntityId], state: &mut HudState, queued: &[CommandKind]) -> Vec<(CommandKind, Vec<EntityId>)> {
    // Yard routing gives one of the yards the cancel on purpose.
    if withheld.iter().all(|id| given.contains(id)) || !given.is_empty() && yard_routing::cancel(feed, &Act::CancelBuild, queued).is_some() {
        return Vec::new();
    }
    let mut orders = if given.is_empty() { press(feed, stock, &Act::CancelBuild, state, queued) } else { Vec::new() };
    let took: Vec<_> = orders.iter().flat_map(|(_, units)| units.clone()).chain(given.iter().copied()).collect();
    let idle: Vec<_> = withheld.iter().copied().filter(|id| !took.contains(id) && order(&feed.production, *id).is_none()).collect();
    if !idle.is_empty() {
        orders.push((CommandKind::Order(Order::Stop { units: idle.clone() }), idle));
    }
    orders
}

/// Whether the cancel command takes one build at a time here.
pub(super) fn one_at_a_time(feed: &HudFeed) -> bool {
    feed.content.as_deref().is_some_and(|db| db.profile().is_armada2())
}

/// The order that ends `builder`'s current build, `None` while it has nothing to build.
pub(crate) fn order(production: &[ProductionView], builder: EntityId) -> Option<CommandKind> {
    let head = production.iter().find(|row| row.builder == builder)?.jobs.first()?;
    Some(CommandKind::Order(match head.queue_id {
        Some(job) => Order::CancelBuild { builder, slot: 0, job },
        // A rig's deploy or weld is no queue entry: its stop ends it.
        None => Order::Stop { units: vec![builder] },
    }))
}

/// One press of the stop command, by its button or its key: every unit it goes to stops, but a producer with a queue
/// loses only its current build, where [`Order::Stop`] would drop the queue (read from the executable, static).
/// `cancels`: the same press gives the cancel command too, which then ends that build.
pub(super) fn stop(feed: &HudFeed, stock: Option<&stock::StockState>, cancels: bool, state: &mut HudState) -> Vec<(CommandKind, Vec<EntityId>)> {
    let feed = state.cancelled.hide(feed);
    let units = stock::action_feed(stock, &feed, &Act::Stop).own_selection();
    let mut idle = Vec::new();
    let mut orders = Vec::new();
    for id in units {
        match order(&feed.production, id) {
            Some(_) if cancels => {}
            Some(kind @ CommandKind::Order(Order::CancelBuild { .. })) => orders.push((kind, vec![id])),
            _ => idle.push(id),
        }
    }
    for (order, _) in &orders {
        state.cancelled.note(&feed, order);
    }
    if !idle.is_empty() {
        orders.insert(0, (CommandKind::Order(Order::Stop { units: idle.clone() }), idle));
    }
    orders
}

/// The cancel orders of every own selected producer, in selection order.
pub(super) fn orders(feed: &HudFeed) -> Vec<(CommandKind, Vec<EntityId>)> {
    if !one_at_a_time(feed) {
        return Vec::new();
    }
    feed.own_selection().into_iter().filter_map(|id| Some((order(&feed.production, id)?, vec![id]))).collect()
}
