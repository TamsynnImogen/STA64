//! Scene post-processing (Refit's `postfx`).
//!
//! The game starts with a small screen-space halo seeded by authored emissive
//! maps. The Graphics setting and `--postfx off` can turn it off. Other
//! effects are opt-in and use Bevy's post-processing passes.
//!
//! Use `--postfx bloom,smaa` to choose effects (names: `bloom`, `smaa`, `fxaa`,
//! `vignette`, `chromatic`, `exposure`, `aces`, `reinhard`, or `cinematic` for
//! a preset), or cycle the presets with F8.

use bevy::anti_alias::fxaa::Fxaa;
use bevy::anti_alias::smaa::Smaa;
use bevy::camera::Hdr;
use bevy::core_pipeline::tonemapping::{DebandDither, Tonemapping};
use bevy::post_process::auto_exposure::{AutoExposure, AutoExposurePlugin};
use bevy::post_process::effect_stack::{ChromaticAberration, Vignette};
use bevy::prelude::*;

use crate::shared::camera::{BackgroundCamera, StillCamera};

/// Which anti-aliasing to run in place of MSAA.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Aa {
    #[default]
    Off,
    Fxaa,
    Smaa,
}

/// The post FX settings; every effect off by default.
#[derive(Resource, Clone, Debug, PartialEq)]
pub struct PostFx {
    pub bloom: bool,
    /// Linear gain of the blurred emissive mask.
    pub bloom_intensity: f32,
    /// `Some`: this tonemapper instead of Bevy's default.
    pub tonemapping: Option<Tonemapping>,
    pub aa: Aa,
    pub auto_exposure: bool,
    pub vignette: bool,
    pub vignette_intensity: f32,
    pub chromatic: bool,
    pub chromatic_intensity: f32,
}

impl Default for PostFx {
    fn default() -> Self {
        PostFx {
            bloom: false,
            bloom_intensity: 0.33,
            tonemapping: None,
            aa: Aa::Off,
            auto_exposure: false,
            vignette: false,
            vignette_intensity: 1.0,
            chromatic: false,
            chromatic_intensity: 0.02,
        }
    }
}

impl PostFx {
    /// Bloom, SMAA, ACES and a light vignette.
    pub fn cinematic() -> PostFx {
        PostFx { bloom: true, aa: Aa::Smaa, tonemapping: Some(Tonemapping::AcesFitted), vignette: true, vignette_intensity: 0.5, ..default() }
    }

    /// Parse `--postfx` names, comma separated; unknown names come back.
    pub fn parse(list: &str) -> (PostFx, Vec<String>) {
        let mut fx = PostFx::default();
        let mut unknown = Vec::new();
        for name in list.split(',').map(str::trim).filter(|n| !n.is_empty()) {
            match name {
                "bloom" => fx.bloom = true,
                "smaa" => fx.aa = Aa::Smaa,
                "fxaa" => fx.aa = Aa::Fxaa,
                "vignette" => fx.vignette = true,
                "chromatic" => fx.chromatic = true,
                "exposure" => fx.auto_exposure = true,
                "aces" => fx.tonemapping = Some(Tonemapping::AcesFitted),
                "reinhard" => fx.tonemapping = Some(Tonemapping::ReinhardLuminance),
                "cinematic" => fx = PostFx::cinematic(),
                "off" | "none" => fx = PostFx::default(),
                other => unknown.push(other.to_owned()),
            }
        }
        (fx, unknown)
    }

    fn next_preset(&self) -> PostFx {
        let bloom_only = PostFx { bloom: true, ..default() };
        if *self == PostFx::default() {
            bloom_only
        } else if *self == bloom_only {
            PostFx::cinematic()
        } else {
            PostFx::default()
        }
    }
}

/// Marks a camera whose MSAA this module turned off for FXAA/SMAA.
#[derive(Component)]
pub struct PostFxMsaa;

pub struct PostFxPlugin {
    pub initial: PostFx,
}

