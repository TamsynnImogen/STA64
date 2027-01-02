//! The in-game menu (UI-34, the minimum of UI-20): a modal over the running match with
//! **Resume**, **Options**, **Diagnostics**, **Exit to main menu** and **Quit to desktop**.
//!
//! # What the player does
//!
//! Esc (the rebindable action [`Action::GameMenu`]; the stock games bind `mainMenu` to Esc in
//! their `Input.map`, read from the Armada II, Fleet Operations and Roots installs, and Armada I
//! has no such line) opens it. Esc again closes it (on a subpage and on a question it goes
//! back one step). The top-right icon row of UI-20 opens it by writing [`OpenInGameMenu`].
//!
//! - **Resume** closes it. **Options** shows the front end's options panel
//!   ([`options_body`](crate::ui::options::options_body)): the same sliders and
//!   toggles, written to the same [`Settings`] resource that UI-29 saves, so a change persists.
//!   **Diagnostics** previews warnings and gives the disk report path.
//!   **Exit to main menu** asks, then writes [`LeaveMatch`]; **Quit to desktop** asks, then
//!   writes `AppExit`.
//! - Single player pauses the sim while the menu is open (the stock game does; the evidence is
//!   the original's behaviour, not measured here). A networked match must not pause (lockstep):
//!   whoever starts one inserts [`NetworkedMatch`] and the menu then leaves the clock alone.
//! - The map's selection, orders, camera and the HUD placement modes do not see the mouse or keys
//!   while it is open (the overlay takes the pointer; the input chains wait on [`menu_closed`]). An armed
//!   command or placement neither takes the Esc that opens the menu nor is lost by it.
//!
//! # Leaving
//!
//! The one way out of a match is [`LeaveMatch`] (what F10 writes too): `game::flow` takes the
//! state back to `FrontEnd`, and everything of the match goes with the state change
//! (`OnEnter(FrontEnd)`: `flow::clear_match`, `map::clear_match`, `mission_host::finish_mission`,
//! this module's reset on `OnExit(InGame)`). A campaign mission left this way has no outcome, so
//! `finish_mission` records an abandon (a loss, progress unchanged), exactly as F10 does.
//! [`leave_current_match`] is the function to call. **Multiplayer hooks in there:** the net match
//! (INT-M5) listens to `LeaveMatch` to leave its session (`net_match::net_duties` already writes
//! it for an ended game) and drops its `NetGame` with `clear_net` on `OnEnter(FrontEnd)`; it also
//! inserts [`NetworkedMatch`] when it links and removes it there.
//!
//! # Layout
//!
//! The regions are fractions of the stock box (UI-22's `fit_box`, 4:3 to 16:9 centred in the
//! window) over the 800x600 design screen. **Arranged**, all of them: the stock in-mission menu is
//! a dialog of the executable whose only measured point (Refit's `ui/MENUS.md`) is Return to Game at
//! design (91, 579); the rest of its column is not measured, and a column in a corner is not what
//! a modal over a match wants, so this menu is centred. Captions: the mounted `label.map` where
//! it has the key (`return`, `options`), translated English otherwise.
//!
//! **Around the box.** In a stock look whose menu picture is mounted the window is black wherever the box is not, on
//! every page: the original's menu fills its screen, so the match is not seen beside it
//! ([`page_surround`]). STA64's own look, and a stock look without the picture, is a panel over the dimmed match.
//!
//! The menu belongs to the front end flow (`AppState`): with `--skirmish` (no `FlowPlugin`, no state
//! changes) it stays inert.
//!
//! # Runs only in a match
//!
//! Every system here is gated on `AppState::InGame` (the state, not resources that exist only
//! during a match) except the settings-to-volume wiring, which is harmless anywhere, and the
//! reset on leaving.

use bevy::ecs::relationship::RelatedSpawnerCommands;
use bevy::math::{Rect, Vec2};
use bevy::prelude::*;

/// Global z of the in-game menu.
pub const MENU_Z: i32 = 960;

use crate::app::{AppState, GameSet};
use crate::clock::AnimClock;
use crate::shared::diagnostics::Diagnostics;
use crate::shared::settings::Settings;
use crate::ui::options::{self, OptionsTab, SettingsControlsPlugin};
use crate::ui::shell_layout::{Grade, Region, ScreensCamera, StockBox, page_surround, track_box};
use crate::ui::shell_art::{A1_CONFIRM_PICTURE, A1_LOAD_PICTURE, FO_WARNING_PICTURE, OPTIONS_PICTURE, OverlayShellButton, ShellArt, ShellButton};
use crate::shared::run::LeaveMatch;
use crate::shared::keys::{Action, KeyBindings};
use crate::shared::i18n::{Strings, tr};
use crate::ui::theme::{ButtonClicked, Dropdown, KitFocus, Theme, ThemePlugin, kit_button, kit_text};
use crate::shared::mounted::Mounted;

/// Open the in-game menu. The HUD's menu button (UI-20) writes this; so does Esc.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpenInGameMenu;

/// Present while the match is a networked one: the menu then never pauses the sim.
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct NetworkedMatch;

/// The player paused the match with the pause key (UI-48): single player only. The
/// pause box shows while it is set and the menu is closed.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PlayerPause(pub bool);

use crate::shared::run::{InGameMenu, MenuPage, MissionWindow};


/// Leave the current match for the main menu: single player, a campaign mission (recorded as an
/// abandon) and, once INT-M5 listens, a networked match. The only place a player-initiated leave
/// is written; the flow does the rest.
pub fn leave_current_match(leave: &mut MessageWriter<LeaveMatch>) {
    leave.write(LeaveMatch);
}

/// What a button of the menu does.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuAct {
    Resume,
    /// Opens the Save screen (UI-56).
    Save,
    /// Opens the Load screen (UI-56).
    Load,
    Options,
    Diagnostics,
    /// Closes the pause menu and opens the mission objectives modal (Armada I missions).
    Objectives,
    /// Back from a subpage, or "No" on a question.
    Back,
    AskExit,
    AskQuit,
    /// "Yes" on the question the page asks.
    Confirm,
}

/// Each part of the menu, by what it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MenuSlot {
    Panel,
    Title,
    Resume,
    Save,
    Load,
    Options,
    Diagnostics,
    Exit,
    Quit,
    Objectives,
    OptionsPanel,
    OptionsTitle,
    OptionsBody,
    OptionsBack,
    DiagnosticsPanel,
    DiagnosticsTitle,
    DiagnosticsSummary,
    DiagnosticsWarning1,
    DiagnosticsWarning2,
    DiagnosticsWarning3,
    DiagnosticsWarning4,
    DiagnosticsReport,
    DiagnosticsBack,
    ConfirmPanel,
    ConfirmTitle,
    ConfirmLine1,
    ConfirmLine2,
    Yes,
    No,
}

