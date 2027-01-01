//! The stock HUD's bitmap-font rule for the Armada II engine family: which font file and
//! glyph scale a text role gets at a given HUD width, and how its glyphs are sampled.
//! Pure functions; `SpriteFonts::stock_choice` applies them to the loaded fonts.
//!
//! The rule (grades per item):
//! - Three roles (default, title, big) with a base size each, and four widths ("tiers").
//!   For each tier a role has the font whose size is `floor(base * tier / 800 + 0.5)`,
//!   when that file exists; those are its loaded sizes, in tier order. Read from the
//!   executable, static (the base sizes and tiers); the font file name prefix is read from data.
//! - At an effective width `w` the target size is `floor(base * w / 800 + 0.5)`; the font is
//!   the largest loaded size not above the target, or the smallest when none is. Read from
//!   the executable, static.
//! - A glyph draws at `(sx, sy) * 1600 / tier[i]` times its texels, `(sx, sy)` being the HUD's
//!   own scale per axis against the 1600x1200 space and `i` the font's index in the loaded
//!   list (not the index among all four tiers: a missing size shifts the later ones down).
//!   Measured on two frames of different aspect; the index rule measured on one frame.
//! - The pen advances by the scaled glyph width as it is ([`Pen::Float`]): the sum over a line is not rounded.
//!   Measured on Armada II at two widths between the tiers; at a tier's own width, and in Roots, every advance is
//!   whole by itself. Armada I: STA64 rounds each advance up ([`Pen::RoundedUp`]); not measured.
//! - Glyph texels are sampled nearest only when the chosen size equals the target, linear
//!   otherwise (clamp to edge). Measured in one frame, matching the executable (static).
//! - No drop shadow on HUD readouts. Measured on two frames.
//! - Texels are those of the font's picture, in every rule of the family: where the picture is larger than the
//!   reference size its table counts in, the glyphs are larger than the table's numbers by as much
//!   ([`picture_space`](crate::render::sprite_font::picture_space), also for where they are on the picture). Measured
//!   in Roots at three window sizes; for Armada II, which has the same text routine (static), no installed font shows it.
//!
//! The Fleet Operations engines (profiles `Fo3`, `FleetOps4` and `Fo4`) have their own rule beside it
//! ([`FontRule::Roots`]), the engine's font setup replaced by the install's hook, the same in all three.
//! Read from the executables, static; Roots also seen on screen at three window sizes:
//! - the default role asks for a smaller base size, and an extra, smaller role (a fourth set,
//!   [`StockRole::Small`]) is added; title and big keep the stock base sizes;
//! - a glyph draws at one texel of its picture per physical pixel on both axes, whatever the font's tier. Measured in
//!   Roots: text does not grow with the window beyond the step from one font to the next;
//! - a role font is always sampled linear: under the material `wormhole` at its exact size, under `interface`
//!   at any other, and the hooks filter both ([`FontRule::filters_interface`]).
//!
//! Armada I ([`FontRule::Armada1`]) has no roles, sizes or tiers. It opens one text font (of two files, by
//! a setting) and a font of its own for the typed title of a mission ([`StockRole::MissionTitle`]), which
//! nothing else is drawn in. Glyphs of both draw at the viewport's size over the 640x480 base screen, a
//! continuous factor per axis (the same on both where the HUD keeps its shape). Read from the executable,
//! static; the sampling is the page's declared one.
//!
//! Interim, STA64's rule for a case the original does not have: the effective width `w`
//! (see [`effective_width`]) when the HUD is centred on a window wider than its sheet.

use bevy::prelude::*;

use crate::shared::settings::HudFit;

/// The font file stem prefix of the role sets (`<prefix><size>`, lower case). Read from data.
pub const STOCK_FONT_PREFIX: &str = "fontfinal4_";
/// The widths the engine loads one size of each role for. Read from the executable, static.
pub const STOCK_TIERS: [u32; 4] = [800, 1024, 1280, 1600];
/// The HUD's own coordinate space, whatever a sheet's canvas is. Measured.
pub const STOCK_SPACE: Vec2 = Vec2::new(1600.0, 1200.0);

