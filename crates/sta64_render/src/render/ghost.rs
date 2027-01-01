//! The look of a building that is not there yet: the ghost under the cursor (`ui::hud::ghost` places it) and the
//! blueprint of a station whose construction waits.

use bevy::prelude::*;
use sta_sim::ContentKey;
use sta_sim::production::site::SiteError;

use crate::render::hulls::{HullMaterial, HullSource};
use crate::render::team_colour_option::PlainLook;

/// Tint of a ghost over a clear site.
pub const CLEAR: Color = Color::srgba(0.35, 1.0, 0.4, 0.75);
/// Tint of a ghost over a blocked site.
pub const BLOCKED: Color = Color::srgba(1.0, 0.25, 0.2, 0.75);

/// Footprint of a ghost over a clear site that is good for the class ([`Ghost::beneficial`]). Colour: STA64's own,
/// the original has a tile picture.
pub const BENEFICIAL: Color = Color::srgba(0.3, 0.55, 1.0, 0.75);

/// Placed stations awaiting the start of construction appear as faint blueprints.
pub const PINNED: Color = Color::srgba(0.35, 1.0, 0.4, 0.15);

/// A station blueprint owned by the construction renderer, not the cursor.
#[derive(Component, Debug)]
pub struct PinnedBlueprint;

/// The ghost entity; `status` is whether the site under the cursor is clear.
#[derive(Component, Debug)]
pub struct Ghost {
    pub def: ContentKey,
    pub status: Option<Result<(), SiteError>>,
    /// The site is good for the class (`beneficialBuild`, Fleet Operations): its footprint has a colour of its own.
    pub beneficial: bool,
    painted: Option<Result<(), SiteError>>,
    own: Vec<(Entity, Handle<StandardMaterial>)>,
}

impl Ghost {
    /// A ghost of `def` that is not painted yet.
    pub fn new(def: ContentKey, status: Option<Result<(), SiteError>>) -> Self {
        Self { def, status, beneficial: false, painted: None, own: Vec::new() }
    }

    pub fn pinned(def: ContentKey) -> Self {
        Self::new(def, Some(Ok(())))
    }
}

/// The footprint grid under a ghost, a child of its own: the ghost's tint leaves it alone.
#[derive(Component)]
pub struct FootprintGrid;

fn paint(color: Color) -> impl Fn(&mut StandardMaterial) {
    move |m| {
        // A dark diffuse map or its cut-out alpha must not attenuate the
        // blueprint. These changes are made only to the ghost's material copy.
        m.base_color_texture = None;
        m.normal_map_texture = None;
        m.metallic_roughness_texture = None;
        m.occlusion_texture = None;
        m.emissive_texture = None;
        m.base_color = color;
        m.alpha_mode = AlphaMode::Blend;
        m.unlit = true;
        m.emissive = LinearRgba::BLACK;
        m.metallic = 0.0;
        m.reflectance = 0.0;
        m.perceptual_roughness = 1.0;
    }
}

/// Give the ghost's model translucent materials of its own (the model's parts
/// share theirs with real units) and keep them tinted by the site's status.
#[allow(clippy::too_many_arguments)]
pub fn tint_ghost(
    mut commands: Commands,
    mut ghosts: Query<(Entity, &mut Ghost, Option<&PinnedBlueprint>)>,
    children: Query<&Children>,
    handles: Query<&MeshMaterial3d<StandardMaterial>>,
    hull_sources: Query<&HullSource>,
    footprints: Query<(), With<FootprintGrid>>,
    assets: Option<ResMut<Assets<StandardMaterial>>>,
    sprites: crate::render::sprites::material::SpriteDemotion,
) {
    let Some(mut assets) = assets else { return };
    for (root, mut g, pinned) in &mut ghosts {
        let Some(status) = g.status else { continue };
        let mut new_parts = false;
        for d in children.iter_descendants(root) {
            if footprints.get(d).is_ok() {
                continue;
            }
            if let Some((_, own)) = g.own.iter().find(|(entity, _)| *entity == d) {
                if hull_sources.get(d).is_ok() {
                    commands
                        .entity(d)
                        .remove::<HullSource>()
                        .remove::<MeshMaterial3d<HullMaterial>>()
                        .insert(MeshMaterial3d(own.clone()));
                }
                continue;
            }
            // A sprite node on its shared look (ADR 0009 S4): its copy is the private material its
            // own would be now, painted below with the rest.
            if let Some(own) = sprites.demote(&mut commands, &mut assets, d) {
                g.own.push((d, own));
                new_parts = true;
                continue;
            }
            let source = hull_sources.get(d).ok().map(|h| h.source.clone());
            let original = source
                .or_else(|| handles.get(d).ok().map(|h| h.0.clone()));
            let Some(copy) = original.and_then(|h| assets.get(&h).cloned()) else {
                continue;
            };
            let own = assets.add(copy);
            // The status colour is not a team colour: the Team Colors option leaves the copy alone.
            commands
                .entity(d)
                .remove::<(HullSource, MeshMaterial3d<HullMaterial>, PlainLook)>()
                .insert(MeshMaterial3d(own.clone()));
            g.own.push((d, own));
            new_parts = true;
        }
        if g.painted == Some(status) && !new_parts && !g.own.is_empty() {
            continue;
        }
        let color = if pinned.is_some() {
            PINNED
        } else if status.is_ok() {
            CLEAR
        } else {
            BLOCKED
        };
        let apply = paint(color);
        for (_, h) in &g.own {
            if let Some(mut m) = assets.get_mut(h) {
                apply(&mut m);
            }
        }
        if !g.own.is_empty() {
            g.painted = Some(status);
        }
    }
}
