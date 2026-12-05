//! Shell art from the active mount, layered over the live frontend scene.
//! Asset references come from the Fleet Ops main form and Armada II's shell
//! constructors (read from the binaries, static). Both use native STA64 widgets.

use std::collections::HashMap;

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::ui::widget::NodeImageMode;
use sta_assets::Rgba;
use sta_vfs::Vfs;

use super::screens::{Screen, ScreenRoot, ScreensConfig, stock::{Placed, ScreenLayout, Slot, StockBoxNode}};
use crate::ui::{gui_sprites::GuiButton, profile::UiProfile, theme::{UiButton, WidgetState}};
use crate::viewer::Mounted;

// The Fleet Ops main form and the Armada II shell open these stems (static).
pub(crate) const MAIN_PICTURE: &str = "bitmaps/main/mainbkgr";
pub(crate) const STOCK_A2_SINGLE_PLAYER_PICTURE: &str = "bitmaps/single/singleplay";
pub(crate) const STOCK_A2_MISSION_LIST_PICTURE: &str = "bitmaps/missionselect/missionselectbg";
pub(crate) const SETUP_PICTURE: &str = "bitmaps/multisetup/instactionbkg";
const MAP_PICKER_PICTURE: &str = "bitmaps/multisetup/mapselect/mapselectbkg";
const OPTIONS_PICTURE: &str = "bitmaps/backgrounds/optionsbg";
const CONNECTION_PICTURE: &str = "bitmaps/multiconnect/multiplayerconnectionscreen";
const LOBBY_PICTURE: &str = "bitmaps/multisetup/multiplaysetupbkg";

/// A fully opaque shell bitmap becomes a translucent pane over the SOL view.
/// An authored alpha channel takes precedence, including fully clear pixels.
const OPAQUE_BACKDROP_ALPHA: f32 = 0.27;
const EXTENSIONS: [&str; 3] = ["png", "bmp", "tga"];

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum ShellButton {
    Main,
    Left,
    Center,
    Right,
    SmallLeft,
    SmallRight,
    Wide,
}

impl ShellButton {
    const SUBMENU: [Self; 6] = [Self::Left, Self::Center, Self::Right, Self::SmallLeft, Self::SmallRight, Self::Wide];

    /// The three Armada II ShellButton states and the Fleet Ops JetButton states
    /// (normal, hover, down, disabled). Paths are relative to the mounted art.
    fn stems(self) -> [&'static str; 4] {
        match self {
            Self::Main => ["button1", "button1_hoover", "button1_down", "button1_disabled"],
            Self::Left => ["largeleft", "largeleft_high", "largelefth", ""],
            Self::Center => ["largecenter", "largecenter_high", "largecenterh", ""],
            Self::Right => ["largeright", "largeright_high", "largerighth", ""],
            Self::SmallLeft => ["smallleft", "smallleft_high", "smalllefth", ""],
            Self::SmallRight => ["smallright", "smallright_high", "smallrighth", ""],
            Self::Wide => ["middlemedium", "middlemedium_high", "middlemediumh", ""],
        }
    }
}

fn backdrop_stem(screen: Screen) -> Option<&'static str> {
    Some(match screen {
        Screen::Main => MAIN_PICTURE,
        Screen::SinglePlayer => STOCK_A2_SINGLE_PLAYER_PICTURE,
        Screen::Missions => STOCK_A2_MISSION_LIST_PICTURE,
        Screen::Setup | Screen::Advanced => SETUP_PICTURE,
        Screen::MapSelect | Screen::MapEditorPicker => MAP_PICKER_PICTURE,
        Screen::Settings => OPTIONS_PICTURE,
        Screen::Multiplayer | Screen::HostGame | Screen::JoinGame => CONNECTION_PICTURE,
        Screen::Lobby => LOBBY_PICTURE,
        Screen::Briefing | Screen::Debrief | Screen::ModSelect => return None,
    })
}

struct BackdropImage {
    image: Handle<Image>,
    opacity: f32,
}

