//! The renderer's one shared team colour (Armada II family: stock Armada II, FO 3.x, FO 4, Roots, and STA64's
//! native profile with them).
//!
//! The rule and its grades (read from the executables and the hooks, static):
//!
//! - **One colour.** The engine keeps a single current team colour. A model's `team*` face groups are drawn in it,
//!   whatever drew the model; there is no team colour per model. It starts pure green when the engine starts.
//! - **Who sets it.** Only the generic object draw writes it: each object writes its own team colour (its race's in a
//!   scripted mission, `render::race_colours`) just before its model is drawn, before the view test, so an object
//!   off screen writes it too. An object the local player does not see, and one past the object culling distance
//!   from the camera ([`within_draw_distance`]), is skipped and writes nothing. Objects drawn as a holographic projection write nothing. Background planets, a
//!   construction rig's placement ghost and the other objects drawn some other way do not count.
//! - **Order.** The object pass goes through the object list newest first, so its last writer is the **oldest** object
//!   the local player sees. Ordnance is drawn after the object pass, so every ordnance drawn as its model
//!   ([`OrdnanceModel`]) takes that oldest object's colour, all of them the same one. With no writer in a frame the
//!   colour of the frame before stands.
//! - **Projections.** A running projection is drawn in the object pass, in its object's place, with no colour of its
//!   own: it takes the colour of the object drawn just before it, the nearest newer one; when it is the newest, the
//!   colour the frame before ended with.
//!
//! The order, the projection's colour, the carried colour of the newest projection, and that fogged and far objects do
//! not count while near ones off screen do: measured in Roots; the rest of the family runs the same routine (static).
//!
//! STA64's objects are ordered by their sim id, which only grows, so "oldest" is the lowest [`EntityId`]; the objects
//! seen are the ones the client draws for the sim ([`SimEntities`]).
//!
//! An object counts unless its root is hidden (class- or script-hidden, or out of sight), it is too far away, it is
//! drawn as a projection or its class is `background_obj`.
//!
//! INTERIM, not read or not measured (docs/todo/odf-shared-team-colour.md):
//! - that the sim's id order matches the original's creation order for map objects (the original creates a map's
//!   objects in the map file's order, first, so usually one of them is the oldest);
//! - the colour carried into a frame: debris chunks, building effects and 3D text also write the colour after the
//!   object pass; STA64 carries the end of the last object pass instead.
//!
//! Armada I is not read: its ordnance models stay white (`render/fx/a1.rs`) and nothing here applies.
//!
//! Client-only, no simulation state. Stable from frame to frame: the same objects give the same colour.

use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use sta_core::EntityId;

use crate::game::mission_host::MissionRun;
use crate::map::MainCamera;
use crate::render::appearance::ModelPart;
use crate::render::cull::{CullParams, ScriptView};
use crate::render::hulls::{HullMaterial, HullSource};
use crate::render::fx::a1::OrdnanceModel;
use crate::render::model_scene::TeamPart;
use crate::render::units::{ProjectionVisual, TeamColour};
use crate::sim_link::{ContentRes, SimEntities, SimLink};
use crate::viewer::{MapTeamColours, TeamColours};

/// The colour the engine starts with (read from the executable, static).
pub const START_COLOUR: Color = Color::srgb(0.0, 1.0, 0.0);

/// The shared team colour as the last object pass left it: what every ordnance model's team groups are drawn in.
#[derive(Resource, Debug, Clone, Copy, PartialEq)]
pub struct SharedTeamColour(pub Color);

impl Default for SharedTeamColour {
    fn default() -> Self {
        SharedTeamColour(START_COLOUR)
    }
}

/// The model root of a running projection (`render::units::sync_projections`): its team groups take the shared
/// colour the object draw left before it, held in its [`TeamColour`].
#[derive(Component, Debug, Clone, Copy)]
pub struct ProjectedModel;

/// A `team*` face group of a model whose team colour is the shared one: its root (an [`OrdnanceModel`] or a
/// [`ProjectedModel`]) and the part's own material, recoloured.
#[derive(Component, Debug, Clone)]
pub struct SharedTeamPart {
    root: Entity,
    base: Handle<StandardMaterial>,
}

