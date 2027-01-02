//! The Stock look's shields-down effect (#1041): while a craft's shield pool is held at zero, a set of
//! spinning bands lies on its shield ellipsoid. The Remaster look draws nothing of this (its `ShieldsDown`
//! shell is `impacts.rs`'; the gate is [`Effect::ShieldHits`], registered by `stock_shield_hits.rs`).
//!
//! The rules and their grades (read from data: a model or key; read from the executable, static: what the
//! code does; measured: on the original in a bench session):
//!
//! - **The model** is the shields-down model ([`default_model`]: [`MODEL`], under a Fleet Operations hook its renamed
//!   [`FLEET_OPS_MODEL`]; the name STA64 looks up, no data key names it; read from the executable and hooks, static), found through the mounted files (a mod's replacement included). Each of its mesh
//!   nodes is drawn as one band, additive and two-sided, with the node's own channel and flipbook where the model has them.
//!   Under a Fleet Operations hook (FO 3.x, FO 4, Roots) a craft's `ShieldDown` names its own model, loaded once per
//!   mount; without the key, or when that model does not load, the default (read from the hooks, static).
//! - **Frame**: the target's transform, then the shield ellipsoid's axes divided by the model's database radius
//!   (`stock_shield_hits::database_radius`), so a model whose vertices lie at its database radius lies on the ellipsoid (read from data, measured). The
//!   ellipsoid is `impacts::shield_axes` (INTERIM, until SIM-32). It shares the caps' draw: a craft drawn at a scale
//!   of its own (the strategic view's growth of a small craft, a wormhole transit's stretch, a colony ship's landing
//!   shrink) has it drawn at that scale, axis by axis of the craft, and under Roots every craft's is
//!   also times its `shieldScale`, drawn size or not (read from the hook and executable, static;
//!   `stock_shield_hits::shield_draw_scale`).
//! - **When**: the bands appear in the tick a shield pool reaches zero (the sim's `ShieldsDown` event, measured) and
//!   are removed in the tick the pool is above zero again, which the sim's zero-shield hold (feature
//!   `shield_zero_hold`, #1101) puts `shieldDelay` after the last damage taken at zero (measured). The
//!   client reads only the view: the pool at zero for the whole hold. Nothing is drawn for a craft whose
//!   definition's features lack `shield_zero_hold`: without the hold the pool is above zero on the next tick and the
//!   effect would flicker for one frame (the narrowest reading; INTERIM, the original's rule for such profiles is
//!   not established).
//! - **Authored directional shields** (read from A2FOExtensions' source and its installed library, static): the effect
//!   belongs to the craft's whole charge. It starts only when every sector is empty, and ends as soon as one has
//!   charge again. A shot that strikes a sector and leaves it empty starts nothing, whether the sector was empty before
//!   or not, and ends an effect that runs: the extension stops the engine's effect after every such hit
//!   ([`super::shield_sectors::struck`]). So it is left for blasts and shots whose shooter is gone, a loaded craft and
//!   one crewed again.
//! - **Start** (Armada II's rule, read from the executable, static; the Fleet Operations hooks leave it alone, read
//!   from the hooks, static): the sim's `ShieldsDown` event; any hit that does damage to a craft whose shields are at
//!   zero while no effect runs, a weapon that ignores shields included; and three states with all pools at zero: a
//!   craft in the game's first view (a loaded save, a map's stored craft), a craft created with empty shields, a craft
//!   that stops being derelict. Never for a cloaked or derelict craft ([`may_start`]). A pool a nebula, a cloak or a
//!   transporter holds at zero starts nothing by itself, except in the first view, so the effect is not derived from
//!   the pools alone. Shields a special weapon has switched off are not empty: the view shows them at zero, the
//!   original keeps their charge, and only the event starts an effect then ([`switched_off`]).
//! - **End**: when no pool is at zero, or when the craft becomes derelict (read from the executable, static).
//! - **One effect per craft** (a craft under the hold has one pool in the original; a second simultaneous effect
//!   would add brightness nobody measured). For a mod with directional pools this is INTERIM: what the original draws
//!   per pool is not established.
//! - **A Shield Disruptor's disable** (Armada I, `Effect::SpecialWeapons`): the same bands for the whole disable, from
//!   the view's status row, whatever the features (measured: the original shows this model, untimed, until the shields
//!   return). The effect then ends when the row is gone and no pool is at zero.
//! - **Spin**: the model's channels, step-keyed and evenly spaced over their period (read from data); the sense as
//!   the original draws it (measured); run on the game clock (INTERIM: the clock the original spins on is not stated).
//!   A band may have a size channel as well, as the Fleet Operations model's do (read from data): it multiplies the
//!   pose of the other, STA64's rule for every model ([`node_channels`]; INTERIM: not measured on the bands).
//! - **Flipbook**: the animation the model names for each band with its own time offset (read from data; the
//!   evaluator the shots use; not measured for these bands: INTERIM).
//! - **Colour and blend**: unlit, texel times [`GAIN`] times white (a product of stored numbers except in
//!   Armada I and Native content, [`shield_tint_style`]), added exactly (texture alpha ignored), two-sided, depth test on, depth write off. The engine draws the
//!   bands and the special bubbles with the same routine as the caps (read from the executable, static), so the white
//!   gain is taken from the caps' measured one (INTERIM: not measured on the bands); depth write is INTERIM.
//! - **Visibility**: drawn only while its target is visible, as the shield caps.
//! - **Cloak**: no bands while the craft is cloaked (read from the executable, static; not measured). Cloaked is the view's
//!   `UnitView.flags` bit `UnitFlags::CLOAKED`, which the sim sets when the cloak is complete and clears when it starts
//!   to disengage; the view has no finer state, so a craft engaging or disengaging counts as not cloaked (INTERIM). The
//!   report does not say what happens to bands across a cloak: the narrowest reading is taken (INTERIM): the effect is
//!   hidden, not ended, while the craft is cloaked, and shown again if the craft decloaks with a pool still at zero. It
//!   ends only by the rules above.

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use sta_assets::model::{Model, NodeKind};
use sta_sim::combat::damage::SystemView;
use sta_sim::specials::StatusKind;
use sta_sim::view::UnitFlags;
use sta_sim::{EntityId, Fixed, SimEvent, UnitView};
use std::collections::{BTreeMap, BTreeSet, HashMap};