/// The font file stem prefix of Roots' extra small role set. Read from data.
pub const ROOTS_SMALL_PREFIX: &str = "fontsmall_";

/// Armada I's font file stem: a fixed name the executable opens (read from the executable, static).
pub const ARMADA1_FONT: &str = "font";
/// Its other font, which a game setting picks instead; STA64 has no such setting. Same grade.
pub const ARMADA1_JAGGED_FONT: &str = "font_jag";
/// Armada I's font for the typed title of a mission: a fixed name the executable opens, used by nothing else
/// (read from the executable, static; not seen on screen).
pub const ARMADA1_TITLE_FONT: &str = "title";
/// The width of Armada I's base screen, which its glyph scale is counted from. Same grade.
pub const ARMADA1_BASE_WIDTH: f32 = 640.0;

/// How a line of sprite text advances from glyph to glyph, and where its lines start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pen {
    /// Text without a stock rule: by the exact scaled width, lines wherever their alignment puts them.
    Plain,
    /// Stock HUD text: by the exact scaled width, each line starting on a whole pixel.
    Float,
    /// As [`Float`](Self::Float), with each glyph's advance rounded up to a whole pixel.
    RoundedUp,
}

/// Which engine's font setup a mounted install runs on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FontRule {
    /// The stock Armada II engine's setup.
    Stock,
    /// The Fleet Operations hooks' (Roots' among them), which replaces it (see the module doc).
    Roots,
    /// Armada I's text font and its title font (see the module doc).
    Armada1,
}

impl FontRule {
    /// The rule of a game profile; `None` for STA64's own, whose text has no original to follow.
    pub const fn of(profile: sta_content::Profile) -> Option<FontRule> {
        use sta_content::Profile;
        match profile {
            Profile::Sta1Classic => Some(FontRule::Armada1),
            Profile::Sta2Classic => Some(FontRule::Stock),
            Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => Some(FontRule::Roots),
            Profile::Native => None,
        }
    }

    /// Whether the engine this rule belongs to opens the font file `stem` (lower case). Armada I names
    /// its three files; the others open every size a role finds.
    pub fn opens(self, stem: &str) -> bool {
        match self {
            FontRule::Armada1 => stem == ARMADA1_FONT || stem == ARMADA1_JAGGED_FONT || stem == ARMADA1_TITLE_FONT,
            FontRule::Stock | FontRule::Roots => true,
        }
    }

