//! The four individual screens of the Admiral's Log (LOG-B): Battles, Ships, Build and Tally.
//!
//! Rules, in our own words (read from the executable, static, unless marked; the same reader in
//! stock Armada II, Fleet Operations 3.x and 4.0 and Roots):
//!
//! - Every screen draws two overlay pictures per direction at the `_0` and `_1` rectangles, tinted
//!   with the selected player's colour, and a scroll bar (not Tally) from its own arrow and area
//!   rectangles and the shared art keys; the slider-pressed art key is read by nothing.
//! - Ships: six filter buttons, the first at the layout's first button, each next one to the right by
//!   the button width plus the gap (absent: a small default). A ship's filter is its craft ODF's
//!   `shipClass` word: absent is the smallest-craft word, a starbase is forced to the station word, an
//!   unknown word keeps the previous value (here the default: the ODF layering is not traced, I); each
//!   filter button covers one or two words and the last takes the rest. An entry is a text column at
//!   the data rectangle's x and width, a picture looked up by the unit's base ODF name at the image
//!   rectangle's x and width at its own height, as tall as the larger of the two, then a divider and a
//!   gap of `barHeight` (absent: a small default); only what lies between `topBarY` (absent: just above
//!   the first data row) and `bottomY` (absent: a default) is drawn.
//! - Battles: four columns from the header rectangles' x and width; rows from the first data
//!   rectangle's y, as tall as their text lines, a divider and the gap; clipped from `battleTopY`
//!   (absent: a default) to `bottomY`.
//! - Build: four columns; rows from the first class-data rectangle's y and height; four sort buttons
//!   at the four header x keys on the class header's y, with the size (not the position) of the sort
//!   button rectangle; clipped from `buildTopY` (absent: a default) to `bottomY`.
//! - Tally: five columns (the kills header key is spelled with a typo in the engine) at the data
//!   rectangle's y and height, and the effectiveness text in its own rectangle.

use sta_odf::Odf;

use super::{Rect, parse_int, parse_path, parse_rect};

/// The folder the engine looks a ship's picture up in, by the unit's base ODF name (a fixed path of
/// the player's install; read from the executable, static). A mod's own file of that name wins.
pub const SHIP_IMAGE_DIR: &str = "bitmaps/AdmiralsLog/ShipImages";

/// The picture of the unit with this base ODF name.
pub fn ship_image_path(base_name: &str) -> String {
    format!("{SHIP_IMAGE_DIR}/{}.bmp", base_name.trim().to_ascii_lowercase())
}

/// The gap between filter buttons when `filterButtonSpace` is absent (read from the executable, static).
pub const DEFAULT_FILTER_SPACE: i32 = 10;
/// The gap after an entry's divider when `barHeight` is absent (read from the executable, static).
pub const DEFAULT_BAR_HEIGHT: i32 = 4;
/// The bottom of the clipped list when `bottomY` is absent (read from the executable, static).
pub const DEFAULT_BOTTOM_Y: i32 = 500;
/// The top of the Battles and Build lists when their own key is absent (read from the executable, static).
pub const DEFAULT_LIST_TOP_Y: i32 = 10;
/// How far above the first Ships data row the list's clip starts when `topBarY` is absent (read from
/// the executable, static).
pub const TOP_BAR_ABOVE_FIRST_ROW: i32 = 5;
/// A text line's height in the entry lists (read from the executable, static).
pub const LINE_HEIGHT: i32 = 16;
/// The divider line's left edge (read from the executable, static).
pub const DIVIDER_X: i32 = 8;

/// The class word of a craft ODF's `shipClass` key, in the engine's list order (lookup words; read
/// from the executable, static).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize)]
pub enum ShipClass {
    Assault,
    Battleship,
    Cruiser,
    Destroyer,
    Frigate,
    Scout,
    Cargo,
    Colony,
    Construction,
    Mining,
    Repair,
    Special,
    Station,
}

