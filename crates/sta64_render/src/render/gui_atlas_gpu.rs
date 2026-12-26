//! A self-authored atlas drawn through the GUI painter, including its fallback lookup.
use super::*;
use bevy::camera::RenderTarget;
use bevy::render::RenderPlugin;
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
use bevy::window::ExitCondition;
use std::sync::{Arc, Mutex};

#[test]
fn a_gui_sprite_crossing_both_edges_draws_the_opposite_corners() {
    if !sta_testkit::gpu_tests() {
        return;
    }
    let _serial = sta_testkit::gpu_serial();
    let root = std::env::temp_dir().join(format!("sta64-atlas-corners-{}", std::process::id()));
    let data = root.join("Data");
    std::fs::create_dir_all(data.join("sprites")).unwrap();
    std::fs::create_dir_all(data.join("textures/rgb")).unwrap();
    std::fs::write(
        data.join("sprites/gui_global.spr"),
        b"invalid page 0 0 0 2\nedge page 1 1 2 2\ncontrol page 0 0 2 2\n",
    )
    .unwrap();
    let mut tga = vec![0u8; 18];
    tga[2] = 2;
    tga[12] = 2;
    tga[14] = 2;
    tga[16] = 24;
    tga[17] = 0x20; // Top-down rows in BGR.
    tga.extend([0, 0, 255, 0, 255, 0, 255, 0, 0, 0, 255, 255]);
    std::fs::write(data.join("textures/rgb/page.tga"), tga).unwrap();

    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin {
                primary_window: None,
                exit_condition: ExitCondition::DontExit,
                ..default()
            })
            .set(RenderPlugin {
                synchronous_pipeline_compilation: true,
                ..default()
            })
            .disable::<bevy::winit::WinitPlugin>()
            .disable::<bevy::log::LogPlugin>(),
    );
    app.insert_resource(Mounted(sta_vfs::Vfs::mount_install(&root, None).unwrap()))
        .init_resource::<GuiSkin>()
        .init_resource::<GuiSprites>()
        .add_systems(Update, paint);
    let target = app
        .world_mut()
        .resource_mut::<Assets<Image>>()
        .add(Image::new_target_texture(
            128,
            64,
            TextureFormat::Rgba8UnormSrgb,
            None,
        ));
    app.world_mut().spawn((
        Camera2d,
        bevy::ui::IsDefaultUiCamera,
        RenderTarget::from(target.clone()),
        Msaa::Off,
    ));
    for (left, names) in [
        (0., vec!["control"]),
        (64., vec!["invalid", "edge", "control"]),
    ] {
        let mut picture = GuiImage::new(names[0]);
        picture.names = names.into_iter().map(str::to_owned).collect();
        app.world_mut().spawn((
            Node {
                position_type: PositionType::Absolute,
                left: px(left),
                top: px(0),
                width: px(64),
                height: px(64),
                ..default()
            },
            picture,
        ));
    }
    app.finish();
    app.cleanup();
    for _ in 0..30 {
        app.update();
    }
    let captured = Arc::new(Mutex::new(None));
    let sink = Arc::clone(&captured);
    app.world_mut().spawn(Screenshot::image(target)).observe(
        move |shot: On<ScreenshotCaptured>| {
            *sink.lock().unwrap() = Some(shot.image.clone());
        },
    );
    for _ in 0..240 {
        app.update();
        if captured.lock().unwrap().is_some() {
            break;
        }
    }
    let frame = captured
        .lock()
        .unwrap()
        .take()
        .expect("GUI frame")
        .try_into_dynamic()
        .unwrap()
        .to_rgba8();
    if let Some(dir) = std::env::var_os("STA64_GPU_OUT") {
        std::fs::create_dir_all(&dir).unwrap();
        frame
            .save(std::path::Path::new(&dir).join("gui-atlas-corners.png"))
            .unwrap();
    }
    let corners = |x: u32| {
        [(x + 16, 16), (x + 48, 16), (x + 16, 48), (x + 48, 48)]
            .map(|(x, y)| frame.get_pixel(x, y).0.map(|channel| channel > 128))
    };
    let [red, green, blue, yellow] = corners(0);
    assert_eq!(
        [red, green, blue, yellow],
        [
            [true, false, false, true],
            [false, true, false, true],
            [false, false, true, true],
            [true, true, false, true]
        ]
    );
    assert_eq!(corners(64), [yellow, blue, green, red]);
    std::fs::remove_dir_all(root).unwrap();
}