use super::stock_shield_hits::{GAIN, ShieldDrawing, database_radius, flipbook_rect};
use super::stock_shots::{ShotParams, StockShotMaterial, StockShots, shield_tint_style};
use crate::app::GameSet;
use crate::clock::AnimClock;
use crate::render::model_scene::{NodeAnim, node_channels, to_bevy};
use crate::render::profile::ProfileEffects;
use crate::render::sprites::SpriteTables;
use crate::sim_link::{ContentRes, SimLink, SimMsg};

/// The shields-down model STA64 looks up (no data key names it; read from the executable, static). A mod's mounted
/// files may replace it.
pub const MODEL: &str = "xshlddie";
/// The same model under every Fleet Operations hook, which renames it in the engine's table (read from the hooks,
/// static).
pub const FLEET_OPS_MODEL: &str = "shield_down";

/// The default shields-down model of `profile`: [`FLEET_OPS_MODEL`] under a Fleet Operations hook, else [`MODEL`].
pub fn default_model(profile: sta_content::Profile) -> &'static str {
    ShieldDrawing::of(profile).types()[1]
}
/// The craft key every Fleet Operations hook build reads for its own shields-down model; without it the craft keeps
/// [`default_model`] (read from the hooks, static). Neither Armada I nor stock Armada II reads it.
const FLEET_OPS_DOWN_KEY: &str = "ShieldDown";

