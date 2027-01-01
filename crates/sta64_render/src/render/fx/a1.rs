//! Persistent A1 special poses, reconciled with the simulation view each frame.
//! The view owns lifetimes; losing an effect removes its drawing immediately.
//!
//! Under the Stock look ([`Effect::SpecialWeapons`] registered as stock here) a kind the original draws
//! is drawn its way, and every other kind keeps the Remaster look's procedural quad in both looks:
//!
//! - **Chain pulsar and gemini shots** (ordnance classes `chainpulsar` and `manheimeffect`): a screen-aligned
//!   square of half size `Radius` with the ordnance's `Sprite`, the sprite table's flipbook with the
//!   `spriteDuration` override, added to the frame (read from the executable, static; the half size and the
//!   flight measured for the chain pulsar). It is the stock shots' sprite drawing (`stock_shots.rs`,
//!   [`PoseSprite`]) at the flight's place, interpolated between views; a chain hop (the flight's target
//!   changes) jumps to the place the sim gives, with nothing drawn between targets (measured). A shot whose
//!   `Sprite` is missing, not in the sprite tables or not additive, or that has no `Radius`, keeps the quad.
//! - **Mines, the Shield Disruptor's shot and the stasis field** (`antimine`, `shieldh`, `temporal`): the ordnance's
//!   `shotGeometry` model ([`stock_model`]), drawn by the units' model code (its sprite and emitter nodes
//!   included), its `team*` groups white under Armada I (measured: four teams' mines look the same) and in the
//!   renderer's one shared team colour under the Armada II family (`render::shared_team_colour`, the rule of every
//!   ordnance model there); `Sprite` and `Radius` draw nothing
//!   for them (read from the executable, static; measured). A shot is at the flight's place at its native size
//!   (measured), facing the way it moves (INTERIM: a mine that has not moved yet faces the map's +z; the laying
//!   orientation is not in the view). The field is at its place, scaled uniformly by its `Radius` over the model's
//!   database radius, drawn added and unlit (measured), until it ends (no growth or fade; measured).
//! - **Engine Overload** (ordnance class `warpcoreoverload`): no shot at the fire; one beam per target, each the
//!   stock shots' ribbon (`Radius` its full width, the `Sprite` strip with `spriteDuration`, grown over the first
//!   tenth of `lifeSpan` and retracted over the last, no fade; the class reads no `travelTimeFraction`, the tenth is
//!   the engine's default), started at the shooter's hardpoint of this weapon nearest the target, the shield hit
//!   when it reaches the target (read from the executable, static; measured). The sim raises one hit per target in
//!   the fire tick, and each starts its beam. The fallback flare the original has for a target without a shield
//!   hit is not drawn: an Armada I craft's single pool is never empty while it lives, so that path is not reached
//!   on ships (measured).
//! - **Engineering Team** (`fedrepairteam`) and **self-destruct**: nothing at the fire (measured), not the
//!   degenerate shot a fire at no one would otherwise draw.
//! - **Their trails**: each shot carries a spray emitter the original names in its code, not in the data
//!   ([`CHAIN_PULSAR_TRAIL`], [`GEMINI_TRAIL`]; the ordnance's `smoke` keys are not read by Armada I). It is the
//!   sprite tables' `@emitter` of that name run by the SOD emitters' code (`render/particles.rs`): at most one
//!   particle per rendered frame, particles left where they were born and outliving the shot (read from the
//!   executable, static; measured for the chain pulsar). Without that entry the shot has no trail.

use std::collections::BTreeSet;

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use sta_assets::a2fmt::spr::SpriteTable;
use sta_assets::spr_anim::{self, SpriteBlend};
use sta_content::A1SpecialKind;
use sta_sim::ContentKey;
use sta_sim::specials::EffectView;

use super::quad::{self, FxQuadMaterial, Look};
use crate::render::particles::{Emitter, Template};
use super::stock_shots::PoseSprite;
use crate::app::{AppState, GameSet};
use crate::clock::AnimClock;
use crate::render::profile::{Effect, ProfileEffects, RenderProfile};
use crate::render::sprites::SpriteTables;
use crate::render::units::to_bevy;
use crate::render::fog::FogState;
use crate::shared::local_player::LocalPlayer;
use crate::sim_link::{ContentRes, SimLink};

