//! Optional offscreen checks with `STA64_GPU_TESTS=1`. An authored sphere uses the planet material, the real
//! `update` system and one light. The out-of-sight test (#1146) uses a hardware adapter. The camera test (#1604)
//! also runs on a software adapter. `STA64_GPU_OUT` keeps results outside the repository.
use super::*;
use bevy::asset::RenderAssetUsages;
use bevy::camera::RenderTarget;
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::render::RenderPlugin;
use bevy::render::render_resource::TextureFormat;
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
use bevy::window::ExitCondition;
use std::sync::{Arc, Mutex};

const SIZE: u32 = 96;

fn shoot(app: &mut App, target: &Handle<Image>) -> image::RgbaImage {
    let out = Arc::new(Mutex::new(None::<Image>));
    let sink = Arc::clone(&out);
    app.world_mut().spawn(Screenshot::image(target.clone())).observe(move |shot: On<ScreenshotCaptured>| {
        *sink.lock().unwrap() = Some(shot.image.clone());
    });
    for _ in 0..240 {
        app.update();
        if out.lock().unwrap().is_some() {
            break;
        }
    }
    let image = out.lock().unwrap().clone().expect("a capture");
    image.try_into_dynamic().unwrap().to_rgba8()
}

/// The planet's frame, or `None` without a hardware adapter.
fn frame(profile: RenderProfile, out_of_sight: bool) -> Option<image::RgbaImage> {
    frame_with(profile, out_of_sight, false, Tonemapping::None, true)
}

/// `fogged`: the planet in sight with the fog layer drawn over it as the scene camera drew it before #1145 (a quad
/// in front of the planet, the layer's own shader and opacity, an authored dark art colour, every cell unseen): the
/// look the out-of-sight copy replaces.
/// `tonemapping`: the camera's (the Refit look's real one is `Tonemapping::default()`, as `post.rs` gives it);
/// `gated`: the planet is under a gate (false: no gate at all, as before this change).
fn frame_with(profile: RenderProfile, out_of_sight: bool, fogged: bool, tonemapping: Tonemapping, gated: bool) -> Option<image::RgbaImage> {
    frame_with_main_eye(profile, out_of_sight, fogged, tonemapping, gated, None)
}

/// With a separate main eye, capture the action camera while both views draw the planet.
fn frame_with_main_eye(
    profile: RenderProfile,
    out_of_sight: bool,
    fogged: bool,
    tonemapping: Tonemapping,
    gated: bool,
    main_eye: Option<Vec3>,
) -> Option<image::RgbaImage> {
    fixture(profile, out_of_sight, fogged, tonemapping, gated, main_eye, None)
}

/// What a test does with the fixture's app before the frame is taken: the look, the camera's target and the sphere's material.
type Checks = fn(&mut App, RenderProfile, &Handle<Image>, &Handle<PlanetMaterial>);

