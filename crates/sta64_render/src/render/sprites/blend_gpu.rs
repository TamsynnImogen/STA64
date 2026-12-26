//! Headless GPU check of how sprite nodes and particles blend, through the game's own spawning, texture loading,
//! animation and fades. Everything is authored: one flat picture with alpha 64 and one with alpha 77, over black.
//! Rule (measured on Armada I, Armada II and the Roots engine): `additive` adds the picture's whole colour whatever its
//! alpha holds, `alpha` blends by it, `translucent` blends at a fixed half; particles blend as sprites do. A fade dims
//! an additive sprite's colour (that a cloak does so by scaling its light is STA64's own rule, not measured).
//! Needs `STA64_GPU_TESTS=1` and a hardware adapter; skips otherwise. `STA64_GPU_OUT` keeps the frame.
use super::*;
use super::material::SpriteMaterialPlugin;
use crate::clock::{AnimClock, ClockMode};
use crate::render::fx::specials::{UnitFade, apply_fade};
use crate::render::model_scene::{DamageNodes, SpawnCtx};
use crate::render::particles;
use crate::render::textures::{LoaderParams, TextureCache};
use crate::shared::mounted::Mounted;
use bevy::camera::{RenderTarget, ScalingMode};
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::render::RenderPlugin;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
use bevy::window::ExitCondition;
use sta_assets::a2fmt::Matrix34;
use sta_assets::model::{Model, Node as ModelNode, NodeKind, SourceFormat};
use std::sync::Mutex;

const SIZE: u32 = 160;
/// The view is this many units wide and high.
const SPAN: f32 = 16.0;
/// The pictures' colour (invented).
const COLOUR: [u8; 3] = [60, 90, 120];

const TABLE: &[u8] = b"sprite_table\n@referenceWidth=4\n@referenceHeight=4\n\
@tmaterial=additive\nadd clear 0 0 4 4\n\
@tmaterial=alpha\nblend clear 0 0 4 4\nfaint faint 0 0 4 4\n\
@tmaterial=translucent\nhalf clear 0 0 4 4\n\
@sprite_node addnode add const (1,1) (1,1,1) billboard\n\
@sprite_node blendnode blend const (1,1) (1,1,1) billboard\n\
@sprite_node halfnode half const (1,1) (1,1,1) billboard\n\
@sprite_node faintnode faint const (1,1) (1,1,1) billboard\n\
@emitter addcloud\ntype=cloud\nsprite=addnode\nlifespan=1000\nparticle_count=1\ncloud_radius=1\nvelocity=0\n@end_emitter\n\
@emitter faintcloud\ntype=cloud\nsprite=faintnode\nlifespan=1000\nparticle_count=1\ncloud_radius=1\nvelocity=0\n@end_emitter\n";

