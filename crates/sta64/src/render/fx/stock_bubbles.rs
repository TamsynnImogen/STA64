//! The Stock look's special-weapon bubbles on Armada I targets (#1476): a model fitted to the unit's shield
//! ellipsoid while a special holds it, drawn like the shields-down bands (`stock_shields_down.rs`, whose band
//! geometry, spin, flipbook and material this reuses). The Remaster look draws none of this; the gate is
//! [`Effect::SpecialWeapons`](crate::render::profile::Effect::SpecialWeapons), registered by `a1.rs`.
//!
//! The rules and their grades (read from data: a model or key; read from the executable, static: what the code does;
//! measured: on the original in a bench session):
//!
//! - **Which bubble.** The reflector's ([`REFLECTOR_MODEL`]) on a unit while its reflector is on, untimed; the
//!   gemini's ([`GEMINI_MODEL`]) for [`GEMINI_SECONDS`] on a new gemini clone and on the unit it copies, from the tick
//!   the clone appears (read from the executable, static; measured). No data key names these models: they are the
//!   names the original looks up, and a mod's mounted files may replace them. A Shield Disruptor's disable shows the
//!   shields-down bands for its whole length (`stock_shields_down.rs`, started from the view's status row; measured).
//! - **Which unit is copied.** The clone's own status row says nothing of it: it is the target of the gemini shot the
//!   previous view had in flight nearest the clone (the sim places the clone where its target is; the clone appears
//!   in the tick the shot ends).
//! - **Frame, spin, flipbook**: as the shields-down bands: the unit's transform, then the shield ellipsoid's axes over
//!   the model's database radius; the model's channels and flipbooks on the game clock.
//! - **Colour and blend**: white (the original's default bubble colour, measured), added exactly (measured), unlit,
//!   two-sided, the shields-down bands' gain.
//! - **Visibility**: drawn only while the unit is visible and not cloaked (read from the executable, static).

use bevy::prelude::*;
use sta_content::A1SpecialKind;
use sta_sim::EntityId;
use sta_sim::specials::{StatusKind, StatusView};
use std::collections::{BTreeMap, BTreeSet};

use super::stock_shield_hits::flipbook_rect;
use super::stock_shields_down::{ShieldsDownAssets, band_geometry, band_transform, build_assets, hidden_by_cloak};
use super::stock_shots::{StockShotMaterial, StockShots};
use crate::app::GameSet;
use crate::clock::AnimClock;
use crate::render::sprites::SpriteTables;
use crate::sim_link::{ContentRes, SimLink};

/// The reflector's bubble model (a lookup name of the original's bubble table; read from the executable, static).
pub const REFLECTOR_MODEL: &str = "wcorbrfr";
/// The gemini bubble model, likewise.
pub const GEMINI_MODEL: &str = "wmanhiem";
/// How long the gemini bubble shows, in seconds (read from the executable, static; measured).
pub const GEMINI_SECONDS: f64 = 2.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BubbleKind {
    Reflector,
    Gemini,
}

impl BubbleKind {
    pub fn model(self) -> &'static str {
        match self {
            BubbleKind::Reflector => REFLECTOR_MODEL,
            BubbleKind::Gemini => GEMINI_MODEL,
        }
    }
}

/// One bubble on one unit. Tests key on the unit and the kind.
#[derive(Component, Debug, Clone)]
pub struct SpecialBubble {
    pub unit: EntityId,
    pub kind: BubbleKind,
    /// The anim time (seconds) it ends at; `None` while the special lasts.
    pub until: Option<f64>,
    /// Its unit is visible and not cloaked: only then it is drawn.
    pub shown: bool,
}

#[derive(Component)]
pub struct BubblePart(pub BubbleKind, pub usize);

#[derive(Component)]
pub struct BubbleAttached;

/// Each kind's band assets, once its model has been tried (`None`: not in the mounted files).
#[derive(Resource, Default)]
pub struct BubbleAssets(pub BTreeMap<BubbleKind, Option<ShieldsDownAssets>>);

/// The units with a status of `kind` in `statuses`.
pub fn units_with(statuses: &[StatusView], kind: StatusKind) -> BTreeSet<EntityId> {
    statuses.iter().filter(|s| s.kind == kind).map(|s| s.unit).collect()
}

