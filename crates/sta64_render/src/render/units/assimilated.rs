//! The assimilated look of a craft: the parts under its model's `borg` node, and its second pictures.
//!
//! Rule (read from the executables, static; Armada I and II, the Fleet Operations games run Armada II's routine): a
//! craft has the look while its own race is the one named [`BORG`]. Its own race, not its player's: the class's
//! `race` when it is made, the race of the craft that boarded it after a capture, the race a mission script gives it.
//! The original asks at every draw, so the look comes and goes with the race. It switches the look only where a
//! craft is drawn with its class's own model; a model drawn for something else (a disguise, a picture of a class)
//! keeps what the last craft of that class left there. STA64 draws a unit that shows another model (a disguise, a
//! cocoon) without the look, and a model that stands for no unit (a picture of a class) by its class's race; in Roots
//! what is being built by the race of its builder and a placement ghost by the player's ([`picture_has_look`]).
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

/// Whether the picture of a class, which is no unit of the sim, has the look. Roots goes by the race of the unit that
/// builds it (`builder`, where there is one) and draws a placement ghost by the race of the player who places it
/// (`placing`; read from its executable, static, where that race was not followed to its source). The others have no
/// rule for a picture; STA64 draws it by the race of its class.
pub fn picture_has_look(profile: sta_content::Profile, builder: Option<bool>, placing: Option<&str>, class_race: &str) -> bool {
    use sta_content::Profile;
    let of_class = race_is_assimilated(class_race);
    match profile {
        Profile::Fo4 => builder.or(placing.map(race_is_assimilated)).unwrap_or(of_class),
        Profile::Native | Profile::Sta1Classic | Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 => of_class,
    }
}

/// Whether a unit's model was `built` for another answer of its race than the view gives now. A unit without a
/// model yet, or one the view no longer holds, is left alone. [`super::sync_units`] draws such a unit anew.
pub fn built_otherwise(built: Option<Assimilated>, view: &WorldView, content: &sta_content::ContentDb, id: EntityId) -> bool {
    built.is_some_and(|built| view.unit(id).is_some() && unit_is_assimilated(view, content, id) != built.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sta_content::Profile;

    #[test]
    fn a_picture_has_the_look_of_its_builder_or_player_in_roots_and_of_its_class_elsewhere() {
        let roots = |builder, placing, class| picture_has_look(Profile::Fo4, builder, placing, class);
        assert!(roots(Some(true), Some("reds"), "reds") && !roots(Some(false), Some(BORG), BORG), "the builder's race");
        assert!(roots(None, Some(BORG), "reds") && !roots(None, Some("reds"), BORG), "the race of the player who places it");
        assert!(roots(None, None, BORG) && !roots(None, None, "reds"), "a picture that stands alone");
        for game in [Profile::Native, Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4] {
            assert!(picture_has_look(game, Some(false), None, BORG) && !picture_has_look(game, Some(true), Some(BORG), "reds"), "{game:?}");
        }
    }
}
