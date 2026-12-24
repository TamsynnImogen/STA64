//! The palette's cancel command (Armada II family).
//!
//! Rules, read from the executable, static; the same in stock Armada II and the Roots engine, and no Fleet
//! Operations hook replaces them:
//! - A cancel ends one build: the item a producer works on, refunded, or, while it works on none, the first item
//!   of its queue. The rest of the queue stays and goes on.
//! - A construction rig drops its build and stands still (a stop).
//! - The command is enabled while a selected producer works on something or has a queue. Its key gives it to every
//!   selected producer, whatever menu is open, and leaves an armed map pick alone.
//!
//! Armada I and Native keep the Cancel button that drops the builder's whole queue.

use sta_sim::command::{CommandKind, Order};
use sta_sim::production::view::ProductionView;
use sta_sim::EntityId;

use super::HudFeed;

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

/// The cancel orders of every own selected producer, in selection order.
pub(super) fn orders(feed: &HudFeed) -> Vec<(CommandKind, Vec<EntityId>)> {
    if !one_at_a_time(feed) {
        return Vec::new();
    }
    feed.own_selection().into_iter().filter_map(|id| Some((order(&feed.production, id)?, vec![id]))).collect()
}
