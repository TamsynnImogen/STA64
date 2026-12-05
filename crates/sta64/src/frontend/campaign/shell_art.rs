//! Shell art from the active mount, layered over the live frontend scene.
//! Artwork paths come from Armada II shell constructors (executable, static).

use std::collections::HashMap;

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::ui::widget::NodeImageMode;
use sta_assets::Rgba;
use sta_vfs::Vfs;

use crate::frontend::screens::{Col, OptionsPage, Screen, ScreenRoot, ScreensConfig, stock::{Placed, ScreenLayout, SeatDrop, Slot, StockBoxNode}};
use crate::ui::{gui_sprites::GuiButton, profile::UiProfile, theme::{DropdownSkin, Fill, Slider, Theme, UiButton, WidgetState}};
use crate::viewer::Mounted;

// The Armada II shell opens these stems (executable, static).
pub(crate) const STOCK_A2_SINGLE_PLAYER_PICTURE: &str = "bitmaps/single/singleplay";
pub(crate) const STOCK_A2_MISSION_LIST_PICTURE: &str = "bitmaps/missionselect/missionselectbg";
pub(crate) const SETUP_PICTURE: &str = "bitmaps/multisetup/instactionbkg";
// Armada II's Advanced dialog loads a separate panel over Game Setup (executable, static).
pub(crate) const ADVANCED_PICTURE: &str = "bitmaps/multisetup/advanced/advancebkg";
const MAP_PICKER_PICTURE: &str = "bitmaps/multisetup/mapselect/mapselectbkg";
pub(crate) const OPTIONS_PICTURE: &str = "bitmaps/backgrounds/optionsbg";
// Sound requests the shared connection-screen bitmap (executable, static).
const SOUND_PICTURE: &str = "bitmaps/multiconnect/multiplayerconnectionscreen";
const SLIDER_DIRECTORY: &str = "bitmaps/sharedbuttons/sliders";

/// Armada II's DrawTransparentBitmap keys this color (executable, static).
const SHELL_COLOR_KEY: [u8; 3] = [255, 0, 255];
const EXTENSIONS: [&str; 3] = ["png", "bmp", "tga"];

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum ShellButton {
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
    OptionsToggle,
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

    /// Button state stems (normal, hover, down, disabled) in the mounted art.
    fn stems(self) -> [&'static str; 4] {
        match self {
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
            Self::OptionsToggle => ["dlg1button", "dlg1button_high", "dlg1buttonh", ""],
        }
    }
}

fn backdrop_stem(screen: Screen) -> Option<&'static str> {
    Some(match screen {
        Screen::SinglePlayer => STOCK_A2_SINGLE_PLAYER_PICTURE,
        Screen::Missions => STOCK_A2_MISSION_LIST_PICTURE,
        Screen::Setup | Screen::Advanced => SETUP_PICTURE,
        Screen::MapSelect => MAP_PICKER_PICTURE,
        Screen::Settings | Screen::SettingsPage(_) => OPTIONS_PICTURE,
        _ => return None,
    })
}

