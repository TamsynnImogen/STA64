//! The Stock look's special-weapon bubbles (#1476, #1956): a model fitted to the unit's shield ellipsoid while a
//! special holds it, drawn like the shields-down bands (`stock_shields_down.rs`, whose band geometry, spin, flipbook
//! and material this reuses). The Remaster look draws none of this; the gate is
//! [`Effect::SpecialWeapons`](crate::render::profile::Effect::SpecialWeapons), registered by `a1.rs`.
//!
//! The rules and their grades (read from data: a model or key; read from the executable, static: what the code does;
//! read from the hooks, static: what a Fleet Operations hook build does; measured: on the original in a bench
//! session):
//!
//! - **Which bubble.** Each is one of the engine's shield-effect types (`stock_shield_hits::shield_types`), started
//!   by a special with the whole-shield frame, untinted and without a pole (read from the executables, static):
//!   - the reflector's on a unit while its reflector is on, untimed (Roots: only with a nonzero reflection ratio,
//!     which the sim's status row already applies);
//!   - the gemini's for [`GEMINI_SECONDS`] on a new gemini clone and on the unit it copies, from the tick the clone
//!     appears (measured in Armada I);
//!   - Armada II family: a shield remodulation's on its target while that remodulation's invulnerability lasts. One
//!     started while another remodulation already runs on the unit draws none, and the bubble ends with the
//!     remodulation that started it, even if a later one still runs;
//!   - Armada II family: a clairvoyant link's on its target while the link runs.
//!
//!   Armada I's remodulation and link bubbles are not compared yet and are not drawn. A Shield Disruptor's disable
//!   shows the shields-down bands for its whole length (`stock_shields_down.rs`, started from the view's status row;
//!   measured).
//! - **Which model.** The type's stock model; under every Fleet Operations hook (FO 3.x, FO 4, Roots) the unit's own
//!   `ShieldSpecial1` (reflector), `ShieldSpecial2` (remodulation), `ShieldSpecial3` (gemini) or `ShieldSpecial4`
//!   (clairvoyant link) when it has the key, letter case aside ([`bubble_model`]; read from the hooks, static). No
//!   other data key names these models: they are the names the original looks up, and a mod's mounted files may
//!   replace them.
//! - **Which unit is copied.** The clone's own status row says nothing of it: it is the target of the gemini shot the
//!   previous view had in flight nearest the clone (the sim places the clone where its target is; the clone appears
//!   in the tick the shot ends).
//! - **Frame, spin, flipbook**: as the shields-down bands: the unit's transform, then the shield ellipsoid's axes over
//!   the model's database radius; the model's channels and flipbooks on the game clock.
//! - **Colour and blend**: white (the original's default bubble colour, measured), added exactly (measured), unlit,
//!   two-sided, the shields-down bands' gain.
//! - **Visibility**: drawn only while the unit is visible and not cloaked (read from the executable, static).
//! - **Capture**: under the Fleet Operations hooks a craft (not a starbase) that the hooks' own boarding party (the
//!   uni-ordnance boarding effect) takes by fighting runs a 5 s remodulation-type invulnerability, so it draws this
//!   bubble from the same view row; transporter, commando-team and holding-beam captures give none (read from the
//!   executable and the hooks, static).

use bevy::prelude::*;
use sta_content::{A1SpecialKind, Profile, UnitDef};
use sta_sim::{EntityId, Tick};
use sta_sim::specials::{StatusKind, StatusView};
use std::collections::{BTreeMap, BTreeSet};

use super::stock_shield_hits::flipbook_rect;
use super::stock_shields_down::{ShieldsDownAssets, band_geometry, band_transform, build_assets, hidden_by_cloak};
use super::stock_shots::{StockShotMaterial, StockShots};
use crate::app::GameSet;
use crate::clock::AnimClock;
use crate::render::sprites::SpriteTables;
use crate::sim_link::{ContentRes, SimLink};

