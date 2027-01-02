//! Fleet Ops' navigation column with STA64's title, controls and live scene.

use bevy::ecs::relationship::RelatedSpawnerCommands;
use bevy::math::{Rect, Vec2};
use bevy::prelude::*;

use super::layout::{Slot, contain_fit, region};
use super::screens::{Placed, cap};
use crate::frontend::screens::view::Ctx;
use crate::frontend::screens::{Act, Screen};
use crate::frontend::shell_art::ShellFallbackFrame;
use crate::ui::shell_art::ShellButton;
use crate::render::sprite_font::{FontRole, ScalableText, SpriteText, SpriteTextStyle, sprite_text_styled};
use crate::ui::theme::{Focusable, KitFocus};
use crate::shared::widgets::{UiButton, WidgetState};

const WHITE: Color = Color::srgb(231.0 / 255.0, 236.0 / 255.0, 242.0 / 255.0);
const GOLD: Color = Color::srgb(244.0 / 255.0, 185.0 / 255.0, 67.0 / 255.0);
const DIM: Color = Color::srgb(0.47, 0.47, 0.46);
pub(super) const BUTTON_BACK: Color = Color::srgba(0.02, 0.03, 0.05, 0.84);

#[derive(Component, Debug, Clone, Copy)]
pub(crate) struct MainMenuButton;

#[derive(Component, Debug, Clone, Copy)]
pub(crate) struct MainMenuLabel;

/// A campaign card of the Roots Single Player picture: the picture's own tile is the button,
/// so the node draws nothing and [`paint`] keeps it clear.
#[derive(Component, Debug, Clone, Copy)]
pub(crate) struct PictureCard;

/// The campaign name shown in the centre of the Single Player picture when this card is hovered.
#[derive(Component, Debug, Clone)]
pub(crate) struct PictureCardCaption(pub String);

/// The centred hover caption between the four campaign cards on the Roots Single Player picture.
#[derive(Component, Debug, Clone, Copy)]
pub(crate) struct PictureCardHoverLabel;

/// The mod's version number in the picture's corner.
#[derive(Component, Debug, Clone, Copy)]
pub(crate) struct MainMenuVersion;

type Box_<'a> = RelatedSpawnerCommands<'a, ChildOf>;

fn at(p: &mut Box_<'_>, slot: Slot, b: Vec2, content: impl Bundle) {
    let r = region(slot).px(b);
    p.spawn((
        Placed(slot),
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(r.min.x),
            top: Val::Px(r.min.y),
            width: Val::Px(r.width()),
            height: Val::Px(r.height()),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..default()
        },
        children![content],
    ));
}

/// One campaign card on the Roots picture: the whole tile `r` is the click area, no button or
/// overlaid text is drawn on the tile itself, and hovering the tile shows `text` in the centre
/// of the picture ([`PictureCardHoverLabel`]). `act` is `None` for a locked card, which stays off.
pub(super) fn picture_card(p: &mut Box_<'_>, slot: Slot, r: Rect, text: String, act: Option<crate::frontend::campaign::CampaignAct>) {
    picture_card_with_bik(p, slot, r, text, act, None);
}

/// Variant of [`picture_card`] that attaches an optional looping hover Bink (and centre emblem Bink).
pub(super) fn picture_card_with_bik(
    p: &mut Box_<'_>,
    slot: Slot,
    r: Rect,
    text: String,
    act: Option<crate::frontend::campaign::CampaignAct>,
    hover_bik: Option<(crate::frontend::shell_art::A2HoverBik, Option<crate::frontend::shell_art::NativeArtSize>)>,
) {
    let on = act.is_some();
    let mut entity = p.spawn((
        Placed(slot), MainMenuButton, PictureCard, PictureCardCaption(text), UiButton,
        if on { WidgetState::Normal } else { WidgetState::Disabled },
        BackgroundColor(Color::NONE),
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(r.min.x),
            top: Val::Px(r.min.y),
            width: Val::Px(r.width()),
            height: Val::Px(r.height()),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..default()
        },
    ));
    if let Some(act) = act {
        entity.insert((act, Focusable));
    }
    if let Some((bik, native)) = hover_bik {
        if let Some(native) = native {
            entity.insert(native);
        }
        entity.insert(bik).with_child((
            crate::frontend::shell_art::A2HoverBikOverlay,
            Pickable::IGNORE,
            Visibility::Hidden,
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(0.0),
                top: Val::Px(0.0),
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                ..default()
            },
        ));
    }
}