/// Specials whose lifetime and position are present in `SpecialView.effects`.
pub(super) fn tracked(kind: A1SpecialKind) -> bool {
    matches!(
        kind,
        A1SpecialKind::Mines
            | A1SpecialKind::ChainPulsar
            | A1SpecialKind::ShieldDisruptor
            | A1SpecialKind::Gemini
            | A1SpecialKind::Stasis
            | A1SpecialKind::Reflector
    )
}

pub(super) fn tracked_kind(profile: sta_content::Profile, weapon: &sta_content::WeaponDef) -> Option<A1SpecialKind> {
    if profile.is_stock_armada()
        && weapon.class.0 == "gravmine"
        && weapon.a2_special.is_some_and(|s| matches!(s.effect,
            sta_content::A2Effect::Stock(sta_content::stock_special::StockSpecial::GravityMine { .. })))
    {
        Some(A1SpecialKind::Mines)
    } else {
        weapon.a1_special.map(|s| s.kind).filter(|kind| tracked(*kind))
    }
}

/// Whether a fire of a tracked `kind` at `target` is a shot that missed. A miss starts no copy, so the view has no row
/// to draw it from: it is drawn from the fire, past its target. A copy under way is always fired at its unit.
pub(super) fn flies_past(kind: A1SpecialKind, target: &sta_sim::command::Target) -> bool {
    kind == A1SpecialKind::Gemini && matches!(target, sta_sim::command::Target::Point(_))
}

/// The stock sprite a chain pulsar or gemini shot is drawn with under the Stock look: its `Sprite` (lower
/// case) and half size `Radius`, when the sprite is an additive one of the table and `Radius` is above 0.
pub fn stock_sprite(weapon: &sta_content::WeaponDef, kind: A1SpecialKind, table: &SpriteTable) -> Option<(String, f32)> {
    if !matches!(kind, A1SpecialKind::ChainPulsar | A1SpecialKind::Gemini) {
        return None;
    }
    let name = weapon.look.sprite.as_deref()?;
    let sprite = table.sprite(name)?;
    let half = weapon.look.radius.filter(|r| *r > 0.0)?;
    (spr_anim::sprite_blend(&sprite.material) == SpriteBlend::Add).then(|| (name.to_ascii_lowercase(), half))
}

/// Under the Stock look, the model an ordnance of `kind` is drawn as: its `shotGeometry` (file stem, lower case), for
/// mines, the Shield Disruptor's shot and the stasis field.
pub fn stock_model(weapon: &sta_content::WeaponDef, kind: A1SpecialKind) -> Option<String> {
    if !matches!(kind, A1SpecialKind::Mines | A1SpecialKind::ShieldDisruptor | A1SpecialKind::Stasis) {
        return None;
    }
    super::stock_shots::model_stem(weapon.look.geometry.as_deref())
}

/// The uniform scale of a stasis field's model: its `Radius` over the model's database radius.
pub fn field_scale(radius: f32, model_radius: f32) -> f32 {
    radius / model_radius.max(1e-3)
}

/// Which way a moving shot faces: along its move from `then` to `now` (render space), else as it did (`last`).
pub fn facing(then: Vec3, now: Vec3, last: Quat) -> Quat {
    match (now - then).try_normalize() {
        Some(d) => Transform::IDENTITY.looking_to(d, if d.dot(Vec3::Y).abs() > 0.999 { Vec3::X } else { Vec3::Y }).rotation,
        None => last,
    }
}

/// An ordnance drawn as its model ([`stock_model`]): the model's name, and the field's `Radius` (a stasis field).
#[derive(Component, Debug, Clone, PartialEq)]
pub struct OrdnanceModel {
    pub name: String,
    pub field: Option<f32>,
}

/// The model of an [`OrdnanceModel`] has been spawned under it (or could not be found).
#[derive(Component)]
pub struct ModelAttached;

/// Under the Stock look, whether `def`'s fire draws nothing itself: Engine Overload (its beams start from its hits,
/// [`beam_per_hit`]), Engineering Team and self-destruct.
pub fn nothing_at_fire(def: &sta_content::WeaponDef) -> bool {
    matches!(def.a1_special.map(|s| s.kind), Some(A1SpecialKind::EngineOverload | A1SpecialKind::EngineeringTeam))
        || matches!(def.a2_special.map(|s| s.effect), Some(sta_content::A2Effect::SelfDestruct(_)))
}

