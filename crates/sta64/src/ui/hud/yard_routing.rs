//! A2FOMultiYardBuild chooses a single destination before submission. The
//! simulation and replay see the same explicit order as a single-yard click.
use super::{Act, HudFeed, model};
use sta_sim::EntityId;
use sta_sim::command::{CommandKind, Order};

/// The one yard a cancel goes to while A2FOMultiYardBuild routes the selection, as the Cancel button of that yard:
/// the first longest queue. `None` when nothing is routed or the cancel drops whole queues ([`route`] picks then).
pub(super) fn cancel(feed: &HudFeed, act: &Act, pending: &[CommandKind]) -> Option<Act> {
    if !matches!(act, Act::Cancel(_) | Act::CancelBuild) || !super::cancel::one_at_a_time(feed) {
        return None;
    }
    // The cancels given so far are already out of the feed (`cancel::Given`).
    let pending: Vec<_> = pending.iter().filter(|c| !matches!(c, CommandKind::Order(Order::CancelBuild { .. }))).cloned().collect();
    let rows = candidates(feed, &pending)?;
    rows.iter().rev().max_by_key(|row| row.1).map(|row| Act::Cancel(row.0))
}

/// Whether A2FOMultiYardBuild sends a build of this selection to one of its yards.
pub(super) fn routes(feed: &HudFeed, pending: &[CommandKind]) -> bool {
    candidates(feed, pending).is_some()
}

fn candidates(feed: &HudFeed, pending: &[CommandKind]) -> Option<Vec<(EntityId, usize)>> {
    if !(2..=30).contains(&feed.selected.len())
        || !feed.content.as_ref()?.rules().a2fo_yard_routing()
    {
        return None;
    }
    let units = feed.selected_units();
    if units.len() != feed.selected.len() || feed.def(units[0])?.class.0 != "shipyard" {
        return None;
    }
    let mut rows = Vec::with_capacity(units.len());
    for (index, unit) in units.iter().enumerate() {
        if unit.owner != feed.player
            || unit.def != units[0].def
            || !model::finished(unit)
            || feed.selected[..index].contains(&unit.id)
        {
            return None;
        }
        let mut count = feed
            .production
            .iter()
            .find(|p| p.builder == unit.id)
            .map_or(0, |p| {
                p.jobs.iter().filter(|j| j.queue_id.is_some()).count()
            });
        // Include clicks still waiting for the next command drain.
        for command in pending {
            match command {
                CommandKind::Order(Order::Build {
                    builder, at: None, ..
                }) if *builder == unit.id => count += 1,
                CommandKind::Order(Order::Stop { units }) if units.contains(&unit.id) => count = 0,
                CommandKind::Order(Order::CancelBuild { builder, .. }) if *builder == unit.id => count = count.saturating_sub(1),
                _ => {}
            }
        }
        rows.push((unit.id, count));
    }
    Some(rows)
}

pub(super) fn route(
    feed: &HudFeed,
    act: &Act,
    pending: &[CommandKind],
    last: &mut Option<EntityId>,
    (kind, recipients): &mut (CommandKind, Vec<EntityId>),
) {
    if !matches!(act, Act::Build { site: false, .. } | Act::Cancel(_)) {
        return;
    }
    let Some(mut rows) = candidates(feed, pending) else {
        return;
    };
    let chosen = match (act, kind) {
        (
            Act::Build { .. },
            CommandKind::Order(Order::Build {
                builder, at: None, ..
            }),
        ) => {
            if let Some(index) = rows.iter().position(|(id, _)| Some(*id) == *last) {
                rows.rotate_left(index + 1);
            }
            let Some(&(id, _)) = rows.iter().min_by_key(|row| row.1) else {
                return;
            };
            *last = Some(id);
            *builder = id;
            id
        }
        (Act::Cancel(_), CommandKind::Order(Order::Stop { units })) => {
            // The first longest queue wins, regardless of the build tie cursor.
            let Some(&(id, _)) = rows.iter().rev().max_by_key(|row| row.1) else {
                return;
            };
            *units = vec![id];
            id
        }
        _ => return,
    };
    *recipients = vec![chosen];
}
