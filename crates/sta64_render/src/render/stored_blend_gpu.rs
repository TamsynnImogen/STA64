//! Headless GPU checks of the stored blending. Everything is authored: flat textures, flat plates, one UI panel.
//! Rule (measured on Armada II and the Roots engine): see-through drawings add and blend the frame's stored
//! numbers, each channel clipped at full on its own.
//! - Overlapping quads of every material that takes part (the shots', the hulls', the particles') give the sums the
//!   original engines give, also through each other, behind a solid plate and over an area that already clips.
//! - The shroud covers the glows of the sky behind it.
//! - What is solid comes out byte for byte as in a view that blends light.
//! - A HUD panel and an overlay bar hold the pixels they have without any glow, at render scale 100 and 50.
//!
//! Needs `STA64_GPU_TESTS=1` and a hardware adapter; skips otherwise. `STA64_GPU_OUT` keeps the frames.
use super::*;
use crate::render::fx::stock_shots::{ShotParams, StockShotMaterial, StockShotsMaterialPlugin};
use crate::render::hulls::{HullBlend, HullPart, HullPlugin};
use crate::render::render_scale::{CompositeCamera, RenderScalePlugin, SceneScaled, ui_camera};
use crate::render::sprites::facing::FacingMaterial;
use crate::render::stock::hulls::StockLight;
use crate::shared::settings::RenderScale;
use bevy::asset::RenderAssetUsages;
use bevy::camera::{RenderTarget, ScalingMode};
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::ecs::system::RunSystemOnce;
use bevy::render::RenderPlugin;
use bevy::render::render_resource::Extent3d;
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
use bevy::ui::UiTargetCamera;
use bevy::window::ExitCondition;
use std::sync::{Arc, Mutex};

const SIZE: u32 = 240;
/// The view is this many units wide and high.
const SPAN: f32 = 12.0;
/// The additive quads' colour (invented).
const GLOW: [u8; 3] = [60, 90, 120];
/// The blended quads' colour; their texture's alpha is [`HALF`].
const VEIL: [u8; 3] = [200, 200, 200];
const HALF: u8 = 128;
/// The unlit surface behind the lower row.
const GREY: [u8; 3] = [128, 128, 128];
/// The solid plate in front of the right half of every cell.
const PLATE: [u8; 3] = [40, 160, 90];
/// Cell centres: four columns, the upper row over black, the lower over grey.
const X: [f32; 4] = [-4.5, -1.5, 1.5, 4.5];
const Y: [f32; 2] = [3.0, -3.0];
/// The stored factor of the tinted glows, which fill the gap between the rows.
const TINT: [f32; 3] = [1.0, 0.5, 0.25];
/// Where they are: three of them on one place, over black.
const TINTED: Vec2 = Vec2::new(0.0, 0.0);

fn flat(colour: [u8; 3], alpha: u8) -> Image {
    let [r, g, b] = colour;
    Image::new_fill(Extent3d { width: 4, height: 4, depth_or_array_layers: 1 }, TextureDimension::D2, &[r, g, b, alpha], TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::RENDER_WORLD)
}

/// The colour drawn at world point `(x, y)`.
fn at(frame: &[u8], x: f32, y: f32) -> [u8; 3] {
    let px = |v: f32| ((v / SPAN + 0.5) * SIZE as f32) as u32;
    let i = ((px(-y) * SIZE + px(x)) * 4) as usize;
    [frame[i], frame[i + 1], frame[i + 2]]
}

#[track_caller]
fn assert_near(got: [u8; 3], want: [u8; 3], what: &str) {
    assert!(got.iter().zip(want).all(|(g, w)| g.abs_diff(w) <= 2), "{what}: drawn {got:?}, expected {want:?}");
}

/// Which material a see-through quad is made with.
#[derive(Clone, Copy, Debug)]
enum By {
    Shot,
    Hull,
    Particle,
}

/// An app with one camera looking along -z at [`SPAN`] units, drawing to an image through the render scale.
struct Rig {
    app: App,
    target: Handle<Image>,
    scene: Entity,
}