    /// The font file (a stem, lower case) this rule opens besides the `font*` files, and draws only the
    /// texts of one role in; `None` where the engine has none. Armada I: its title font.
    pub const fn own_file(self) -> Option<&'static str> {
        match self {
            FontRule::Armada1 => Some(ARMADA1_TITLE_FONT),
            FontRule::Stock | FontRule::Roots => None,
        }
    }

    /// How this rule's texts advance (see the module doc).
    pub const fn pen(self) -> Pen {
        match self {
            FontRule::Stock | FontRule::Roots => Pen::Float,
            FontRule::Armada1 => Pen::RoundedUp,
        }
    }

    /// Armada I's font files for `role`, the first that is there counts: a mission's typed title has a
    /// font of its own (read from the executable, static), every other text the text font. The fallback
    /// to the text font where an install lacks the title font is STA64's own.
    pub const fn armada1_fonts(role: StockRole) -> &'static [&'static str] {
        match role {
            StockRole::MissionTitle => &[ARMADA1_TITLE_FONT, ARMADA1_FONT],
            StockRole::Default | StockRole::Title | StockRole::Big | StockRole::Small => &[ARMADA1_FONT],
        }
    }

    /// The base size a role asks for; `None` when the rule has no such role. Read from the
    /// executable, static (Roots' default and small bases; the rest as stock).
    pub const fn base(self, role: StockRole) -> Option<u32> {
        match (self, role) {
            (Self::Stock, StockRole::Default) => Some(10),
            (Self::Roots, StockRole::Default) => Some(9),
            (Self::Roots, StockRole::Small) => Some(5),
            (Self::Stock, StockRole::Small) | (Self::Armada1, _) => None,
            (_, StockRole::Title | StockRole::MissionTitle) => Some(15),
            (_, StockRole::Big) => Some(24),
        }
    }

    /// The font file stem prefix of a role's set. Read from data.
    pub const fn prefix(self, role: StockRole) -> &'static str {
        match role {
            StockRole::Small => ROOTS_SMALL_PREFIX,
            _ => STOCK_FONT_PREFIX,
        }
    }

    /// Whether the engine filters what is drawn under its built-in `interface` material: the Fleet Operations hooks
    /// switch that on (read from the hooks, static; seen on interface art in a frame of Roots).
    pub const fn filters_interface(self) -> bool {
        match self {
            Self::Roots => true,
            Self::Stock | Self::Armada1 => false,
        }
    }

    /// Whether the engine draws a font by the size of its picture rather than by its table's numbers, which differ
    /// where a mod ships a finer picture (see the module doc). Not measured for Armada I, which keeps the numbers.
    pub const fn draws_picture_texels(self) -> bool {
        match self {
            Self::Stock | Self::Roots => true,
            Self::Armada1 => false,
        }
    }

    /// Whether `stem` (lower case) belongs to one of this rule's role sets.
    pub fn is_role_set(self, stem: &str) -> bool {
        stem.starts_with(STOCK_FONT_PREFIX) || (self == Self::Roots && stem.starts_with(ROOTS_SMALL_PREFIX))
    }
}

/// A font role of the original's text: which base size it asks for. The caller picks it by
/// what the text is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum StockRole {
    /// Readouts, labels, button labels, tooltips, selection names.
    #[default]
    Default,
    /// Notices and headers.
    Title,
    /// The typed title of a mission. The Armada II family draws it as [`Title`](Self::Title) (read from the
    /// executable, static); Armada I has a font file of its own for it.
    MissionTitle,
    /// Only reached through text markup.
    Big,
    /// The Fleet Operations hooks' extra, smaller role; the stock rule has none. Its one text is the ship's name
    /// on each icon of a selected group (read from the executable, static).
    Small,
}

/// How a font's glyph texels are sampled.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum GlyphFilter {
    #[default]
    Nearest,
    Linear,
}

/// `floor(base * w / 800 + 0.5)`.
pub fn size_at(base: u32, w: f32) -> u32 {
    (f64::from(base) * f64::from(w.max(0.0)) / 800.0 + 0.5).floor() as u32
}

/// The sizes a role has loaded, with the tier each stands at: its index in this list picks
/// the tier. `has(size)` says whether the font file of that size exists.
pub fn loaded_sizes(rule: FontRule, role: StockRole, has: &dyn Fn(u32) -> bool) -> Vec<(u32, u32)> {
    let mut out: Vec<(u32, u32)> = Vec::new();
    let Some(base) = rule.base(role) else { return out };
    for tier in STOCK_TIERS {
        let n = size_at(base, tier as f32);
        if n > 0 && has(n) && !out.iter().any(|(s, _)| *s == n) {
            // The tier is that of the index in the loaded list, not of the width it came from.
            out.push((n, STOCK_TIERS[out.len()]));
        }
    }
    out
}

/// What the rule picked for a role at an effective width.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StockChoice {
    pub size: u32,
    pub tier: u32,
    pub target: u32,
    pub filter: GlyphFilter,
}

