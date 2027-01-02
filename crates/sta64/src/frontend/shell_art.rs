//! Shell art from the active mount, layered over the live frontend scene.
//! Artwork paths come from Armada II shell constructors (executable, static).

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::ui::widget::NodeImageMode;
use sta_assets::Rgba;
use sta_vfs::Vfs;

use crate::frontend::screens::{
    Col, Screen, ScreenRoot, ScreensConfig, stock::{Placed, ScreenLayout, SeatDrop, Slot, StockBoxNode},
};
use crate::ui::options::OptionsPage;
use crate::ui::theme::{DropdownSkin, Fill, Slider, Theme};
use crate::render::gui_sprites::GuiButton;
use crate::shared::{ui_profile::UiProfile, widgets::{UiButton, WidgetState}};
use crate::shared::mounted::Mounted;

use crate::ui::shell_art::{
    A1_LOAD_PICTURE, OPTIONS_PICTURE, BackdropImage, ShellArt, ShellButton, ShellButtonImage, ShellStyle,
    apply_shell_key, load_button, read, upload,
};
#[cfg(test)]
use crate::ui::shell_art::decode;

// The Fleet Ops main form and Armada II shell open these stems (static).
pub(crate) const MAIN_PICTURE: &str = "bitmaps/main/mainbkgr";
pub(crate) const A2_MAIN_SINGLE_BIK: &str = "bitmaps/main/singleplayer.bik";
pub(crate) const A2_MAIN_INSTANT_BIK: &str = "bitmaps/main/instantaction.bik";
pub(crate) const A2_MAIN_MULTI_BIK: &str = "bitmaps/main/multiplayer.bik";
pub(crate) const A2_MAIN_FLARE_BIK: &str = "bitmaps/main/mainbk_flare.bik";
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
pub(crate) const A2_SP_CARD0_OPEN: &str = "bitmaps/single/tutorial.bik";
pub(crate) const A2_SP_CARD1_OPEN: &str = "bitmaps/single/federation.bik";
pub(crate) const A2_SP_CARD2_OPEN: &str = "bitmaps/single/klingon.bik";
pub(crate) const A2_SP_CARD3_OPEN: &str = "bitmaps/single/borg.bik";
// Stock Armada I shell pictures, graphical buttons, and quadrant/campaign Binks (executable, static).
pub(crate) const A1_MAIN_PICTURE: &str = "bitmaps/main/mainbk";
pub(crate) const A1_SINGLE_PICTURE: &str = "bitmaps/single/singlebk";
pub(crate) const A1_MISSION_PANEL: &str = "bitmaps/sp/sppanel";
pub(crate) const A1_DB_MS_PICTURE: &str = "bitmaps/misc/dbmsbg";
pub(crate) const A1_SETUP_PICTURE: &str = "bitmaps/multiset/mpsbg";
pub(crate) const A1_SP_TITLE: &str = "bitmaps/sp/sptitle";
pub(crate) const A1_MAIN_SINGLE_IDLE: &str = "animations/single01.bik";
pub(crate) const A1_MAIN_SINGLE_HOVER: &str = "animations/single02.bik";
pub(crate) const A1_MAIN_MULTI_IDLE: &str = "animations/multi01.bik";
pub(crate) const A1_MAIN_MULTI_HOVER: &str = "animations/multi02.bik";
pub(crate) const A1_MAIN_OPT_IDLE: &str = "animations/const01.bik";
pub(crate) const A1_MAIN_OPT_HOVER: &str = "animations/const02.bik";
pub(crate) const A1_MAIN_CRED_IDLE: &str = "animations/credit01.bik";
pub(crate) const A1_MAIN_CRED_HOVER: &str = "animations/credit02.bik";
pub(crate) const A1_SP_FED_IDLE: &str = "animations/fed01.bik";
pub(crate) const A1_SP_FED_HOVER: &str = "animations/fed02.bik";
pub(crate) const A1_SP_KLING_IDLE: &str = "animations/kling01.bik";
pub(crate) const A1_SP_KLING_HOVER: &str = "animations/kling02.bik";
pub(crate) const A1_SP_ROM_IDLE: &str = "animations/rom01.bik";
pub(crate) const A1_SP_ROM_HOVER: &str = "animations/rom02.bik";
pub(crate) const A1_SP_BORG_IDLE: &str = "animations/borg01.bik";
pub(crate) const A1_SP_BORG_HOVER: &str = "animations/borg02.bik";
pub(crate) const A1_SP_OMEGA_IDLE: &str = "animations/omega01.bik";
pub(crate) const A1_SP_OMEGA_HOVER: &str = "animations/omega02.bik";
pub(crate) const A1_BTN_SINGLE: [&str; 3] = ["bitmaps/ms/mssingl1", "bitmaps/ms/mssingl2", "bitmaps/ms/mssingl3"];
pub(crate) const A1_BTN_MULTI: [&str; 3] = ["bitmaps/ms/msmulti1", "bitmaps/ms/msmulti2", "bitmaps/ms/msmulti3"];
pub(crate) const A1_BTN_OPTIONS: [&str; 3] = ["bitmaps/ms/msoption1", "bitmaps/ms/msoption2", "bitmaps/ms/msoption3"];
pub(crate) const A1_BTN_QUIT: [&str; 3] = ["bitmaps/ms/msquit1", "bitmaps/ms/msquit2", "bitmaps/ms/msquit3"];
pub(crate) const A1_BTN_CREDITS: [&str; 3] = ["bitmaps/ms/mscredit1", "bitmaps/ms/mscredit2", "bitmaps/ms/mscredit3"];
pub(crate) const A1_BTN_INTRO: [&str; 3] = ["bitmaps/ms/msintro1", "bitmaps/ms/msintro2", "bitmaps/ms/msintro3"];
pub(crate) const A1_BTN_SP_PREV: [&str; 3] = ["bitmaps/sp/spprev1", "bitmaps/sp/spprev2", "bitmaps/sp/spprev3"];
pub(crate) const A1_BTN_SP_LOAD: [&str; 3] = ["bitmaps/sp/spload1", "bitmaps/sp/spload2", "bitmaps/sp/spload3"];
// The mission list's buttons and rows: normal, pointed at, pressed. Armada I numbers the pointed-at
// picture 3 and the pressed one 2 here (executable, static).
pub(crate) const A1_BTN_SP_OK: [&str; 3] = ["bitmaps/sp/spok1", "bitmaps/sp/spok3", "bitmaps/sp/spok2"];
pub(crate) const A1_BTN_SP_GAME: [&str; 3] = ["bitmaps/sp/spgame1", "bitmaps/sp/spgame3", "bitmaps/sp/spgame2"];
/// Armada I's mission list draws its heading from a picture (executable, static).
pub(crate) const A1_SP_SELECT: &str = "bitmaps/sp/spselect";
/// A row of the Armada II mission list: one picture when idle, one when pointed at or chosen
/// (executable, static). The Fleet Operations family's installs carry the same files.
pub(crate) const A2_MISSION_ROW: [&str; 3] = ["bitmaps/missionselect/missionfield", "bitmaps/missionselect/missionfieldh", "bitmaps/missionselect/missionfieldh"];
pub(crate) const STOCK_A2_MISSION_LIST_PICTURE: &str = "bitmaps/missionselect/missionselectbg";
pub(crate) const SETUP_PICTURE: &str = "bitmaps/multisetup/instactionbkg";
// Armada II's Advanced dialog loads a separate panel over Game Setup (executable, static).
pub(crate) const ADVANCED_PICTURE: &str = "bitmaps/multisetup/advanced/advancebkg";
const MAP_PICKER_PICTURE: &str = "bitmaps/multisetup/mapselect/mapselectbkg";
// Fleet Operations VCL forms and dialogs open dedicated backdrops per screen (static + data).
const FO_GRAPHICS_PICTURE: &str = "bitmaps/backgrounds/graphicbg";
const FO_SOUND_PICTURE: &str = "bitmaps/backgrounds/soundoptionsbackgroundscreen";
const FO_GAME_PICTURE: &str = "bitmaps/backgrounds/gameoptbg";
const FO_MODS_PICTURE: &str = "bitmaps/backgrounds/modoptbg";
const FO_MAP_EDITOR_PICTURE: &str = "bitmaps/backgrounds/mapeditbg";
// Sound requests the shared connection-screen bitmap (executable, static).
const CONNECTION_PICTURE: &str = "bitmaps/multiconnect/multiplayerconnectionscreen";
const LOBBY_PICTURE: &str = "bitmaps/multisetup/multiplaysetupbkg";
const SLIDER_DIRECTORY: &str = "bitmaps/sharedbuttons/sliders";

