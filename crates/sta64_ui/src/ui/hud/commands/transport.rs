//! The transport command: who may transport, and what the button does.

use sta_content::ContentDb;
use sta_sim::world::EntityKind;
use sta_sim::{EntityId, Fixed, UnitView};

use super::super::model::HudFeed;
use super::{Capabilities, one};

/// What the HUD says about one unit's transport command: whether the button is shown (a crewed ship or
/// station that is not a planet), whether the unit may transport at all (the sim's game-family rule and the
/// palette's `transporter` flag, [`palette_transporter`]), and whether the unit is ready (allowed and live crew
/// above both floors). The sim's answers are its own (`sta_sim::combat::boarding::{transport_allowed,
/// can_transport}`); the client adds only the palette flag.
///
/// The capture command (`TRANSPORT_ATTACK`) has flags of its own in its command ODF, so it does not ask for the
/// `transporter` flag (`attack`; read from the executable and data, static).
pub(super) struct TransportState { pub(super) shown: bool, pub(super) family: bool, pub(super) ready: bool, pub(super) attack: bool }

pub(super) fn transport_state(db: &ContentDb, def: &sta_content::UnitDef, kind: EntityKind, u: &UnitView) -> TransportState {
    let crew_max = u.crew.map_or(Fixed::ZERO, |c| c[1]);
    let shown = matches!(kind, EntityKind::Craft | EntityKind::Station) && def.planet_role.is_none() && crew_max > Fixed::ZERO;
    let palette = palette_transporter(db, def, crew_max);
    let allowed = shown && sta_sim::combat::boarding::transport_allowed(db, def, crew_max);
    let crewed = u.crew.is_some_and(|c| sta_sim::combat::boarding::can_transport(db, def, c));
    TransportState {
        shown,
        family: allowed && palette,
        ready: allowed && palette && crewed,
        attack: allowed && crewed && sta_sim::combat::boarding::attack_capable(db, def),
    }
}

/// Whether the player's palette offers the transport command for a unit: in the Armada II family the unit's
/// `transporter` flag, off when an original ODF (one with a classLabel) leaves it out (the engine's default; it
/// gates the palette only, the sim takes the order without it; read from the executable, static). STA64's own
/// content without the key: any crewed unit. Armada I reads no such key.
fn palette_transporter(db: &ContentDb, def: &sta_content::UnitDef, crew_max: Fixed) -> bool {
    let crewed = crew_max > Fixed::ZERO;
    if db.profile() == sta_content::Profile::Sta1Classic {
        return crewed;
    }
    def.transport.transporter.unwrap_or(crewed && !(db.profile().is_armada2() && def.raw.class_label().is_some()))
}

/// How the Armada I transporter button stands for the own selection (all measured on the
/// original). Other families' buttons are not measured: neither lit nor cancelling.
#[derive(Debug, Default)]
pub struct RailTransport {
    /// Lit: every own selected unit is transporting.
    pub lit: bool,
    /// What a press stops instead of arming a pick: empty unless the selection's lead unit is
    /// transporting, then every own selected unit that is. STA64's lead is the first own
    /// selected unit.
    pub stop: Vec<EntityId>,
}

pub fn rail_transport(feed: &HudFeed) -> RailTransport {
    if feed.content.as_deref().is_none_or(|db| db.profile() != sta_content::Profile::Sta1Classic) {
        return RailTransport::default();
    }
    let own = feed.own_selection();
    let on = |id: &EntityId| feed.view.transport_rows.binary_search_by_key(id, |row| row.0).is_ok();
    let stop = if own.first().is_some_and(on) { own.iter().copied().filter(on).collect() } else { Vec::new() };
    RailTransport { lit: !own.is_empty() && own.iter().all(on), stop }
}

/// Armada I can aim with any crew aboard. Picking a target still checks the crew floor.
pub fn transport_can_aim(feed: &HudFeed, caps: &Capabilities) -> bool {
    if feed.content.as_deref().is_some_and(|db| db.profile() == sta_content::Profile::Sta1Classic) {
        caps.transport_has_crew
    } else {
        caps.transport_ready
    }
}

/// The carriers of `ids` close enough to `target` for the pick: Armada I refuses an
/// out-of-range target at the pick (the invalid cursor, no order; measured), centre to centre.
/// Other families leave range to the sim.
pub fn in_transport_range(feed: &HudFeed, ids: Vec<EntityId>, target: EntityId) -> Vec<EntityId> {
    let Some(db) = feed.content.as_deref().filter(|db| db.profile() == sta_content::Profile::Sta1Classic) else { return ids };
    let Some(to) = feed.view.unit(target).map(|u| u.pos.to_f32()) else { return Vec::new() };
    let range = db.rules().transporter().range.to_f32();
    ids.into_iter().filter(|id| feed.view.unit(*id).is_some_and(|u| {
        let from = u.pos.to_f32();
        (0..3).map(|a| (from[a] - to[a]).powi(2)).sum::<f32>() <= range * range
    })).collect()
}

/// Ready carriers for the selected transport command, including the extra Roots attack gate.
pub fn transporters(feed: &HudFeed, ids: &[EntityId], attack: bool) -> Vec<EntityId> {
    let Some(db) = feed.content.as_deref() else { return Vec::new() };
    ids.iter().copied().filter(|id| feed.view.unit(*id).is_some_and(|u| {
        let caps = one(db, &feed.view, u);
        if attack { caps.transport_attack_ready } else { caps.transport_ready }
    })).collect()
}