/// The font size, tier and filter for `role` at effective width `w` (physical px).
/// `None` when the role has no loaded size.
pub fn choose(rule: FontRule, role: StockRole, w: f32, has: &dyn Fn(u32) -> bool) -> Option<StockChoice> {
    let loaded = loaded_sizes(rule, role, has);
    let target = size_at(rule.base(role)?, w);
    let (size, tier) = loaded
        .iter()
        .copied()
        .rfind(|(s, _)| *s <= target)
        .or_else(|| loaded.first().copied())?;
    let filter = match rule {
        FontRule::Stock | FontRule::Armada1 if size == target => GlyphFilter::Nearest,
        // Roots: at every size (read from the hooks, static).
        FontRule::Stock | FontRule::Armada1 | FontRule::Roots => GlyphFilter::Linear,
    };
    Some(StockChoice { size, tier, target, filter })
}

/// The width in physical px the size choice uses. With the Centred fit the HUD canvas's
/// width (STA64's rule for a case the original does not have: the original draws on a
/// window of the sheet's aspect, where canvas and window coincide); with the Stretched fit
/// the window's width, which is the original's rule.
pub fn effective_width(fit: HudFit, canvas_w: f32, window_w: f32) -> f32 {
    match fit {
        HudFit::Centred => canvas_w,
        HudFit::Stretched => window_w,
    }
}

/// The glyph scale per axis (physical px per texel of the font's picture) for a font of tier `tier`. Stock: the HUD canvas's own
/// scale against the 1600x1200 space times `1600 / tier`, `canvas` being the HUD rectangle's
/// size in physical px. Roots: one texel per physical pixel, whatever the tier. Armada I: the canvas
/// against its base screen. `sheet` is the layout file's own canvas: the space has its shape, so a sheet that is
/// not 4:3 gets even glyphs wherever the HUD keeps the sheet's shape (STA64's rule; every original sheet is 4:3).
pub fn glyph_scale(rule: FontRule, tier: u32, canvas: Vec2, sheet: Vec2) -> Vec2 {
    let over = |width: f32| canvas / Vec2::new(width, width * sheet.y / sheet.x);
    match rule {
        FontRule::Stock => over(STOCK_SPACE.x) * (STOCK_SPACE.x / tier as f32),
        FontRule::Roots => Vec2::ONE,
        FontRule::Armada1 => over(ARMADA1_BASE_WIDTH),
    }
}

/// Horizontal alignment of a stock text's line box in its rectangle.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HAlign {
    #[default]
    Left,
    Centre,
}

/// Vertical alignment of a stock text's line box in its rectangle. (`Bottom` is part of the
/// rule; no element uses it yet.)
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VAlign {
    #[default]
    Top,
    Centre,
    Bottom,
}

/// How a stock text sits in its layout rectangle (`rect`: width and height in the HUD's
/// layout units, before the UI scale). Per element, with its grade:
/// - unit name and class lines and the numbers beside the info panel's bars: left and
///   vertically centred; measured at one window size, justification read from the
///   executable, static;
/// - resource readouts: centred both ways; measured at three sizes, justification read from
///   the executable, static;
/// - Armada I's crew label: centred both ways; measured on two race HUDs at one size;
/// - objectives text: top left; measured at one size (not wired here).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StockPlace {
    pub h: HAlign,
    pub v: VAlign,
    pub rect: Vec2,
}

/// The offset of a text block (`text`: its width and its height, lines times the font's
/// frame height times the glyph scale, no leading, in physical px) from the top left of its
/// rectangle, in physical px at `px` physical px per layout unit. The rectangle's effective
/// size is its width and height minus one layout unit (the fits at the measured sizes agree
/// with it; read from the executable, static); a block larger than the
/// rectangle gets a negative offset and is neither clipped nor wrapped. Not snapped: see
/// [`snap`].
pub fn place_offset(place: &StockPlace, text: Vec2, px: f32) -> Vec2 {
    let room = (place.rect - Vec2::ONE) * px;
    let x = match place.h {
        HAlign::Left => 0.0,
        HAlign::Centre => (room.x - text.x) / 2.0,
    };
    let y = match place.v {
        VAlign::Top => 0.0,
        VAlign::Centre => (room.y - text.y) / 2.0,
        VAlign::Bottom => room.y - text.y,
    };
    Vec2::new(x, y)
}