const fn a(x: f32, y: f32, w: f32, h: f32) -> Region {
    Region { x, y, w, h, grade: Grade::Arranged }
}

/// The region of `slot` on the 800x600 design screen. All arranged (see the module docs).
pub const fn region(slot: MenuSlot) -> Region {
    match slot {
        MenuSlot::Panel => a(260.0, 96.0, 280.0, 466.0),
        MenuSlot::Title => a(280.0, 123.0, 240.0, 34.0),
        MenuSlot::Resume => a(280.0, 175.0, 240.0, 36.0),
        MenuSlot::Save => a(280.0, 223.0, 240.0, 36.0),
        MenuSlot::Load => a(280.0, 271.0, 240.0, 36.0),
        MenuSlot::Options => a(280.0, 319.0, 240.0, 36.0),
        MenuSlot::Diagnostics => a(280.0, 367.0, 240.0, 36.0),
        MenuSlot::Exit => a(280.0, 415.0, 240.0, 36.0),
        MenuSlot::Quit => a(280.0, 463.0, 240.0, 36.0),
        MenuSlot::Objectives => a(280.0, 511.0, 240.0, 36.0),
        MenuSlot::OptionsPanel => a(80.0, 20.0, 640.0, 560.0),
        MenuSlot::OptionsTitle => a(100.0, 30.0, 600.0, 34.0),
        MenuSlot::OptionsBody => a(100.0, 84.0, 600.0, 430.0),
        MenuSlot::OptionsBack => a(300.0, 532.0, 200.0, 36.0),
        MenuSlot::DiagnosticsPanel => a(80.0, 20.0, 640.0, 560.0),
        MenuSlot::DiagnosticsTitle => a(100.0, 30.0, 600.0, 34.0),
        MenuSlot::DiagnosticsSummary => a(100.0, 84.0, 600.0, 30.0),
        MenuSlot::DiagnosticsWarning1 => a(100.0, 124.0, 600.0, 52.0),
        MenuSlot::DiagnosticsWarning2 => a(100.0, 180.0, 600.0, 52.0),
        MenuSlot::DiagnosticsWarning3 => a(100.0, 236.0, 600.0, 52.0),
        MenuSlot::DiagnosticsWarning4 => a(100.0, 292.0, 600.0, 52.0),
        MenuSlot::DiagnosticsReport => a(100.0, 360.0, 600.0, 150.0),
        MenuSlot::DiagnosticsBack => a(300.0, 532.0, 200.0, 36.0),
        MenuSlot::ConfirmPanel => a(220.0, 210.0, 360.0, 190.0),
        MenuSlot::ConfirmTitle => a(240.0, 222.0, 320.0, 34.0),
        MenuSlot::ConfirmLine1 => a(240.0, 262.0, 320.0, 26.0),
        MenuSlot::ConfirmLine2 => a(240.0, 290.0, 320.0, 26.0),
        MenuSlot::Yes => a(240.0, 336.0, 150.0, 36.0),
        MenuSlot::No => a(410.0, 336.0, 150.0, 36.0),
    }
}

/// Fleet Operations 4:3 art-aligned regions on the 800x600 design screen (2/3 of Roots' 1200x900
/// `TOptionsMenuForm` and `TYesNoForm` coordinates; evidence: read from executable, static + bench).
pub const fn fo_region(slot: MenuSlot) -> Region {
    match slot {
        MenuSlot::Panel => a(0.0, 0.0, 800.0, 600.0),
        MenuSlot::Title => a(30.0, 22.0, 280.0, 28.0),
        MenuSlot::Options => a(320.0, 182.0, 161.0, 22.0),
        MenuSlot::Load => a(320.0, 209.0, 161.0, 22.0),
        MenuSlot::Save => a(320.0, 236.0, 161.0, 22.0),
        MenuSlot::Diagnostics => a(320.0, 263.0, 161.0, 22.0),
        MenuSlot::Objectives => a(320.0, 290.0, 161.0, 22.0),
        MenuSlot::Exit => a(320.0, 317.0, 161.0, 22.0),
        MenuSlot::Quit => a(320.0, 344.0, 161.0, 22.0),
        MenuSlot::Resume => a(14.0, 566.0, 112.0, 20.0),
        // 657x261 centred on 1200x900 -> 438x174 centred on 800x600.
        // Body text starts at x=282 so it clears the baked warning-triangle icon on the left
        // and wraps cleanly inside the modal without clipping.
        MenuSlot::ConfirmPanel => a(181.0, 213.0, 438.0, 174.0),
        MenuSlot::ConfirmTitle => a(195.0, 222.0, 410.0, 24.0),
        MenuSlot::ConfirmLine1 => a(282.0, 260.0, 315.0, 36.0),
        MenuSlot::ConfirmLine2 => a(282.0, 298.0, 315.0, 48.0),
        MenuSlot::Yes => a(192.0, 353.0, 94.0, 20.0),
        MenuSlot::No => a(511.0, 353.0, 94.0, 20.0),
        _ => region(slot),
    }
}

/// Largest 4:3 box that fits inside `b`.
fn fit_4x3(b: Vec2) -> Vec2 {
    Vec2::new(b.x.min(b.y * (4.0 / 3.0)), b.y.min(b.x * (3.0 / 4.0)))
}

fn fo_button_theme(theme: &Theme, h_px: f32) -> Theme {
    let mut t = theme.clone();
    t.button_h = h_px;
    t.text_size = (h_px * 0.58).clamp(11.0, theme.text_size);
    t.pad = (h_px * 0.22).min(theme.pad);
    t
}

/// The slots each page shows.
#[cfg(test)]
pub fn slots_of(page: MenuPage) -> &'static [MenuSlot] {
    match page {
        MenuPage::Main => &[MenuSlot::Panel, MenuSlot::Title, MenuSlot::Resume, MenuSlot::Save, MenuSlot::Load, MenuSlot::Options, MenuSlot::Diagnostics, MenuSlot::Exit, MenuSlot::Quit],
        MenuPage::Options => &[MenuSlot::OptionsPanel, MenuSlot::OptionsTitle, MenuSlot::OptionsBody, MenuSlot::OptionsBack],
        MenuPage::Diagnostics => &[MenuSlot::DiagnosticsPanel, MenuSlot::DiagnosticsTitle, MenuSlot::DiagnosticsSummary, MenuSlot::DiagnosticsWarning1, MenuSlot::DiagnosticsWarning2, MenuSlot::DiagnosticsWarning3, MenuSlot::DiagnosticsWarning4, MenuSlot::DiagnosticsReport, MenuSlot::DiagnosticsBack],
        MenuPage::ConfirmExit | MenuPage::ConfirmQuit => &[MenuSlot::ConfirmPanel, MenuSlot::ConfirmTitle, MenuSlot::ConfirmLine1, MenuSlot::ConfirmLine2, MenuSlot::Yes, MenuSlot::No],
    }
}

