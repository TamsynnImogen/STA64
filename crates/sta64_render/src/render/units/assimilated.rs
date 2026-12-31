//! The assimilated look of a craft: the parts under its model's `borg` node, and its second pictures.
//!
//! Rule (read from the executables, static; Armada I and II, the Fleet Operations games run Armada II's routine): a
//! craft has the look while its own race is the one named [`BORG`]. Its own race, not its player's: the class's
//! `race` when it is made, the race of the craft that boarded it after a capture, the race a mission script gives it.
//! The original asks at every draw, so the look comes and goes with the race. It switches the look only where a
//! craft is drawn with its class's own model; a model drawn for something else (a disguise, a picture of a class)
//! keeps what the last craft of that class left there. STA64 draws a unit that shows another model (a disguise, a
//! build visual) without the look, and a model that stands for no unit (a picture of a class) by its class's race.
//!
//! A model is built with or without the look ([`crate::render::model_scene::SpawnCtx::borg`]), so a unit whose race
//! changes sides is drawn anew.

use bevy::prelude::*;
use sta_sim::{EntityId, WorldView};


/// The name of the race whose craft are drawn assimilated (lookup name; read from the executables, static). The
/// engine compares it as written, so a race named with a capital has no such look.
const BORG: &str = "borg";

/// On a unit's root: whether its race asked for the assimilated look when its model was built.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Assimilated(pub bool);

/// Whether the race named `race` is drawn assimilated.
pub fn race_is_assimilated(race: &str) -> bool {
    race == BORG
}

/// Whether unit `id` is drawn assimilated in this view.
pub fn unit_is_assimilated(view: &WorldView, content: &sta_content::ContentDb, id: EntityId) -> bool {
    crate::render::race_colours::unit_race(view, content, id).is_some_and(race_is_assimilated)
}

/// Whether a unit's model was `built` for another answer of its race than the view gives now. A unit without a
/// model yet, or one the view no longer holds, is left alone. [`super::sync_units`] draws such a unit anew.
pub fn built_otherwise(built: Option<&Assimilated>, view: &WorldView, content: &sta_content::ContentDb, id: EntityId) -> bool {
    built.is_some_and(|built| view.unit(id).is_some() && unit_is_assimilated(view, content, id) != built.0)
}
