//! Render profiles (RND-22): which of two looks a scene is drawn in.
//!
//! - [`RenderProfile::Stock`], the default: the effects as the original games
//!   draw them (RND-23..26).
//! - [`RenderProfile::Refit`]: the Refit-derived effects the renderer has had so far
//!   (volumetric nebulae, the hull shader, ordnance, shield, construction and
//!   cloak effects, post FX). They are **kept**: nothing here deletes, renames or
//!   re-owns them, and their `.wesl` files are unchanged.
//!
//! The profile is a resource, so changing it switches a running scene with no restart:
//! [`RenderProfile::toggled`] (F7, developer key) or a setting writing it. The first
//! value comes from `STA64_RENDER_PROFILE=refit|stock`, else Refit for Native content
//! ([`RenderProfile::for_content`]), else Stock. A game's own
//! default (INT-M7 sets it per game) is whatever the front end writes at start.
//!
//! # For RND-23..26
//!
//! An effect has a Refit implementation (every [`Effect`] does, today) and may gain a
//! stock one. A stock package calls [`ProfileEffects::register_stock`] for its effect
//! and gates its systems with [`stock_active`]; the Refit systems are gated with
//! [`refit_active`]. [`ProfileEffects::implementation`] says which one draws:
//! the selected profile's if the effect has one, else Refit's, so choosing Stock
//! never takes away an effect that has no stock version yet. A change sends
//! [`ProfileChanged`] for systems that must rebuild what they spawned.

use bevy::prelude::*;

/// Which look is drawn.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RenderProfile {
    #[default]
    Stock,
    Refit,
}

impl RenderProfile {
    pub fn toggled(self) -> RenderProfile {
        match self {
            RenderProfile::Stock => RenderProfile::Refit,
            RenderProfile::Refit => RenderProfile::Stock,
        }
    }

    pub fn parse(name: &str) -> Option<RenderProfile> {
        match name.trim().to_ascii_lowercase().as_str() {
            "stock" => Some(RenderProfile::Stock),
            "refit" => Some(RenderProfile::Refit),
            _ => None,
        }
    }

    /// `STA64_RENDER_PROFILE`, else the default.
    pub fn from_env() -> RenderProfile {
        std::env::var("STA64_RENDER_PROFILE").ok().and_then(|v| RenderProfile::parse(&v)).unwrap_or_default()
    }

    /// The first look for mounted content: `STA64_RENDER_PROFILE` when it names one,
    /// else Refit for Native content (it ships no stock sprites, skies or effect data
    /// for the Stock look to draw from; the alpha testbed is Native), else Stock.
    pub fn for_content(content: sta_content::Profile) -> RenderProfile {
        Self::choose(content, std::env::var("STA64_RENDER_PROFILE").ok().as_deref())
    }

    fn choose(content: sta_content::Profile, env: Option<&str>) -> RenderProfile {
        match env.and_then(RenderProfile::parse) {
            Some(p) => p,
            None if content == sta_content::Profile::Native => RenderProfile::Refit,
            None => RenderProfile::default(),
        }
    }
}