/// The shields-down model a craft of `def` names under `profile`: its `ShieldDown` model in a profile with a Fleet
/// Operations hook, `None` (the default, [`default_model`]) otherwise or without the key.
pub fn down_model_name(profile: sta_content::Profile, def: &sta_content::UnitDef) -> Option<String> {
    ShieldDrawing::of(profile).craft_model(def, FLEET_OPS_DOWN_KEY)
}

/// What one band of the model needs.
pub struct BandGeometry {
    /// The node's name (the tests read it).
    pub name: String,
    pub mesh: Mesh,
    /// The texture's name.
    pub texture: Option<String>,
    /// The node's own transform in render space without its channel, and its parent's.
    pub parent: Transform,
    pub local: Transform,
    /// The node's channels (render space), step-keyed: its movement, its size or both.
    pub keys: Option<NodeAnim>,
    /// The flipbook: the animation's id and its time offset.
    pub flipbook: Option<(String, f32)>,
}

pub struct BandsGeometry {
    pub bands: Vec<BandGeometry>,
    pub r_db: f32,
}

/// The bands of `model`: every mesh node, its channels and its flipbook.
pub fn band_geometry(model: &Model) -> Option<BandsGeometry> {
    let r_db = database_radius(model).filter(|r| *r > 0.0)?;
    let channels = node_channels(model);
    let mut bands = Vec::new();
    for n in &model.nodes {
        let NodeKind::Mesh(m) = &n.kind else { continue };
        let (mut pos, mut uv, mut idx): (Vec<[f32; 3]>, Vec<[f32; 2]>, Vec<u32>) = (Vec::new(), Vec::new(), Vec::new());
        let mut remap: HashMap<(u32, u32), u32> = HashMap::new();
        let mut texture = None;
        for g in &m.groups {
            for face in &g.faces {
                let corners: Vec<Option<u32>> = face
                    .iter()
                    .map(|&(p, u)| {
                        let (pp, uu) = (m.positions.get(p as usize)?, m.uvs.get(u as usize)?);
                        Some(*remap.entry((p, u)).or_insert_with(|| {
                            pos.push([pp[0], pp[1], -pp[2]]);
                            uv.push(*uu);
                            (pos.len() - 1) as u32
                        }))
                    })
                    .collect();
                if let [Some(a), Some(b), Some(c)] = corners[..] {
                    idx.extend([a, b, c]);
                }
            }
            if texture.is_none() {
                texture = g.maps.diffuse.clone();
            }
        }
        if idx.is_empty() {
            continue;
        }
        let count = pos.len();
        let mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 0.0, 1.0]; count])
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, vec![[1.0f32; 4]; count])
            .with_inserted_indices(Indices::U32(idx));
        let parent = n.parent.map_or(Transform::IDENTITY, |p| to_bevy(&model.model_transform(p)));
        let keys = channels.get(&n.name.to_ascii_lowercase()).and_then(|c| c.track(to_bevy(&n.transform), 1.0)).map(|(track, _)| track);
        let flipbook = model.flipbooks.iter().find(|(node, _, _)| node.eq_ignore_ascii_case(&n.name)).map(|(_, a, o)| (a.clone(), *o));
        bands.push(BandGeometry { name: n.name.clone(), mesh, texture, parent, local: to_bevy(&n.transform), keys, flipbook });
    }
    (!bands.is_empty()).then_some(BandsGeometry { bands, r_db })
}

/// A band's transform at game time `t` seconds: its parent's, then its own, or the channel's key (step-keyed, the keys
/// evenly spaced over the period, looping).
pub fn band_transform(parent: &Transform, local: &Transform, keys: Option<&NodeAnim>, t: f32) -> Transform {
    let own = keys.map_or(*local, |k| k.loop_at(t));
    Transform::from_matrix(parent.to_matrix() * own.to_matrix())
}