fn fixture(profile: RenderProfile, out_of_sight: bool, fogged: bool, tonemapping: Tonemapping,
    gated: bool, main_eye: Option<Vec3>, checks: Option<Checks>) -> Option<image::RgbaImage> {
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() })
            .set(RenderPlugin { synchronous_pipeline_compilation: true, ..default() })
            .disable::<bevy::winit::WinitPlugin>(),
    );
    embedded_asset!(app, "planet.wesl");
    app.add_plugins(MaterialPlugin::<PlanetMaterial>::default());
    if fogged {
        embedded_asset!(app, "fog.wesl");
        app.add_plugins(MaterialPlugin::<crate::render::fog::FogMaterial>::default());
    }
    let mut effects = ProfileEffects::default();
    effects.register_stock(Effect::Scenery);
    app.insert_resource(effects)
        .insert_resource(profile)
        .insert_resource(ClearColor(Color::BLACK))
        .insert_resource(crate::clock::AnimClock::new(crate::clock::ClockMode::Wall, 1))
        .add_systems(Update, update);
    let mut image = Image::new_target_texture(SIZE, SIZE, TextureFormat::Rgba8UnormSrgb, None);
    image.asset_usage = RenderAssetUsages::RENDER_WORLD;
    let target = app.world_mut().resource_mut::<Assets<Image>>().add(image);
    let captured = app.world_mut().spawn((
        Camera3d::default(),
        RenderTarget::from(target.clone()),
        Msaa::Off,
        tonemapping,
        Transform::from_xyz(0.0, 0.0, 6.0).looking_at(Vec3::ZERO, Vec3::Y),
    )).id();
    if let Some(eye) = main_eye {
        app.world_mut().entity_mut(captured).insert(crate::shared::camera::ActionCamera);
        let target = app.world_mut().resource_mut::<Assets<Image>>().add(
            Image::new_target_texture(SIZE, SIZE, TextureFormat::Rgba8UnormSrgb, None),
        );
        app.world_mut().spawn((
            Camera3d::default(),
            Camera { order: -1, ..default() },
            RenderTarget::from(target),
            Msaa::Off,
            tonemapping,
            Transform::from_translation(eye).looking_at(Vec3::ZERO, Vec3::Y),
        ));
    }
    app.world_mut().spawn((DirectionalLight { illuminance: 6000.0, shadow_maps_enabled: false, ..default() }, Transform::IDENTITY.looking_to(Vec3::NEG_Z, Vec3::Y)));
    let params = if main_eye.is_some() {
        // A visible haze makes the fixture eye-dependent. Keep the ground below saturation so a
        // view direction that puts the haze at the centre of the disc changes the image.
        PlanetParams {
            mat_diffuse: Vec4::splat(0.35),
            haze: Vec4::new(0.22, 0.38, 0.56, 1.6),
            ..base_params()
        }
    } else {
        base_params()
    };
    let material = app.world_mut().resource_mut::<Assets<PlanetMaterial>>().add(PlanetMaterial {
        params,
        texture: None,
        albedo: None,
        relief: None,
        clouds: None,
        city: None,
        bump: None, light: None, emission: None, specular: None,
        alpha: AlphaMode::Opaque,
    });
    let mesh = app.world_mut().resource_mut::<Assets<Mesh>>().add(Sphere::new(1.0).mesh().ico(4).unwrap());
    let gate = app.world_mut().spawn((Transform::IDENTITY, Visibility::Inherited)).id();
    if out_of_sight {
        app.world_mut().entity_mut(gate).insert(crate::render::fog_objects::OutOfSight);
    }
    app.world_mut().spawn((
        Mesh3d(mesh),
        MeshMaterial3d(material.clone()),
        Transform::IDENTITY,
        PlanetBody { materials: vec![material.clone()], ground: vec![], shell: None, ground_name: String::new(), atmo_name: String::new(), applied: None, radius: 1.0 },
    ));
    if gated {
        let body = app.world_mut().query_filtered::<Entity, With<PlanetBody>>().single(app.world()).unwrap();
        app.world_mut().entity_mut(body).insert(ChildOf(gate));
    }
    if fogged {
        use crate::render::fog::{FogGrid, FogMaterial, Layer, mask_image, params, pattern_image};
        let grid = FogGrid::new([-10.0, -10.0], [10.0, 10.0]);
        let (art, size) = pattern_image(None, "none", [10, 10, 10]);
        let (mask, art) = {
            let mut images = app.world_mut().resource_mut::<Assets<Image>>();
            (images.add(mask_image(&grid, Layer::Fog)), images.add(art))
        };
        let material = app.world_mut().resource_mut::<Assets<FogMaterial>>().add(FogMaterial { params: params(Layer::Fog, &grid, size), mask, pattern: art, bias: 1.0e6 });
        let quad = app.world_mut().resource_mut::<Assets<Mesh>>().add(Rectangle::new(40.0, 40.0));
        app.world_mut().spawn((Mesh3d(quad), MeshMaterial3d(material), Transform::from_xyz(0.0, 0.0, 3.0)));
    }
    app.finish();
    app.cleanup();
    for _ in 0..12 {
        app.update();
    }
    let adapter = app
        .world()
        .get_resource::<bevy::render::renderer::RenderAdapterInfo>()
        .cloned()
        .or_else(|| app.get_sub_app(bevy::render::RenderApp).and_then(|r| r.world().get_resource::<bevy::render::renderer::RenderAdapterInfo>().cloned()))?;
    if main_eye.is_none() && crate::shared::adapter::is_software_adapter(adapter.device_type, &adapter.name) {
        eprintln!("SKIP: only a software adapter is available ({})", adapter.name);
        return None;
    }
    eprintln!("adapter: {} ({:?})", adapter.name, adapter.device_type);
    if let Some(checks) = checks {
        checks(&mut app, profile, &target, &material);
    }
    let img = shoot(&mut app, &target);
    if let Ok(dir) = std::env::var("STA64_GPU_OUT") {
        std::fs::create_dir_all(&dir).unwrap();
        let name = if let Some(eye) = main_eye {
            if eye.z > 0.0 { "main-eye-front" } else { "main-eye-back" }
        } else if fogged {
            "fogged"
        } else if out_of_sight {
            "out"
        } else if gated {
            "in"
        } else {
            "ungated"
        };
        img.save(std::path::Path::new(&dir).join(format!("planet-{profile:?}-{tonemapping:?}-{name}.png"))).unwrap();
    }
    Some(img)
}

