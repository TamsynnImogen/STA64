//! `@anim` on buttons and panel pictures, through the painter.

use std::sync::Arc;

use super::*;
use crate::clock::AnimClock;
use crate::sim_link::ContentRes;

/// A mount whose picture is four steps of red, one texel each, under a sprite that walks them in 2 s and one
/// that stands still.
fn app(name: &str) -> (App, std::path::PathBuf) {
    let root = std::env::temp_dir().join(format!("sta64-gui-motion-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let data = root.join("Data");
    std::fs::create_dir_all(data.join("sprites")).unwrap();
    std::fs::create_dir_all(data.join("textures/rgb")).unwrap();
    std::fs::write(
        data.join("sprites/gui_global.spr"),
        b"walker steps 0 0 1 1 @anim=walk\nstill steps 0 0 1 1\n@animation walk\noffset 4 2.0 step\n@auto=row\n@keyframes\n",
    )
    .unwrap();
    let mut tga = vec![0u8; 18];
    (tga[2], tga[12], tga[14], tga[16]) = (2, 4, 1, 24);
    tga.extend([40u8, 80, 120, 160].into_iter().flat_map(|red| [0, 0, red]));
    std::fs::write(data.join("textures/rgb/steps.tga"), tga).unwrap();
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .init_resource::<Assets<Image>>()
        .init_resource::<GuiSprites>()
        .insert_resource(GuiSkin { table: None })
        .insert_resource(AnimClock::default())
        .insert_resource(Mounted(sta_vfs::Vfs::mount_install(&root, None).unwrap()))
        .add_systems(Update, paint);
    (app, root)
}

/// The red of the first texel the entity shows.
fn red(app: &App, entity: Entity) -> u8 {
    let node = app.world().get::<ImageNode>(entity).unwrap();
    let image = app.world().resource::<Assets<Image>>().get(&node.image).unwrap();
    let at = node.rect.unwrap().min.as_uvec2();
    image.data.as_ref().unwrap()[(at.y * image.width() + at.x) as usize * 4]
}

/// Every button and panel picture that names an animation steps by the animation's length over its keys, all in
/// one phase, in the plain, the tinted, the filled and the recharging form; a still one is left untouched.
#[test]
fn animated_buttons_and_panel_pictures_step_together_and_still_ones_are_left_alone() {
    let (mut app, root) = app("steps");
    let ones = DisplayTint { normal: [1.0; 3], hovered: [1.0; 3], pressed: [1.0; 3], active: [1.0; 3], disabled: [1.0; 3] };
    let full = picture_fill::Fill { part: picture_fill::FillPart::Left, share: 1.0, inside: [1.0; 3], outside: [0.5; 3] };
    let shown = |sprite: &str, world: &mut World| {
        let button = || (UiButton, WidgetState::Normal, GuiButton { names: vec![sprite.into()], keep_label: false });
        [
            world.spawn(button()).id(),
            world.spawn((button(), ones)).id(),
            world.spawn((button(), ones, RechargeFill(Some(1.0)))).id(),
            world.spawn(GuiImage::new(sprite)).id(),
            world.spawn((GuiImage::new(sprite), GuiImageDisplayTint([1.0; 3]))).id(),
            world.spawn((GuiImage::new(sprite), PictureFill(Some(full)))).id(),
        ]
    };
    let moving = shown("walker", app.world_mut());
    let still = shown("still", app.world_mut());
    let written = |app: &App, e: Entity| app.world().entity(e).get_change_ticks::<ImageNode>().unwrap().changed;
    app.update();
    let first = still.map(|e| written(&app, e));
    // Into the middle of each step of half a second, then round again.
    let mut last = 0.0;
    for (time, want) in [(0.25, 40), (0.75, 80), (1.25, 120), (1.75, 160), (2.25, 40), (4.75, 80)] {
        app.world_mut().resource_mut::<AnimClock>().advance_idle(time - last);
        last = time;
        app.update();
        app.update();
        for (i, (&walker, &stands)) in moving.iter().zip(&still).enumerate() {
            assert_eq!((red(&app, walker), red(&app, stands)), (want, 40), "form {i} at {time}");
        }
    }
    assert_eq!(still.map(|e| written(&app, e)), first, "a still picture is written once");
    let held = moving.map(|e| written(&app, e));
    app.world_mut().resource_mut::<AnimClock>().advance_idle(0.01);
    app.update();
    assert_eq!(moving.map(|e| written(&app, e)), held, "between two steps nothing is written");
    std::fs::remove_dir_all(root).unwrap();
}

/// In an original game the pictures keep game time: a pause holds them.
#[test]
fn a_pause_holds_an_animated_picture() {
    let (mut app, root) = app("pause");
    let db = sta_content::ContentBuilder::default().profile(sta_content::Profile::Sta2Classic).build().unwrap();
    app.insert_resource(ContentRes(Arc::new(db)));
    let picture = app.world_mut().spawn(GuiImage::new("walker")).id();
    app.world_mut().resource_mut::<AnimClock>().advance_idle(0.75);
    app.update();
    assert_eq!(red(&app, picture), 80);
    let mut clock = app.world_mut().resource_mut::<AnimClock>();
    clock.set_paused(true);
    clock.begin_frame(1.0);
    app.update();
    assert_eq!(red(&app, picture), 80);
    std::fs::remove_dir_all(root).unwrap();
}
