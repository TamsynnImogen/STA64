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

// The Fleet Ops main form and Armada II shell open these stems (static).
pub(crate) const MAIN_PICTURE: &str = "bitmaps/main/mainbkgr";
pub(crate) const A2_MAIN_SINGLE_BIK: &str = "bitmaps/main/singleplayer.bik";
pub(crate) const A2_MAIN_INSTANT_BIK: &str = "bitmaps/main/instantaction.bik";
pub(crate) const A2_MAIN_MULTI_BIK: &str = "bitmaps/main/multiplayer.bik";
pub(crate) const A2_MAIN_OPTIONS: &str = "bitmaps/main/options";
pub(crate) const A2_MAIN_EXIT: &str = "bitmaps/main/exit";
pub(crate) const A2_MAIN_CREDITS: &str = "bitmaps/main/credits";
pub(crate) const STOCK_A2_SINGLE_PLAYER_PICTURE: &str = "bitmaps/single/singleplay";
// Stock Armada II SingleDlgProc draws a centre emblem panel, hover glow/emblem Binks, and separate lower-row card art (static).
pub(crate) const A2_SP_CENTER: &str = "bitmaps/single/center";
pub(crate) const A2_SP_CARD0_HOVER_BIK: &str = "bitmaps/single/tutorialglow.bik";
pub(crate) const A2_SP_CARD1_HOVER_BIK: &str = "bitmaps/single/fedglow.bik";
pub(crate) const A2_SP_CARD2_HOVER_BIK: &str = "bitmaps/single/klingonglow.bik";
pub(crate) const A2_SP_CARD3_HOVER_BIK: &str = "bitmaps/single/borgglow.bik";
pub(crate) const A2_SP_EMBLEM0_BIK: &str = "bitmaps/single/starfleetsymbol.bik";
pub(crate) const A2_SP_EMBLEM1_BIK: &str = "bitmaps/single/fedsymbol.bik";
pub(crate) const A2_SP_EMBLEM2_BIK: &str = "bitmaps/single/klingonsymbol.bik";
pub(crate) const A2_SP_EMBLEM3_BIK: &str = "bitmaps/single/borgsymbol.bik";
pub(crate) const A2_SP_CARD2_LOCKED: &str = "bitmaps/single/klingongray";
pub(crate) const A2_SP_CARD3_LOCKED: &str = "bitmaps/single/borggray";
pub(crate) const A2_SP_CARD2_OPEN: &str = "bitmaps/single/klingon.bik";
pub(crate) const A2_SP_CARD3_OPEN: &str = "bitmaps/single/borg.bik";
pub(crate) const STOCK_A2_MISSION_LIST_PICTURE: &str = "bitmaps/missionselect/missionselectbg";
pub(crate) const SETUP_PICTURE: &str = "bitmaps/multisetup/instactionbkg";
// Armada II's Advanced dialog loads a separate panel over Game Setup (executable, static).
pub(crate) const ADVANCED_PICTURE: &str = "bitmaps/multisetup/advanced/advancebkg";
const MAP_PICKER_PICTURE: &str = "bitmaps/multisetup/mapselect/mapselectbkg";
pub(crate) const OPTIONS_PICTURE: &str = "bitmaps/backgrounds/optionsbg";
// Fleet Operations VCL forms and dialogs open dedicated backdrops per screen (static + data).
const FO_GRAPHICS_PICTURE: &str = "bitmaps/backgrounds/graphicbg";
const FO_SOUND_PICTURE: &str = "bitmaps/backgrounds/soundoptionsbackgroundscreen";
const FO_GAME_PICTURE: &str = "bitmaps/backgrounds/gameoptbg";
const FO_MODS_PICTURE: &str = "bitmaps/backgrounds/modoptbg";
const FO_MAP_EDITOR_PICTURE: &str = "bitmaps/backgrounds/mapeditbg";
pub(crate) const FO_LOAD_PICTURE: &str = "bitmaps/backgrounds/loadgamebg";
pub(crate) const FO_SAVE_PICTURE: &str = "bitmaps/backgrounds/savegamebg";
pub(crate) const A2_LOAD_SAVE_PICTURE: &str = "bitmaps/backgrounds/loadsavebg";
pub(crate) const FO_WARNING_PICTURE: &str = "bitmaps/backgrounds/dlg2buttbg";
// Sound requests the shared connection-screen bitmap (executable, static).
const CONNECTION_PICTURE: &str = "bitmaps/multiconnect/multiplayerconnectionscreen";
const LOBBY_PICTURE: &str = "bitmaps/multisetup/multiplaysetupbkg";
const SLIDER_DIRECTORY: &str = "bitmaps/sharedbuttons/sliders";

/// Armada II's DrawTransparentBitmap keys this color (executable, static).
const SHELL_COLOR_KEY: [u8; 3] = [255, 0, 255];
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
            Self::OptionsToggle => ["dlg1button", "dlg1button_high", "dlg1buttonh", ""],
        }
    }

    /// Preferred Fleet Operations directory + stems tried before [`Self::stems`] when mounted (static + data).
    fn fo_stems(self) -> Option<(&'static str, [&'static str; 4])> {
        match self {
            // Fleet Operations' main and options columns use the wider 241x30 pill art.
            Self::Main => Some(("bitmaps/sharedbuttons", ["middlemediumbut", "middlemediumbut_high", "middlemediumbuth", "middlemediumbut_dis"])),
            // Fleet Operations' footer/back, setup back, and map-select action buttons use the 152x22 pill art.
            Self::OptionsBack | Self::SetupBack | Self::SmallLeft | Self::SmallRight => {
                Some(("bitmaps/sharedbuttons", ["button1", "button1_hoover", "button1_down", "button1_disabled"]))
            }
            // Fleet Operations' setup advanced toggle uses optbuttnorm (read from data).
            Self::SetupAdvanced => Some(("bitmaps/multisetup/buttons", ["optbuttnorm", "optbuttnorm_high", "optbutthilit", ""])),
            _ => None,
        }
    }
}