/// Centred hover label between the four campaign cards on the Single Player picture.
pub(super) fn picture_hover_label(p: &mut Box_<'_>, pic: Rect, scalable: bool) {
    let r = Rect::new(
        pic.min.x + 0.25 * pic.width(),
        pic.min.y + 0.45 * pic.height(),
        pic.min.x + 0.75 * pic.width(),
        pic.min.y + 0.55 * pic.height(),
    );
    picture_hover_label_in(p, r, 0.030 * pic.height(), scalable);
}

/// Hover label placed in a specific rectangle `r` (logical px) on the Single Player picture.
pub(super) fn picture_hover_label_in(p: &mut Box_<'_>, r: Rect, size: f32, scalable: bool) {
    p.spawn((
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(r.min.x),
            top: Val::Px(r.min.y),
            width: Val::Px(r.width()),
            height: Val::Px(r.height()),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..default()
        },
        Pickable::IGNORE,
        children![(PictureCardHoverLabel, caption(String::new(), size, WHITE, FontRole::Medium, scalable))],
    ));
}

fn caption(text: impl Into<String>, size: f32, color: Color, role: FontRole, scalable: bool) -> impl Bundle {
    sprite_text_styled(text, size, color, SpriteTextStyle::role(role).with_scalable(scalable))
}

fn title<'a>(ctx: &'a Ctx<'_>) -> &'a str {
    ctx.active_mod.0.as_deref()
        .and_then(|folder| ctx.data.mods.iter().find(|m| m.folder.eq_ignore_ascii_case(folder)))
        .map(|m| m.name.trim())
        .filter(|name| !name.is_empty())
        .unwrap_or("STA64")
}

fn title_size(name: &str, scale: f32) -> f32 {
    // Reserve roughly two lines for long mod names inside the title's wide region.
    // Wrapping handles word boundaries; the size also keeps long single words legible.
    let chars = name.chars().count().max(1) as f32;
    (68.0_f32.min(680.0 * 2.0 / (chars * 0.6)).max(24.0)) * scale
}

/// Width over height of the Fleet Operations main-menu pictures (800x600 and Roots' 1200x900).
/// Read from data.
const ROOTS_PICTURE_ASPECT: f32 = 4.0 / 3.0;
/// The Roots picture's own button panel, as fractions of the picture: left, top, width, height.
/// Measured from a frame of the stock Roots main menu (evidence: measured). Only the tests' reference
/// for where the picture draws its panel: the column must stay inside it.
#[cfg(test)]
const ROOTS_PICTURE_PANEL: [f32; 4] = [0.375, 0.3625, 0.25, 0.3995];
/// Cap height over font size of the sprite faces. Arranged.
const CAP_PER_EM: f32 = 0.7;

/// Where a Fleet Operations game's main form puts its button column and version line over the
/// main picture, as fractions of the picture. The form is the hook's own (code, not data); the
/// picture and the button art come from the mount, the mod first.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct MainForm {
    /// Column left edge and button width, fractions of the picture width.
    x: f32,
    w: f32,
    /// Button height, fraction of the picture height.
    h: f32,
    /// Button tops in the form's order: Single Player, Instant Action, Multiplayer, Map Editor,
    /// Options, Credits, Exit. Fractions of the picture height.
    tops: [f32; 7],
    /// Label cap height, fraction of the picture height.
    cap: f32,
    /// Vertical centre of the version line, fraction of the picture height. The line is centred
    /// on the picture's middle, as the form centres it on its width.
    version_y: f32,
    /// The pill art the form gives its buttons.
    art: ShellButton,
}

/// Roots' main form: 1200x900, the wide pill. Read from the hook's form (static) and measured
/// from a frame of the stock Roots main menu (evidence: measured).
const ROOTS_FORM: MainForm = MainForm {
    x: 0.401,
    w: 0.201,
    h: 0.032,
    tops: [0.3875, 0.4341, 0.4807, 0.5273, 0.5739, 0.6205, 0.6671],
    cap: 0.0175,
    version_y: 0.731,
    art: ShellButton::Main,
};