/// How long the gemini bubble shows, in seconds (read from the executable, static; measured).
pub const GEMINI_SECONDS: f64 = 2.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BubbleKind {
    Reflector,
    Gemini,
    Remodulation,
    ClairvoyantLink,
}

impl BubbleKind {
    /// The engine's shield-effect type the kind raises, its index in `stock_shield_hits::shield_types` (read from the
    /// executables, static).
    pub fn shield_type(self) -> usize {
        match self {
            BubbleKind::Reflector => 4,
            BubbleKind::Remodulation => 5,
            BubbleKind::Gemini => 6,
            BubbleKind::ClairvoyantLink => 7,
        }
    }
}

/// The model a `kind` bubble draws on a unit of `def` (lower case): the type's stock model, under a Fleet Operations
/// hook the unit's own key for the type when it has one (`ShieldSpecial1` to `4`). `None` where the game draws no such
/// bubble: Armada I's remodulation and clairvoyant link are not compared yet.
pub fn bubble_model(profile: Profile, def: Option<&UnitDef>, kind: BubbleKind) -> Option<String> {
    if profile == Profile::Sta1Classic && matches!(kind, BubbleKind::Remodulation | BubbleKind::ClairvoyantLink) {
        return None;
    }
    super::stock_shield_hits::special_type_model(profile, def, kind.shield_type())
}

/// One bubble on one unit. Tests key on the unit and the kind.
#[derive(Component, Debug, Clone)]
pub struct SpecialBubble {
    pub unit: EntityId,
    pub kind: BubbleKind,
    /// The model it draws ([`bubble_model`]), chosen when it starts.
    pub model: String,
    /// The anim time (seconds) it ends at; `None` while the special lasts.
    pub until: Option<f64>,
    /// The game clock tick (`WorldView::clock`) it ends at, whatever the special's row says later: a remodulation's
    /// bubble ends with the effect that started it. On the clock, not the view's tick, so a script's pause, which
    /// holds the clock and moves the rows' ends later, holds the bubble too.
    pub until_clock: Option<Tick>,
    /// Its unit is visible and not cloaked: only then it is drawn.
    pub shown: bool,
}

#[derive(Component)]
pub struct BubblePart(pub String, pub usize);

#[derive(Component)]
pub struct BubbleAttached;