impl Rig {
    fn new(msaa: Msaa, stored: bool, scale: u8) -> Rig {
        let mut app = App::new();
        app.add_plugins(
            DefaultPlugins
                .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() })
                .set(RenderPlugin { synchronous_pipeline_compilation: true, ..default() })
                .disable::<bevy::winit::WinitPlugin>()
                .disable::<bevy::log::LogPlugin>(),
        );
        app.insert_resource(RenderScale::Percent(scale)).insert_resource(crate::render::profile::RenderProfile::Stock);
        app.add_plugins((StockShotsMaterialPlugin, HullPlugin, RenderScalePlugin, StoredBlendPlugin));
        crate::render::fog::add_material(&mut app);
        app.init_resource::<crate::render::profile::ProfileEffects>();
        app.world_mut().resource_mut::<crate::render::profile::ProfileEffects>().register_stock(crate::render::profile::Effect::Post);
        app.insert_resource(crate::render::quality::PerfSwitches { blend_light: !stored, ..default() });
        app.finish();
        app.cleanup();
        app.insert_resource(ClearColor(Color::BLACK));
        let mut img = Image::new_target_texture(SIZE, SIZE, TextureFormat::Rgba8UnormSrgb, None);
        img.asset_usage = RenderAssetUsages::RENDER_WORLD;
        let target = app.world_mut().resource_mut::<Assets<Image>>().add(img);
        let scene = app
            .world_mut()
            .spawn((
                Camera3d::default(),
                Tonemapping::None,
                RenderLayers::from_layers(&[0, OVERLAY_LAYER]),
                Projection::Orthographic(OrthographicProjection { scaling_mode: ScalingMode::Fixed { width: SPAN, height: SPAN }, ..OrthographicProjection::default_3d() }),
                SceneScaled { output: RenderTarget::from(target.clone()) },
                msaa,
                Transform::from_xyz(0.0, 0.0, 10.0).looking_at(Vec3::ZERO, Vec3::Y),
            ))
            .id();
        Rig { app, target, scene }
    }

    fn mesh(&mut self, size: Vec2) -> Handle<Mesh> {
        let mesh = Mesh::from(Rectangle::new(size.x, size.y)).with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, vec![[1.0f32; 4]; 4]);
        self.app.world_mut().resource_mut::<Assets<Mesh>>().add(mesh)
    }

    fn texture(&mut self, colour: [u8; 3], alpha: u8) -> Handle<Image> {
        self.app.world_mut().resource_mut::<Assets<Image>>().add(flat(colour, alpha))
    }

    /// A see-through quad: added, or blended by its texture's alpha.
    fn quad(&mut self, by: By, size: Vec2, at: Vec3, colour: [u8; 3], alpha: u8, blended: bool, tint: Vec3) -> Entity {
        let (mesh, texture) = (self.mesh(size), self.texture(colour, alpha));
        let w = self.app.world_mut();
        let alpha_mode = if blended { AlphaMode::Blend } else { AlphaMode::Add };
        let base = StandardMaterial { base_color_texture: Some(texture.clone()), alpha_mode, unlit: true, ..default() };
        let e = w.spawn((Mesh3d(mesh), Transform::from_translation(at))).id();
        match by {
            By::Shot => {
                let params = ShotParams { rect: Vec4::new(0.0, 0.0, 1.0, 1.0), flags: Vec4::new(0.0, 0.0, 0.0, if blended { 1.0 } else { 0.0 }), tint: tint.extend(1.0) };
                let m = w.resource_mut::<Assets<StockShotMaterial>>().add(StockShotMaterial { params, texture });
                w.entity_mut(e).insert(MeshMaterial3d(m));
            }
            By::Particle => {
                let m = w.resource_mut::<Assets<FacingMaterial>>().add(FacingMaterial { base, extension: default() });
                w.entity_mut(e).insert(MeshMaterial3d(m));
            }
            By::Hull => {
                let m = w.resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial { unlit: !blended, ..base });
                // Lighting model 0: flat, the texture's own colour.
                let light = StockLight { ambient: [0.0; 3], diffuse: [1.0; 3], specular: [0.0; 3], power: 1.0, model: 0 };
                w.entity_mut(e).insert((MeshMaterial3d(m), HullPart { stock: Some(light), blend: if blended { HullBlend::Alpha } else { HullBlend::Add }, ..default() }));
            }
        }
        e
    }

    fn solid(&mut self, size: Vec2, at: Vec3, colour: [u8; 3], alpha_mode: AlphaMode) -> Entity {
        let mesh = self.mesh(size);
        let [r, g, b] = colour;
        let w = self.app.world_mut();
        let m = w.resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial { base_color: Color::srgb_u8(r, g, b), unlit: true, alpha_mode, ..default() });
        w.spawn((Mesh3d(mesh), MeshMaterial3d(m), Transform::from_translation(at))).id()
    }

    /// The output's pixels, or `None` without a hardware adapter.
    fn shoot(mut self, name: &str) -> Option<Vec<u8>> {
        let app = &mut self.app;
        for _ in 0..12 {
            app.update();
        }
        let adapter = app
            .world()
            .get_resource::<bevy::render::renderer::RenderAdapterInfo>()
            .cloned()
            .or_else(|| app.get_sub_app(RenderApp).and_then(|r| r.world().get_resource::<bevy::render::renderer::RenderAdapterInfo>().cloned()))?;
        if crate::shared::adapter::is_software_adapter(adapter.device_type, &adapter.name) {
            eprintln!("SKIP: only a software adapter is available ({})", adapter.name);
            return None;
        }
        let out = Arc::new(Mutex::new(None::<Image>));
        let sink = Arc::clone(&out);
        app.world_mut().spawn(Screenshot::image(self.target.clone())).observe(move |shot: On<ScreenshotCaptured>| {
            *sink.lock().unwrap() = Some(shot.image.clone());
        });
        for _ in 0..60 {
            app.update();
            if out.lock().unwrap().is_some() {
                break;
            }
        }
        let data = out.lock().unwrap().clone().expect("a capture").data.expect("pixels");
        if let Ok(dir) = std::env::var("STA64_GPU_OUT") {
            let _ = std::fs::create_dir_all(&dir);
            let img = Image::new(Extent3d { width: SIZE, height: SIZE, depth_or_array_layers: 1 }, TextureDimension::D2, data.clone(), TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::default());
            if let Ok(d) = img.try_into_dynamic() {
                let _ = d.to_rgb8().save(format!("{dir}/stored-blend-{name}.png"));
            }
        }
        Some(data)
    }
}