/// The effects that have a Refit-derived implementation, by the package that made it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Effect {
    /// RND-04: custom SOD materials.
    Materials,
    /// RND-05: nebula, rock and moon scenery.
    Scenery,
    /// RND-06: hull lighting.
    Hulls,
    /// RND-09: beams, ordnance, muzzle flashes.
    Weapons,
    /// RND-10: impacts, shield hits, explosions, damage smoke.
    Impacts,
    /// RND-11: construction, repair, warp, cloak.
    Specials,
    /// RND-14: post FX.
    Post,
    /// RND-15: nebula and hull shadows.
    Shadows,
    /// The weapon shots a class has a stock drawing for (#1041): ribbons, streaks and sprites.
    /// Finer than [`Effect::Weapons`], which is never registered as stock: a class without a
    /// stock version here keeps its Refit-derived drawing in both looks, and the spawn code
    /// chooses per class (`fx/stock_shots.rs`).
    Shots,
    /// The shield hit and shields down (#1041): a cap on the shield ellipsoid (`fx/stock_shield_hits.rs`) and bands
    /// while a pool is held at zero (`fx/stock_shields_down.rs`). Finer than
    /// [`Effect::Impacts`], which also covers hull sparks, explosions and smoke and is never registered as
    /// stock: under Stock the Refit shield shell is not drawn, everything else `Impacts` draws still is.
    ShieldHits,
    /// The explosion of a destroyed unit or building (#1153): the sprite-cluster fireball and the shockwave ring
    /// (`fx/stock_explosions.rs`). Finer than [`Effect::Impacts`], which is never registered as stock: under Stock the
    /// Refit fireball, ring, blast sparks and debris are not drawn for a unit whose definition resolves; the hull
    /// sparks, the smoke and the shield shell keep their own rules.
    Explosions,
    /// What a weapon hit on a bare hull and a dying hull draw (#1153): one node-particle spark at the hit, and sparks
    /// during the dying phase (`fx/stock_hull_hits.rs`). Finer than [`Effect::Impacts`]: under Stock the Refit hull-hit
    /// streaks are not drawn.
    HullHits,
    /// STA64's own hull-damage smoke (`fx/impacts.rs`). Its thresholds are STA64's own; the original's damage look
    /// is the model's damage nodes, which STA64 already draws (D-02): registering a stock implementation switches it off under the Stock look; Refit keeps it.
    DamageSmoke,
    /// What a craft shows entering, flying and leaving warp (#1154, `fx/warp_flash.rs`). Finer than [`Effect::Specials`],
    /// which is never registered as stock: under Stock there is no exit pulse and the hull's stretch follows the
    /// stored ramp of the view's warp row; the Refit look keeps the pulse and the speed-driven stretch.
    Warp,
    /// The pieces of hull that fly off a destroyed unit (#1433, `fx/stock_chunks.rs`). The Refit look's debris of
    /// `Effect::Impacts` is plain spheres; under Stock those are not drawn for a unit whose pieces are.
    HullPieces,
    /// The Armada I special weapons' ordnance, fields and statuses (#1476, `fx/a1.rs`). Finer than
    /// [`Effect::Weapons`], which is never registered as stock: the drawing code chooses per kind, and a kind
    /// without a stock version keeps its Refit-derived drawing in both looks. Also the Armada I transporter
    /// effect (#1551, `fx/stock_transport.rs`), which the Refit look does not draw.
    SpecialWeapons,
    /// What a craft's hull shows while its cloak engages, holds and disengages (#1739, `fx/stock_cloak.rs`). Finer than
    /// [`Effect::Specials`], which is never registered as stock: under Stock the hull's opacity follows the sim's cloak
    /// ramp over the device's `effectTimer` and the Refit bands and green front are not drawn.
    Cloak,
    /// The sparks that run along the edges of a build's newly revealed geometry (`fx/stock_weld_sparks.rs`). Finer than
    /// [`Effect::Specials`], which is never registered as stock: under Stock the Refit welding sparks of stations and
    /// yards are not drawn; the bees, their beams, the arc and the hot spot keep their own rules.
    BuildSparks,
}

/// What stays in the repository under Refit: each effect, its package, and the
/// shader files it is drawn with (relative to `render/`; none for an effect built
/// on Bevy's own stages).
pub const REFIT_EFFECTS: &[(Effect, &str, &[&str])] = &[
    (Effect::Materials, "RND-04", &[]),
    (Effect::Scenery, "RND-05", &["nebula.wesl", "nebula_lowres.wesl", "rock.wesl", "planet.wesl"]),
    (Effect::Hulls, "RND-06", &["hulls.wesl", "hulls_prepass.wesl"]),
    (Effect::Weapons, "RND-09", &["fx/quad.wesl"]),
    (Effect::Impacts, "RND-10", &["fx/shield.wesl", "fx/fire.wesl"]),
    (Effect::Specials, "RND-11", &[]),
    (Effect::Post, "RND-14", &[]),
    (Effect::Shadows, "RND-15", &["shadows.wesl"]),
    // The Refit look of a shot is `Effect::Weapons`' (`fx/quad.wesl`); `Shots` adds the stock one.
    (Effect::Shots, "RND-09", &[]),
    // The Refit look of a shield hit is `Effect::Impacts`' shell (`fx/shield.wesl`); `ShieldHits` adds the stock one.
    (Effect::ShieldHits, "RND-10", &[]),
    // The Refit look of an explosion is `Effect::Impacts`' fireball and ring (`fx/fire.wesl`); `Explosions` adds the stock one.
    (Effect::Explosions, "RND-10", &[]),
    // The Refit look of a hull hit is `Effect::Impacts`' streaks; `HullHits` adds the stock spark.
    (Effect::HullHits, "RND-10", &[]),
    // The damage smoke is Refit-only (STA64's own): the stock implementation is none.
    (Effect::DamageSmoke, "RND-10", &[]),
    // The Refit look of warp is `Effect::Specials`' (pulse, speed-driven stretch); `Warp` adds the stock one.
    (Effect::Warp, "RND-11", &[]),
    // The Refit look of a destroyed unit's debris is `Effect::Impacts`' spheres; `HullPieces` adds the stock pieces of hull.
    (Effect::HullPieces, "RND-10", &[]),
    // The Refit look of an Armada I special weapon is `Effect::Weapons`' quads (`fx/quad.wesl`); `SpecialWeapons` adds the stock one.
    (Effect::SpecialWeapons, "RND-09", &[]),
    // The Refit look of a cloak is `Effect::Specials`' fixed ramp and bands; `Cloak` adds the stock ramp.
    (Effect::Cloak, "RND-11", &[]),
    // The Refit look of build sparks is `Effect::Specials`' streaks (`fx/quad.wesl`); `BuildSparks` adds the stock sprites.
    (Effect::BuildSparks, "RND-11", &[]),
];

