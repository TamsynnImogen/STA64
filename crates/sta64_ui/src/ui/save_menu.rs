//! The Save and Load screens (UI-56, ADR 0010 V3's list and V7 in the menus; the player-facing
//! half of #1032). UI-55's [`SaveMatch`] and [`LoadMatch`] do the work; this module is the list, the
//! description field, the questions and the reasons.
//!
//! # What the player does
//!
//! - **Save game** (in-game menu) opens the Save screen: the saves on disk, newest first, a name
//!   field (a new save takes its text as the description; choosing a row puts that save's description
//!   there), and Save, Delete and Back. Saving over an existing save asks first; so does deleting.
//!   Where V7 does not allow a save (a networked match, a mission, an observer, a cutscene, a
//!   computer player that cannot be saved yet, a map without a file ...) the screen says "not
//!   allowed" with UI-55's reason ([`SaveAvailability`]) and Save is off.
//! - **Load game** (in-game menu and the front end's single-player screen) opens the Load screen: the
//!   same list; a save this build cannot load is **greyed out with its reason, never hidden** (another
//!   container version, other content, a changed or missing map, a networked or mission save ...),
//!   and Load is off for it. From a running match, Load asks "leave this match?" first, as the exit
//!   does; the match is left only once UI-55 has checked the whole file. Load is off while a load is
//!   pending (UI-55 R1).
//! - Esc steps back (a question, then the screen). Enter in the name field presses Save.
//!
//! # Where the facts come from
//!
//! The screen asks for the list with [`ListSaves`] and `save` answers in the same frame. The list reads the
//! headers only; each header is judged by what a load checks without reading the rest of the
//! file (so the list greys out what a load would refuse for those reasons; damage deeper in a file is
//! found when it is loaded). A map file is read and hashed once per list, however many saves name it.
//!
//! # Captions
//!
//! Read at run time from the mounted `label.map`, never carried in the repository, by the keys
//! `save_game`, `no_save_game`, `load_game`, `previous_menu`, `save_game_disallowed`,
//! `save_game_failure` and `game_type_unloadable`; where a key is missing, STA64's own English through
//! [`tr`]. The key for a save's success is not used: a save closes the screen and says nothing more.
//! Each caption leads UI-55's own reason, which follows it. The Delete button and the questions take the
//! install's words from the sections named at [`ask_words`] and [`delete_caption`].
//!
//! # Look
//!
//! **Interim, marked:** the layout is arranged ([`Grade::Arranged`]) from the kit's widgets in the
//! theme of the in-game menu, whatever the look. Which parts the original's screens have (a list of
//! saves, a name field, three buttons) is stated in the manual; where they sit, their sizes and colours
//! are not established, so none is claimed. A stock-look variant waits for a measurement.
//!
//! # Questions
//!
//! A question (overwrite, delete, leave the match) is modal: the rows and buttons behind it do not
//! act, and it names the save it means. It keeps that save's file name from the moment it is asked, and
//! the answer acts on that file only (if the file has left the list, nothing is done and the status
//! says so).

use bevy::math::{Rect, Vec2};
use bevy::prelude::*;

use crate::app::{AppState, GameSet};
use crate::ui::shell_layout::{Grade, Region, ScreensCamera, StockBox, page_surround};
use crate::ui::shell_art::{A1_CONFIRM_PICTURE, A1_LOAD_PICTURE, A2_LOAD_SAVE_PICTURE, FO_LOAD_PICTURE, FO_SAVE_PICTURE, FO_WARNING_PICTURE, OverlayShellButton, ShellArt, ShellButton};
use crate::shared::keys::Action;
use crate::shared::notices::{LineOf, Notice, Severity};
use crate::shared::run::MatchMap;
use crate::shared::saves::{ListSaves, ListedSave, LoadMatch, LoadOutcome, LoadPending, SaveAvailability, SaveMatch, SaveOutcome, SavesListed, SavesRead};
use crate::sim_link::SimLink;
use crate::shared::i18n::{Strings, tr};
use crate::shared::ui_profile::UiProfile;
use crate::ui::theme::{ButtonClicked, ListSelected, Theme, ThemePlugin, kit_button, kit_text, disabled_button};
use crate::shared::mounted::Mounted;

/// Global z of the screens: over the in-game menu (960), under notices (1000).
pub const SAVE_Z: i32 = 970;

/// Which screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SaveMode {
    Save,
    #[default]
    Load,
}

/// Open the Save or Load screen (the in-game menu writes it; the front end's buttons carry
/// [`OpenSaveButton`]).
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpenSaveScreen(pub SaveMode);

/// Put on a button that opens a screen: the front end's single-player Load game button.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpenSaveButton(pub SaveMode);

/// What a button of the screen does.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveAct {
    /// Save (Save screen) or Load (Load screen) the chosen row.
    Primary,
    Delete,
    Back,
    /// "Yes" on the question that is asked.
    Yes,
    /// "No" on it.
    No,
}

/// A question the screen asks before it acts. Each names its save by file name, fixed when asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ask {
    /// Save over the existing save in `file`, with `description` (what was in the name field).
    Overwrite { file: String, description: String },
    /// Delete the save in `file`.
    Delete { file: String },
    /// Leave the running match to load `file`.
    Leave { file: String },
}

impl Ask {
    pub fn file(&self) -> &str {
        match self {
            Ask::Overwrite { file, .. } | Ask::Delete { file } | Ask::Leave { file } => file,
        }
    }
}

/// One save on disk, as the list shows it.
pub type Entry = ListedSave;

/// The screen's state. Closed when `open` is false.
#[derive(Resource, Debug, Clone, Default)]
pub struct SaveScreen {
    pub open: bool,
    pub mode: SaveMode,
    /// The state the screen was opened in: it closes when the state changes.
    pub origin: Option<AppState>,
    pub entries: Vec<Entry>,
    pub selected: Option<usize>,
    pub ask: Option<Ask>,
    /// The last thing that went wrong (or was done), shown under the list.
    pub status: Option<String>,
    /// A load is pending (UI-55) or has been asked for: Load is off.
    pub loading: bool,
    /// The text the name field starts with.
    pub name: String,
}

/// Each part of the screen, by what it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SaveSlot {
    Panel,
    Title,
    List,
    Detail,
    Status,
    NameLabel,
    NameField,
    Primary,
    Delete,
    Back,
    AskPanel,
    AskTitle,
    AskLine1,
    AskLine2,
    Yes,
    No,
}