/// Under the Stock look, whether each hit of `def` starts a beam at its target from the shooter: Engine Overload.
pub fn beam_per_hit(def: &sta_content::WeaponDef) -> bool {
    def.a1_special.is_some_and(|s| s.kind == A1SpecialKind::EngineOverload)
}

/// The chain pulsar shot's trail: a lookup name of the sprite tables' `@emitter` entries that the original's
/// chain pulsar class asks for in its code (read from the executable, static). A mod may define it.
pub const CHAIN_PULSAR_TRAIL: &str = "crpulsar";
/// The gemini shot's trail, likewise (read from the executable, static).
pub const GEMINI_TRAIL: &str = "gemini";

/// The trail emitter of a stock-drawn shot of `kind`, from the sprite tables.
fn trail(kind: A1SpecialKind, table: &SpriteTable) -> Option<Template> {
    match kind {
        A1SpecialKind::ChainPulsar => Template::new(table, CHAIN_PULSAR_TRAIL),
        A1SpecialKind::Gemini => Template::new(table, GEMINI_TRAIL),
        _ => None,
    }
}

#[derive(Component)]
pub struct A1Fx {
    pub id: u64,
    pub weapon: ContentKey,
    pub kind: A1SpecialKind,
    /// Drawn the stock way (a [`PoseSprite`] or an [`OrdnanceModel`]), not as a procedural quad.
    pub stock: bool,
}

/// What decides whether a kind is drawn the stock way.
#[derive(SystemParam)]
struct StockLook<'w> {
    profile: Option<Res<'w, RenderProfile>>,
    effects: Option<Res<'w, ProfileEffects>>,
    tables: Option<Res<'w, SpriteTables>>,
}

impl StockLook<'_> {
    fn stock(&self) -> bool {
        matches!((self.profile.as_deref(), self.effects.as_deref()), (Some(p), Some(e)) if e.implementation(*p, Effect::SpecialWeapons) == RenderProfile::Stock)
    }

    /// Whether the Stock drawing of `kind` is a bubble on its unit (`stock_bubbles.rs`, from the unit's status
    /// row): the flight row then draws nothing here.
    fn bubble(&self, kind: A1SpecialKind) -> bool {
        self.stock() && kind == A1SpecialKind::Reflector
    }

    /// The model of `weapon` when the Stock look draws `kind` as one (see [`stock_model`]).
    fn model(&self, weapon: &sta_content::WeaponDef, kind: A1SpecialKind) -> Option<String> {
        self.stock().then(|| stock_model(weapon, kind)).flatten()
    }

    /// The stock sprite of `weapon` when the Stock look draws `kind` (see [`stock_sprite`]).
    fn sprite(&self, weapon: &sta_content::WeaponDef, kind: A1SpecialKind) -> Option<(String, f32)> {
        let tables = self.tables.as_deref()?;
        self.stock().then(|| stock_sprite(weapon, kind, &tables.0)).flatten()
    }
}

/// Where a stock-drawn flight is this frame: between the previous view's place and this one's, unless the
/// flight changed target (a chain hop), which jumps.
fn flight_point(link: &SimLink, effect: &EffectView, alpha: f32) -> Vec3 {
    let now = Vec3::from(effect.at.to_f32());
    let then = link.prev().a1_specials.effects.iter().find(|e| e.id == effect.id && e.target == effect.target).map_or(now, |e| Vec3::from(e.at.to_f32()));
    to_bevy(then.lerp(now, alpha).to_array())
}

pub struct A1FxPlugin;

impl Plugin for A1FxPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ProfileEffects>();
        app.world_mut().resource_mut::<ProfileEffects>().register_stock(Effect::SpecialWeapons);
        // After every system that fires, ends or hides an ordnance or takes its host off the screen: a model whose
        // root goes in the frame it came is never spawned. Before the passes that dress new model parts.
        app.add_systems(
            Update,
            attach_models
                .after(GameSet::Interpolate)
                .before(crate::render::appearance::AppearanceSet)
                .before(crate::render::shared_team_colour::tint)
                .before(crate::render::hulls::HullApply)
                .run_if(super::mining_beam::can_attach),
        );
        app.add_systems(
            Update,
            sync.in_set(GameSet::Interpolate)
                .run_if(resource_exists::<SimLink>)
                .run_if(resource_exists::<ContentRes>),
        )
        .add_systems(OnExit(AppState::InGame), clear);
        app.add_systems(Update, collect_ordnance_lights.in_set(GameSet::Interpolate)
            .run_if(resource_exists::<crate::render::stock::nebula_light::PointLights>));
    }
}

