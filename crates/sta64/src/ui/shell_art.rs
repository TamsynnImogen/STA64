//! The stock shell's pictures, read from the mounted install: the store the pages share, the button states, and the
//! painted buttons of the pages over a match (in-game menu, save and load). The front end's backdrops and its own
//! buttons are in `frontend::shell_art`, over the same store.

use std::collections::HashMap;

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::ui::widget::NodeImageMode;
use sta_assets::Rgba;
use sta_vfs::Vfs;

use crate::ui::{gui_sprites::GuiButton, profile::UiProfile, theme::{DropdownSkin, WidgetState}};
use crate::shared::mounted::Mounted;

pub(crate) const A1_LOAD_PICTURE: &str = "bitmaps/misc/loadbg";
pub(crate) const A1_CONFIRM_PICTURE: &str = "bitmaps/misc/dbsmall2bg";
pub(crate) const OPTIONS_PICTURE: &str = "bitmaps/backgrounds/optionsbg";
pub(crate) const FO_LOAD_PICTURE: &str = "bitmaps/backgrounds/loadgamebg";
pub(crate) const FO_SAVE_PICTURE: &str = "bitmaps/backgrounds/savegamebg";
pub(crate) const A2_LOAD_SAVE_PICTURE: &str = "bitmaps/backgrounds/loadsavebg";
pub(crate) const FO_WARNING_PICTURE: &str = "bitmaps/backgrounds/dlg2buttbg";