/// Fleet Operations 3.x and 4.0 share one main form: 800x600, the small pill, its column centred
/// on the picture. Read from the hook's form and FormCreate (static); not checked on a frame.
const FLEET_OPS_FORM: MainForm = MainForm {
    x: 324.0 / 800.0,
    w: 152.0 / 800.0,
    h: 22.0 / 600.0,
    tops: [232.0 / 600.0, 263.0 / 600.0, 296.0 / 600.0, 328.0 / 600.0, 360.0 / 600.0, 392.0 / 600.0, 424.0 / 600.0],
    // The label takes the share of the button height it takes on Roots' frame. Arranged.
    cap: 22.0 / 600.0 * (0.0175 / 0.032),
    // The version label's top plus half its line. Read from the hook's form (static).
    version_y: 479.5 / 600.0,
    art: ShellButton::MainNarrow,
};

/// The main form of the mounted Fleet Operations game, by the game whose hook draws the menu:
/// Roots for the Roots profile, the 3.x/4.0 form for the other two. `None` outside a stock Fleet
/// Operations look, where STA64's own column and title stand.
pub(super) fn main_form(ctx: &Ctx) -> Option<MainForm> {
    if !ctx.fleet_ops() {
        return None;
    }
    Some(if ctx.data.content.profile() == sta_content::Profile::Fo4 { ROOTS_FORM } else { FLEET_OPS_FORM })
}

/// Whether the Single Player screen is laid out on Roots' own campaign picture, which only Roots
/// ships. Grade: arranged.
pub(super) fn on_roots_picture(ctx: &Ctx) -> bool {
    ctx.stock_look() && ctx.data.content.profile() == sta_content::Profile::Fo4
}

/// Whether the front page and Single Player screen use stock Armada II's 4:3 picture layout
/// (executable, static).
pub(super) fn on_a2_picture(ctx: &Ctx) -> bool {
    ctx.stock_look() && ctx.armada_ii()
}

/// Whether the front page and Single Player screen use stock Armada I's 4:3 picture layout
/// (executable, static).
pub(super) fn on_a1_picture(ctx: &Ctx) -> bool {
    ctx.armada_i()
}

/// The screen a game's shell offers Instant Action on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum InstantActionEntry {
    /// A button of the main menu.
    MainMenu,
    /// The lowest of the connection buttons on the Multiplayer screen; the main menu has none.
    MultiplayerScreen,
}

impl InstantActionEntry {
    pub(crate) fn of(profile: sta_content::Profile) -> Self {
        use sta_content::Profile;
        match profile {
            // Read from the executable (static): the main menu creates no such control, the
            // connection screen's fourth button opens the game set-up without a network step.
            Profile::Sta1Classic => Self::MultiplayerScreen,
            // Read from the executable (static): one of the main picture's three movie buttons.
            Profile::Sta2Classic => Self::MainMenu,
            // Read from each hook's main form (static): the second button of the column.
            Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => Self::MainMenu,
            // STA64's own menu.
            Profile::Native => Self::MainMenu,
        }
    }
}

fn a1_rect(pic: Rect, x: f32, y: f32, w: f32, h: f32) -> Rect {
    let sx = pic.width() / 640.0;
    let sy = pic.height() / 480.0;
    Rect::new(pic.min.x + x * sx, pic.min.y + y * sy, pic.min.x + (x + w) * sx, pic.min.y + (y + h) * sy)
}

fn a1_sprite_button(
    p: &mut Box_<'_>,
    slot: Slot,
    r: Rect,
    act: Option<Act>,
    stems: [&'static str; 3],
) {
    let state = if act.is_some() { WidgetState::Normal } else { WidgetState::Disabled };
    let mut entity = p.spawn((
        Placed(slot), MainMenuButton, PictureCard, UiButton, state, BackgroundColor(Color::NONE),
        crate::frontend::shell_art::ShellSpriteButton(stems),
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(r.min.x),
            top: Val::Px(r.min.y),
            width: Val::Px(r.width()),
            height: Val::Px(r.height()),
            ..default()
        },
    ));
    if let Some(act) = act {
        entity.insert((act, Focusable));
    }
}