const WORDS: [(&str, ShipClass); 13] = [
    ("assault", ShipClass::Assault), ("battleship", ShipClass::Battleship), ("cruiser", ShipClass::Cruiser),
    ("destroyer", ShipClass::Destroyer), ("frigate", ShipClass::Frigate), ("scout", ShipClass::Scout),
    ("cargo", ShipClass::Cargo), ("colony", ShipClass::Colony), ("construction", ShipClass::Construction),
    ("mining", ShipClass::Mining), ("repair", ShipClass::Repair), ("special", ShipClass::Special),
    ("station", ShipClass::Station),
];

impl ShipClass {
    /// The string-table key of the class's name, which the Tally screen shows (lookup names; read from the
    /// executable, static).
    pub fn text_key(self) -> &'static str {
        match self {
            ShipClass::Assault => "Assault",
            ShipClass::Battleship => "Battleship",
            ShipClass::Cruiser => "Cruiser",
            ShipClass::Destroyer => "Destroyer",
            ShipClass::Frigate => "Frigate",
            ShipClass::Scout => "Scout",
            ShipClass::Cargo => "Cargo",
            ShipClass::Colony => "Colony",
            ShipClass::Construction => "Construction",
            ShipClass::Mining => "Mining",
            ShipClass::Repair => "Repair",
            ShipClass::Special => "Special",
            ShipClass::Station => "Station",
        }
    }

    /// The class of a craft: an absent or unknown word is the smallest-craft word (an unknown word
    /// keeps the previous value, which here is that default, I), and a starbase is the station word
    /// whatever the ODF says.
    pub fn of_craft(word: Option<&str>, starbase: bool) -> ShipClass {
        if starbase { return ShipClass::Station; }
        let word = word.map(str::trim).unwrap_or_default();
        WORDS.iter().find(|(w, _)| w.eq_ignore_ascii_case(word)).map_or(ShipClass::Scout, |&(_, class)| class)
    }

    /// The class of a unit under `profile`: [`of_craft`](Self::of_craft) on its `shipClass`, except
    /// that a Roots producer with a build hardpoint is the repair word whatever its ODF or station
    /// flag says ([`UnitDef::roots_yard_as_ship`](crate::UnitDef::roots_yard_as_ship)).
    pub fn of_def(def: &crate::UnitDef, profile: crate::Profile, starbase: bool) -> ShipClass {
        if def.roots_yard_as_ship(profile) {
            return ShipClass::Repair;
        }
        Self::of_craft(def.raw.str("shipClass"), starbase)
    }
}

/// The Ships screen's filter buttons: the first shows every ship, the others the groups below.
pub const FILTER_BUTTONS: usize = 6;

/// The words each of the four middle filter buttons covers (one or two); the last button takes every
/// other word (read from the executable, static).
const FILTER_GROUPS: [&[ShipClass]; 4] = [
    &[ShipClass::Assault, ShipClass::Cruiser], &[ShipClass::Battleship],
    &[ShipClass::Destroyer, ShipClass::Frigate], &[ShipClass::Special],
];

/// Whether filter button `button` (0 shows all) lists a ship of this class.
pub fn filter_shows(button: usize, class: ShipClass) -> bool {
    match button {
        0 => true,
        1..=4 => FILTER_GROUPS[button - 1].contains(&class),
        _ => !FILTER_GROUPS.iter().any(|group| group.contains(&class)),
    }
}

/// The class words filter button `button` is named after, for its own text (the first word of its
/// group; the first and last buttons have none).
pub fn filter_group(button: usize) -> &'static [ShipClass] {
    button.checked_sub(1).and_then(|i| FILTER_GROUPS.get(i)).copied().unwrap_or(&[])
}

/// Where filter button `i` goes: the first button stepped right by its width plus the gap.
pub fn filter_button(first: Rect, space: i32, i: usize) -> Rect {
    Rect { x: first.x.saturating_add(first.w.saturating_add(space).saturating_mul(i as i32)), ..first }
}