/// The root of the menu's nodes.
#[derive(Component)]
pub struct MenuRoot;

/// A node placed in its slot, for tests and layout checks.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuPlaced(pub MenuSlot);

type Box_<'a> = RelatedSpawnerCommands<'a, ChildOf>;

/// The mounted `label.map`'s text for `key`, else the translated `fallback`.
fn caption(strings: Option<&Strings>, key: &str, fallback: &str) -> String {
    strings.and_then(|s| s.native_label(key)).filter(|t| !t.trim().is_empty()).map_or_else(|| tr(fallback), str::to_owned)
}

/// The section of the mounted `label.map` with the captions of the original games' own in-game menu (a lookup name
/// the install's data defines; read from data).
const MENU_SECTION: &str = "escape_menu";

/// The caption the original's in-game menu has for `key`, else the translated `fallback`: an entry that does what an
/// original entry does carries the install's words for it, in the install's language.
fn menu_caption(strings: Option<&Strings>, key: &str, fallback: &str) -> String {
    strings.and_then(|s| s.section_label(MENU_SECTION, key)).filter(|t| !t.trim().is_empty()).map_or_else(|| tr(fallback), str::to_owned)
}

/// The entry that leaves the match. In a mission it is the original's entry that gives the mission up; the originals'
/// menu has no entry by that meaning for a match that is no mission, so there the words are STA64's own.
fn exit_caption(strings: Option<&Strings>, mission: bool) -> String {
    if mission { menu_caption(strings, "abort", "Exit to main menu") } else { tr("Exit to main menu") }
}

/// The entry that ends the program: the original's entry for leaving the game.
fn quit_caption(strings: Option<&Strings>) -> String {
    menu_caption(strings, "exit_to_windows", "Quit to desktop")
}

/// The entry that opens the log of the match so far: the original's entry for it.
fn log_caption(strings: Option<&Strings>) -> String {
    menu_caption(strings, "stats", "View Admiral’s Log")
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum OverlayStyle {
    Kit,
    Armada1,
    Armada2,
    FleetOps,
}

impl OverlayStyle {
    fn is_stock(self) -> bool {
        self != Self::Kit
    }

    /// Whether a Save that is not allowed is a dead entry. The Armada II family builds it disabled, in one colour for
    /// its normal, hover and pressed looks (read from the executable, static). Armada I's text file has no caption for
    /// it (read from data) and how its menu refuses is not established: there, and in STA64's own look, the entry
    /// opens the Save screen, which gives the reason.
    fn dead_save(self) -> bool {
        match self {
            Self::Armada2 | Self::FleetOps => true,
            Self::Armada1 | Self::Kit => false,
        }
    }
}

/// Stock Armada I 4:3 art-aligned regions on the 800x600 design screen (`loadbg.bmp` 640x480
/// and `dbsmall2bg.bmp` 359x132 = 448.75x165 at 1.25x; executable, static + arranged).
const fn a1_region(slot: MenuSlot) -> Region {
    match slot {
        MenuSlot::Panel | MenuSlot::OptionsPanel | MenuSlot::DiagnosticsPanel => a(0.0, 0.0, 800.0, 600.0),
        MenuSlot::Title | MenuSlot::OptionsTitle | MenuSlot::DiagnosticsTitle => a(20.0, 7.5, 760.0, 25.0),
        MenuSlot::Options => a(280.0, 118.0, 240.0, 36.0),
        MenuSlot::Load => a(280.0, 166.0, 240.0, 36.0),
        MenuSlot::Save => a(280.0, 214.0, 240.0, 36.0),
        MenuSlot::Diagnostics => a(280.0, 262.0, 240.0, 36.0),
        MenuSlot::Objectives => a(280.0, 310.0, 240.0, 36.0),
        MenuSlot::Exit => a(280.0, 358.0, 240.0, 36.0),
        MenuSlot::Quit => a(280.0, 406.0, 240.0, 36.0),
        MenuSlot::Resume | MenuSlot::OptionsBack | MenuSlot::DiagnosticsBack => a(16.0, 555.0, 175.0, 37.5),
        MenuSlot::OptionsBody => a(60.0, 74.0, 660.0, 430.0),
        MenuSlot::DiagnosticsSummary => a(60.0, 80.0, 660.0, 30.0),
        MenuSlot::DiagnosticsWarning1 => a(60.0, 120.0, 660.0, 52.0),
        MenuSlot::DiagnosticsWarning2 => a(60.0, 176.0, 660.0, 52.0),
        MenuSlot::DiagnosticsWarning3 => a(60.0, 232.0, 660.0, 52.0),
        MenuSlot::DiagnosticsWarning4 => a(60.0, 288.0, 660.0, 52.0),
        MenuSlot::DiagnosticsReport => a(60.0, 354.0, 660.0, 140.0),
        // dbsmall2bg.bmp (359x132 -> 448.75x165 centred on 800x600); Yes/No flank the bottom divider.
        MenuSlot::ConfirmPanel => a(175.6, 217.5, 448.75, 165.0),
        MenuSlot::ConfirmTitle => a(196.0, 224.0, 408.0, 22.0),
        MenuSlot::ConfirmLine1 => a(202.0, 256.0, 396.0, 32.0),
        MenuSlot::ConfirmLine2 => a(202.0, 290.0, 396.0, 42.0),
        MenuSlot::Yes => a(202.0, 342.0, 140.0, 34.0),
        MenuSlot::No => a(458.0, 342.0, 140.0, 34.0),
    }
}

/// Stock Armada II 4:3 art-aligned regions on the 800x600 design screen (`OptionsBG.bmp` 800x600
/// and `Dlg2ButtBG.bmp` 380x190; evidence: read from data + arranged).
const fn a2_region(slot: MenuSlot) -> Region {
    match slot {
        MenuSlot::Panel => a(0.0, 0.0, 800.0, 600.0),
        MenuSlot::Title => a(143.0, 46.0, 514.0, 25.0),
        MenuSlot::Options => a(240.0, 140.0, 320.0, 26.0),
        MenuSlot::Load => a(240.0, 178.0, 320.0, 26.0),
        MenuSlot::Save => a(240.0, 216.0, 320.0, 26.0),
        MenuSlot::Diagnostics => a(240.0, 254.0, 320.0, 26.0),
        MenuSlot::Objectives => a(240.0, 292.0, 320.0, 26.0),
        MenuSlot::Exit => a(240.0, 330.0, 320.0, 26.0),
        MenuSlot::Quit => a(240.0, 368.0, 320.0, 26.0),
        MenuSlot::Resume => a(5.0, 568.0, 150.0, 22.0),
        // Dlg2ButtBG.bmp (380x190) centred on 800x600; no baked heading or left icon.
        MenuSlot::ConfirmPanel => a(210.0, 205.0, 380.0, 190.0),
        MenuSlot::ConfirmTitle => a(226.0, 211.0, 348.0, 24.0),
        MenuSlot::ConfirmLine1 => a(230.0, 252.0, 340.0, 36.0),
        MenuSlot::ConfirmLine2 => a(230.0, 290.0, 340.0, 52.0),
        MenuSlot::Yes => a(232.0, 364.0, 108.0, 22.0),
        MenuSlot::No => a(460.0, 364.0, 108.0, 22.0),
        _ => region(slot),
    }
}

/// The region of `slot` on the design screen in the look `style`.
fn region_in(slot: MenuSlot, style: OverlayStyle) -> Region {
    match style {
        OverlayStyle::FleetOps => fo_region(slot),
        OverlayStyle::Armada2 => a2_region(slot),
        OverlayStyle::Armada1 => a1_region(slot),
        OverlayStyle::Kit => region(slot),
    }
}

fn rect(slot: MenuSlot, b: Vec2, style: OverlayStyle) -> Rect {
    region_in(slot, style).px(b)
}

/// `content` in `slot`, centred vertically in it.
fn put(p: &mut Box_, slot: MenuSlot, b: Vec2, style: OverlayStyle, content: impl Bundle) {
    let r = rect(slot, b, style);
    let justify_content = if matches!(style, OverlayStyle::Armada1 | OverlayStyle::Armada2)
        && matches!(slot, MenuSlot::Title | MenuSlot::OptionsTitle | MenuSlot::DiagnosticsTitle | MenuSlot::ConfirmTitle)
    {
        JustifyContent::Center
    } else {
        JustifyContent::default()
    };
    p.spawn((
        MenuPlaced(slot),
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(r.min.x),
            top: Val::Px(r.min.y),
            width: Val::Px(r.width()),
            height: Val::Px(r.height()),
            align_items: AlignItems::Center,
            justify_content,
            ..default()
        },
        children![content],
    ));
}