/// The mean of the red, green and blue values over the middle of the frame, where the planet is.
fn mean(img: &image::RgbaImage) -> f32 {
    let (lo, hi) = (SIZE / 3, SIZE * 2 / 3);
    let mut sum = 0.0;
    for y in lo..hi {
        for x in lo..hi {
            let p = img.get_pixel(x, y).0;
            sum += f32::from(p[0]) + f32::from(p[1]) + f32::from(p[2]);
        }
    }
    sum / (3.0 * ((hi - lo) * (hi - lo)) as f32)
}

#[test]
fn refit_planet_in_the_action_view_uses_that_views_eye() {
    if std::env::var("STA64_GPU_TESTS").as_deref() != Ok("1") {
        eprintln!("SKIP: set STA64_GPU_TESTS=1");
        return;
    }
    let _serial = sta_testkit::gpu_serial();
    let render = |eye| {
        frame_with_main_eye(RenderProfile::Refit, false, false, Tonemapping::None, true, Some(eye))
            .expect("an offscreen adapter for the action view")
    };
    let front = render(Vec3::Z * 6.0);
    let back = render(Vec3::NEG_Z * 6.0);
    assert!(mean(&front) > 20.0, "the captured view sees the lit planet");
    let changed = front.pixels().zip(back.pixels()).filter(|(a, b)| a != b).count();
    assert_eq!(changed, 0, "the other camera must leave lighting in the captured view unchanged");
}