/// The effect's shared band meshes and materials, loaded once per mount (or, in the tests, authored).
#[derive(Resource, Clone)]
pub struct ShieldsDownAssets {
    pub bands: Vec<BandAsset>,
    pub r_db: f32,
}

#[derive(Clone)]
pub struct BandAsset {
    pub mesh: Handle<Mesh>,
    pub material: Handle<StockShotMaterial>,
    pub parent: Transform,
    pub local: Transform,
    pub keys: Option<NodeAnim>,
    pub flipbook: Option<(String, f32)>,
}

/// The craft-named shields-down models of the mounted files ([`down_model_name`]), by model name; a name whose model
/// did not load is absent and its crafts keep the default.
#[derive(Resource, Default)]
pub struct ShieldsDownModels(pub HashMap<String, ShieldsDownAssets>);

/// The assets an effect draws: its craft's own model when loaded, else the default when that loaded; `None` when
/// neither did. A mount may lack the default model and still hold the crafts' own models (Fleet Operations 4).
pub fn assets_for<'a>(default: Option<&'a ShieldsDownAssets>, models: Option<&'a ShieldsDownModels>, model: Option<&str>) -> Option<&'a ShieldsDownAssets> {
    models.and_then(|m| m.0.get(model?)).or(default)
}

/// Whether any shields-down model loaded: the default or a craft's own.
pub fn has_assets(default: Option<Res<ShieldsDownAssets>>, models: Option<Res<ShieldsDownModels>>) -> bool {
    default.is_some() || models.is_some()
}

/// One craft's shields-down effect. Tests key on the unit.
#[derive(Component, Debug, Clone)]
pub struct ShieldsDown {
    pub unit: EntityId,
    /// Its target is visible: only then it is drawn.
    pub shown: bool,
    /// The craft's own model ([`down_model_name`]); `None` draws the default.
    pub model: Option<String>,
}

#[derive(Component)]
pub struct BandPart(pub usize);

#[derive(Component)]
pub struct BandsAttached;

/// Whether the bands are hidden for a craft whose view says cloaked (the rule of the Stock look: none while cloaked).
pub fn hidden_by_cloak(cloaked: bool) -> bool {
    cloaked
}

/// Whether the effect is wanted for a craft under its definition's features: only with the zero-shield hold.
pub fn wanted(hold: bool, pool_now: f32, pool_max: f32) -> bool {
    hold && pool_max > 0.0 && pool_now <= 0.0
}

/// Whether any pool of the craft is at zero (a pool with a size and nothing in it).
fn any_pool_down(pools: &[[Fixed; 2]; 4]) -> bool {
    pools.iter().any(|p| p[1] > Fixed::ZERO && p[0] <= Fixed::ZERO)
}

/// Whether the craft's shields are down as the effect understands it: all of them with authored sectors, else any.
fn down(content: &sta_content::ContentDb, unit: &UnitView) -> bool {
    match content.unit(unit.def).and_then(|def| super::shield_sectors::sectors(content, def)) {
        Some(_) => all_pools_down(&unit.shields),
        None => any_pool_down(&unit.shields),
    }
}

/// Whether the craft has shields and every pool is at zero; a side without a pool does not count. A craft without
/// directional shields shows its one pool four times.
fn all_pools_down(pools: &[[Fixed; 2]; 4]) -> bool {
    any_pool_down(pools) && pools.iter().all(|p| p[0] <= Fixed::ZERO)
}

/// Whether the craft's shield generator is off without being destroyed (a special weapon's disable): the view then
/// shows charged shields at zero as well. INTERIM: it cannot tell them from shields that are empty too, nor see a disable
/// on a generator that is destroyed.
fn switched_off(systems: &[SystemView], id: EntityId) -> bool {
    const GENERATOR: usize = 2;
    systems.iter().any(|s| s.entity == id && !s.on[GENERATOR] && s.health[GENERATOR] > Fixed::ZERO)
}

