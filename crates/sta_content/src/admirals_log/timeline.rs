//! The Timeline screen of the Admiral's Log (LOG-C): the stacked strength graph, the colonisation
//! and battle icons, and the legend.
//!
//! Rules, in our own words (read from the executable, static, unless marked; the same reader in
//! stock Armada II, Fleet Operations 3.x and 4.0 and Roots):
//!
//! - The graph fills `timeLineArea` with one vertical line per horizontal pixel; column `c` of a graph
//!   `w` wide shows snapshot `c * count / w`, rounded down. The seats are stacked from the top in seat
//!   order, each band as tall as its share of the snapshot's total, rounded to the nearest pixel on its
//!   own; the last seat in seat order (even with no strength) closes the column at the bottom. A
//!   snapshot whose total is zero draws nothing. Each band is in the seat's colour.
//! - Each column takes at most one colonisation point and one battle point per seat: the seat's next
//!   one whose time is not later than the column's snapshot. An icon is drawn 26 by 26 pixels with its
//!   left edge 26 pixels left of the column and its top half an icon above the middle of the seat's
//!   band in that column; a left edge closer than 13 pixels to the dialog's left edge is moved to 13;
//!   nothing limits the right. Battle icons of one seat are kept only when strictly more than ten
//!   pixels right of that seat's previous battle icon; planet icons are not spaced. All planet icons
//!   are drawn after the graph, then all battle icons on top.
//! - The legend: three text labels (title, battles, planets) in `timeLineTextArea`,
//!   `timeLineBattlesArea` and `timeLinePlanetArea` (a null rectangle shows nothing), and the two
//!   icons in `timeLineBattlesIconArea` and `timeLinePlanetIconArea`. Without the planet icon key
//!   (all Fleet Operations data) there are no planet icons and no planet legend icon; the label is
//!   still drawn.
//!
//! INTERIM (N): the look of a column whose snapshot has no strength regarding events (STA64 takes none
//! from it).

use sta_odf::Odf;

use super::{Rect, parse_path, parse_rect};

/// The least left edge of an icon, in dialog coordinates (read from the executable, static).
pub const MIN_ICON_LEFT: i32 = 13;
/// An icon's width and height (read from the executable, static).
pub const ICON_SIZE: i32 = 26;
/// Battle icons of a seat are kept only when strictly more than this far apart (read from the
/// executable, static).
pub const BATTLE_SPACING: i32 = 10;

/// The label keys of the legend (lookup names of the text-label section; read from the executable,
/// static).
pub const TITLE_LABEL: &str = "ADLOG_TIMELINE_LABEL";
pub const BATTLE_LABEL: &str = "ADLOG_TIMELINE_BATTLE_ICON";
pub const PLANET_LABEL: &str = "ADLOG_TIMELINE_PLANET_ICON";

/// The Timeline screen's own keys; every rectangle is relative to the screen's dialog rectangle.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TimelineLayout {
    /// `timeLineArea`: the graph.
    pub area: Rect,
    /// `timeLineTextArea`, `timeLineBattlesArea`, `timeLinePlanetArea`: the three legend labels.
    pub text_area: Rect,
    pub battles_area: Rect,
    pub planet_area: Rect,
    /// `timeLineBattlesIconArea`, `timeLinePlanetIconArea`: where the legend's icons go.
    pub battles_icon_area: Rect,
    pub planet_icon_area: Rect,
    /// `timelineBattlesIcon`, `timelinePlanetIcon`.
    pub battles_icon: Option<String>,
    pub planet_icon: Option<String>,
}

impl TimelineLayout {
    pub fn parse(odf: &Odf) -> Self {
        let rect = |key: &str| odf.raw(key).map(parse_rect).unwrap_or_default();
        let art = |key: &str| odf.raw(key).and_then(parse_path);
        Self {
            area: rect("timeLineArea"),
            text_area: rect("timeLineTextArea"),
            battles_area: rect("timeLineBattlesArea"),
            planet_area: rect("timeLinePlanetArea"),
            battles_icon_area: rect("timeLineBattlesIconArea"),
            planet_icon_area: rect("timeLinePlanetIconArea"),
            battles_icon: art("timelineBattlesIcon"),
            planet_icon: art("timelinePlanetIcon"),
        }
    }