/// Whether `profile` draws team groups through the shared colour: every profile but Armada I (not read).
pub fn shares_team_colour(profile: sta_content::Profile) -> bool {
    profile != sta_content::Profile::Sta1Classic
}

/// The colour the object pass ends with: the oldest writer's (lowest id), `None` when nothing wrote it.
pub fn last_object_colour(writers: &[(EntityId, Color)]) -> Option<Color> {
    writers.iter().min_by_key(|w| w.0).map(|w| w.1)
}

/// The colour a projection on object `projected` is drawn in: the writer drawn just before it in the newest-first
/// pass (the lowest id above its own), else `carried`, the colour the frame started with.
pub fn projection_colour(writers: &[(EntityId, Color)], projected: EntityId, carried: Color) -> Color {
    writers.iter().filter(|w| w.0 > projected).min_by_key(|w| w.0).map_or(carried, |w| w.1)
}

/// The model radius over which a big craft, station or planet is drawn from proportionally farther away (read from the
/// executable, static).
const BIG_RADIUS: f32 = 100.0;

/// Whether the object pass reaches an object `distance` from the camera ([`CullParams::distance`]): not past the
/// object culling distance, which grows with the model radius for craft, stations and planets over [`BIG_RADIUS`]
/// (read from the executable, static; the Roots bench points fit it). Fleet Operations 4 and Roots draw a class with
/// `renderIgnoreCameraDistance` at any distance (hook, static).
fn within_draw_distance(limits: &CullParams, distance: f32, profile: sta_content::Profile, def: Option<&sta_content::UnitDef>) -> bool {
    use sta_content::Profile;
    if !limits.object_culling {
        return true;
    }
    let Some(def) = def else { return distance <= limits.cull };
    if matches!(profile, Profile::FleetOps4 | Profile::Fo4) && def.raw.bool("renderIgnoreCameraDistance") == Some(true) {
        return true;
    }
    let grows = def.class.is_craft() || def.class.is_station() || matches!(def.class.0.as_str(), "planet" | "planet_obj");
    let radius = def.radius.to_f32();
    let limit = if grows && radius > BIG_RADIUS { limits.cull * radius / BIG_RADIUS } else { limits.cull };
    distance <= limit
}

/// Each frame: the objects that write the shared colour, the colour the pass ends with, and each running projection's
/// colour. Runs after the units view is placed (`render::units`).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn update(
    link: Res<SimLink>,
    content: Option<Res<ContentRes>>,
    mission: Option<Res<MissionRun>>,
    teams: Option<Res<TeamColours>>,
    map_teams: Option<Res<MapTeamColours>>,
    map: Res<SimEntities>,
    mut shared: ResMut<SharedTeamColour>,
    limits: Option<Res<CullParams>>,
    script: Option<Res<ScriptView>>,
    camera: Query<&GlobalTransform, MainCamera>,
    roots: Query<(Option<&TeamColour>, Option<&Visibility>, Option<&ProjectionVisual>, Option<&Transform>), Without<ProjectedModel>>,
    mut projected: Query<&mut TeamColour, With<ProjectedModel>>,
) {
    if content.as_ref().is_some_and(|c| !shares_team_colour(c.0.profile())) {
        return;
    }
    let view = link.curr();
    // With no camera or no limits (a headless view) nothing is too far.
    let limits = limits.map(|l| script.map_or(*l, |s| l.with_script(&s)));
    let eye = camera.single().ok().map(|c| c.translation());
    let mut writers: Vec<(EntityId, Color)> = Vec::new();
    let mut projections: Vec<(EntityId, Entity)> = Vec::new();
    for (&id, &e) in &map.0 {
        let Ok((colour, visibility, projection, place)) = roots.get(e) else { continue };
        if visibility == Some(&Visibility::Hidden) {
            continue;
        }
        if let Some(p) = projection {
            projections.push((id, p.child));
            continue;
        }
        let Some(unit) = view.unit(id) else { continue };
        let def = content.as_ref().and_then(|c| c.0.unit(unit.def));
        if let (Some(content), Some(limits), Some(eye), Some(place)) = (&content, &limits, eye, place)
            && !within_draw_distance(limits, CullParams::distance(eye, place.translation), content.0.profile(), def)
        {
            continue;
        }
        if def.is_some_and(|d| d.class.0.eq_ignore_ascii_case("background_obj")) {
            continue;
        }
        // A root the units view coloured carries its colour; a map-drawn object takes its owner's (or its race's in a
        // scripted mission), as `render::race_colours` gives the view's roots.
        let colour = colour.map(|c| c.0).unwrap_or_else(|| {
            content
                .as_ref()
                .and_then(|c| crate::render::race_colours::mission_race_hull(mission.is_some(), view, &c.0, id))
                .unwrap_or_else(|| crate::render::race_colours::team_hull(teams.as_deref(), map_teams.as_deref(), unit.owner))
        });
        writers.push((id, colour));
    }
    let carried = shared.0;
    if let Some(colour) = last_object_colour(&writers)
        && shared.0 != colour
    {
        shared.0 = colour;
    }
    for (id, child) in projections {
        let colour = projection_colour(&writers, id, carried);
        if let Ok(mut team) = projected.get_mut(child)
            && team.0 != colour
        {
            team.0 = colour;
        }
    }
}