fn button(p: &mut Box_, theme: &Theme, slot: MenuSlot, b: Vec2, style: OverlayStyle, text: &str, act: MenuAct) {
    let r = rect(slot, b, style);
    match style {
        OverlayStyle::FleetOps => {
            let bt = fo_button_theme(theme, r.height());
            let kind = match slot {
                MenuSlot::Resume | MenuSlot::OptionsBack | MenuSlot::DiagnosticsBack | MenuSlot::Yes | MenuSlot::No => ShellButton::OptionsBack,
                _ => ShellButton::Main,
            };
            put(p, slot, b, style, (kit_button(&bt, text, r.width()), OverlayShellButton(kind), act));
        }
        OverlayStyle::Armada2 => {
            let bt = fo_button_theme(theme, r.height());
            let kind = match slot {
                MenuSlot::Resume | MenuSlot::OptionsBack | MenuSlot::DiagnosticsBack => ShellButton::OptionsBack,
                MenuSlot::Yes => ShellButton::SmallLeft,
                MenuSlot::No => ShellButton::SmallRight,
                _ => ShellButton::Wide,
            };
            put(p, slot, b, style, (kit_button(&bt, text, r.width()), OverlayShellButton(kind), act));
        }
        OverlayStyle::Armada1 => {
            let mut bt = fo_button_theme(theme, r.height());
            bt.caps_buttons = false;
            let kind = match slot {
                MenuSlot::Resume | MenuSlot::OptionsBack | MenuSlot::DiagnosticsBack | MenuSlot::Yes => ShellButton::SmallLeft,
                MenuSlot::No => ShellButton::SmallRight,
                _ => ShellButton::Main,
            };
            put(p, slot, b, style, (kit_button(&bt, text, r.width()), OverlayShellButton(kind), act));
        }
        OverlayStyle::Kit => put(p, slot, b, style, (kit_button(theme, text, r.width()), act)),
    }
}

/// An entry of the main page that can neither be highlighted nor pressed.
fn dead_entry(p: &mut Box_, theme: &Theme, slot: MenuSlot, b: Vec2, style: OverlayStyle, text: &str) {
    let r = rect(slot, b, style);
    if style.is_stock() {
        let bt = fo_button_theme(theme, r.height());
        let skin = if style == OverlayStyle::Armada2 { ShellButton::Wide } else { ShellButton::Main };
        put(p, slot, b, style, (crate::ui::theme::disabled_button(&bt, text, r.width()), OverlayShellButton(skin)));
    } else {
        put(p, slot, b, style, crate::ui::theme::disabled_button(theme, text, r.width()));
    }
}

fn title(p: &mut Box_, theme: &Theme, slot: MenuSlot, b: Vec2, style: OverlayStyle, text: &str) {
    let colour = if style == OverlayStyle::Armada1 { Color::BLACK } else { theme.title };
    let size = if style == OverlayStyle::Armada1 {
        (rect(slot, b, style).height() * 0.72).clamp(11.0, theme.title_size)
    } else {
        theme.title_size
    };
    put(p, slot, b, style, kit_text(theme, theme.caps(text, theme.caps_titles), size, colour));
}

fn line(p: &mut Box_, theme: &Theme, slot: MenuSlot, b: Vec2, style: OverlayStyle, text: &str) {
    put(p, slot, b, style, kit_text(theme, text, theme.text_size, theme.text));
}

fn wrapped_line(p: &mut Box_, theme: &Theme, slot: MenuSlot, b: Vec2, style: OverlayStyle, text: &str) {
    use crate::render::sprite_font::{SpriteTextStyle, sprite_text_styled};
    use crate::ui::theme::font_role;

    let size = theme.small_size;
    put(p, slot, b, style, sprite_text_styled(text, size, theme.text, SpriteTextStyle {
        role: Some(font_role(theme, size)),
        wrap: Some(rect(slot, b, style).width()),
        scalable: theme.scalable_text,
        ..default()
    }));
}