fn a1_quadrant_bik(
    p: &mut Box_<'_>,
    r: Rect,
    act: Option<Act>,
    idle_bik: &'static str,
    hover_bik: &'static str,
) {
    // The idle movie loops for as long as the menu is up (executable, static); its first frame
    // stands under it until the movie has one.
    p.spawn((
        crate::frontend::shell_art::A2SingleOverlay(idle_bik),
        Pickable::IGNORE,
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(r.min.x),
            top: Val::Px(r.min.y),
            width: Val::Px(r.width()),
            height: Val::Px(r.height()),
            ..default()
        },
        children![(
            crate::frontend::shell_art::ShellIdleBik(idle_bik),
            Pickable::IGNORE,
            Node { position_type: PositionType::Absolute, left: Val::Px(0.0), top: Val::Px(0.0), width: Val::Percent(100.0), height: Val::Percent(100.0), ..default() },
        )],
    ));
    let state = if act.is_some() { WidgetState::Normal } else { WidgetState::Disabled };
    let mut entity = p.spawn((
        MainMenuButton, PictureCard, UiButton, state, BackgroundColor(Color::NONE),
        crate::frontend::shell_art::A2HoverBik { path: hover_bik, emblem: None },
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(r.min.x),
            top: Val::Px(r.min.y),
            width: Val::Px(r.width()),
            height: Val::Px(r.height()),
            ..default()
        },
    ));
    if let Some(act) = act {
        entity.insert((act, Focusable));
    }
    entity.with_child((
        crate::frontend::shell_art::A2HoverBikOverlay,
        Pickable::IGNORE,
        Visibility::Hidden,
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(0.0),
            top: Val::Px(0.0),
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            ..default()
        },
    ));
}

/// Stock Armada I main menu (640x480 4:3 picture, 4 animated quadrant Binks, and 6 graphical
/// 3-state buttons; executable, static). The original has no Instant Action here: it is a button
/// of the Multiplayer screen ([`InstantActionEntry`]).
fn spawn_a1_picture(p: &mut Box_<'_>, b: Vec2) {
    use crate::frontend::shell_art::{
        A1_BTN_CREDITS, A1_BTN_INTRO, A1_BTN_MULTI, A1_BTN_OPTIONS, A1_BTN_QUIT, A1_BTN_SINGLE,
        A1_MAIN_CRED_HOVER, A1_MAIN_CRED_IDLE, A1_MAIN_MULTI_HOVER, A1_MAIN_MULTI_IDLE,
        A1_MAIN_OPT_HOVER, A1_MAIN_OPT_IDLE, A1_MAIN_SINGLE_HOVER, A1_MAIN_SINGLE_IDLE,
    };
    let pic = picture_rect(b);
    // 4 quadrant idle/hover Binks (executable, static).
    a1_quadrant_bik(p, a1_rect(pic, 0.0, 45.0, 226.0, 178.0), Some(Act::Goto(Screen::SinglePlayer)), A1_MAIN_SINGLE_IDLE, A1_MAIN_SINGLE_HOVER);
    a1_quadrant_bik(p, a1_rect(pic, 353.0, 32.0, 226.0, 174.0), Some(Act::Goto(Screen::Multiplayer)), A1_MAIN_MULTI_IDLE, A1_MAIN_MULTI_HOVER);
    a1_quadrant_bik(p, a1_rect(pic, 0.0, 285.0, 370.0, 160.0), Some(Act::Goto(Screen::Settings)), A1_MAIN_OPT_IDLE, A1_MAIN_OPT_HOVER);
    a1_quadrant_bik(p, a1_rect(pic, 408.0, 217.0, 200.0, 199.0), None, A1_MAIN_CRED_IDLE, A1_MAIN_CRED_HOVER);
    // 6 graphical 3-state buttons (executable, static).
    a1_sprite_button(p, Slot::MainSinglePlayer, a1_rect(pic, 22.0, 10.0, 136.0, 16.0), Some(Act::Goto(Screen::SinglePlayer)), A1_BTN_SINGLE);
    a1_sprite_button(p, Slot::MainMultiplayer, a1_rect(pic, 488.0, 10.0, 137.0, 16.0), Some(Act::Goto(Screen::Multiplayer)), A1_BTN_MULTI);
    a1_sprite_button(p, Slot::MainOptions, a1_rect(pic, 22.0, 452.0, 100.0, 16.0), Some(Act::Goto(Screen::Settings)), A1_BTN_OPTIONS);
    a1_sprite_button(p, Slot::MainExit, a1_rect(pic, 544.0, 415.0, 67.0, 16.0), Some(Act::Exit), A1_BTN_QUIT);
    a1_sprite_button(p, Slot::MainCredits, a1_rect(pic, 513.0, 433.0, 84.0, 15.0), None, A1_BTN_CREDITS);
    a1_sprite_button(p, Slot::MainMapEditor, a1_rect(pic, 439.0, 451.0, 140.0, 16.0), None, A1_BTN_INTRO);
}