/// One entry of a stacked list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placed {
    /// The entry's top.
    pub y: i32,
    /// The entry's height: the larger of its text and its picture.
    pub height: i32,
    /// The divider's top, right below the entry.
    pub divider_y: i32,
}

/// Stacks entries from `first_y`: each is as tall as the larger of its text (lines times the line
/// height) and its picture, then a divider of `divider_height` and a gap of `bar_height`. Returns
/// the entries and the list's total end (below the last gap).
pub fn stack(first_y: i32, entries: &[(usize, i32)], divider_height: i32, bar_height: i32) -> (Vec<Placed>, i32) {
    let mut y = first_y;
    let placed = entries.iter().map(|&(lines, picture)| {
        let height = (lines as i32).saturating_mul(LINE_HEIGHT).max(picture);
        let divider_y = y.saturating_add(height);
        let entry = Placed { y, height, divider_y };
        y = divider_y.saturating_add(divider_height).saturating_add(bar_height);
        entry
    }).collect();
    (placed, y)
}

/// The scroll offset limit of a list: how far its content runs past the visible window.
pub fn scroll_max(content_end: i32, window_top: i32, window_bottom: i32) -> i32 {
    content_end.saturating_sub(window_bottom.max(window_top)).max(0)
}

/// The slider's rectangle: its own size, centred across the scroll area. The bar's value is the first line shown and
/// its range the lines that can be scrolled, and the slider stands at value times (area height less slider height)
/// over that range (read from the executable, static). Offsets here are in pixels, a line being [`LINE_HEIGHT`], which
/// gives the same place.
pub fn scroll_tab(area: Rect, tab_w: i32, tab_h: i32, offset: i32, max: i32) -> Rect {
    let travel = (area.h - tab_h).max(0);
    let down = if max > 0 { (i64::from(travel) * i64::from(offset.clamp(0, max)) / i64::from(max)) as i32 } else { 0 };
    Rect { x: area.x + (area.w - tab_w) / 2, y: area.y + down, w: tab_w, h: tab_h }
}

/// The scroll offset after the slider was dragged `dragged` pixels down (up when negative) from where it was taken
/// at offset `start`: the value changes by the dragged pixels over the pixels the slider travels per line, in whole
/// lines (read from the executable, static; that the part of a line is dropped is inferred, I).
pub fn scroll_dragged(start: i32, dragged: i32, area_h: i32, tab_h: i32, max: i32) -> i32 {
    let travel = i64::from((area_h - tab_h).max(0));
    let max = max.max(0);
    // The lines that can be scrolled, a cut one counted whole.
    let lines_max = i64::from((max + LINE_HEIGHT - 1) / LINE_HEIGHT);
    if travel == 0 || lines_max == 0 { return start.clamp(0, max); }
    let lines = (i64::from(dragged) * lines_max / travel) as i32;
    start.saturating_add(lines.saturating_mul(LINE_HEIGHT)).clamp(0, max)
}

/// A scroll bar's three rectangles.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ScrollRects {
    pub up: Rect,
    pub down: Rect,
    pub area: Rect,
}

/// The art keys every scroll bar shares (`SCROLL_*`): arrows as normal, over and pressed, the slider
/// and its size. `SCROLL_TAB_DOWN` is read by nothing in any game and not read here.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScrollArt {
    pub up: [Option<String>; 3],
    pub down: [Option<String>; 3],
    pub tab: Option<String>,
    pub tab_w: i32,
    pub tab_h: i32,
}

/// The Ships screen: filter buttons, the entry columns and the scroll bar.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ShipsLayout {
    pub filter_first: Rect,
    pub filter_space: i32,
    pub filter_art: Option<String>,
    pub filter_art_selected: Option<String>,
    pub text_x: i32,
    pub text_w: i32,
    pub first_y: i32,
    pub image_x: i32,
    pub image_w: i32,
    pub scroll: ScrollRects,
}

/// The Battles screen: four columns and the scroll bar.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BattlesLayout {
    /// Title, fleets, allied, enemy: x and width only.
    pub columns: [Rect; 4],
    pub first_y: i32,
    pub top_y: i32,
    pub scroll: ScrollRects,
}

