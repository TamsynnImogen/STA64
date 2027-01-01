//! The Admiral's Log layout ODF of the Armada II family (LOG-A).
//!
//! Rules, in our own words (read from the executable, static; the same reader in stock Armada II,
//! the Fleet Operations 3.x and 4.0 engines and Roots, whose hooks read none of these keys):
//!
//! - The file is found by name in any ODF folder of the mount (the [`OdfIndex`] rule) and keys are
//!   compared without case.
//! - A rectangle is four whole numbers `x y w h`; an absent one is all zero. A colour is three
//!   floats from 0 to 1; an absent one is black. An absent bitmap string draws nothing, except the
//!   window background, which has a default path in the engine. An absent integer is 0 unless a key
//!   below names its own default.
//! - Indexed families: only `_0` and `_1` of the two overlay rectangle families, and only index 1
//!   of the first-row data rectangles, are read; the screen frame and tab art keys are read for all
//!   eight screens.
//! - The three table screens (Score, Military, Economy) have a column count fixed in code; their
//!   header rectangles place the columns, and of the first row's data rectangle only the height is
//!   used.
//!
//! Armada I has no log and reads none of these keys; the layout file the modding guide names for a
//! multiplayer debriefing is read by no engine. Which art a key names is install data, loaded at run
//! time; nothing of it is kept here.

pub mod individual;
pub mod timeline;

use std::collections::BTreeMap;

use sta_odf::Odf;
use sta_vfs::Vfs;

use crate::{OdfIndex, Profile};

/// The layout file the engine opens by name (a lookup name; read from the executable, static).
pub const LAYOUT_ODF: &str = "admiralslog.odf";

/// The window background the engine loads when the layout names none (a fixed path of the
/// player's install; read from the executable, static).
pub const DEFAULT_BACKGROUND: &str = "bitmaps/Admlog/screens/AdmlogLbar.bmp";

/// A rectangle of the layout, `x y w h` in the log's canvas pixels.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

/// The eight screens, in the engine's tab order.
pub const SCREENS: usize = 8;

/// The table screens and their header keys, in column order (column counts fixed in code; read
/// from the executable, static).
const TABLE_HEADERS: [&[&str]; 3] = [
    &["gamePtsHeaderRect", "militaryHeaderRect", "economyHeaderRect", "scienceHeaderRect", "totalScoreHeaderRect"],
    &["shipsHeaderRect", "stationsHeaderRect", "planetsHeaderRect", "totalMilHeaderRect"],
    &["dilithiumHeaderRect", "latinumHeaderRect", "metalHeaderRect", "crewHeaderRect", "tradeHeaderRect", "totalEconHeaderRect"],
];

/// The first-row data rectangle of each table screen: only index 1 is read, and only its height.
const TABLE_ROW: [&str; 3] = ["player1ScoreData", "player1ShipData", "player1DilData"];

/// The column header texts of the table screens: keys of the `admiral_log` section of the label
/// file (lookup names; read from the executable, static).
pub const LABEL_SECTION: &str = "admiral_log";
pub const TABLE_LABELS: [&[&str]; 3] = [
    &["gamePts", "military", "economic", "science", "total"],
    &["ships", "stations", "planets", "total"],
    &["dilithium", "latinum", "metal", "crew", "trade", "total"],
];

/// The same of the Battles, Build and Tally screens, in column order (lookup names; read from the executable, static).
/// The Build screen's sort buttons show its four.
pub const BATTLES_LABELS: [&str; 4] = ["battleName", "fleetsInvolved", "alliedShips", "enemyShips"];
pub const BUILD_LABELS: [&str; 4] = ["class", "stardate", "num_built", "num_lost"];
pub const TALLY_LABELS: [&str; 5] = ["class", "built", "lost", "kills_with", "destroyed"];

/// One table screen: the header rectangles (column `i` takes header `i`'s x and width) and the row
/// height.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TableLayout {
    pub headers: Vec<Rect>,
    pub row_height: i32,
}

impl TableLayout {
    /// Where column `i`'s header label goes: its own x, width and height at the first header's y
    /// (the engine places every header label on the first header's line).
    pub fn header(&self, i: usize) -> Rect {
        let first_y = self.headers.first().map_or(0, |r| r.y);
        let r = self.headers.get(i).copied().unwrap_or_default();
        Rect { y: first_y, ..r }
    }

    /// Where row `row` (0-based player row) of column `i` goes: the first row starts below the
    /// first header by `between` and every next row steps by the row height plus `between`. A column
    /// whose header rectangle is null has zero width, which is how a layout hides it.
    pub fn cell(&self, row: usize, i: usize, between: i32) -> Rect {
        let first = self.headers.first().copied().unwrap_or_default();
        let step = self.row_height.saturating_add(between);
        let y = first.y.saturating_add(first.h).saturating_add(between).saturating_add(step.saturating_mul(row as i32));
        let column = self.headers.get(i).copied().unwrap_or_default();
        Rect { x: column.x, y, w: column.w, h: self.row_height }
    }
}