/// A text origin on the whole physical pixel grid, halves rounding up. Grade: read from the
/// executable, static; the fits on native frames agree with it (not a separate measurement).
pub fn snap(v: Vec2) -> Vec2 {
    Vec2::new((v.x + 0.5).floor(), (v.y + 0.5).floor())
}

/// The HUD the stock text is drawn in, in the HUD's layout units (before the UI scale): set by the stock HUD while it is
/// shown, absent otherwise (then stock text keeps the plain path).
#[derive(Resource, Default, Clone, Copy, Debug, PartialEq)]
pub struct StockTextCanvas(pub Option<StockCanvas>);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StockCanvas {
    /// The HUD rectangle's size (the sheet's canvas as placed).
    pub hud: Vec2,
    /// The window's size in the same units.
    pub window: Vec2,
    /// The layout file's own canvas (positive).
    pub sheet: Vec2,
    pub fit: HudFit,
}

impl StockCanvas {
    /// Effective width in physical px at `px` physical px per layout unit.
    pub fn width(&self, px: f32) -> f32 {
        effective_width(self.fit, self.hud.x * px, self.window.x * px)
    }

    /// The HUD rectangle's top left in the window's layout units: centred on the window with the
    /// Centred fit (the origin snaps to whole units, as the HUD's own layout does), the window's
    /// corner with the Stretched fit.
    pub fn origin(&self) -> Vec2 {
        match self.fit {
            HudFit::Centred => ((self.window - self.hud) / 2.0).round().max(Vec2::ZERO),
            HudFit::Stretched => Vec2::ZERO,
        }
    }

