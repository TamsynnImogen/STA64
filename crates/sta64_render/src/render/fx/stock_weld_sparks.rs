//! The Stock look's build sparks: while a station or a ship at a yard is built, spark sprites run along the edges of
//! the geometry just revealed. The Remaster look keeps its own welding sparks (`specials.rs` for stations,
//! `build_visuals.rs` for yards); under Stock those are not drawn.
//!
//! The rules and their grades (read from the executable, static, in Armada I and Armada II; the Fleet Operations and
//! Roots engines run the same routine; nothing here is measured):
//!
//! - **Where.** The original reveals a build face by face (`render/construction.rs`); each newly revealed face's three
//!   edges get a spark, each edge of a mesh once, running from its lower-index vertex A to the higher B: its place is
//!   A + (B - A) p.
//!   A model that comes apart (`render/unbuild.rs`) gets the same sparks at each face it loses.
//! - **How fast.** p starts at 0 and grows by the game time passed times the built object's `weldingSpeed`
//!   ([`DEFAULT_SPEED`] without the key); the edge and its spark go once p passes 1.
//! - **Look.** The sprite the built object's `weldingSpriteName` names ([`DEFAULT_SPRITE`] without the key), drawn
//!   camera-facing, its half size the built object's `weldingRadius` in world units ([`DEFAULT_RADIUS`] without the
//!   key): the sprite call takes it as the half size, as it does a projectile's `Radius`. The sprite comes from the
//!   mounted sprite table; a table without it draws nothing and logs once.
//! - **Animation.** Each spark's flipbook runs on its own clock from its birth, game time times the built object's
//!   `weldingAnimSpeed` ([`DEFAULT_ANIM_SPEED`] without the key); 0 holds the first frame.
//!
//! STA64's own choices, marked INTERIM where the original differs or is not established:
//! - A mod's `constructionChunks` asks for STA64's chunk reveal instead; then each time a chunk is revealed every edge
//!   of the new frontier (the boundary between the revealed geometry and the next chunk) gets one spark.
//! - A spark ends with its build and is not drawn while its build is hidden.

use std::collections::{BTreeSet, HashMap};

use bevy::prelude::*;
use sta_odf::Odf;

use super::stock_shots::{PoseSprite, ShotSprites};
use crate::clock::AnimClock;
use crate::render::build_visuals::BuildVisual;
use crate::render::construction::ConstructionEdges;
use crate::render::unbuild::Unbuild;
use crate::render::profile::{Effect, ProfileEffects, RenderProfile};
use crate::sim_link::{ContentRes, SimEntity, SimLink};

/// The sprite-table name a build spark draws when the object's ODF has no `weldingSpriteName` (read from the
/// executable, static: the class default). A mod's sprite table may define it.
pub const DEFAULT_SPRITE: &str = "xspark";
/// A spark's size when the ODF has no `weldingRadius` (read from the executable, static: the class default).
pub const DEFAULT_RADIUS: f32 = 1.0;
/// The share of its edge a spark runs per second when the ODF has no `weldingSpeed` (read from the executable,
/// static: the class default).
pub const DEFAULT_SPEED: f32 = 1.0;
/// How fast a spark's flipbook runs against game time when the ODF has no `weldingAnimSpeed` (read from the
/// executable, static: the class default).
pub const DEFAULT_ANIM_SPEED: f32 = 4.0;

/// What the sparks of one built object look like.
#[derive(Debug, Clone, PartialEq)]
pub struct WeldSpec {
    /// The sprite's name, lower case.
    pub sprite: String,
    /// Half size, world units.
    pub half: f32,
    /// Share of the edge per second.
    pub speed: f32,
    /// Flipbook seconds per second of game time.
    pub anim_speed: f32,
}

/// The build sparks' keys of an object's ODF, with the class defaults for the ones it leaves out.
pub fn weld_spec(odf: &Odf) -> WeldSpec {
    let sprite = odf.str("weldingSpriteName").map(str::trim).filter(|s| !s.is_empty()).unwrap_or(DEFAULT_SPRITE);
    WeldSpec {
        sprite: sprite.to_ascii_lowercase(),
        half: odf.f32("weldingRadius").unwrap_or(DEFAULT_RADIUS),
        speed: odf.f32("weldingSpeed").unwrap_or(DEFAULT_SPEED),
        anim_speed: odf.f32("weldingAnimSpeed").unwrap_or(DEFAULT_ANIM_SPEED),
    }
}

/// How far along its edge a spark born at `born` is at `now` (seconds of game time), or `None` once it has run past
/// the end. A speed at or below zero never moves the spark; it then ends with its build.
pub fn progress(born: f64, now: f64, speed: f32) -> Option<f32> {
    let p = ((now - born).max(0.0) as f32) * speed;
    (p <= 1.0).then_some(p.max(0.0))
}

/// Where a spark is on its edge: A + (B - A) p.
pub fn along(a: Vec3, b: Vec3, p: f32) -> Vec3 {
    a + (b - a) * p
}

