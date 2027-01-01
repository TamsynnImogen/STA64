//! Anything that turns commands into world views (S3): the real [`Sim`],
//! and the fakes [`ScriptedSource`] and [`ViewLog`]. The client's sim link,
//! the bench and net step a `dyn WorldSource` and never care which.
//!
//! [`Sim`]: crate::Sim
//! [`ScriptedSource`]: crate::fake::ScriptedSource
//! [`ViewLog`]: crate::fake::ViewLog

use std::sync::Arc;

use crate::command::Command;
use crate::view::{TickOutput, WorldView};

/// Optional authored values for a paused map object. Missing values retain the
/// definition's current simulation defaults.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct ObjectProperties {
    pub hull: Option<[crate::Fixed; 2]>,
    pub shields: Option<[[crate::Fixed; 2]; 4]>,
    pub crew: Option<[crate::Fixed; 2]>,
    pub energy: Option<crate::Fixed>,
    /// Fraction of health remaining, in `SystemView` order.
    pub systems: Option<[crate::Fixed; 5]>,
    pub resource: Option<crate::Fixed>,
    pub population: Option<crate::Fixed>,
    pub captain: Option<String>,
    pub registry: Option<String>,
    /// The original instance display name, when separate from the map label.
    pub instance_name: Option<String>,
    /// Use the definition's race when the change is an empty string.
    pub race: Option<String>,
    pub perceived_owner: Option<crate::PlayerId>,
    pub immortal: Option<bool>,
    /// Switches in SystemView order. Missing switches retain their state.
    pub systems_enabled: [Option<bool>; 5],
}

pub struct Inspection {
    pub id: crate::EntityId,
    pub owner: crate::PlayerId,
    pub at: crate::Vec3,
    pub heading: (crate::Fixed, crate::Fixed),
    pub label: Option<String>,
    pub name: Option<String>,
    pub properties: ObjectProperties,
}

/// Placement tools for a local authoring or test-play session. These take
/// effect without advancing the game clock.
pub enum PlacementEdit {
    Place {
        def: crate::ContentKey,
        owner: crate::PlayerId,
        at: crate::Vec3,
    },
    Transform {
        id: crate::EntityId,
        at: crate::Vec3,
        quarter_turns: i32,
    },
    Inspect(Box<Inspection>),
    Remove(crate::EntityId),
}

/// Definitions the editor can place as simulated objects. Map regions and
/// background scenery have their own representation in the map loader.
pub fn editable_placement(def: &sta_content::UnitDef) -> bool {
    use crate::world::EntityKind;
    !EntityKind::hidden(def)
        && def.a1_officer_upgrade_gain.is_none()
        && EntityKind::of_def(def) != EntityKind::Projectile
        && !matches!(def.class.0.as_str(), "asteroidfield" | "nebula_obj" | "background_obj")
}

/// Steps a world, one tick per call.
///
/// No method has a default answer: a source that wraps a live [`Sim`](crate::Sim) (a network
/// match's peer) would silently answer "nothing" for every method it forgot to forward, and the
/// interface would show a different game than a local match. A new method is therefore written
/// out by every live source; a source without live state (a recorded or scripted view, a test's
/// frozen view) says so with [`stateless_source!`](crate::stateless_source), which gets the new
/// method's empty answer added in the same change.
pub trait WorldSource: Send {
    /// Current destination and subsequent legs for a local movement diagnostic.
    /// A remote or recorded view may not expose its movement plan (`None`).
    fn movement_plan(&self, id: crate::EntityId) -> Option<(Option<crate::Vec3>, &[crate::Vec3])>;

    /// The path debug picture of `ids` (and the planner's obstacles when `map`) for the client's
    /// F11 overlay, worked out without changing the world ([`crate::path_debug`]). A remote or
    /// recorded view has no planner to ask (`None`).
    fn path_debug(&self, ids: &[crate::EntityId], map: bool) -> Option<crate::path_debug::PathDebug>;

    fn supports_placement_edits(&self) -> bool;

    /// The affected entity, or None if this source or placement is unsupported.
    fn edit_placement(&mut self, edit: PlacementEdit) -> Option<crate::EntityId>;