/// The clones new in this view: a clone status the previous view did not have.
pub fn new_clones(prev: &[StatusView], curr: &[StatusView]) -> Vec<EntityId> {
    let before = units_with(prev, StatusKind::Clone);
    units_with(curr, StatusKind::Clone).into_iter().filter(|u| !before.contains(u)).collect()
}

/// Start and end the bubbles from the view; with the Stock look off, none.
pub(super) fn track(
    mut cmds: Commands,
    link: Res<SimLink>,
    content: Res<ContentRes>,
    clock: Res<AnimClock>,
    ctx: StockShots,
    live: Query<(Entity, &SpecialBubble)>,
) {
    let stock = ctx.special_weapons_stock();
    let (curr, prev) = (link.curr(), link.prev());
    let now = clock.now();
    let reflecting = units_with(&curr.a1_specials.statuses, StatusKind::Reflector);
    let mut have: BTreeSet<(EntityId, BubbleKind)> = BTreeSet::new();
    for (e, b) in &live {
        let keep = stock
            && curr.unit(b.unit).is_some()
            && match b.kind {
                BubbleKind::Reflector => reflecting.contains(&b.unit),
                BubbleKind::Gemini => b.until.is_some_and(|t| now < t),
            };
        if keep {
            have.insert((b.unit, b.kind));
        } else {
            cmds.entity(e).try_despawn();
        }
    }
    if !stock {
        return;
    }
    let mut start = |unit: EntityId, kind: BubbleKind, until: Option<f64>| {
        if have.insert((unit, kind)) {
            cmds.spawn((SpecialBubble { unit, kind, until, shown: false }, Transform::IDENTITY, Visibility::Hidden));
        }
    };
    for unit in reflecting {
        start(unit, BubbleKind::Reflector, None);
    }
    // A view of a later tick only: the first view has no previous one to tell new clones by.
    if prev.tick >= curr.tick {
        return;
    }
    for clone in new_clones(&prev.a1_specials.statuses, &curr.a1_specials.statuses) {
        let Some(at) = curr.unit(clone).map(|u| u.pos.to_f32()) else { continue };
        let until = Some(now + GEMINI_SECONDS);
        start(clone, BubbleKind::Gemini, until);
        let copied = prev
            .a1_specials
            .effects
            .iter()
            .filter(|e| content.0.weapon(e.weapon).and_then(|w| w.a1_special).is_some_and(|s| s.kind == A1SpecialKind::Gemini))
            .filter_map(|e| e.target)
            .filter(|t| *t != clone)
            .filter_map(|t| curr.unit(t).map(|u| (t, u.pos.to_f32())))
            .min_by(|a, b| xz_distance(a.1, at).total_cmp(&xz_distance(b.1, at)))
            .map(|(t, _)| t);
        if let Some(unit) = copied {
            start(unit, BubbleKind::Gemini, until);
        }
    }
}

fn xz_distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    (a[0] - b[0]).hypot(a[2] - b[2])
}

/// Place each bubble on its unit's shield ellipsoid; show it only while the unit is visible and not cloaked.
#[allow(clippy::too_many_arguments)]
pub(super) fn place(
    mut cmds: Commands,
    offsets: Option<Res<crate::render::mining::VisualOffsets>>,
    clock: Res<AnimClock>,
    link: Res<SimLink>,
    ctx: StockShots,
    assets: Res<BubbleAssets>,
    visibility: Query<&InheritedVisibility>,
    mut q: Query<(Entity, &mut SpecialBubble, &mut Transform, &mut Visibility)>,
) {
    let alpha = clock.alpha();
    for (e, mut b, mut tf, mut vis) in &mut q {
        let Some(body) = ctx.body(&link, b.unit, alpha, &offsets, None) else {
            cmds.entity(e).try_despawn();
            continue;
        };
        let cloaked = link.curr().unit(b.unit).is_some_and(|u| u.flags.contains(sta_sim::view::UnitFlags::CLOAKED));
        b.shown = ctx.object_visible(b.unit, &visibility) && !hidden_by_cloak(cloaked);
        let want = if b.shown { Visibility::Inherited } else { Visibility::Hidden };
        if *vis != want {
            *vis = want;
        }
        let Some(Some(a)) = assets.0.get(&b.kind) else { continue };
        let (centre, rot, axes) = body.shield_frame();
        *tf = Transform { translation: centre, rotation: rot, scale: axes / a.r_db.max(1e-3) };
    }
}