#[test]
fn a_planet_out_of_sight_is_dimmer_than_in_sight_on_gpu() {
    if std::env::var("STA64_GPU_TESTS").as_deref() != Ok("1") {
        eprintln!("SKIP: set STA64_GPU_TESTS=1");
        return;
    }
    let _serial = sta_testkit::gpu_serial();
    for profile in [RenderProfile::Stock, RenderProfile::Refit] {
        let Some(live) = frame(profile, false) else { return };
        let Some(ghost) = frame(profile, true) else { return };
        let (l, g) = (mean(&live), mean(&ghost));
        eprintln!("{profile:?}: in sight {l:.2}, out of sight {g:.2}, ratio {:.3}", g / l);
        assert!(l > 20.0, "the planet is lit in sight: {l}");
        let ratio = g / l;
        // The factor is on the linear output so that the displayed values fall to the measured fraction (0.20):
        // read back from the 8-bit frame within a few hundredths (the mean over the disc's shading).
        let want = crate::render::fog_objects::ghost::PLANET;
        assert!((ratio - want).abs() < 0.06, "out of sight is the measured fraction of in sight: {ratio} against {want}");
        // What the fog layer made of the same planet (an authored dark art colour): STA64's own measurement of how
        // far the new look is from the old one.
        let Some(fogged) = frame_with(profile, false, true, Tonemapping::None, true) else { return };
        let f = mean(&fogged);
        eprintln!("{profile:?}: fogged (the old look, authored art) {f:.2}, ratio to in sight {:.3}; out-of-sight copy {g:.2}", f / l);
        assert!(f < l, "the fog layer dimmed the planet");
        // In sight is unchanged: the same frame as with no gate at all (what was drawn before this change).
        let Some(ungated) = frame_with(profile, false, false, Tonemapping::None, false) else { return };
        assert!((mean(&ungated) - l).abs() < 0.01, "{profile:?}: in sight is as before: {} against {l}", mean(&ungated));
        assert_eq!(ungated.as_raw(), live.as_raw(), "{profile:?}: in sight, every pixel as before");
        // The tone mapper the Refit look really has (`Tonemapping::default()`): in sight unchanged, out of sight
        // dimmer; the displayed ratio is reported (the mapper is not linear, so it is not the Stock look's 0.20).
        if profile == RenderProfile::Refit {
            let tm = Tonemapping::default();
            let Some(live_tm) = frame_with(profile, false, false, tm, true) else { return };
            let Some(ungated_tm) = frame_with(profile, false, false, tm, false) else { return };
            let Some(ghost_tm) = frame_with(profile, true, false, tm, true) else { return };
            assert_eq!(live_tm.as_raw(), ungated_tm.as_raw(), "Refit with its tone mapper: in sight, every pixel as before");
            let (a, b) = (mean(&live_tm), mean(&ghost_tm));
            eprintln!("Refit with the tone mapper: in sight {a:.2}, out of sight {b:.2}, ratio {:.3}", b / a);
            assert!(b < a * 0.6, "out of sight is dimmer in the tone-mapped look: {b} against {a}");
        }
    }
}