fn backdrop_stems(screen: Screen, fleet_ops: bool) -> &'static [&'static str] {
    match screen {
        Screen::Main => &[MAIN_PICTURE],
        Screen::SinglePlayer => &[STOCK_A2_SINGLE_PLAYER_PICTURE],
        Screen::Missions => &[STOCK_A2_SINGLE_PLAYER_PICTURE, STOCK_A2_MISSION_LIST_PICTURE],
        Screen::Setup | Screen::Advanced => &[SETUP_PICTURE],
        Screen::MapSelect => &[MAP_PICKER_PICTURE],
        Screen::MapEditorPicker if fleet_ops => &[FO_MAP_EDITOR_PICTURE, MAP_PICKER_PICTURE],
        Screen::MapEditorPicker => &[MAP_PICKER_PICTURE],
        Screen::Settings => &[OPTIONS_PICTURE],
        Screen::SettingsPage(OptionsPage::Graphics) if fleet_ops => &[FO_GRAPHICS_PICTURE, OPTIONS_PICTURE],
        Screen::SettingsPage(OptionsPage::Sound) if fleet_ops => &[FO_SOUND_PICTURE, OPTIONS_PICTURE],
        Screen::SettingsPage(OptionsPage::Game) if fleet_ops => &[FO_GAME_PICTURE, OPTIONS_PICTURE],
        Screen::SettingsPage(_) => &[OPTIONS_PICTURE],
        Screen::Multiplayer | Screen::HostGame | Screen::JoinGame => &[CONNECTION_PICTURE],
        Screen::Lobby => &[LOBBY_PICTURE],
        Screen::ModSelect if fleet_ops => &[FO_MODS_PICTURE],
        Screen::Briefing | Screen::Debrief | Screen::ModSelect => &[],
    }
}

struct BackdropImage {
    image: Handle<Image>,
    opacity: f32,
    /// Width over height of the picture, for fitting it to the screen's box.
    aspect: f32,
}

/// Pictures drawn as a panel over the screen (a dialog or a list window), not as its backdrop.
fn is_panel_picture(stem: &str) -> bool {
    matches!(stem, ADVANCED_PICTURE | MAP_PICKER_PICTURE | STOCK_A2_MISSION_LIST_PICTURE)
}

/// Backdrops are opaque, with no scene behind them; panel pictures blend as they are authored.
fn backdrop_opacity(stem: &str, authored: bool, solid_panel: bool, cutout: bool) -> f32 {
    if !is_panel_picture(stem) || authored || solid_panel {
        1.0
    } else if cutout {
        KEYED_BACKDROP_ALPHA
    } else {
        OPAQUE_BACKDROP_ALPHA
    }
}

/// An optional, separate mount used only to resolve shell pictures and buttons.
#[derive(Resource)]
pub(crate) struct ShellArtSource(pub Vfs);