/// The panel behind a page, drawn under its parts.
fn panel(p: &mut Box_, theme: &Theme, slot: MenuSlot, b: Vec2, style: OverlayStyle, backdrop: Option<Handle<Image>>) {
    let r = rect(slot, b, style);
    if let Some(image) = backdrop {
        p.spawn((
            MenuPlaced(slot),
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(r.min.x),
                top: Val::Px(r.min.y),
                width: Val::Px(r.width()),
                height: Val::Px(r.height()),
                ..default()
            },
            ImageNode { image, image_mode: bevy::ui::widget::NodeImageMode::Stretch, ..default() },
        ));
        return;
    }
    p.spawn((
        MenuPlaced(slot),
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(r.min.x),
            top: Val::Px(r.min.y),
            width: Val::Px(r.width()),
            height: Val::Px(r.height()),
            border: UiRect::all(Val::Px(2.0)),
            ..default()
        },
        BackgroundColor(if style == OverlayStyle::FleetOps { Color::srgb(0.01, 0.02, 0.04) } else { theme.panel }),
        BorderColor::all(theme.accent2),
    ));
}

/// What the menu is made from, gathered so the drawing is a function of values.
struct Parts<'a> {
    theme: &'a Theme,
    settings: &'a Settings,
    controls: &'a options::controls::ControlsDraft,
    graphics: Option<&'a options::GraphicsInfo>,
    strings: Option<&'a Strings>,
    tab: usize,
    mission: bool,
    armada1: bool,
    diagnostics: Option<&'a Diagnostics>,
    /// Save is not allowed now (V7): its entry carries the "not allowed" caption ([`OverlayStyle::dead_save`]).
    save_blocked: bool,
    /// A networked match: Load is off (it would leave the session).
    networked: bool,
    admirals_log: bool,
    style: OverlayStyle,
    options_bg: Option<Handle<Image>>,
    warning_bg: Option<Handle<Image>>,
    camera: Option<Entity>,
}

impl Parts<'_> {
    /// Where the menu's mounted picture is drawn, for [`page_surround`]. It counts for every page of the menu, not
    /// only for the pages that draw it: in the originals the menu's sub pages are screens with a picture of that
    /// size each (read from data), so with the menu up the match is not seen on any of them. Without the picture
    /// the menu is a panel over the match.
    fn menu_picture(&self) -> Option<Region> {
        self.options_bg.as_ref().map(|_| region_in(MenuSlot::Panel, self.style))
    }
}

