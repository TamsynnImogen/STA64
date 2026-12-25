//! The pages that are not about units on the map: the vessel log and the messages to other players.

use sta_sim::view::Relation;
use sta_sim::{Fixed, PlayerId};

use super::{Act, BACK_CELL, Button, HudFeed, Look, button, resource_model};
use crate::shared::i18n::{tooltip_key, tr, trf};

pub(super) fn vessel_log_grid(feed: &HudFeed, capacity: usize) -> Vec<Button> {
    let Some(db) = feed.content.as_deref() else { return Vec::new(); };
    let mut entries = std::collections::BTreeMap::new();
    for row in &feed.view.refit_log {
        if row.owner != feed.player { continue; }
        let Some(def) = db.unit(row.definition).filter(|def| !def.hidden && !def.fleet_policy.ignore_interface) else { continue; };
        entries.insert(row.log_id, (row, def));
    }
    let cells = (0..capacity).filter(|&cell| cell != BACK_CELL);
    let mut buttons: Vec<_> = cells.zip(entries.values().rev()).map(|(cell, (row, def))| {
        let status = if row.origin == sta_content::def::LogOrigin::Evolved { tr("Evolved") } else { tr("Replaced") };
        let mut item = button(cell, &def.odf, Act::LogVessel(row.vessel),
            &trf("{0} vessel log entry {1} at tick {2}", &[&status, &row.log_id.0, &row.clock]));
        if !feed.view.unit(row.vessel).is_some_and(|u| u.owner == feed.player) { item.look = Look::Locked; }
        item
    }).collect();
    buttons.push(button(BACK_CELL, &tr("Back"), Act::Communications(None), &tooltip_key("Return to communications")));
    buttons
}

pub(super) fn communications(feed: &HudFeed, recipient: Option<PlayerId>, capacity: usize) -> Vec<Button> {
    // Gifts and the vessel log: every FO hook build reads the race gift keys and the replace-weapon log keys.
    let Some(db) = feed.content.as_deref().filter(|db| db.profile().has_fo_hook()) else {
        return Vec::new();
    };
    let allies = feed.view.players.iter().filter(|peer| peer.id != feed.player && !peer.eliminated
        && sta_sim::context::is_friend(&feed.view, feed.player, peer.id)
        && sta_sim::context::is_friend(&feed.view, peer.id, feed.player));
    let cells = (0..capacity).filter(|&cell| cell != BACK_CELL);
    let mut out = Vec::new();
    if let Some(to) = recipient.filter(|&to| allies.clone().any(|peer| peer.id == to)) {
        let own = feed.own_selection();
        if !own.is_empty() {
            out.push(button(0, &tr("Gift ships"), Act::GiftUnits(to), &trf("Transfer eligible selected ships to Player {0}", &[&(u16::from(to.0) + 1)])));
        }
        if let Some(me) = feed.view.player(feed.player) {
            let race = feed.view.attrs.seats.iter().find(|seat| seat.player == feed.player)
                .and_then(|seat| seat.race.as_deref()).unwrap_or_default();
            let slots = (0..=4u8).filter(|&slot| db.allows_resource_gift(race, slot));
            let stock = db.resources();
            for (cell, (slot, amount)) in cells.filter(|&cell| cell != 0).zip(slots.flat_map(|slot| [(slot, 100), (slot, 500)])) {
                let name = if slot == 4 { "Crew" } else { stock.name(usize::from(slot)) };
                let balance = if slot == 4 { me.crew } else { me.resources.get(usize::from(slot)).copied() };
                let mut item = button(cell, &trf("{0} {1}", &[&amount, &name]), Act::GiftResource { to, slot, amount },
                    &trf("Give {0} {1} to Player {2}", &[&amount, &name, &(u16::from(to.0) + 1)]));
                item.look = if balance.is_some_and(|b| b >= Fixed::from_int(amount)) { Look::Ready } else { Look::Locked };
                out.push(item);
            }
        }
        out.push(button(BACK_CELL, &tr("Back"), Act::Communications(None), &tooltip_key("Choose an ally")));
    } else {
        for (cell, peer) in cells.filter(|&cell| cell != 4).zip(allies) {
            let label = trf("Player {0}", &[&(u16::from(peer.id.0) + 1)]);
            out.push(button(cell, &label, Act::Communications(Some(peer.id)), &trf("Send gifts to {0}", &[&label])));
        }
        out.push(button(4, &tr("Vessel log"), Act::VesselLog, &tooltip_key("Open the Fleet Operations vessel log")));
        out.push(button(BACK_CELL, &tr("Back"), Act::Back, &tooltip_key("Close communications")));
    }
    out
}