/// Recolour the `team*` groups of ordnance models and projected models: an ordnance model's to the shared colour, a
/// projection's to its [`TeamColour`]. Each new group is found once, by its root; the recoloured materials are shared
/// by every group with the same material and colour.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn tint(
    mut commands: Commands,
    content: Option<Res<ContentRes>>,
    shared: Option<Res<SharedTeamColour>>,
    new_parts: Query<(Entity, &ModelPart), Added<TeamPart>>,
    parents: Query<&ChildOf>,
    slots: Query<Option<&TeamColour>, Or<(With<OrdnanceModel>, With<ProjectedModel>)>>,
    parts: Query<(Entity, &SharedTeamPart, Option<&MeshMaterial3d<StandardMaterial>>, Option<&HullSource>)>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut made: Local<HashMap<(AssetId<StandardMaterial>, [u8; 4]), Handle<StandardMaterial>>>,
) {
    if !content.is_some_and(|c| shares_team_colour(c.0.profile())) {
        return;
    }
    let shared = shared.map_or(START_COLOUR, |s| s.0);
    let mut recolour = |base: &Handle<StandardMaterial>, colour: Color, materials: &mut Assets<StandardMaterial>| {
        let key = (base.id(), colour.to_srgba().to_u8_array());
        if let Some(h) = made.get(&key) {
            return Some(h.clone());
        }
        let mut material = materials.get(base)?.clone();
        material.base_color = colour;
        let handle = materials.add(material);
        made.insert(key, handle.clone());
        Some(handle)
    };
    // The part's standard material becomes `handle`. With the hull look on, `hulls::apply` has replaced it by a hull
    // material made from the standard one it had then: drop that conversion so `apply` (ordered after this system)
    // converts the recoloured one again; its hull materials are keyed by the standard material, so they stay shared.
    let rebind = |commands: &mut Commands, e: Entity, handle: Handle<StandardMaterial>| {
        commands
            .entity(e)
            .try_remove::<(HullSource, MeshMaterial3d<HullMaterial>)>()
            .try_insert(MeshMaterial3d(handle));
    };
    let colour_of = |root: Entity| slots.get(root).ok().map(|team| team.map_or(shared, |t| t.0));
    for (e, part) in &new_parts {
        let Some(root) = parents.iter_ancestors(e).find(|a| slots.contains(*a)) else { continue };
        let Some(colour) = colour_of(root) else { continue };
        commands.entity(e).insert(SharedTeamPart { root, base: part.base.clone() });
        if let Some(handle) = recolour(&part.base, colour, &mut materials) {
            rebind(&mut commands, e, handle);
        }
    }
    for (e, part, standard, hull) in &parts {
        let Some(colour) = colour_of(part.root) else { continue };
        let Some(handle) = recolour(&part.base, colour, &mut materials) else { continue };
        // What the part shows now: its standard material, or the one its hull material was made from.
        let current = hull.map(|h| &h.source).or(standard.map(|m| &m.0));
        if current != Some(&handle) {
            rebind(&mut commands, e, handle);
        }
    }
}

#[cfg(test)]
#[path = "shared_team_colour_tests.rs"]
mod tests;