const fn a(x: f32, y: f32, w: f32, h: f32) -> Region {
    Region { x, y, w, h, grade: Grade::Arranged }
}

/// The region of `slot` on the 800x600 design screen. All arranged (see the module docs).
pub const fn region(slot: SaveSlot) -> Region {
    match slot {
        SaveSlot::Panel => a(60.0, 30.0, 680.0, 540.0),
        SaveSlot::Title => a(80.0, 42.0, 640.0, 34.0),
        SaveSlot::List => a(80.0, 88.0, 640.0, 270.0),
        SaveSlot::Detail => a(80.0, 366.0, 640.0, 60.0),
        SaveSlot::Status => a(80.0, 430.0, 640.0, 26.0),
        SaveSlot::NameLabel => a(80.0, 464.0, 90.0, 36.0),
        SaveSlot::NameField => a(180.0, 464.0, 540.0, 36.0),
        SaveSlot::Primary => a(80.0, 514.0, 200.0, 36.0),
        SaveSlot::Delete => a(300.0, 514.0, 200.0, 36.0),
        SaveSlot::Back => a(520.0, 514.0, 200.0, 36.0),
        SaveSlot::AskPanel => a(220.0, 210.0, 360.0, 190.0),
        SaveSlot::AskTitle => a(240.0, 222.0, 320.0, 34.0),
        SaveSlot::AskLine1 => a(240.0, 262.0, 320.0, 36.0),
        SaveSlot::AskLine2 => a(240.0, 302.0, 320.0, 44.0),
        SaveSlot::Yes => a(240.0, 352.0, 150.0, 36.0),
        SaveSlot::No => a(410.0, 352.0, 150.0, 36.0),
    }
}

/// Fleet Operations 4:3 art-aligned regions on the 800x600 design screen (2/3 of Roots' 1200x900
/// Save/Load dialogs and `TYesNoForm` modal; evidence: read from executable, static + bench).
pub const fn fo_region(slot: SaveSlot, save: bool) -> Region {
    match slot {
        SaveSlot::Panel => a(0.0, 0.0, 800.0, 600.0),
        SaveSlot::Title => a(30.0, 22.0, 280.0, 28.0),
        SaveSlot::List => if save { a(68.0, 66.0, 650.0, 340.0) } else { a(68.0, 66.0, 650.0, 410.0) },
        SaveSlot::Detail => if save { a(68.0, 412.0, 650.0, 44.0) } else { a(68.0, 482.0, 650.0, 46.0) },
        SaveSlot::Status => if save { a(68.0, 460.0, 650.0, 24.0) } else { a(68.0, 532.0, 650.0, 22.0) },
        SaveSlot::NameLabel => a(78.0, 496.0, 68.0, 34.0),
        SaveSlot::NameField => a(154.0, 496.0, 492.0, 34.0),
        SaveSlot::Back => a(18.0, 572.0, 118.0, 22.0),
        SaveSlot::Primary => a(341.0, 572.0, 118.0, 22.0),
        SaveSlot::Delete => a(664.0, 572.0, 118.0, 22.0),
        // 657x261 centred on 1200x900 -> 438x174 centred on 800x600.
        // Body text starts at x=282 so it clears the baked warning-triangle icon on the left
        // and wraps cleanly inside the modal without clipping.
        SaveSlot::AskPanel => a(181.0, 213.0, 438.0, 174.0),
        SaveSlot::AskTitle => a(195.0, 222.0, 410.0, 24.0),
        SaveSlot::AskLine1 => a(282.0, 260.0, 315.0, 36.0),
        SaveSlot::AskLine2 => a(282.0, 298.0, 315.0, 48.0),
        SaveSlot::Yes => a(192.0, 353.0, 94.0, 20.0),
        SaveSlot::No => a(511.0, 353.0, 94.0, 20.0),
    }
}

fn fit_4x3(b: Vec2) -> Vec2 {
    Vec2::new(b.x.min(b.y * (4.0 / 3.0)), b.y.min(b.x * (3.0 / 4.0)))
}

fn fo_button_theme(theme: &Theme, h_px: f32) -> Theme {
    let mut t = theme.clone();
    t.button_h = h_px;
    t.text_size = (h_px * 0.56).clamp(11.0, theme.text_size);
    t.pad = (h_px * 0.22).min(theme.pad);
    t
}

/// The slots a screen shows (the question's, when one is asked, are on top of these).
#[cfg(test)]
pub fn slots_of(mode: SaveMode, asking: bool) -> Vec<SaveSlot> {
    let mut v = vec![SaveSlot::Panel, SaveSlot::Title, SaveSlot::List, SaveSlot::Detail, SaveSlot::Status, SaveSlot::Primary, SaveSlot::Delete, SaveSlot::Back];
    if mode == SaveMode::Save {
        v.extend([SaveSlot::NameLabel, SaveSlot::NameField]);
    }
    if asking {
        v.extend([SaveSlot::AskPanel, SaveSlot::AskTitle, SaveSlot::AskLine1, SaveSlot::AskLine2, SaveSlot::Yes, SaveSlot::No]);
    }
    v
}

/// The root of the screen's nodes.
#[derive(Component)]
pub struct SaveRoot;

/// A node placed in its slot, for tests and layout checks.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SavePlaced(pub SaveSlot);

/// The list's node.
#[derive(Component)]
pub struct SaveList;

/// A row of the list; `n` is its index in [`SaveScreen::entries`].
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SaveRow(pub usize);

/// On every row: whether its save can be loaded here. A row that cannot is greyed out (dim text).
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct RowLoadable(pub bool);

/// The name field.
#[derive(Component)]
pub struct SaveNameField;

/// The mounted `label.map`'s text for `key`, else the translated `fallback`.
fn caption(strings: Option<&Strings>, key: &str, fallback: &str) -> String {
    strings.and_then(|s| s.native_label(key)).filter(|t| !t.trim().is_empty()).map_or_else(|| tr(fallback), str::to_owned)
}

/// The mounted `label.map`'s text for `key` in `section`, unless it is absent or blank.
fn section_caption(strings: Option<&Strings>, section: &str, key: &str) -> Option<String> {
    strings.and_then(|s| s.section_label(section, key)).filter(|t| !t.trim().is_empty()).map(str::to_owned)
}