impl PostFxPlugin {
    /// From the `--postfx` argument(s).
    pub fn from_cfg(cfg: &crate::app::LaunchConfig) -> PostFxPlugin {
        let (initial, unknown) = if cfg.postfx.is_empty() {
            PostFx::parse("bloom")
        } else {
            PostFx::parse(&cfg.postfx.join(","))
        };
        for u in unknown {
            warn!("--postfx: unknown effect `{u}`");
        }
        PostFxPlugin { initial }
    }
}

impl Plugin for PostFxPlugin {
    fn build(&self, app: &mut App) {
        // Only when there is a renderer (the windowless tests have none).
        if app.get_sub_app(bevy::render::RenderApp).is_some() && !app.is_plugin_added::<AutoExposurePlugin>() {
            app.add_plugins(AutoExposurePlugin);
        }
        app.add_plugins(crate::render::stored_blend::StoredBlendPlugin);
        app.insert_resource(self.initial.clone()).add_systems(
            Update,
            (cycle_preset, (apply, apply_background_look).after_weak(crate::render::profile::ProfileKey)).chain(),
        );
    }
}

/// F8: off, bloom, cinematic, off...
fn cycle_preset(keys: crate::shared::keys::FunctionKeys, mut fx: ResMut<PostFx>) {
    if keys.just_pressed(KeyCode::F8) {
        *fx = fx.next_preset();
        info!("post fx: {:?}", *fx);
    }
}

/// The sky camera's authored settings before entering the Stock look. Some secondary views
/// disable dithering themselves, so restore the camera's actual pair when changing looks.
#[derive(Component)]
struct BackgroundLook(Tonemapping, DebandDither);

pub(crate) fn stock_post(profile: Option<&crate::render::profile::RenderProfile>, effects: Option<&crate::render::profile::ProfileEffects>) -> bool {
    use crate::render::profile::{Effect, RenderProfile};
    matches!((profile, effects), (Some(p), Some(e)) if e.implementation(*p, Effect::Post) == RenderProfile::Stock)
}