/// Whether the craft is derelict: its crew is under one. A class without crew has a capacity of zero and is none.
pub(crate) fn derelict(unit: &UnitView) -> bool {
    unit.crew.is_some_and(|[now, max]| now < Fixed::ONE && max > Fixed::ZERO)
}

/// Whether an effect may start on the craft now. A dying craft shows no shield drawing (the explosion plays on the bare
/// hull).
fn may_start(unit: &UnitView) -> bool {
    !unit.flags.contains(UnitFlags::DYING) && !unit.flags.contains(UnitFlags::CLOAKED) && !derelict(unit)
}

/// The crafts of the last view looked at, with whether each was derelict: what tells a new craft and the end of a
/// derelict state.
#[derive(Default)]
pub(super) struct Seen {
    game: Option<u64>,
    tick: u64,
    derelict: BTreeMap<EntityId, bool>,
}

impl Seen {
    /// Look at a new view: the crafts whose state starts the effect without an event, each with its first pool.
    fn starts(&mut self, link: &SimLink, content: &sta_content::ContentDb) -> Vec<(EntityId, u8)> {
        let view = link.curr();
        let first = self.game != Some(link.game());
        if !first && self.tick == view.tick {
            return Vec::new();
        }
        let mut starts = Vec::new();
        let mut now = BTreeMap::new();
        // A building site is a new craft when it is finished.
        for u in view.units.iter().filter(|u| !u.flags.contains(UnitFlags::BUILDING)) {
            let was_derelict = self.derelict.get(&u.id).filter(|_| !first).copied();
            // The sim switches a re-crewed craft's generator on in its next step: until then it counts as derelict.
            let is_derelict = derelict(u) || was_derelict == Some(true) && switched_off(link.systems(), u.id);
            now.insert(u.id, is_derelict);
            // The first tick may already hold a craft's shields down for another reason, so the view before it counts.
            let empty = match link.prev().unit(u.id).filter(|_| first) {
                Some(before) => all_pools_down(&before.shields),
                None => match was_derelict {
                    Some(was) => was && !is_derelict,
                    None => content.unit(u.def).and_then(|d| d.initial_shields).is_some_and(|s| s <= Fixed::ZERO),
                },
            };
            if let Some(pool) = u.shields.iter().position(|p| p[1] > Fixed::ZERO).filter(|_| empty && all_pools_down(&u.shields) && !switched_off(link.systems(), u.id)) {
                starts.push((u.id, pool as u8));
            }
        }
        *self = Seen { game: Some(link.game()), tick: view.tick, derelict: now };
        starts
    }
}