/// Ordnance models by name and field-ness: the loaded model's path and data, `None` for one not found.
type LoadedModels = std::collections::HashMap<String, Option<(String, std::sync::Arc<sta_assets::model::Model>)>>;

/// Spawn each new ordnance model's scene (the units' model code), loading each model once; a field is scaled to its
/// `Radius`, drawn unlit and added.
#[allow(clippy::too_many_arguments)]
fn attach_models(
    mut commands: Commands,
    mut new: Query<(Entity, &OrdnanceModel, &mut Transform), Without<ModelAttached>>,
    vfs: Res<crate::shared::mounted::Mounted>,
    tables: Res<SpriteTables>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut cache: ResMut<crate::render::textures::TextureCache>,
    mut parts: ResMut<crate::render::model_scene::PartCache>,
    mut models: Local<LoadedModels>,
    device: Option<Res<bevy::render::renderer::RenderDevice>>,
) {
    let formats = device.map(|d| bevy::image::CompressedImageFormats::from_features(d.features())).unwrap_or(bevy::image::CompressedImageFormats::BC);
    for (e, m, mut tf) in &mut new {
        commands.entity(e).insert(ModelAttached);
        let found = models
            .entry(format!("{}#{}", m.name, m.field.is_some()))
            .or_insert_with(|| {
                super::mining_beam::load_named_model(&vfs.0, &m.name, "special weapon model").map(|(path, mut model)| {
                    if m.field.is_some() {
                        super::mining_beam::additive_if_plain(&mut model.nodes);
                    }
                    (path, std::sync::Arc::new(model))
                })
            })
            .clone();
        let Some((path, model)) = found else { continue };
        if let (Some(radius), Some(r_db)) = (m.field, super::stock_shield_hits::database_radius(&model)) {
            tf.scale = Vec3::splat(field_scale(radius, r_db));
        }
        let mut ctx = crate::render::model_scene::SpawnCtx {
            commands: &mut commands,
            meshes: &mut meshes,
            materials: &mut materials,
            textures: crate::render::textures::Loader { vfs: &vfs.0, cache: &mut cache, images: &mut images, formats },
            // Spawned white: Armada I draws no team colour (measured); under the Armada II family
            // `render::shared_team_colour` recolours the team groups to the shared colour.
            team: Color::WHITE,
            borg: false,
            sprites: &tables.0,
            damage: crate::render::model_scene::DamageNodes::LeftOut,
            normal_maps: false,
            parts: Some(&mut parts),
            model_key: format!("{path}#ordnance{}", if m.field.is_some() { "-field" } else { "" }),
            unlit: m.field.is_some(),
            scale: 1.0,
            diffuse_tint: false,
        };
        crate::render::model_scene::spawn(&mut ctx, &model, e);
    }
}