/// The Delete button of a screen: `delete_game` in the section of that screen.
fn delete_caption(strings: Option<&Strings>, mode: SaveMode) -> String {
    let section = match mode {
        SaveMode::Save => "save_game",
        SaveMode::Load => "load_game",
    };
    section_caption(strings, section, "delete_game").unwrap_or_else(|| tr("Delete game"))
}

/// The words of a question.
#[derive(Debug, PartialEq, Eq)]
struct AskWords {
    head: String,
    /// Under the save's name.
    body: String,
    yes: String,
    no: String,
}

/// The install's own words for a question, by the sections of its `label.map` for the same questions (`save_over`,
/// `delete_game`, and `abort_mission_popup` for its two buttons: the original has no question about leaving a match to
/// load; read from data). An install that has a message shows it under its heading; STA64's own text stands in for
/// whatever is missing.
fn ask_words(strings: Option<&Strings>, ask: &Ask) -> AskWords {
    let (section, head, body) = match ask {
        Ask::Overwrite { .. } => ("save_over", tr("Save over this game?"), tr("It is replaced.")),
        Ask::Delete { .. } => ("delete_game", tr("Delete this game?"), format!("{} {}", tr("The save is removed from the disk."), tr("This cannot be undone."))),
        // The same question and words as the game menu's Exit.
        Ask::Leave { .. } => ("abort_mission_popup", caption(strings, "load_game", "Load game"), format!("{} {}", tr("Leave this match?"), tr("The match in progress is lost."))),
    };
    let of = |key| section_caption(strings, section, key);
    let message = of("message").filter(|_| !matches!(ask, Ask::Leave { .. }));
    let (head, body) = match message {
        Some(message) => (of("warning").unwrap_or_else(|| tr("Warning")), message),
        None => (head, body),
    };
    AskWords { head, body, yes: of("ok_button").unwrap_or_else(|| tr("Yes")), no: of("cancel_button").unwrap_or_else(|| tr("No")) }
}

/// `why` after the caption that leads it. A caption that is a sentence of its own keeps its full stop and `why`
/// starts the next one; any other is followed by a colon.
fn led(caption: &str, why: &str) -> String {
    let caption = caption.trim_end();
    if !caption.ends_with(['.', '!', '?']) {
        return format!("{}: {why}", caption.trim_end_matches(':'));
    }
    let mut rest = why.chars();
    let first = rest.next().into_iter().flat_map(char::to_uppercase);
    let stop = if why.ends_with(['.', '!', '?']) { "" } else { "." };
    format!("{caption} {}{}{stop}", first.collect::<String>(), rest.as_str())
}

/// `seconds` as `m:ss`, or `h:mm:ss` from an hour.
pub fn clock(seconds: u64) -> String {
    let (h, m, s) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

/// Unix seconds as `YYYY-MM-DD HH:MM`, in the time zone of the player's system.
pub fn date(unix: u64) -> String {
    date_in(unix, &chrono::Local)
}

/// [`date`] in `zone`, with the offset the zone had at that time (summer time).
fn date_in(unix: u64, zone: &impl chrono::TimeZone<Offset: std::fmt::Display>) -> String {
    let at = i64::try_from(unix).ok().and_then(|s| zone.timestamp_opt(s, 0).single());
    at.map_or_else(|| "?".to_owned(), |t| t.format("%Y-%m-%d %H:%M").to_string())
}

/// The map's name from a header's path.
fn map_of(h: &sta_sim::save::Header) -> &str {
    let file = h.map.path.rsplit(['/', '\\']).next().unwrap_or(&h.map.path);
    file.rsplit_once('.').map_or(file, |(stem, _)| stem)
}

/// The row's text: date, description, map and play time; a greyed row names its reason instead of the map.
fn row_text(e: &Entry) -> String {
    let Some(h) = &e.header else { return format!("{}: {}", e.file_name, e.refusal.as_deref().unwrap_or("")) };
    // The date ends the row (the side the manual's screens put it on); not a column of its own yet.
    let when = date(h.made_at);
    match &e.refusal {
        None => format!("{}  ({}, {})  {when}", e.title(), map_of(h), clock(h.play_time_secs)),
        Some(why) => format!("{}  -  {why}  {when}", e.title()),
    }
}

/// What the detail area says of the chosen row.
fn detail_text(e: Option<&Entry>, strings: Option<&Strings>) -> String {
    let Some(e) = e else { return tr("Choose a save.") };
    match (&e.header, &e.refusal) {
        (_, Some(why)) => led(&caption(strings, "game_type_unloadable", "This save cannot be loaded"), why),
        (Some(h), None) => {
            let races: Vec<&str> = h.seats.iter().map(|s| s.race.as_str()).collect();
            format!("{}: {}.  {}: {}.  {} {}, {} {}.", tr("Map"), map_of(h), tr("Sides"), races.join(", "), tr("Game time"), clock(h.play_time_secs), tr("tick"), h.tick)
        }
        (None, None) => String::new(),
    }
}

/// A list of rows as the kit's scrolling list draws them, each row in its own colour (a row that
/// cannot be loaded is dim).
fn rows_list(theme: &Theme, rows: &[(String, bool)], selected: Option<usize>, visible: usize) -> impl Bundle {
    use crate::ui::theme::{Focusable, List, ListItem, RowMark, ScrollArea};
    use crate::shared::widgets::WidgetState;
    let h = theme.list_row_h;
    let shown = visible.min(rows.len().max(1));
    let items: Vec<_> = rows
        .iter()
        .enumerate()
        .map(|(i, (text, loadable))| {
            let colour = if *loadable { theme.text } else { theme.text_dim };
            let row = (
                ListItem(i),
                SaveRow(i),
                WidgetState::Normal,
                Node { height: Val::Px(h), flex_shrink: 0.0, padding: UiRect::axes(Val::Px(theme.pad), Val::Px(2.0)), align_items: AlignItems::Center, overflow: Overflow::clip_x(), ..default() },
                BackgroundColor(if selected == Some(i) { theme.row_sel } else { Color::NONE }),
                children![
                    (
                        RowMark,
                        Pickable::IGNORE,
                        Node { position_type: PositionType::Absolute, left: Val::Px(0.0), width: Val::Px(theme.pad * 0.5), height: Val::Percent(70.0), border_radius: BorderRadius::px(0.0, theme.pad, theme.pad, 0.0), ..default() },
                        BackgroundColor(if selected == Some(i) { theme.accent } else { Color::NONE }),
                    ),
                    kit_text(theme, text.clone(), theme.small_size, colour),
                ],
            );
            (row, RowLoadable(*loadable))
        })
        .collect();
    (
        SaveList,
        List { selected },
        ScrollArea { row_h: h, rows: shown, count: rows.len() },
        ScrollPosition::default(),
        Focusable,
        Node { flex_direction: FlexDirection::Column, flex_shrink: 0.0, width: Val::Percent(100.0), height: Val::Px(h * shown as f32), overflow: Overflow::scroll_y(), ..default() },
        BackgroundColor(theme.track),
        Children::spawn(bevy::ecs::spawn::SpawnIter(items.into_iter())),
    )
}

type Box_<'a> = bevy::ecs::relationship::RelatedSpawnerCommands<'a, ChildOf>;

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
}

