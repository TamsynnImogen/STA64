//! Shared presentation policy for rendering, sound and footage.
//! Only filter the supplied view. Simulation sight and targeting stay in sta_sim.

use std::collections::BTreeSet;
use sta_sim::view::UnitFlags;
use sta_sim::{EntityId, PlayerId, WorldView};

/// The units the client draws, hears and outlines: every unit with no local player; what
/// `visible_to(local)` lists; and, while `reveal` (a cineractive), also every unit that is not cloaked.
pub(crate) fn drawn_units(view: &WorldView, local: Option<PlayerId>, reveal: bool) -> Vec<&sta_sim::UnitView> {
    match local {
        None => view.units.iter().collect(),
        Some(p) if reveal => {
            let seen: BTreeSet<EntityId> = view.visible_to(p).into_iter().map(|u| u.id).collect();
            view.units.iter().filter(|u| seen.contains(&u.id) || !u.flags.contains(UnitFlags::CLOAKED)).collect()
        }
        Some(p) => view.visible_to(p),
    }
}