/// The parsed layout: what LOG-A's frame and table screens draw, plus the overlay keys of the
/// individual screens (drawn by their own screens).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LogLayout {
    /// `adLogBG`: the whole window.
    pub background: String,
    /// `background_0` .. `background_7`: each screen's frame.
    pub screen_backgrounds: [Option<String>; SCREENS],
    /// `tabBmp_#` (not current) and `tabBmpH_#` (current).
    pub tab_art: [Option<String>; SCREENS],
    pub tab_art_current: [Option<String>; SCREENS],
    /// `tabRect1`, the first tab; `betweenTabSpace`, the gap to the next.
    pub tab_rect: Rect,
    pub between_tab_space: i32,
    pub save_rect: Rect,
    pub save_art: Option<String>,
    pub save_art_pressed: Option<String>,
    pub done_rect: Rect,
    pub done_art: Option<String>,
    pub done_art_pressed: Option<String>,
    /// `playerButtonRect1`, the first player button; `interPlayerHeight`, the gap to the next.
    pub player_button_rect: Rect,
    pub inter_player_height: i32,
    pub player_button_art: Option<String>,
    pub player_button_art_selected: Option<String>,
    /// `buttonTextColor`: tab, save, done and player button text.
    pub button_text_colour: [f32; 3],
    /// `generalTextColor`: the column headers of the Score, Military, Economy, Battles and Tally screens and the
    /// Tally effectiveness text (read from the executable, static). Kept as written, out-of-range parts included:
    /// the engine turns each part into a byte by `part * 255`, truncated, keeping the low eight bits.
    pub general_text_colour: [f32; 3],
    /// `dialogWinRect`: origin and size of every screen, relative to the window.
    pub dialog_rect: Rect,
    /// `betweenPlayerSpace`: the gap below the headers and between rows of the table screens.
    pub between_player_space: i32,
    /// Score, Military, Economy.
    pub tables: [TableLayout; 3],
    /// `verticalOverlay` and `horizontalOverlay` at `vertOverlayRect_0/_1` and `horzOverlayRect_0/_1`
    /// (only those two indices are read).
    pub vertical_overlay: Option<String>,
    pub horizontal_overlay: Option<String>,
    pub vertical_overlay_rects: [Rect; 2],
    pub horizontal_overlay_rects: [Rect; 2],
    /// Every `<race name>RaceIcon` / `<race name>RaceIconH` key, by lower-case key. A key whose
    /// prefix matches no race is never looked up.
    race_icons: BTreeMap<String, String>,
    /// The four individual screens' own keys (LOG-B).
    pub individual: individual::IndividualLayout,
    /// The Timeline screen's own keys (LOG-C).
    pub timeline: timeline::TimelineLayout,
}

/// The suffixes of the race icon keys (normal, selected player).
const RACE_ICON: &str = "raceicon";
const RACE_ICON_SELECTED: &str = "raceiconh";

impl LogLayout {
    /// The layout of a game profile's mount: `None` where the profile has no log (Armada I, Native)
    /// or the mount has no layout file.
    pub fn load(vfs: &Vfs, profile: Profile) -> Option<LogLayout> {
        if !profile.is_armada2() {
            return None;
        }
        let (index, _) = OdfIndex::build(vfs);
        let odf = sta_odf::resolve_layered(LAYOUT_ODF, &mut |name, version| index.load(vfs, name, version)).ok()?;
        Some(LogLayout::parse(&odf))
    }