/// Each frame: the point lights of the tracked special ordnance in flight (#1989), and of the black hole creators and
/// flux waves the Stock look draws ([`super::scaled_ordnance`]). An ordnance whose definition sets `lightColor` carries
/// its light while it lives and is shown, in every game (read from the executables, static; the rule of
/// `render/stock/nebula_light.rs`'s shot lights; the black hole creator and the flux wave are ordnance classes); the
/// stock shots do not draw these, so they are collected here. A black hole creator or flux wave is shown while its model
/// is drawn. Fields and reflectors are not ordnance in flight and carry none. Like the shot's own drawing, an ordnance
/// the player cannot see sheds no light.
#[allow(clippy::type_complexity)]
pub(crate) fn collect_ordnance_lights(
    link: Option<Res<SimLink>>,
    content: Option<Res<ContentRes>>,
    clock: Option<Res<AnimClock>>,
    local: Option<Res<LocalPlayer>>,
    fog: Option<Res<FogState>>,
    mut lights: ResMut<crate::render::stock::nebula_light::PointLights>,
) {
    let mut now = Vec::new();
    if let (Some(link), Some(content)) = (link, content) {
        let alpha = clock.as_deref().map_or(1.0, AnimClock::alpha);
        for effect in &link.curr().a1_specials.effects {
            // Ordnance in flight: no radius (fields have one) and not a reflector's own row (top bit of the id).
            if effect.radius.is_some() || effect.id >> 63 != 0 {
                continue;
            }
            let Some(light) = content.0.weapon(effect.weapon).and_then(|w| w.look.light.as_ref()) else { continue };
            let seen = local.as_ref().and_then(|l| l.0).is_none_or(|p| {
                p == effect.owner || fog.as_ref().is_none_or(|f| f.grid.visible_at(effect.at.x.to_f32(), effect.at.z.to_f32()))
            });
            if seen {
                now.push(crate::render::stock::nebula_light::StockPointLight::new(flight_point(&link, effect, alpha), light));
            }
        }
        let ticks = clock.as_deref().map_or(0.0, |c| c.now() * f64::from(sta_sim::TICK_HZ));
        for row in &link.curr().appearance.scaled_shots {
            let Some(light) = content.0.weapon(row.weapon).and_then(|w| w.look.light.as_ref()) else { continue };
            let seen = local.as_ref().and_then(|l| l.0).is_none_or(|p| {
                p == row.owner || fog.as_ref().is_none_or(|f| f.grid.visible_at(row.at.x.to_f32(), row.at.z.to_f32()))
            });
            if seen && super::scaled_ordnance::drawn_scale(&content.0, row, ticks).is_some() {
                now.push(crate::render::stock::nebula_light::StockPointLight::new(to_bevy(row.at.to_f32()), light));
            }
        }
    }
    if lights.ordnance != now {
        lights.ordnance = now;
    }
}