/// Stock Armada I 4:3 regions on 800x600 (`loadbg.bmp` 640x480 and `dbsmall2bg.bmp` 359x132 =
/// 448.75x165 at 1.25x; executable, static + arranged).
const fn a1_region(slot: SaveSlot, save: bool) -> Region {
    match slot {
        SaveSlot::Panel => a(0.0, 0.0, 800.0, 600.0),
        SaveSlot::Title => a(20.0, 7.5, 760.0, 25.0),
        SaveSlot::List => if save { a(52.0, 72.0, 680.0, 286.0) } else { a(52.0, 72.0, 680.0, 356.0) },
        SaveSlot::Detail => if save { a(52.0, 366.0, 680.0, 42.0) } else { a(52.0, 436.0, 680.0, 44.0) },
        SaveSlot::Status => if save { a(52.0, 412.0, 680.0, 32.0) } else { a(52.0, 484.0, 680.0, 32.0) },
        SaveSlot::NameLabel => a(52.0, 456.0, 96.0, 32.0),
        SaveSlot::NameField => a(156.0, 456.0, 576.0, 32.0),
        SaveSlot::Back => a(16.0, 555.0, 165.0, 37.5),
        SaveSlot::Delete => a(300.0, 555.0, 200.0, 37.5),
        SaveSlot::Primary => a(619.0, 555.0, 165.0, 37.5),
        // dbsmall2bg.bmp (359x132 -> 448.75x165 centred on 800x600).
        SaveSlot::AskPanel => a(175.6, 217.5, 448.75, 165.0),
        SaveSlot::AskTitle => a(196.0, 224.0, 408.0, 22.0),
        SaveSlot::AskLine1 => a(202.0, 256.0, 396.0, 32.0),
        SaveSlot::AskLine2 => a(202.0, 290.0, 396.0, 42.0),
        SaveSlot::Yes => a(202.0, 342.0, 140.0, 34.0),
        SaveSlot::No => a(458.0, 342.0, 140.0, 34.0),
    }
}

/// Stock Armada II 4:3 regions on 800x600 (`LoadSaveBG.bmp` 800x600 and `Dlg2ButtBG.bmp` 380x190;
/// evidence: read from data + arranged).
const fn a2_region(slot: SaveSlot, save: bool) -> Region {
    match slot {
        SaveSlot::Panel => a(0.0, 0.0, 800.0, 600.0),
        SaveSlot::Title => a(36.0, 12.0, 728.0, 26.0),
        SaveSlot::List => if save { a(36.0, 56.0, 728.0, 340.0) } else { a(36.0, 56.0, 728.0, 396.0) },
        SaveSlot::Detail => if save { a(36.0, 404.0, 728.0, 40.0) } else { a(36.0, 460.0, 728.0, 44.0) },
        SaveSlot::Status => if save { a(36.0, 448.0, 728.0, 36.0) } else { a(36.0, 508.0, 728.0, 36.0) },
        SaveSlot::NameLabel => a(36.0, 496.0, 110.0, 28.0),
        SaveSlot::NameField => a(152.0, 496.0, 612.0, 28.0),
        SaveSlot::Back => a(28.0, 564.0, 172.0, 22.0),
        SaveSlot::Delete => a(314.0, 564.0, 172.0, 22.0),
        SaveSlot::Primary => a(600.0, 564.0, 172.0, 22.0),
        SaveSlot::AskPanel => a(210.0, 205.0, 380.0, 190.0),
        SaveSlot::AskTitle => a(226.0, 211.0, 348.0, 24.0),
        SaveSlot::AskLine1 => a(230.0, 252.0, 340.0, 36.0),
        SaveSlot::AskLine2 => a(230.0, 290.0, 340.0, 52.0),
        SaveSlot::Yes => a(232.0, 364.0, 108.0, 22.0),
        SaveSlot::No => a(460.0, 364.0, 108.0, 22.0),
    }
}

/// The region of `slot` on the design screen in the look `style`.
fn region_in(slot: SaveSlot, style: OverlayStyle, save: bool) -> Region {
    match style {
        OverlayStyle::FleetOps => fo_region(slot, save),
        OverlayStyle::Armada2 => a2_region(slot, save),
        OverlayStyle::Armada1 => a1_region(slot, save),
        OverlayStyle::Kit => region(slot),
    }
}

fn rect(slot: SaveSlot, b: Vec2, style: OverlayStyle, save: bool) -> Rect {
    region_in(slot, style, save).px(b)
}

fn put(p: &mut Box_, slot: SaveSlot, b: Vec2, style: OverlayStyle, save: bool, content: impl Bundle) {
    let r = rect(slot, b, style, save);
    let justify_content = if matches!(style, OverlayStyle::Armada1 | OverlayStyle::Armada2) && matches!(slot, SaveSlot::Title | SaveSlot::AskTitle) {
        JustifyContent::Center
    } else {
        JustifyContent::default()
    };
    p.spawn((
        SavePlaced(slot),
        Node { position_type: PositionType::Absolute, left: Val::Px(r.min.x), top: Val::Px(r.min.y), width: Val::Px(r.width()), height: Val::Px(r.height()), align_items: AlignItems::Center, justify_content, ..default() },
        children![content],
    ));
}

