//! Exercise the ordinary site, model attachment and teardown systems with
//! frozen job views and the synthetic Fleet Operations testbed child.
use super::*;
use bevy::camera::RenderTarget;
use bevy::render::RenderPlugin;
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
use bevy::window::ExitCondition;
use std::sync::Mutex;

#[test]
fn mounted_cocoons_change_on_builder_swap_and_clear_on_cancel() {
    if std::env::var("STA64_GPU_TESTS").as_deref() != Ok("1") {
        return;
    }
    let Some(root) = std::env::var_os("STA64_COCOON_TESTBED") else { return };
    let _serial = sta_testkit::gpu_serial();
    let vfs = sta_vfs::Vfs::mount_install(std::path::Path::new(&root), Some("STA64Testbed_Cocoon")).unwrap();
    let (index, _) = sta_content::OdfIndex::build(&vfs);
    let (db, _) = sta_content::ContentDb::load(&vfs, &index).unwrap();
    assert_eq!(db.profile(), sta_content::Profile::FleetOps4);
    let db = Arc::new(db);
    let product = db.key("tb_h_destroyer").unwrap();
    let fallback = sta_assets::find_model(&vfs, DEFAULT_COCOON).is_some();
    let (path, format) = sta_assets::find_model(&vfs, "tb_h_titan").unwrap();
    let (lo, hi) = sta_assets::load_model(&vfs, &path, format).unwrap().bounds().unwrap();
    let radius = (Vec3::from(hi) - Vec3::from(lo)).length() * 0.5;
    let mut app = App::new();
    app.add_plugins(DefaultPlugins
        .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() })
        .set(RenderPlugin { synchronous_pipeline_compilation: true, ..default() })
        .disable::<bevy::winit::WinitPlugin>())
        .add_plugins(crate::render::hulls::HullPlugin)
        .insert_resource(ClearColor(Color::BLACK))
        .insert_resource(GlobalAmbientLight { color: Color::WHITE, brightness: 300.0, ..default() })
        .insert_resource(crate::shared::mounted::Mounted(vfs))
        .insert_resource(ContentRes(db.clone()))
        .insert_resource(LocalPlayer(None))
        .init_resource::<AnimClock>()
        .add_message::<SimMsg>()
        .insert_resource(crate::render::sprites::SpriteTables(Arc::new(SpriteTable::default())))
        .init_resource::<crate::render::moons::MoonVariants>()
        .init_resource::<crate::render::textures::TextureCache>()
        .init_resource::<crate::render::model_scene::PartCache>()
        .init_resource::<crate::render::units::UnitModels>()
        .add_systems(Update, (sync_build_visuals, crate::render::units::attach_models).chain());
    let mut image = Image::new_target_texture(320, 320, bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb, None);
    image.asset_usage = RenderAssetUsages::RENDER_WORLD;
    let target = app.world_mut().resource_mut::<Assets<Image>>().add(image);
    let site = row(1, product, 0.6, true, true, None);
    let centre = to_bevy(site.site.as_ref().unwrap().pos.to_f32());
    app.world_mut().spawn((
        Camera3d::default(), RenderTarget::from(target.clone()), Msaa::Off,
        Transform::from_translation(centre + Vec3::new(0.3, 2.5, 1.2) * radius).looking_at(centre, Vec3::Y),
    ));
    app.world_mut().spawn((
        DirectionalLight { illuminance: 6000.0, ..default() },
        Transform::from_translation(centre + Vec3::splat(radius * 2.0)).looking_at(centre, Vec3::Y),
    ));
    app.finish();
    app.cleanup();
    let mut masks = Vec::new();
    for (stage, class) in ["tb_child", "tb_missing", "tb_empty", "tb_child", "cancel"].into_iter().enumerate() {
        let cancel = class == "cancel";
        let drawn = !cancel && (class == "tb_child" || fallback);
        let seed = if cancel { "tb_child" } else { class };
        let source = format!(r#"{{units:[{{id:1,def:"{seed}",owner:0,hull:100,rails:[{{at:0,pos:{{x:0,y:0,z:0}}}}]}}]}}"#);
        let view = sta_sim::fake::ScriptedSource::from_json5(&source, &db).unwrap().view();
        install_link(&mut app, view, if cancel { vec![] } else { vec![site.clone()] });
        for _ in 0..20 { app.update(); }
        let world = app.world_mut();
        assert_eq!(world.query::<&CocoonMesh>().iter(world).count(), usize::from(drawn), "{class}");
        let output = Arc::new(Mutex::new(None));
        let capture = output.clone();
        world.spawn(Screenshot::image(target.clone())).observe(move |shot: On<ScreenshotCaptured>| {
            *capture.lock().unwrap() = Some(shot.image.clone());
        });
        for _ in 0..90 {
            app.update();
            if output.lock().unwrap().is_some() { break; }
        }
        let rgba = output.lock().unwrap().take().expect("cocoon frame").try_into_dynamic().unwrap().to_rgba8();
        if let Some(dir) = std::env::var_os("STA64_GPU_OUT") {
            std::fs::create_dir_all(&dir).unwrap();
            rgba.save(std::path::Path::new(&dir).join(format!("cocoon-{stage}-{class}.png"))).unwrap();
        }
        let mask: Vec<_> = rgba.pixels().map(|p| p[0].max(p[1]).max(p[2]) > 20).collect();
        let count = mask.iter().filter(|&&lit| lit).count();
        eprintln!("{stage} {class} {count} lit pixels");
        if drawn { assert!(count > 50); } else { assert_eq!(count, 0); }
        masks.push(mask);
    }
    assert!(masks[0] != masks[1], "custom and stock silhouettes must differ");
    assert!(masks[1] == masks[2], "missing and empty should show the same default");
    assert!(masks[0] == masks[3], "repeat should restore the custom model");
}