/// Each model's band assets, once it has been tried (`None`: not in the mounted files).
#[derive(Resource, Default)]
pub struct BubbleAssets(pub BTreeMap<String, Option<ShieldsDownAssets>>);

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
    let statuses = &curr.a1_specials.statuses;
    let reflecting = units_with(statuses, StatusKind::Reflector);
    let linked = units_with(statuses, StatusKind::ClairvoyantLink);
    let remodulated: BTreeMap<EntityId, Option<Tick>> =
        statuses.iter().filter(|s| s.kind == StatusKind::Remodulated).map(|s| (s.unit, s.until)).collect();
    let mut have: BTreeSet<(EntityId, BubbleKind)> = BTreeSet::new();
    for (e, b) in &live {
        let keep = stock
            && curr.unit(b.unit).is_some()
            && match b.kind {
                BubbleKind::Reflector => reflecting.contains(&b.unit),
                BubbleKind::Gemini => b.until.is_some_and(|t| now < t),
                BubbleKind::Remodulation => remodulated.contains_key(&b.unit) && b.until_clock.is_none_or(|t| curr.clock < t),
                BubbleKind::ClairvoyantLink => linked.contains(&b.unit),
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
    let profile = content.0.profile();
    let mut start = |unit: EntityId, kind: BubbleKind, until: Option<f64>, until_clock: Option<Tick>| {
        let def = curr.unit(unit).and_then(|u| content.0.unit(u.def));
        let Some(model) = bubble_model(profile, def, kind) else { return };
        if have.insert((unit, kind)) {
            cmds.spawn((SpecialBubble { unit, kind, model, until, until_clock, shown: false }, Transform::IDENTITY, Visibility::Hidden));
        }
    };
    for unit in reflecting {
        start(unit, BubbleKind::Reflector, None, None);
    }
    for unit in linked {
        start(unit, BubbleKind::ClairvoyantLink, None, None);
    }
    // A remodulation's bubble starts only with a row the previous view did not have: a later remodulation that keeps
    // the row after the first one ended starts none. The first view has no previous one: every row is new there.
    let first_view = prev.tick >= curr.tick;
    let before = units_with(&prev.a1_specials.statuses, StatusKind::Remodulated);
    // The rows' ends are on the view's tick: back on the clock, less the ticks scripts have paused the world so far.
    let paused_for = curr.tick.saturating_sub(curr.clock);
    for (unit, until) in remodulated {
        if first_view || !before.contains(&unit) {
            start(unit, BubbleKind::Remodulation, None, until.map(|t| t.saturating_sub(paused_for)));
        }
    }
    // A view of a later tick only: the first view has no previous one to tell new clones by.
    if first_view {
        return;
    }
    for clone in new_clones(&prev.a1_specials.statuses, &curr.a1_specials.statuses) {
        let Some(at) = curr.unit(clone).map(|u| u.pos.to_f32()) else { continue };
        let until = Some(now + GEMINI_SECONDS);
        start(clone, BubbleKind::Gemini, until, None);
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
            start(unit, BubbleKind::Gemini, until, None);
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
        let Some(Some(a)) = assets.0.get(&b.model) else { continue };
        let (centre, rot, axes) = body.shield_frame();
        *tf = Transform { translation: centre, rotation: rot, scale: axes / a.r_db.max(1e-3) * ctx.shield_shell_scale(&link, b.unit) };
    }
}

/// Give each bubble its model's bands once they are loaded.
pub(super) fn attach_visuals(mut cmds: Commands, assets: Res<BubbleAssets>, q: Query<(Entity, &SpecialBubble), Without<BubbleAttached>>) {
    for (e, b) in &q {
        let Some(Some(a)) = assets.0.get(&b.model) else { continue };
        for (i, band) in a.bands.iter().enumerate() {
            cmds.spawn((BubblePart(b.model.clone(), i), Mesh3d(band.mesh.clone()), MeshMaterial3d(band.material.clone()), Transform::IDENTITY, bevy::camera::visibility::NoFrustumCulling, ChildOf(e)));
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
    vfs: Res<crate::shared::mounted::Mounted>,
    content: Res<ContentRes>,
    mut loader: crate::render::textures::LoaderParams,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StockShotMaterial>>,
    mut assets: ResMut<BubbleAssets>,
    q: Query<&SpecialBubble>,
) {
    let wanted: BTreeSet<&str> = q.iter().map(|b| b.model.as_str()).filter(|m| !assets.0.contains_key(*m)).collect();
    for model in wanted {
        let loaded = super::mining_beam::load_named_model(&vfs.0, model, "special bubble model").and_then(|(_, m)| band_geometry(&m)).and_then(|geo| {
            let mut tex = |name: &str| loader.loader().colour(name, false);
            build_assets(content.0.profile(), geo, &mut tex, &mut meshes, &mut mats)
        });
        if loaded.is_none() {
            warn!("stock special bubble: the model {model} or a texture of it is not in the mounted files; nothing is drawn");
        }
        assets.0.insert(model.to_owned(), loaded);
    }
}

pub struct StockBubblesPlugin;

impl Plugin for StockBubblesPlugin {
    fn build(&self, app: &mut App) {
        crate::render::safe_mode::register_mesh_guard(app);
        app.init_resource::<BubbleAssets>();
        app.add_systems(Update, reset_on_remount.run_if(resource_exists_and_changed::<crate::shared::mounted::Mounted>).before(load_assets).in_set(GameSet::Interpolate));
        app.add_systems(
            Update,
            (
                (track, place).chain(),
                (
                    load_assets
                        .run_if(any_with_component::<SpecialBubble>)
                        .run_if(resource_exists::<crate::shared::mounted::Mounted>)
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