type BackgroundSettings = (Entity, &'static Tonemapping, &'static DebandDither, Option<&'static BackgroundLook>);
type SkyCamera = (With<BackgroundCamera>, Without<StillCamera>);

fn apply_background_look(
    mut commands: Commands,
    profile: Option<Res<crate::render::profile::RenderProfile>>,
    effects: Option<Res<crate::render::profile::ProfileEffects>>,
    sky: Query<BackgroundSettings, SkyCamera>,
) {
    let stock = stock_post(profile.as_deref(), effects.as_deref());
    for (entity, tone, dither, previous) in &sky {
        // The sky and additive stars are drawn by their own camera. Use the same Stock colour transform
        // on this pass so unlit background texels keep their authored display colour.
        match (stock, previous) {
            (true, None) => {
                commands.entity(entity).try_insert((BackgroundLook(*tone, *dither), Tonemapping::None, DebandDither::Disabled));
            }
            (false, Some(previous)) => {
                commands.entity(entity).try_insert((previous.0, previous.1)).try_remove::<BackgroundLook>();
            }
            _ => {}
        }
    }
}

type NotBackground = (With<Camera3d>, Without<BackgroundCamera>, Without<StillCamera>);

/// Put the settings on the cameras: when they change, and on new cameras.
///
/// The commands are the `try_` kind: a camera can be despawned by another
/// system's commands in the same frame (the menu camera when a match
/// launches), and a plain `insert` on it would panic.
#[allow(clippy::too_many_arguments)]
pub fn apply(
    mut commands: Commands,
    fx: Res<PostFx>,
    cams: Query<(Entity, Has<crate::shared::camera::ActionCamera>), NotBackground>,
    added: Query<Entity, (Added<Camera3d>, NotBackground)>,
    marked: Query<(), With<PostFxMsaa>>,
    profile: Option<Res<crate::render::profile::RenderProfile>>,
    effects: Option<Res<crate::render::profile::ProfileEffects>>,
    quality: Option<Res<crate::render::quality::RenderQuality>>,
) {
    // Stock (RND-24): the original draws with no tonemapper unless one is asked for.
    let stock = stock_post(profile.as_deref(), effects.as_deref());
    let stock_changed = profile.as_ref().is_some_and(|p| p.is_changed()) || effects.as_ref().is_some_and(|e| e.is_changed());
    if !fx.is_changed() && added.is_empty() && !stock_changed {
        return;
    }
    for (e, action) in &cams {
        let mut cam = commands.entity(e);
        // The action view's small picture takes the tonemapper of the main view (so the same look
        // in every profile) and none of the other effects.
        if action {
            cam.try_insert(fx.tonemapping.unwrap_or(if stock { Tonemapping::None } else { Tonemapping::default() }));
            continue;
        }
        if fx.auto_exposure {
            cam.try_insert(AutoExposure::default());
        } else {
            cam.try_remove::<(AutoExposure, Hdr)>();
        }
        cam.try_insert(fx.tonemapping.unwrap_or(if stock { Tonemapping::None } else { Tonemapping::default() }));
        if fx.vignette {
            cam.try_insert(Vignette { intensity: fx.vignette_intensity, ..default() });
        } else {
            cam.try_remove::<Vignette>();
        }
        if fx.chromatic {
            cam.try_insert(ChromaticAberration { intensity: fx.chromatic_intensity, ..default() });
        } else {
            cam.try_remove::<ChromaticAberration>();
        }
        match fx.aa {
            Aa::Off => {
                cam.try_remove::<(Fxaa, Smaa)>();
            }
            Aa::Fxaa => {
                cam.try_remove::<Smaa>().try_insert(Fxaa::default());
            }
            Aa::Smaa => {
                cam.try_remove::<Fxaa>().try_insert(Smaa::default());
            }
        }
        // FXAA/SMAA replace MSAA; give it back afterwards.
        if fx.aa != Aa::Off {
            if !marked.contains(e) {
                cam.try_insert((PostFxMsaa, Msaa::Off));
            }
        } else if marked.contains(e) {
            let msaa = match quality.as_deref().map(|q| q.msaa) {
                Some(1) => Msaa::Off,
                Some(2) => Msaa::Sample2,
                Some(_) => Msaa::Sample4,
                None => Msaa::default(),
            };
            cam.try_remove::<PostFxMsaa>().try_insert(msaa);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::post_process::bloom::Bloom;

    fn app(fx: PostFx) -> (App, Entity, Entity) {
        let mut app = App::new();
        // A failed command is a failed test (the game itself logs it and carries on).
        app.set_error_handler(bevy::ecs::error::panic).add_plugins(PostFxPlugin { initial: fx });
        let main = app.world_mut().spawn(Camera3d::default()).id();
        let bg = app.world_mut().spawn((Camera3d::default(), BackgroundCamera)).id();
        app.update();
        (app, main, bg)
    }

    fn has<C: Component>(app: &App, e: Entity) -> bool {
        app.world().entity(e).contains::<C>()
    }

    #[test]
    fn the_action_view_cameras_get_no_post_effects_no_msaa_change_and_the_main_views_tonemapper() {
        use crate::render::profile::{ProfileEffects, RenderProfile};
        for profile in [RenderProfile::Stock, RenderProfile::Refit] {
            let mut app = App::new();
            app.set_error_handler(bevy::ecs::error::panic)
                .insert_resource(profile)
                .insert_resource({
                    let mut e = ProfileEffects::default();
                    e.register_stock(crate::render::profile::Effect::Post);
                    e
                })
                .add_plugins(PostFxPlugin { initial: PostFx::default() });
            let main = app.world_mut().spawn(Camera3d::default()).id();
            let scene = app.world_mut().spawn((Camera3d::default(), Msaa::Off, crate::shared::camera::ActionCamera)).id();
            let sky = app.world_mut().spawn((Camera3d::default(), Msaa::Off, Tonemapping::default(), DebandDither::Disabled, BackgroundCamera, crate::render::action_camera::ActionSky)).id();
            let sky_before = app.world().get::<Tonemapping>(sky).cloned();
            app.update();
            app.world_mut().insert_resource(PostFx { bloom: true, auto_exposure: true, aa: Aa::Smaa, vignette: true, ..default() });
            app.update();
            for e in [scene, sky] {
                assert!(!has::<Bloom>(&app, e) && !has::<AutoExposure>(&app, e) && !has::<Hdr>(&app, e) && !has::<Smaa>(&app, e) && !has::<Vignette>(&app, e));
                assert_eq!(app.world().get::<Msaa>(e), Some(&Msaa::Off));
            }
            // The scene camera draws with exactly the main camera's tonemapper: none in Stock.
            assert_eq!(app.world().get::<Tonemapping>(scene), app.world().get::<Tonemapping>(main), "{profile:?}");
            if profile == RenderProfile::Stock {
                assert_eq!(app.world().get::<Tonemapping>(scene), Some(&Tonemapping::None));
            }
            // The stock sky has no display transform. The other look keeps the camera's choice.
            if profile == RenderProfile::Stock {
                assert_eq!(app.world().get::<Tonemapping>(sky), Some(&Tonemapping::None));
                assert_eq!(app.world().get::<DebandDither>(sky), Some(&DebandDither::Disabled));
            } else {
                assert_eq!(app.world().get::<Tonemapping>(sky).cloned(), sky_before);
            }
            // A look switched at run time reaches the scene camera too.
            if profile == RenderProfile::Stock {
                app.insert_resource(RenderProfile::Refit);
                app.update();
                assert_eq!(app.world().get::<Tonemapping>(scene), app.world().get::<Tonemapping>(main));
                assert_ne!(app.world().get::<Tonemapping>(scene), Some(&Tonemapping::None));
                assert_eq!(app.world().get::<Tonemapping>(sky).cloned(), sky_before);
            }
        }
    }

    #[test]
    fn a_background_camera_added_after_the_scene_takes_the_stock_look_and_recovers_its_own_settings() {
        use crate::render::profile::{Effect, ProfileEffects, RenderProfile};

        let (mut app, _, _) = app(PostFx::default());
        let mut effects = ProfileEffects::default();
        effects.register_stock(Effect::Post);
        app.insert_resource(effects).insert_resource(RenderProfile::Stock);
        app.update();
        let camera = app.world_mut().spawn((Camera3d::default(), BackgroundCamera,
            Tonemapping::Reinhard, DebandDither::Enabled)).id();
        app.update();
        assert_eq!(app.world().get::<Tonemapping>(camera), Some(&Tonemapping::None));
        assert_eq!(app.world().get::<DebandDither>(camera), Some(&DebandDither::Disabled));
        app.insert_resource(RenderProfile::Refit);
        app.update();
        assert_eq!(app.world().get::<Tonemapping>(camera), Some(&Tonemapping::Reinhard));
        assert_eq!(app.world().get::<DebandDither>(camera), Some(&DebandDither::Enabled));
    }

    #[test]
    fn the_still_loading_camera_keeps_its_own_settings() {
        let (mut app, main, _) = app(PostFx::cinematic());
        let still = app.world_mut().spawn((Camera3d::default(), Tonemapping::None, StillCamera)).id();
        app.update();
        app.world_mut().resource_mut::<PostFx>().vignette = false;
        app.update();
        assert!(has::<Smaa>(&app, main));
        assert!(!has::<Vignette>(&app, still) && !has::<Smaa>(&app, still));
        assert_eq!(app.world().get::<Tonemapping>(still), Some(&Tonemapping::None));
    }

    #[test]
    fn game_starts_with_bloom_and_explicit_off_is_respected() {
        let mut config = crate::app::LaunchConfig::default();
        assert!(PostFxPlugin::from_cfg(&config).initial.bloom);
        config.postfx.push("off".into());
        assert!(!PostFxPlugin::from_cfg(&config).initial.bloom);
    }

    #[test]
    fn default_adds_nothing() {
        let (app, main, _) = app(PostFx::default());
        assert!(!has::<Bloom>(&app, main));
        assert!(!has::<Hdr>(&app, main));
        assert!(!has::<Smaa>(&app, main) && !has::<Fxaa>(&app, main));
        assert!(!has::<AutoExposure>(&app, main) && !has::<Vignette>(&app, main) && !has::<ChromaticAberration>(&app, main));
        assert!(!has::<PostFxMsaa>(&app, main));
        assert_eq!(app.world().get::<Tonemapping>(main), Some(&Tonemapping::default()));
    }

    #[test]
    fn toggling_adds_and_removes_exact_components() {
        let (mut app, main, bg) = app(PostFx::default());
        *app.world_mut().resource_mut::<PostFx>() = PostFx { bloom: true, aa: Aa::Smaa, vignette: true, tonemapping: Some(Tonemapping::AcesFitted), ..default() };
        app.update();
        assert!(!has::<Bloom>(&app, main) && !has::<Hdr>(&app, main), "the emissive mask uses its own pass without changing the camera's HDR mode");
        assert!(has::<Smaa>(&app, main) && !has::<Fxaa>(&app, main));
        assert!(has::<Vignette>(&app, main) && !has::<ChromaticAberration>(&app, main));
        assert_eq!(app.world().get::<Msaa>(main), Some(&Msaa::Off));
        assert_eq!(app.world().get::<Tonemapping>(main), Some(&Tonemapping::AcesFitted));
        assert!(!has::<Bloom>(&app, bg) && !has::<Smaa>(&app, bg), "the background camera is left alone");

        app.world_mut().resource_mut::<PostFx>().aa = Aa::Fxaa;
        app.update();
        assert!(has::<Fxaa>(&app, main) && !has::<Smaa>(&app, main));

        *app.world_mut().resource_mut::<PostFx>() = PostFx::default();
        app.update();
        assert!(!has::<Bloom>(&app, main) && !has::<Hdr>(&app, main) && !has::<Fxaa>(&app, main) && !has::<Vignette>(&app, main));
        assert!(!has::<PostFxMsaa>(&app, main));
        assert_eq!(app.world().get::<Msaa>(main), Some(&Msaa::default()));
        assert_eq!(app.world().get::<Tonemapping>(main), Some(&Tonemapping::default()));
    }

    #[test]
    fn leaving_post_aa_restores_quality_msaa() {
        let (mut app, main, _) = app(PostFx { aa: Aa::Smaa, ..default() });
        app.insert_resource(crate::render::quality::RenderQuality { msaa: 2, ..default() });
        app.world_mut().resource_mut::<PostFx>().aa = Aa::Off;
        app.update();
        assert_eq!(app.world().get::<Msaa>(main), Some(&Msaa::Sample2));
    }

    #[test]
    fn cameras_spawned_later_get_the_settings() {
        let (mut app, _, _) = app(PostFx { auto_exposure: true, ..default() });
        let late = app.world_mut().spawn(Camera3d::default()).id();
        app.update();
        assert!(has::<AutoExposure>(&app, late) && has::<Hdr>(&app, late));
        assert!(!has::<Bloom>(&app, late));
    }

    #[test]
    fn camera_despawned_in_the_same_frame_does_not_panic() {
        fn despawn_cams(mut commands: Commands, cams: Query<Entity, NotBackground>) {
            for e in &cams {
                commands.entity(e).despawn();
            }
        }
        let (mut app, main, _) = app(PostFx::cinematic());
        // No sync point between them: both command queues apply at the end
        // of the frame, the despawn first, as when a match launches.
        app.add_systems(Update, despawn_cams.before_ignore_deferred(apply));
        // A changed resource makes `apply` queue commands for every camera.
        app.world_mut().resource_mut::<PostFx>().aa = Aa::Fxaa;
        app.update();
        assert!(app.world().get_entity(main).is_err());
    }

    #[test]
    fn parse_and_presets() {
        let (fx, unknown) = PostFx::parse("bloom, smaa,wat");
        assert!(fx.bloom && fx.aa == Aa::Smaa);
        assert_eq!(unknown, ["wat"]);
        assert_eq!(PostFx::parse("").0, PostFx::default());
        let mut fx = PostFx::default();
        let mut seen = Vec::new();
        for _ in 0..3 {
            fx = fx.next_preset();
            seen.push(fx.clone());
        }
        assert_eq!(seen, [PostFx { bloom: true, ..default() }, PostFx::cinematic(), PostFx::default()]);
    }
}