/// Resolved files, including absences, are cached for the current mount.
#[derive(Resource, Default)]
pub(crate) struct ShellArt {
    backdrops: HashMap<&'static str, Option<BackdropImage>>,
    buttons: HashMap<ShellButton, [Option<Handle<Image>>; 4]>,
    enabled: bool,
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ShellBackdrop(pub Screen);

/// Tracks the ImageNode supplied by this painter so existing widget images can
/// keep their own painters and a mount switch can restore the kit fallback.
#[derive(Component)]
pub(crate) struct ShellButtonImage;

fn decode(path: &str, ext: &str, data: &[u8]) -> Option<Rgba> {
    match ext {
        "bmp" => sta_assets::bmp::decode(data).ok(),
        "tga" => sta_assets::decode_tga(path, data).ok(),
        _ => {
            let decoded = image::load_from_memory(data).ok()?.to_rgba8();
            Some(Rgba {
                width: decoded.width(),
                height: decoded.height(),
                pixels: decoded.into_raw(),
                has_alpha: true,
            })
        }
    }
}

fn read(vfs: &Vfs, stem: &str, extensions: &[&str]) -> Option<Rgba> {
    let mut choices: Vec<_> = extensions.iter().filter_map(|&ext| {
        let path = format!("{stem}.{ext}");
        let (layer, source) = vfs.resolve(&path)?;
        Some((layer, source, path, ext))
    }).collect();
    // An alternate image format in a mod can override a base-layer bitmap.
    choices.sort_by_key(|(layer, ..)| *layer);
    choices.into_iter().find_map(|(layer, source, path, ext)| {
        let bytes = vfs.read_from(layer, source).ok()?;
        decode(&path, ext, &bytes)
    })
}

fn upload(rgba: Rgba, images: &mut Assets<Image>) -> Handle<Image> {
    let mut image = Image::new(
        Extent3d { width: rgba.width, height: rgba.height, depth_or_array_layers: 1 },
        TextureDimension::D2,
        rgba.pixels,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    image.sampler = ImageSampler::linear();
    images.add(image)
}

fn load_backdrop(vfs: &Vfs, stem: &str, images: &mut Assets<Image>) -> Option<BackdropImage> {
    // The Fleet Ops form specifically opens its PNG. Stock Armada II's
    // different main-menu BMP has the same stem.
    let extensions = if stem == MAIN_PICTURE { &["png"][..] } else { &EXTENSIONS };
    let rgba = read(vfs, stem, extensions)?;
    let authored = rgba.has_alpha && rgba.pixels.chunks_exact(4).any(|pixel| pixel[3] != 255);
    Some(BackdropImage {
        image: upload(rgba, images),
        opacity: if authored { 1.0 } else { OPAQUE_BACKDROP_ALPHA },
    })
}

fn load_button(vfs: &Vfs, stem: &str, images: &mut Assets<Image>) -> Option<Handle<Image>> {
    if stem.is_empty() {
        return None;
    }
    let mut rgba = read(vfs, &format!("bitmaps/sharedbuttons/{stem}"), &EXTENSIONS)?;
    // The original uses fixed fuchsia transparency for the shell button mask.
    for pixel in rgba.pixels.chunks_exact_mut(4) {
        if pixel[..3] == [255, 0, 255] {
            // Clear hidden RGB too, so filtering along a cutout cannot tint the edge.
            pixel.fill(0);
        }
    }
    Some(upload(rgba, images))
}

pub(crate) fn drawn_under(profile: Option<&UiProfile>) -> bool {
    matches!(profile, Some(UiProfile::Armada2 | UiProfile::FleetOps))
}

pub(crate) fn load_art(
    mounted: Option<Res<Mounted>>,
    images: Option<ResMut<Assets<Image>>>,
    profile: Option<Res<UiProfile>>,
    cfg: Res<ScreensConfig>,
    screen: Res<State<Screen>>,
    mut art: ResMut<ShellArt>,
) {
    let enabled = cfg.layout == ScreenLayout::Stock && drawn_under(profile.as_deref());
    let (Some(mounted), Some(mut images), true) = (mounted, images, enabled) else {
        if art.enabled {
            *art = ShellArt::default();
        }
        return;
    };
    if mounted.is_changed() {
        *art = ShellArt::default();
    }
    art.enabled = true;
    if let Some(stem) = backdrop_stem(*screen.get()) {
        art.backdrops.entry(stem).or_insert_with(|| load_backdrop(&mounted.0, stem, &mut images));
    }
    let buttons: &[ShellButton] = if *screen.get() == Screen::Main {
        &[ShellButton::Main]
    } else {
        &ShellButton::SUBMENU
    };
    for &button in buttons {
        art.buttons.entry(button).or_insert_with(|| {
            button.stems().map(|stem| load_button(&mounted.0, stem, &mut images))
        });
    }
}

pub(crate) fn sync_backdrop(
    mut commands: Commands,
    screen: Res<State<Screen>>,
    art: Res<ShellArt>,
    roots: Query<(Entity, &ScreenRoot)>,
    children: Query<&Children>,
    boxes: Query<(), With<StockBoxNode>>,
    backdrops: Query<(Entity, &ShellBackdrop, &ImageNode, &ChildOf)>,
) {
    let screen = *screen.get();
    let layer = backdrop_stem(screen).and_then(|stem| art.backdrops.get(stem)).and_then(Option::as_ref);
    let parent = roots.iter().find(|(_, mark)| mark.0 == screen).map(|(root, _)| {
        children.iter_descendants(root).find(|id| boxes.contains(*id)).unwrap_or(root)
    });
    let mut exists = false;
    for (id, mark, node, link) in &backdrops {
        if !exists && mark.0 == screen && parent == Some(link.parent())
            && layer.is_some_and(|want| node.image == want.image)
        {
            exists = true;
        } else {
            commands.entity(id).despawn();
        }
    }
    if let (Some(parent), Some(layer), false) = (parent, layer, exists) {
        // The original mission and map pictures are dialog-sized panels.
        // Keep them as panels in the larger STA64 screen.
        let (x, y, w, h) = match screen {
            Screen::Missions => (4.0, 4.0, 47.0, 92.0),
            Screen::MapSelect | Screen::MapEditorPicker => (21.0, 13.0, 58.0, 74.0),
            _ => (0.0, 0.0, 100.0, 100.0),
        };
        let child = commands.spawn((
            ShellBackdrop(screen),
            Name::new("shell backdrop"),
            ImageNode {
                image: layer.image.clone(),
                color: Color::WHITE.with_alpha(layer.opacity),
                image_mode: NodeImageMode::Stretch,
                ..default()
            },
            Node {
                position_type: PositionType::Absolute,
                left: Val::Percent(x),
                top: Val::Percent(y),
                width: Val::Percent(w),
                height: Val::Percent(h),
                ..default()
            },
            Pickable::IGNORE,
        )).id();
        commands.entity(parent).insert_children(0, &[child]);
    }
}

fn button_for(screen: Screen, slot: Option<Slot>) -> ShellButton {
    match slot {
        Some(Slot::SpBack | Slot::SetupBack | Slot::OptionsBack) => ShellButton::Left,
        Some(Slot::SpLoad | Slot::Launch) => ShellButton::Right,
        Some(Slot::Advanced) => ShellButton::Wide,
        _ => match screen {
            Screen::Main => ShellButton::Main,
            Screen::Missions | Screen::MapSelect | Screen::MapEditorPicker => ShellButton::SmallLeft,
            Screen::Multiplayer | Screen::HostGame | Screen::JoinGame => ShellButton::Wide,
            _ => ShellButton::Center,
        },
    }
}

type ButtonPaint = (
    &'static WidgetState, Option<&'static ShellButton>, Option<&'static ChildOf>,
    Option<&'static mut ImageNode>, &'static mut BackgroundColor, Has<ShellButtonImage>,
);

/// Paint the existing native button entities, leaving labels and input states
/// with the widget kit. Only buttons owned by a frontend screen take shell art.
pub(crate) fn paint_buttons(
    mut commands: Commands,
    roots: Query<(Entity, &ScreenRoot)>,
    children: Query<&Children>,
    placed: Query<&Placed>,
    mut buttons: Query<ButtonPaint, (With<UiButton>, Without<GuiButton>)>,
    art: Res<ShellArt>,
) {
    for (root, screen) in &roots {
        for entity in children.iter_descendants(root) {
            let Ok((state, kind, parent, current, mut bg, supplied)) = buttons.get_mut(entity) else { continue };
            if current.is_some() && !supplied {
                continue;
            }
            let slot = parent.and_then(|parent| placed.get(parent.parent()).ok()).map(|placed| placed.0);
            let kind = kind.copied().unwrap_or_else(|| button_for(screen.0, slot));
            let index = match state {
                WidgetState::Normal => 0,
                WidgetState::Hovered => 1,
                WidgetState::Pressed => 2,
                WidgetState::Disabled => 3,
            };
            let want = art.buttons.get(&kind).and_then(|states| {
                let image = states[index].as_ref().or(states[0].as_ref())?;
                let color = if index == 3 && states[3].is_none() {
                    Color::srgb(0.45, 0.45, 0.45)
                } else {
                    Color::WHITE
                };
                Some((image, color))
            }).filter(|_| art.enabled);
            let Some((image, color)) = want else {
                if supplied {
                    commands.entity(entity).remove::<(ImageNode, ShellButtonImage)>();
                }
                continue;
            };
            if bg.0 != Color::NONE {
                bg.0 = Color::NONE;
            }
            if let Some(mut node) = current {
                if node.image != *image || node.color != color {
                    node.image = image.clone();
                    node.color = color;
                }
            } else {
                commands.entity(entity).insert((
                    ShellButtonImage,
                    ImageNode { image: image.clone(), color, image_mode: NodeImageMode::Stretch, ..default() },
                ));
            }
        }
    }
}