fn panel(p: &mut Box_, theme: &Theme, slot: SaveSlot, b: Vec2, style: OverlayStyle, save: bool, backdrop: Option<Handle<Image>>) {
    let r = rect(slot, b, style, save);
    if let Some(image) = backdrop {
        p.spawn((
            SavePlaced(slot),
            Node { position_type: PositionType::Absolute, left: Val::Px(r.min.x), top: Val::Px(r.min.y), width: Val::Px(r.width()), height: Val::Px(r.height()), ..default() },
            ImageNode { image, image_mode: bevy::ui::widget::NodeImageMode::Stretch, ..default() },
        ));
        return;
    }
    p.spawn((
        SavePlaced(slot),
        Node { position_type: PositionType::Absolute, left: Val::Px(r.min.x), top: Val::Px(r.min.y), width: Val::Px(r.width()), height: Val::Px(r.height()), border: UiRect::all(Val::Px(2.0)), ..default() },
        BackgroundColor(if style == OverlayStyle::FleetOps { Color::srgb(0.01, 0.02, 0.04) } else { theme.panel }),
        BorderColor::all(theme.accent2),
    ));
}

#[allow(clippy::too_many_arguments)]
fn button(p: &mut Box_, theme: &Theme, slot: SaveSlot, b: Vec2, style: OverlayStyle, save: bool, text: &str, act: SaveAct, on: bool) {
    let r = rect(slot, b, style, save);
    let w = r.width();
    let kind = match (style, slot) {
        (OverlayStyle::FleetOps, _) => Some(ShellButton::OptionsBack),
        (OverlayStyle::Armada2 | OverlayStyle::Armada1, SaveSlot::Back) => Some(ShellButton::Left),
        (OverlayStyle::Armada2 | OverlayStyle::Armada1, SaveSlot::Delete) => Some(ShellButton::Center),
        (OverlayStyle::Armada2 | OverlayStyle::Armada1, SaveSlot::Primary) => Some(ShellButton::Right),
        (OverlayStyle::Armada2 | OverlayStyle::Armada1, SaveSlot::Yes) => Some(ShellButton::SmallLeft),
        (OverlayStyle::Armada2 | OverlayStyle::Armada1, SaveSlot::No) => Some(ShellButton::SmallRight),
        _ => None,
    };
    if let Some(kind) = kind {
        let mut bt = fo_button_theme(theme, r.height());
        if style == OverlayStyle::Armada1 {
            bt.caps_buttons = false;
            bt.text_size = (r.height() * 0.46).clamp(10.0, theme.text_size);
        }
        if on {
            put(p, slot, b, style, save, (kit_button(&bt, text, w), OverlayShellButton(kind), act));
        } else {
            put(p, slot, b, style, save, (disabled_button(&bt, text, w), OverlayShellButton(kind), act));
        }
    } else if on {
        put(p, slot, b, style, save, (kit_button(theme, text, w), act));
    } else {
        put(p, slot, b, style, save, (disabled_button(theme, text, w), act));
    }
}

#[allow(clippy::too_many_arguments)]
fn wrapped(p: &mut Box_, theme: &Theme, slot: SaveSlot, b: Vec2, style: OverlayStyle, save: bool, text: &str, colour: Color) {
    use crate::render::sprite_font::{SpriteTextStyle, sprite_text_styled};
    use crate::ui::theme::font_role;
    let size = theme.small_size;
    put(p, slot, b, style, save, sprite_text_styled(text, size, colour, SpriteTextStyle { role: Some(font_role(theme, size)), wrap: Some(rect(slot, b, style, save).width()), scalable: theme.scalable_text, ..default() }));
}

/// What the screen is made from, gathered so the drawing is a function of values.
struct Parts<'a> {
    theme: &'a Theme,
    strings: Option<&'a Strings>,
    /// Why Save is not allowed now, for the Save screen.
    blocked: Option<String>,
    pending: bool,
    style: OverlayStyle,
    backdrop: Option<Handle<Image>>,
    warning_bg: Option<Handle<Image>>,
    camera: Option<Entity>,
}