/// The Build screen: four columns, sort buttons and the scroll bar.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BuildLayout {
    /// Class, stardate, built, lost.
    pub columns: [Rect; 4],
    /// The four header x keys, in the same order, which place the sort buttons.
    pub sort_x: [i32; 4],
    /// The sort buttons' size (the rectangle's own position is unused).
    pub sort_size: (i32, i32),
    pub sort_art: Option<String>,
    pub sort_art_selected: Option<String>,
    pub first_y: i32,
    pub row_height: i32,
    pub top_y: i32,
    pub scroll: ScrollRects,
}

/// The Tally screen: five columns and the effectiveness text.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TallyLayout {
    /// Class, built, lost, kills, destroyed.
    pub columns: [Rect; 5],
    pub first_y: i32,
    pub row_height: i32,
    pub effectiveness: Rect,
}

/// What the four screens read besides the shared overlays.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IndividualLayout {
    pub scroll_art: ScrollArt,
    /// `individualBarThin`: the divider between entries.
    pub divider: Option<String>,
    pub bar_height: i32,
    /// `topBarY`, when written.
    pub top_bar_y: Option<i32>,
    pub bottom_y: i32,
    pub ships: ShipsLayout,
    pub battles: BattlesLayout,
    pub build: BuildLayout,
    pub tally: TallyLayout,
}

impl IndividualLayout {
    pub(super) fn parse(odf: &Odf) -> IndividualLayout {
        let rect = |key: &str| odf.raw(key).map(parse_rect).unwrap_or_default();
        let int = |key: &str| odf.raw(key).and_then(parse_int);
        let art = |key: &str| odf.raw(key).and_then(parse_path);
        let scroll = |up: &str, down: &str, area: &str| ScrollRects { up: rect(up), down: rect(down), area: rect(area) };
        let ships_data = rect("ship1Data");
        let ships_image = rect("ship1Image");
        let build_row = rect("ship1ClassData");
        let sort = rect("sortButtonRect");
        IndividualLayout {
            scroll_art: ScrollArt {
                up: ["SCROLL_UP_BUTTON_NORMAL", "SCROLL_UP_BUTTON_OVER", "SCROLL_UP_BUTTON_DOWN"].map(art),
                down: ["SCROLL_DOWN_BUTTON_NORMAL", "SCROLL_DOWN_BUTTON_OVER", "SCROLL_DOWN_BUTTON_DOWN"].map(art),
                tab: art("SCROLL_TAB_NORMAL"),
                tab_w: int("SCROLL_TAB_WIDTH").unwrap_or(0),
                tab_h: int("SCROLL_TAB_HEIGHT").unwrap_or(0),
            },
            divider: art("individualBarThin"),
            bar_height: int("barHeight").unwrap_or(DEFAULT_BAR_HEIGHT),
            top_bar_y: int("topBarY"),
            bottom_y: int("bottomY").unwrap_or(DEFAULT_BOTTOM_Y),
            ships: ShipsLayout {
                filter_first: rect("shipFilterButtonRect"),
                filter_space: int("filterButtonSpace").unwrap_or(DEFAULT_FILTER_SPACE),
                filter_art: art("filterButton"),
                filter_art_selected: art("filterButtonH"),
                text_x: ships_data.x, text_w: ships_data.w, first_y: ships_data.y,
                image_x: ships_image.x, image_w: ships_image.w,
                scroll: scroll("shipsArrowUpRect", "shipsArrowDownRect", "shipsScrollAreaRect"),
            },
            battles: BattlesLayout {
                columns: ["battleTitleHeaderRect", "battleFleetsHeaderRect", "battleAlliedHeaderRect", "battleEnemyHeaderRect"].map(rect),
                first_y: rect("battle1Data").y,
                top_y: int("battleTopY").unwrap_or(DEFAULT_LIST_TOP_Y),
                scroll: scroll("battlesArrowUpRect", "battlesArrowDownRect", "battlesScrollAreaRect"),
            },
            build: BuildLayout {
                columns: ["classHeaderRect", "stardateHeaderRect", "builtHeaderRect", "lostHeaderRect"].map(rect),
                sort_x: ["classHeaderX", "stardateHeaderX", "builtHeaderX", "lostHeaderX"].map(|k| int(k).unwrap_or(0)),
                sort_size: (sort.w, sort.h),
                sort_art: art("sortButton"),
                sort_art_selected: art("sortButtonH"),
                first_y: build_row.y, row_height: build_row.h,
                top_y: int("buildTopY").unwrap_or(DEFAULT_LIST_TOP_Y),
                scroll: scroll("buildArrowUpRect", "buildArrowDownRect", "buildScrollAreaRect"),
            },
            tally: TallyLayout {
                // The kills header key is spelled with a typo in the engine; that spelling is the key.
                columns: ["tallyClassHeaderRect", "tallyBuiltHeaderRect", "tallyLostHeaderRect", "tallyKillsHeaderRet", "tallyDestroyedHeaderRect"].map(rect),
                first_y: rect("tally1Data").y, row_height: rect("tally1Data").h,
                effectiveness: rect("tallyEffectivenessRect"),
            },
        }
    }