fn a2_rect(pic: Rect, x: f32, y: f32, w: f32, h: f32) -> Rect {
    let sx = pic.width() / 800.0;
    let sy = pic.height() / 600.0;
    Rect::new(pic.min.x + x * sx, pic.min.y + y * sy, pic.min.x + (x + w) * sx, pic.min.y + (y + h) * sy)
}

fn a2_main_hit(
    p: &mut Box_<'_>,
    slot: Slot,
    r: Rect,
    act: Option<Act>,
    cluster_hover: Option<&'static str>,
    hover_bik: Option<&'static str>,
) {
    let state = if act.is_some() { WidgetState::Normal } else { WidgetState::Disabled };
    let mut entity = p.spawn((
        Placed(slot), MainMenuButton, PictureCard, UiButton, state, BackgroundColor(Color::NONE),
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(r.min.x),
            top: Val::Px(r.min.y),
            width: Val::Px(r.width()),
            height: Val::Px(r.height()),
            ..default()
        },
    ));
    if let Some(act) = act {
        entity.insert((act, Focusable));
    }
    if let Some(stem) = cluster_hover {
        entity.insert(crate::frontend::shell_art::A2ClusterHot(stem));
    }
    if let Some(path) = hover_bik {
        entity.insert(crate::frontend::shell_art::A2HoverBik { path, emblem: None }).with_child((
            crate::frontend::shell_art::A2HoverBikOverlay,
            Pickable::IGNORE,
            Visibility::Hidden,
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(0.0),
                top: Val::Px(0.0),
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                ..default()
            },
        ));
    }
}

/// Stock Armada II main menu: transparent hit areas over the 4:3 main picture's baked quadrants
/// and bottom-right cluster (MainMenuDlgProc; executable, static).
fn spawn_a2_picture(p: &mut Box_<'_>, b: Vec2) {
    use crate::frontend::shell_art::{
        A2_MAIN_CREDITS, A2_MAIN_EXIT, A2_MAIN_INSTANT_BIK, A2_MAIN_MULTI_BIK, A2_MAIN_OPTIONS,
        A2_MAIN_SINGLE_BIK, A2MainClusterOverlay,
    };
    let pic = picture_rect(b);
    // Bottom-right cluster highlight overlay (330x210 at 454,382; executable, static).
    let cluster = a2_rect(pic, 454.0, 382.0, 330.0, 210.0);
    p.spawn((
        A2MainClusterOverlay,
        Pickable::IGNORE,
        Visibility::Hidden,
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(cluster.min.x),
            top: Val::Px(cluster.min.y),
            width: Val::Px(cluster.width()),
            height: Val::Px(cluster.height()),
            ..default()
        },
    ));
    // The flare movie across the logo, played once now and then (800x145 at 0,210; executable, static).
    let flare = a2_rect(pic, 0.0, 210.0, 800.0, 145.0);
    p.spawn((
        crate::frontend::shell_art::A2MainFlare,
        Pickable::IGNORE,
        Visibility::Hidden,
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(flare.min.x),
            top: Val::Px(flare.min.y),
            width: Val::Px(flare.width()),
            height: Val::Px(flare.height()),
            ..default()
        },
    ));
    // Three quadrant buttons with hover Bink animations (executable, static).
    a2_main_hit(p, Slot::MainSinglePlayer, a2_rect(pic, 14.0, 31.0, 320.0, 168.0), Some(Act::Goto(Screen::SinglePlayer)), None, Some(A2_MAIN_SINGLE_BIK));
    a2_main_hit(p, Slot::MainInstantAction, a2_rect(pic, 480.0, 0.0, 320.0, 200.0), Some(Act::Goto(Screen::Setup)), None, Some(A2_MAIN_INSTANT_BIK));
    a2_main_hit(p, Slot::MainMultiplayer, a2_rect(pic, 50.0, 385.0, 220.0, 210.0), Some(Act::Goto(Screen::Multiplayer)), None, Some(A2_MAIN_MULTI_BIK));
    // Bottom-right cluster buttons (executable, static).
    a2_main_hit(p, Slot::MainOptions, a2_rect(pic, 470.0, 400.0, 150.0, 68.0), Some(Act::Goto(Screen::Settings)), Some(A2_MAIN_OPTIONS), None);
    a2_main_hit(p, Slot::MainExit, a2_rect(pic, 648.0, 400.0, 120.0, 68.0), Some(Act::Exit), Some(A2_MAIN_EXIT), None);
    a2_main_hit(p, Slot::MainCredits, a2_rect(pic, 648.0, 502.0, 120.0, 74.0), None, Some(A2_MAIN_CREDITS), None);
}