fn spawn_screen(commands: &mut Commands, s: &SaveScreen, parts: &Parts, b: Vec2) {
    let t = parts.theme;
    let style = parts.style;
    let save = s.mode == SaveMode::Save;
    let b = if style.is_stock() { fit_4x3(b) } else { b };
    let origin = s.origin.unwrap_or(AppState::FrontEnd);
    let mut root = commands.spawn((
        SaveRoot,
        GlobalZIndex(SAVE_Z),
        Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), height: Val::Percent(100.0), align_items: AlignItems::Center, justify_content: JustifyContent::Center, ..default() },
        // The screen's mounted picture, where it is drawn, decides whether the match shows around the box.
        BackgroundColor(page_surround(parts.backdrop.as_ref().map(|_| region_in(SaveSlot::Panel, style, save)), style.is_stock())),
    ));
    if let Some(cam) = parts.camera {
        root.insert(UiTargetCamera(cam));
    }
    root.with_children(|p| {
            p.spawn(Node { width: Val::Px(b.x), height: Val::Px(b.y), ..default() }).with_children(|p| {
                panel(p, t, SaveSlot::Panel, b, style, save, parts.backdrop.clone());
                if !(style == OverlayStyle::FleetOps && parts.backdrop.is_some()) {
                    let title = if !save {
                        caption(parts.strings, "load_game", "Load game")
                    } else if parts.blocked.is_some() {
                        caption(parts.strings, "no_save_game", "Save not allowed")
                    } else {
                        caption(parts.strings, "save_game", "Save game")
                    };
                    let title_colour = if style == OverlayStyle::Armada1 { Color::BLACK } else { t.title };
                    let title_size = if style == OverlayStyle::Armada1 {
                        (rect(SaveSlot::Title, b, style, save).height() * 0.72).clamp(11.0, t.title_size)
                    } else {
                        t.title_size
                    };
                    put(p, SaveSlot::Title, b, style, save, kit_text(t, t.caps(&title, t.caps_titles), title_size, title_colour));
                }
                let rows: Vec<(String, bool)> = s.entries.iter().map(|e| (row_text(e), e.loadable())).collect();
                let visible = (rect(SaveSlot::List, b, style, save).height() / t.list_row_h).floor().max(1.0) as usize;
                if rows.is_empty() {
                    put(p, SaveSlot::List, b, style, save, kit_text(t, tr("There are no saves yet."), t.text_size, t.text_dim));
                } else {
                    let r = rect(SaveSlot::List, b, style, save);
                    p.spawn((
                        SavePlaced(SaveSlot::List),
                        Node { position_type: PositionType::Absolute, left: Val::Px(r.min.x), top: Val::Px(r.min.y), width: Val::Px(r.width()), height: Val::Px(r.height()), ..default() },
                        children![rows_list(t, &rows, s.selected, visible)],
                    ));
                }
                wrapped(p, t, SaveSlot::Detail, b, style, save, &detail_text(s.selected.and_then(|i| s.entries.get(i)), parts.strings), t.text);
                let status = match (&s.status, &parts.blocked, save) {
                    (Some(why), _, _) => why.clone(),
                    (None, Some(why), true) => led(&caption(parts.strings, "save_game_disallowed", "Save not allowed"), &why.to_string()),
                    _ => String::new(),
                };
                wrapped(p, t, SaveSlot::Status, b, style, save, &status, t.accent);
                let chosen = s.selected.and_then(|i| s.entries.get(i));
                let asking = s.ask.is_some();
                let act_on = !s.loading && !parts.pending && !asking;
                if save {
                    put(p, SaveSlot::NameLabel, b, style, save, kit_text(t, tr("Name"), t.text_size, t.text));
                    let r = rect(SaveSlot::NameField, b, style, save);
                    put(p, SaveSlot::NameField, b, style, save, (crate::ui::theme::text_field(t, &s.name, &tr("Description"), r.width(), 60, crate::ui::theme::TextFilter::Any), SaveNameField));
                    button(p, t, SaveSlot::Primary, b, style, save, &caption(parts.strings, "save_game", "Save game"), SaveAct::Primary, parts.blocked.is_none() && !asking);
                } else {
                    let can = chosen.is_some_and(Entry::loadable) && act_on && origin != AppState::Boot;
                    button(p, t, SaveSlot::Primary, b, style, save, &caption(parts.strings, "load_game", "Load game"), SaveAct::Primary, can);
                }
                button(p, t, SaveSlot::Delete, b, style, save, &delete_caption(parts.strings, s.mode), SaveAct::Delete, chosen.is_some_and(Entry::deletable) && !s.loading && !asking);
                button(p, t, SaveSlot::Back, b, style, save, &caption(parts.strings, "previous_menu", "Previous menu"), SaveAct::Back, true);
                if let Some(ask) = &s.ask {
                    // Nothing behind the question takes a click.
                    p.spawn((Node { position_type: PositionType::Absolute, left: Val::Px(0.0), top: Val::Px(0.0), width: Val::Px(b.x), height: Val::Px(b.y), ..default() }, BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.4))));
                    let named = s.entries.iter().find(|e| e.file_name == ask.file()).map_or_else(
                        || ask.file().to_owned(),
                        |e| match &e.header {
                            Some(h) => format!("{} ({})", e.title(), date(h.made_at)),
                            None => e.title(),
                        },
                    );
                    let AskWords { head, body, yes, no } = ask_words(parts.strings, ask);
                    panel(p, t, SaveSlot::AskPanel, b, style, save, parts.warning_bg.clone());
                    if !(style == OverlayStyle::FleetOps && parts.warning_bg.is_some()) {
                        let ask_head = if style == OverlayStyle::FleetOps { tr("Warning") } else { head };
                        let ask_colour = if style == OverlayStyle::Armada1 { Color::BLACK } else { t.title };
                        let ask_size = if style == OverlayStyle::Armada1 {
                            (rect(SaveSlot::AskTitle, b, style, save).height() * 0.72).clamp(11.0, t.title_size)
                        } else {
                            t.title_size
                        };
                        put(p, SaveSlot::AskTitle, b, style, save, kit_text(t, t.caps(&ask_head, t.caps_titles), ask_size, ask_colour));
                    }
                    wrapped(p, t, SaveSlot::AskLine1, b, style, save, &named, t.text);
                    wrapped(p, t, SaveSlot::AskLine2, b, style, save, &body, t.text);
                    button(p, t, SaveSlot::Yes, b, style, save, &yes, SaveAct::Yes, true);
                    button(p, t, SaveSlot::No, b, style, save, &no, SaveAct::No, true);
                }
            });
        });
}

/// The name a new save is given when the field is empty: the map and the game time.
fn default_name(map: Option<&MatchMap>, link: Option<&SimLink>) -> String {
    let map = map.map_or("", |m| m.0.as_str());
    let time = link.map_or(0, |l| l.real_curr().tick / sta_sim::TICK_HZ as u64);
    format!("{map} {}", clock(time)).trim().to_owned()
}

/// A pending load (UI-55) keeps Load off; the flag is cleared by the load's outcome.
fn track_pending(mut screen: ResMut<SaveScreen>, pending: Option<Res<LoadPending>>) {
    if pending.is_some() && !screen.loading {
        screen.loading = true;
    }
}

#[allow(clippy::too_many_arguments)]
fn open_requests(
    mut requests: MessageReader<OpenSaveScreen>,
    mut screen: ResMut<SaveScreen>,
    state: Option<Res<State<AppState>>>,
    mut list_saves: MessageWriter<ListSaves>,
    map: Option<Res<MatchMap>>,
    link: Option<Res<SimLink>>,
    pending: Option<Res<LoadPending>>,
) {
    let Some(OpenSaveScreen(mode)) = requests.read().last().copied() else { return };
    list_saves.write(ListSaves);
    let name = if mode == SaveMode::Save { default_name(map.as_deref(), link.as_deref()) } else { String::new() };
    *screen = SaveScreen { open: true, mode, origin: state.map(|s| *s.get()), entries: Vec::new(), selected: None, ask: None, status: None, loading: pending.is_some(), name };
}

/// The list, new or refreshed after a save or a delete; the choice is kept by file name.
fn take_list(mut listed: MessageReader<SavesListed>, mut screen: ResMut<SaveScreen>) {
    let Some(SavesListed { saves, error }) = listed.read().last().cloned() else { return };
    let keep = screen.selected.and_then(|i| screen.entries.get(i)).map(|e| e.file_name.clone());
    screen.entries = saves;
    if error.is_some() {
        screen.status = error;
    }
    screen.selected = keep.and_then(|k| screen.entries.iter().position(|e| e.file_name == k));
}

