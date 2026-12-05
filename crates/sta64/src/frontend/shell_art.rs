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
use crate::ui::{gui_sprites::GuiButton, profile::UiProfile, theme::{Tab, TabBar, UiButton, WidgetState}};
use crate::viewer::Mounted;

// The Fleet Ops main form and the Armada II shell open these stems (static).
pub(crate) const MAIN_PICTURE: &str = "bitmaps/main/mainbkgr";
pub(crate) const STOCK_A2_SINGLE_PLAYER_PICTURE: &str = "bitmaps/single/singleplay";
pub(crate) const STOCK_A2_MISSION_LIST_PICTURE: &str = "bitmaps/missionselect/missionselectbg";
pub(crate) const SETUP_PICTURE: &str = "bitmaps/multisetup/instactionbkg";
// Armada II's Advanced dialog loads a separate panel over Game Setup (executable, static).
pub(crate) const ADVANCED_PICTURE: &str = "bitmaps/multisetup/advanced/advancebkg";
const MAP_PICKER_PICTURE: &str = "bitmaps/multisetup/mapselect/mapselectbkg";
pub(crate) const OPTIONS_PICTURE: &str = "bitmaps/backgrounds/optionsbg";
const CONNECTION_PICTURE: &str = "bitmaps/multiconnect/multiplayerconnectionscreen";
const LOBBY_PICTURE: &str = "bitmaps/multisetup/multiplaysetupbkg";

/// A fully opaque shell bitmap becomes a translucent pane over the SOL view.
/// An authored alpha channel takes precedence, including fully clear pixels.
const OPAQUE_BACKDROP_ALPHA: f32 = 0.27;
const KEYED_BACKDROP_ALPHA: f32 = 0.65;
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
    SetupBack,
    SetupLaunch,
    SetupMap,
    SetupAdvanced,
    OptionsBack,
}

impl ShellButton {
    const SUBMENU: [Self; 6] = [Self::Left, Self::Center, Self::Right, Self::SmallLeft, Self::SmallRight, Self::Wide];

    const SETUP: [Self; 4] = [Self::SetupBack, Self::SetupLaunch, Self::SetupMap, Self::SetupAdvanced];

    fn directory(self) -> &'static str {
        match self {
            Self::SetupBack | Self::SetupLaunch => "bitmaps/multisetup/buttons/footerbutts",
            Self::SetupMap | Self::SetupAdvanced => "bitmaps/multisetup/buttons",
            _ => "bitmaps/sharedbuttons",
        }
    }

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
            // Brought in by the Armada II setup and options constructors (executable, static).
            Self::SetupBack => ["mainnorm", "mainnorm_high", "mainhilit", ""],
            Self::SetupLaunch => ["launchnorm", "launchnorm_high", "launchhilit", ""],
            Self::SetupMap => ["mapbuttsnorm", "mapbuttsnorm_high", "mapbuttshilit", ""],
            Self::SetupAdvanced => ["advancebuttnorm", "advancebuttnorm_high", "advancebutthilit", ""],
            Self::OptionsBack => ["leftbutton", "leftbutton_high", "leftbuttonh", ""],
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

/// An optional, separate mount used only to resolve shell pictures and buttons.
#[derive(Resource)]
pub(crate) struct ShellArtSource(pub Vfs);