/// Armada I multiplayer choices, through STA64's command grid.
pub(in crate::ui::hud) fn a1_communications(feed: &HudFeed, recipient: Option<PlayerId>, capacity: usize) -> Vec<Button> {
    use crate::shared::text_entry::ChatTarget;
    use sta_sim::setup::ArmadaOneDiplomacy;
    let Some(me) = feed.view.player(feed.player).filter(|me| !me.eliminated) else {
        return vec![button(BACK_CELL, &tr("Back"), Act::Back, &tooltip_key("Close communications"))];
    };
    let peers = feed.view.players.iter().filter(|peer| peer.id != feed.player && !peer.eliminated);
    let diplomacy = feed.view.armada_one_victory;
    let fixed_teams = diplomacy.is_some_and(|mode| mode.mode == ArmadaOneDiplomacy::Teams);
    let mut out = Vec::new();
    if let Some(to) = recipient.filter(|&to| peers.clone().any(|peer| peer.id == to)) {
        let current = me.relations.iter().find_map(|&(id, relation)| (id == to).then_some(relation));
        let can_gift = current != Some(Relation::Enemy) && feed.view.player(to).is_some_and(|peer| {
            !peer.relations.contains(&(feed.player, Relation::Enemy))
        });
        for (cell, (label, relation)) in [(tr("Enemy"), Relation::Enemy), (tr("Neutral"), Relation::Neutral), (tr("Ally"), Relation::Ally)].into_iter().enumerate() {
            let mut item = button(cell, &label, Act::SetDiplomacy(to, relation), &trf("Set your stance toward Player {0}", &[&(u16::from(to.0) + 1)]));
            if current == Some(relation) {
                item.look = Look::Locked;
                item.tip = trf("Current stance toward Player {0}", &[&(u16::from(to.0) + 1)]);
            } else if fixed_teams {
                item.look = Look::Locked;
                item.tip = tr("Teams are fixed for this match.");
            }
            out.push(item);
        }
        let resources = resource_model(feed);
        let stock = [
            (0, resources.name(0), me.resources.first().copied()),
            (4, "Crew", me.crew),
        ];
        for (cell, (slot, name, balance, amount)) in (3..capacity).filter(|&cell| cell != BACK_CELL)
            .zip(stock.into_iter().flat_map(|(slot, name, balance)| [100, 500].map(|amount| (slot, name, balance, amount))))
        {
            let mut item = button(cell, &trf("{0} {1}", &[&amount, &name]), Act::GiftResource { to, slot, amount },
                &trf("Give up to {0} {1} to Player {2}", &[&amount, &name, &(u16::from(to.0) + 1)]));
            if !can_gift || balance.is_none_or(|stock| stock <= Fixed::ZERO) {
                item.look = Look::Locked;
            }
            out.push(item);
        }
        out.push(button(7, &tr("Private chat"), Act::ChatTarget(ChatTarget::Private(to)), &tr("Choose this player for chat. Press Enter to type.")));
        let mut give = button(8, &tr("Give units"), Act::GiftUnits(to), &tr("Transfer eligible selected units to this player"));
        if !can_gift || feed.own_selection().is_empty() {
            give.look = Look::Locked;
        }
        out.push(give);
        out.push(button(BACK_CELL, &tr("Back"), Act::Communications(None), &tr("Choose another player")));
    } else {
        for (cell, peer) in (0..capacity).filter(|&cell| cell != BACK_CELL).zip(peers) {
            let label = trf("Player {0}", &[&(u16::from(peer.id.0) + 1)]);
            out.push(button(cell, &label, Act::Communications(Some(peer.id)), &trf("Communicate with {0}", &[&label])));
        }
        for (cell, (name, target)) in (out.len()..capacity).filter(|&cell| cell != BACK_CELL)
            .zip([(tr("Chat to all"), ChatTarget::All), (tr("Chat to allies"), ChatTarget::Allies), (tr("Chat to enemies"), ChatTarget::Enemies)])
        {
            out.push(button(cell, &name, Act::ChatTarget(target), &tr("Set chat recipients. Press Enter to type.")));
        }
        if let (Some(mode), Some(cell)) = (diplomacy, (0..capacity).find(|&cell| {
            cell != BACK_CELL && !out.iter().any(|button| button.cell == cell)
        })) {
            let on = mode.allows(feed.player);
            let label = if on { tr("Allied Victory On") } else { tr("Allied Victory Off") };
            let mut item = button(cell, &label, Act::SetAlliedVictory(!on), &tr("Allow a shared victory with every surviving ally"));
            if fixed_teams || mode.won(feed.player).is_some() {
                item.look = Look::Locked;
            }
            out.push(item);
        }
        out.push(button(BACK_CELL, &tr("Back"), Act::Back, &tooltip_key("Close communications")));
    }
    out
}