/// The cells of glows and veils, each column's quads by `by` in turn.
fn frame(msaa: Msaa, stored: bool) -> Option<Vec<u8>> {
    let mut rig = Rig::new(msaa, stored, 100);
    let mut z = 0.0;
    let cell = Vec2::splat(2.6);
    let by = [By::Shot, By::Hull, By::Particle];
    let mut put = |x: f32, y: f32, glows: usize, veiled: bool| {
        for i in 0..glows {
            z += 0.01;
            // The additive texture's alpha is 0 where the material takes the colour whatever it holds.
            let by = by[i % 3];
            rig.quad(by, cell, Vec3::new(x, y, z), GLOW, if matches!(by, By::Particle) { 255 } else { 0 }, false, Vec3::ONE);
        }
        if veiled {
            // In front of the glows of its cell, so it is drawn after them.
            let by = by[(x > 0.0) as usize + (y > 0.0) as usize];
            rig.quad(by, cell, Vec3::new(x, y, 0.5), VEIL, HALF, true, Vec3::ONE);
        }
    };
    // Upper row, over black: one, two and three glows; two glows under a veil.
    put(X[0], Y[0], 1, false);
    put(X[1], Y[0], 2, false);
    put(X[2], Y[0], 3, false);
    put(X[3], Y[0], 2, true);
    // Lower row, over grey: one and three glows (over full); a veil alone (its right half over black); a glow under a
    // veil.
    put(X[0], Y[1], 1, false);
    put(X[1], Y[1], 3, true);
    put(X[2], Y[1], 0, true);
    put(X[3], Y[1], 1, true);
    // Three tinted glows on one place, over black (a shockwave ring is such a stack).
    for i in 0..3 {
        rig.quad(By::Shot, Vec2::new(4.0, 1.0), TINTED.extend(0.6 + 0.01 * i as f32), GLOW, 255, false, Vec3::from(TINT));
    }
    // The grey surface ends under the middle of the veil-only cell.
    rig.solid(Vec2::new(SPAN / 2.0 + X[2], 5.0), Vec3::new((X[2] - SPAN / 2.0) / 2.0, Y[1], -1.0), GREY, AlphaMode::Opaque);
    rig.solid(Vec2::new(3.0, 5.0), Vec3::new(X[3], Y[1], -1.0), GREY, AlphaMode::Opaque);
    for x in X {
        for y in Y {
            // The right third of each cell, in front of everything.
            rig.solid(Vec2::new(0.8, 2.6), Vec3::new(x + 0.9, y, 2.0), PLATE, AlphaMode::Opaque);
        }
    }
    rig.shoot(&format!("{}-msaa{}", if stored { "on" } else { "off" }, msaa.samples()))
}

