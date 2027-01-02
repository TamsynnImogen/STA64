//! What the player points at and has grouped. (`sim_link::Selection` is what is selected.)

use std::collections::BTreeMap;

use bevy::prelude::*;
use sta_sim::view::Relation;
use sta_sim::{EntityId, PlayerId, Vec3 as SimVec3, WorldView};

pub use crate::engine::actions::{GROUPS, group_digit};

/// The current live map hover, when one is valid. Written by `input::hover`.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct HoveredUnit(pub Option<EntityId>);

/// The nebula under the pointer while no object is, as the entity that draws it. Written by `input::hover`, read by
/// the tooltip alone: a nebula is no target, so no click, order or ring asks for it.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct HoveredNebula(pub Option<Entity>);

/// The control groups, in the order of the digit keys from 1 to 9 and 0 ([`group_digit`]), and the last recall, for
/// the double tap. Written by `input::select`, by `sim_link` (a
/// replaced or dying unit) and by `save` (a load).
#[derive(Resource, Default, Debug)]
pub struct ControlGroups {
    pub groups: [Vec<EntityId>; GROUPS],
    pub last_tap: Option<(f64, usize)>,
}

/// The armed pick takes patrol waypoints, so the waypoint key lays points now. Written by `ui::hud`; the icon mode
/// (`render::strategic`), which shares the key, reads it at the press.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct PatrolPick(pub bool);

/// Where each ship was last ordered to go, until it arrives or is stopped,
/// for the waypoint line. The views do not carry a ship's target yet; RND-08
/// and SIM-02 replace this. Written by `input::orders` and `save`.
#[derive(Resource, Default)]
pub struct OrderTargets(pub BTreeMap<EntityId, SimVec3>);

/// The points of a move path laid while the waypoint key is held: each point and whether it was a warp move.
/// Written by `input::orders`.
#[derive(Resource, Default, Debug, Clone, PartialEq)]
pub struct WaypointPath {
    pub points: Vec<(SimVec3, bool)>,
    /// A point was laid since the waypoint key last went down: its release does not also cycle the strategic
    /// icons, which share the key.
    pub laid: bool,
}

/// Whether a unit can be picked at all: not while it is dying.
pub fn selectable(unit: &sta_sim::UnitView) -> bool {
    let flags = unit.flags;
    flags.contains(sta_sim::view::UnitFlags::SELECTABLE) && !flags.contains(sta_sim::view::UnitFlags::DYING)
}

/// Whether `id` may be targeted by the local player: with a local player, only what its team sees
/// (a kept-drawn planet outside every sensor is no target, so no order, cursor or HUD click goes
/// through the fog); without one (the bench, a view with no seat) everything drawn is, as is
/// everything in a view that carries no visibility data. Click selection, right-click orders, the order
/// cursor and HUD targeting apply this rule. Hover (`hover.rs`) filters by the seat the link speaks as
/// instead, with or without a `LocalPlayer` (kept as it was; its fog test relies on it).
pub fn target_seen(view: &sta_sim::WorldView, local: Option<sta_sim::PlayerId>, id: EntityId) -> bool {
    let Some(player) = local else { return true };
    if view.visibility.is_empty() {
        return true;
    }
    view.visibility.binary_search_by_key(&player, |v| v.0).is_ok_and(|i| view.visibility[i].1.binary_search(&id).is_ok())
}

/// Whether `id` is an object of `player` with `clearsFog = 0` that the player does not see. The engine selects nothing its
/// user does not see (Fleet Operations hooks and executable, static); every other own object is always seen.
pub fn own_unseen(view: &sta_sim::WorldView, content: Option<&sta_content::ContentDb>, player: sta_sim::PlayerId, id: EntityId) -> bool {
    view.unit(id).is_some_and(|u| u.owner == player && content.and_then(|db| db.unit(u.def)).is_some_and(|def| !def.clears_fog))
        && !target_seen(view, Some(player), id)
}

/// How the player stands toward a unit's owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    Own,
    Ally,
    Neutral,
    Enemy,
}

/// How `player` stands toward `owner`.
pub fn standing(view: &WorldView, player: PlayerId, owner: PlayerId) -> Standing {
    if owner == player {
        return Standing::Own;
    }
    let Some(me) = view.player(player) else { return Standing::Neutral };
    if let Some((_, r)) = me.relations.iter().find(|(p, _)| *p == owner) {
        return match r {
            Relation::Ally => Standing::Ally,
            Relation::Enemy => Standing::Enemy,
            _ => Standing::Neutral,
        };
    }
    // No relation recorded (the bench's scenes): same team allies, another
    // team's units are enemies, ownerless ones neutral.
    match view.player(owner) {
        Some(o) if o.team == me.team => Standing::Ally,
        Some(_) => Standing::Enemy,
        None => Standing::Neutral,
    }
}