    /// The HUD rectangle in physical px.
    pub fn physical(&self, px: f32) -> Vec2 {
        self.hud * px
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An authored set: a font exists for every size except the listed ones.
    fn has_all_but(missing: &'static [u32]) -> impl Fn(u32) -> bool {
        move |n| !missing.contains(&n)
    }

    #[test]
    fn sizes_come_from_the_tiers_and_the_missing_one_shifts_the_index() {
        let all = |_: u32| true;
        assert_eq!(loaded_sizes(FontRule::Stock, StockRole::Default, &all), vec![(10, 800), (13, 1024), (16, 1280), (20, 1600)]);
        // With the top title size left out, the largest stands at the third tier, not the fourth.
        let no30 = has_all_but(&[30]);
        assert_eq!(loaded_sizes(FontRule::Stock, StockRole::Title, &no30), vec![(15, 800), (19, 1024), (24, 1280)]);
        // A missing size in the middle shifts the later ones down.
        let no13 = has_all_but(&[13]);
        assert_eq!(loaded_sizes(FontRule::Stock, StockRole::Default, &no13), vec![(10, 800), (16, 1024), (20, 1280)]);
        let none = |_: u32| false;
        assert!(loaded_sizes(FontRule::Stock, StockRole::Big, &none).is_empty());
        assert_eq!(choose(FontRule::Stock, StockRole::Big, 1600.0, &none), None);
    }

    #[test]
    fn target_is_the_rounded_size_and_choice_the_largest_not_above() {
        let all = |_: u32| true;
        let want = [(800.0, 10, 10), (1024.0, 13, 13), (1280.0, 16, 16), (1600.0, 20, 20), (1920.0, 24, 20), (3440.0, 43, 20), (640.0, 8, 10), (1152.0, 14, 13)];
        for (w, target, size) in want {
            let c = choose(FontRule::Stock, StockRole::Default, w, &all).unwrap();
            assert_eq!((c.target, c.size), (target, size), "width {w}");
        }
    }

    #[test]
    fn filter_is_nearest_only_when_the_size_is_the_target() {
        let all = |_: u32| true;
        let f = |w| choose(FontRule::Stock, StockRole::Default, w, &all).unwrap().filter;
        assert_eq!(f(800.0), GlyphFilter::Nearest);
        assert_eq!(f(1280.0), GlyphFilter::Nearest);
        assert_eq!(f(1600.0), GlyphFilter::Nearest);
        assert_eq!(f(1152.0), GlyphFilter::Linear);
        assert_eq!(f(1920.0), GlyphFilter::Linear);
    }

    /// The rule on a 1600x1200 canvas with authored sets: the default role draws 1:1 and
    /// nearest; a title set with its top size left out draws its largest at the third tier's
    /// scale and linear.
    #[test]
    fn the_measured_square_frame_with_authored_sets() {
        let canvas = Vec2::new(1600.0, 1200.0);
        let all = |_: u32| true;
        let d = choose(FontRule::Stock, StockRole::Default, 1600.0, &all).unwrap();
        assert_eq!((d.size, d.filter, glyph_scale(FontRule::Stock, d.tier, canvas, STOCK_SPACE)), (20, GlyphFilter::Nearest, Vec2::ONE));
        let no30 = has_all_but(&[30]);
        let t = choose(FontRule::Stock, StockRole::Title, 1600.0, &no30).unwrap();
        assert_eq!((t.size, t.target, t.filter, glyph_scale(FontRule::Stock, t.tier, canvas, STOCK_SPACE)), (24, 30, GlyphFilter::Linear, Vec2::splat(1.25)));
    }

    /// A stretched 1280x720 canvas: the second axis scales on its own.
    #[test]
    fn the_measured_wide_frame_with_authored_sets() {
        let (w, h) = (1280.0, 720.0);
        let all = |_: u32| true;
        let w_eff = effective_width(HudFit::Stretched, w, w);
        let c = choose(FontRule::Stock, StockRole::Default, w_eff, &all).unwrap();
        assert_eq!((c.size, c.filter), (16, GlyphFilter::Nearest));
        let s = glyph_scale(FontRule::Stock, c.tier, Vec2::new(w, h), STOCK_SPACE);
        assert!((s.x - 1.0).abs() < 1e-6 && (s.y - 0.75).abs() < 1e-6, "{s:?}");
    }

    /// Armada I opens its two text fonts and its title font and no other; only a mission's typed title asks
    /// for the title font, with the text font behind it. The other rules have no such file, and give that
    /// title their title role's sizes.
    #[test]
    fn armada_one_keeps_a_font_file_for_mission_titles() {
        use FontRule::{Armada1, Roots, Stock};
        for (stem, opened) in [("font", true), ("font_jag", true), ("title", true), ("fontfinal4_10", false), ("titles", false)] {
            assert_eq!(Armada1.opens(stem), opened, "{stem}");
            assert!(Stock.opens(stem) && Roots.opens(stem));
        }
        assert_eq!((Armada1.own_file(), Stock.own_file(), Roots.own_file()), (Some(ARMADA1_TITLE_FONT), None, None));
        assert_eq!(FontRule::armada1_fonts(StockRole::MissionTitle), [ARMADA1_TITLE_FONT, ARMADA1_FONT]);
        for role in [StockRole::Default, StockRole::Title, StockRole::Big, StockRole::Small] {
            assert_eq!(FontRule::armada1_fonts(role), [ARMADA1_FONT], "{role:?}");
        }
        let all = |_: u32| true;
        for rule in [Stock, Roots] {
            assert_eq!(rule.base(StockRole::MissionTitle), rule.base(StockRole::Title));
            assert_eq!(choose(rule, StockRole::MissionTitle, 1280.0, &all), choose(rule, StockRole::Title, 1280.0, &all));
        }
        assert_eq!(Armada1.base(StockRole::MissionTitle), None);
    }

    /// Roots' rule beside the stock one: other base sizes and an extra role, title and big
    /// as stock, a texel per physical pixel, and linear sampling throughout.
    #[test]
    fn the_roots_rule_differs_from_the_stock_one() {
        let all = |_: u32| true;
        use FontRule::{Roots, Stock};
        assert_eq!(loaded_sizes(Roots, StockRole::Default, &all), vec![(9, 800), (12, 1024), (14, 1280), (18, 1600)]);
        assert_eq!(loaded_sizes(Roots, StockRole::Small, &all), vec![(5, 800), (6, 1024), (8, 1280), (10, 1600)]);
        assert_eq!(loaded_sizes(Stock, StockRole::Small, &all), vec![]);
        assert_eq!(choose(Stock, StockRole::Small, 1600.0, &all), None);
        for role in [StockRole::Title, StockRole::Big] {
            assert_eq!(Roots.base(role), Stock.base(role));
            assert_eq!(loaded_sizes(Roots, role, &all), loaded_sizes(Stock, role, &all));
        }
        assert_ne!(Roots.base(StockRole::Default), Stock.base(StockRole::Default));
        assert_eq!(Roots.prefix(StockRole::Small), ROOTS_SMALL_PREFIX);
        assert_eq!(Roots.prefix(StockRole::Default), STOCK_FONT_PREFIX);
        assert!(Roots.is_role_set("fontsmall_8") && !Stock.is_role_set("fontsmall_8") && Stock.is_role_set("fontfinal4_9"));

        // 1600 wide: the target is the top size, drawn linear (the stock rule draws it nearest);
        // 1920 wide: the target 22 is past the top size 18, drawn linear too.
        let at = |w| choose(Roots, StockRole::Default, w, &all).unwrap();
        assert_eq!((at(1600.0).size, at(1600.0).filter), (18, GlyphFilter::Linear));
        assert_eq!((at(1920.0).size, at(1920.0).target, at(1920.0).filter), (18, 22, GlyphFilter::Linear));
        assert_eq!(choose(Stock, StockRole::Default, 1600.0, &all).unwrap().filter, GlyphFilter::Nearest);

        // The scale is 1 on both axes on any canvas and at every tier; the stock one is not.
        for canvas in [Vec2::new(1600.0, 1200.0), Vec2::new(1280.0, 720.0), Vec2::new(1920.0, 1440.0)] {
            for w in [800.0, 1024.0, 1280.0, 1600.0] {
                let c = choose(Roots, StockRole::Default, w, &all).unwrap();
                assert_eq!(glyph_scale(Roots, c.tier, canvas, STOCK_SPACE), Vec2::ONE);
            }
        }
        let c = choose(Stock, StockRole::Default, 1280.0, &all).unwrap();
        assert_ne!(glyph_scale(Stock, c.tier, Vec2::new(1280.0, 720.0), STOCK_SPACE), Vec2::ONE);
    }

    /// Each game profile has one rule, and the three Fleet Operations engines share theirs.
    #[test]
    fn every_profile_names_its_font_rule() {
        use sta_content::Profile;
        assert_eq!(FontRule::of(Profile::Sta1Classic), Some(FontRule::Armada1));
        assert_eq!(FontRule::of(Profile::Sta2Classic), Some(FontRule::Stock));
        for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            assert_eq!(FontRule::of(profile), Some(FontRule::Roots), "{profile:?}");
        }
        assert_eq!(FontRule::of(Profile::Native), None);
        assert!(FontRule::Armada1.opens("font") && FontRule::Armada1.opens("font_jag") && !FontRule::Armada1.opens("fontsmall"));
        assert!(FontRule::Stock.opens("fontsmall") && FontRule::Roots.opens("fontsmall"));
    }