const OPAQUE_BACKDROP_ALPHA: f32 = 0.27;
const KEYED_BACKDROP_ALPHA: f32 = 0.65;
#[cfg(test)]
fn backdrop_stems(screen: Screen, fleet_ops: bool) -> &'static [&'static str] {
    backdrop_stems_for(screen, if fleet_ops { ShellStyle::FleetOps } else { ShellStyle::Armada2 })
}

fn backdrop_stems_for(screen: Screen, style: ShellStyle) -> &'static [&'static str] {
    if style == ShellStyle::Armada1 {
        return match screen {
            Screen::Main => &[A1_MAIN_PICTURE],
            Screen::SinglePlayer => &[A1_SINGLE_PICTURE],
            Screen::Missions => &[A1_SINGLE_PICTURE, A1_MISSION_PANEL],
            Screen::Setup | Screen::Advanced | Screen::Lobby => &[A1_SETUP_PICTURE],
            Screen::Settings | Screen::SettingsPage(_) | Screen::MapSelect | Screen::MapEditorPicker | Screen::ModSelect | Screen::Multiplayer | Screen::HostGame | Screen::JoinGame => &[A1_LOAD_PICTURE],
            _ => &[],
        };
    }
    let fleet_ops = style == ShellStyle::FleetOps;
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

/// Pictures drawn as a panel over the screen (a dialog or a list window), not as its backdrop.
fn is_panel_picture(stem: &str) -> bool {
    matches!(stem, ADVANCED_PICTURE | MAP_PICKER_PICTURE | STOCK_A2_MISSION_LIST_PICTURE | A1_MISSION_PANEL)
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

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ShellBackdrop(pub Screen);

/// A backdrop that fills its screen's box by its own aspect (width over height), centred.
#[derive(Component, Clone, Copy)]
pub(crate) struct BackdropAspect(f32);

/// What lies under a backdrop and goes with it: black over the whole window, so no scene shows
/// around a fitted picture, and the setup's picture under Fleet Operations' map list.
#[derive(Component)]
pub(crate) struct ShellBackdropBars;

/// Native framing for an art-aligned screen when its mounted backdrop is absent.
#[derive(Component)]
pub(crate) struct ShellFallbackFrame;

/// The player table captions may be absent even when a setup backdrop is present.
#[derive(Component)]
pub(crate) struct SetupHeading;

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
/// focused, and optionally a faction emblem Bink into [`A2SingleEmblemOverlay`] (static). With a
/// [`NativeArtSize`] beside it the clip keeps its own size (Roots' cards), else it fills the button.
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

/// A button drawn from three pictures of the install (`[normal, hover, pressed]` stems), as Armada I
/// draws its shell buttons and both stock games the rows of their mission list (executable, static).
#[derive(Component, Clone, Copy, Debug)]
pub(crate) struct ShellSpriteButton(pub [&'static str; 3]);

/// A [`ShellSpriteButton`] kept in its pressed picture: the chosen row of a mission list.
#[derive(Component, Clone, Copy, Debug)]
pub(crate) struct SpriteHeld;

/// What a [`ShellSpriteButton`] is filled with where the install has no picture for it, so a label
/// in the pictures' dark ink stays readable.
#[derive(Component, Clone, Copy, Debug)]
pub(crate) struct SpriteFallbackFill(pub Color);

/// The strip across the stock Armada II main picture's logo where the flare movie plays.
#[derive(Component)]
pub(crate) struct A2MainFlare;

/// When the flare plays next and the play that runs. The original starts it a moment after the
/// menu opens and then at a fixed interval (executable, static).
#[derive(Resource)]
pub(crate) struct A2MainFlareState {
    wait: f32,
    playing: Option<crate::shared::movies::MovieId>,
    /// The install has no flare movie that plays (a mod without one): not asked for again.
    missing: bool,
}

const A2_FLARE_FIRST_SECS: f32 = 0.1;
const A2_FLARE_EVERY_SECS: f32 = 8.5;

impl Default for A2MainFlareState {
    fn default() -> Self {
        Self { wait: A2_FLARE_FIRST_SECS, playing: None, missing: false }
    }
}

/// A shell picture that is a movie the original loops for as long as its screen is up (the idle
/// clips of the Armada I main menu and of both stock games' campaign cards). The node shows the
/// movie over the still first frame drawn under it.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ShellIdleBik(pub &'static str);

/// What [`sync_a2_single_overlays`] reads and sets of an overlay.
type OverlayParts<'a> = (Entity, &'a A2SingleOverlay, Option<&'a mut ImageNode>, Option<&'a NativeArtSize>, Option<&'a mut Node>);

/// Draws a [`A2SingleOverlay`] picture at its own pixel size times this scale (canvas px per art px)
/// instead of stretching it over the node: the originals copy shell movies unscaled, so one that
/// is shorter than its card leaves the rest of the card to the backdrop.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub(crate) struct NativeArtSize {
    /// Canvas px per art px.
    pub scale: Vec2,
    /// The card the picture belongs to, px: a picture that is larger is fitted into it.
    pub within: Vec2,
}

impl NativeArtSize {
    /// The size a picture of `art` px is drawn at: its own, or the largest of its shape that
    /// the card holds when it is larger than the card.
    pub(crate) fn drawn(&self, art: Vec2) -> Vec2 {
        let own = art * self.scale;
        let fit = (self.within / own.max(Vec2::splat(f32::EPSILON))).min_element().min(1.0);
        own * fit
    }
}

/// The idle movies that play, by the node that shows them.
#[derive(Resource, Default)]
pub(crate) struct ShellIdleBikState(std::collections::HashMap<Entity, (crate::shared::movies::MovieId, Handle<Image>)>);

/// Tracks the active looping hover Bink(s) for stock Armada II shell buttons.
#[derive(Resource, Default)]
pub(crate) struct A2HoverBikState {
    primary: Option<(Entity, &'static str, crate::shared::movies::MovieId, Handle<Image>)>,
    emblem: Option<(&'static str, crate::shared::movies::MovieId, Handle<Image>)>,
}

/// Graphics selectors whose stock ComboBox uses the medium shared button art.
#[derive(Component)]
pub(crate) struct OptionsDropdown;

/// Sliders with Armada II shell artwork, retaining the native input behavior.
#[derive(Component)]
pub(crate) struct OptionsSlider;

#[derive(Component)]
pub(crate) struct OptionsSliderThumb;

/// Fleet Operations normally paints the column names into the picture.
/// Some skins leave the row empty. Only draw native headings when both
/// interior cells have less than 2:1 contrast even between their lightest
/// and darkest pixels. This conservative native threshold also covers a
/// dim star field or a shaded bar. Preserve ambiguous or translucent art.
/// The team cell is at the frame edge, so it can include the border.
/// This is a presentation fallback, evaluated only when mounting the image.
fn blank_setup_headings(rgba: &Rgba) -> bool {
    use bevy::color::Luminance;
    let size = Vec2::new(rgba.width as f32, rgba.height as f32);
    [Slot::HeadControl, Slot::HeadSide].into_iter().all(|slot| {
        let r = crate::frontend::screens::stock::layout::fleet_ops_region(slot).px(size);
        let min = r.min.ceil().as_uvec2();
        let max = r.max.floor().as_uvec2();
        if !min.cmplt(max).all() { return false; }
        let (mut low, mut high) = (1.0_f32, 0.0_f32);
        for y in min.y..max.y {
            let start = (y as usize * rgba.width as usize + min.x as usize) * 4;
            let end = start + (max.x - min.x) as usize * 4;
            let Some(row) = rgba.pixels.get(start..end) else { return false };
            for pixel in row.chunks_exact(4) {
                if pixel[3] != 255 { return false; }
                let luma = Color::srgb_u8(pixel[0], pixel[1], pixel[2]).luminance();
                low = low.min(luma);
                high = high.max(luma);
                if high + 0.05 >= 2.0 * (low + 0.05) { return false; }
            }
        }
        true
    })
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
        blank_setup_headings: overlay && stem == SETUP_PICTURE && blank_setup_headings(&rgba),
        image: upload(rgba, images),
        opacity,
        aspect,
    })
}

/// Interior edges (`[left, top, right, bottom]`) to soft-feather on Armada I inset Bink clips so
/// their Bink-encoded nebula borders blend smoothly into the underlying 640x480 backdrop.
fn a1_bik_feather_edges(path: &str) -> Option<[bool; 4]> {
    match path {
        A1_MAIN_SINGLE_IDLE | A1_MAIN_SINGLE_HOVER | A1_MAIN_OPT_IDLE | A1_MAIN_OPT_HOVER
        | A1_SP_FED_IDLE | A1_SP_FED_HOVER | A1_SP_ROM_IDLE | A1_SP_ROM_HOVER => {
            Some([false, true, true, true])
        }
        A1_SP_KLING_IDLE | A1_SP_KLING_HOVER | A1_SP_BORG_IDLE | A1_SP_BORG_HOVER => {
            Some([true, true, false, true])
        }
        A1_MAIN_MULTI_IDLE | A1_MAIN_MULTI_HOVER | A1_MAIN_CRED_IDLE | A1_MAIN_CRED_HOVER
        | A1_SP_OMEGA_IDLE | A1_SP_OMEGA_HOVER => Some([true, true, true, true]),
        _ => None,
    }
}

fn load_extra(vfs: &Vfs, stem_or_path: &str, images: &mut Assets<Image>) -> Option<Handle<Image>> {
    if stem_or_path.ends_with(".bik") {
        let bytes = vfs.read(stem_or_path)?.ok()?;
        let mut movie = sta_media::Movie::open_bytes(bytes).ok()?;
        let frame = movie.next_video_frame().ok()??;
        let mut pixels = frame.to_rgba();
        let has_alpha = if let Some(edges) = a1_bik_feather_edges(stem_or_path) {
            crate::media::feather_rgba(&mut pixels, frame.width(), frame.height(), edges, 16);
            true
        } else {
            false
        };
        let rgba = Rgba {
            width: frame.width(),
            height: frame.height(),
            pixels,
            has_alpha,
        };
        return Some(upload(rgba, images));
    }
    let (mut rgba, _) = read(vfs, stem_or_path)?;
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
        let next = if let Some(seat) = seat { art.dropdowns[seat.col as usize].as_ref() } else { options.as_ref() };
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
    matches!(profile, Some(UiProfile::Armada1 | UiProfile::Armada2 | UiProfile::FleetOps))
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
    let style = match profile.as_deref() {
        Some(UiProfile::FleetOps) => ShellStyle::FleetOps,
        Some(UiProfile::Armada1) => ShellStyle::Armada1,
        _ => ShellStyle::Armada2,
    };
    let overlay_mount = style == ShellStyle::FleetOps;
    if mounted.is_changed() || art.using_override != override_art.is_some() || art.style != style
        || override_art.as_ref().is_some_and(|source| source.is_changed())
    {
        *art = ShellArt::default();
    }
    art.enabled = true;
    art.using_override = override_art.is_some();
    art.overlay_mount = overlay_mount;
    art.style = style;
    let sources = override_art.iter().map(|source| (&source.0, true)).chain([(&mounted.0, overlay_mount)]);
    let mut backdrop = |stem, options_sound| sources.clone().find_map(|(vfs, overlay)| load_backdrop(vfs, stem, overlay, options_sound, &mut images));
    for &stem in backdrop_stems_for(screen, style) {
        art.backdrops.entry(stem).or_insert_with(|| backdrop(stem, false));
        if art.backdrops.get(stem).is_some_and(Option::is_some) {
            break;
        }
    }
    // The lobby opens the same dialog over the room.
    if matches!(screen, Screen::Advanced | Screen::Lobby) {
        let adv_stem = if style == ShellStyle::Armada1 { A1_DB_MS_PICTURE } else { ADVANCED_PICTURE };
        art.backdrops.entry(adv_stem).or_insert_with(|| backdrop(adv_stem, false));
    }
    // The original opens its map list over the setup screen (measured on Roots; the other games not).
    if screen == Screen::MapSelect && style == ShellStyle::FleetOps {
        art.backdrops.entry(SETUP_PICTURE).or_insert_with(|| backdrop(SETUP_PICTURE, false));
    }
    if screen == Screen::Missions {
        let modal_stem = if style == ShellStyle::Armada1 { A1_MISSION_PANEL } else { STOCK_A2_MISSION_LIST_PICTURE };
        art.backdrops.entry(modal_stem).or_insert_with(|| backdrop(modal_stem, false));
    }
    art.sound_page = screen == Screen::SettingsPage(OptionsPage::Sound)
        && data.content.profile() == sta_content::Profile::Sta2Classic;
    if art.sound_page {
        art.sound_backdrop.get_or_insert_with(|| backdrop(CONNECTION_PICTURE, true));
    }
    if screen == Screen::Main && style == ShellStyle::Armada2 {
        for stem in [A2_MAIN_OPTIONS, A2_MAIN_EXIT, A2_MAIN_CREDITS] {
            art.extras.entry(stem).or_insert_with(|| load_extra(&mounted.0, stem, &mut images));
        }
    }
    let roots_cards = crate::frontend::screens::stock::campaign_art::CardGame::of(data.content.profile(), true)
        == Some(crate::frontend::screens::stock::campaign_art::CardGame::Roots);
    if matches!(screen, Screen::SinglePlayer | Screen::Missions) && (style == ShellStyle::Armada2 || roots_cards) {
        // The mission list keeps the Single Player screen's pictures behind it, the chosen
        // campaign's card in its glow state.
        let glow: &[&str] = if screen == Screen::Missions {
            &[A2_SP_CARD0_HOVER_BIK, A2_SP_CARD1_HOVER_BIK, A2_SP_CARD2_HOVER_BIK, A2_SP_CARD3_HOVER_BIK]
        } else {
            &[A2_SP_CENTER]
        };
        for &stem in [A2_SP_CARD2_LOCKED, A2_SP_CARD3_LOCKED, A2_SP_CARD0_OPEN, A2_SP_CARD1_OPEN, A2_SP_CARD2_OPEN, A2_SP_CARD3_OPEN].iter().chain(glow) {
            art.extras.entry(stem).or_insert_with(|| load_extra(&mounted.0, stem, &mut images));
        }
    }
    if screen == Screen::Missions && style != ShellStyle::Armada1 {
        for stem in [A2_MISSION_ROW[0], A2_MISSION_ROW[1]] {
            art.extras.entry(stem).or_insert_with(|| load_extra(&mounted.0, stem, &mut images));
        }
    }
    if style == ShellStyle::Armada1 {
        let stems: &[&str] = match screen {
            Screen::Main => &[
                A1_MAIN_SINGLE_IDLE, A1_MAIN_MULTI_IDLE, A1_MAIN_OPT_IDLE, A1_MAIN_CRED_IDLE,
                A1_BTN_SINGLE[0], A1_BTN_SINGLE[1], A1_BTN_SINGLE[2],
                A1_BTN_MULTI[0], A1_BTN_MULTI[1], A1_BTN_MULTI[2],
                A1_BTN_OPTIONS[0], A1_BTN_OPTIONS[1], A1_BTN_OPTIONS[2],
                A1_BTN_QUIT[0], A1_BTN_QUIT[1], A1_BTN_QUIT[2],
                A1_BTN_CREDITS[0], A1_BTN_CREDITS[1], A1_BTN_CREDITS[2],
                A1_BTN_INTRO[0], A1_BTN_INTRO[1], A1_BTN_INTRO[2],
            ],
            Screen::SinglePlayer => &[
                A1_SP_TITLE,
                A1_SP_FED_IDLE, A1_SP_KLING_IDLE, A1_SP_ROM_IDLE, A1_SP_BORG_IDLE, A1_SP_OMEGA_IDLE,
                A1_BTN_SP_PREV[0], A1_BTN_SP_PREV[1], A1_BTN_SP_PREV[2],
                A1_BTN_SP_LOAD[0], A1_BTN_SP_LOAD[1], A1_BTN_SP_LOAD[2],
            ],
            Screen::Missions => &[
                A1_SP_TITLE,
                A1_SP_FED_IDLE, A1_SP_KLING_IDLE, A1_SP_ROM_IDLE, A1_SP_BORG_IDLE, A1_SP_OMEGA_IDLE,
                A1_SP_FED_HOVER, A1_SP_KLING_HOVER, A1_SP_ROM_HOVER, A1_SP_BORG_HOVER, A1_SP_OMEGA_HOVER,
                A1_BTN_SP_OK[0], A1_BTN_SP_OK[1], A1_BTN_SP_OK[2],
                A1_BTN_SP_GAME[0], A1_BTN_SP_GAME[1], A1_BTN_SP_GAME[2],
                A1_SP_SELECT,
            ],
            _ => &[],
        };
        for &stem in stems {
            art.extras.entry(stem).or_insert_with(|| load_extra(&mounted.0, stem, &mut images));
        }
    }
    if screen == Screen::Setup {
        for col in [Col::Control, Col::Race, Col::Team] {
            art.dropdowns[col as usize].get_or_insert_with(|| dropdown_skin(&mounted.0, col, &mut images));
        }
    }
    // The Advanced dialog has a slider in stock Armada II (`stock::options_dialog`).
    let dialog_slider = matches!(screen, Screen::Advanced | Screen::Lobby) && style == ShellStyle::Armada2;
    if (dialog_slider || matches!(screen, Screen::SettingsPage(OptionsPage::Sound | OptionsPage::Game | OptionsPage::Graphics)))
        && art.slider.is_none()
    {
        // STANDARD_SLIDER's track and the installed horizontal tab artwork.
        art.slider = Some(["slider", "slidetab"].map(|stem| load_button(&mounted.0, SLIDER_DIRECTORY, stem, &mut images)));
    }
    let buttons: &[ShellButton] = if screen == Screen::Main { &[ShellButton::Main, ShellButton::MainNarrow] } else { &ShellButton::SUBMENU };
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
            let preferred = match style {
                ShellStyle::FleetOps => button.fo_stems(),
                ShellStyle::Armada1 => button.a1_stems(),
                ShellStyle::Armada2 => None,
            };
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
    mut frames: Query<(&mut Visibility, Has<SetupHeading>), With<ShellFallbackFrame>>,
) {
    let screen = *screen.get();
    let resolved = backdrop_stems_for(screen, art.style)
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
    for (mut visible, heading) in &mut frames {
        let covered = layer.is_some_and(|image| !heading || !image.blank_setup_headings);
        visible.set_if_neq(if covered { Visibility::Hidden } else { Visibility::Inherited });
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
                Screen::Missions if !matches!(resolved_stem, Some(STOCK_A2_SINGLE_PLAYER_PICTURE | A1_SINGLE_PICTURE)) => (26.5, 4.0, 47.0, 92.0),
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
        // Fleet Operations' map list: the setup screen's picture under the list's own.
        let under = (screen == Screen::MapSelect && art.overlay_mount && boxes.contains(parent))
            .then(|| art.backdrops.get(SETUP_PICTURE).and_then(Option::as_ref)).flatten();
        if let Some(setup) = under {
            let picture = commands.spawn((
                ShellBackdropBars,
                Name::new("setup picture under the map list"),
                panel_node(setup),
                BackdropAspect(setup.aspect),
                Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), height: Val::Percent(100.0), ..default() },
                Pickable::IGNORE,
            )).id();
            commands.entity(parent).insert_children(0, &[picture]);
        }
        if let (true, Some(root)) = (full || under.is_some(), root) {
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

#[allow(clippy::type_complexity)]
pub(crate) fn sync_advanced_backdrop(
    mut commands: Commands,
    art: Res<ShellArt>,
    mut panels: Query<(Entity, &AdvancedBackdrop, &mut BackgroundColor, Option<&mut BorderColor>, Option<&mut ImageNode>)>,
) {
    let adv_stem = if art.style == ShellStyle::Armada1 { A1_DB_MS_PICTURE } else { ADVANCED_PICTURE };
    let layer = art.backdrops.get(adv_stem).and_then(Option::as_ref);
    for (entity, fallback, mut background, border, current) in &mut panels {
        if let Some(layer) = layer {
            if background.0 != Color::NONE {
                background.0 = Color::NONE;
            }
            if let Some(mut border) = border {
                *border = BorderColor::all(Color::NONE);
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

#[allow(clippy::type_complexity)]
pub(crate) fn sync_mission_backdrop(
    mut commands: Commands,
    art: Res<ShellArt>,
    mut panels: Query<(Entity, &MissionSelectBackdrop, &mut BackgroundColor, Option<&mut BorderColor>, Option<&mut ImageNode>)>,
) {
    let modal_stem = if art.style == ShellStyle::Armada1 { A1_MISSION_PANEL } else { STOCK_A2_MISSION_LIST_PICTURE };
    let layer = art.backdrops.get(modal_stem).and_then(Option::as_ref);
    for (entity, fallback, mut background, border, current) in &mut panels {
        if let Some(layer) = layer {
            if background.0 != Color::NONE {
                background.0 = Color::NONE;
            }
            if let Some(mut border) = border {
                *border = BorderColor::all(Color::NONE);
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
    images: Option<Res<Assets<Image>>>,
    mut overlays: Query<OverlayParts>,
) {
    for (entity, A2SingleOverlay(stem), current, native, node) in &mut overlays {
        let Some(handle) = art.extras.get(stem).and_then(Option::as_ref) else { continue };
        if let (Some(native), Some(mut node), Some(image)) = (native, node, images.as_deref().and_then(|i| i.get(handle))) {
            let size = native.drawn(image.size_f32());
            let (width, height) = (Val::Px(size.x), Val::Px(size.y));
            if node.width != width || node.height != height {
                node.width = width;
                node.height = height;
            }
        }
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
    buttons: Query<(Entity, &WidgetState, &A2HoverBik, Option<&Children>, Option<&NativeArtSize>)>,
    mut overlays: Query<(Entity, &mut Visibility, Option<&mut ImageNode>, Option<&mut Node>), (With<A2HoverBikOverlay>, Without<A2SingleEmblemOverlay>)>,
    mut emblems: Query<(Entity, &mut Visibility, Option<&mut ImageNode>), (With<A2SingleEmblemOverlay>, Without<A2HoverBikOverlay>)>,
    (mut images, mut ids, mut play, mut stop, mut movies): (
        Option<ResMut<Assets<Image>>>,
        Option<ResMut<crate::media::MovieIds>>,
        Option<ResMut<Messages<crate::media::PlayMovie>>>,
        Option<ResMut<Messages<crate::media::StopMovie>>>,
        Option<ResMut<crate::media::Movies>>,
    ),
) {
    // Under the Fleet Operations shell only the cards that carry their own size play a clip.
    let active = if art.enabled {
        buttons.iter().filter(|b| !art.overlay_mount || b.4.is_some()).find_map(|(entity, ws, bik, ..)| {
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
            if let (Some(edges), Some(movies)) = (a1_bik_feather_edges(path), movies.as_deref_mut()) {
                movies.set_panel_feather(&handle, edges, 16);
            }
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
        let (_, _, _, children, native) = buttons.get(*btn).ok()?;
        let child = children?.iter().find(|c| overlays.contains(*c))?;
        Some((child, h.clone(), native.copied()))
    });
    for (ov_entity, mut vis, current, node) in &mut overlays {
        if let Some((want_entity, ref handle, native)) = active_overlay_child
            && ov_entity == want_entity
        {
            if let (Some(native), Some(mut node), Some(image)) = (native, node, images.as_deref().and_then(|i| i.get(handle))) {
                let size = native.drawn(image.size_f32());
                let (width, height) = (Val::Px(size.x), Val::Px(size.y));
                if node.width != width || node.height != height {
                    (node.width, node.height) = (width, height);
                }
            }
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
            if let (Some(edges), Some(movies)) = (a1_bik_feather_edges(path), movies.as_deref_mut()) {
                movies.set_panel_feather(&handle, edges, 16);
            }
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

/// Loop every [`ShellIdleBik`] on screen for as long as its node lives, and stop the movie of a
/// node that is gone (its screen was rebuilt or left).
#[allow(clippy::type_complexity)]
pub(crate) fn sync_idle_biks(
    mut commands: Commands,
    art: Res<ShellArt>,
    mut state: ResMut<ShellIdleBikState>,
    nodes: Query<(Entity, &ShellIdleBik)>,
    mut read: Local<bevy::ecs::message::MessageCursor<crate::shared::movies::MovieFinished>>,
    (finished, mut images, mut ids, mut play, mut stop, mut movies): (
        Option<Res<Messages<crate::shared::movies::MovieFinished>>>,
        Option<ResMut<Assets<Image>>>,
        Option<ResMut<crate::media::MovieIds>>,
        Option<ResMut<Messages<crate::media::PlayMovie>>>,
        Option<ResMut<Messages<crate::media::StopMovie>>>,
        Option<ResMut<crate::media::Movies>>,
    ),
) {
    // A movie that broke off leaves its picture dark: take the picture off its node, so the
    // still frame under it shows. The node keeps its entry and is not started again.
    if let Some(finished) = finished.as_deref() {
        for ended in read.read(finished) {
            if !matches!(ended.outcome, crate::shared::movies::MovieOutcome::Failed(_)) {
                continue;
            }
            if let Some((&entity, _)) = state.0.iter().find(|(_, (id, _))| *id == ended.id)
                && nodes.contains(entity)
            {
                commands.entity(entity).remove::<ImageNode>();
            }
        }
    }
    state.0.retain(|entity, (id, _)| {
        let alive = art.enabled && nodes.contains(*entity);
        if !alive && let Some(stop) = stop.as_deref_mut() {
            stop.write(crate::media::StopMovie(Some(*id)));
        }
        alive
    });
    if !art.enabled {
        return;
    }
    let (Some(images), Some(ids), Some(play)) = (images.as_deref_mut(), ids.as_deref_mut(), play.as_deref_mut()) else { return };
    for (entity, ShellIdleBik(path)) in &nodes {
        if state.0.contains_key(&entity) {
            continue;
        }
        let handle = blank_panel_image(images);
        if let (Some(edges), Some(movies)) = (a1_bik_feather_edges(path), movies.as_deref_mut()) {
            movies.set_panel_feather(&handle, edges, 16);
        }
        let id = ids.next();
        play.write(crate::media::PlayMovie {
            id,
            name: (*path).to_owned(),
            target: crate::media::MovieTarget::Panel(handle.clone()),
            skippable: false,
            plays: -1,
        });
        commands.entity(entity).insert(backdrop_node(&handle));
        state.0.insert(entity, (id, handle));
    }
}

/// Play the main menu's flare movie once each time it is due, and take its strip away when the
/// play is over so that the picture under it shows again.
#[allow(clippy::type_complexity)]
pub(crate) fn play_a2_main_flare(
    mut commands: Commands,
    time: Res<Time<Real>>,
    art: Res<ShellArt>,
    mut state: ResMut<A2MainFlareState>,
    mut strips: Query<(Entity, &mut Visibility, Has<ImageNode>), With<A2MainFlare>>,
    mut read: Local<bevy::ecs::message::MessageCursor<crate::shared::movies::MovieFinished>>,
    (finished, mut stop, mut images, mut ids, mut play): (
        Option<Res<Messages<crate::shared::movies::MovieFinished>>>,
        Option<ResMut<Messages<crate::media::StopMovie>>>,
        Option<ResMut<Assets<Image>>>,
        Option<ResMut<crate::media::MovieIds>>,
        Option<ResMut<Messages<crate::media::PlayMovie>>>,
    ),
) {
    let ended = finished.as_deref().and_then(|f| read.read(f).filter(|m| Some(m.id) == state.playing).last().map(|m| m.outcome.clone()));
    let over = ended.is_some();
    if matches!(ended, Some(crate::shared::movies::MovieOutcome::Failed(_))) {
        state.missing = true;
    }
    let Ok((strip, mut visible, has_image)) = strips.single_mut() else {
        // The main menu was left: a running play ends with it, and the next visit starts over
        // (also with another mod's movie).
        if let (Some(id), Some(stop)) = (state.playing, stop.as_deref_mut()) {
            stop.write(crate::media::StopMovie(Some(id)));
        }
        if state.playing.is_some() || state.missing || state.wait != A2_FLARE_FIRST_SECS {
            *state = A2MainFlareState::default();
        }
        return;
    };
    if over {
        state.playing = None;
        visible.set_if_neq(Visibility::Hidden);
        if has_image {
            commands.entity(strip).remove::<ImageNode>();
        }
    }
    // The interval runs from start to start, as the original's timer does; a play that is still
    // running when the next is due is not started over.
    state.wait -= time.delta_secs();
    if state.wait > 0.0 || state.playing.is_some() || state.missing || !art.enabled {
        return;
    }
    let (Some(images), Some(ids), Some(play)) = (images.as_deref_mut(), ids.as_deref_mut(), play.as_deref_mut()) else { return };
    let handle = blank_panel_image(images);
    let id = ids.next();
    play.write(crate::media::PlayMovie {
        id,
        name: A2_MAIN_FLARE_BIK.to_owned(),
        target: crate::media::MovieTarget::Panel(handle.clone()),
        skippable: false,
        plays: 1,
    });
    commands.entity(strip).insert(backdrop_node(&handle));
    visible.set_if_neq(Visibility::Inherited);
    state.playing = Some(id);
    state.wait = A2_FLARE_EVERY_SECS;
}

/// Stop the idle movies when leaving the front end.
pub(crate) fn stop_idle_biks(mut state: ResMut<ShellIdleBikState>, mut stop: Option<ResMut<Messages<crate::media::StopMovie>>>) {
    for (_, (id, _)) in state.0.drain() {
        if let Some(stop) = stop.as_deref_mut() {
            stop.write(crate::media::StopMovie(Some(id)));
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

/// Paint the buttons that are drawn from three pictures of the install ([`ShellSpriteButton`]).
/// A style that did not load a button's pictures leaves it to the kit, or to its fallback fill.
/// Runs after the kit has coloured its widgets, so the picture stands on a clear ground.
#[allow(clippy::type_complexity)]
pub(crate) fn paint_sprite_buttons(
    mut commands: Commands,
    art: Res<ShellArt>,
    mut buttons: Query<(Entity, Option<&WidgetState>, &ShellSpriteButton, Option<&mut ImageNode>, &mut BackgroundColor, Has<SpriteHeld>, Option<&SpriteFallbackFill>)>,
) {
    for (entity, state, ShellSpriteButton(stems), current, mut bg, held, fallback) in &mut buttons {
        let idx = match state {
            _ if held => 2,
            None | Some(WidgetState::Normal | WidgetState::Disabled) => 0,
            Some(WidgetState::Hovered) => 1,
            Some(WidgetState::Pressed) => 2,
        };
        let picture = |i: usize| art.extras.get(stems[i]).and_then(Option::as_ref);
        let Some(handle) = Some(()).filter(|()| art.enabled).and_then(|()| picture(idx).or_else(|| picture(0))) else {
            if let Some(SpriteFallbackFill(fill)) = fallback {
                let fill = if idx == 0 { *fill } else { fill.lighter(0.12) };
                if bg.0 != fill {
                    bg.0 = fill;
                }
            }
            continue;
        };
        // Armada I graphical buttons bake the nebula/frame background into the bitmap; keep
        // Color::WHITE so disabled buttons do not turn into dark rectangles over the backdrop.
        let color = Color::WHITE;
        if bg.0 != Color::NONE {
            bg.0 = Color::NONE;
        }
        if let Some(mut node) = current {
            if node.image != *handle || node.color != color {
                node.image = handle.clone();
                node.color = color;
            }
        } else {
            commands.entity(entity).insert((
                ShellButtonImage,
                ImageNode { image: handle.clone(), color, image_mode: NodeImageMode::Stretch, ..default() },
            ));
        }
    }
}

fn native_panel(screen: Screen) -> bool {
    matches!(screen, Screen::Setup | Screen::Advanced | Screen::MapSelect | Screen::Settings | Screen::SettingsPage(_))
}

fn button_for(screen: Screen, slot: Option<Slot>) -> ShellButton {
    match slot {
        Some(Slot::SpBack | Slot::SetupBack | Slot::OptionsBack) => ShellButton::Left,
        Some(Slot::SpLoad | Slot::SetupLoad | Slot::Launch) => ShellButton::Right,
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
    Without<ShellSpriteButton>,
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
        if art.style == ShellStyle::Armada1 && screen.0 == Screen::Main {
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

#[cfg(test)]
mod tests {
    use super::{ADVANCED_PICTURE, MAIN_PICTURE, STOCK_A2_MISSION_LIST_PICTURE, backdrop_opacity, decode};
    use crate::ui::shell_art::{OPTIONS_PICTURE, apply_shell_key};
    use image::{DynamicImage, ImageFormat, RgbImage, RgbaImage};
    use std::io::Cursor;

    #[test]
    fn keep_authored_column_names_but_fill_blank_bands() {
        let mut image = sta_assets::Rgba {
            width: 800, height: 600, has_alpha: false, pixels: [24, 9, 10, 255].repeat(800 * 600),
        };
        assert!(super::blank_setup_headings(&image));
        let first = 4 * (60 * 800 + 60);
        image.pixels[first..first + 3].copy_from_slice(&[32, 30, 36]);
        assert!(super::blank_setup_headings(&image));
        image.pixels[first + 3] = 0;
        assert!(!super::blank_setup_headings(&image));
        image.pixels[first + 3] = 255;
        for x in [60, 170] {
            let i = 4 * (60 * 800 + x);
            image.pixels[i] = 250;
            assert!(!super::blank_setup_headings(&image));
            image.pixels[i] = 24;
        }
        image.pixels.clear();
        assert!(!super::blank_setup_headings(&image));
    }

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
        use crate::frontend::screens::Screen;
        use crate::ui::options::OptionsPage;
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
        assert!(crate::ui::shell_art::ShellButton::Main.fo_stems().is_some());
    }

    /// Fleet Operations' map list lies over the setup screen's picture, which keeps its aspect; stock
    /// Armada II's lies over the menu's scene.
    #[test]
    fn the_fleet_operations_map_list_lies_over_the_setup_picture() {
        use bevy::prelude::*;
        use bevy::state::app::StatesPlugin;
        use crate::frontend::screens::{Screen, ScreenRoot, stock::StockBoxNode};
        use crate::ui::shell_art::{BackdropImage, ShellArt, ShellStyle};
        use super::{MAP_PICKER_PICTURE, SETUP_PICTURE, ShellBackdrop, ShellBackdropBars, fit_backdrops, sync_backdrop};

        for (style, over_setup) in [(ShellStyle::FleetOps, true), (ShellStyle::Armada2, false)] {
            let mut app = App::new();
            app.add_plugins((MinimalPlugins, StatesPlugin)).init_resource::<Assets<Image>>().insert_state(Screen::MapSelect);
            let mut picture = |aspect: f32| BackdropImage {
                image: app.world_mut().resource_mut::<Assets<Image>>().add(Image::default()),
                aspect, opacity: 1.0, blank_setup_headings: false,
            };
            let (setup, list) = (picture(4.0 / 3.0), picture(2.0));
            let setup_image = setup.image.clone();
            let mut art = ShellArt { enabled: true, style, overlay_mount: over_setup, ..default() };
            art.backdrops.insert(SETUP_PICTURE, Some(setup));
            art.backdrops.insert(MAP_PICKER_PICTURE, Some(list));
            app.insert_resource(art).add_systems(Update, (sync_backdrop, fit_backdrops).chain());
            let root = app.world_mut().spawn((ScreenRoot(Screen::MapSelect), Node::default())).id();
            let node = Node { width: Val::Px(1600.0), height: Val::Px(900.0), ..default() };
            let stock_box = app.world_mut().spawn((StockBoxNode, node, ChildOf(root))).id();
            for _ in 0..3 {
                app.update();
            }
            let world = app.world_mut();
            let list = world.query_filtered::<Entity, With<ShellBackdrop>>().single(world).unwrap();
            let under: Vec<_> = world.query_filtered::<(Entity, &ImageNode, &Node), With<ShellBackdropBars>>().iter(world)
                .map(|(id, image, node)| (id, image.image.clone(), node.width)).collect();
            let order: Vec<_> = world.get::<Children>(stock_box).unwrap().iter().collect();
            if over_setup {
                let [(id, image, width)] = &under[..] else { panic!("one setup picture, not {}", under.len()) };
                assert_eq!((image, *width), (&setup_image, Val::Percent(75.0)));
                assert_eq!(order, [*id, list], "the list is drawn over it");
                let black = world.query_filtered::<&BackgroundColor, (With<ShellBackdropBars>, Without<ImageNode>)>().single(world).unwrap();
                assert_eq!(black.0, Color::BLACK, "no scene beside the picture");
            } else {
                assert!(under.is_empty());
                assert_eq!(order, [list]);
            }
        }
    }

    #[test]
    fn under_the_fleet_operations_shell_only_a_card_with_its_own_size_plays_and_the_clip_keeps_it() {
        use bevy::prelude::*;
        use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
        use crate::media::{MovieIds, MovieTarget, PlayMovie, StopMovie};
        use crate::ui::theme::KitFocus;
        use crate::shared::widgets::WidgetState;
        use super::{A2HoverBik, A2HoverBikOverlay, A2HoverBikState, NativeArtSize, sync_a2_hover_biks};
        use crate::ui::shell_art::ShellArt;

        let mut app = App::new();
        app.insert_resource(ShellArt { enabled: true, overlay_mount: true, ..default() })
            .init_resource::<A2HoverBikState>()
            .init_resource::<KitFocus>()
            .init_resource::<Assets<Image>>()
            .init_resource::<MovieIds>()
            .add_message::<PlayMovie>()
            .add_message::<StopMovie>()
            .add_systems(Update, sync_a2_hover_biks);
        let full = Node { width: Val::Percent(100.0), height: Val::Percent(100.0), ..default() };
        let overlay = app.world_mut().spawn((A2HoverBikOverlay, Visibility::Hidden, full)).id();
        let button = app.world_mut().spawn((WidgetState::Hovered, A2HoverBik { path: "clip_a.bik", emblem: None })).add_child(overlay).id();
        app.update();
        assert!(app.world().resource::<Messages<PlayMovie>>().is_empty(), "no size of its own: nothing plays");

        app.world_mut().entity_mut(button).insert(NativeArtSize { scale: Vec2::splat(2.0), within: Vec2::new(400.0, 300.0) });
        app.update();
        let played: Vec<_> = app.world_mut().resource_mut::<Messages<PlayMovie>>().drain().collect();
        let MovieTarget::Panel(handle) = &played[0].target else { panic!("a panel movie") };
        // The decoder gives the picture the clip's size.
        let clip = Image::new_fill(Extent3d { width: 60, height: 40, depth_or_array_layers: 1 }, TextureDimension::D2, &[0, 0, 0, 255], TextureFormat::Rgba8UnormSrgb, default());
        app.world_mut().resource_mut::<Assets<Image>>().insert(handle.id(), clip).unwrap();
        app.update();
        let node = app.world().get::<Node>(overlay).unwrap();
        assert_eq!((node.width, node.height), (Val::Px(120.0), Val::Px(80.0)));
    }

    #[test]
    fn a2_hover_bik_starts_looping_primary_and_emblem_on_hover_and_stops_on_unhover() {
        use bevy::prelude::*;
        use crate::media::{MovieIds, MovieTarget, PlayMovie, StopMovie};
        use crate::ui::theme::KitFocus;
        use crate::shared::widgets::WidgetState;
        use super::{A2HoverBik, A2HoverBikOverlay, A2HoverBikState, A2SingleEmblemOverlay, sync_a2_hover_biks};
        use crate::ui::shell_art::ShellArt;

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

    #[test]
    fn an_idle_movie_loops_while_its_node_lives_and_stops_when_the_node_goes() {
        use bevy::prelude::*;
        use crate::media::{MovieIds, MovieTarget, PlayMovie, StopMovie};
        use super::{ShellIdleBik, ShellIdleBikState, sync_idle_biks};
        use crate::ui::shell_art::ShellArt;

        let mut app = App::new();
        app.insert_resource(ShellArt { enabled: true, ..default() })
            .init_resource::<ShellIdleBikState>()
            .init_resource::<Assets<Image>>()
            .init_resource::<MovieIds>()
            .add_message::<PlayMovie>()
            .add_message::<StopMovie>()
            .add_systems(Update, sync_idle_biks);
        let a = app.world_mut().spawn(ShellIdleBik("card_a.bik")).id();
        let b = app.world_mut().spawn(ShellIdleBik("card_b.bik")).id();
        app.update();
        app.update();
        let played: Vec<_> = app.world_mut().resource_mut::<Messages<PlayMovie>>().drain().collect();
        assert_eq!(played.len(), 2, "each node starts its movie once, and several play at a time");
        assert!(played.iter().all(|p| p.plays == -1 && matches!(p.target, MovieTarget::Panel(_))));
        assert!(app.world().get::<ImageNode>(a).is_some() && app.world().get::<ImageNode>(b).is_some(), "the node shows its movie");
        app.world_mut().entity_mut(a).despawn();
        app.update();
        let stopped: Vec<_> = app.world_mut().resource_mut::<Messages<StopMovie>>().drain().collect();
        assert_eq!(stopped.len(), 1, "only the movie of the node that went");
        assert_eq!(stopped[0].0, Some(played.iter().find(|p| p.name == "card_a.bik").unwrap().id));
    }

    #[test]
    fn an_idle_movie_that_breaks_off_gives_its_node_back_to_the_still_picture_and_is_not_started_again() {
        use bevy::prelude::*;
        use crate::media::{MovieIds, PlayMovie, StopMovie};
        use crate::shared::movies::{MovieFinished, MovieOutcome};
        use super::{ShellIdleBik, ShellIdleBikState, sync_idle_biks};
        use crate::ui::shell_art::ShellArt;

        let mut app = App::new();
        app.insert_resource(ShellArt { enabled: true, ..default() })
            .init_resource::<ShellIdleBikState>()
            .init_resource::<Assets<Image>>()
            .init_resource::<MovieIds>()
            .add_message::<PlayMovie>()
            .add_message::<StopMovie>()
            .add_message::<MovieFinished>()
            .add_systems(Update, sync_idle_biks);
        let broken = app.world_mut().spawn(ShellIdleBik("card_a.bik")).id();
        let sound = app.world_mut().spawn(ShellIdleBik("card_b.bik")).id();
        app.update();
        let played: Vec<_> = app.world_mut().resource_mut::<Messages<PlayMovie>>().drain().collect();
        let id_of = |name: &str| played.iter().find(|p| p.name == name).unwrap().id;
        // One plays to an end of its own (not a fault), the other breaks off.
        app.world_mut().write_message(MovieFinished { id: id_of("card_b.bik"), name: "card_b.bik".into(), outcome: MovieOutcome::Stopped });
        app.world_mut().write_message(MovieFinished { id: id_of("card_a.bik"), name: "card_a.bik".into(), outcome: MovieOutcome::Failed("broken frame".into()) });
        app.update();
        app.update();
        assert!(app.world().get::<ImageNode>(broken).is_none(), "the dark movie picture is gone: the still under it shows");
        assert!(app.world().get::<ImageNode>(sound).is_some(), "only a failure takes the picture off");
        assert!(app.world_mut().resource_mut::<Messages<PlayMovie>>().drain().next().is_none(), "a broken movie is not asked for again");
    }

    #[test]
    fn the_main_menu_flare_plays_once_shortly_after_the_menu_opens_then_at_its_interval_and_hides_between() {
        use bevy::prelude::*;
        use crate::media::{MovieIds, PlayMovie};
        use crate::shared::movies::{MovieFinished, MovieOutcome};
        use super::{A2MainFlare, A2MainFlareState, play_a2_main_flare};
        use crate::ui::shell_art::ShellArt;

        let mut app = App::new();
        app.insert_resource(ShellArt { enabled: true, ..default() })
            .init_resource::<A2MainFlareState>()
            .init_resource::<Time<Real>>()
            .init_resource::<Assets<Image>>()
            .init_resource::<MovieIds>()
            .add_message::<PlayMovie>()
            .add_message::<crate::media::StopMovie>()
            .add_message::<MovieFinished>()
            .add_systems(Update, play_a2_main_flare);
        let strip = app.world_mut().spawn((A2MainFlare, Visibility::Hidden)).id();
        let advance = |app: &mut App, secs: f32| {
            app.world_mut().resource_mut::<Time<Real>>().advance_by(std::time::Duration::from_secs_f32(secs));
            app.update();
        };
        let plays = |app: &mut App| app.world_mut().resource_mut::<Messages<PlayMovie>>().drain().collect::<Vec<_>>();
        advance(&mut app, 0.05);
        assert!(plays(&mut app).is_empty(), "not at once");
        advance(&mut app, 0.1);
        let first = plays(&mut app);
        assert_eq!(first.len(), 1);
        assert_eq!((first[0].name.as_str(), first[0].plays), (super::A2_MAIN_FLARE_BIK, 1), "once, not looping");
        assert_eq!(*app.world().get::<Visibility>(strip).unwrap(), Visibility::Inherited);
        advance(&mut app, 5.0);
        assert!(plays(&mut app).is_empty(), "not before the interval");
        app.world_mut().write_message(MovieFinished { id: first[0].id, name: first[0].name.clone(), outcome: MovieOutcome::Completed });
        advance(&mut app, 0.01);
        assert_eq!(*app.world().get::<Visibility>(strip).unwrap(), Visibility::Hidden, "the picture under it shows again");
        assert!(app.world().get::<ImageNode>(strip).is_none());
        advance(&mut app, 4.0);
        assert_eq!(plays(&mut app).len(), 1, "again an interval after the first start, not after its end");
        // Leaving the main menu ends the running play.
        app.world_mut().entity_mut(strip).despawn();
        advance(&mut app, 0.01);
        assert_eq!(app.world_mut().resource_mut::<Messages<crate::media::StopMovie>>().drain().count(), 1);
    }

    #[test]
    fn a_card_picture_keeps_its_own_size_unless_it_is_larger_than_the_card() {
        use bevy::math::Vec2;
        let card = super::NativeArtSize { scale: Vec2::splat(2.0), within: Vec2::new(640.0, 440.0) };
        assert_eq!(card.drawn(Vec2::new(320.0, 200.0)), Vec2::new(640.0, 400.0), "shorter than the card: its own size");
        assert_eq!(card.drawn(Vec2::new(1.0, 1.0)), Vec2::splat(2.0), "a placeholder stays a dot");
        assert_eq!(card.drawn(Vec2::new(480.0, 330.0)), Vec2::new(640.0, 440.0), "larger: fitted into the card");
        let wide = card.drawn(Vec2::new(640.0, 220.0));
        assert_eq!(wide, Vec2::new(640.0, 220.0), "fitted by its longer side, shape kept");
    }
}