fn spawn_menu(commands: &mut Commands, page: MenuPage, parts: &Parts, b: Vec2) {
    let t = parts.theme;
    let style = parts.style;
    let b = if style.is_stock() { fit_4x3(b) } else { b };
    let mut root = commands.spawn((
        MenuRoot,
        DespawnOnExit(AppState::InGame),
        // Above the mission's message panel (920), titles (900) and fades (950); below notices (1000).
        GlobalZIndex(MENU_Z),
        // The whole window: it takes the pointer, so nothing under it is hit, and hides or dims the match.
        Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), height: Val::Percent(100.0), align_items: AlignItems::Center, justify_content: JustifyContent::Center, ..default() },
        BackgroundColor(page_surround(parts.menu_picture(), style.is_stock())),
    ));
    if let Some(cam) = parts.camera {
        root.insert(UiTargetCamera(cam));
    }
    let row_skin = if style == OverlayStyle::Armada2 { ShellButton::Wide } else { ShellButton::Main };
    root.with_children(|p| {
            p.spawn(Node { width: Val::Px(b.x), height: Val::Px(b.y), ..default() }).with_children(|p| match page {
                MenuPage::Main => {
                    panel(p, t, MenuSlot::Panel, b, style, parts.options_bg.clone());
                    if !(style == OverlayStyle::FleetOps && parts.options_bg.is_some()) {
                        let heading = if style.is_stock() { caption(parts.strings, "options", "Options") } else { tr("Game menu") };
                        title(p, t, MenuSlot::Title, b, style, &heading);
                    }
                    button(p, t, MenuSlot::Resume, b, style, &caption(parts.strings, "return", "Return to game"), MenuAct::Resume);
                    // UI-56: Save and Load follow Resume; where V7 forbids a save the entry carries the
                    // caption of the key `no_save_game`.
                    if parts.save_blocked {
                        let save = caption(parts.strings, "no_save_game", "Save not allowed");
                        if style.dead_save() {
                            dead_entry(p, t, MenuSlot::Save, b, style, &save);
                        } else {
                            button(p, t, MenuSlot::Save, b, style, &save, MenuAct::Save);
                        }
                    } else {
                        button(p, t, MenuSlot::Save, b, style, &caption(parts.strings, "save_game", "Save game"), MenuAct::Save);
                    }
                    let load = caption(parts.strings, "load_game", "Load game");
                    if parts.networked {
                        dead_entry(p, t, MenuSlot::Load, b, style, &load);
                    } else {
                        button(p, t, MenuSlot::Load, b, style, &load, MenuAct::Load);
                    }
                    button(p, t, MenuSlot::Options, b, style, &caption(parts.strings, "options", "Options"), MenuAct::Options);
                    button(p, t, MenuSlot::Diagnostics, b, style, &tr("Diagnostics"), MenuAct::Diagnostics);
                    button(p, t, MenuSlot::Exit, b, style, &exit_caption(parts.strings, parts.mission), MenuAct::AskExit);
                    button(p, t, MenuSlot::Quit, b, style, &quit_caption(parts.strings), MenuAct::AskQuit);
                    if parts.mission && parts.armada1 {
                        button(p, t, MenuSlot::Objectives, b, style, &tr("Objectives"), MenuAct::Objectives);
                    } else if parts.admirals_log {
                        let r = rect(MenuSlot::Objectives, b, style);
                        let bt = if style.is_stock() { fo_button_theme(t, r.height()) } else { t.clone() };
                        if style.is_stock() {
                            put(p, MenuSlot::Objectives, b, style, (
                                kit_button(&bt, &log_caption(parts.strings), r.width()),
                                OverlayShellButton(row_skin),
                                crate::ui::admirals_log::OpenLog::Current,
                            ));
                        } else {
                            put(p, MenuSlot::Objectives, b, style, (
                                kit_button(t, &log_caption(parts.strings), r.width()),
                                crate::ui::admirals_log::OpenLog::Current,
                            ));
                        }
                    }
                }
                MenuPage::Options => {
                    panel(p, t, MenuSlot::OptionsPanel, b, style, parts.options_bg.clone().filter(|_| style == OverlayStyle::Armada1));
                    title(p, t, MenuSlot::OptionsTitle, b, style, &caption(parts.strings, "options", "Options"));
                    options::options_body(p, t, parts.settings, parts.controls, parts.tab, parts.graphics, rect(MenuSlot::OptionsBody, b, style), MenuPlaced(MenuSlot::OptionsBody));
                    button(p, t, MenuSlot::OptionsBack, b, style, &tr("Back"), MenuAct::Back);
                }
                MenuPage::Diagnostics => {
                    panel(p, t, MenuSlot::DiagnosticsPanel, b, style, parts.options_bg.clone().filter(|_| style == OverlayStyle::Armada1));
                    title(p, t, MenuSlot::DiagnosticsTitle, b, style, &tr("Diagnostics"));
                    let warnings = parts.diagnostics.map(Diagnostics::lines).unwrap_or_default();
                    let total = parts.diagnostics.map_or(0, Diagnostics::total);
                    let summary = if parts.diagnostics.is_none() {
                        tr("Diagnostics are unavailable in this session.")
                    } else if warnings.is_empty() {
                        tr("No warnings collected yet.")
                    } else {
                        format!("{} ({} of {total})", tr("Warning preview"), warnings.len())
                    };
                    line(p, t, MenuSlot::DiagnosticsSummary, b, style, &summary);
                    for (slot, warning) in [MenuSlot::DiagnosticsWarning1, MenuSlot::DiagnosticsWarning2, MenuSlot::DiagnosticsWarning3, MenuSlot::DiagnosticsWarning4]
                        .into_iter().zip(warnings.iter().rev().take(4))
                    {
                        // Keep the preview within the four rows; the full text is in the disk report.
                        let compact = warning.split_whitespace().collect::<Vec<_>>().join(" ");
                        let preview: String = compact.chars().take(110).collect();
                        let clipped = if compact.chars().count() > 110 { format!("{preview}…") } else { preview };
                        wrapped_line(p, t, slot, b, style, &clipped);
                    }
                    let report = parts.diagnostics.and_then(Diagnostics::report_path)
                        .map_or_else(|| tr("Disk report path: unavailable"), |path| format!("{}: {}", tr("Disk report path"), path.display()));
                    wrapped_line(p, t, MenuSlot::DiagnosticsReport, b, style, &report);
                    button(p, t, MenuSlot::DiagnosticsBack, b, style, &tr("Back"), MenuAct::Back);
                }
                MenuPage::ConfirmExit | MenuPage::ConfirmQuit => {
                    let quit = page == MenuPage::ConfirmQuit;
                    let (head, one, two) = match (quit, parts.mission) {
                        (true, _) => ("Quit to desktop", "Quit the game?", "The match in progress is lost."),
                        (false, true) => ("Abort mission", "Abort the mission?", "It counts as lost; progress stays."),
                        (false, false) => ("Exit to main menu", "Leave this match?", "The match in progress is lost."),
                    };
                    if style.is_stock() {
                        // Draw OptionsBG behind the modal when mounted, matching the original's layered confirm.
                        if let Some(bg) = parts.options_bg.clone() {
                            panel(p, t, MenuSlot::Panel, b, style, Some(bg));
                        }
                        panel(p, t, MenuSlot::ConfirmPanel, b, style, parts.warning_bg.clone());
                        if !(style == OverlayStyle::FleetOps && parts.warning_bg.is_some()) {
                            let label = if style == OverlayStyle::FleetOps { tr("Warning") } else { tr(head) };
                            title(p, t, MenuSlot::ConfirmTitle, b, style, &label);
                        }
                        wrapped_line(p, t, MenuSlot::ConfirmLine1, b, style, &tr(one));
                        wrapped_line(p, t, MenuSlot::ConfirmLine2, b, style, &tr(two));
                    } else {
                        panel(p, t, MenuSlot::ConfirmPanel, b, style, None);
                        title(p, t, MenuSlot::ConfirmTitle, b, style, &tr(head));
                        line(p, t, MenuSlot::ConfirmLine1, b, style, &tr(one));
                        line(p, t, MenuSlot::ConfirmLine2, b, style, &tr(two));
                    }
                    button(p, t, MenuSlot::Yes, b, style, &tr("Yes"), MenuAct::Confirm);
                    button(p, t, MenuSlot::No, b, style, &tr("No"), MenuAct::Back);
                }
            });
        });
}