    /// A sheet that is not 4:3 on a HUD of its own shape: the glyphs scale evenly.
    #[test]
    fn a_wide_sheet_keeps_its_glyphs_even() {
        let sheet = Vec2::new(1600.0, 900.0);
        assert_eq!(glyph_scale(FontRule::Stock, 1600, sheet, sheet), Vec2::ONE);
        assert_eq!(glyph_scale(FontRule::Stock, 1600, sheet * 0.5, sheet), Vec2::splat(0.5));
        // Stretched over a window of another shape it follows the window, as a 4:3 sheet does.
        assert_eq!(glyph_scale(FontRule::Stock, 1600, Vec2::new(1600.0, 1800.0), sheet), Vec2::new(1.0, 2.0));
    }

    /// Armada I: one continuous factor over its base screen, with no whole multiples.
    #[test]
    fn armada_one_scales_continuously_from_its_base_screen() {
        let sheet = Vec2::new(640.0, 480.0);
        let at = |w, h| glyph_scale(FontRule::Armada1, 1600, Vec2::new(w, h), sheet);
        assert_eq!(at(640.0, 480.0), Vec2::ONE);
        assert_eq!(at(1440.0, 1080.0), Vec2::splat(2.25));
        assert_eq!(at(1280.0, 720.0), Vec2::new(2.0, 1.5));
    }

