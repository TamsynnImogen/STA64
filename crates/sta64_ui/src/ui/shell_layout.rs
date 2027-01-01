//! How the stock shell pages are laid out, for the pages over a match and the front end alike: regions of the
//! 800x600 design screen, and the box they land in. Which control sits in which region is each page's own
//! (`frontend::screens::stock::layout` for the front end's).
//!
//! **Fit.** The screen is a box of the design's shape, as large as the window allows, with its aspect clamped to
//! 4:3 .. 16:9 and centred. Regions are fractions of the box.

use bevy::math::{Rect, Vec2};
use bevy::prelude::*;
use bevy::window::PrimaryWindow;

/// The design screen the stock menus are laid out on.
pub const DESIGN: Vec2 = Vec2::new(800.0, 600.0);
pub const MIN_ASPECT: f32 = 4.0 / 3.0;
pub const MAX_ASPECT: f32 = 16.0 / 9.0;

/// How a region's numbers are known.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grade {
    /// Measured on the stock Armada II screen (Refit's bench), design pixels.
    Measured,
    /// Read from the original control definitions or shell constructors.
    Executable,
    /// Our arrangement; the stock screen's own value is not measured.
    Arranged,
}

/// A rectangle in design pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Region {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub grade: Grade,
}

impl Region {
    /// The region in a box of `b` logical pixels.
    pub fn px(self, b: Vec2) -> Rect {
        let k = b / DESIGN;
        Rect::new(self.x * k.x, self.y * k.y, (self.x + self.w) * k.x, (self.y + self.h) * k.y)
    }

    /// The region as a design-space rectangle, for the layout tests.
    pub fn rect(self) -> Rect {
        Rect::new(self.x, self.y, self.x + self.w, self.y + self.h)
    }

    /// The same region with another grade of evidence (a part of a measured one).
    pub const fn arranged(self) -> Region {
        Region { grade: Grade::Arranged, ..self }
    }

    /// Whether the region is the whole design screen.
    pub fn is_whole_screen(self) -> bool {
        self.x <= 0.0 && self.y <= 0.0 && self.x + self.w >= DESIGN.x && self.y + self.h >= DESIGN.y
    }
}

/// What the root of a page over a match is filled with. The root is the whole window and lies under the page's box,
/// so this is what shows wherever the box is not: beside it in a wide window, above and below it in a narrow one.
///
/// `picture` is the region the page's mounted picture is drawn in, if the page has one. A picture over the whole
/// design screen is one the original fills its screen with, so nothing of the match is seen while it is up (the menu
/// in a match and its save and load pages: each picture has the size of its game's shell screen, in Armada I,
/// Armada II, Fleet Operations 3 and 4 and Roots; read from data). The window is black there, opaque, and because the
/// black lies under the picture and not beside it, no line of the match shows at the picture's edge at any scale.
/// Every other page is a window over the running match, which stays visible, dimmed: the small dialogs, STA64's own
/// look, and a stock look whose picture is not mounted.
pub fn page_surround(picture: Option<Region>, stock: bool) -> Color {
    match picture {
        Some(region) if region.is_whole_screen() => Color::BLACK,
        _ => Color::srgba(0.0, 0.0, 0.0, if stock { 0.85 } else { 0.55 }),
    }
}

/// The box a screen is laid out in, for a window `avail` logical pixels large (the
/// window's size divided by the UI scale).
pub fn fit_box(avail: Vec2) -> Vec2 {
    if avail.x <= 0.0 || avail.y <= 0.0 {
        return Vec2::ZERO;
    }
    let aspect = (avail.x / avail.y).clamp(MIN_ASPECT, MAX_ASPECT);
    let h = avail.y.min(avail.x / aspect);
    Vec2::new((h * aspect).floor(), h.floor())
}

/// A picture of `aspect` (width over height) fitted inside a box, centred and never stretched:
/// `[left, top, width, height]` as fractions of the box. Bars fill what the picture leaves.
pub fn contain_fit(box_size: Vec2, aspect: f32) -> [f32; 4] {
    if box_size.x <= 0.0 || box_size.y <= 0.0 || aspect <= 0.0 || !aspect.is_finite() {
        return [0.0, 0.0, 1.0, 1.0];
    }
    let wide = aspect / (box_size.x / box_size.y);
    let [w, h] = if wide >= 1.0 { [1.0, 1.0 / wide] } else { [wide, 1.0] };
    [(1.0 - w) / 2.0, (1.0 - h) / 2.0, w, h]
}

pub fn art_box(avail: Vec2) -> Vec2 {
    DESIGN * (avail / DESIGN).min_element()
}

/// The size of the box the stock screens are laid out in, logical px: the window
/// divided by the UI scale, fitted ([`fit_box`]).
#[derive(Resource, Debug, Clone, Copy, PartialEq)]
pub struct StockBox(pub Vec2);

impl Default for StockBox {
    fn default() -> Self {
        StockBox(Vec2::new(1440.0, 1080.0))
    }
}

pub fn track_box(window: Query<&Window, With<PrimaryWindow>>, scale: Option<Res<UiScale>>, mut out: ResMut<StockBox>) {
    let Ok(w) = window.single() else { return };
    let s = scale.map_or(1.0, |s| s.0).max(0.01);
    let want = fit_box(Vec2::new(w.width() / s, w.height() / s));
    if want != Vec2::ZERO && out.0 != want {
        out.0 = want;
    }
}

/// The camera the screens are drawn by, when the host's is not the default.
#[derive(Resource, Debug, Clone, Copy)]
pub struct ScreensCamera(pub Entity);