/// The fitted picture inside the box `b`, px.
pub(super) fn picture_rect(b: Vec2) -> Rect {
    let [left, top, width, height] = contain_fit(b, ROOTS_PICTURE_ASPECT);
    Rect::new(left * b.x, top * b.y, (left + width) * b.x, (top + height) * b.y)
}

/// The Roots picture's drawn panel inside the box `b`, px: the tests' reference for the column.
#[cfg(test)]
fn picture_panel(b: Vec2) -> Rect {
    let pic = picture_rect(b);
    let [x, y, w, h] = ROOTS_PICTURE_PANEL;
    let min = pic.min + Vec2::new(x, y) * pic.size();
    Rect::from_corners(min, min + Vec2::new(w, h) * pic.size())
}

/// The form's seven button rectangles inside the picture `pic`, in the form's order.
fn form_rows(form: &MainForm, pic: Rect) -> [Rect; 7] {
    form.tops.map(|top| {
        let min = pic.min + Vec2::new(form.x, top) * pic.size();
        Rect::from_corners(min, min + Vec2::new(form.w, form.h) * pic.size())
    })
}

/// Every Fleet Operations main form lists Map Editor (fifth in the stock order) before Options
/// (fourth). Read from the hook's form (static).
fn form_order<T>(rows: &mut [T]) {
    rows.swap(3, 4);
}

/// The mod's version for the bottom of the panel: the active mod's manifest version,
/// falling back to the mounted base install's `info.ini` version.
fn version<'a>(ctx: &'a Ctx<'_>) -> Option<&'a str> {
    ctx.active_mod.0.as_deref()
        .and_then(|folder| ctx.data.mods.iter().find(|m| m.folder.eq_ignore_ascii_case(folder)))
        .and_then(|m| m.version.as_deref())
        .or(ctx.data.base_version.as_deref())
        .map(str::trim)
        .filter(|v| !v.is_empty())
}

#[allow(clippy::too_many_arguments)]
fn button(p: &mut Box_<'_>, size: f32, slot: Slot, r: Rect, text: String, act: Option<Act>, scalable: bool, art: ShellButton) {
    let state = if act.is_some() { WidgetState::Normal } else { WidgetState::Disabled };
    let ink = if act.is_some() { WHITE } else { DIM };
    let mut entity = p.spawn((
        Placed(slot), MainMenuButton, UiButton, state, BackgroundColor(BUTTON_BACK),
        art,
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(r.min.x),
            top: Val::Px(r.min.y),
            width: Val::Px(r.width()),
            height: Val::Px(r.height()),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..default()
        },
        children![
            (MainMenuLabel, caption(text, size, ink, FontRole::Medium, scalable)),
        ],
    ));
    if let Some(act) = act {
        entity.insert((act, Focusable));
    }
}

/// A label as the look sets it: capitals under LCARS, the install's own case under a stock look.
fn label(ctx: &Ctx, text: String) -> String {
    ctx.theme.caps(&text, ctx.theme.caps_buttons)
}