/// Resolved files, including absences, are cached for the current mount.
#[derive(Resource, Default)]
pub(crate) struct ShellArt {
    backdrops: HashMap<&'static str, Option<BackdropImage>>,
    buttons: HashMap<ShellButton, [Option<Handle<Image>>; 4]>,
    enabled: bool,
    using_override: bool,
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ShellBackdrop(pub Screen);

/// The Advanced dialog's frame, with its fill used when the artwork is absent.
#[derive(Component)]
pub(crate) struct AdvancedBackdrop(pub Color);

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

fn read(vfs: &Vfs, stem: &str, extensions: &[&'static str]) -> Option<(Rgba, &'static str)> {
    let mut choices: Vec<_> = extensions.iter().filter_map(|&ext| {
        let path = format!("{stem}.{ext}");
        let (layer, source) = vfs.resolve(&path)?;
        Some((layer, source, path, ext))
    }).collect();
    // An alternate image format in a mod can override a base-layer bitmap.
    choices.sort_by_key(|(layer, ..)| *layer);
    choices.into_iter().find_map(|(layer, source, path, ext)| {
        let bytes = vfs.read_from(layer, source).ok()?;
        Some((decode(&path, ext, &bytes)?, ext))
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
    let (mut rgba, extension) = read(vfs, stem, extensions)?;
    let authored = rgba.has_alpha && rgba.pixels.chunks_exact(4).any(|pixel| pixel[3] != 255);
    // The legacy menu BMPs use black for the space around the drawn panels.
    // Leave that part of the live scene clear and blend the drawn surfaces over it.
    let keyed = !authored
        && extension == "bmp"
        && matches!(stem, SETUP_PICTURE | ADVANCED_PICTURE | OPTIONS_PICTURE | MAP_PICKER_PICTURE);
    let mut cutout = false;
    if keyed {
        for pixel in rgba.pixels.chunks_exact_mut(4) {
            if pixel[..3] == [0, 0, 0] {
                pixel[3] = 0;
                cutout = true;
            }
        }
    }
    let opacity = if authored {
        1.0
    } else if cutout {
        KEYED_BACKDROP_ALPHA
    } else {
        OPAQUE_BACKDROP_ALPHA
    };
    Some(BackdropImage {
        image: upload(rgba, images),
        opacity,
    })
}

fn load_button(vfs: &Vfs, directory: &str, stem: &str, images: &mut Assets<Image>) -> Option<Handle<Image>> {
    if stem.is_empty() {
        return None;
    }
    let (mut rgba, _) = read(vfs, &format!("{directory}/{stem}"), &EXTENSIONS)?;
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
    override_art: Option<Res<ShellArtSource>>,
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
    let screen = *screen.get();
    let override_art = override_art.filter(|_| {
        matches!(screen, Screen::Setup | Screen::Advanced | Screen::MapSelect | Screen::Settings)
    });
    if mounted.is_changed() || art.using_override != override_art.is_some()
        || override_art.as_ref().is_some_and(|source| source.is_changed())
    {
        *art = ShellArt::default();
    }
    art.enabled = true;
    art.using_override = override_art.is_some();
    let sources = override_art.iter().map(|source| &source.0).chain([&mounted.0]);
    if let Some(stem) = backdrop_stem(screen) {
        art.backdrops.entry(stem).or_insert_with(|| {
            sources.clone().find_map(|vfs| load_backdrop(vfs, stem, &mut images))
        });
    }
    if screen == Screen::Advanced {
        art.backdrops.entry(ADVANCED_PICTURE)
            .or_insert_with(|| sources.clone().find_map(|vfs| load_backdrop(vfs, ADVANCED_PICTURE, &mut images)));
    }
    let buttons: &[ShellButton] = match screen {
        Screen::Main => &[ShellButton::Main],
        _ => &ShellButton::SUBMENU,
    };
    let extra: &[ShellButton] = match screen {
        Screen::Setup => &ShellButton::SETUP,
        Screen::Settings => &[ShellButton::OptionsBack],
        _ => &[],
    };
    for &button in buttons.iter().chain(extra) {
        art.buttons.entry(button).or_insert_with(|| {
            button.stems().map(|stem| {
                sources.clone().find_map(|vfs| load_button(vfs, button.directory(), stem, &mut images))
            })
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
            backdrop_node(layer),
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

fn backdrop_node(layer: &BackdropImage) -> ImageNode {
    ImageNode {
        image: layer.image.clone(),
        color: Color::WHITE.with_alpha(layer.opacity),
        image_mode: NodeImageMode::Stretch,
        ..default()
    }
}

pub(crate) fn sync_advanced_backdrop(
    mut commands: Commands,
    art: Res<ShellArt>,
    mut panels: Query<(Entity, &AdvancedBackdrop, &mut BackgroundColor, Option<&mut ImageNode>)>,
) {
    let layer = art.backdrops.get(ADVANCED_PICTURE).and_then(Option::as_ref);
    for (entity, fallback, mut background, current) in &mut panels {
        if let Some(layer) = layer {
            if background.0 != Color::NONE {
                background.0 = Color::NONE;
            }
            match current {
                Some(mut image) if image.image != layer.image => *image = backdrop_node(layer),
                None => {
                    commands.entity(entity).insert(backdrop_node(layer));
                }
                _ => {}
            }
        } else {
            if background.0 != fallback.0 {
                background.0 = fallback.0;
            }
            if current.is_some() {
                commands.entity(entity).remove::<ImageNode>();
            }
        }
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

fn specific_button(screen: Screen, slot: Option<Slot>) -> Option<ShellButton> {
    match (screen, slot) {
        (Screen::Setup, Some(Slot::SetupBack)) => Some(ShellButton::SetupBack),
        (Screen::Setup, Some(Slot::Launch)) => Some(ShellButton::SetupLaunch),
        (Screen::Setup, Some(Slot::SelectMap)) => Some(ShellButton::SetupMap),
        (Screen::Setup, Some(Slot::Advanced)) => Some(ShellButton::SetupAdvanced),
        (Screen::Settings, Some(Slot::OptionsBack)) => Some(ShellButton::OptionsBack),
        _ => None,
    }
}

type ButtonPaint = (
    &'static WidgetState, Option<&'static ShellButton>, Option<&'static ChildOf>,
    Option<&'static mut ImageNode>, &'static mut BackgroundColor, Has<ShellButtonImage>, Option<&'static Tab>,
);

type ShellButtons = (Or<(With<UiButton>, With<Tab>)>, Without<GuiButton>);

/// Paint the existing native button entities, leaving labels and input states
/// with the widget kit. Only buttons owned by a frontend screen take shell art.
pub(crate) fn paint_buttons(
    mut commands: Commands,
    roots: Query<(Entity, &ScreenRoot)>,
    children: Query<&Children>,
    placed: Query<&Placed>,
    mut buttons: Query<ButtonPaint, ShellButtons>,
    bars: Query<&TabBar>,
    art: Res<ShellArt>,
) {
    for (root, screen) in &roots {
        for entity in children.iter_descendants(root) {
            let Ok((state, kind, parent, current, mut bg, supplied, tab)) = buttons.get_mut(entity) else { continue };
            if current.is_some() && !supplied {
                continue;
            }
            if tab.is_some() && screen.0 != Screen::Settings {
                continue;
            }
            let parent = parent.map(ChildOf::parent);
            let slot = parent.and_then(|parent| placed.get(parent).ok()).map(|placed| placed.0);
            let selected = tab.zip(parent.and_then(|parent| bars.get(parent).ok()))
                .is_some_and(|(tab, bar)| tab.0 == bar.selected);
            let index = match state {
                WidgetState::Normal if selected => 1,
                WidgetState::Normal => 0,
                WidgetState::Hovered => 1,
                WidgetState::Pressed => 2,
                WidgetState::Disabled => 3,
            };
            let specific = kind.copied().or_else(|| specific_button(screen.0, slot));
            let fallback = if tab.is_some() { ShellButton::Wide } else { button_for(screen.0, slot) };
            let want = specific.into_iter().chain([fallback]).find_map(|kind| {
                let states = art.buttons.get(&kind)?;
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