/// The stored numbers of `under` seen through a veil of [`VEIL`] at [`HALF`].
fn veiled(under: [u8; 3]) -> [u8; 3] {
    let a = HALF as f32 / 255.0;
    [0, 1, 2].map(|i| (under[i] as f32 * (1.0 - a) + VEIL[i] as f32 * a).round() as u8)
}

fn check(msaa: Msaa) {
    let (Some(on), Some(off)) = (frame(msaa, true), frame(msaa, false)) else {
        eprintln!("SKIP: no hardware render adapter");
        return;
    };
    let n = msaa.samples();
    // The see-through part of a cell is left of its centre, the plate right of it.
    let glow = |f: &[u8], col: usize, row: usize| at(f, X[col] - 0.5, Y[row]);
    // In the stored blending: sums of the stored numbers, clipped per channel.
    assert_near(glow(&on, 0, 0), [60, 90, 120], &format!("msaa {n}: one glow on black"));
    assert_near(glow(&on, 1, 0), [120, 180, 240], &format!("msaa {n}: two glows on black"));
    assert_near(glow(&on, 2, 0), [180, 255, 255], &format!("msaa {n}: three glows on black"));
    assert_near(glow(&on, 0, 1), [188, 218, 248], &format!("msaa {n}: one glow on grey"));
    assert_near(glow(&on, 1, 1), veiled([255; 3]), &format!("msaa {n}: a veil over glows that clip at full on grey"));
    // A tint multiplies the stored numbers, and the stack adds the products: three times (60, 45, 30).
    assert_near(at(&on, TINTED.x, TINTED.y), [180, 135, 90], &format!("msaa {n}: three tinted glows on black"));
    // A veil blends the stored numbers behind it with its own.
    assert_near(glow(&on, 3, 0), veiled([120, 180, 240]), &format!("msaa {n}: a veil over two glows on black"));
    assert_near(glow(&on, 2, 1), veiled(GREY), &format!("msaa {n}: a veil over grey"));
    assert_near(at(&on, X[2] + 0.25, Y[1]), veiled([0; 3]), &format!("msaa {n}: a veil over black"));
    assert_near(glow(&on, 3, 1), veiled([188, 218, 248]), &format!("msaa {n}: a veil over a glow on grey"));
    // The scene's depth holds: the plate hides what is behind it.
    for (col, x) in X.into_iter().enumerate() {
        for (row, y) in Y.into_iter().enumerate() {
            assert_eq!(at(&on, x + 0.9, y), PLATE, "msaa {n}: the plate of cell {col},{row} hides the quads");
        }
    }
    // Control, a view that blends light: the same quads blend as light.
    assert_near(glow(&off, 0, 0), [60, 90, 120], &format!("msaa {n}, as light: one glow on black"));
    assert_near(glow(&off, 1, 0), [85, 125, 165], &format!("msaa {n}, as light: two glows on black"));
    // What no see-through quad touches is the same picture, byte for byte.
    let mut solid_pixels = 0;
    for py in 0..SIZE {
        for px in 0..SIZE {
            let (x, y) = ((px as f32 + 0.5) / SIZE as f32 * SPAN - SPAN / 2.0, SPAN / 2.0 - (py as f32 + 0.5) / SIZE as f32 * SPAN);
            // Outside every quad by a margin, or well inside a plate.
            let in_quad = X.iter().any(|cx| (x - cx).abs() < 1.4) && Y.iter().any(|cy| (y - cy).abs() < 1.4);
            let in_plate = X.iter().any(|cx| (x - cx - 0.9).abs() < 0.3) && Y.iter().any(|cy| (y - cy).abs() < 1.2);
            let in_strip = (x - TINTED.x).abs() < 2.2 && (y - TINTED.y).abs() < 0.7;
            if (in_quad && !in_plate) || in_strip {
                continue;
            }
            let i = ((py * SIZE + px) * 4) as usize;
            assert_eq!(on[i..i + 3], off[i..i + 3], "msaa {n}: solid pixel {px},{py} differs");
            solid_pixels += 1;
        }
    }
    assert!(solid_pixels > (SIZE * SIZE / 3) as usize, "the comparison covers the solid parts");
}