/// Each stage is toggled against the same textured sphere, camera and key.
fn check_ground_maps(app: &mut App, profile: RenderProfile, target: &Handle<Image>, handle: &Handle<PlanetMaterial>) {
    let mut images = app.world_mut().resource_mut::<Assets<Image>>();
    let mut solid = |rgba: [u8; 4], srgb| {
        let px = sta_assets::Rgba { width: 2, height: 2, has_alpha: false, pixels: rgba.repeat(4) };
        images.add(crate::render::textures::upload(&[px], srgb))
    };
    let handles = [
        solid([100, 100, 100, 255], true), solid([223, 128, 210, 255], false),
        solid([80, 80, 80, 255], true), solid([190, 20, 0, 255], true), solid([255, 255, 255, 255], true),
    ].map(Some);
    {
        let mut mat = app.world_mut().resource_mut::<Assets<PlanetMaterial>>();
        let mut m = mat.get_mut(handle).unwrap();
        [m.texture, m.bump, m.light, m.emission, m.specular] = handles;
    }
    let capture = |app: &mut App, name: &str, flags: Vec4, glow: f32| {
        {
            let mut mat = app.world_mut().resource_mut::<Assets<PlanetMaterial>>();
            let params = &mut mat.get_mut(handle).unwrap().params;
            params.ground_maps = flags;
            params.ground_glow = Vec4::new(glow, 0.0, 0.0, 0.0);
        }
        for _ in 0..6 { app.update(); }
        let image = shoot(app, target);
        if let Ok(dir) = std::env::var("STA64_GPU_OUT") {
            std::fs::create_dir_all(&dir).unwrap();
            image.save(std::path::Path::new(&dir).join(format!("ground-{profile:?}-{name}.png"))).unwrap();
        }
        image
    };
    let base = capture(app, "base", Vec4::ZERO, 0.0);
    let bump = capture(app, "bump", Vec4::X, 0.0);
    assert!(base.pixels().zip(bump.pixels()).filter(|(a,b)| a != b).count() > 100);
    assert!(mean(&capture(app, "light", Vec4::Y, 0.0)) < mean(&base) - 5.0);
    assert!(mean(&capture(app, "emission", Vec4::Z, 0.0)) > mean(&base) + 5.0);
    assert!(mean(&capture(app, "specular", Vec4::W, 0.0)) > mean(&base));
    assert_eq!(base, capture(app, "restored", Vec4::ZERO, 0.0));

    // The alpha glow (STA64_groundAlphaGlow): the same texture with alpha 0, one half and 1, the light turned to the
    // far side so the camera sees the unlit hemisphere. The alpha is the share of the texture shown unlit.
    let alpha_textures = [0u8, 128, 255].map(|a| {
        let px = sta_assets::Rgba { width: 2, height: 2, has_alpha: true, pixels: [100, 100, 100, a].repeat(4) };
        app.world_mut().resource_mut::<Assets<Image>>().add(crate::render::textures::upload(&[px], true))
    });
    let set_texture = |app: &mut App, t: &Handle<Image>| {
        app.world_mut().resource_mut::<Assets<PlanetMaterial>>().get_mut(handle).unwrap().texture = Some(t.clone());
    };
    let lit_side = |app: &mut App| {
        let mut q = app.world_mut().query_filtered::<&mut Transform, With<DirectionalLight>>();
        for mut t in q.iter_mut(app.world_mut()) { *t = Transform::IDENTITY.looking_to(Vec3::Z, Vec3::Y); }
    };
    // By day the glow with alpha 0 is the ordinary frame, whatever the texture's alpha.
    set_texture(app, &alpha_textures[0]);
    let day_off = capture(app, "alpha-day-off", Vec4::ZERO, 0.0);
    assert_eq!(day_off, capture(app, "alpha-day-0", Vec4::ZERO, 1.0), "alpha 0 is lit as always");
    lit_side(app);
    let night_off = capture(app, "alpha-night-off", Vec4::ZERO, 0.0);
    assert!(mean(&night_off) < mean(&day_off) - 5.0, "the camera now sees the unlit side");
    let night: Vec<_> = alpha_textures.iter().enumerate().map(|(i, t)| { set_texture(app, t); capture(app, &format!("alpha-night-{i}"), Vec4::ZERO, 1.0) }).collect();
    assert_eq!(night[0], night_off, "alpha 0: nothing glows");
    assert!(mean(&night[1]) > mean(&night[0]) + 5.0 && mean(&night[2]) > mean(&night[1]) + 5.0, "more alpha, more glow: {} {} {}", mean(&night[0]), mean(&night[1]), mean(&night[2]));
    // With the key off the texture's alpha changes nothing.
    set_texture(app, &alpha_textures[2]);
    let key_off = capture(app, "alpha-night-key-off", Vec4::ZERO, 0.0);
    assert_eq!(night_off, key_off, "key off: as before");
    // The light map acts on the lit part only; the emission adds on top of the glow.
    let glow = capture(app, "alpha-night-full", Vec4::ZERO, 1.0);
    assert_eq!(glow, capture(app, "alpha-night-light", Vec4::Y, 1.0), "the light map leaves the self-lit part alone");
    assert!(mean(&capture(app, "alpha-night-emission", Vec4::Z, 1.0)) > mean(&glow) + 5.0, "the emission adds to the glow");
}

#[test]
fn each_optional_ground_map_changes_the_lit_disc() {
    if std::env::var("STA64_GPU_TESTS").as_deref() != Ok("1") { return; }
    let _serial = sta_testkit::gpu_serial();
    for profile in [RenderProfile::Stock, RenderProfile::Refit] {
        let _ = fixture(profile, false, false, Tonemapping::None, true, None, Some(check_ground_maps));
    }
}