/// Draw the menu again when it, the theme or the box changed; take it down when closed.
#[allow(clippy::too_many_arguments)]
#[allow(clippy::type_complexity)]
fn rebuild(
    mut commands: Commands,
    roots: Query<Entity, With<MenuRoot>>,
    menu: Res<InGameMenu>,
    theme: Res<Theme>,
    stock_box: Res<StockBox>,
    settings: Res<Settings>,
    graphics: Option<Res<options::GraphicsInfo>>,
    tab: Res<OptionsTab>,
    controls: Res<options::controls::ControlsDraft>,
    controls_render: Res<options::controls::ControlsRender>,
    strings: Option<Res<Strings>>,
    mission: Option<Res<crate::shared::run::MissionRunning>>,
    profile: Option<Res<crate::shared::ui_profile::UiProfile>>,
    diagnostics: Option<Res<Diagnostics>>,
    (availability, net, admirals_log): (Option<Res<crate::shared::saves::SaveAvailability>>, Option<Res<NetworkedMatch>>, Option<Res<crate::ui::admirals_log::AdmiralsLog>>),
    (mounted, mut art, mut images, camera): (Option<Res<Mounted>>, Option<ResMut<ShellArt>>, Option<ResMut<Assets<Image>>>, Option<Res<ScreensCamera>>),
) {
    let report_changed = menu.open && menu.page == MenuPage::Diagnostics && diagnostics.as_ref().is_some_and(|d| d.is_changed());
    if !(menu.is_changed() || availability.as_ref().is_some_and(|a| a.is_changed()) || graphics.as_ref().is_some_and(|g| g.is_changed()) || theme.is_changed() || stock_box.is_changed() || strings.as_ref().is_some_and(|s| s.is_changed()) || controls_render.is_changed() || profile.as_ref().is_some_and(|p| p.is_changed()) || camera.as_ref().is_some_and(|c| c.is_changed()) || report_changed) {
        return;
    }
    for e in &roots {
        commands.entity(e).despawn();
    }
    if !menu.open {
        return;
    }
    let armada1 = profile.as_deref() == Some(&crate::shared::ui_profile::UiProfile::Armada1);
    let style = match profile.as_deref() {
        Some(crate::shared::ui_profile::UiProfile::FleetOps) => OverlayStyle::FleetOps,
        Some(crate::shared::ui_profile::UiProfile::Armada2) => OverlayStyle::Armada2,
        Some(crate::shared::ui_profile::UiProfile::Armada1) => OverlayStyle::Armada1,
        _ => OverlayStyle::Kit,
    };
    let (options_bg, warning_bg) = if style.is_stock()
        && let (Some(mounted), Some(art), Some(images)) = (mounted.as_deref(), art.as_deref_mut(), images.as_deref_mut())
    {
        let (opt_stem, warn_stem) = if style == OverlayStyle::Armada1 {
            (A1_LOAD_PICTURE, A1_CONFIRM_PICTURE)
        } else {
            (OPTIONS_PICTURE, FO_WARNING_PICTURE)
        };
        (
            art.overlay_backdrop(opt_stem, &mounted.0, images),
            art.overlay_backdrop(warn_stem, &mounted.0, images),
        )
    } else {
        (None, None)
    };
    let parts = Parts { theme: &theme, settings: &settings, controls: &controls, graphics: graphics.as_deref(), strings: strings.as_deref(), tab: tab.0, mission: mission.is_some(), armada1, diagnostics: diagnostics.as_deref(), save_blocked: availability.as_deref().is_some_and(|a| a.0.is_some()), networked: net.is_some(), admirals_log: admirals_log.as_deref().is_some_and(crate::ui::admirals_log::AdmiralsLog::has_current), style, options_bg, warning_bg, camera: camera.map(|c| c.0) };
    spawn_menu(&mut commands, menu.page, &parts, stock_box.0);
}

/// Whether the game menu's key, Esc unless rebound, went down this frame.
pub fn menu_key_pressed(keys: &ButtonInput<KeyCode>, bindings: Option<&KeyBindings>) -> bool {
    // Escape stays the way out where the input map names another key; only the player's own choice replaces it.
    if bindings.is_none_or(|b| !b.rebound(Action::GameMenu)) && crate::shared::keys::plain_modifiers(keys) && keys.just_pressed(KeyCode::Escape) {
        return true;
    }
    match bindings {
        Some(b) => b.game_just_pressed(Action::GameMenu, sta_content::Profile::Native, keys),
        None => false,
    }
}

/// Esc (the bound key) and [`OpenInGameMenu`]: open, close, or go back one page.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn keys_and_requests(
    keys: Option<Res<ButtonInput<KeyCode>>>,
    bindings: Option<Res<KeyBindings>>,
    mut requests: MessageReader<OpenInGameMenu>,
    mut menu: ResMut<InGameMenu>,
    outcome: crate::shared::outcome::MatchOutcome,
    (drag, hud, path): (Option<ResMut<crate::input::select::Drag>>, Option<ResMut<crate::ui::hud::HudState>>, Option<ResMut<crate::shared::selection::WaypointPath>>),
    screen: Option<Res<crate::ui::save_menu::SaveScreen>>,
    cine: Option<Res<crate::shared::run::CineractiveState>>,
    admirals_log: Option<Res<crate::ui::admirals_log::AdmiralsLog>>,
    (mut lists, focus, hidden): (Query<&mut Dropdown>, Option<ResMut<KitFocus>>, Option<ResMut<crate::input::view_keys::HudHidden>>),
) {
    let asked = requests.read().count() > 0;
    // Esc belongs to the Save or Load screen while it is over the menu (UI-56).
    if screen.is_some_and(|s| s.open)
        || admirals_log.as_deref().is_some_and(crate::ui::admirals_log::AdmiralsLog::is_open)
    {
        return;
    }
    let pressed = !crate::shared::run::cutscene_running(cine) && keys.as_deref().is_some_and(|k| menu_key_pressed(k, bindings.as_deref()));
    if menu.open {
        if pressed {
            // An open dropdown list is the first step back, also for a rebound menu key, which the kit does not
            // know. The kit gets the same key later in the frame: with the field still focused, Space or Enter
            // as the menu key would open the list again, so the focus goes with the list.
            let mut closed = false;
            for mut list in &mut lists {
                if list.open {
                    list.open = false;
                    closed = true;
                }
            }
            if closed {
                if let Some(mut focus) = focus {
                    focus.0 = None;
                }
                return;
            }
            // Then a question or subpage to the menu, the menu to the match.
            if menu.page == MenuPage::Main {
                menu.open = false;
            } else {
                menu.page = MenuPage::Main;
            }
        }
        return;
    }
    // A hidden HUD comes back first.
    if pressed && let Some(mut hidden) = hidden && hidden.set_if_neq(crate::input::view_keys::HudHidden::default()) {
        return;
    }
    // A decided match ends on this key or Enter (`flow::leave_keys`), not in a menu.
    if asked || (pressed && outcome.verdict().is_none()) {
        // An armed command or placement does not take the key and is still armed when the menu closes. Armada II
        // family: that one press opens the menu is read from data and from the executable, static; that the command
        // is still armed afterwards is inferred from the same reading, not measured. Armada I does not bind Esc in
        // a match: STA64's convenience there. The HUD takes no map click while the menu is open.
        menu.open = true;
        menu.page = MenuPage::Main;
        // A drag in progress must not end as a box select at a menu button.
        if let Some(mut d) = drag {
            *d = default();
        }
        // Points laid with the waypoint key held go out when it is let go. Let go under the menu, nobody sees it,
        // and they would go out on return; so they are dropped (STA64's rule). An armed Patrol stays armed.
        if let Some(mut hud) = hud {
            hud.waypoints.clear();
        }
        if let Some(mut path) = path {
            path.points.clear();
        }
    }
}