#[test]
fn overlapping_glows_add_their_stored_numbers() {
    if std::env::var("STA64_GPU_TESTS").as_deref() != Ok("1") {
        eprintln!("SKIP: set STA64_GPU_TESTS=1 to run the GPU test");
        return;
    }
    let _serial = sta_testkit::gpu_serial();
    check(Msaa::Off);
}

#[test]
fn and_under_multisampling() {
    if std::env::var("STA64_GPU_TESTS").as_deref() != Ok("1") {
        eprintln!("SKIP: set STA64_GPU_TESTS=1 to run the GPU test");
        return;
    }
    let _serial = sta_testkit::gpu_serial();
    check(Msaa::Sample4);
}

/// Where the UI panel and the overlay bar are: inside one bright glow.
const PANEL: [f32; 4] = [-5.0, 1.0, 4.0, 3.0];
const BAR: Vec2 = Vec2::new(1.0, -2.0);
const BAR_SIZE: Vec2 = Vec2::new(6.0, 1.0);

/// A view with a HUD panel, an overlay bar behind everything else and, if `glows`, three bright glows over both.
fn hud(msaa: Msaa, scale: u8, glows: bool) -> Option<Vec<u8>> {
    let mut rig = Rig::new(msaa, true, scale);
    // Solid ground under it all, so that both runs have the same scene.
    rig.solid(Vec2::splat(SPAN), Vec3::new(0.0, 0.0, -3.0), GREY, AlphaMode::Opaque);
    let bar = rig.solid(BAR_SIZE, BAR.extend(-1.0), PLATE, AlphaMode::Blend);
    rig.app.world_mut().entity_mut(bar).insert(RenderLayers::layer(OVERLAY_LAYER));
    if glows {
        for i in 0..3 {
            rig.quad(By::Shot, Vec2::splat(SPAN), Vec3::new(0.0, 0.0, 0.1 * i as f32), GLOW, 255, false, Vec3::ONE);
        }
    }
    // The composite camera, where the scale makes one, exists after the first frame.
    rig.app.update();
    let scene = rig.scene;
    let camera = rig.app.world_mut().run_system_once(move |c: Query<Entity, With<CompositeCamera>>| ui_camera(&c, scene)).unwrap();
    assert_eq!(camera != scene, scale != 100, "the HUD's camera at scale {scale}");
    let px = SIZE as f32 / SPAN;
    let [x, y, w, h] = PANEL;
    rig.app.world_mut().spawn((
        Node { position_type: PositionType::Absolute, left: px_of(x), top: px_of(-y - h), width: Val::Px(w * px), height: Val::Px(h * px), ..default() },
        BackgroundColor(Color::srgb_u8(30, 60, 200)),
        UiTargetCamera(camera),
    ));
    rig.shoot(&format!("hud-{}-msaa{}-scale{scale}", if glows { "glows" } else { "plain" }, msaa.samples()))
}

/// A world coordinate as a distance from the picture's edge.
fn px_of(v: f32) -> Val {
    Val::Px((v / SPAN + 0.5) * SIZE as f32)
}