    /// The Ships list's top: `topBarY`, else just above the first data row.
    pub fn ships_top(&self) -> i32 {
        self.top_bar_y.unwrap_or(self.ships.first_y - TOP_BAR_ABOVE_FIRST_ROW)
    }

    /// Where Build sort button `i` goes: its header's x on the class header's y, at the sort
    /// rectangle's size.
    pub fn sort_button(&self, i: usize) -> Rect {
        Rect { x: self.build.sort_x[i], y: self.build.columns[0].y, w: self.build.sort_size.0, h: self.build.sort_size.1 }
    }
}

/// The Build screen's sort keys, in button order. The screen opens sorted by the date (read from the executable,
/// static).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SortKey {
    Class,
    #[default]
    Stardate,
    Built,
    Lost,
}

impl SortKey {
    pub const ALL: [SortKey; 4] = [SortKey::Class, SortKey::Stardate, SortKey::Built, SortKey::Lost];
}

/// What the Build screen is sorted by. It opens by the date, ascending. A press on the button of the column it is
/// sorted by turns the direction round; a press on another sorts by that column in the direction it has, which is
/// not set back (read from the executable, static).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BuildSort {
    pub key: SortKey,
    pub ascending: bool,
}

impl Default for BuildSort {
    fn default() -> Self {
        BuildSort { key: SortKey::default(), ascending: true }
    }
}

impl BuildSort {
    /// The sorting after a press on the button of `key`.
    pub fn pressed(self, key: SortKey) -> BuildSort {
        BuildSort { key, ascending: if key == self.key { !self.ascending } else { self.ascending } }
    }
}

/// One row of the Build table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildRow {
    pub class: String,
    /// When the class was first built, in ticks (INTERIM: the engine's stardate is not traced, N).
    pub stardate: u64,
    pub built: u32,
    pub lost: u32,
}

/// Sorts the rows by a key: class by name, the others by their number, smallest first when ascending and largest
/// first otherwise (read from the executable, static). Rows that are equal by the key stand by class name, whatever
/// the direction (STA64's own rule: the engine's order of equal rows is not read, N).
pub fn sort_rows(rows: &mut [BuildRow], sort: BuildSort) {
    rows.sort_by(|a, b| {
        let by_name = a.class.to_lowercase().cmp(&b.class.to_lowercase());
        let by_key = match sort.key {
            SortKey::Class => by_name,
            SortKey::Stardate => a.stardate.cmp(&b.stardate),
            SortKey::Built => a.built.cmp(&b.built),
            SortKey::Lost => a.lost.cmp(&b.lost),
        };
        let by_key = if sort.ascending { by_key } else { by_key.reverse() };
        by_key.then(by_name)
    });
}