/// What stands at a place: a model of one node.
#[derive(Clone, Copy)]
enum What {
    Sprite(&'static str),
    /// The same with a [`SpriteFade`] of a half.
    Dimmed(&'static str),
    /// The same under a unit at half opacity.
    Cloaking(&'static str),
    Cloud(&'static str),
}

const SCENE: [(f32, f32, What); 7] = [
    (-6.0, 4.0, What::Sprite("addnode")),
    (-2.0, 4.0, What::Sprite("blendnode")),
    (2.0, 4.0, What::Sprite("halfnode")),
    (-6.0, -4.0, What::Dimmed("addnode")),
    (-2.0, -4.0, What::Cloaking("addnode")),
    (2.0, -4.0, What::Cloud("addcloud")),
    (6.0, -4.0, What::Cloud("faintcloud")),
];

fn spawn(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    tables: Res<SpriteTables>,
    mut loader: LoaderParams,
) {
    for (x, y, what) in SCENE {
        let mut root = commands.spawn((Transform::from_xyz(x, y, 0.0), Visibility::default()));
        if matches!(what, What::Cloaking(_)) {
            root.insert(UnitFade { cloak: 0.5, build: 1.0 });
        }
        let root = root.id();
        let (name, kind) = match what {
            What::Sprite(n) | What::Dimmed(n) | What::Cloaking(n) => (n, NodeKind::Sprite),
            What::Cloud(n) => (n, NodeKind::Emitter(n.to_owned())),
        };
        let node = ModelNode { name: name.to_owned(), parent: None, children: vec![], transform: Matrix34::IDENTITY, kind };
        let model = Model { format: SourceFormat::Sod, version: 1.8, materials: vec![], nodes: vec![node], channels: vec![], flipbooks: vec![], warnings: vec![], pbr: None };
        let mut ctx = SpawnCtx {
            commands: &mut commands,
            meshes: &mut meshes,
            materials: &mut materials,
            textures: loader.loader(),
            team: Color::WHITE,
            borg: false,
            sprites: &tables.0,
            damage: DamageNodes::LeftOut,
            normal_maps: true,
            parts: None,
            model_key: name.to_owned(),
            unlit: false,
            scale: 1.0,
            diffuse_tint: false,
        };
        let stats = crate::render::model_scene::spawn(&mut ctx, &model, root);
        assert!(stats.missing_textures.is_empty() && stats.unknown_sprite_nodes.is_empty(), "{name}: {:?} {:?}", stats.missing_textures, stats.unknown_sprite_nodes);
        if matches!(what, What::Dimmed(_)) {
            commands.queue(move |world: &mut World| {
                let nodes: Vec<Entity> = world.query_filtered::<Entity, With<SpriteFx>>().iter(world).collect();
                for e in nodes {
                    let mut at = e;
                    while let Some(p) = world.get::<ChildOf>(at) {
                        at = p.parent();
                    }
                    if at == root {
                        world.entity_mut(e).insert(SpriteFade(0.5));
                    }
                }
            });
        }
    }
}

/// The picture's colour, each channel's light changed by `f`, in the frame's numbers.
fn light(f: impl Fn(f32) -> f32) -> [u8; 3] {
    let [r, g, b] = COLOUR;
    let c = Color::srgb_u8(r, g, b).to_linear();
    let c = Srgba::from(LinearRgba::rgb(f(c.red), f(c.green), f(c.blue)));
    [c.red, c.green, c.blue].map(|v| (v * 255.0).round() as u8)
}

#[test]
fn sprites_and_particles_blend_as_they_are_named_on_gpu() {
    if std::env::var("STA64_GPU_TESTS").as_deref() != Ok("1") {
        eprintln!("SKIP: set STA64_GPU_TESTS=1");
        return;
    }
    let _serial = sta_testkit::gpu_serial();
    let root = std::env::temp_dir().join(format!("sta64-sprite-blend-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let dir = root.join("Data/textures/rgb");
    std::fs::create_dir_all(&dir).unwrap();
    for (name, alpha) in [("clear", 64u8), ("faint", 77)] {
        let mut tga = vec![0u8; 18];
        (tga[2], tga[12], tga[14], tga[16], tga[17]) = (2, 4, 4, 32, 8);
        tga.extend([COLOUR[2], COLOUR[1], COLOUR[0], alpha].repeat(16));
        std::fs::write(dir.join(format!("{name}.tga")), tga).unwrap();
    }
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() })
            .set(RenderPlugin { synchronous_pipeline_compilation: true, ..default() })
            .disable::<bevy::winit::WinitPlugin>()
            .disable::<bevy::log::LogPlugin>(),
    );
    app.add_plugins(SpriteMaterialPlugin)
        .insert_resource(ClearColor(Color::BLACK))
        .insert_resource(SpriteTables(Arc::new(SpriteTable::parse(TABLE))))
        .insert_resource(AnimClock::new(ClockMode::Bench { step: 0.05 }, 0))
        .insert_resource(Mounted(sta_vfs::Vfs::mount_install(&root, None).unwrap()))
        .init_resource::<TextureCache>()
        .init_resource::<particles::Particles>();
    app.add_systems(
        Update,
        (
            |mut clock: ResMut<AnimClock>| clock.advance_idle(0.0),
            spawn.run_if(run_once),
            animate,
            apply_fade,
            face_camera,
            particles::simulate,
            particles::draw,
        )
            .chain(),
    );
    let mut img = Image::new_target_texture(SIZE, SIZE, TextureFormat::Rgba8UnormSrgb, None);
    img.asset_usage = RenderAssetUsages::RENDER_WORLD;
    let target = app.world_mut().resource_mut::<Assets<Image>>().add(img);
    app.world_mut().spawn((
        Camera3d::default(),
        Projection::Orthographic(OrthographicProjection { scaling_mode: ScalingMode::Fixed { width: SPAN, height: SPAN }, ..OrthographicProjection::default_3d() }),
        RenderTarget::from(target.clone()),
        Msaa::Off,
        Tonemapping::None,
        Transform::from_xyz(0.0, 0.0, 10.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    app.finish();
    app.cleanup();
    for _ in 0..12 {
        app.update();
    }
    let adapter = app
        .get_sub_app(bevy::render::RenderApp)
        .and_then(|r| r.world().get_resource::<bevy::render::renderer::RenderAdapterInfo>().cloned())
        .or_else(|| app.world().get_resource::<bevy::render::renderer::RenderAdapterInfo>().cloned());
    let Some(adapter) = adapter.filter(|a| !crate::shared::adapter::is_software_adapter(a.device_type, &a.name)) else {
        eprintln!("SKIP: no hardware adapter");
        return;
    };
    eprintln!("adapter: {}", adapter.name);
    let out = Arc::new(Mutex::new(None::<Image>));
    let sink = Arc::clone(&out);
    app.world_mut().spawn(Screenshot::image(target)).observe(move |shot: On<ScreenshotCaptured>| {
        *sink.lock().unwrap() = Some(shot.image.clone());
    });
    for _ in 0..60 {
        app.update();
        if out.lock().unwrap().is_some() {
            break;
        }
    }
    let frame = out.lock().unwrap().clone().expect("a capture").data.expect("pixels");
    if let Ok(dir) = std::env::var("STA64_GPU_OUT") {
        let _ = std::fs::create_dir_all(&dir);
        let img = Image::new(Extent3d { width: SIZE, height: SIZE, depth_or_array_layers: 1 }, TextureDimension::D2, frame.clone(), TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::default());
        if let Ok(d) = img.try_into_dynamic() {
            let _ = d.to_rgb8().save(format!("{dir}/sprite-blend.png"));
        }
    }
    let at = |i: usize| -> [u8; 3] {
        let px = |v: f32| ((v / SPAN + 0.5) * SIZE as f32) as u32;
        let i = ((px(-SCENE[i].1) * SIZE + px(SCENE[i].0)) * 4) as usize;
        [frame[i], frame[i + 1], frame[i + 2]]
    };
    let dimmed = Color::srgb(0.5, 0.5, 0.5).to_linear().red;
    let share = |a: u8| f32::from(a) / 255.0;
    // A particle's light is doubled by its owner's one emitter.
    for (i, want, what) in [
        (0, COLOUR, "additive: the whole colour"),
        (1, light(|c| c * share(64)), "alpha: by the picture's alpha"),
        (2, light(|c| c * share(128)), "translucent: a fixed half"),
        (3, light(|c| c * dimmed), "additive, its colour faded to a half"),
        (4, light(|c| c * 0.5), "additive, its unit at half opacity"),
        (5, light(|c| c * 2.0), "additive particle"),
        (6, light(|c| c * 2.0 * share(77)), "alpha particle, drawn below half alpha too"),
    ] {
        let got = at(i);
        assert!(got.iter().zip(want).all(|(g, w)| g.abs_diff(w) <= 2), "{what}: drawn {got:?}, expected {want:?}");
    }
    let _ = std::fs::remove_dir_all(&root);
}