    /// Advance one tick, applying `commands` (sorted by `(player, seq)`).
    fn step(&mut self, commands: &[Command]) -> TickOutput;
    /// The world now: after the last step, or at tick 0 before any.
    fn view(&self) -> Arc<WorldView>;
    /// Immutable queue/site metadata for presentation. Sources without
    /// production state (including legacy view logs) return no rows. Command
    /// replays and snapshot restores derive it from their live `Sim`.
    fn production_view(&self) -> Vec<crate::production::view::ProductionView>;
    /// Immutable cargo metadata for presentation. Stateless sources
    /// return no rows; live simulations derive it from their economy records.
    fn cargo_view(&self) -> Vec<crate::economy::view::CargoView>;
    /// Resource-node amounts for presentation (UI-48). Stateless sources return no rows.
    fn node_view(&self) -> Vec<crate::economy::view::NodeView>;
    /// Progress of the units being recycled, for presentation, by id. Stateless sources return no rows.
    fn recycle_view(&self) -> Vec<crate::economy::recycle::RecycleView>;
    /// System states for presentation (UI-48). Stateless sources return no rows.
    fn system_view(&self) -> Vec<crate::combat::damage::SystemView>;
    /// The weapons that wait before their next shot, ascending by unit and hardpoint
    /// ([`Sim::weapon_waits`](crate::Sim::weapon_waits)). Stateless sources return no rows.
    fn weapon_waits(&self) -> Vec<crate::combat::weapons::WeaponWait>;
    /// Current impulse speed limit for each craft, ascending entity ID.
    /// Live sources include ship upgrades; view-only sources answer no rows.
    fn impulse_caps(&self) -> Vec<(crate::EntityId, crate::Fixed)>;
    /// The whole world as snapshot bytes ([`Sim::snapshot`]), for sources that
    /// can: the playtest capture (TOOL-14) reads it, nothing in the sim does.
    /// The fakes have no state to save and answer `None`.
    ///
    /// [`Sim::snapshot`]: crate::Sim::snapshot
    fn snapshot(&self) -> Option<Vec<u8>>;
}

/// Inside an `impl WorldSource for …` block: the answers of a source without live state for
/// every method but `step` and `view` (no rows, no plan, no snapshot, no placement edits).
///
/// `stateless_source!()` writes all of them. A source that answers some itself names the rest:
/// `stateless_source!(movement_plan path_debug placement_edits production_view cargo_view
/// node_view recycle_view weapon_waits impulse_caps snapshot)` leaves `system_view` to the block. A new trait
/// method gets a name here and joins the list of the form without names.
#[macro_export]
macro_rules! stateless_source {
    () => {
        $crate::stateless_source!(movement_plan path_debug placement_edits production_view cargo_view node_view recycle_view system_view weapon_waits impulse_caps snapshot);
    };
    (@ movement_plan) => {
        fn movement_plan(&self, _id: $crate::EntityId) -> Option<(Option<$crate::Vec3>, &[$crate::Vec3])> {
            None
        }
    };
    (@ path_debug) => {
        fn path_debug(&self, _ids: &[$crate::EntityId], _map: bool) -> Option<$crate::path_debug::PathDebug> {
            None
        }
    };
    (@ placement_edits) => {
        fn supports_placement_edits(&self) -> bool {
            false
        }
        fn edit_placement(&mut self, _edit: $crate::source::PlacementEdit) -> Option<$crate::EntityId> {
            None
        }
    };
    (@ production_view) => {
        fn production_view(&self) -> Vec<$crate::production::view::ProductionView> {
            Vec::new()
        }
    };
    (@ cargo_view) => {
        fn cargo_view(&self) -> Vec<$crate::economy::view::CargoView> {
            Vec::new()
        }
    };
    (@ node_view) => {
        fn node_view(&self) -> Vec<$crate::economy::view::NodeView> {
            Vec::new()
        }
    };
    (@ recycle_view) => {
        fn recycle_view(&self) -> Vec<$crate::economy::recycle::RecycleView> {
            Vec::new()
        }
    };
    (@ system_view) => {
        fn system_view(&self) -> Vec<$crate::combat::damage::SystemView> {
            Vec::new()
        }
    };
    (@ weapon_waits) => {
        fn weapon_waits(&self) -> Vec<$crate::combat::weapons::WeaponWait> {
            Vec::new()
        }
    };
    (@ impulse_caps) => {
        fn impulse_caps(&self) -> Vec<($crate::EntityId, $crate::Fixed)> {
            Vec::new()
        }
    };
    (@ snapshot) => {
        fn snapshot(&self) -> Option<Vec<u8>> {
            None
        }
    };
    ($($method:ident)+) => {
        $($crate::stateless_source!(@ $method);)+
    };
}
