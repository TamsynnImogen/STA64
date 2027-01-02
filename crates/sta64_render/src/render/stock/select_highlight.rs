//! `selectHighlight`: a unit of a class that sets it lights up in its team colour while the local player has it
//! selected or under the pointer.
//!
//! The rule (the three Fleet Operations hooks, read from the hooks, static; Armada I and stock Armada II have no such
//! key):
//!
//! - only the local player's own objects, never an ally's or an enemy's;
//! - while the object is drawn, its team colour times [`SELECTED`] when it is selected, else times [`HOVERED`] when it is
//!   under the pointer, stands in for the scene's ambient light. It replaces that light and is not added to it, and like
//!   it does not reach unlit or bump-mapped parts;
//! - off unless the class sets the key ([`sta_content::DisplayDef`]).
//!
//! The colour goes to the hull shader in the unit's slot (`render/hulls/fade.rs`).

use std::collections::BTreeMap;

use bevy::prelude::*;

use crate::render::units::TeamColour;
use crate::shared::local_player::LocalPlayer;
use crate::shared::selection::HoveredUnit;
use crate::sim_link::{ContentRes, Selection, SimEntities, SimLink};

/// The share of the team colour on a selected object, and on one only under the pointer (read from the hooks, static).
const SELECTED: f32 = 0.3;
const HOVERED: f32 = 0.2;

/// The colour that stands in for the scene's ambient light on a unit's hull, in display values.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct HullHighlight(pub Vec3);

/// The highlight of an object in `team`'s colour.
fn highlight(team: Color, selected: bool) -> HullHighlight {
    let c = team.to_srgba();
    HullHighlight(Vec3::new(c.red, c.green, c.blue) * if selected { SELECTED } else { HOVERED })
}

/// Each frame: the highlights of the local player's selected and hovered units, on their roots.
#[allow(clippy::too_many_arguments)]
pub(crate) fn collect(
    mut commands: Commands,
    link: Option<Res<SimLink>>,
    content: Option<Res<ContentRes>>,
    entities: Option<Res<SimEntities>>,
    local: Option<Res<LocalPlayer>>,
    selection: Option<Res<Selection>>,
    hovered: Option<Res<HoveredUnit>>,
    teams: Query<&TeamColour>,
    lit: Query<(Entity, &HullHighlight)>,
) {
    // Without a match there is nothing to collect from.
    let (Some(link), Some(content), Some(entities)) = (link, content, entities) else { return };
    let mut want: BTreeMap<Entity, HullHighlight> = BTreeMap::new();
    if let Some(player) = local.and_then(|l| l.0) {
        let selected = selection.iter().flat_map(|s| s.0.iter().map(|id| (*id, true)));
        // Selected wins over hovered: it comes last.
        for (id, selected) in hovered.iter().filter_map(|h| h.0).map(|id| (id, false)).chain(selected) {
            let Some(unit) = link.curr().unit(id).filter(|u| u.owner == player) else { continue };
            if !content.0.unit(unit.def).is_some_and(|def| def.display.select_highlight) {
                continue;
            }
            if let Some(&e) = entities.0.get(&id)
                && let Ok(team) = teams.get(e)
            {
                want.insert(e, highlight(team.0, selected));
            }
        }
    }
    for (e, now) in &lit {
        match want.remove(&e) {
            Some(h) if h == *now => {}
            Some(h) => {
                commands.entity(e).try_insert(h);
            }
            None => {
                commands.entity(e).try_remove::<HullHighlight>();
            }
        }
    }
    for (e, h) in want {
        commands.entity(e).try_insert(h);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_selected_unit_is_brighter_than_a_hovered_one() {
        let team = Color::srgb(1.0, 0.5, 0.0);
        assert!(highlight(team, true).0.abs_diff_eq(Vec3::new(0.3, 0.15, 0.0), 1e-6));
        assert!(highlight(team, false).0.abs_diff_eq(Vec3::new(0.2, 0.1, 0.0), 1e-6));
    }
}