fn clear(mut commands: Commands, q: Query<Entity, With<A1Fx>>) {
    for entity in &q {
        commands.entity(entity).try_despawn();
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn sync(
    mut commands: Commands,
    link: Res<SimLink>,
    content: Res<ContentRes>,
    clock: Res<AnimClock>,
    local: Option<Res<LocalPlayer>>,
    fog: Option<Res<FogState>>,
    camera: Query<&GlobalTransform, crate::shared::camera::MainCamera>,
    meshes: Option<ResMut<Assets<Mesh>>>,
    mats: Option<ResMut<Assets<FxQuadMaterial>>>,
    stock: StockLook,
    mut q: Query<(Entity, &A1Fx, Option<&MeshMaterial3d<FxQuadMaterial>>, Option<&mut PoseSprite>, Option<&OrdnanceModel>)>,
    mut positions: Query<&mut Transform, With<A1Fx>>,
) {
    let (Some(mut meshes), Some(mut mats)) = (meshes, mats) else {
        return;
    };
    let alpha = clock.alpha();
    let eye = camera.single().ok().map(|c| c.translation());
    let mut matched = BTreeSet::new();
    let visible = |effect: &sta_sim::specials::EffectView| {
        local.as_ref().and_then(|local| local.0).is_none_or(|p| {
            p == effect.owner
                || fog.as_ref().is_none_or(|f| {
                    f.grid
                        .visible_at(effect.at.x.to_f32(), effect.at.z.to_f32())
                })
        })
    };
    let effects = &link.curr().a1_specials.effects;
    for (entity, fx, material, pose, model) in &mut q {
        let Some(effect) = effects.iter().find(|e| e.id == fx.id && visible(e)) else {
            commands.entity(entity).try_despawn();
            continue;
        };
        let Some(weapon) = content.0.weapon(effect.weapon) else {
            commands.entity(entity).try_despawn();
            continue;
        };
        if fx.weapon != effect.weapon || tracked_kind(content.0.profile(), weapon) != Some(fx.kind) || stock.bubble(fx.kind) {
            commands.entity(entity).try_despawn();
            continue;
        }
        // The look changed (F7) or the sprite went: drawn anew below.
        let sprite = stock.sprite(weapon, fx.kind);
        let wanted_model = stock.model(weapon, fx.kind);
        if (sprite.is_some() || wanted_model.is_some()) != fx.stock || model.map(|m| &m.name) != wanted_model.as_ref() {
            commands.entity(entity).try_despawn();
            continue;
        }
        matched.insert(fx.id);
        if model.is_some() {
            if let Ok(mut tf) = positions.get_mut(entity) {
                let at = flight_point(&link, effect, alpha);
                tf.rotation = facing(tf.translation, at, tf.rotation);
                tf.translation = at;
            }
            continue;
        }
        if let (Some(mut pose), Some((name, half))) = (pose, sprite) {
            let at = flight_point(&link, effect, alpha);
            *pose = PoseSprite { sprite: name, at, half, colour: Vec3::ONE, anim: None };
            // The trail's emitter rides the shot.
            if let Ok(mut tf) = positions.get_mut(entity) {
                tf.translation = at;
            }
            continue;
        }
        let Some(material) = material else { continue };
        let pos = to_bevy(effect.at.to_f32());
        let half = visual_radius(effect, weapon);
        if let Ok(mut tf) = positions.get_mut(entity) {
            *tf = quad::billboard(eye, pos, Vec2::splat(half));
        }
        let look = visual_look(weapon, fx.kind);
        quad::drive(
            &mut mats,
            &material.0,
            &look,
            1.0,
            quad::shader_clock(clock.now()),
        );
    }
    for effect in effects.iter().filter(|e| visible(e)) {
        if matched.contains(&effect.id) {
            continue;
        }
        let Some(weapon) = content.0.weapon(effect.weapon) else {
            continue;
        };
        let Some(kind) = tracked_kind(content.0.profile(), weapon).filter(|k| !stock.bubble(*k)) else {
            continue;
        };
        let fx = |stock| A1Fx { id: effect.id, weapon: effect.weapon, kind, stock };
        if let Some(name) = stock.model(weapon, kind) {
            let at = flight_point(&link, effect, alpha);
            let field = (kind == A1SpecialKind::Stasis).then(|| visual_radius(effect, weapon));
            commands.spawn((fx(true), OrdnanceModel { name, field }, Transform::from_translation(at), Visibility::Inherited));
            continue;
        }
        if let Some((sprite, half)) = stock.sprite(weapon, kind) {
            let at = flight_point(&link, effect, alpha);
            let id = commands.spawn((fx(true), PoseSprite { sprite, at, half, colour: Vec3::ONE, anim: None }, Transform::from_translation(at), GlobalTransform::from_translation(at), Visibility::Inherited)).id();
            if let Some(tpl) = stock.tables.as_deref().and_then(|t| trail(kind, &t.0)) {
                commands.entity(id).insert(Emitter { tpl: std::sync::Arc::new(tpl), owner: id, timer: 0.0, rng: Default::default() });
            }
            continue;
        }
        let pos = to_bevy(effect.at.to_f32());
        let half = visual_radius(effect, weapon);
        let look = visual_look(weapon, kind);
        commands.spawn((
            fx(false),
            Mesh3d(meshes.add(quad::rectangle())),
            MeshMaterial3d(mats.add(quad::material(&look))),
            quad::billboard(eye, pos, Vec2::splat(half)),
        ));
    }
}

fn visual_radius(effect: &sta_sim::specials::EffectView, weapon: &sta_content::WeaponDef) -> f32 {
    effect
        .radius
        .map_or_else(|| weapon.look.radius.unwrap_or(4.0), |r| r.to_f32())
        .max(1.0)
}

fn visual_look(weapon: &sta_content::WeaponDef, kind: A1SpecialKind) -> Look {
    let color = weapon
        .look
        .light
        .as_ref()
        .map(|light| {
            let c = Vec3::from_array(light.color);
            c / if c.max_element() > 1.0 { 255.0 } else { 1.0 }
        })
        .unwrap_or(Vec3::new(0.45, 0.7, 1.0));
    match kind {
        A1SpecialKind::Stasis | A1SpecialKind::Reflector => Look {
            p3: Vec4::new(3.0, 0.6, 0.4, 0.0),
            ..Look::new(quad::K_CLOAK, color)
        },
        A1SpecialKind::Mines => Look::flare(color, 30.0, 4.0, 0.4, 18.0, 0.0, 0.0, 0.0),
        _ => Look {
            p3: Vec4::new(24.0, 4.0, 0.35, 0.0),
            col2: Vec3::ONE,
            ..Look::new(quad::K_BOLT, color)
        },
    }
}

#[cfg(test)]
#[path = "a1_tests.rs"]
mod tests;
