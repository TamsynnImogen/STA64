//! The player's "Team Colors" option of the Fleet Operations games and Roots (`Settings::team_colors`): off by default, and off, no model shows
//! a team or race colour.
//!
//! The rule and its grades (Fleet Operations 3: the same code as in the other two, read from the executable and the hook, static; not
//! seen on a frame):
//!
//! - **One switch for every model.** A `team*` face group takes the shared team colour (`render::shared_team_colour`)
//!   only while the option is on; off, it is lit with the colours its own lighting material carries. Ships, stations,
//!   building sites, placement ghosts, last-seen copies, projections, model ordnance and flying debris all go through
//!   it, whatever the kind of game (read from the executable and the hook, static; measured for ships in both, for
//!   stations in Fleet Operations 4 and for projections in Roots).
//! - **Textures.** Off, a model that is read takes `<texture>_ntc` in place of a texture where that file exists
//!   (hook, static). The original picks it when the model is read; STA64 switches it at once with the option.
//! - **What it leaves alone.** The radar, the strategic marks, the selection, sprites and beams, bars and lists read
//!   the player's colour themselves (static).
//! - **Which games.** Fleet Operations 3, Fleet Operations 4 (Evolution) and Roots, off by default in all (measured in
//!   the last two; Fleet Operations 3 read from the executable, static). Both Fleet Operations hide the check box; STA64
//!   shows it there too (docs/DIFFERENCES.md). The other games have no such option.
//!
//! Client-only: the simulation keeps every player's colour, and mission scripts read and set it as before.

use std::collections::HashMap;

use bevy::prelude::*;
use sta_content::Profile;

use crate::shared::settings::Settings;
use crate::render::fx::specials::FadeMat;
use crate::render::hulls::HullSource;
use crate::sim_link::ContentRes;

/// The ending of the texture that stands in for another one while team colours are off.
const PLAIN_SUFFIX: &str = "_ntc";

/// The name of the texture a model shows in place of `diffuse` while team colours are off.
pub fn plain_texture_name(diffuse: &str) -> String {
    format!("{}{PLAIN_SUFFIX}", crate::render::mapped::stem(diffuse))
}

/// Whether the game of `profile` offers the option to the player.
pub fn offered(profile: Profile) -> bool {
    profile.has_fo_hook()
}

/// Whether models are drawn without team colours now. Without settings (a headless run) the default holds.
pub fn hidden(content: Option<&ContentRes>, settings: Option<&Settings>) -> bool {
    content.is_some_and(|c| offered(c.0.profile())) && !settings.is_some_and(|s| s.team_colors)
}

/// A texture and the one that replaces it while team colours are off.
#[derive(Debug, Clone, PartialEq)]
pub struct PlainTexture {
    pub coloured: Handle<Image>,
    pub plain: Handle<Image>,
}

/// What a model part is drawn with while team colours are off, where it differs.
#[derive(Component, Debug, Clone, Default, PartialEq)]
pub struct PlainLook {
    /// A `team*` group's colour without the team's; `None` on any other group.
    pub colour: Option<Color>,
    pub texture: Option<PlainTexture>,
    /// The bump map that goes with [`Self::texture`].
    pub bump: Option<PlainTexture>,
}

/// `colour` as [`apply`] writes it: one bit away from the authored colour, too little to see. A material in exactly this
/// colour was painted here; one in the authored colour itself was given that colour by another system (white for an
/// object without an owner).
fn painted(colour: Color) -> Color {
    let mut c = colour.to_srgba();
    c.red = if c.red > 0.0 { c.red.next_down() } else { f32::EPSILON };
    c.into()
}

impl PlainLook {
    fn put_on(&self, m: &mut StandardMaterial) {
        if let Some(colour) = self.colour {
            m.base_color = painted(colour).with_alpha(m.base_color.alpha());
        }
        for (slot, swap) in [(&mut m.base_color_texture, &self.texture), (&mut m.normal_map_texture, &self.bump)] {
            if let Some(swap) = swap
                && slot.as_ref() == Some(&swap.coloured)
            {
                *slot = Some(swap.plain.clone());
            }
        }
    }

