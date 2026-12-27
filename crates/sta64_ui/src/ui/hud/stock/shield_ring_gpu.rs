//! Windowless check using asymmetric synthetic masks. Each bright mark
//! must land in the correct sector even after the painter changes tint.
use super::*;
use crate::render::gui_sprites::{GuiSprites, paint};
use bevy::camera::RenderTarget;
use bevy::render::RenderPlugin;
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
use bevy::ui::UiTargetCamera;
use bevy::window::ExitCondition;
use sta_content::gui_cfg::{GuiLayout, Rect};
use sta_sim::WorldSource;
use std::{fs, sync::{Arc, Mutex}};

#[test]
fn mounted_sector_masks_are_mirrored_on_the_correct_axes() {
    render_sectors(false);
}

#[test]
fn compact_quad_uses_whole_frames_and_mirrors_the_bottom_and_right() {
    render_sectors(true);
}

fn render_sectors(compact: bool) {
    if std::env::var("STA64_GPU_TESTS").as_deref() != Ok("1") {
        eprintln!("SKIP: set STA64_GPU_TESTS=1 for sector rendering");
        return;
    }
    let dir = std::env::temp_dir().join(format!("sta64-sectors-{compact}-{}", std::process::id()));
    let data = dir.join("Data");
    fs::create_dir_all(data.join("sprites")).unwrap();
    fs::create_dir_all(data.join("textures/rgb")).unwrap();
    let mut table = String::new();
    for name in ["dsq", "dsqs", "dstc", "dsts", "dsh", "dshs", "dsb", "dsr", "dsf", "dsl"] {
        // The frame occupies the right half of its sheet, so sampling the sheet
        // instead of the resolved frame fails too.
        table.push_str(&format!("{name} {name} 16 0 16 16\n"));
        // A declared side frame with a missing texture forces four legacy frames.
        if name == "dsqs" && !compact { continue; }
        let mut tga = vec![0u8; 18];
        tga[2] = 2;
        tga[12] = 32;
        tga[14] = 16;
        tga[16] = 32;
        tga[17] = 40;
        for y in 0..16 {
            tga.extend_from_slice(&[0; 16 * 4]);
            for x in 0..16 {
                let lit = match name {
                    "dsq" => y < 4 && (4..12).contains(&x),
                    "dsqs" => x < 4 && (4..12).contains(&y),
                    "dsb" => y < 3 && (3..13).contains(&x),
                    "dsf" => y >= 13 && (3..13).contains(&x),
                    "dsl" => x < 3 && (3..13).contains(&y),
                    "dsr" => x >= 13 && (3..13).contains(&y),
                    "dsh" | "dstc" => y < 4 && (5..11).contains(&x),
                    "dshs" => x < 4 && (5..11).contains(&y),
                    _ => x < 4 && y >= 12,
                };
                tga.extend_from_slice(&[255, 255, 255, if lit { 255 } else { 0 }]);
            }
        }
        fs::write(data.join(format!("textures/rgb/{name}.tga")), tga).unwrap();
    }
    fs::write(data.join("sprites/gui_global.spr"), table).unwrap();
    let vfs = sta_vfs::Vfs::mount_install(&dir, None).unwrap();
    let mut def = sta_content::UnitDef::new("probe", "craft");
    let db = sta_content::ContentDb::builder().unit(def.clone()).build().unwrap();
    let mut view = sta_sim::fake::ScriptedSource::from_json5(
        r#"{units:[{id:1,def:"probe",owner:0,hull:100,rails:[{at:0,pos:{x:0,y:0,z:0}}]}]}"#, &db,
    ).unwrap().view();
    Arc::make_mut(&mut view).units[0].shields = [[Fixed::ONE, Fixed::from_int(2)]; 4];
    let mut app = App::new();
    app.add_plugins(DefaultPlugins
        .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() })
        .set(RenderPlugin { synchronous_pipeline_compilation: true, ..default() })
        .disable::<bevy::gilrs::GilrsPlugin>()
        .disable::<bevy::winit::WinitPlugin>()
        .disable::<bevy::log::LogPlugin>())
        .insert_resource(ClearColor(Color::BLACK))
        .insert_resource(Mounted(vfs))
        .insert_resource(HudFeed { view, ..default() })
        .init_resource::<GuiSkin>()
        .init_resource::<GuiSprites>()
        .add_systems(Update, (select_quad_art, update, paint, orient).chain());
    let target = app.world_mut().resource_mut::<Assets<Image>>().add(Image::new_target_texture(
        640, 128, bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb, None,
    ));
    let camera = app.world_mut().spawn((Camera2d, RenderTarget::from(target.clone()), Msaa::Off)).id();
    let root = app.world_mut().spawn((node(R::new(0., 0., 640., 128.)), UiTargetCamera(camera))).id();
    let mut cfg = GuiLayout { canvas: (640, 128), ..default() };
    cfg.rects.insert("infoSingleDirectionalShieldsGraphicArea".into(), Rect { x: 0, y: 0, w: 128, h: 128 });
    let layout = StockLayout::new(&cfg, Vec2::new(640., 128.));
    for (i, caps) in [[1, 0, 1, 1], [0, 1, 1, 1], [1, 1, 0, 0], [0, 0, 1, 1], [1, 1, 1, 1]].into_iter().enumerate() {
        def.shield_facings = Some(caps.map(Fixed::from_int));
        spawn(&mut app.world_mut().commands(), root, &layout, Vec2::new(128. * i as f32, 0.), false, EntityId(1), &def);
    }
    app.finish();
    app.cleanup();
    for _ in 0..6 { app.update(); }
    Arc::make_mut(&mut app.world_mut().resource_mut::<HudFeed>().view).units[0].shields = [[Fixed::ONE; 2]; 4];
    for _ in 0..6 { app.update(); }
    let frame = Arc::new(Mutex::new(None));
    let output = frame.clone();
    app.world_mut().spawn(Screenshot::image(target)).observe(move |shot: On<ScreenshotCaptured>| {
        *output.lock().unwrap() = Some(shot.image.clone());
    });
    for _ in 0..80 {
        app.update();
        if frame.lock().unwrap().is_some() { break; }
    }
    let image = frame.lock().unwrap().take().expect("sector capture").try_into_dynamic().unwrap().to_rgba8();
    if let Some(out) = std::env::var_os("STA64_GPU_OUT") {
        fs::create_dir_all(&out).unwrap();
        image.save(std::path::Path::new(&out).join(if compact { "sectors-compact.png" } else { "sectors.png" })).unwrap();
    }
    fs::remove_dir_all(dir).unwrap();
    for (x, y) in [(64, 8), (8, 118), (120, 118), (192, 120), (136, 10), (248, 10),
        (320, 16), (320, 112), (400, 64), (496, 64)] {
        assert!(image.get_pixel(x, y)[1] > 180, "expected a charged sector at {x},{y}");
    }
    let charged = if compact {
        &[(576, 2), (576, 125), (514, 64), (637, 64)][..]
    } else {
        &[(544, 15), (607, 15), (544, 114), (607, 114), (524, 32), (524, 95), (628, 32), (628, 95)]
    };
    for &(x, y) in charged {
        assert!(image.get_pixel(x, y)[1] > 180, "quad {compact} expected a charged pixel at {x},{y}");
    }
    if compact {
        for (x, y) in [(576, 17), (576, 110), (529, 64), (622, 64)] {
            assert!(image.get_pixel(x, y)[1] < 10, "quad mirror at {x},{y}");
        }
    }
    for (x, y) in [(64, 120), (192, 8), (272, 64), (448, 16), (576, 64)] {
        assert!(image.get_pixel(x, y)[1] < 10, "unexpected sector at {x},{y}");
    }
}