/// Original, profile-independent presentation shaders. These are available
/// under both looks and are not part of the preserved Refit-derived effects. The selection bubble's
/// follows the UI profile (the Armada II look, `overlays::armada2_look`), not this render profile.
/// `sprites/sprite.wesl` (Bevy's forward fragment shader with one added multiply, ADR 0009) draws the
/// sprite nodes under both looks; `sprites/facing.wesl` is the vertex stage of what faces the camera
/// (`sprites::facing`). `stored_blend.wesl` copies the picture for the Stock look's see-through drawings.
pub const SHARED_SHADERS: &[&str] = &["fx/persistent_shields.wesl", "fx/stock_shots.wesl", "hulls/emissive_blur.wesl", "overlays/bubble.wesl", "sprites/facing.wesl", "sprites/sprite.wesl", "stored_blend.wesl"];

/// Which effects have a stock implementation registered.
#[derive(Resource, Default, Debug)]
pub struct ProfileEffects {
    stock: std::collections::BTreeSet<Effect>,
}

impl ProfileEffects {
    pub fn register_stock(&mut self, effect: Effect) {
        self.stock.insert(effect);
    }

    pub fn has_stock(&self, effect: Effect) -> bool {
        self.stock.contains(&effect)
    }

    /// The implementation that draws `effect` under `profile`.
    pub fn implementation(&self, profile: RenderProfile, effect: Effect) -> RenderProfile {
        match profile {
            RenderProfile::Stock if self.has_stock(effect) => RenderProfile::Stock,
            _ => RenderProfile::Refit,
        }
    }
}

/// Run condition: the Refit implementation of `effect` is the one drawing.
pub fn refit_active(effect: Effect) -> impl FnMut(Res<RenderProfile>, Res<ProfileEffects>) -> bool + Clone {
    move |profile, effects| effects.implementation(*profile, effect) == RenderProfile::Refit
}

/// Run condition: the stock implementation of `effect` is the one drawing.
pub fn stock_active(effect: Effect) -> impl FnMut(Res<RenderProfile>, Res<ProfileEffects>) -> bool + Clone {
    move |profile, effects| effects.implementation(*profile, effect) == RenderProfile::Stock
}

/// Sent when the profile changes, after the first frame.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProfileChanged {
    pub from: RenderProfile,
    pub to: RenderProfile,
}

pub struct ProfilePlugin;

/// The key that switches the look. Systems that draw by the look run after it, so all of them switch in one frame.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ProfileKey;

impl Plugin for ProfilePlugin {
    fn build(&self, app: &mut App) {
        if !app.world().contains_resource::<RenderProfile>() {
            app.insert_resource(RenderProfile::from_env());
        }
        app.init_resource::<ProfileEffects>().add_message::<ProfileChanged>().add_systems(Update, (toggle_key.in_set(ProfileKey), announce).chain());
    }
}

/// F7 flips the profile (a developer key, like post FX's F8).
fn toggle_key(keys: crate::shared::keys::FunctionKeys, mut profile: ResMut<RenderProfile>) {
    if keys.just_pressed(KeyCode::F7) {
        *profile = profile.toggled();
    }
}