/// The menu's buttons.
fn buttons(
    mut clicks: MessageReader<ButtonClicked>,
    acts: Query<&MenuAct>,
    mut menu: ResMut<InGameMenu>,
    mut leave: MessageWriter<LeaveMatch>,
    mut exit: MessageWriter<AppExit>,
    mut open: MessageWriter<crate::ui::save_menu::OpenSaveScreen>,
    mut objectives: Option<ResMut<crate::ui::presentation::ObjectivesView>>,
) {
    for ButtonClicked(e) in clicks.read() {
        let Ok(act) = acts.get(*e) else { continue };
        if !menu.open {
            continue;
        }
        match act {
            MenuAct::Resume => menu.open = false,
            MenuAct::Save => {
                open.write(crate::ui::save_menu::OpenSaveScreen(crate::ui::save_menu::SaveMode::Save));
            }
            MenuAct::Load => {
                open.write(crate::ui::save_menu::OpenSaveScreen(crate::ui::save_menu::SaveMode::Load));
            }
            MenuAct::Options => menu.page = MenuPage::Options,
            MenuAct::Diagnostics => menu.page = MenuPage::Diagnostics,
            // Interim STA64 UX (not yet measured in Armada I): close the pause menu so ObjectivesView
            // (OBJECTIVES_Z = 920 < MENU_Z = 960) is visible and interactive; closing it returns to gameplay.
            MenuAct::Objectives => {
                menu.open = false;
                if let Some(ref mut v) = objectives {
                    v.visible = true;
                }
            }
            MenuAct::Back => menu.page = MenuPage::Main,
            MenuAct::AskExit => menu.page = MenuPage::ConfirmExit,
            MenuAct::AskQuit => menu.page = MenuPage::ConfirmQuit,
            MenuAct::Confirm => match menu.page {
                MenuPage::ConfirmQuit => {
                    exit.write(AppExit::Success);
                }
                MenuPage::ConfirmExit => leave_current_match(&mut leave),
                _ => {}
            },
        }
    }
}

/// The pause key toggles [`PlayerPause`] while neither the menu nor the mission's window is open, in a match that is not
/// networked (a lockstep match never waits for one player).
#[allow(clippy::too_many_arguments)]
fn pause_key(
    keys: Option<Res<ButtonInput<KeyCode>>>,
    bindings: Option<Res<KeyBindings>>,
    menu: Res<InGameMenu>,
    net: Option<Res<NetworkedMatch>>,
    game: Option<Res<crate::shared::run::NetGameRunning>>,
    window: Res<MissionWindow>,
    mut paused: ResMut<PlayerPause>,
) {
    if menu.open || window.0 || net.is_some() || game.is_some() {
        return;
    }
    let pressed = keys.as_deref().is_some_and(|k| match bindings.as_deref() {
        Some(b) => b.game_just_pressed(Action::PauseGame, sta_content::Profile::Native, k),
        None => crate::shared::keys::plain_modifiers(k) && k.just_pressed(KeyCode::Pause),
    });
    if pressed {
        paused.0 = !paused.0;
    }
}

/// Single player stops the sim while the menu or the mission's window ([`MissionWindow`]: the Armada II family's
/// stops the game, seen on the bench) is open; a networked match never does.
fn pause(menu: Res<InGameMenu>, player: Res<PlayerPause>, window: Res<MissionWindow>, net: Option<Res<NetworkedMatch>>, game: Option<Res<crate::shared::run::NetGameRunning>>, clock: Option<ResMut<AnimClock>>) {
    let Some(mut clock) = clock else { return };
    // A lockstep match (INT-M5's `NetGame`, or whoever inserts the marker) never waits for a menu.
    let want = (menu.open || player.0 || window.0) && net.is_none() && game.is_none();
    if clock.paused() != want {
        clock.set_paused(want);
    }
}

/// Back out of the match: the menu and the mission's window are closed and the clock runs again, for the next match.
fn reset(mut menu: ResMut<InGameMenu>, clock: Option<ResMut<AnimClock>>, mut tab: ResMut<OptionsTab>, mut player: ResMut<PlayerPause>, mut window: ResMut<MissionWindow>) {
    *menu = InGameMenu::default();
    player.0 = false;
    window.0 = false;
    tab.0 = 0;
    if let Some(mut c) = clock {
        c.set_paused(false);
    }
}

/// The options panel's volumes reach the mixer: `Settings` (0..=100) to `Volumes` (0..=1).
/// The front end's sliders wrote to `Settings` and saved it, but nothing read it.
pub fn apply_volumes(settings: Res<Settings>, volumes: Option<ResMut<crate::shared::sound::Volumes>>) {
    let Some(mut v) = volumes else { return };
    if !settings.is_changed() {
        return;
    }
    let level = |n: f32| (n / 100.0).clamp(0.0, 1.0);
    let want = crate::shared::sound::Volumes { master: level(settings.master), music: level(settings.music), sfx: level(settings.effects), voice: level(settings.voice), ui: level(settings.button_volume) };
    if *v != want {
        *v = want;
    }
}

/// Registers the menu. Add it with the HUD.
pub struct InGameMenuPlugin;

impl Plugin for InGameMenuPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<ThemePlugin>() {
            app.add_plugins(ThemePlugin);
        }
        if !app.world().contains_resource::<State<AppState>>() {
            app.init_state::<AppState>();
        }
        if !app.is_plugin_added::<SettingsControlsPlugin>() {
            app.add_plugins(SettingsControlsPlugin);
        }
        let ingame = in_state(AppState::InGame);
        app.init_resource::<InGameMenu>()
            .init_resource::<PlayerPause>()
            .init_resource::<MissionWindow>()
            .init_resource::<Settings>()
            .init_resource::<crate::ui::profile::UiPreference>()
            .init_resource::<OptionsTab>()
            .init_resource::<StockBox>()
            .init_resource::<ShellArt>()
            .init_resource::<ButtonInput<KeyCode>>()
            .add_message::<OpenInGameMenu>()
            .add_message::<crate::ui::save_menu::OpenSaveScreen>()
            .add_message::<LeaveMatch>()
            .add_systems(OnExit(AppState::InGame), reset)
            // The menu's own logic runs before the sim link: a menu opened this frame holds the next tick.
            .add_systems(Update, (keys_and_requests.in_set(crate::app::InputStep::MenuKey), pause_key, buttons, super::pause_box::unpause, pause).chain().run_if(ingame.clone()).in_set(GameSet::Input))
            .add_systems(Update, super::pause_box::draw.run_if(resource_exists::<Theme>).in_set(GameSet::Ui))
            .add_systems(
                Update,
                (
                    // The options panel's widgets, as the front end's screens run them (`on_settings` runs in a match too).
                    (track_box, options::track_tab, rebuild.after(options::controls::update).before(crate::ui::theme::KitSet), crate::ui::shell_art::paint_overlay_buttons.after(crate::ui::theme::KitSet)).chain().run_if(ingame),
                )
                    .in_set(GameSet::Ui),
            )
            .add_systems(Update, apply_volumes.in_set(GameSet::Ui));
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod diagnostics_tests;