    pub fn parse(odf: &Odf) -> LogLayout {
        let rect = |key: &str| odf.raw(key).map(parse_rect).unwrap_or_default();
        let int = |key: &str, default: i32| odf.raw(key).and_then(parse_int).unwrap_or(default);
        let art = |key: &str| odf.raw(key).and_then(parse_path);
        let colour = |key: &str| odf.raw(key).map(parse_colour).unwrap_or_default();
        let indexed = |prefix: &str| std::array::from_fn(|i| art(&format!("{prefix}{i}")));
        let race_icons = odf.keys()
            .map(str::to_ascii_lowercase)
            .filter(|k| k.ends_with(RACE_ICON) || k.ends_with(RACE_ICON_SELECTED))
            .filter_map(|k| art(&k).map(|path| (k, path)))
            .collect();
        LogLayout {
            background: art("adLogBG").unwrap_or_else(|| DEFAULT_BACKGROUND.to_owned()),
            screen_backgrounds: indexed("background_"),
            tab_art: indexed("tabBmp_"),
            tab_art_current: indexed("tabBmpH_"),
            tab_rect: rect("tabRect1"),
            between_tab_space: int("betweenTabSpace", 0),
            save_rect: rect("saveButtonRect"),
            save_art: art("saveBmp"),
            save_art_pressed: art("saveBmpH"),
            done_rect: rect("doneButtonRect"),
            done_art: art("doneBmp"),
            done_art_pressed: art("doneBmpH"),
            player_button_rect: rect("playerButtonRect1"),
            inter_player_height: int("interPlayerHeight", 0),
            player_button_art: art("playerButton"),
            player_button_art_selected: art("playerButtonH"),
            button_text_colour: colour("buttonTextColor"),
            general_text_colour: odf.raw("generalTextColor").map(parse_colour_as_written).unwrap_or_default(),
            dialog_rect: rect("dialogWinRect"),
            between_player_space: int("betweenPlayerSpace", 0),
            tables: std::array::from_fn(|t| TableLayout {
                headers: TABLE_HEADERS[t].iter().map(|key| rect(key)).collect(),
                row_height: rect(TABLE_ROW[t]).h,
            }),
            vertical_overlay: art("verticalOverlay"),
            horizontal_overlay: art("horizontalOverlay"),
            vertical_overlay_rects: std::array::from_fn(|i| rect(&format!("vertOverlayRect_{i}"))),
            horizontal_overlay_rects: std::array::from_fn(|i| rect(&format!("horzOverlayRect_{i}"))),
            race_icons,
            individual: individual::IndividualLayout::parse(odf),
            timeline: timeline::TimelineLayout::parse(odf),
        }
    }

    /// Tab `i` (0-based): the first tab stepped right by the tab width plus the gap.
    pub fn tab(&self, i: usize) -> Rect {
        let r = self.tab_rect;
        Rect { x: r.x.saturating_add(r.w.saturating_add(self.between_tab_space).saturating_mul(i as i32)), ..r }
    }

    /// Player button `i` (0-based): the first button stepped down by the button height plus the gap.
    pub fn player_button(&self, i: usize) -> Rect {
        let r = self.player_button_rect;
        Rect { y: r.y.saturating_add(r.h.saturating_add(self.inter_player_height).saturating_mul(i as i32)), ..r }
    }

    /// The icon art of a race (`race` is the race ODF's `name`), normal or for the selected player.
    pub fn race_icon(&self, race: &str, selected: bool) -> Option<&str> {
        let suffix = if selected { RACE_ICON_SELECTED } else { RACE_ICON };
        self.race_icons.get(&format!("{}{suffix}", race.to_ascii_lowercase())).map(String::as_str)
    }
}

/// The first four whole numbers; anything short of four is the null rectangle.
fn parse_rect(raw: &str) -> Rect {
    let n: Vec<i32> = unquoted(raw).split_whitespace().map_while(parse_int).take(4).collect();
    match n[..] {
        [x, y, w, h] => Rect { x, y, w, h },
        _ => Rect::default(),
    }
}

fn parse_int(raw: &str) -> Option<i32> {
    let first = unquoted(raw).split_whitespace().next()?.trim_end_matches(';');
    first.parse().ok().or_else(|| first.trim_end_matches(['f', 'F']).parse::<f64>().ok().map(|v| v as i32))
}

/// Three floats, each held to 0..1; a value short of three is black.
fn parse_colour(raw: &str) -> [f32; 3] {
    parse_colour_as_written(raw).map(|c| c.clamp(0.0, 1.0))
}

/// Three floats as written (a part that is not a finite number reads 0); a value short of three is black.
fn parse_colour_as_written(raw: &str) -> [f32; 3] {
    let v: Vec<f32> = unquoted(raw).split_whitespace()
        .map_while(|t| t.trim_end_matches(';').trim_end_matches(['f', 'F']).parse::<f32>().ok())
        .take(3).collect();
    match v[..] {
        [r, g, b] => [r, g, b].map(|c| if c.is_finite() { c } else { 0.0 }),
        _ => [0.0; 3],
    }
}

/// A bitmap path: the text between the first pair of quotes (anything after the closing quote is
/// ignored), else the first word; both separators read as `/`, doubled ones collapse. Empty is none.
fn parse_path(raw: &str) -> Option<String> {
    let raw = raw.trim();
    let text = match raw.strip_prefix('"') {
        Some(rest) => rest.split('"').next().unwrap_or(""),
        None => raw.split_whitespace().next().unwrap_or("").trim_end_matches(';'),
    };
    let path = text.split(['\\', '/']).filter(|part| !part.is_empty()).collect::<Vec<_>>().join("/");
    (!path.is_empty()).then_some(path)
}

fn unquoted(raw: &str) -> &str {
    let raw = raw.trim();
    raw.strip_prefix('"').and_then(|r| r.split('"').next()).unwrap_or(raw)
}

#[cfg(test)]
mod tests;