fn announce(profile: Res<RenderProfile>, mut last: Local<Option<RenderProfile>>, mut out: MessageWriter<ProfileChanged>) {
    if let Some(from) = *last
        && from != *profile
    {
        out.write(ProfileChanged { from, to: *profile });
        info!("render profile: {from:?} -> {:?}", *profile);
    }
    *last = Some(*profile);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Resource, Default)]
    struct Drawn {
        refit: u32,
        stock: u32,
        changes: u32,
    }

    fn app() -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins).insert_resource(RenderProfile::Stock).add_plugins(ProfilePlugin).init_resource::<ButtonInput<KeyCode>>().init_resource::<Drawn>();
        app.add_systems(Update, (|mut d: ResMut<Drawn>| d.refit += 1).run_if(refit_active(Effect::Weapons)).after(announce));
        app.add_systems(Update, (|mut d: ResMut<Drawn>| d.stock += 1).run_if(stock_active(Effect::Weapons)).after(announce));
        app.add_systems(Update, (|mut d: ResMut<Drawn>, mut m: MessageReader<ProfileChanged>| d.changes += m.read().count() as u32).after(announce));
        app
    }

    #[test]
    fn native_content_starts_in_the_refit_look() {
        use sta_content::Profile;
        assert_eq!(RenderProfile::choose(Profile::Native, None), RenderProfile::Refit);
        assert_eq!(RenderProfile::choose(Profile::Fo4, None), RenderProfile::Stock);
        assert_eq!(RenderProfile::choose(Profile::Native, Some("stock")), RenderProfile::Stock);
        assert_eq!(RenderProfile::choose(Profile::Sta2Classic, Some("refit")), RenderProfile::Refit);
        assert_eq!(RenderProfile::choose(Profile::Native, Some("nonsense")), RenderProfile::Refit);
    }

    #[test]
    fn default_is_stock_and_names_parse() {
        assert_eq!(RenderProfile::default(), RenderProfile::Stock);
        assert_eq!(RenderProfile::parse(" Refit "), Some(RenderProfile::Refit));
        assert_eq!(RenderProfile::parse("x"), None);
    }

    #[test]
    fn stock_falls_back_to_refit_until_a_stock_effect_exists() {
        let mut app = app();
        app.update();
        app.update();
        let d = app.world().resource::<Drawn>();
        assert_eq!((d.refit, d.stock), (2, 0), "Stock without a stock effect still draws Refit's");
    }

    #[test]
    fn the_toggle_switches_a_running_scene_with_no_restart() {
        let mut app = app();
        app.world_mut().resource_mut::<ProfileEffects>().register_stock(Effect::Weapons);
        app.update();
        {
            let d = app.world().resource::<Drawn>();
            assert_eq!((d.refit, d.stock), (0, 1));
        }
        // F7: the same app, the next frame draws the other implementation.
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::F7);
        app.update();
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().release(KeyCode::F7);
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().clear();
        app.update();
        assert_eq!(*app.world().resource::<RenderProfile>(), RenderProfile::Refit);
        let d = app.world().resource::<Drawn>();
        assert_eq!(d.stock, 1, "stock stopped");
        assert!(d.refit >= 1, "Refit's started");
        assert_eq!(d.changes, 1);
        // And back.
        *app.world_mut().resource_mut::<RenderProfile>() = RenderProfile::Stock;
        let before = app.world().resource::<Drawn>().stock;
        app.update();
        assert_eq!(app.world().resource::<Drawn>().stock, before + 1);
    }

    #[test]
    fn every_refit_shader_is_still_in_the_repository() {
        let render = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/render");
        for (effect, package, shaders) in REFIT_EFFECTS {
            for s in *shaders {
                assert!(render.join(s).is_file(), "{effect:?} ({package}): render/{s} is gone");
            }
        }
        // And each file of the embedded list is some effect's (nothing orphaned).
        for shader in SHARED_SHADERS {
            assert!(render.join(shader).is_file(), "shared shader render/{shader} is gone");
        }
        let named: Vec<&str> = REFIT_EFFECTS.iter().flat_map(|(_, _, s)| s.iter().copied()).chain(SHARED_SHADERS.iter().copied()).collect();
        for e in crate::render::shader_shadow::EMBEDDED {
            let rel = e.trim_start_matches("render/");
            if !matches!(rel, "fog.wesl" | "map_grid.wesl") {
                assert!(named.contains(&rel), "{rel} is registered under no effect");
            }
        }
    }
}