#[test]
fn the_hud_and_the_overlays_lie_over_the_glows() {
    if std::env::var("STA64_GPU_TESTS").as_deref() != Ok("1") {
        eprintln!("SKIP: set STA64_GPU_TESTS=1 to run the GPU test");
        return;
    }
    let _serial = sta_testkit::gpu_serial();
    for (msaa, scale) in [(Msaa::Off, 100), (Msaa::Sample4, 100), (Msaa::Off, 50), (Msaa::Sample4, 50)] {
        let (Some(with), Some(without)) = (hud(msaa, scale, true), hud(msaa, scale, false)) else {
            eprintln!("SKIP: no hardware render adapter");
            return;
        };
        let what = format!("msaa {}, scale {scale}", msaa.samples());
        assert_near(at(&with, 5.0, 5.0), [255; 3], &format!("{what}: the glows are there"));
        assert_near(at(&without, 5.0, 5.0), GREY, &format!("{what}: and not in the other run"));
        let inside = |x: f32, y: f32| {
            // The bar's edge is a mixed pixel at half scale: a margin of two of its pixels.
            let edge = if scale == 100 { 0.0 } else { 0.2 };
            let bar = (x - BAR.x).abs() < BAR_SIZE.x / 2.0 - edge && (y - BAR.y).abs() < BAR_SIZE.y / 2.0 - edge;
            let [px, py, w, h] = PANEL;
            bar || (x > px && x < px + w && y > py && y < py + h)
        };
        let mut seen = 0;
        for py in 0..SIZE {
            for px in 0..SIZE {
                let (x, y) = ((px as f32 + 0.5) / SIZE as f32 * SPAN - SPAN / 2.0, SPAN / 2.0 - (py as f32 + 0.5) / SIZE as f32 * SPAN);
                if inside(x, y) {
                    let i = ((py * SIZE + px) * 4) as usize;
                    assert_eq!(with[i..i + 3], without[i..i + 3], "{what}: pixel {px},{py} of the panel or the bar");
                    seen += 1;
                }
            }
        }
        assert!(seen > 6000, "{what}: {seen} pixels compared");
    }
}

/// The shroud lies over the glows of the sky, which its camera draws before it: both blend stored numbers, so the
/// layer's place in the order still counts.
#[test]
fn the_shroud_covers_the_skys_glows() {
    if std::env::var("STA64_GPU_TESTS").as_deref() != Ok("1") {
        eprintln!("SKIP: set STA64_GPU_TESTS=1 to run the GPU test");
        return;
    }
    let _serial = sta_testkit::gpu_serial();
    use crate::render::fog::{FogMaterial, FogParams, SHROUD_SORT};
    let mut rig = Rig::new(Msaa::Off, true, 100);
    rig.quad(By::Particle, Vec2::splat(SPAN), Vec3::new(0.0, 0.0, -1.0), GLOW, 255, false, Vec3::ONE);
    let (mask, pattern, mesh) = (rig.texture([255; 3], 255), rig.texture(PLATE, 255), rig.mesh(Vec2::new(SPAN / 2.0, SPAN)));
    let mut layer = |x: f32, opacity: f32| {
        let params = FogParams { tint: Vec4::new(1.0, 1.0, 1.0, opacity), pat: Vec4::new(1.0, 1.0, 0.0, 0.0), edge: Vec4::new(0.5, 0.1, 0.0, 1.0) };
        let w = rig.app.world_mut();
        let m = w.resource_mut::<Assets<FogMaterial>>().add(FogMaterial { params, mask: mask.clone(), pattern: pattern.clone(), bias: SHROUD_SORT });
        w.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(m), Transform::from_xyz(x, 0.0, 0.0)));
    };
    layer(-SPAN / 4.0, 1.0);
    layer(SPAN / 4.0, 0.5);
    let Some(f) = rig.shoot("shroud") else { return };
    assert_near(at(&f, -3.0, 0.0), PLATE, "a layer that covers");
    assert_near(at(&f, 3.0, 0.0), [0, 1, 2].map(|i| (PLATE[i] / 2) + GLOW[i] / 2), "one at half its opacity");
}