    #[test]
    fn centred_width_is_the_canvas_not_the_window() {
        // 3440x1440 centred on a 4:3 sheet: the canvas is 1920 wide (scale 1.2 over 1600x1200).
        let canvas = Vec2::new(1920.0, 1440.0);
        assert_eq!(effective_width(HudFit::Centred, canvas.x, 3440.0), 1920.0);
        // 1920x1080: the canvas is 1440 wide.
        let canvas = Vec2::new(1440.0, 1080.0);
        assert_eq!(effective_width(HudFit::Centred, canvas.x, 1920.0), 1440.0);
        // Stretched: the window.
        assert_eq!(effective_width(HudFit::Stretched, canvas.x, 1920.0), 1920.0);
        let all = |_: u32| true;
        // The same two windows through the choice: size 24 target at 1920, 18 at 1440.
        assert_eq!(choose(FontRule::Stock, StockRole::Default, 1920.0, &all).unwrap().target, 24);
        assert_eq!(choose(FontRule::Stock, StockRole::Default, 1440.0, &all).unwrap().target, 18);
        let c = StockCanvas { hud: Vec2::new(1600.0, 1200.0), window: Vec2::new(2752.0, 1152.0), sheet: STOCK_SPACE, fit: HudFit::Centred };
        assert!((c.width(0.9) - 1440.0).abs() < 1e-2);
    }

    #[test]
    fn a_taller_line_box_is_centred_with_a_negative_offset_and_snapped() {
        // Authored: a 22-unit-high slot, a font of 14-unit frame height at twice the scale.
        let place = StockPlace { h: HAlign::Left, v: VAlign::Centre, rect: Vec2::new(330.0, 22.0) };
        let block = Vec2::new(100.0, 28.0);
        // Height minus one: (21 - 28) / 2.
        assert_eq!(place_offset(&place, block, 1.0), Vec2::new(0.0, -3.5));
        assert_eq!(snap(place_offset(&place, block, 1.0)), Vec2::new(0.0, -3.0));
        // At 1.5 physical px per unit: (31.5 - 42) / 2 with a block of 42 px.
        assert_eq!(place_offset(&place, Vec2::new(100.0, 42.0), 1.5).y, -5.25);
        assert_eq!(snap(Vec2::new(2.5, -2.5)), Vec2::new(3.0, -2.0));
    }

    #[test]
    fn centred_pens_use_the_width_minus_one() {
        let place = StockPlace { h: HAlign::Centre, v: VAlign::Centre, rect: Vec2::new(110.0, 28.0) };
        // A 29-high line in a 28-high slot; a 40-wide run in a 110-wide one: (109 - 40) / 2.
        let o = place_offset(&place, Vec2::new(40.0, 29.0), 1.0);
        assert_eq!(o, Vec2::new(34.5, -1.0));
        // Top-left and bottom alignment.
        let top = StockPlace { h: HAlign::Left, v: VAlign::Top, rect: Vec2::new(50.0, 20.0) };
        assert_eq!(place_offset(&top, Vec2::new(10.0, 29.0), 1.0), Vec2::ZERO);
        let bottom = StockPlace { v: VAlign::Bottom, ..top };
        assert_eq!(place_offset(&bottom, Vec2::new(10.0, 14.0), 1.0).y, 5.0);
    }
}