/// One spark. `a` and `b` are its edge's ends in the frame of its build's root entity.
#[derive(Component, Debug, Clone)]
pub struct WeldSpark {
    pub root: Entity,
    pub a: Vec3,
    pub b: Vec3,
    /// Game time it began, seconds.
    pub born: f64,
    pub speed: f32,
    pub anim_speed: f32,
}

/// The number of chunks (or faces) each build had revealed when its sparks were last made.
#[derive(Resource, Default)]
pub struct WeldStages(HashMap<Entity, usize>);

/// Whether the Stock build sparks are the ones drawn. Without the profile resources (windowless tests of other
/// effects) they are not.
pub(crate) fn stock_build_sparks(profile: Option<&RenderProfile>, effects: Option<&ProfileEffects>) -> bool {
    match (profile, effects) {
        (Some(p), Some(e)) => e.implementation(*p, Effect::BuildSparks) == RenderProfile::Stock,
        _ => false,
    }
}

/// Make the sparks of each build whose revealed geometry changed, move every spark along its edge, end the finished
/// ones and those of a build that is gone or hidden.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn update_weld_sparks(
    mut cmds: Commands,
    clock: Res<AnimClock>,
    link: Res<SimLink>,
    content: Res<ContentRes>,
    profile: Option<Res<RenderProfile>>,
    effects: Option<Res<ProfileEffects>>,
    sprites: Option<Res<ShotSprites>>,
    edges: Res<ConstructionEdges>,
    roots: Query<(&GlobalTransform, Option<&InheritedVisibility>, Option<&SimEntity>, Option<&BuildVisual>, Option<&Unbuild>)>,
    mut sparks: Query<(Entity, &WeldSpark, &mut PoseSprite)>,
    mut stages: ResMut<WeldStages>,
    mut logged: Local<BTreeSet<String>>,
) {
    let stock = stock_build_sparks(profile.as_deref(), effects.as_deref());
    let now = clock.now();
    let shown = |root: Entity| roots.get(root).ok().filter(|(_, v, ..)| v.is_none_or(|v| v.get()));
    for (e, spark, mut pose) in &mut sparks {
        let live = stock && edges.segments.contains_key(&spark.root);
        let place = shown(spark.root).filter(|_| live).zip(progress(spark.born, now, spark.speed));
        let Some(((root, ..), p)) = place else {
            cmds.entity(e).try_despawn();
            continue;
        };
        pose.at = root.transform_point(along(spark.a, spark.b, p));
        pose.anim = Some(((now - spark.born).max(0.0) as f32) * spark.anim_speed);
    }
    stages.0.retain(|root, _| edges.segments.contains_key(root));
    if !stock {
        stages.0.clear();
        return;
    }
    for (&root, (revealed, segments)) in &edges.segments {
        let before = stages.0.insert(root, *revealed);
        // Sparks come with newly revealed geometry: none before the first face or chunk, none while the count stands.
        if *revealed == 0 || before == Some(*revealed) {
            continue;
        }
        let Some((frame, _, sim, build, unbuild)) = shown(root) else { continue };
        let def = match (sim, build) {
            (Some(sim), _) => link.curr().unit(sim.0).map(|u| u.def),
            (None, Some(build)) => Some(build.def()),
            (None, None) => unbuild.map(Unbuild::def),
        };
        let Some(def) = def.and_then(|d| content.0.unit(d)) else { continue };
        let spec = weld_spec(&def.raw);
        if sprites.as_deref().is_some_and(|s| s.get(&spec.sprite).is_none()) {
            if logged.insert(spec.sprite.clone()) {
                warn!("stock build sparks: the sprite {} is not in the mounted sprite table; nothing is drawn", spec.sprite);
            }
            continue;
        }
        let to_local = frame.affine().inverse();
        for &(a, b) in segments {
            let (a, b) = (to_local.transform_point3(a), to_local.transform_point3(b));
            cmds.spawn((
                WeldSpark { root, a, b, born: now, speed: spec.speed, anim_speed: spec.anim_speed },
                PoseSprite { sprite: spec.sprite.clone(), at: frame.transform_point(a), half: spec.half, colour: Vec3::ONE, anim: Some(0.0) },
            ));
        }
    }
}

pub struct StockWeldSparksPlugin;

impl Plugin for StockWeldSparksPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ProfileEffects>();
        app.world_mut().resource_mut::<ProfileEffects>().register_stock(Effect::BuildSparks);
        app.init_resource::<WeldStages>();
        // After the reveal has published this frame's frontier, as the Remaster yard sparks do.
        app.add_systems(
            PostUpdate,
            update_weld_sparks
                .after(crate::render::construction::sync_reveal)
                .run_if(resource_exists::<SimLink>)
                .run_if(resource_exists::<ContentRes>)
                .run_if(resource_exists::<ConstructionEdges>)
                .run_if(resource_exists::<AnimClock>),
        );
    }
}

#[cfg(test)]
#[path = "stock_weld_sparks_tests.rs"]
mod tests;
