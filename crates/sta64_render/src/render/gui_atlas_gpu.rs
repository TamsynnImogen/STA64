//! A self-authored atlas drawn through the GUI painter, including its fallback lookup.
use super::*;
use bevy::camera::RenderTarget;
use bevy::render::RenderPlugin;
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
use bevy::window::ExitCondition;
use std::sync::{Arc, Mutex};

/// The pictures (left edge, candidate names), each 64 pixels wide and high, drawn from the mount `root` on a 128 by 64 frame.
fn drawn(root: &std::path::Path, pictures: &[(f32, &[&str])]) -> image::RgbaImage {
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
    app.insert_resource(Mounted(sta_vfs::Vfs::mount_install(root, None).unwrap()))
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
    for (left, names) in pictures {
        let mut picture = GuiImage::new(names[0]);
        picture.names = names.iter().copied().map(str::to_owned).collect();
        app.world_mut().spawn((
            Node {
                position_type: PositionType::Absolute,
                left: px(*left),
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
    captured
        .lock()
        .unwrap()
        .take()
        .expect("GUI frame")
        .try_into_dynamic()
        .unwrap()
        .to_rgba8()
}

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

    let frame = drawn(&root, &[(0., &["control"]), (64., &["invalid", "edge", "control"])]);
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

/// Interface art of the Fleet Operations family is filtered and cut at the plain edges of its cell, so the cell beside
/// it and, at the page's edge, the opposite one show in the outermost pixels; stock Armada II draws hard texels.
#[test]
fn smoothed_interface_art_takes_in_the_neighbouring_cells_at_its_edges() {
    if !sta_testkit::gpu_tests() {
        return;
    }
    let _serial = sta_testkit::gpu_serial();
    for (profile, smoothed) in [("fo4", true), ("sta2-classic", false)] {
        let root = std::env::temp_dir().join(format!("sta64-atlas-smoothed-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let data = root.join("Data");
        std::fs::create_dir_all(data.join("sprites")).unwrap();
        std::fs::create_dir_all(data.join("textures/rgb")).unwrap();
        std::fs::write(data.join("manifest.toml"), format!("[mod]\nid = \"art\"\nname = \"Art\"\nversion = \"1.0.0\"\nprofile = \"{profile}\"\n")).unwrap();
        std::fs::write(data.join("sprites/gui_global.spr"),
            b"sprite_table\n@referenceWidth=4\n@referenceHeight=4\n@tmaterial=interface\nred page 0 0 2 4\n@tmaterial=font\nhard page 0 0 2 4\n").unwrap();
        // Two columns red, two green.
        let mut tga = vec![0u8; 18];
        (tga[2], tga[12], tga[14], tga[16]) = (2, 4, 4, 24);
        for _ in 0..4 {
            tga.extend([0, 0, 255, 0, 0, 255, 0, 255, 0, 0, 255, 0]);
        }
        std::fs::write(data.join("textures/rgb/page.tga"), tga).unwrap();
        let frame = drawn(&root, &[(0., &["red"]), (64., &["hard"])]);
        let green = |x: u32| frame.get_pixel(x, 32).0[1];
        for x in [0, 63] {
            assert_eq!(green(x) > 100, smoothed, "{profile}: column {x} has green {}", green(x));
        }
        for x in [32, 64, 96, 127] {
            assert!(green(x) < 8, "{profile}: column {x} has green {}", green(x));
        }
        std::fs::remove_dir_all(&root).unwrap();
    }
}

/// Armada I's `interface` art over a bright ground: a texel below half alpha shows the ground untouched, one from
/// half up its own colour untouched, so the rim has two colours. Armada II blends the same picture.
#[test]
fn armada_one_interface_art_has_a_hard_rim_over_a_bright_ground() {
    if !sta_testkit::gpu_tests() {
        return;
    }
    let _serial = sta_testkit::gpu_serial();
    for (profile, cut) in [("sta1-classic", true), ("sta2-classic", false)] {
        let root = std::env::temp_dir().join(format!("sta64-atlas-cut-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let data = root.join("Data");
        std::fs::create_dir_all(data.join("sprites")).unwrap();
        std::fs::create_dir_all(data.join("textures/rgb")).unwrap();
        std::fs::write(data.join("manifest.toml"), format!("[mod]\nid = \"art\"\nname = \"Art\"\nversion = \"1.0.0\"\nprofile = \"{profile}\"\n")).unwrap();
        std::fs::write(data.join("sprites/gui_global.spr"), b"sprite_table\nground ground 0 0 1 1\n@tmaterial=interface\nrim rim 0 0 4 1\n").unwrap();
        let mut ground = vec![0u8; 18];
        (ground[2], ground[12], ground[14], ground[16]) = (2, 1, 1, 24);
        ground.extend([255, 255, 255]);
        std::fs::write(data.join("textures/rgb/ground.tga"), ground).unwrap();
        // Four red texels with the alphas 64, 127, 128 and 255.
        let mut rim = vec![0u8; 18];
        (rim[2], rim[12], rim[14], rim[16], rim[17]) = (2, 4, 1, 32, 0x28);
        rim.extend([64u8, 127, 128, 255].iter().flat_map(|&alpha| [0, 0, 255, alpha]));
        std::fs::write(data.join("textures/rgb/rim.tga"), rim).unwrap();
        let frame = drawn(&root, &[(0., &["ground"]), (0., &["rim"])]);
        if let Some(dir) = std::env::var_os("STA64_GPU_OUT") {
            std::fs::create_dir_all(&dir).unwrap();
            frame.save(std::path::Path::new(&dir).join(format!("gui-atlas-cut-{profile}.png"))).unwrap();
        }
        let texels = [8, 24, 40, 56].map(|x| frame.get_pixel(x, 32).0);
        const GROUND: [u8; 4] = [255, 255, 255, 255];
        const RED: [u8; 4] = [255, 0, 0, 255];
        if cut {
            assert_eq!(texels, [GROUND, GROUND, RED, RED], "{profile}");
            // Nothing between the two along the whole row: the rim is one step.
            assert!((0..64).all(|x| [GROUND, RED].contains(&frame.get_pixel(x, 32).0)), "{profile}: a blended pixel in the row");
        } else {
            assert_eq!(texels[3], RED, "{profile}");
            for (at, texel) in texels[..3].iter().enumerate() {
                assert!(texel[0] == 255 && texel[1] > 8 && texel[1] < 247 && texel[1] == texel[2], "{profile}: texel {at} is blended: {texel:?}");
            }
            assert!(texels[0][1] > texels[1][1] && texels[1][1] > texels[2][1], "{profile}: more alpha, less ground: {texels:?}");
        }
        std::fs::remove_dir_all(&root).unwrap();
    }
}