/// Build only the front page. Other stock screens keep their existing widgets.
pub(super) fn spawn(p: &mut Box_<'_>, ctx: &Ctx, b: Vec2) {
    if on_a1_picture(ctx) {
        spawn_a1_picture(p, b);
        return;
    }
    if on_a2_picture(ctx) {
        spawn_a2_picture(p, b);
        return;
    }
    let scale = b.y / 1080.0;
    let form = main_form(ctx);
    // No original draws a title over its main picture: on a Fleet Operations form the title is
    // STA64's stand-in for a mount without one, hidden while the picture is drawn.
    let name = title(ctx);
    let title_node = (
        ScalableText,
        sprite_text_styled(
            name.to_owned(), title_size(name, scale), GOLD,
            SpriteTextStyle::role(FontRole::VeryLarge).wrapped(region(Slot::MainTitle).px(b).width()),
        ),
    );
    let r = region(Slot::MainDivider).px(b);
    let divider = (Node { width: Val::Px(r.width()), height: Val::Px(r.height()), ..default() }, BackgroundColor(GOLD));
    if form.is_some() {
        at(p, Slot::MainTitle, b, (title_node, ShellFallbackFrame));
        at(p, Slot::MainDivider, b, (divider, ShellFallbackFrame));
    } else {
        at(p, Slot::MainTitle, b, title_node);
        at(p, Slot::MainDivider, b, divider);
    }

    // Stock profiles have no Mod manager here; it sits under Options.
    let map_editor = if form.is_some() { "Map Editor" } else { "Map editor" };
    let mut rows = vec![
        (Slot::MainSinglePlayer, label(ctx, cap(ctx, "single_player", "Single player")), Some(Act::Goto(Screen::SinglePlayer))),
        (Slot::MainInstantAction, label(ctx, cap(ctx, "instant_action", "Instant action")), Some(Act::Goto(Screen::Setup))),
        (Slot::MainMultiplayer, label(ctx, cap(ctx, "multiplayer", "Multiplayer")), Some(Act::Goto(Screen::Multiplayer))),
        (Slot::MainOptions, label(ctx, cap(ctx, "options", "Options")), Some(Act::Goto(Screen::Settings))),
        (Slot::MainMapEditor, label(ctx, cap(ctx, "map_editor", map_editor)), Some(Act::PickEditorMap)),
        (Slot::MainCredits, label(ctx, cap(ctx, "credits", "Credits")), None),
        (Slot::MainExit, label(ctx, crate::shared::i18n::tr("Exit")), Some(Act::Exit)),
    ];
    let pic = picture_rect(b);
    let Some(form) = form else {
        if !ctx.stock_look() {
            rows.push((Slot::MainMods, label(ctx, cap(ctx, "mod_manager", "Mod manager")), Some(Act::PickMod)));
        }
        if !ctx.data.single_player {
            rows.retain(|(slot, ..)| *slot != Slot::MainSinglePlayer);
        }
        for (slot, text, act) in rows {
            button(p, 26.0 * scale, slot, region(slot).px(b), text, act, ctx.theme.scalable_text, ShellButton::Main);
        }
        return;
    };
    form_order(&mut rows);
    let size = form.cap * pic.height() / CAP_PER_EM;
    for ((slot, text, act), r) in rows.into_iter().zip(form_rows(&form, pic)) {
        // The other buttons keep their places; the top one stays empty (evidence: measured).
        if slot == Slot::MainSinglePlayer && !ctx.data.single_player {
            continue;
        }
        button(p, size, slot, r, text, act, ctx.theme.scalable_text, form.art);
    }

    if let Some(version) = version(ctx) {
        let size = 18.0 * scale;
        let centre = pic.min.y + form.version_y * pic.height();
        p.spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(pic.min.x + 0.25 * pic.width()),
                top: Val::Px(centre - size * 0.75),
                width: Val::Px(0.5 * pic.width()),
                height: Val::Px(size * 1.5),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            children![(MainMenuVersion, caption(version.to_owned(), size, Color::srgb(0.82, 0.85, 0.90), FontRole::Small, ctx.theme.scalable_text))],
        ));
    }
}

type PaintedButton = (Entity, &'static WidgetState, Option<&'static Children>, &'static mut BackgroundColor, Has<ImageNode>, Has<PictureCard>, Option<&'static PictureCardCaption>);