/// Give each bubble its model's bands once they are loaded.
pub(super) fn attach_visuals(mut cmds: Commands, assets: Res<BubbleAssets>, q: Query<(Entity, &SpecialBubble), Without<BubbleAttached>>) {
    for (e, b) in &q {
        let Some(Some(a)) = assets.0.get(&b.kind) else { continue };
        for (i, band) in a.bands.iter().enumerate() {
            cmds.spawn((BubblePart(b.kind, i), Mesh3d(band.mesh.clone()), MeshMaterial3d(band.material.clone()), Transform::IDENTITY, bevy::camera::visibility::NoFrustumCulling, ChildOf(e)));
        }
        cmds.entity(e).insert(BubbleAttached);
    }
}

/// Spin every band on the game clock and set the flipbook cell of each band's material.
pub(super) fn animate(
    clock: Res<AnimClock>,
    tables: Option<Res<SpriteTables>>,
    assets: Res<BubbleAssets>,
    mut parts: Query<(&BubblePart, &mut Transform)>,
    mut mats: ResMut<Assets<StockShotMaterial>>,
) {
    let t = clock.now() as f32;
    for (p, mut tf) in &mut parts {
        if let Some(b) = assets.0.get(&p.0).and_then(|a| a.as_ref()).and_then(|a| a.bands.get(p.1)) {
            *tf = band_transform(&b.parent, &b.local, b.keys.as_ref(), t);
        }
    }
    let Some(tables) = tables else { return };
    for b in assets.0.values().flatten().flat_map(|a| &a.bands) {
        let rect = flipbook_rect(&tables.0, b.flipbook.as_ref().map(|(a, o)| (a.as_str(), *o)), t);
        if mats.get(&b.material).is_some_and(|m| m.params.rect != rect)
            && let Some(mut m) = mats.get_mut(&b.material)
        {
            m.params.rect = rect;
        }
    }
}

/// The mounted game or mod changed: the bubbles of the old files go and the loads may be tried again.
pub(super) fn reset_on_remount(mut assets: ResMut<BubbleAssets>) {
    assets.0.clear();
}

/// Load each wanted kind's model and textures from the mounted files, once per mount.
pub(super) fn load_assets(
    vfs: Res<crate::viewer::Mounted>,
    mut loader: crate::render::textures::LoaderParams,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StockShotMaterial>>,
    mut assets: ResMut<BubbleAssets>,
    q: Query<&SpecialBubble>,
) {
    let wanted: BTreeSet<BubbleKind> = q.iter().map(|b| b.kind).filter(|k| !assets.0.contains_key(k)).collect();
    for kind in wanted {
        let model = kind.model();
        let loaded = super::mining_beam::load_named_model(&vfs.0, model, "special bubble model").and_then(|(_, m)| band_geometry(&m)).and_then(|geo| {
            let mut tex = |name: &str| loader.loader().colour(name, false);
            build_assets(geo, &mut tex, &mut meshes, &mut mats)
        });
        if loaded.is_none() {
            warn!("stock special bubble: the model {model} or a texture of it is not in the mounted files; nothing is drawn");
        }
        assets.0.insert(kind, loaded);
    }
}

pub struct StockBubblesPlugin;

impl Plugin for StockBubblesPlugin {
    fn build(&self, app: &mut App) {
        crate::render::safe_mode::register_mesh_guard(app);
        app.init_resource::<BubbleAssets>();
        app.add_systems(Update, reset_on_remount.run_if(resource_exists_and_changed::<crate::viewer::Mounted>).before(load_assets).in_set(GameSet::Interpolate));
        app.add_systems(
            Update,
            (
                (track, place).chain(),
                (
                    load_assets
                        .run_if(any_with_component::<SpecialBubble>)
                        .run_if(resource_exists::<crate::viewer::Mounted>)
                        .run_if(resource_exists::<crate::render::textures::TextureCache>)
                        .run_if(resource_exists::<Assets<Mesh>>)
                        .run_if(resource_exists::<Assets<Image>>)
                        .run_if(resource_exists::<Assets<StockShotMaterial>>),
                    attach_visuals,
                    animate.run_if(resource_exists::<Assets<StockShotMaterial>>),
                )
                    .chain(),
            )
                .chain()
                .in_set(GameSet::Interpolate)
                .distributive_run_if(resource_exists::<SimLink>)
                .distributive_run_if(resource_exists::<ContentRes>),
        );
    }
}

#[cfg(test)]
#[path = "stock_bubbles_tests.rs"]
mod tests;