/// Start and end the effects by the rules of the module's head; end one as well when its unit is gone or the Stock look
/// is off.
#[allow(clippy::too_many_arguments)]
pub(super) fn track(
    mut cmds: Commands,
    mut msgs: MessageReader<SimMsg>,
    link: Res<SimLink>,
    content: Res<ContentRes>,
    ctx: StockShots,
    mut seen: Local<Seen>,
    live: Query<(Entity, &ShieldsDown)>,
) {
    let stock = ctx.shield_hits_stock();
    // Units whose shields a Shield Disruptor holds off (Armada I).
    let disabled = if ctx.special_weapons_stock() { super::stock_bubbles::units_with(&link.curr().a1_specials.statuses, StatusKind::ShieldsDisabled) } else { BTreeSet::new() };
    let mut have: BTreeSet<EntityId> = BTreeSet::new();
    for (e, s) in &live {
        match link.curr().unit(s.unit) {
            Some(u) if stock && !u.flags.contains(UnitFlags::DYING) && (down(&content.0, u) && !derelict(u) || disabled.contains(&s.unit)) => {
                have.insert(s.unit);
            }
            _ => cmds.entity(e).try_despawn(),
        }
    }
    // The crafts to start an effect on, each with the pool that must be at zero.
    let mut starts: Vec<(EntityId, u8)> = seen.starts(&link, &content.0);
    let mut struck = None;
    let mut ended: BTreeSet<EntityId> = BTreeSet::new();
    for SimMsg(ev) in msgs.read() {
        let previous = std::mem::replace(&mut struck, super::shield_sectors::struck(ev, &content.0, link.curr()));
        if let Some((id, side)) = struck {
            let empty = link.curr().unit(id).is_some_and(|u| u.shields[usize::from(side).min(3)][0] <= Fixed::ZERO);
            if empty && !switched_off(link.systems(), id) {
                starts.retain(|(other, _)| *other != id);
                have.remove(&id);
                ended.insert(id);
            }
            continue;
        }
        match ev {
            // Damage emits the down event right after its hit.
            SimEvent::ShieldsDown { id, facing } if previous != Some((*id, *facing)) => starts.push((*id, *facing)),
            SimEvent::Hit { target, facing, shield, hull, .. }
                if (*shield > Fixed::ZERO || *hull > Fixed::ZERO)
                    && !switched_off(link.systems(), *target) => starts.push((*target, *facing)),
            _ => {}
        }
    }
    for (e, s) in &live {
        if ended.contains(&s.unit) {
            cmds.entity(e).try_despawn();
        }
    }
    if !stock {
        return;
    }
    for (id, facing) in starts {
        let Some(unit) = link.curr().unit(id).filter(|u| !have.contains(&id) && may_start(u)) else { continue };
        let Some(def) = content.0.unit(unit.def) else { continue };
        if matches!(def.class.0.as_str(), "planet" | "planet_obj") {
            continue;
        }
        if !down(&content.0, unit) {
            continue;
        }
        let [now, max] = unit.shields[usize::from(facing).min(3)].map(|v| v.to_f32());
        if !wanted(content.0.unit_features(def).shield_zero_hold, now, max) {
            continue;
        }
        have.insert(id);
        let model = down_model_name(content.0.profile(), def);
        cmds.spawn((ShieldsDown { unit: id, shown: true, model }, Transform::IDENTITY, Visibility::Hidden));
    }
    for id in disabled {
        if link.curr().unit(id).is_some_and(|u| !u.flags.contains(UnitFlags::DYING)) && have.insert(id) {
            cmds.spawn((ShieldsDown { unit: id, shown: true, model: None }, Transform::IDENTITY, Visibility::Hidden));
        }
    }
}

/// Place each effect on its craft's ellipsoid and show it only while the craft is visible.
#[allow(clippy::too_many_arguments)]
pub(super) fn place(
    mut cmds: Commands,
    offsets: Option<Res<crate::render::mining::VisualOffsets>>,
    clock: Res<AnimClock>,
    link: Res<SimLink>,
    ctx: StockShots,
    assets: Option<Res<ShieldsDownAssets>>,
    models: Option<Res<ShieldsDownModels>>,
    visibility: Query<&InheritedVisibility>,
    mut q: Query<(Entity, &mut ShieldsDown, &mut Transform, &mut Visibility)>,
) {
    let alpha = clock.alpha();
    for (e, mut s, mut tf, mut vis) in &mut q {
        let Some(body) = ctx.body(&link, s.unit, alpha, &offsets, None) else {
            cmds.entity(e).try_despawn();
            continue;
        };
        s.shown = ctx.object_visible(s.unit, &visibility) && !hidden_by_cloak(link.curr().unit(s.unit).is_some_and(|u| u.flags.contains(UnitFlags::CLOAKED)));
        let want = if s.shown { Visibility::Inherited } else { Visibility::Hidden };
        if *vis != want {
            *vis = want;
        }
        let Some(r_db) = assets_for(assets.as_deref(), models.as_deref(), s.model.as_deref()).map(|a| a.r_db) else { continue };
        let (centre, rot, axes) = body.shield_frame();
        *tf = Transform { translation: centre, rotation: rot, scale: axes / r_db.max(1e-3) * ctx.shield_shell_scale(&link, s.unit) };
    }
}