#[allow(clippy::too_many_arguments)]
fn clicks(
    mut buttons: MessageReader<ButtonClicked>,
    mut submits: MessageReader<crate::ui::theme::TextSubmitted>,
    mut rows: MessageReader<ListSelected>,
    mut screen: ResMut<SaveScreen>,
    acts: Query<&SaveAct>,
    opens: Query<&OpenSaveButton>,
    list: Query<Entity, With<SaveList>>,
    fields: Query<&crate::ui::theme::TextField, With<SaveNameField>>,
    blocked: Option<Res<SaveAvailability>>,
    mut list_saves: MessageWriter<ListSaves>,
    map: Option<Res<MatchMap>>,
    link: Option<Res<SimLink>>,
    mut open: MessageWriter<OpenSaveScreen>,
    mut save: MessageWriter<SaveMatch>,
    mut load: MessageWriter<LoadMatch>,
) {
    for ev in rows.read() {
        // A question is modal: rows behind it do not take a click.
        if screen.open && list.get(ev.list).is_ok() {
            if screen.ask.is_some() {
                // Drawn again, so the kit's own highlight goes back to the row that is chosen.
                screen.set_changed();
                continue;
            }
            screen.selected = Some(ev.index);
            screen.status = None;
            if screen.mode == SaveMode::Save && let Some(e) = screen.entries.get(ev.index) {
                screen.name = e.title();
            }
        }
    }
    let mut pressed = Vec::new();
    for ButtonClicked(e) in buttons.read() {
        if let Ok(OpenSaveButton(mode)) = opens.get(*e) {
            open.write(OpenSaveScreen(*mode));
        } else if let Ok(act) = acts.get(*e) {
            pressed.push(*act);
        }
    }
    // Enter in the name field presses Save.
    pressed.extend(submits.read().filter(|s| fields.contains(s.entity)).map(|_| SaveAct::Primary));
    for act in pressed {
        if !screen.open {
            continue;
        }
        // Behind a question only its own buttons (and Back, which withdraws it) act.
        if screen.ask.is_some() && !matches!(act, SaveAct::Yes | SaveAct::No | SaveAct::Back) {
            continue;
        }
        let chosen = screen.selected.filter(|i| *i < screen.entries.len());
        match act {
            SaveAct::Back => {
                if screen.ask.is_some() {
                    screen.ask = None;
                } else {
                    screen.open = false;
                }
            }
            SaveAct::No => screen.ask = None,
            SaveAct::Delete => {
                if let Some(i) = chosen.filter(|i| screen.entries[*i].deletable()) {
                    screen.ask = Some(Ask::Delete { file: screen.entries[i].file_name.clone() });
                }
            }
            SaveAct::Primary => match screen.mode {
                SaveMode::Load => {
                    if let Some(i) = chosen.filter(|i| screen.entries[*i].loadable()) && !screen.loading {
                        if screen.origin == Some(AppState::InGame) {
                            screen.ask = Some(Ask::Leave { file: screen.entries[i].file_name.clone() });
                        } else {
                            load.write(LoadMatch { path: screen.entries[i].path.clone() });
                            screen.loading = true;
                            screen.status = None;
                        }
                    }
                }
                SaveMode::Save => {
                    if let Some(why) = blocked.as_deref().and_then(|b| b.0.as_ref()) {
                        screen.status = Some(why.to_string());
                        continue;
                    }
                    let text = fields.iter().next().map(|f| f.text.trim().to_owned()).unwrap_or_default();
                    let text = if text.is_empty() { default_name(map.as_deref(), link.as_deref()) } else { text };
                    screen.name = text.clone();
                    // The row chosen with the same description is the save being replaced.
                    match chosen.filter(|i| screen.entries[*i].header.as_ref().is_some_and(|h| h.description.trim() == text)) {
                        Some(i) => screen.ask = Some(Ask::Overwrite { file: screen.entries[i].file_name.clone(), description: text }),
                        None => {
                            save.write(SaveMatch { description: text, overwrite: None });
                        }
                    }
                }
            },
            SaveAct::Yes => {
                let Some(ask) = screen.ask.take() else { continue };
                // The file the question named, found again by name; if it has left the list, nothing is done.
                let Some(entry) = screen.entries.iter().find(|e| e.file_name == ask.file()).cloned() else {
                    screen.status = Some(tr("That save is no longer in the list."));
                    continue;
                };
                match ask {
                    Ask::Delete { .. } => {
                        match std::fs::remove_file(&entry.path) {
                            Ok(()) => screen.status = Some(tr("The save was deleted.")),
                            Err(e) => screen.status = Some(format!("{}: {e}", tr("The save could not be deleted"))),
                        }
                        screen.selected = None;
                        list_saves.write(ListSaves);
                    }
                    Ask::Overwrite { description, .. } => {
                        save.write(SaveMatch { description, overwrite: Some(entry.file_name.clone()) });
                    }
                    Ask::Leave { .. } => {
                        load.write(LoadMatch { path: entry.path.clone() });
                        screen.loading = true;
                        screen.status = None;
                    }
                }
            }
        }
    }
}

/// The quick-save key: a new save of the running match under the name of the day's time, without the screen. What
/// may be saved is the save path's own rule (no online match, no replay), and its answer becomes a line on screen
/// (Armada II family; read from the executable, static).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn quick_save(
    keys: Option<Res<ButtonInput<KeyCode>>>,
    bindings: Option<Res<crate::shared::keys::KeyBindings>>,
    build: Option<Res<crate::shared::keys::BuildKeys>>,
    content: Option<Res<crate::sim_link::ContentRes>>,
    (menu, window, chat): (Option<Res<crate::shared::run::InGameMenu>>, Option<Res<crate::shared::run::MissionWindow>>, Option<Res<crate::shared::text_entry::CheatInput>>),
    strings: Option<Res<Strings>>,
    mut saves: MessageReader<SaveOutcome>,
    mut save: MessageWriter<SaveMatch>,
    mut notices: MessageWriter<Notice>,
    mut asked: Local<bool>,
) {
    for outcome in saves.read() {
        if !std::mem::take(&mut *asked) {
            continue;
        }
        let strings = strings.as_deref();
        let (severity, text) = match outcome {
            SaveOutcome::Saved { .. } => (Severity::Good, tr("Game saved")),
            SaveOutcome::NotAllowed(why) => (Severity::Warn, led(&caption(strings, "save_game_disallowed", "Save not allowed"), &why.to_string())),
            SaveOutcome::Refused(e) => (Severity::Bad, led(&caption(strings, "save_game_failure", "The save failed"), &e.to_string())),
        };
        notices.write(Notice::new(severity, text).in_match(LineOf::Game));
    }
    let (Some(keys), Some(bindings), Some(content)) = (keys, bindings, content) else { return };
    let profile = content.0.profile();
    if crate::shared::run::menu_closed(menu, window) && crate::shared::text_entry::game_input_free(chat)
        && bindings.game_just_pressed(Action::QuickSave, profile, &keys)
        && !build.is_some_and(|build| build.take(Action::QuickSave, &bindings, profile))
    {
        save.write(SaveMatch { description: tr("Quick save"), overwrite: None });
        *asked = true;
    }
}

