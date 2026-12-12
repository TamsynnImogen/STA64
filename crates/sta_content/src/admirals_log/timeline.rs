//! The Timeline screen of the Admiral's Log (LOG-C): the stacked strength graph, the colonisation
//! and battle icons, and the legend.
//!
//! Rules, in our own words (read from the executable, static, unless marked; the same reader in
//! stock Armada II, Fleet Operations 3.x and 4.0 and Roots):
//!
//! - The graph fills `timeLineArea` with one vertical line per horizontal pixel. The recorded
//!   strength snapshots are spread over the width, and in each column every player's share of the
//!   snapshot's total is stacked in the player's colour so that the column fills the full height.
//! - Colonisation points are drawn with `timelinePlanetIcon`, battle points with
//!   `timelineBattlesIcon`, both a fixed 26 by 26 pixels; battle icons lie at least ten pixels
//!   apart, and no icon lies closer to the left edge than a fixed minimum. Without the planet icon
//!   key (all Fleet Operations data) neither the planet icons nor the planet legend are drawn.
//! - The legend: three text labels (title, battles, planets) in `timeLineTextArea`,
//!   `timeLineBattlesArea` and `timeLinePlanetArea`, and the two icons in `timeLineBattlesIconArea`
//!   and `timeLinePlanetIconArea`.
//!
//! INTERIM, and not read from the original (N): what "strength" is (STA64 counts live ships and
//! stations), which snapshot a column shows (the nearest), where on the graph an icon sits
//! vertically, whether the ten-pixel gap is measured between icon centres, the stacking order and
//! the look of a column whose snapshot has no strength at all.

use sta_odf::Odf;

use super::{Rect, parse_path, parse_rect};

/// Width and height of both timeline icons (read from the executable, static).
pub const ICON_SIZE: i32 = 26;
/// The least x of an icon's centre inside the graph (read from the executable, static; whether the
/// engine's value is a centre or an edge is N: the icon stays inside the graph either way).
pub const MIN_ICON_X: i32 = 13;
/// The least distance between two battle icons (read from the executable, static).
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

/// The snapshot column `x` of `width` shows when `count` snapshots are spread over the width: the
/// first column shows the first snapshot, the last the last (INTERIM: nearest, N).
pub fn snapshot_of(x: i32, width: i32, count: usize) -> usize {
    if count <= 1 || width <= 1 {
        return 0;
    }
    let (x, last, span) = (i64::from(x.clamp(0, width - 1)), (count - 1) as i64, i64::from(width - 1));
    ((x * last * 2 + span) / (span * 2)) as usize
}

/// The heights, in pixels, of the stacked shares of one column of `height` pixels, in the order of
/// `strengths`. The boundaries are the rounded cumulative shares, so the heights always sum to
/// `height` and a player with nothing gets nothing. All zero: no player owns a pixel and every
/// height is zero (INTERIM, N).
pub fn stack_column(height: i32, strengths: &[u32]) -> Vec<i32> {
    let total: u64 = strengths.iter().map(|&s| u64::from(s)).sum();
    let height = height.max(0);
    if total == 0 {
        return vec![0; strengths.len()];
    }
    let (mut cumulative, mut previous) = (0u64, 0i32);
    let last = strengths.iter().rposition(|&s| s > 0).unwrap_or(0);
    strengths.iter().enumerate().map(|(i, &s)| {
        cumulative += u64::from(s);
        // Round half up in integers; the last contributor closes the column exactly.
        let edge = if i == last { height } else { ((cumulative * height as u64 * 2 + total) / (total * 2)) as i32 };
        let h = edge - previous;
        previous = edge;
        h
    }).collect()
}

/// An icon's x inside the graph for an event at `tick` of a match spanning `from..=to`: spread over
/// the width, then held to the minimum from the left edge and to the same distance from the right
/// edge (INTERIM for the right edge, N).
pub fn icon_x(tick: u64, from: u64, to: u64, width: i32) -> i32 {
    let span = to.saturating_sub(from);
    let x = if span == 0 { 0 } else {
        (u128::from(tick.clamp(from, to) - from) * (width.max(1) as u128 - 1) / u128::from(span)) as i32
    };
    x.max(MIN_ICON_X).min((width - MIN_ICON_X).max(MIN_ICON_X))
}

/// The battle icons drawn from battle points in time order: one that lies less than
/// [`BATTLE_SPACING`] from the last drawn one is left out.
pub fn spaced_battles(xs: &[i32]) -> Vec<i32> {
    let mut kept: Vec<i32> = Vec::new();
    for &x in xs {
        if kept.last().is_none_or(|&last| x - last >= BATTLE_SPACING) {
            kept.push(x);
        }
    }
    kept
}

/// Where an icon whose centre is at `x` is drawn: its left edge and top inside the graph, the
/// battle icons along the bottom edge and the planet icons along the top (INTERIM rows, N).
pub fn icon_rect(x: i32, battle: bool, area: Rect) -> Rect {
    let y = if battle { (area.h - ICON_SIZE).max(0) } else { 0 };
    Rect { x: x - ICON_SIZE / 2, y, w: ICON_SIZE, h: ICON_SIZE }
}