/// Give each effect its bands.
pub(super) fn attach_visuals(
    mut cmds: Commands,
    assets: Option<Res<ShieldsDownAssets>>,
    models: Option<Res<ShieldsDownModels>>,
    q: Query<(Entity, &ShieldsDown), Without<BandsAttached>>,
) {
    for (e, s) in &q {
        // Nothing loaded for this craft: no bands, and nothing to attach later (the load runs once per mount).
        let Some(assets) = assets_for(assets.as_deref(), models.as_deref(), s.model.as_deref()) else {
            cmds.entity(e).insert(BandsAttached);
            continue;
        };
        for (i, b) in assets.bands.iter().enumerate() {
            cmds.spawn((BandPart(i), Mesh3d(b.mesh.clone()), MeshMaterial3d(b.material.clone()), Transform::IDENTITY, bevy::camera::visibility::NoFrustumCulling, ChildOf(e)));
        }
        cmds.entity(e).insert(BandsAttached);
    }
}

/// Spin every band on the game clock and set the flipbook cell of each band's shared material.
pub(super) fn animate(
    clock: Res<AnimClock>,
    tables: Option<Res<SpriteTables>>,
    assets: Option<Res<ShieldsDownAssets>>,
    models: Option<Res<ShieldsDownModels>>,
    effects: Query<&ShieldsDown>,
    mut parts: Query<(&BandPart, &ChildOf, &mut Transform)>,
    mut mats: ResMut<Assets<StockShotMaterial>>,
) {
    let t = clock.now() as f32;
    for (p, parent, mut tf) in &mut parts {
        let model = effects.get(parent.parent()).ok().and_then(|s| s.model.as_deref());
        if let Some(b) = assets_for(assets.as_deref(), models.as_deref(), model).and_then(|a| a.bands.get(p.0)) {
            *tf = band_transform(&b.parent, &b.local, b.keys.as_ref(), t);
        }
    }
    let Some(tables) = tables else { return };
    let own = models.iter().flat_map(|m| m.0.values());
    for b in assets.as_deref().into_iter().chain(own).flat_map(|a| &a.bands) {
        let rect = flipbook_rect(&tables.0, b.flipbook.as_ref().map(|(a, o)| (a.as_str(), *o)), t);
        if mats.get(&b.material).is_some_and(|m| m.params.rect != rect)
            && let Some(mut m) = mats.get_mut(&b.material)
        {
            m.params.rect = rect;
        }
    }
}

/// The band assets built from `geo` with `texture_of` giving each band's texture. `None`: a band without one is not drawn
/// in this profile ([`crate::render::textures::rules::plain_bands`]).
pub fn build_assets(profile: sta_content::Profile, geo: BandsGeometry, texture_of: &mut dyn FnMut(&str) -> Option<Handle<Image>>, meshes: &mut Assets<Mesh>, mats: &mut Assets<StockShotMaterial>) -> Option<ShieldsDownAssets> {
    let plain = crate::render::textures::rules::plain_bands(profile);
    let mut bands = Vec::new();
    for b in geo.bands {
        let picture = b.texture.as_deref().and_then(&mut *texture_of);
        if picture.is_none() && plain {
            warn!("the picture {} of the shield model part {} is not in the mounted files; the part is drawn plain", b.texture.as_deref().unwrap_or("(none)"), b.name);
        }
        let texture = picture.or_else(|| plain.then(Handle::default))?;
        let params = ShotParams { rect: Vec4::new(0.0, 0.0, 1.0, 1.0), flags: Vec4::Y * shield_tint_style(profile), tint: Vec4::new(GAIN, GAIN, GAIN, 1.0) };
        bands.push(BandAsset { mesh: meshes.add(b.mesh), material: mats.add(StockShotMaterial { params, texture }), parent: b.parent, local: b.local, keys: b.keys, flipbook: b.flipbook });
    }
    Some(ShieldsDownAssets { bands, r_db: geo.r_db })
}

