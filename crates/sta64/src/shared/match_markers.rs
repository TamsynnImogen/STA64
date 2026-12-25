//! What the entities of a match are tagged with by the map view and read by others.

use super::camera::BACKGROUND_LAYER;
use bevy::app::Propagate;
use bevy::camera::visibility::RenderLayers;
use bevy::prelude::*;

/// What the match's own cameras, lights and texts are tagged with, to take them
/// down when the front end returns. Set at the spawn by whoever adds something to a match: `map`, `render`, `ui`
/// and `game`.
#[derive(Component)]
pub(crate) struct MatchEntity;

/// A `background_obj` (suns, background planets, wrecks, gates) at its place in the
/// map, drawn before the scene; also an Armada I planet (see `map::planet_under_the_layers`).
/// Set by `map` and by `render::units` for what the sim spawns there.
#[derive(Component)]
#[require(Propagate<RenderLayers> = Propagate(RenderLayers::layer(BACKGROUND_LAYER)))]
pub(crate) struct BackgroundObject;

/// Whether the map's own `dlight` aimed this light (the Stock hull look uses only those;
/// an unaimed one is the viewer's default). Written by `map`.
#[derive(Component, Default)]
pub struct MapLightSource(pub bool);