/// Armada II's DrawTransparentBitmap keys this color (executable, static).
const SHELL_COLOR_KEY: [u8; 3] = [255, 0, 255];
const EXTENSIONS: [&str; 3] = ["png", "bmp", "tga"];

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum ShellButton {
    Main,
    /// The main-menu column of Fleet Operations 3.x and 4.0: the small `Button1` pill, which their
    /// main form gives its buttons where Roots' gives the wide one (read from the hook, static).
    MainNarrow,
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
    pub(crate) const SUBMENU: [Self; 6] = [Self::Left, Self::Center, Self::Right, Self::SmallLeft, Self::SmallRight, Self::Wide];

    pub(crate) const SETUP: [Self; 4] = [Self::SetupBack, Self::SetupLaunch, Self::SetupMap, Self::SetupAdvanced];

    pub(crate) fn directory(self) -> &'static str {
        match self {
            Self::SetupBack | Self::SetupLaunch => "bitmaps/multisetup/buttons/footerbutts",
            Self::SetupMap | Self::SetupAdvanced => "bitmaps/multisetup/buttons",
            _ => "bitmaps/sharedbuttons",
        }
    }

    /// Button state stems (normal, hover, down, disabled) in the mounted art.
    pub(crate) fn stems(self) -> [&'static str; 4] {
        match self {
            Self::Main | Self::MainNarrow => ["button1", "button1_hoover", "button1_down", "button1_disabled"],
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
    pub(crate) fn fo_stems(self) -> Option<(&'static str, [&'static str; 4])> {
        match self {
            // Fleet Operations' main and options columns use the wider 241x30 pill art.
            Self::Main => Some(("bitmaps/sharedbuttons", ["middlemediumbut", "middlemediumbut_high", "middlemediumbuth", "middlemediumbut_dis"])),
            // Fleet Operations' footer/back, setup back, and map-select action buttons use the 152x22 pill art.
            Self::MainNarrow | Self::OptionsBack | Self::SetupBack | Self::SmallLeft | Self::SmallRight => {
                Some(("bitmaps/sharedbuttons", ["button1", "button1_hoover", "button1_down", "button1_disabled"]))
            }
            // Fleet Operations' setup advanced toggle uses optbuttnorm (read from data).
            Self::SetupAdvanced => Some(("bitmaps/multisetup/buttons", ["optbuttnorm", "optbuttnorm_high", "optbutthilit", ""])),
            _ => None,
        }
    }

    /// Stock Armada I directory + stems (executable, static).
    pub(crate) fn a1_stems(self) -> Option<(&'static str, [&'static str; 4])> {
        match self {
            Self::Main | Self::MainNarrow | Self::Wide | Self::Center => {
                Some(("bitmaps/multiset", ["nav2but1", "nav2but2", "nav2but3", "nav2but0"]))
            }
            Self::Left | Self::OptionsBack | Self::SetupBack | Self::SmallLeft => {
                Some(("bitmaps/multiset", ["navback1", "navback2", "navback3", ""]))
            }
            Self::Right | Self::SmallRight => {
                Some(("bitmaps/multiset", ["navmain1", "navmain2", "navmain3", ""]))
            }
            Self::OptionsToggle => {
                Some(("bitmaps/multiset", ["nav3but1", "nav3but2", "nav3but3", "nav3but0"]))
            }
            Self::SetupLaunch => {
                Some(("bitmaps/multiset", ["mpsstart1", "mpsstart2", "mpsstart3", "mpsstart0"]))
            }
            Self::SetupMap | Self::SetupAdvanced => {
                Some(("bitmaps/multiset", ["mps128tg1", "mps128tg2", "mps128tg3", ""]))
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ShellStyle {
    #[default]
    Armada2,
    FleetOps,
    Armada1,
}

/// A page's picture as it is loaded.
pub(crate) struct BackdropImage {
    /// Native headings are needed if both column strips are blank.
    pub(crate) blank_setup_headings: bool,
    pub(crate) image: Handle<Image>,
    pub(crate) opacity: f32,
    /// Width over height of the picture, for fitting it to the screen's box.
    pub(crate) aspect: f32,
}

/// Resolved files, including absences, are cached for the current mount.
#[derive(Resource, Default)]
pub(crate) struct ShellArt {
    pub(crate) backdrops: HashMap<&'static str, Option<BackdropImage>>,
    pub(crate) extras: HashMap<&'static str, Option<Handle<Image>>>,
    /// The setup page's seat dropdowns, by its columns' order.
    pub(crate) dropdowns: [Option<DropdownSkin>; 3],
    pub(crate) buttons: HashMap<ShellButton, [Option<Handle<Image>>; 4]>,
    pub(crate) slider: Option<[Option<Handle<Image>>; 2]>,
    pub(crate) sound_page: bool,
    pub(crate) sound_backdrop: Option<Option<BackdropImage>>,
    pub(crate) enabled: bool,
    pub(crate) using_override: bool,
    pub(crate) overlay_mount: bool,
    pub(crate) style: ShellStyle,
}

/// Tracks the ImageNode supplied by this painter so existing widget images can
/// keep their own painters and a mount switch can restore the kit fallback.
#[derive(Component)]
pub(crate) struct ShellButtonImage;

/// Shell button art applied to an overlay menu button (in-game menu, save/load, confirm modal)
/// outside the front end's screens.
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
            .or_insert_with(|| load_page(vfs, stem, images))
            .as_ref()
            .map(|layer| layer.image.clone())
    }

    /// Load and cache button state images from the mounted VFS for an overlay screen.
    pub(crate) fn overlay_button(
        &mut self,
        kind: ShellButton,
        style: ShellStyle,
        vfs: &Vfs,
        images: &mut Assets<Image>,
    ) -> [Option<Handle<Image>>; 4] {
        self.buttons
            .entry(kind)
            .or_insert_with(|| {
                let fallback = kind.stems();
                let preferred = match style {
                    ShellStyle::FleetOps => kind.fo_stems(),
                    ShellStyle::Armada1 => kind.a1_stems(),
                    ShellStyle::Armada2 => None,
                };
                std::array::from_fn(|i| {
                    preferred
                        .and_then(|(dir, stems)| load_button(vfs, dir, stems[i], images))
                        .or_else(|| load_button(vfs, kind.directory(), fallback[i], images))
                })
            })
            .clone()
    }
}

/// The picture of a page over a match, opaque. The front end loads its own backdrops, which also blend.
fn load_page(vfs: &Vfs, stem: &str, images: &mut Assets<Image>) -> Option<BackdropImage> {
    let (mut rgba, _) = read(vfs, stem)?;
    apply_shell_key(&mut rgba);
    let aspect = rgba.width as f32 / rgba.height.max(1) as f32;
    Some(BackdropImage { blank_setup_headings: false, image: upload(rgba, images), opacity: 1.0, aspect })
}

pub(crate) fn decode(path: &str, ext: &str, data: &[u8]) -> Option<Rgba> {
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

pub(crate) fn read(vfs: &Vfs, stem: &str) -> Option<(Rgba, &'static str)> {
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

pub(crate) fn upload(rgba: Rgba, images: &mut Assets<Image>) -> Handle<Image> {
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
pub(crate) fn apply_shell_key(rgba: &mut Rgba) -> bool {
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

pub(crate) fn load_button(vfs: &Vfs, directory: &str, stem: &str, images: &mut Assets<Image>) -> Option<Handle<Image>> {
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
    let style = match profile.as_deref() {
        Some(UiProfile::FleetOps) => ShellStyle::FleetOps,
        Some(UiProfile::Armada2) => ShellStyle::Armada2,
        Some(UiProfile::Armada1) => ShellStyle::Armada1,
        _ => return,
    };
    if art.style != style {
        art.buttons.clear();
        art.style = style;
    }
    for (entity, state, OverlayShellButton(kind), current, mut bg) in &mut buttons {
        let states = art.overlay_button(*kind, style, &mounted.0, images);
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