#[derive(Resource, Default)]
pub struct DownLoadState {
    pub tried: bool,
}

/// The mounted game or mod changed: the bands of the old files go and the load may be tried again.
pub(super) fn reset_on_remount(mut cmds: Commands, mut state: ResMut<DownLoadState>) {
    state.tried = false;
    cmds.remove_resource::<ShieldsDownAssets>();
    cmds.remove_resource::<ShieldsDownModels>();
}

/// Load the bands' model and textures from the mounted files, once per mount, when the first effect is wanted.
pub(super) fn load_assets(
    mut cmds: Commands,
    vfs: Res<crate::shared::mounted::Mounted>,
    content: Res<ContentRes>,
    mut loader: crate::render::textures::LoaderParams,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StockShotMaterial>>,
    mut state: ResMut<DownLoadState>,
) {
    if std::mem::replace(&mut state.tried, true) {
        return;
    }
    // The crafts' own models (Fleet Operations), each loaded once; one that does not load leaves its crafts on the default.
    let profile = content.0.profile();
    let names: BTreeSet<String> = content.0.units().filter_map(|u| down_model_name(profile, u)).filter(|n| n != default_model(profile)).collect();
    let mut own = HashMap::new();
    for name in names {
        let geo = super::mining_beam::load_named_model(&vfs.0, &name, "shields-down model").and_then(|(_, model)| band_geometry(&model));
        let mut tex = |n: &str| loader.loader().colour(n, false);
        match geo.and_then(|geo| build_assets(profile, geo, &mut tex, &mut meshes, &mut mats)) {
            Some(a) => {
                own.insert(name, a);
            }
            None => warn!("shields down: the model {name} or a texture of it is missing or cannot be drawn; the crafts that name it draw the default {}", default_model(profile)),
        }
    }
    if !own.is_empty() {
        cmds.insert_resource(ShieldsDownModels(own));
    }
    let default = default_model(profile);
    let Some((_, model)) = super::mining_beam::load_named_model(&vfs.0, default, "shields-down model") else {
        warn!("stock shields down: the model {default} is not in the mounted files; only crafts with their own model draw one");
        return;
    };
    let Some(geo) = band_geometry(&model) else {
        warn!("stock shields down: the model {default} has no geometry; only crafts with their own model draw one");
        return;
    };
    let mut tex = |name: &str| loader.loader().colour(name, false);
    match build_assets(profile, geo, &mut tex, &mut meshes, &mut mats) {
        Some(a) => cmds.insert_resource(a),
        None => warn!("stock shields down: a texture of {default} is not in the mounted files; only crafts with their own model draw one"),
    }
}

pub struct StockShieldsDownPlugin;

impl Plugin for StockShieldsDownPlugin {
    fn build(&self, app: &mut App) {
        crate::render::safe_mode::register_mesh_guard(app);
        app.init_resource::<ProfileEffects>();
        app.init_resource::<DownLoadState>();
        app.add_systems(Update, reset_on_remount.run_if(resource_exists_and_changed::<crate::shared::mounted::Mounted>).before(load_assets).in_set(GameSet::Interpolate));
        app.add_systems(
            Update,
            (
                (track, place).chain(),
                (
                    load_assets
                        .run_if(not(resource_exists::<ShieldsDownAssets>))
                        .run_if(any_with_component::<ShieldsDown>)
                        .run_if(resource_exists::<crate::shared::mounted::Mounted>)
                        .run_if(resource_exists::<crate::render::textures::TextureCache>)
                        .run_if(resource_exists::<Assets<Mesh>>)
                        .run_if(resource_exists::<Assets<Image>>)
                        .run_if(resource_exists::<Assets<StockShotMaterial>>),
                    attach_visuals.run_if(has_assets),
                    animate.run_if(has_assets).run_if(resource_exists::<Assets<StockShotMaterial>>),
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
#[path = "stock_shields_down_tests.rs"]
mod tests;
