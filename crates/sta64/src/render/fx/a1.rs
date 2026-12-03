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
use crate::render::{fog::FogState, units::LocalPlayer};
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
    /// Drawn the stock way ([`PoseSprite`]), not as a procedural quad.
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
    /// The stock sprite of `weapon` when the Stock look draws `kind` (see [`stock_sprite`]).
    fn sprite(&self, weapon: &sta_content::WeaponDef, kind: A1SpecialKind) -> Option<(String, f32)> {
        let (profile, effects, tables) = (self.profile.as_deref()?, self.effects.as_deref()?, self.tables.as_deref()?);
        (effects.implementation(*profile, Effect::SpecialWeapons) == RenderProfile::Stock).then(|| stock_sprite(weapon, kind, &tables.0)).flatten()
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
        app.add_systems(
            Update,
            sync.in_set(GameSet::Interpolate)
                .run_if(resource_exists::<SimLink>)
                .run_if(resource_exists::<ContentRes>),
        )
        .add_systems(OnExit(AppState::InGame), clear);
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
    camera: Query<&GlobalTransform, crate::map::MainCamera>,
    meshes: Option<ResMut<Assets<Mesh>>>,
    mats: Option<ResMut<Assets<FxQuadMaterial>>>,
    stock: StockLook,
    mut q: Query<(Entity, &A1Fx, Option<&MeshMaterial3d<FxQuadMaterial>>, Option<&mut PoseSprite>)>,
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
    for (entity, fx, material, pose) in &mut q {
        let Some(effect) = effects.iter().find(|e| e.id == fx.id && visible(e)) else {
            commands.entity(entity).try_despawn();
            continue;
        };
        let Some(weapon) = content.0.weapon(effect.weapon) else {
            commands.entity(entity).try_despawn();
            continue;
        };
        if fx.weapon != effect.weapon || weapon.a1_special.map(|s| s.kind) != Some(fx.kind) {
            commands.entity(entity).try_despawn();
            continue;
        }
        // The look changed (F7) or the sprite went: drawn anew below.
        let sprite = stock.sprite(weapon, fx.kind);
        if sprite.is_some() != fx.stock {
            commands.entity(entity).try_despawn();
            continue;
        }
        matched.insert(fx.id);
        if let (Some(mut pose), Some((name, half))) = (pose, sprite) {
            let at = flight_point(&link, effect, alpha);
            *pose = PoseSprite { sprite: name, at, half };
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
        let Some(kind) = weapon.a1_special.map(|s| s.kind).filter(|k| tracked(*k)) else {
            continue;
        };
        let fx = |stock| A1Fx { id: effect.id, weapon: effect.weapon, kind, stock };
        if let Some((sprite, half)) = stock.sprite(weapon, kind) {
            let at = flight_point(&link, effect, alpha);
            let id = commands.spawn((fx(true), PoseSprite { sprite, at, half }, Transform::from_translation(at), GlobalTransform::from_translation(at), Visibility::Inherited)).id();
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