/// As the map draws: the planet's camera draws over the picture of a background camera on the same target. A planet
/// whose texture has alpha 0 hides that picture in both looks: the ground with the alpha glow off and on, and a cloud
/// shell that has no ground under it. The same shell over a ground (blended) does not.
fn check_opaque_over_a_backdrop(app: &mut App, profile: RenderProfile, target: &Handle<Image>, handle: &Handle<PlanetMaterial>) {
    let clear = [0u8, 255].map(|a| {
        let px = sta_assets::Rgba { width: 2, height: 2, has_alpha: true, pixels: [100, 100, 100, a].repeat(4) };
        app.world_mut().resource_mut::<Assets<Image>>().add(crate::render::textures::upload(&[px], true))
    });
    let mut cameras = app.world_mut().query::<&mut Camera>();
    let mut camera = cameras.single_mut(app.world_mut()).unwrap();
    camera.order = 1;
    camera.clear_color = bevy::camera::ClearColorConfig::None;
    app.world_mut().spawn((
        Camera3d::default(),
        Camera { order: 0, clear_color: bevy::camera::ClearColorConfig::Custom(Color::srgb(1.0, 0.0, 1.0)), ..default() },
        RenderTarget::from(target.clone()),
        Msaa::Off,
        Tonemapping::None,
        bevy::camera::visibility::RenderLayers::layer(1),
    ));
    // The colour in the middle of the disc. `layer`: 0 the ground, 1 the cloud shell (`mode.x` and `mode.z`).
    // `missing`: the shell's texture was not found (`mode.w`).
    let mut middle = |layer: f32, glow: f32, alpha: AlphaMode, texture: &Handle<Image>, missing: bool| {
        {
            let mut materials = app.world_mut().resource_mut::<Assets<PlanetMaterial>>();
            let mut m = materials.get_mut(handle).unwrap();
            m.params.mode = Vec4::new(layer, 0.0, layer, missing as u8 as f32);
            m.params.ground_glow.x = glow;
            m.alpha = alpha;
            m.texture = Some(texture.clone());
        }
        for _ in 0..6 { app.update(); }
        let img = shoot(app, target);
        assert_eq!(img.get_pixel(2, 2).0[..3], [255, 0, 255], "the backdrop is drawn round the planet");
        let p = img.get_pixel(SIZE / 2, SIZE / 2).0;
        [p[0], p[1], p[2]]
    };
    let [none, full] = &clear;
    for (what, layer, glow) in [("ground, glow off", 0.0, 0.0), ("ground, glow on", 0.0, 1.0), ("shell alone", 1.0, 0.0)] {
        // A grey planet: red and green alike. The backdrop has no green.
        let [r, g, _] = middle(layer, glow, AlphaMode::Opaque, none, false);
        assert!(g > 20 && r.abs_diff(g) < 40, "{profile:?}, {what}: the backdrop shows through ({r} {g})");
    }
    assert_eq!(middle(0.0, 0.0, AlphaMode::Opaque, none, false), middle(0.0, 0.0, AlphaMode::Opaque, full, false), "{profile:?}: the ground's alpha changes nothing");
    let [r, g, _] = middle(1.0, 0.0, AlphaMode::Blend, none, false);
    assert!(r > 200 && g < 60, "{profile:?}: clouds over a ground still blend ({r} {g})");
    if profile == RenderProfile::Stock {
        assert_eq!(middle(1.0, 0.0, AlphaMode::Opaque, none, true), [255, 0, 255], "a shell alone whose texture is missing is not drawn");
    }
}

#[test]
fn an_opaque_planet_layer_hides_the_backdrop_whatever_its_texture_alpha() {
    if std::env::var("STA64_GPU_TESTS").as_deref() != Ok("1") {
        eprintln!("SKIP: set STA64_GPU_TESTS=1");
        return;
    }
    let _serial = sta_testkit::gpu_serial();
    for profile in [RenderProfile::Stock, RenderProfile::Refit] {
        let _ = fixture(profile, false, false, Tonemapping::None, true, None, Some(check_opaque_over_a_backdrop));
    }
}