    fn take_off(&self, m: &mut StandardMaterial, colour: Color) {
        if self.colour.is_some() {
            m.base_color = colour.with_alpha(m.base_color.alpha());
        }
        for (slot, swap) in [(&mut m.base_color_texture, &self.texture), (&mut m.normal_map_texture, &self.bump)] {
            if let Some(swap) = swap
                && slot.as_ref() == Some(&swap.plain)
            {
                *slot = Some(swap.coloured.clone());
            }
        }
    }
}

/// The materials now without team colours, each with the colour it gets back.
#[derive(Default)]
pub struct Plain {
    on: bool,
    materials: HashMap<AssetId<StandardMaterial>, (PlainLook, Color)>,
}

type Part = (&'static PlainLook, Option<&'static MeshMaterial3d<StandardMaterial>>, Option<&'static HullSource>, Option<&'static FadeMat>);

/// Take the team colour off the standard materials of every part with a [`PlainLook`] while [`hidden`], and put it back
/// when the option is switched on. Runs after the systems that colour parts; what they write meanwhile (a captured unit, a
/// shot in another shared colour) is the colour a material gets back. `hulls` draws hull parts from these materials.
#[allow(clippy::type_complexity)]
pub fn apply(
    content: Option<Res<ContentRes>>,
    settings: Option<Res<Settings>>,
    parts: Query<Part>,
    changed: Query<Part, Or<(Added<PlainLook>, Changed<MeshMaterial3d<StandardMaterial>>, Added<HullSource>, Added<FadeMat>)>>,
    mut events: MessageReader<AssetEvent<StandardMaterial>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut plain: Local<Plain>,
) {
    let hide = hidden(content.as_deref(), settings.as_deref());
    if !hide {
        events.clear();
        for (id, (look, colour)) in plain.materials.drain() {
            if let Some(mut m) = materials.get_mut(id) {
                look.take_off(&mut m, colour);
            }
        }
        plain.on = false;
        return;
    }
    // `original` is the material `id` was copied from for a fade: a copy of a painted one gets the original's colour back.
    let mut write = |id: AssetId<StandardMaterial>, original: Option<AssetId<StandardMaterial>>, look: &PlainLook, known: &mut HashMap<_, (PlainLook, Color)>| {
        let Some(m) = materials.get(id) else { return };
        let mut now = StandardMaterial { base_color: m.base_color, base_color_texture: m.base_color_texture.clone(), normal_map_texture: m.normal_map_texture.clone(), ..default() };
        let was = now.base_color;
        look.put_on(&mut now);
        let differs = now.base_color != was || now.base_color_texture != m.base_color_texture || now.normal_map_texture != m.normal_map_texture;
        let mine = look.colour.is_some() && now.base_color == was;
        let back = original.filter(|_| mine).and_then(|o| known.get(&o)).map(|(_, colour)| *colour);
        if back.is_some() || !mine || !known.contains_key(&id) {
            known.insert(id, (look.clone(), back.unwrap_or(was)));
        }
        if differs && let Some(mut m) = materials.get_mut(id) {
            look.put_on(&mut m);
        }
    };
    let all = !std::mem::replace(&mut plain.on, true);
    let shown = |(look, standard, hull, fade): (&PlainLook, Option<&MeshMaterial3d<StandardMaterial>>, Option<&HullSource>, Option<&FadeMat>)| {
        let id = hull.map(|h| h.source.id()).or(standard.map(|m| m.0.id()))?;
        Some((id, fade.and_then(|f| f.orig.as_ref()).map(|o| o.id()), look.clone()))
    };
    let fresh: Vec<_> = if all { parts.iter().filter_map(shown).collect() } else { changed.iter().filter_map(shown).collect() };
    for (id, original, look) in &fresh {
        write(*id, *original, look, &mut plain.materials);
    }
    for event in events.read() {
        match event {
            AssetEvent::Modified { id } => {
                if let Some((look, _)) = plain.materials.get(id).cloned() {
                    write(*id, None, &look, &mut plain.materials);
                }
            }
            AssetEvent::Removed { id } => {
                plain.materials.remove(id);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
#[path = "team_colour_option_tests.rs"]
mod tests;