    /// Whether the planet icons and the planet legend are drawn: the data names the planet icon.
    pub fn has_planets(&self) -> bool {
        self.planet_icon.is_some()
    }
}

/// The snapshot column `x` of a graph `width` wide shows when there are `count` snapshots.
pub fn snapshot_of(x: i32, width: i32, count: usize) -> usize {
    if count == 0 || width <= 0 {
        return 0;
    }
    ((i64::from(x.max(0)) * count as i64 / i64::from(width)) as usize).min(count - 1)
}

/// The bands `(top, bottom)` of the seats in one column `height` tall, in seat order, relative to the
/// column's top. `None` when the total strength is zero (nothing is drawn).
pub fn stack_column(height: i32, strengths: &[u64]) -> Option<Vec<(i32, i32)>> {
    let total: u128 = strengths.iter().map(|&s| u128::from(s)).sum();
    if total == 0 {
        return None;
    }
    let height = height.max(0);
    let (mut top, last) = (0i32, strengths.len() - 1);
    Some(strengths.iter().enumerate().map(|(i, &s)| {
        // Each band rounds half up on its own; the last seat closes the column.
        let band = ((u128::from(s) * height as u128 * 2 + total) / (total * 2)) as i32;
        let bottom = if i == last { height } else { (top + band).min(height) };
        let out = (top, bottom);
        top = bottom;
        out
    }).collect())
}

/// An icon to draw: whether it is a battle icon, and its box relative to the graph's corner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Icon {
    pub battle: bool,
    pub rect: Rect,
}

/// The icons of the graph in drawing order (all planet icons, then all battle icons). `ticks` holds
/// each snapshot's time, `strengths` each snapshot's strength per seat; `colonies` and `battles` hold
/// each seat's event times, oldest first.
pub fn icons(area: Rect, ticks: &[u64], strengths: &[Vec<u64>], colonies: &[Vec<u64>], battles: &[Vec<u64>]) -> Vec<Icon> {
    let seats = colonies.len().min(battles.len());
    let (mut next_colony, mut next_battle) = (vec![0usize; seats], vec![0usize; seats]);
    let mut last_battle: Vec<Option<i32>> = vec![None; seats];
    let (mut planets, mut fights) = (Vec::new(), Vec::new());
    let count = ticks.len().min(strengths.len());
    for column in 0..area.w.max(0) {
        if count == 0 { break; }
        let snapshot = snapshot_of(column, area.w, count);
        // A column without any strength draws nothing, but takes its events all the same: their icons are lost (read from
        // the executable, static).
        let bands = stack_column(area.h, &strengths[snapshot]);
        for seat in 0..seats.min(strengths[snapshot].len()) {
            let drawn = bands.is_some();
            let (top, bottom) = bands.as_ref().map_or((0, 0), |bands| bands[seat]);
            let at = |left: i32| Rect { x: left.max(MIN_ICON_LEFT) - area.x, y: top + (bottom - top) / 2 - ICON_SIZE / 2, w: ICON_SIZE, h: ICON_SIZE };
            // Left edges are compared and clamped in dialog coordinates.
            let left = area.x + column - ICON_SIZE;
            let due = |events: &[u64], next: usize| events.get(next).is_some_and(|&t| t <= ticks[snapshot]);
            if due(&colonies[seat], next_colony[seat]) {
                next_colony[seat] += 1;
                if drawn { planets.push(Icon { battle: false, rect: at(left) }); }
            }
            if due(&battles[seat], next_battle[seat]) {
                next_battle[seat] += 1;
                if drawn && last_battle[seat].is_none_or(|last| left - last > BATTLE_SPACING) {
                    last_battle[seat] = Some(left);
                    fights.push(Icon { battle: true, rect: at(left) });
                }
            }
        }
    }
    planets.extend(fights);
    planets
}