/// Resolved files, including absences, are cached for the current mount.
#[derive(Resource, Default)]
pub(crate) struct ShellArt {
    backdrops: HashMap<&'static str, Option<BackdropImage>>,
    extras: HashMap<&'static str, Option<Handle<Image>>>,
    dropdowns: HashMap<Col, DropdownSkin>,
    buttons: HashMap<ShellButton, [Option<Handle<Image>>; 4]>,
    slider: Option<[Option<Handle<Image>>; 2]>,
    sound_page: bool,
    sound_backdrop: Option<Option<BackdropImage>>,
    enabled: bool,
    using_override: bool,
    overlay_mount: bool,
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ShellBackdrop(pub Screen);

/// A backdrop that fills its screen's box by its own aspect (width over height), centred.
#[derive(Component, Clone, Copy)]
pub(crate) struct BackdropAspect(f32);

/// Black behind a fitted backdrop, over the whole window, so no scene shows around the picture.
#[derive(Component)]
pub(crate) struct ShellBackdropBars;

/// Native framing for an art-aligned screen when its mounted backdrop is absent.
#[derive(Component)]
pub(crate) struct ShellFallbackFrame;

/// The Advanced dialog's frame, with its fill used when the artwork is absent.
#[derive(Component)]
pub(crate) struct AdvancedBackdrop(pub Color);

/// The Select Mission modal frame, drawn over the Single Player backdrop.
#[derive(Component)]
pub(crate) struct MissionSelectBackdrop(pub Color);

/// Stock Armada II main-menu bottom-right cluster highlight overlay (`330x210`; static).
#[derive(Component)]
pub(crate) struct A2MainClusterOverlay;

/// Which highlight stem to display on [`A2MainClusterOverlay`] when this button is hovered or focused.
#[derive(Component, Clone, Copy)]
pub(crate) struct A2ClusterHot(pub &'static str);

/// Stock Armada II Single Player overlay image (`center.bmp` or lower-row campaign art; static).
#[derive(Component, Clone, Copy)]
pub(crate) struct A2SingleOverlay(pub &'static str);

/// Stock Armada II button that plays a looping Bink clip over its own rectangle when hovered or
/// focused, and optionally a faction emblem Bink into [`A2SingleEmblemOverlay`] (static).
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct A2HoverBik {
    pub path: &'static str,
    pub emblem: Option<&'static str>,
}

/// Child overlay inside an [`A2HoverBik`] button that displays the active looping hover Bink.
#[derive(Component)]
pub(crate) struct A2HoverBikOverlay;

/// Single Player centre emblem overlay (`84x84` at `358,244`; SingleDlgProc, static).
#[derive(Component)]
pub(crate) struct A2SingleEmblemOverlay;

/// Tracks the active looping hover Bink(s) for stock Armada II shell buttons.
#[derive(Resource, Default)]
pub(crate) struct A2HoverBikState {
    primary: Option<(Entity, &'static str, crate::media::MovieId, Handle<Image>)>,
    emblem: Option<(&'static str, crate::media::MovieId, Handle<Image>)>,
}

/// Tracks the ImageNode supplied by this painter so existing widget images can
/// keep their own painters and a mount switch can restore the kit fallback.
#[derive(Component)]
pub(crate) struct ShellButtonImage;

/// Shell button art applied to an overlay menu button (in-game menu, save/load, confirm modal)
/// outside the frontend's [`ScreenRoot`] hierarchy.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct OverlayShellButton(pub ShellButton);

impl ShellArt {
    /// Load and cache a backdrop picture from the mounted VFS for an overlay screen.
    pub(crate) fn overlay_backdrop(
        &mut self,
        stem: &'static str,
        vfs: &Vfs,
        images: &mut Assets<Image>,
    ) -> Option<Handle<Image>> {
        self.backdrops
            .entry(stem)
            .or_insert_with(|| load_backdrop(vfs, stem, false, false, images))
            .as_ref()
            .map(|layer| layer.image.clone())
    }

    /// Load and cache button state images from the mounted VFS for an overlay screen.
    pub(crate) fn overlay_button(
        &mut self,
        kind: ShellButton,
        fleet_ops: bool,
        vfs: &Vfs,
        images: &mut Assets<Image>,
    ) -> [Option<Handle<Image>>; 4] {
        self.buttons
            .entry(kind)
            .or_insert_with(|| {
                let fallback = kind.stems();
                let preferred = fleet_ops.then(|| kind.fo_stems()).flatten();
                std::array::from_fn(|i| {
                    preferred
                        .and_then(|(dir, stems)| load_button(vfs, dir, stems[i], images))
                        .or_else(|| load_button(vfs, kind.directory(), fallback[i], images))
                })
            })
            .clone()
    }
}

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

fn read(vfs: &Vfs, stem: &str) -> Option<(Rgba, &'static str)> {
    let mut choices: Vec<_> = EXTENSIONS.iter().filter_map(|&ext| {
        let path = format!("{stem}.{ext}");
        let (layer, source) = vfs.resolve(&path)?;
        Some((layer, source, path, ext))
    }).collect();
    // An alternate image format in a mod can override a base-layer bitmap.
    choices.sort_by_key(|(layer, ..)| *layer);
    choices.into_iter().find_map(|(layer, source, path, ext)| {
        let bytes = vfs.read_from(layer, source).ok()?;
        decode(&path, ext, &bytes).map(|rgba| (rgba, ext))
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

fn load_backdrop(vfs: &Vfs, stem: &str, overlay: bool, options_sound: bool, images: &mut Assets<Image>) -> Option<BackdropImage> {
    let (mut rgba, extension) = read(vfs, stem)?;
    let authored = rgba.has_alpha && rgba.pixels.chunks_exact(4).any(|pixel| pixel[3] != 255);
    // The legacy menu BMPs use black for the space around the drawn panels.
    // Leave that part of the live scene clear and blend the drawn surfaces over it.
    let keyed = overlay && !authored && extension == "bmp" && matches!(stem, ADVANCED_PICTURE | MAP_PICKER_PICTURE);
    let mut cutout = false;
    if keyed {
        for pixel in rgba.pixels.chunks_exact_mut(4) {
            if pixel[..3] == [0, 0, 0] {
                pixel[3] = 0;
                cutout = true;
            }
        }
    }
    if !overlay {
        apply_shell_key(&mut rgba);
    }
    let native_panel = options_sound || matches!(stem, SETUP_PICTURE | ADVANCED_PICTURE | OPTIONS_PICTURE | MAP_PICKER_PICTURE);
    let opacity = backdrop_opacity(stem, authored, !overlay && native_panel, cutout);
    let aspect = rgba.width as f32 / rgba.height.max(1) as f32;
    Some(BackdropImage {
        image: upload(rgba, images),
        opacity,
        aspect,
    })
}

fn load_extra(vfs: &Vfs, stem_or_path: &str, images: &mut Assets<Image>) -> Option<Handle<Image>> {
    if stem_or_path.ends_with(".bik") {
        let bytes = vfs.read(stem_or_path)?.ok()?;
        let mut movie = sta_media::Movie::open_bytes(bytes).ok()?;
        let frame = movie.next_video_frame().ok()??;
        let rgba = Rgba {
            width: frame.width(),
            height: frame.height(),
            pixels: frame.to_rgba(),
            has_alpha: false,
        };
        return Some(upload(rgba, images));
    }
    let (mut rgba, _) = read(vfs, stem_or_path)?;
    apply_shell_key(&mut rgba);
    Some(upload(rgba, images))
}

fn load_button(vfs: &Vfs, directory: &str, stem: &str, images: &mut Assets<Image>) -> Option<Handle<Image>> {
    if stem.is_empty() {
        return None;
    }
    let (mut rgba, _) = read(vfs, &format!("{directory}/{stem}"))?;
    // The original uses fixed fuchsia transparency for the shell button mask.
    for pixel in rgba.pixels.chunks_exact_mut(4) {
        if pixel[..3] == [255, 0, 255] {
            // Clear hidden RGB too, so filtering along a cutout cannot tint the edge.
            pixel.fill(0);
        }
    }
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
#[allow(clippy::type_complexity)]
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
    mounts: (Option<Res<Mounted>>, Option<Res<ShellArtSource>>),
    images: Option<ResMut<Assets<Image>>>,
    profile: Option<Res<UiProfile>>,
    cfg: Res<ScreensConfig>,
    screen: Res<State<Screen>>,
    data: Res<crate::frontend::screens::ScreenData>,
    mut art: ResMut<ShellArt>,
) {
    let (mounted, override_art) = mounts;
    let enabled = cfg.layout == ScreenLayout::Stock && drawn_under(profile.as_deref());
    let (Some(mounted), Some(mut images), true) = (mounted, images, enabled) else {
        if art.enabled {
            *art = ShellArt::default();
        }
        return;
    };
    let screen = *screen.get();
    let override_art = override_art.filter(|_| native_panel(screen));
    let overlay_mount = matches!(profile.as_deref(), Some(UiProfile::FleetOps));
    if mounted.is_changed() || art.using_override != override_art.is_some() || art.overlay_mount != overlay_mount
        || override_art.as_ref().is_some_and(|source| source.is_changed())
    {
        *art = ShellArt::default();
    }
    art.enabled = true;
    art.using_override = override_art.is_some();
    art.overlay_mount = overlay_mount;
    let sources = override_art.iter().map(|source| (&source.0, true)).chain([(&mounted.0, overlay_mount)]);
    let mut backdrop = |stem, options_sound| sources.clone().find_map(|(vfs, overlay)| load_backdrop(vfs, stem, overlay, options_sound, &mut images));
    for &stem in backdrop_stems(screen, overlay_mount) {
        art.backdrops.entry(stem).or_insert_with(|| backdrop(stem, false));
        if art.backdrops.get(stem).is_some_and(Option::is_some) {
            break;
        }
    }
    if screen == Screen::Advanced {
        art.backdrops.entry(ADVANCED_PICTURE).or_insert_with(|| backdrop(ADVANCED_PICTURE, false));
    }
    if screen == Screen::Missions {
        art.backdrops.entry(STOCK_A2_MISSION_LIST_PICTURE).or_insert_with(|| backdrop(STOCK_A2_MISSION_LIST_PICTURE, false));
    }
    art.sound_page = screen == Screen::SettingsPage(OptionsPage::Sound)
        && data.content.profile() == sta_content::Profile::Sta2Classic;
    if art.sound_page {
        art.sound_backdrop.get_or_insert_with(|| backdrop(CONNECTION_PICTURE, true));
    }
    if screen == Screen::Main && !overlay_mount {
        for stem in [A2_MAIN_OPTIONS, A2_MAIN_EXIT, A2_MAIN_CREDITS] {
            art.extras.entry(stem).or_insert_with(|| load_extra(&mounted.0, stem, &mut images));
        }
    }
    if screen == Screen::SinglePlayer && !overlay_mount {
        for stem in [A2_SP_CENTER, A2_SP_CARD2_LOCKED, A2_SP_CARD3_LOCKED, A2_SP_CARD2_OPEN, A2_SP_CARD3_OPEN] {
            art.extras.entry(stem).or_insert_with(|| load_extra(&mounted.0, stem, &mut images));
        }
    }
    if screen == Screen::Setup {
        for col in [Col::Control, Col::Race, Col::Team] {
            art.dropdowns.entry(col).or_insert_with(|| dropdown_skin(&mounted.0, col, &mut images));
        }
    }
    if matches!(screen, Screen::SettingsPage(OptionsPage::Sound | OptionsPage::Game | OptionsPage::Graphics))
        && art.slider.is_none()
    {
        // STANDARD_SLIDER's track and the installed horizontal tab artwork.
        art.slider = Some(["slider", "slidetab"].map(|stem| load_button(&mounted.0, SLIDER_DIRECTORY, stem, &mut images)));
    }
    let buttons: &[ShellButton] = if screen == Screen::Main { &[ShellButton::Main] } else { &ShellButton::SUBMENU };
    let extra: &[ShellButton] = match screen {
        Screen::Setup => &ShellButton::SETUP,
        Screen::SettingsPage(OptionsPage::Graphics) => &[ShellButton::OptionsBack, ShellButton::OptionsToggle],
        Screen::Settings => &[ShellButton::Main, ShellButton::OptionsBack],
        Screen::SettingsPage(_) | Screen::ModSelect => &[ShellButton::OptionsBack],
        _ => &[],
    };
    for &button in buttons.iter().chain(extra) {
        art.buttons.entry(button).or_insert_with(|| {
            let fallback = button.stems();
            let preferred = overlay_mount.then(|| button.fo_stems()).flatten();
            std::array::from_fn(|i| {
                let first = preferred.and_then(|(dir, stems)| {
                    sources.clone().find_map(|(vfs, _)| load_button(vfs, dir, stems[i], &mut images))
                });
                first.or_else(|| {
                    sources.clone().find_map(|(vfs, _)| load_button(vfs, button.directory(), fallback[i], &mut images))
                })
            })
        });
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn sync_backdrop(
    mut commands: Commands,
    screen: Res<State<Screen>>,
    art: Res<ShellArt>,
    roots: Query<(Entity, &ScreenRoot)>,
    children: Query<&Children>,
    boxes: Query<(), With<StockBoxNode>>,
    backdrops: Query<(Entity, &ShellBackdrop, &ImageNode, &ChildOf)>,
    bars: Query<Entity, With<ShellBackdropBars>>,
    mut frames: Query<&mut Visibility, With<ShellFallbackFrame>>,
) {
    let screen = *screen.get();
    let resolved = backdrop_stems(screen, art.overlay_mount)
        .iter()
        .find_map(|&stem| art.backdrops.get(stem).and_then(Option::as_ref).map(|img| (stem, img)));
    let layer = art.sound_page.then(|| art.sound_backdrop.as_ref().and_then(Option::as_ref)).flatten()
        .or_else(|| resolved.map(|(_, img)| img));
    let resolved_stem = resolved.map(|(stem, _)| stem);
    let root = roots.iter().find(|(_, mark)| mark.0 == screen).map(|(root, _)| root);
    let parent = root.map(|root| children.iter_descendants(root).find(|id| boxes.contains(*id)).unwrap_or(root));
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
    if !exists {
        for id in &bars {
            commands.entity(id).despawn();
        }
    }
    let fallback = if layer.is_some() { Visibility::Hidden } else { Visibility::Inherited };
    for mut visible in &mut frames {
        visible.set_if_neq(fallback);
    }
    if let (Some(parent), Some(layer), false) = (parent, layer, exists) {
        let (x, y, w, h) = if screen == Screen::MapSelect && boxes.contains(parent) {
            let p = if art.overlay_mount {
                crate::frontend::screens::stock::layout::FO_MAP_PANEL
            } else {
                crate::frontend::screens::stock::layout::A2_MAP_PANEL
            };
            let design = crate::frontend::screens::stock::layout::DESIGN;
            (100.0 * p.x / design.x, 100.0 * p.y / design.y, 100.0 * p.w / design.x, 100.0 * p.h / design.y)
        } else {
            match screen {
                // the narrow modal list, centred in the box (only when not backed by full-screen singleplay art)
                Screen::Missions if resolved_stem != Some(STOCK_A2_SINGLE_PLAYER_PICTURE) => (26.5, 4.0, 47.0, 92.0),
                Screen::MapSelect => (21.0, 13.0, 58.0, 74.0),
                Screen::MapEditorPicker if resolved_stem != Some(FO_MAP_EDITOR_PICTURE) => (21.0, 13.0, 58.0, 74.0),
                _ => (0.0, 0.0, 100.0, 100.0),
            }
        };
        let full = (x, y, w, h) == (0.0, 0.0, 100.0, 100.0) && boxes.contains(parent);
        let mut child = commands.spawn((
            ShellBackdrop(screen),
            Name::new("shell backdrop"),
            panel_node(layer),
            Node {
                position_type: PositionType::Absolute,
                left: Val::Percent(x),
                top: Val::Percent(y),
                width: Val::Percent(w),
                height: Val::Percent(h),
                ..default()
            },
            Pickable::IGNORE,
        ));
        if full {
            child.insert(BackdropAspect(layer.aspect));
        }
        let child = child.id();
        commands.entity(parent).insert_children(0, &[child]);
        if let (true, Some(root)) = (full, root) {
            let bars = commands.spawn((
                ShellBackdropBars,
                Name::new("shell backdrop bars"),
                Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), height: Val::Percent(100.0), ..default() },
                BackgroundColor(Color::BLACK),
                Pickable::IGNORE,
            )).id();
            commands.entity(root).insert_children(0, &[bars]);
        }
    }
}

/// Keep a fitted backdrop at its own aspect inside its box, centred (never stretched).
pub(crate) fn fit_backdrops(
    boxes: Query<&Node, (With<StockBoxNode>, Without<BackdropAspect>)>,
    mut pictures: Query<(&ChildOf, &BackdropAspect, &mut Node), Without<StockBoxNode>>,
) {
    for (link, aspect, mut node) in &mut pictures {
        let Ok(parent) = boxes.get(link.parent()) else { continue };
        let (Val::Px(w), Val::Px(h)) = (parent.width, parent.height) else { continue };
        let [left, top, width, height] = crate::frontend::screens::stock::layout::contain_fit(Vec2::new(w, h), aspect.0).map(|f| Val::Percent(100.0 * f));
        if (node.left, node.top, node.width, node.height) != (left, top, width, height) {
            (node.left, node.top, node.width, node.height) = (left, top, width, height);
        }
    }
}

fn backdrop_node(layer: &Handle<Image>) -> ImageNode {
    ImageNode {
        image: layer.clone(),
        image_mode: NodeImageMode::Stretch,
        ..default()
    }
}

fn panel_node(layer: &BackdropImage) -> ImageNode {
    ImageNode { color: Color::WHITE.with_alpha(layer.opacity), ..backdrop_node(&layer.image) }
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
                Some(mut image) if image.image != layer.image => *image = panel_node(layer),
                None => {
                    commands.entity(entity).insert(panel_node(layer));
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

pub(crate) fn sync_mission_backdrop(
    mut commands: Commands,
    art: Res<ShellArt>,
    mut panels: Query<(Entity, &MissionSelectBackdrop, &mut BackgroundColor, Option<&mut ImageNode>)>,
) {
    let layer = art.backdrops.get(STOCK_A2_MISSION_LIST_PICTURE).and_then(Option::as_ref);
    for (entity, fallback, mut background, current) in &mut panels {
        if let Some(layer) = layer {
            if background.0 != Color::NONE {
                background.0 = Color::NONE;
            }
            let opaque = ImageNode { color: Color::WHITE, ..backdrop_node(&layer.image) };
            match current {
                Some(mut image) if image.image != layer.image => *image = opaque,
                None => {
                    commands.entity(entity).insert(opaque);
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

pub(crate) fn sync_a2_main_cluster(
    mut commands: Commands,
    art: Res<ShellArt>,
    focus: Res<crate::ui::theme::KitFocus>,
    hot_buttons: Query<(Entity, &WidgetState, &A2ClusterHot)>,
    mut overlays: Query<(Entity, &mut Visibility, Option<&mut ImageNode>), With<A2MainClusterOverlay>>,
) {
    let active_stem = hot_buttons.iter().find_map(|(entity, state, hot)| {
        let active = matches!(state, WidgetState::Hovered | WidgetState::Pressed) || focus.0 == Some(entity);
        active.then_some(hot.0)
    });
    let image = active_stem.and_then(|stem| art.extras.get(stem).and_then(Option::as_ref));
    for (entity, mut vis, current) in &mut overlays {
        if let Some(handle) = image {
            vis.set_if_neq(Visibility::Inherited);
            match current {
                Some(mut node) if node.image != *handle => node.image = handle.clone(),
                None => {
                    commands.entity(entity).insert(backdrop_node(handle));
                }
                _ => {}
            }
        } else {
            vis.set_if_neq(Visibility::Hidden);
        }
    }
}

pub(crate) fn sync_a2_single_overlays(
    mut commands: Commands,
    art: Res<ShellArt>,
    mut overlays: Query<(Entity, &A2SingleOverlay, Option<&mut ImageNode>)>,
) {
    for (entity, A2SingleOverlay(stem), current) in &mut overlays {
        let Some(handle) = art.extras.get(stem).and_then(Option::as_ref) else { continue };
        match current {
            Some(mut node) if node.image != *handle => node.image = handle.clone(),
            None => {
                commands.entity(entity).insert(backdrop_node(handle));
            }
            _ => {}
        }
    }
}

fn blank_panel_image(images: &mut Assets<Image>) -> Handle<Image> {
    let mut image = Image::new(
        Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
        TextureDimension::D2,
        vec![0, 0, 0, 0],
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    image.sampler = ImageSampler::linear();
    images.add(image)
}

/// Play looping Bink animations for hovered/focused stock Armada II Main Menu and Single Player
/// controls, plus the Single Player centre faction emblem, stopping them when focus leaves.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn sync_a2_hover_biks(
    mut commands: Commands,
    art: Res<ShellArt>,
    focus: Res<crate::ui::theme::KitFocus>,
    mut state: ResMut<A2HoverBikState>,
    buttons: Query<(Entity, &WidgetState, &A2HoverBik, Option<&Children>)>,
    mut overlays: Query<(Entity, &mut Visibility, Option<&mut ImageNode>), (With<A2HoverBikOverlay>, Without<A2SingleEmblemOverlay>)>,
    mut emblems: Query<(Entity, &mut Visibility, Option<&mut ImageNode>), (With<A2SingleEmblemOverlay>, Without<A2HoverBikOverlay>)>,
    (mut images, mut ids, mut play, mut stop): (
        Option<ResMut<Assets<Image>>>,
        Option<ResMut<crate::media::MovieIds>>,
        Option<ResMut<Messages<crate::media::PlayMovie>>>,
        Option<ResMut<Messages<crate::media::StopMovie>>>,
    ),
) {
    let active = if art.enabled && !art.overlay_mount {
        buttons.iter().find_map(|(entity, ws, bik, _)| {
            let hot = (*ws != WidgetState::Disabled)
                && (matches!(ws, WidgetState::Hovered | WidgetState::Pressed) || focus.0 == Some(entity));
            hot.then_some((entity, *bik))
        })
    } else {
        None
    };

    // Update primary button Bink playback.
    let want_primary = active.map(|(e, b)| (e, b.path));
    let same_primary = state.primary.as_ref().map(|(e, p, ..)| (*e, *p)) == want_primary;
    if !same_primary {
        if let Some((_, _, id, _)) = state.primary.take()
            && let Some(stop) = stop.as_deref_mut()
        {
            stop.write(crate::media::StopMovie(Some(id)));
        }
        if let Some((entity, path)) = want_primary
            && let (Some(images), Some(ids), Some(play)) = (images.as_deref_mut(), ids.as_deref_mut(), play.as_deref_mut())
        {
            let handle = blank_panel_image(images);
            let id = ids.next();
            play.write(crate::media::PlayMovie {
                id,
                name: path.to_owned(),
                target: crate::media::MovieTarget::Panel(handle.clone()),
                skippable: false,
                plays: -1,
            });
            state.primary = Some((entity, path, id, handle));
        }
    }

    // Show the active primary overlay and hide all others.
    let active_overlay_child = state.primary.as_ref().and_then(|(btn, _, _, h)| {
        let (_, _, _, children) = buttons.get(*btn).ok()?;
        let child = children?.iter().find(|c| overlays.contains(*c))?;
        Some((child, h.clone()))
    });
    for (ov_entity, mut vis, current) in &mut overlays {
        if let Some((want_entity, ref handle)) = active_overlay_child
            && ov_entity == want_entity
        {
            vis.set_if_neq(Visibility::Inherited);
            match current {
                Some(mut node) if node.image != *handle => node.image = handle.clone(),
                None => {
                    commands.entity(ov_entity).insert(backdrop_node(handle));
                }
                _ => {}
            }
        } else {
            vis.set_if_neq(Visibility::Hidden);
        }
    }

    // Update Single Player centre emblem Bink playback.
    let want_emblem = active.and_then(|(_, b)| b.emblem);
    let same_emblem = state.emblem.as_ref().map(|(p, ..)| *p) == want_emblem;
    if !same_emblem {
        if let Some((_, id, _)) = state.emblem.take()
            && let Some(stop) = stop.as_deref_mut()
        {
            stop.write(crate::media::StopMovie(Some(id)));
        }
        if let Some(path) = want_emblem
            && let (Some(images), Some(ids), Some(play)) = (images.as_deref_mut(), ids.as_deref_mut(), play.as_deref_mut())
        {
            let handle = blank_panel_image(images);
            let id = ids.next();
            play.write(crate::media::PlayMovie {
                id,
                name: path.to_owned(),
                target: crate::media::MovieTarget::Panel(handle.clone()),
                skippable: false,
                plays: -1,
            });
            state.emblem = Some((path, id, handle));
        }
    }

    let emblem_handle = state.emblem.as_ref().map(|(_, _, h)| h.clone());
    for (em_entity, mut vis, current) in &mut emblems {
        if let Some(ref handle) = emblem_handle {
            vis.set_if_neq(Visibility::Inherited);
            match current {
                Some(mut node) if node.image != *handle => node.image = handle.clone(),
                None => {
                    commands.entity(em_entity).insert(backdrop_node(handle));
                }
                _ => {}
            }
        } else {
            vis.set_if_neq(Visibility::Hidden);
        }
    }
}

/// Stop any active hover Bink animations when leaving the front end.
pub(crate) fn stop_a2_hover_biks(
    mut state: ResMut<A2HoverBikState>,
    mut stop: Option<ResMut<Messages<crate::media::StopMovie>>>,
) {
    if let Some((_, _, id, _)) = state.primary.take()
        && let Some(stop) = stop.as_deref_mut()
    {
        stop.write(crate::media::StopMovie(Some(id)));
    }
    if let Some((_, id, _)) = state.emblem.take()
        && let Some(stop) = stop.as_deref_mut()
    {
        stop.write(crate::media::StopMovie(Some(id)));
    }
}

fn native_panel(screen: Screen) -> bool {
    matches!(screen, Screen::Setup | Screen::Advanced | Screen::MapSelect | Screen::Settings | Screen::SettingsPage(_))
}

fn button_for(screen: Screen, slot: Option<Slot>) -> ShellButton {
    match slot {
        Some(Slot::SpBack | Slot::SetupBack | Slot::OptionsBack) => ShellButton::Left,
        Some(Slot::SpLoad | Slot::Launch) => ShellButton::Right,
        Some(Slot::Advanced) => ShellButton::Wide,
        _ => match screen {
            Screen::Main => ShellButton::Main,
            Screen::Missions | Screen::MapSelect | Screen::MapEditorPicker => ShellButton::SmallLeft,
            Screen::Multiplayer | Screen::HostGame | Screen::JoinGame | Screen::Settings => ShellButton::Wide,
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

type ShellButtons = (
    Or<(With<UiButton>, With<ShellButton>)>,
    Without<GuiButton>,
    Without<crate::frontend::screens::stock::PictureCard>,
);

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

type OverlayButtonPaint = (
    Entity,
    &'static WidgetState,
    &'static OverlayShellButton,
    Option<&'static mut ImageNode>,
    &'static mut BackgroundColor,
);

/// Paints overlay buttons (in-game menu, save/load, confirm modals) using mounted shell art.
pub(crate) fn paint_overlay_buttons(
    mut commands: Commands,
    mounted: Option<Res<Mounted>>,
    profile: Option<Res<UiProfile>>,
    mut art: ResMut<ShellArt>,
    mut images: Option<ResMut<Assets<Image>>>,
    mut buttons: Query<OverlayButtonPaint, Without<GuiButton>>,
) {
    let (Some(mounted), Some(images)) = (mounted, images.as_deref_mut()) else { return };
    let (stock, fleet_ops) = match profile.as_deref() {
        Some(UiProfile::FleetOps) => (true, true),
        Some(UiProfile::Armada2) => (true, false),
        _ => (false, false),
    };
    if !stock {
        return;
    }
    for (entity, state, OverlayShellButton(kind), current, mut bg) in &mut buttons {
        let states = art.overlay_button(*kind, fleet_ops, &mounted.0, images);
        let index = match state {
            WidgetState::Normal => 0,
            WidgetState::Hovered => 1,
            WidgetState::Pressed => 2,
            WidgetState::Disabled => 3,
        };
        let Some(image) = states[index].as_ref().or(states[0].as_ref()) else { continue };
        let color = if index == 3 && states[3].is_none() {
            Color::srgb(0.45, 0.45, 0.45)
        } else {
            Color::WHITE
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

#[cfg(test)]
mod tests {
    use super::{ADVANCED_PICTURE, MAIN_PICTURE, OPTIONS_PICTURE, STOCK_A2_MISSION_LIST_PICTURE, apply_shell_key, backdrop_opacity, decode};
    use image::{DynamicImage, ImageFormat, RgbImage, RgbaImage};
    use std::io::Cursor;

    #[test]
    fn backdrops_are_opaque_and_panel_pictures_keep_their_blend() {
        for stem in [MAIN_PICTURE, OPTIONS_PICTURE, super::SETUP_PICTURE, super::CONNECTION_PICTURE] {
            assert_eq!(backdrop_opacity(stem, false, false, false), 1.0, "{stem}");
            assert_eq!(backdrop_opacity(stem, false, false, true), 1.0, "{stem}");
        }
        for stem in [ADVANCED_PICTURE, STOCK_A2_MISSION_LIST_PICTURE] {
            assert!(backdrop_opacity(stem, false, false, false) < 1.0, "{stem}");
            assert_eq!(backdrop_opacity(stem, true, false, false), 1.0, "{stem}");
        }
    }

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

    #[test]
    fn fleet_ops_prefers_dedicated_screen_backdrops_and_main_button_art() {
        use crate::frontend::screens::{OptionsPage, Screen};
        assert_eq!(
            super::backdrop_stems(Screen::SettingsPage(OptionsPage::Graphics), true),
            &[super::FO_GRAPHICS_PICTURE, OPTIONS_PICTURE]
        );
        assert_eq!(
            super::backdrop_stems(Screen::SettingsPage(OptionsPage::Graphics), false),
            &[OPTIONS_PICTURE]
        );
        assert_eq!(
            super::backdrop_stems(Screen::SettingsPage(OptionsPage::Sound), true),
            &[super::FO_SOUND_PICTURE, OPTIONS_PICTURE]
        );
        assert_eq!(
            super::backdrop_stems(Screen::SettingsPage(OptionsPage::Game), true),
            &[super::FO_GAME_PICTURE, OPTIONS_PICTURE]
        );
        assert_eq!(
            super::backdrop_stems(Screen::ModSelect, true),
            &[super::FO_MODS_PICTURE]
        );
        assert!(super::backdrop_stems(Screen::ModSelect, false).is_empty());
        assert_eq!(
            super::backdrop_stems(Screen::MapEditorPicker, true),
            &[super::FO_MAP_EDITOR_PICTURE, super::MAP_PICKER_PICTURE]
        );
        assert!(super::ShellButton::Main.fo_stems().is_some());
    }

    #[test]
    fn a2_hover_bik_starts_looping_primary_and_emblem_on_hover_and_stops_on_unhover() {
        use bevy::prelude::*;
        use crate::media::{MovieIds, MovieTarget, PlayMovie, StopMovie};
        use crate::ui::theme::{KitFocus, WidgetState};
        use super::{
            A2HoverBik, A2HoverBikOverlay, A2HoverBikState, A2SingleEmblemOverlay, ShellArt,
            sync_a2_hover_biks,
        };

        let mut app = App::new();
        app.insert_resource(ShellArt { enabled: true, overlay_mount: false, ..default() })
            .init_resource::<A2HoverBikState>()
            .init_resource::<KitFocus>()
            .init_resource::<Assets<Image>>()
            .init_resource::<MovieIds>()
            .add_message::<PlayMovie>()
            .add_message::<StopMovie>()
            .add_systems(Update, sync_a2_hover_biks);

        let overlay = app.world_mut().spawn((A2HoverBikOverlay, Visibility::Hidden)).id();
        let button = app.world_mut().spawn((
            WidgetState::Normal,
            A2HoverBik { path: "clip_a.bik", emblem: Some("emblem_a.bik") },
        )).add_child(overlay).id();
        let emblem = app.world_mut().spawn((A2SingleEmblemOverlay, Visibility::Hidden)).id();

        app.update();
        assert_eq!(*app.world().get::<Visibility>(overlay).unwrap(), Visibility::Hidden);
        assert_eq!(*app.world().get::<Visibility>(emblem).unwrap(), Visibility::Hidden);
        assert!(app.world().resource::<Messages<PlayMovie>>().is_empty());

        // Hover starts both looping panel movies and shows both overlays.
        *app.world_mut().get_mut::<WidgetState>(button).unwrap() = WidgetState::Hovered;
        app.update();
        let played: Vec<_> = app.world_mut().resource_mut::<Messages<PlayMovie>>().drain().collect();
        assert_eq!(played.len(), 2);
        assert_eq!(played[0].name, "clip_a.bik");
        assert_eq!(played[0].plays, -1);
        assert!(matches!(played[0].target, MovieTarget::Panel(_)));
        assert_eq!(played[1].name, "emblem_a.bik");
        assert_eq!(played[1].plays, -1);
        assert_eq!(*app.world().get::<Visibility>(overlay).unwrap(), Visibility::Inherited);
        assert_eq!(*app.world().get::<Visibility>(emblem).unwrap(), Visibility::Inherited);

        // Unhover stops both movies and hides both overlays.
        *app.world_mut().get_mut::<WidgetState>(button).unwrap() = WidgetState::Normal;
        app.update();
        let stopped: Vec<_> = app.world_mut().resource_mut::<Messages<StopMovie>>().drain().collect();
        assert_eq!(stopped.len(), 2);
        assert_eq!(*app.world().get::<Visibility>(overlay).unwrap(), Visibility::Hidden);
        assert_eq!(*app.world().get::<Visibility>(emblem).unwrap(), Visibility::Hidden);
    }
}