/// Resolved files, including absences, are cached for the current mount.
#[derive(Resource, Default)]
pub(crate) struct ShellArt {
    backdrops: HashMap<&'static str, Option<Handle<Image>>>,
    dropdowns: HashMap<Col, DropdownSkin>,
    buttons: HashMap<ShellButton, [Option<Handle<Image>>; 4]>,
    slider: Option<[Option<Handle<Image>>; 2]>,
    sound_page: bool,
    enabled: bool,
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ShellBackdrop(pub Screen);

/// Native framing for an art-aligned screen when its mounted backdrop is absent.
#[derive(Component)]
pub(crate) struct ShellFallbackFrame;

/// The Advanced dialog's frame, with its fill used when the artwork is absent.
#[derive(Component)]
pub(crate) struct AdvancedBackdrop(pub Color);

/// Tracks the ImageNode supplied by this painter so existing widget images can
/// keep their own painters and a mount switch can restore the kit fallback.
#[derive(Component)]
pub(crate) struct ShellButtonImage;

/// Graphics selectors whose stock ComboBox uses the medium shared button art.
#[derive(Component)]
pub(crate) struct OptionsDropdown;

/// Sliders with Armada II shell artwork, retaining the native input behavior.
#[derive(Component)]
pub(crate) struct OptionsSlider;

#[derive(Component)]
pub(crate) struct OptionsSliderThumb;

fn decode(path: &str, ext: &str, data: &[u8]) -> Option<Rgba> {
    match ext {
        "bmp" => sta_assets::bmp::decode(data).ok(),
        "tga" => sta_assets::decode_tga(path, data).ok(),
        _ => {
            let decoded = image::load_from_memory(data).ok()?;
            let has_alpha = decoded.color().has_alpha();
            let decoded = decoded.into_rgba8();
            Some(Rgba {
                width: decoded.width(),
                height: decoded.height(),
                pixels: decoded.into_raw(),
                has_alpha,
            })
        }
    }
}

fn read(vfs: &Vfs, stem: &str) -> Option<Rgba> {
    let mut choices: Vec<_> = EXTENSIONS.iter().filter_map(|&ext| {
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

/// Images with an authored alpha channel use it. Legacy RGB images use the shell key.
fn apply_shell_key(rgba: &mut Rgba) -> bool {
    if rgba.has_alpha {
        return false;
    }
    let mut keyed = false;
    for pixel in rgba.pixels.chunks_exact_mut(4) {
        if pixel[..3] == SHELL_COLOR_KEY {
            pixel.fill(0);
            keyed = true;
        }
    }
    keyed
}

#[cfg(test)]
mod tests {
    use super::{apply_shell_key, decode};
    use image::{DynamicImage, ImageFormat, RgbImage, RgbaImage};
    use std::io::Cursor;

    #[test]
    fn png_uses_authored_alpha_or_the_shell_key_for_rgb() {
        let load = |image: DynamicImage| {
            let mut bytes = Cursor::new(Vec::new());
            image.write_to(&mut bytes, ImageFormat::Png).unwrap();
            decode("shell.png", "png", bytes.get_ref()).unwrap()
        };
        let rgb = RgbImage::from_raw(2, 1, vec![255, 0, 255, 0, 0, 0]).unwrap();
        let mut keyed = load(rgb.into());
        assert!(apply_shell_key(&mut keyed));
        assert_eq!(keyed.pixels, [0, 0, 0, 0, 0, 0, 0, 255]);

        let rgba = RgbaImage::from_raw(2, 1, vec![255, 0, 255, 255, 50, 75, 100, 120]).unwrap();
        let mut authored = load(rgba.into());
        assert!(!apply_shell_key(&mut authored));
        assert_eq!(authored.pixels, [255, 0, 255, 255, 50, 75, 100, 120]);
    }
}

fn load_backdrop(vfs: &Vfs, stem: &str, images: &mut Assets<Image>) -> Option<Handle<Image>> {
    let mut rgba = read(vfs, stem)?;
    apply_shell_key(&mut rgba);
    Some(upload(rgba, images))
}

fn load_button(vfs: &Vfs, directory: &str, stem: &str, images: &mut Assets<Image>) -> Option<Handle<Image>> {
    if stem.is_empty() {
        return None;
    }
    let mut rgba = read(vfs, &format!("{directory}/{stem}"))?;
    apply_shell_key(&mut rgba);
    Some(upload(rgba, images))
}

/// Artwork supplied to the player, race and team ComboBox constructors (executable, static).
fn dropdown_skin(vfs: &Vfs, col: Col, images: &mut Assets<Image>) -> DropdownSkin {
    const DIR: &str = "bitmaps/multisetup/buttons/opponentbutts";
    let (closed, row, highlighted) = match col {
        Col::Control => (["oppobuttnorm", "oppobuttnorm_high", "oppobutthilit"], "oppoback", "oppoglow"),
        Col::Race => (["racebuttnorm", "racebuttnorm_high", "racebutthilit"], "raceback", "raceglow"),
        Col::Team => (["teambuttnorm", "teambuttnorm_high", "teambutthilit"], "teamback", "teamglow"),
    };
    DropdownSkin {
        closed: closed.map(|stem| load_button(vfs, DIR, stem, images)),
        row: load_button(vfs, DIR, row, images),
        highlighted_row: load_button(vfs, DIR, highlighted, images),
        embedded_arrow: true,
    }
}

type ShellDropdowns = Or<(With<SeatDrop>, With<OptionsDropdown>)>;

pub(crate) fn sync_dropdown_skins(
    mut commands: Commands,
    art: Res<ShellArt>,
    fields: Query<(Entity, Option<&SeatDrop>, Option<&DropdownSkin>), ShellDropdowns>,
) {
    // GraphicsOptions supplies the same medium-button family to the closed
    // graphics ComboBox and its pulldown (executable, static).
    let options = art.buttons.get(&ShellButton::Wide).map(|states| DropdownSkin {
        closed: [states[0].clone(), states[1].clone(), states[2].clone()],
        row: states[0].clone(),
        highlighted_row: states[1].clone(),
        embedded_arrow: false,
    });
    for (entity, seat, current) in &fields {
        let next = if let Some(seat) = seat { art.dropdowns.get(&seat.col) } else { options.as_ref() };
        if current == next {
            continue;
        }
        if let Some(skin) = next {
            commands.entity(entity).insert(skin.clone());
        } else {
            commands.entity(entity).remove::<DropdownSkin>();
        }
    }
}

/// Apply art to the slider track and move its thumb with the existing value.
pub(crate) fn sync_options_sliders(
    mut commands: Commands,
    art: Res<ShellArt>,
    theme: Res<Theme>,
    mut sliders: Query<(Entity, &Slider, &Children, &mut BackgroundColor, Option<&ImageNode>), With<OptionsSlider>>,
    mut fills: Query<&mut Visibility, With<Fill>>,
    mut thumbs: Query<(&mut Node, &mut ImageNode), (With<OptionsSliderThumb>, Without<OptionsSlider>)>,
) {
    let skin = art.slider.as_ref().and_then(|[track, thumb]| track.as_ref().zip(thumb.as_ref()));
    for (entity, slider, children, mut background, existing) in &mut sliders {
        for child in children.iter() {
            if let Ok(mut fill) = fills.get_mut(child) {
                fill.set_if_neq(if skin.is_some() { Visibility::Hidden } else { Visibility::Inherited });
            }
        }
        let current_thumb = children.iter().find(|&child| thumbs.contains(child));
        if let Some((track, thumb)) = skin {
            background.set_if_neq(BackgroundColor(Color::NONE));
            if existing.is_none_or(|node| node.image != *track) {
                commands.entity(entity).insert(backdrop_node(track));
            }
            // Keep the thumb inside the track at both ends.
            let fraction = ((slider.value - slider.min) / (slider.max - slider.min)).clamp(0.0, 1.0);
            let width = 100.0 * 9.0 / 183.0;
            let left = Val::Percent((100.0 - width) * fraction);
            if let Some(child) = current_thumb {
                if let Ok((mut node, mut image)) = thumbs.get_mut(child) {
                    if node.left != left { node.left = left; }
                    if image.image != *thumb { image.image = thumb.clone(); }
                }
            } else {
                commands.entity(entity).with_child((
                    OptionsSliderThumb,
                    Pickable::IGNORE,
                    backdrop_node(thumb),
                    Node {
                        position_type: PositionType::Absolute,
                        left,
                        width: Val::Percent(width),
                        height: Val::Percent(100.0),
                        ..default()
                    },
                ));
            }
        } else if existing.is_some() {
            background.set_if_neq(BackgroundColor(theme.track));
            commands.entity(entity).remove::<ImageNode>();
            if let Some(child) = current_thumb {
                commands.entity(child).despawn();
            }
        }
    }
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
    data: Res<crate::frontend::screens::ScreenData>,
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
    if mounted.is_changed() {
        *art = ShellArt::default();
    }
    art.enabled = true;
    if let Some(stem) = backdrop_stem(screen) {
        art.backdrops.entry(stem).or_insert_with(|| load_backdrop(&mounted.0, stem, &mut images));
    }
    if screen == Screen::Advanced {
        art.backdrops.entry(ADVANCED_PICTURE)
            .or_insert_with(|| load_backdrop(&mounted.0, ADVANCED_PICTURE, &mut images));
    }
    if screen == Screen::Setup {
        for col in [Col::Control, Col::Race, Col::Team] {
            art.dropdowns.entry(col).or_insert_with(|| dropdown_skin(&mounted.0, col, &mut images));
        }
    }
    art.sound_page = screen == Screen::SettingsPage(OptionsPage::Sound)
        && data.content.profile() == sta_content::Profile::Sta2Classic;
    if art.sound_page {
        art.backdrops.entry(SOUND_PICTURE).or_insert_with(|| load_backdrop(&mounted.0, SOUND_PICTURE, &mut images));
    }
    if matches!(screen, Screen::SettingsPage(OptionsPage::Sound | OptionsPage::Game | OptionsPage::Graphics))
        && art.slider.is_none()
    {
        // STANDARD_SLIDER's track and the installed horizontal tab artwork.
        art.slider = Some(["slider", "slidetab"].map(|stem| load_button(&mounted.0, SLIDER_DIRECTORY, stem, &mut images)));
    }
    if !paint_shell_buttons(screen) {
        return;
    }
    let extra: &[ShellButton] = match screen {
        Screen::Setup => &ShellButton::SETUP,
        Screen::SettingsPage(OptionsPage::Graphics) => &[ShellButton::OptionsBack, ShellButton::OptionsToggle],
        Screen::Settings | Screen::SettingsPage(_) => &[ShellButton::OptionsBack],
        _ => &[],
    };
    for &button in ShellButton::SUBMENU.iter().chain(extra) {
        art.buttons.entry(button).or_insert_with(|| {
            button.stems().map(|stem| load_button(&mounted.0, button.directory(), stem, &mut images))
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
    mut frames: Query<&mut Visibility, With<ShellFallbackFrame>>,
) {
    let screen = *screen.get();
    let layer = art.sound_page.then(|| art.backdrops.get(SOUND_PICTURE).and_then(Option::as_ref)).flatten()
        .or_else(|| backdrop_stem(screen).and_then(|stem| art.backdrops.get(stem)).and_then(Option::as_ref));
    let parent = roots.iter().find(|(_, mark)| mark.0 == screen).map(|(root, _)| {
        children.iter_descendants(root).find(|id| boxes.contains(*id)).unwrap_or(root)
    });
    let mut exists = false;
    for (id, mark, node, link) in &backdrops {
        if !exists && mark.0 == screen && parent == Some(link.parent())
            && layer.is_some_and(|want| node.image == *want)
        {
            exists = true;
        } else {
            commands.entity(id).despawn();
        }
    }
    let fallback = if layer.is_some() { Visibility::Hidden } else { Visibility::Inherited };
    for mut visible in &mut frames {
        visible.set_if_neq(fallback);
    }
    if let (Some(parent), Some(layer), false) = (parent, layer, exists) {
        let (x, y, w, h) = if screen == Screen::MapSelect && boxes.contains(parent) {
            let p = crate::frontend::screens::stock::layout::A2_MAP_PANEL;
            let design = crate::frontend::screens::stock::layout::DESIGN;
            (100.0 * p.x / design.x, 100.0 * p.y / design.y, 100.0 * p.w / design.x, 100.0 * p.h / design.y)
        } else if screen == Screen::MapSelect {
            (21.0, 13.0, 58.0, 74.0)
        } else {
            (0.0, 0.0, 100.0, 100.0)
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

fn backdrop_node(layer: &Handle<Image>) -> ImageNode {
    ImageNode {
        image: layer.clone(),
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
                Some(mut image) if image.image != *layer => *image = backdrop_node(layer),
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

fn paint_shell_buttons(screen: Screen) -> bool {
    matches!(screen, Screen::Setup | Screen::Advanced | Screen::MapSelect | Screen::Settings | Screen::SettingsPage(_))
}

fn button_for(screen: Screen, slot: Option<Slot>) -> ShellButton {
    match slot {
        Some(Slot::SpBack | Slot::SetupBack | Slot::OptionsBack) => ShellButton::Left,
        Some(Slot::SpLoad | Slot::Launch) => ShellButton::Right,
        Some(Slot::Advanced) => ShellButton::Wide,
        _ => match screen {
            Screen::MapSelect => ShellButton::SmallLeft,
            Screen::Settings => ShellButton::Wide,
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
        (Screen::Settings | Screen::SettingsPage(_), Some(Slot::OptionsBack)) => Some(ShellButton::OptionsBack),
        _ => None,
    }
}

type ButtonPaint = (
    &'static WidgetState, Option<&'static ShellButton>, Option<&'static ChildOf>,
    Option<&'static mut ImageNode>, &'static mut BackgroundColor, Has<ShellButtonImage>,
);

type ShellButtons = (Or<(With<UiButton>, With<ShellButton>)>, Without<GuiButton>);

/// Paint the existing native button entities, leaving labels and input states
/// with the widget kit. Only buttons owned by a frontend screen take shell art.
pub(crate) fn paint_buttons(
    mut commands: Commands,
    roots: Query<(Entity, &ScreenRoot)>,
    children: Query<&Children>,
    placed: Query<&Placed>,
    mut buttons: Query<ButtonPaint, ShellButtons>,
    art: Res<ShellArt>,
    theme: Res<Theme>,
) {
    for (root, screen) in &roots {
        if !paint_shell_buttons(screen.0) {
            continue;
        }
        for entity in children.iter_descendants(root) {
            let Ok((state, kind, parent, current, mut bg, supplied)) = buttons.get_mut(entity) else { continue };
            if current.is_some() && !supplied {
                continue;
            }
            let parent = parent.map(ChildOf::parent);
            let slot = parent.and_then(|parent| placed.get(parent).ok()).map(|placed| placed.0);
            let index = match state {
                WidgetState::Normal => 0,
                WidgetState::Hovered => 1,
                WidgetState::Pressed => 2,
                WidgetState::Disabled => 3,
            };
            let specific = kind.copied().or_else(|| specific_button(screen.0, slot));
            let fallback = button_for(screen.0, slot);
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
                    if kind == Some(&ShellButton::OptionsToggle) {
                        bg.0 = theme.button;
                    }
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
