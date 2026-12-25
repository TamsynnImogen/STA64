//! What the player points at and has grouped. (`sim_link::Selection` is what is selected.)

use bevy::prelude::*;
use sta_sim::EntityId;

/// The current live map hover, when one is valid. Written by `input::hover`.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct HoveredUnit(pub Option<EntityId>);

/// Control groups 1..=9 and the last recall, for the double tap. Written by `input::select`, by `sim_link` (a
/// replaced or dying unit) and by `save` (a load).
#[derive(Resource, Default, Debug)]
pub struct ControlGroups {
    pub groups: [Vec<EntityId>; 9],
    pub(crate) last_tap: Option<(f64, usize)>,
}

/// Whether a unit can be picked at all: not while it is dying.
pub(crate) fn selectable(unit: &sta_sim::UnitView) -> bool {
    let flags = unit.flags;
    flags.contains(sta_sim::view::UnitFlags::SELECTABLE) && !flags.contains(sta_sim::view::UnitFlags::DYING)
}