/// UI-55's answers: a save closes the screen, a refusal is shown, a load that took ends the screen and one
/// that was refused frees Load again.
fn outcomes(
    mut saves: MessageReader<SaveOutcome>,
    mut loads: MessageReader<LoadOutcome>,
    mut screen: ResMut<SaveScreen>,
    mut list_saves: MessageWriter<ListSaves>,
    strings: Option<Res<Strings>>,
) {
    for o in saves.read() {
        if !screen.open {
            continue;
        }
        match o {
            SaveOutcome::Saved { .. } => screen.open = false,
            SaveOutcome::NotAllowed(why) => screen.status = Some(led(&caption(strings.as_deref(), "save_game_disallowed", "Save not allowed"), &why.to_string())),
            SaveOutcome::Refused(e) => {
                screen.status = Some(led(&caption(strings.as_deref(), "save_game_failure", "The save failed"), &e.to_string()));
                list_saves.write(ListSaves);
            }
        }
    }
    for o in loads.read() {
        match o {
            LoadOutcome::Loaded { .. } => screen.open = false,
            LoadOutcome::Refused { reason, .. } => {
                screen.loading = false;
                if screen.open {
                    screen.status = Some(reason.clone());
                }
            }
        }
    }
}

/// Esc: one step back.
fn keys(keys: Option<Res<ButtonInput<KeyCode>>>, mut screen: ResMut<SaveScreen>) {
    if screen.open && keys.is_some_and(|k| k.just_pressed(KeyCode::Escape)) {
        if screen.ask.is_some() {
            screen.ask = None;
        } else {
            screen.open = false;
        }
    }
}

/// The screen belongs to the state it was opened in.
fn close_on_leave(state: Option<Res<State<AppState>>>, mut screen: ResMut<SaveScreen>) {
    if screen.open && state.is_some_and(|s| Some(*s.get()) != screen.origin) {
        screen.open = false;
    }
}

#[allow(clippy::too_many_arguments)]
#[allow(clippy::type_complexity)]
fn rebuild(
    mut commands: Commands,
    roots: Query<Entity, With<SaveRoot>>,
    screen: Res<SaveScreen>,
    theme: Res<Theme>,
    stock_box: Res<StockBox>,
    strings: Option<Res<Strings>>,
    availability: Option<Res<SaveAvailability>>,
    profile: Option<Res<UiProfile>>,
    (mounted, mut art, mut images, camera): (Option<Res<Mounted>>, Option<ResMut<ShellArt>>, Option<ResMut<Assets<Image>>>, Option<Res<ScreensCamera>>),
) {
    if !(screen.is_changed() || theme.is_changed() || stock_box.is_changed() || strings.as_ref().is_some_and(|s| s.is_changed()) || availability.as_ref().is_some_and(|a| a.is_changed()) || profile.as_ref().is_some_and(|p| p.is_changed()) || camera.as_ref().is_some_and(|c| c.is_changed())) {
        return;
    }
    for e in &roots {
        commands.entity(e).despawn();
    }
    if !screen.open {
        return;
    }
    let blocked = availability.as_deref().and_then(|a| a.0.as_ref()).map(ToString::to_string);
    let style = match profile.as_deref() {
        Some(UiProfile::FleetOps) => OverlayStyle::FleetOps,
        Some(UiProfile::Armada2) => OverlayStyle::Armada2,
        Some(UiProfile::Armada1) => OverlayStyle::Armada1,
        _ => OverlayStyle::Kit,
    };
    let (backdrop, warning_bg) = if style.is_stock()
        && let (Some(mounted), Some(art), Some(images)) = (mounted.as_deref(), art.as_deref_mut(), images.as_deref_mut())
    {
        let (stem, warn_stem) = match style {
            OverlayStyle::Armada1 => (A1_LOAD_PICTURE, A1_CONFIRM_PICTURE),
            OverlayStyle::Armada2 => (A2_LOAD_SAVE_PICTURE, FO_WARNING_PICTURE),
            OverlayStyle::FleetOps if screen.mode == SaveMode::Save => (FO_SAVE_PICTURE, FO_WARNING_PICTURE),
            OverlayStyle::FleetOps => (FO_LOAD_PICTURE, FO_WARNING_PICTURE),
            OverlayStyle::Kit => unreachable!(),
        };
        (
            art.overlay_backdrop(stem, &mounted.0, images),
            art.overlay_backdrop(warn_stem, &mounted.0, images),
        )
    } else {
        (None, None)
    };
    let parts = Parts { theme: &theme, strings: strings.as_deref(), blocked, pending: screen.loading, style, backdrop, warning_bg, camera: camera.map(|c| c.0) };
    spawn_screen(&mut commands, &screen, &parts, stock_box.0);
}

/// Registers the screens. Add it with the in-game menu.
pub struct SaveMenuPlugin;

impl Plugin for SaveMenuPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<ThemePlugin>() {
            app.add_plugins(ThemePlugin);
        }
        app.init_resource::<SaveScreen>()
            .init_resource::<StockBox>()
            .init_resource::<ShellArt>()
            .init_resource::<SaveAvailability>()
            .add_message::<OpenSaveScreen>()
            .add_message::<SaveMatch>()
            .add_message::<LoadMatch>()
            .add_message::<SaveOutcome>()
            .add_message::<Notice>()
            .add_message::<LoadOutcome>()
            .add_message::<ListSaves>()
            .add_message::<SavesListed>()
            // Asked, answered, drawn in one frame: `save` answers in `SavesRead`, wherever its plugin was added.
            // Before a save is written: both use the folder, which the scheduler does not see (a weak order would be dropped).
            .configure_sets(Update, SavesRead.in_set(GameSet::Ui).after(crate::app::UiStep::SaveMenu).before(crate::app::UiStep::SavePath))
            .add_systems(Update, ((track_pending, clicks, keys, open_requests, outcomes, quick_save, close_on_leave).chain().in_set(crate::app::UiStep::SaveMenu), take_list.after(SavesRead), rebuild.before(crate::ui::theme::KitSet), crate::ui::shell_art::paint_overlay_buttons.after(crate::ui::theme::KitSet)).chain().in_set(GameSet::Ui));
    }
}

#[cfg(test)]
mod tests;