/// Restore the dark fallback if the mounted install has no usable button art, and keep the
/// centred Single Player campaign hover caption in sync with whichever card is hovered.
pub(crate) fn paint(
    focus: Res<KitFocus>,
    mut buttons: Query<PaintedButton, With<MainMenuButton>>,
    mut labels: Query<&mut SpriteText, (With<MainMenuLabel>, Without<PictureCardHoverLabel>)>,
    mut hover_labels: Query<&mut SpriteText, With<PictureCardHoverLabel>>,
) {
    let mut hovered_card: Option<(&str, bool)> = None;
    for (entity, state, children, mut background, has_art, card, card_caption) in &mut buttons {
        let wanted = if has_art || card { Color::NONE } else { BUTTON_BACK };
        if background.0 != wanted {
            background.0 = wanted;
        }
        if card && let Some(cap) = card_caption
            && (matches!(state, WidgetState::Hovered | WidgetState::Pressed) || focus.0 == Some(entity))
        {
            hovered_card = Some((cap.0.as_str(), *state != WidgetState::Disabled));
        }
        let ink = match state {
            WidgetState::Disabled => DIM,
            WidgetState::Pressed => WHITE,
            WidgetState::Hovered => GOLD,
            WidgetState::Normal if focus.0 == Some(entity) => GOLD,
            WidgetState::Normal => WHITE,
        };
        if let Some(children) = children {
            for child in children.iter() {
                if let Ok(mut label) = labels.get_mut(child)
                    && label.color != ink
                {
                    label.color = ink;
                }
            }
        }
    }
    for mut hover in &mut hover_labels {
        let (want_text, want_color) = match hovered_card {
            Some((text, open)) => (text, if open { WHITE } else { DIM }),
            None => ("", WHITE),
        };
        if hover.text != want_text {
            hover.text = want_text.to_owned();
        }
        if hover.color != want_color {
            hover.color = want_color;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frontend::screens::stock::layout::fit_box;

    #[test]
    fn rows_stay_inside_the_pictures_panel_at_every_window_shape() {
        for window in [Vec2::new(1440.0, 1080.0), Vec2::new(1920.0, 1080.0), Vec2::new(2560.0, 1080.0)] {
            let b = fit_box(window);
            let pic = picture_rect(b);
            let panel = picture_panel(b);
            assert!(panel.min.x >= pic.min.x && panel.max.x <= pic.max.x && panel.min.y >= pic.min.y && panel.max.y <= pic.max.y, "{window:?}");
            for form in [ROOTS_FORM, FLEET_OPS_FORM] {
                let rows = form_rows(&form, pic);
                for r in &rows {
                    assert!(r.min.x >= pic.min.x && r.max.x <= pic.max.x && r.min.y >= pic.min.y && r.max.y <= pic.max.y, "{window:?} {r:?}");
                }
                assert!(rows.windows(2).all(|w| w[0].max.y <= w[1].min.y), "{window:?}: rows do not overlap");
                // Each form centres its column on the picture's middle.
                assert!((rows[0].center().x - pic.center().x).abs() < 0.01 * pic.width(), "{window:?} {form:?}");
            }
            for r in form_rows(&ROOTS_FORM, pic) {
                assert!(r.min.x >= panel.min.x && r.max.x <= panel.max.x && r.min.y >= panel.min.y && r.max.y <= panel.max.y, "{window:?} {r:?}");
            }
        }
    }

    #[test]
    fn every_fleet_ops_form_lists_map_editor_before_options() {
        let mut order = ["single", "instant", "multi", "options", "editor", "credits", "exit"];
        form_order(&mut order);
        assert_eq!(order, ["single", "instant", "multi", "editor", "options", "credits", "exit"]);
    }

    #[test]
    fn the_3x_and_4_0_form_uses_the_small_pill_and_roots_the_wide_one() {
        assert_eq!(FLEET_OPS_FORM.art, crate::ui::shell_art::ShellButton::MainNarrow);
        assert_eq!(ROOTS_FORM.art, crate::ui::shell_art::ShellButton::Main);
    }

    #[test]
    fn the_panel_follows_the_pillarboxed_picture_in_a_wide_box() {
        let wide = picture_panel(Vec2::new(1920.0, 1080.0));
        let narrow = picture_panel(Vec2::new(1440.0, 1080.0));
        // The same 4:3 picture: the panel keeps its size and only its place in the box moves.
        assert!((wide.width() - narrow.width()).abs() < 1.0 && (wide.height() - narrow.height()).abs() < 1.0);
        assert!(wide.min.x > narrow.min.x);
        assert!((wide.center().x - 960.0).abs() < 2.0, "the panel is centred in the box like the picture");
    }

    #[test]
    fn a2_main_menu_hit_regions_fit_the_4x3_picture_without_overlap() {
        let rects_design = [
            (14.0, 31.0, 320.0, 168.0),
            (480.0, 0.0, 320.0, 200.0),
            (50.0, 385.0, 220.0, 210.0),
            (470.0, 400.0, 150.0, 68.0),
            (648.0, 400.0, 120.0, 68.0),
            (648.0, 502.0, 120.0, 74.0),
        ];
        for window in [Vec2::new(800.0, 600.0), Vec2::new(1920.0, 1080.0), Vec2::new(2560.0, 1080.0)] {
            let pic = picture_rect(fit_box(window));
            let placed: Vec<Rect> = rects_design.iter().map(|&(x, y, w, h)| a2_rect(pic, x, y, w, h)).collect();
            for (i, &r) in placed.iter().enumerate() {
                assert!(r.min.x >= pic.min.x - 0.1 && r.max.x <= pic.max.x + 0.1 && r.min.y >= pic.min.y - 0.1 && r.max.y <= pic.max.y + 0.1, "{window:?} {i} {r:?}");
                for (j, &other) in placed[..i].iter().enumerate() {
                    assert!(r.intersect(other).is_empty(), "{window:?} {i} overlaps {j}");
                }
            }
        }
    }
}
