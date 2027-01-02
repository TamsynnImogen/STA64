//! The games' own sprite fonts (UI-12): `Sprites/Font*.spr`, resolved through the
//! mod chain, drawn as one image node per glyph. UI-03's baked TTF stays for STA64's
//! own screens and is the fallback wherever the mounted mod has no font.
//!
//! **File format** (as the original Tooltip Lab and Refit read it). A font `.spr` is a
//! table with a `@referenceWidth`/`@referenceHeight` (the texel space of the numbers;
//! where a file has none, the texture's size stands in) and one or more
//! `page<a,b,c>` lines: `pagea<TAB>texture<TAB>..<TAB>glyph height<TAB>@anim=<uv><TAB>@anim=<w>`.
//! Each page names two animation strips (`@animation <id>` ... `@keyframes`, one line per
//! glyph): `<id>_uv` holds each glyph's top left corner `x y`, `<id>_w` its width. Pages
//! continue one another: page a holds codes 0x20.., page b the codes after page a's last
//! entry, and so on. Each page has its own reference size: the one declared last above
//! its `page` line, as for any sprite (a font's pages differ in it where their
//! textures differ in size; read from data). The byte -> glyph table is therefore the strips themselves; it
//! differs per mod (Roots has one page per font on a 1024 wide sheet, the Classic mod
//! three on 256 wide ones) and holds the single-byte glyphs the game draws as pictures
//! (resource symbols at 0x80 and up) like any other code. Text is Windows-1252.
//!
//! **Armada I's form** (`Sprites/font.spr`, `font_jag.spr`, read from data) is the same two
//! strips with three differences: one `@reference=<n>` for both axes, `#` label lines
//! between the strip's runs of glyphs, and a single `char<TAB>texture<TAB>0<TAB>0<TAB>0<TAB>height<TAB>@anim=..<TAB>@anim=..`
//! line in place of the `page` lines. [`SpriteFont::parse`] takes either by content.
//! The pen advances by the strip width plus one texel (the engine adds a constant 1.0
//! per character; read from the executable, static; the sheets leave that column between
//! cells), so [`SpriteFont::spacing`] is 1 for this form and 0 for the other. The line
//! pitch is the glyph height, with nothing added.
//!
//! [`SpriteFont::parse`] and [`SpriteFont::layout`] are pure; [`SpriteFontPlugin`]
//! loads every font of the mounted install into [`SpriteFonts`] and turns each
//! [`SpriteText`] into glyph nodes, or into a plain `Text` when there is no font.

use std::collections::{BTreeMap, BTreeSet};

use bevy::asset::RenderAssetUsages;
use bevy::image::{Image, ImageSampler};
use bevy::picking::Pickable;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::ui::UiScale;
use bevy::window::PrimaryWindow;
use sta_vfs::Vfs;

use crate::shared::mounted::Mounted;

pub use crate::render::stock_font::GlyphFilter;
use crate::render::stock_font::{FontRule, HAlign, Pen, ROOTS_SMALL_PREFIX, StockChoice, StockPlace, StockRole, StockTextCanvas, VAlign, place_offset, snap};

/// Plain text's whole multiple may draw at most this share smaller than asked (15% below).
/// Where no font and multiple of the mod fits both bounds, plain text is not crisp: it is
/// drawn at exactly the requested size, as before.
pub const PLAIN_MIN_SHARE: f32 = 0.85;
/// ... and at most this share larger (15% above). That keeps a label near the size its box was
/// laid out for whichever font is taken; a box sized for the label's own text still grows or
/// shrinks with the font's glyph widths, which differ between the mod's fonts.
pub const PLAIN_MAX_SHARE: f32 = 1.15;

/// One glyph of a page: its top left corner and width, in the page's reference texels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlyphEntry {
    pub x: f32,
    pub y: f32,
    pub w: f32,
}

/// One texture of a font and the glyphs on it.
#[derive(Clone, Debug, PartialEq)]
pub struct Page {
    /// Texture name, no extension.
    pub texture: String,
    /// Glyph height in texels.
    pub height: f32,
    /// The glyphs of this page, in code order.
    pub glyphs: Vec<GlyphEntry>,
    /// The `@tmaterial=` the file declares before this page line (lower case), if any.
    pub material: Option<String>,
    /// The texel space of this page's glyph numbers: the `@referenceWidth`/`@referenceHeight`
    /// (or Armada I's single `@reference=`) declared last above its page line, per axis, as
    /// the sprite tables set it for any sprite. `None` when the file declares none above
    /// the line: the texture's own size stands in. A font's pages differ where their
    /// textures do (read from data).
    pub reference: Option<[f32; 2]>,
}

/// How a page's declared material samples it: `wormhole`, `default` and `alpha` filter
/// linearly, `interface`, `font` and `nofilter` (and no declaration, and any other name)
/// sample nearest; where the mounted engine filters `interface` ([`FontRule::filters_interface`]), so does
/// that one. Grade: read from data (the key), the materials' meaning read from the
/// executable, static; the engine can override it per font (see `stock_font`).
pub fn material_filter(material: Option<&str>, rule: Option<FontRule>) -> GlyphFilter {
    match material {
        Some("interface") if rule.is_some_and(FontRule::filters_interface) => GlyphFilter::Linear,
        Some("wormhole" | "default" | "alpha") => GlyphFilter::Linear,
        _ => GlyphFilter::Nearest,
    }
}

/// A parsed font file.
#[derive(Clone, Debug, PartialEq)]
pub struct SpriteFont {
    /// File stem as the VFS reports it (lower case), e.g. `fontsmall`.
    pub name: String,
    /// Texels the pen advances past each glyph beyond its strip width. Armada I's `char`
    /// form: the engine adds a constant 1.0 per drawn character to the glyph's width (read
    /// from the executable, static), which is the one column the sheets leave between
    /// cells. Armada II's `page` form: 0, its strip widths already are the advances.
    pub spacing: f32,
    pub pages: Vec<Page>,
    /// Codes whose cell on the page holds no ink although the table gives it a width: a
    /// letter the font's artist left out (see [`SpriteFont::mark_blank`]). Found from the
    /// page pixels when the font is loaded; empty for a font that was only parsed.
    pub blank: BTreeSet<u8>,
}

/// Where a code lives: page, index in the page.
pub const FIRST_CODE: u8 = 0x20;

impl SpriteFont {
    /// Read one font file. `None` when it holds no page with a glyph strip.
    pub fn parse(name: &str, text: &str) -> Option<SpriteFont> {
        let lines: Vec<&str> = text.lines().map(|l| l.trim_end_matches('\r')).collect();
        let mut pages = Vec::new();
        for (line_no, l) in lines.iter().enumerate().filter(|(_, l)| is_page_line(l)) {
            // The reference size in force at a page line is the last declaration above it,
            // per axis. Armada II's form sets `@referenceWidth`/`@referenceHeight`; Armada
            // I's sets one `@reference=<n>` for both axes.
            let num = |key: &str| {
                lines[..line_no]
                    .iter()
                    .rev()
                    .find_map(|l| l.strip_prefix(key))
                    .and_then(|v| v.split('#').next()?.trim().parse::<f32>().ok())
            };
            let reference = num("@referenceWidth=")
                .zip(num("@referenceHeight="))
                .map(|(w, h)| [w, h])
                .or_else(|| num("@reference=").map(|n| [n, n]));
            // The material in force at a page line is the last declaration above it.
            let material = lines[..line_no].iter().rev().find_map(|m| {
                let v = m.strip_prefix("@tmaterial=")?;
                Some(v.split('#').next().unwrap_or("").trim().to_ascii_lowercase())
            });
            let f: Vec<&str> = l.split('\t').collect();
            let texture = f.get(1).map(|s| s.trim()).unwrap_or("");
            // The glyph height is the last plain number before the `@anim=` fields (Roots'
            // files have an empty column before the numbers, the Classic mod's do not).
            let height = f
                .iter()
                .skip(2)
                .take_while(|s| !s.trim().starts_with("@anim="))
                .filter_map(|s| s.trim().parse::<f32>().ok())
                .last()
                .unwrap_or(0.0);
            let anims: Vec<&str> = f
                .iter()
                .filter_map(|s| s.trim().strip_prefix("@anim="))
                .collect();
            let strip_of = |suffix: &str| anims.iter().copied().find(|a| a.ends_with(suffix));
            let (Some(uv_id), Some(w_id)) = (strip_of("_uv"), strip_of("_w")) else {
                continue;
            };
            let a1 = is_char_line(l);
            let mut uv = strip(&lines, uv_id);
            let mut w = strip(&lines, w_id);
            // Armada I's strips run one corner past the last width (one corner more
            // than widths); a corner with no width cannot be drawn and is dropped. Fewer corners
            // than widths is a damaged table.
            if a1 && uv.len() == w.len() + 1 && !w.is_empty() {
                uv.truncate(w.len());
            }
            // The Fleet Operations family's smallest font names fewer widths than corners and is drawn by its
            // engines all the same; the last width stands for the missing ones (that it is the last is STA64's own).
            if !a1 && w.len() < uv.len() && let Some(last) = w.last().cloned() {
                w.resize(uv.len(), last);
            }
            if texture.is_empty() || height <= 0.0 || uv.is_empty() || uv.len() != w.len() {
                continue;
            }
            // The Armada II form's widths count as whole numbers (measured in Roots: a space written with a fraction).
            let whole = |w: f32| if a1 { w } else { w.trunc() };
            let glyphs = uv
                .iter()
                .zip(&w)
                .filter_map(|(uv, w)| {
                    Some(GlyphEntry {
                        x: *uv.first()?,
                        y: *uv.get(1)?,
                        w: whole(*w.first()?),
                    })
                })
                .collect::<Vec<_>>();
            if glyphs.len() != uv.len() {
                continue;
            }
            pages.push(Page {
                texture: texture.to_owned(),
                height,
                glyphs,
                material,
                reference,
            });
        }
        let spacing = if lines.iter().any(|l| is_char_line(l)) { 1.0 } else { 0.0 };
        (!pages.is_empty()).then(|| SpriteFont {
            name: name.to_owned(),
            spacing,
            pages,
            blank: BTreeSet::new(),
        })
    }

    /// Glyph height in texels (the first page's; pages of one font share it).
    pub fn height(&self) -> f32 {
        self.pages.first().map_or(0.0, |p| p.height)
    }

    /// The glyph for a byte: its page index and entry. `None` below 0x20 or past the table.
    pub fn glyph(&self, code: u8) -> Option<(usize, GlyphEntry)> {
        let mut i = usize::from(code.checked_sub(FIRST_CODE)?);
        for (p, page) in self.pages.iter().enumerate() {
            if i < page.glyphs.len() {
                return Some((p, page.glyphs[i]));
            }
            i -= page.glyphs.len();
        }
        None
    }

    /// Whether the font cannot draw `ch`: it is not a Windows-1252 character, or the
    /// table has no drawable glyph for its byte, so `layout` would show `?` (ADR 0007 T4),
    /// or it is a letter whose cell is empty ([`blank`](Self::blank)), so `layout` would leave a gap.
    /// A real `?`, `\n`, control characters and white space are not "lacking".
    pub fn lacks(&self, ch: char) -> bool {
        if ch == '?' || (ch as u32) < 0x20 {
            return false;
        }
        let code = windows_1252(ch);
        code == b'?' || self.glyph(code).is_none_or(|(_, g)| g.w <= 0.0) || self.blank.contains(&code)
    }

    /// The reference size of `page`'s glyph numbers (see [`Page::reference`]).
    pub fn reference(&self, page: usize) -> Option<[f32; 2]> {
        self.pages.get(page).and_then(|p| p.reference)
    }

    /// Give every page the reference size `reference` (a font built in a test).
    #[cfg(test)]
    pub(crate) fn set_reference(&mut self, reference: Option<[f32; 2]>) {
        for p in &mut self.pages {
            p.reference = reference;
        }
    }

    /// Record the letters of `page` whose cell holds no glyph in the page's pixels (`tex`,
    /// `rgba`): no ink, or a single pixel fainter than [`STRAY_LIGHT`], although the table
    /// gives them a width. The stock fonts keep a narrow empty cell for each letter they
    /// were not drawn with (several accented and Nordic ones), in the largest size with a
    /// faint stray pixel in it (read from data): drawn as it is, the word shows a gap. Such
    /// a letter counts as one the font [`lacks`](Self::lacks) and is borrowed from another
    /// font. Everything else that is empty is taken as meant: a sign that is no letter (`$`
    /// is a spacer in some mods' fonts), and a code `pictures` names, which the font uses
    /// for a picture and may leave out in one size.
    pub fn mark_blank(&mut self, page: usize, tex: UVec2, rgba: &[u8], pictures: &GlyphWords) {
        let Some(p) = self.pages.get(page) else { return };
        let mut found = Vec::new();
        for code in FIRST_CODE..=255u8 {
            let Some((gp, g)) = self.glyph(code) else { continue };
            if gp != page || g.w <= 0.0 || !is_letter(code) || pictures.0.contains_key(&code) {
                continue;
            }
            let r = texel_rect(p.reference, tex, [g.x, g.y, g.w, p.height]);
            let (x0, x1) = (r.min.x.round() as i64, r.max.x.round() as i64);
            let (y0, y1) = (r.min.y.round() as i64, r.max.y.round() as i64);
            let mut ink = (y0..y1).flat_map(|y| (x0..x1).map(move |x| (x, y))).map(|(x, y)| light(tex, rgba, x, y)).filter(|l| *l > INK_LIGHT);
            // Nothing, or one faint pixel alone: a thin faint sign in a small font has several.
            if ink.next().is_none_or(|first| first < STRAY_LIGHT && ink.next().is_none()) {
                found.push(code);
            }
        }
        self.blank.extend(found);
    }

    /// Whether the font [`lacks`](Self::lacks) no character of `text`.
    pub fn draws(&self, text: &str) -> bool {
        !text.chars().any(|c| self.lacks(c))
    }

    /// `line` cut into runs the font draws (`false`) and runs it lacks (`true`).
    pub fn runs(&self, line: &str) -> Vec<(bool, String)> {
        let mut out: Vec<(bool, String)> = Vec::new();
        for ch in line.chars() {
            let lacking = self.lacks(ch);
            match out.last_mut() {
                Some((l, s)) if *l == lacking => s.push(ch),
                _ => out.push((lacking, ch.to_string())),
            }
        }
        out
    }

    /// How many codes the table covers (from 0x20).
    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.pages.iter().map(|p| p.glyphs.len()).sum()
    }

    /// Place `text`: one quad per drawable glyph, pen advancing by each glyph's width,
    /// `\n` starting a line `height` further down. Everything is scaled by `scale`.
    /// A character the font cannot draw is drawn as `?`, then skipped when that is
    /// missing too. A control code (a tab) is skipped, with no advance.
    pub fn layout(&self, text: &str, scale: f32) -> Layout {
        self.layout_xy(text, Vec2::splat(scale), Pen::Plain)
    }

    /// [`layout`](Self::layout) with a scale per axis and the advance of `pen` (a rounded pen takes a
    /// hair under a whole number as whole, against float noise).
    pub fn layout_xy(&self, text: &str, scale: Vec2, pen: Pen) -> Layout {
        let h = self.height();
        let (mut x, mut y, mut width) = (0.0f32, 0.0f32, 0.0f32);
        let mut quads = Vec::new();
        for ch in text.chars() {
            if ch == '\n' {
                width = width.max(x);
                x = 0.0;
                y += h * scale.y;
                continue;
            }
            // The games' text routines skip a code below the space with no advance and nothing drawn (the string
            // tables indent tooltip lines with tabs). Grade: Armada I and II, read from the executables, static;
            // not measured. A line break is the one control code STA64 keeps.
            if (ch as u32) < 0x20 {
                continue;
            }
            let code = windows_1252(ch);
            let found = self
                .glyph(code)
                .filter(|(_, g)| g.w > 0.0)
                .or_else(|| self.glyph(b'?'));
            let Some((page, g)) = found else { continue };
            // A space and any other blank glyph still advance; the quad is drawn regardless.
            quads.push(GlyphQuad {
                code,
                page,
                rect: [x, y, g.w * scale.x, h * scale.y],
                src: [g.x, g.y, g.w, h],
            });
            let advance = (g.w + self.spacing) * scale.x;
            x += if pen == Pen::RoundedUp { (advance - 1e-3).ceil() } else { advance };
        }
        let lines = text.split('\n').count().max(1);
        Layout {
            quads,
            width: width.max(x),
            height: h * scale.y * lines as f32,
        }
    }
}

/// Horizontal alignment of a block of text inside its width.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
}

/// Greedy word wrap: lines of `text` no wider than `max` by `measure`, breaking at
/// spaces (a word wider than `max` breaks between characters) and at `\n`. The measure
/// is a parameter so the sprite fonts and the TTF share one wrapping rule.
pub fn wrap_lines(text: &str, max: f32, measure: &dyn Fn(&str) -> f32) -> Vec<String> {
    let mut out = Vec::new();
    for para in text.split('\n') {
        let mut line = String::new();
        let mut first = true;
        for word in para.split(' ') {
            if first {
                line = word.to_owned();
                first = false;
            } else {
                let candidate = format!("{line} {word}");
                if measure(&candidate) <= max {
                    line = candidate;
                    continue;
                }
                out.push(std::mem::take(&mut line));
                line = word.to_owned();
            }
            if measure(&line) > max {
                // A single word wider than `max`: break it between characters.
                let mut part = String::new();
                for c in std::mem::take(&mut line).chars() {
                    let mut next = part.clone();
                    next.push(c);
                    if !part.is_empty() && measure(&next) > max {
                        out.push(std::mem::take(&mut part));
                    }
                    part.push(c);
                }
                line = part;
            }
        }
        out.push(line);
    }
    out
}

/// Where a line starts in its block, with `room` left beside it. With `whole` (the stock HUD's rule) on a whole
/// pixel, as the engine starts a text (`stock_font::snap`): between two pixels linear sampling would blur it. A half
/// goes down, because the engine centres in a rectangle one unit narrower than the block.
fn line_offset(align: Align, room: f32, whole: bool) -> f32 {
    let dx = match align {
        Align::Left => 0.0,
        Align::Center => (room / 2.0).max(0.0),
        Align::Right => room.max(0.0),
    };
    if whole { dx.floor() } else { dx }
}

/// The index in `text` (in characters) at which each of its wrapped `lines` starts.
fn line_starts(text: &str, lines: &[String]) -> Vec<usize> {
    let all: Vec<char> = text.chars().collect();
    let mut start = 0;
    lines
        .iter()
        .map(|line| {
            let at = start;
            start += line.chars().count();
            // The wrap drops one space or line break where it breaks a line.
            if matches!(all.get(start), Some(' ' | '\n')) {
                start += 1;
            }
            at
        })
        .collect()
}

impl SpriteFont {
    /// Width of one line of `text` at `scale` (no `\n`).
    pub fn measure(&self, text: &str, scale: f32) -> f32 {
        self.layout(text, scale).width
    }

    /// A block of text: wrapped to `max_width` when given, each line aligned inside the
    /// block (`max_width`, else the widest line). The block's `width` is that width and
    /// its `height` is one glyph height per line.
    pub fn layout_block(&self, text: &str, scale: f32, max_width: Option<f32>, align: Align) -> Layout {
        self.layout_block_xy(text, Vec2::splat(scale), Pen::Plain, max_width, align)
    }

    /// [`layout_block`](Self::layout_block) with a scale per axis and the rules of `pen`
    /// ([`layout_xy`](Self::layout_xy)).
    pub fn layout_block_xy(&self, text: &str, scale: Vec2, pen: Pen, max_width: Option<f32>, align: Align) -> Layout {
        let lines = match max_width {
            Some(w) => wrap_lines(text, w, &|s| self.layout_xy(s, scale, pen).width),
            None => text.split('\n').map(str::to_owned).collect(),
        };
        let h = self.height() * scale.y;
        let laid: Vec<Layout> = lines.iter().map(|l| self.layout_xy(l, scale, pen)).collect();
        let widest = laid.iter().fold(0.0f32, |m, l| m.max(l.width));
        // Left aligned text takes the width it needs; centred and right aligned text is
        // aligned inside the whole box.
        let width = match (max_width, align) {
            (Some(w), Align::Center | Align::Right) => w,
            _ => widest,
        };
        let mut quads = Vec::new();
        for (i, l) in laid.iter().enumerate() {
            let dx = line_offset(align, width - l.width, pen != Pen::Plain);
            for q in &l.quads {
                let mut q = *q;
                q.rect[0] += dx;
                q.rect[1] += i as f32 * h;
                quads.push(q);
            }
        }
        Layout { quads, width, height: h * laid.len().max(1) as f32 }
    }
}

impl SpriteFont {
    /// Rules under the glyph cells at `marks` (indices of characters of `text`), as `[x, y, w, h]` in
    /// the units of [`layout_block_xy`](Self::layout_block_xy) with the same arguments: one rule per
    /// mark, as wide as the glyph's advance, as thick as a texel of the font at this scale (at least
    /// one), on the bottom row of the line's cell. A mark on a space the wrap removed, or past the
    /// text, gives none. Measured at one window size (one tooltip frame): the rule is one pixel
    /// thick on the last row of the line cell and spans the glyph cell; its thickness at other
    /// scales is interim (one texel).
    pub fn underline_rects(&self, text: &str, marks: &[usize], scale: Vec2, pen: Pen, max_width: Option<f32>, align: Align) -> Vec<[f32; 4]> {
        let lines = match max_width {
            Some(w) => wrap_lines(text, w, &|s| self.layout_xy(s, scale, pen).width),
            None => text.split('\n').map(str::to_owned).collect(),
        };
        let block = self.layout_block_xy(text, scale, pen, max_width, align).width;
        let h = self.height() * scale.y;
        let thick = scale.y.round().max(1.0);
        let width = |chars: &[char]| self.layout_xy(&chars.iter().collect::<String>(), scale, pen).width;
        let mut out = Vec::new();
        for (row, (start, line)) in line_starts(text, &lines).into_iter().zip(&lines).enumerate() {
            let chars: Vec<char> = line.chars().collect();
            let dx = line_offset(align, block - width(&chars), pen != Pen::Plain);
            for &m in marks.iter().filter(|&&m| m >= start && m < start + chars.len()) {
                let k = m - start;
                out.push([width(&chars[..k]) + dx, row as f32 * h + h - thick, width(&chars[k..=k]), thick]);
            }
        }
        out
    }
}

impl SpriteFont {
    /// [`layout_block`](Self::layout_block) at an integer `k` times the font's texels, every
    /// rectangle rounded to whole pixels: glyph texels land on whole physical pixels, so a
    /// nearest-sampled sheet stays crisp and each pen position is the rounded running
    /// total of the strips' advances (never a sum of separately rounded ones).
    pub fn layout_physical(&self, text: &str, k: u32, max_width: Option<f32>, align: Align) -> Layout {
        let mut lay = self.layout_block(text, k.max(1) as f32, max_width, align);
        for q in &mut lay.quads {
            q.rect = q.rect.map(f32::round);
        }
        lay.width = lay.width.ceil();
        lay.height = lay.height.ceil();
        lay
    }
}

/// The game's named fonts. The GUI cfgs do not name font files (docs/STOCK_HUD_CFG.md);
/// the games name them by role: the `Font<Role>.spr` of the mounted mod chain.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FontRole {
    Small,
    Medium,
    Large,
    VeryLarge,
}

impl FontRole {
    pub const ALL: [FontRole; 4] = [Self::Small, Self::Medium, Self::Large, Self::VeryLarge];

    /// The font file stem the VFS reports.
    pub fn stem(self) -> &'static str {
        match self {
            Self::Small => "fontsmall",
            Self::Medium => "fontmedium",
            Self::Large => "fontlarge",
            Self::VeryLarge => "fontverylarge",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|r| r.stem().eq_ignore_ascii_case(name.trim()))
    }
}

/// Codes of `page` the font draws as coloured pictures (resource symbols, the red
/// figures of Roots): glyphs whose ink is mostly not grey. Read from the page's pixels,
/// so each mod's table decides. These are drawn untinted.
pub fn coloured_glyphs(font: &SpriteFont, page: usize, tex: UVec2, rgba: &[u8]) -> Vec<u8> {
    let Some(p) = font.pages.get(page) else { return Vec::new() };
    let mut out = Vec::new();
    for code in FIRST_CODE..=255u8 {
        let Some((gp, g)) = font.glyph(code) else { continue };
        // Letters and digits are text even in a font drawn in colour; only the other
        // codes can be pictures.
        if gp != page || g.w <= 0.0 || code.is_ascii_alphanumeric() {
            continue;
        }
        let r = texel_rect(p.reference, tex, [g.x, g.y, g.w, p.height]);
        let (mut ink, mut colour) = (0u32, 0u32);
        for y in (r.min.y.round() as i64).max(0)..(r.max.y.round() as i64).min(i64::from(tex.y)) {
            for x in (r.min.x.round() as i64).max(0)..(r.max.x.round() as i64).min(i64::from(tex.x)) {
                let i = (y as usize * tex.x as usize + x as usize) * 4;
                let Some(px) = rgba.get(i..i + 4) else { continue };
                let (hi, lo) = (px[0].max(px[1]).max(px[2]), px[0].min(px[1]).min(px[2]));
                if px[3] > 128 && hi > 64 {
                    ink += 1;
                    colour += u32::from(hi - lo > 60);
                }
            }
        }
        if ink >= 4 && colour * 10 >= ink * 3 {
            out.push(code);
        }
    }
    out
}

/// A mod's `[Glyphs]` table (Refit's `ui.ini` form): the codes its fonts draw as
/// pictures, each with the word or figure to write where a font cannot draw it
/// (`85 = Dilithium`). Read from the mounted `ui.ini`, else `info.ini`.
#[derive(Resource, Default, Clone, Debug, PartialEq, Eq)]
pub struct GlyphWords(pub BTreeMap<u8, String>);

impl GlyphWords {
    pub fn parse(text: &str) -> GlyphWords {
        let ini = sta_vfs::mods::Ini::parse(text);
        GlyphWords(
            ini.section("glyphs")
                .iter()
                .filter_map(|(k, v)| Some((u8::from_str_radix(k.trim(), 16).ok()?, v.clone())))
                .collect(),
        )
    }

    /// `text` with every mapped code written as its word. A word is set apart by a
    /// space from letters or figures beside it.
    pub fn display(&self, text: &str) -> String {
        if self.0.is_empty() {
            return text.to_owned();
        }
        let mut out = String::new();
        let mut pending_space = false;
        for c in text.chars() {
            let code = windows_1252(c);
            let word = self.0.get(&code);
            match word {
                Some(w) => {
                    let alpha = w.chars().next().is_some_and(char::is_alphabetic);
                    if alpha && out.chars().last().is_some_and(char::is_alphanumeric) {
                        out.push(' ');
                    }
                    out.push_str(w);
                    pending_space = alpha;
                }
                None => {
                    if pending_space && !c.is_whitespace() {
                        out.push(' ');
                    }
                    pending_space = false;
                    out.push(c);
                }
            }
        }
        out
    }
}

/// A page line: `page<a,b,c>` in Armada II's files, a single `char` line in Armada I's
/// (`char<TAB>texture<TAB>0<TAB>0<TAB>0<TAB>height<TAB>@anim=..`). Both carry the texture,
/// the glyph height and the two `@anim=` strips. Detected by the line, not by the game.
fn is_page_line(l: &str) -> bool {
    l.starts_with("page") || is_char_line(l)
}

/// Armada I's form of the page line. Only this form may have one corner more than widths as its end mark.
fn is_char_line(l: &str) -> bool {
    l.strip_prefix("char").is_some_and(|rest| rest.starts_with(['\t', ' ']))
}

/// The numbers of an animation strip: one entry per line after `@keyframes`, up to the first blank, `@` or page
/// line. A line that holds only a `#` comment labels a run of glyphs and is passed over (Armada I's fonts and the
/// Fleet Operations family's smallest one have them; read from data).
fn strip(lines: &[&str], id: &str) -> Vec<Vec<f32>> {
    let Some(at) = lines
        .iter()
        .position(|l| l.starts_with("@animation") && l.split_whitespace().nth(1) == Some(id))
    else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut started = false;
    for l in &lines[at + 1..] {
        let raw = l.trim();
        let l = l.split('#').next().unwrap_or("").trim();
        if started && l.is_empty() && raw.starts_with('#') {
            continue;
        }
        if !started {
            started = l == "@keyframes";
            continue;
        }
        if l.is_empty() || l.starts_with('@') || is_page_line(raw) {
            break;
        }
        out.push(
            l.split_whitespace()
                .filter_map(|n| n.parse::<f32>().ok())
                .collect(),
        );
    }
    out
}

/// A glyph placed by [`SpriteFont::layout`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlyphQuad {
    pub code: u8,
    pub page: usize,
    /// Left, top, width, height in output pixels.
    pub rect: [f32; 4],
    /// x, y, w, h in the page's reference texels.
    pub src: [f32; 4],
}

#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub quads: Vec<GlyphQuad>,
    pub width: f32,
    pub height: f32,
}

/// A glyph's source rectangle in the texture's own pixels: reference texels scaled by
/// texture size over reference size (the file's `@reference*`, else the texture's own
/// size). `src` is `[x, y, w, h]` as in [`GlyphQuad::src`].
pub fn texel_rect(reference: Option<[f32; 2]>, tex: UVec2, src: [f32; 4]) -> Rect {
    let r = reference.unwrap_or([tex.x as f32, tex.y as f32]);
    let (kx, ky) = (tex.x as f32 / r[0], tex.y as f32 / r[1]);
    Rect::new(
        src[0] * kx,
        src[1] * ky,
        (src[0] + src[2]) * kx,
        (src[1] + src[3]) * ky,
    )
}

/// How the Armada II engine family reads a font whose picture is not as large as the reference size its table counts
/// in: the size it draws one unit of the table at (picture over reference), and the reference size that puts the
/// glyphs where it samples them. It takes a picture for the corner of one with power-of-two sides, so what it samples
/// is smaller than what it draws by the picture over the next power of two, and a mod's finer font is made to fit
/// that. `None` where the table has no reference size. Measured in Roots on two fonts at three window sizes.
pub fn picture_space(reference: Option<[f32; 2]>, tex: UVec2) -> Option<(Vec2, [f32; 2])> {
    let reference = Vec2::from(reference?);
    if reference.min_element() <= 0.0 || tex.min_element() == 0 {
        return None;
    }
    let (size, sides) = (tex.as_vec2(), UVec2::new(tex.x.next_power_of_two(), tex.y.next_power_of_two()).as_vec2());
    Some((size / reference, (reference * sides / size).to_array()))
}

/// Share of the letters and digits whose rectangle, mapped onto the texture, holds ink
/// and is bounded by empty columns left and right of it. A font whose reference size
/// does not match its strips (cut for another texture size) lands rectangles across neighbouring
/// glyphs and scores near zero; a well-formed font scores near one. `None` when the
/// page has none of those glyphs.
pub fn page_fit(font: &SpriteFont, page: usize, tex: UVec2, rgba: &[u8]) -> Option<f32> {
    let p = font.pages.get(page)?;
    let ink = |x: i64, y: i64| has_ink(tex, rgba, x, y);
    let (mut tested, mut good) = (0u32, 0u32);
    for code in (b'0'..=b'9').chain(b'A'..=b'Z').chain(b'a'..=b'z') {
        let Some((gp, g)) = font.glyph(code) else {
            continue;
        };
        if gp != page || g.w <= 0.0 {
            continue;
        }
        let r = texel_rect(p.reference, tex, [g.x, g.y, g.w, p.height]);
        let (x0, x1) = (r.min.x.round() as i64, r.max.x.round() as i64);
        let (y0, y1) = (r.min.y.round() as i64, r.max.y.round() as i64);
        let inside = (y0..y1).any(|y| (x0..x1).any(|x| ink(x, y)));
        // Bounded: no ink in the column just outside, left and right.
        let edge = |x: i64| (y0..y1).filter(|y| ink(x, *y)).count();
        let clean = edge(x0 - 1) <= 1 && edge(x1) <= 1;
        tested += 1;
        good += u32::from(inside && clean);
    }
    (tested > 0).then(|| good as f32 / tested as f32)
}

/// A pixel lighter than this is ink.
const INK_LIGHT: u32 = 24;

/// A single ink pixel below this, alone in its cell, is a stray one, not a glyph (see [`SpriteFont::mark_blank`]).
const STRAY_LIGHT: u32 = 112;

/// How light the pixel `(x, y)` of a page (`tex` wide and high, `rgba`) is, weighted by its alpha, 0 to 255.
/// Outside the page nothing is.
fn light(tex: UVec2, rgba: &[u8], x: i64, y: i64) -> u32 {
    if x < 0 || y < 0 || x >= i64::from(tex.x) || y >= i64::from(tex.y) {
        return 0;
    }
    let i = (y as usize * tex.x as usize + x as usize) * 4;
    let px = rgba.get(i..i + 4).unwrap_or(&[0; 4]);
    u32::from(px[3]) * u32::from(px[0].max(px[1]).max(px[2])) / 255
}

/// Whether the pixel `(x, y)` of a page is part of a glyph: light enough and opaque enough.
fn has_ink(tex: UVec2, rgba: &[u8], x: i64, y: i64) -> bool {
    light(tex, rgba, x, y) > INK_LIGHT
}

/// Fonts scoring below this are not drawn (see [`page_fit`]).
pub const MIN_FIT: f32 = 0.9;
/// The same for a font in a finer picture ([`picture_space`]): its cells end between two texels, so a neighbour's
/// edge often touches them. Cells cut for another picture still score near zero.
pub const MIN_FIT_FINER: f32 = 0.5;

/// Whether the game's byte `code` is a letter in Windows-1252.
fn is_letter(code: u8) -> bool {
    sta_content::strings::decode_text(&[code]).chars().all(char::is_alphabetic)
}

/// A character as the game's single byte (Windows-1252); anything else is `?`.
pub fn windows_1252(c: char) -> u8 {
    const HIGH: [char; 32] = [
        '\u{20ac}', '\u{81}', '\u{201a}', '\u{192}', '\u{201e}', '\u{2026}', '\u{2020}',
        '\u{2021}', '\u{2c6}', '\u{2030}', '\u{160}', '\u{2039}', '\u{152}', '\u{8d}', '\u{17d}',
        '\u{8f}', '\u{90}', '\u{2018}', '\u{2019}', '\u{201c}', '\u{201d}', '\u{2022}', '\u{2013}',
        '\u{2014}', '\u{2dc}', '\u{2122}', '\u{161}', '\u{203a}', '\u{153}', '\u{9d}', '\u{17e}',
        '\u{178}',
    ];
    let u = c as u32;
    if u < 0x80 || (0xa0..0x100).contains(&u) {
        return u as u8;
    }
    HIGH.iter()
        .position(|h| *h == c)
        .map_or_else(
            // The games' own picture codes arrive as the control characters of the same number.
            || if (0x80..0xa0).contains(&u) { u as u8 } else { b'?' },
            |i| 0x80 + i as u8,
        )
}

/// One loaded font: its table and, per page, the texture and its pixel size.
pub struct LoadedFont {
    pub font: SpriteFont,
    pub pages: Vec<(Handle<Image>, UVec2)>,
    /// Codes drawn as coloured pictures, untinted (see [`coloured_glyphs`]).
    pub coloured: BTreeSet<u8>,
    /// Per page, the same texture with a linear sampler (clamp to edge), when the page may be
    /// drawn linear: its material says so, or the font is one of the stock role sets.
    pub linear: Vec<Option<Handle<Image>>>,
    /// The font rule of the install the font came from.
    pub rule: Option<FontRule>,
    /// How large the stock rule draws one unit of the table, in texels of the picture ([`picture_space`]; the first
    /// page's, as [`SpriteFont::height`]).
    pub unit: Vec2,
}

impl LoadedFont {
    pub fn new(font: SpriteFont, pages: Vec<(Handle<Image>, UVec2)>) -> Self {
        LoadedFont { font, pages, coloured: BTreeSet::new(), linear: Vec::new(), rule: None, unit: Vec2::ONE }
    }

    /// The image of a page sampled as `filter`; the nearest one where the page has no linear copy.
    pub fn image(&self, page: usize, filter: GlyphFilter) -> Option<&Handle<Image>> {
        let nearest = &self.pages.get(page)?.0;
        match (filter, self.linear.get(page)) {
            (GlyphFilter::Linear, Some(Some(linear))) => Some(linear),
            _ => Some(nearest),
        }
    }

    /// Whether the picture is finer than the table's numbers. The plain path, which draws one unit on whole pixels
    /// and samples nearest, passes over such a font.
    fn is_finer(&self) -> bool {
        self.unit != Vec2::ONE
    }

    /// How a page is sampled when the text is stock HUD text outside the role rule: as its
    /// declared material says.
    pub fn declared_filter(&self, page: usize) -> GlyphFilter {
        material_filter(self.font.pages.get(page).and_then(|p| p.material.as_deref()), self.rule)
    }
}

/// Every sprite font of the mounted install, by file stem. Absent until a mod is
/// mounted and at least one font and its textures were read.
#[derive(Resource, Default)]
pub struct SpriteFonts {
    pub fonts: BTreeMap<String, LoadedFont>,
    /// The mounted install's font rule ([`FontRule::of`] its profile): stock HUD text then follows
    /// [`stock_font`](crate::render::stock_font). `None`: stock HUD text keeps the plain path.
    pub rule: Option<FontRule>,
}

impl SpriteFonts {
    /// The font, glyph scale (physical px per unit of the font's table, per axis) and filter the stock rule gives
    /// `role` for a HUD of `canvas` (layout units) at `px` physical px per layout unit. `None` when
    /// the install has no font rule, the role has no font file, or no HUD is
    /// shown: the caller then keeps the plain path. Reusable by any stock-look text.
    pub fn stock_choice(&self, role: StockRole, canvas: &StockTextCanvas, px: f32) -> Option<(&LoadedFont, StockChoice, Vec2)> {
        use crate::render::stock_font::{STOCK_TIERS, choose, glyph_scale};
        let rule = self.rule?;
        let canvas = canvas.0.as_ref()?;
        if rule == FontRule::Armada1 {
            let font = FontRule::armada1_fonts(role).iter().find_map(|stem| self.named(stem).filter(|f| f.font.height() > 0.0))?;
            let size = font.font.height() as u32;
            let choice = StockChoice { size, tier: STOCK_TIERS[0], target: size, filter: font.declared_filter(0) };
            return Some((font, choice, glyph_scale(rule, choice.tier, canvas.physical(px), canvas.sheet)));
        }
        let prefix = rule.prefix(role);
        let name = |n: u32| format!("{prefix}{n}");
        let has = |n: u32| self.named(&name(n)).is_some_and(|f| f.font.height() > 0.0);
        let choice = choose(rule, role, canvas.width(px), &has)?;
        let font = self.named(&name(choice.size))?;
        // The rule scales the picture's texels; the layout counts in the table's reference units.
        Some((font, choice, glyph_scale(rule, choice.tier, canvas.physical(px), canvas.sheet) * font.unit))
    }

    /// [`stock_choice`](Self::stock_choice) for `text`. `None` too when that font lacks one of its characters: the
    /// plain path draws such a text, and its [`place`](SpriteTextStyle::place) does not count.
    pub fn stock_text(&self, text: &str, role: StockRole, canvas: &StockTextCanvas, px: f32) -> Option<(&LoadedFont, StockChoice, Vec2)> {
        self.stock_choice(role, canvas, px).filter(|(f, ..)| f.font.draws(text))
    }

    /// The font file `name` (a stem, any case), if the mounted install has it and it fits.
    pub fn named(&self, name: &str) -> Option<&LoadedFont> {
        self.fonts.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, f)| f)
    }

    /// The font file of a role where the plain path can draw it.
    fn plain_role(&self, role: Option<FontRole>) -> Option<&LoadedFont> {
        role.and_then(|r| self.named(r.stem())).filter(|f| !f.is_finer())
    }

    /// The font of a role; the nearest by height to `size` when the mod has no (usable)
    /// file of that name, or one in a finer picture ([`LoadedFont::unit`]).
    pub fn for_role(&self, role: Option<FontRole>, size: f32) -> Option<&LoadedFont> {
        self.plain_role(role).or_else(|| self.pick(size))
    }

    /// The font and whole multiple `k` that draw text about `desired` physical pixels tall
    /// with glyph texels on whole pixels: the named font of the role when the mod has it,
    /// else the best of all. `k` rounds down (never past what was asked for by more than
    /// a sixth of a glyph) and a multiple above 1 costs 15% of `desired`, so a size
    /// between two fonts takes the nearer font at 1x rather than doubling a small one.
    pub fn crisp(&self, role: Option<FontRole>, desired: f32) -> Option<(&LoadedFont, u32)> {
        let k_for = |h: f32| ((desired / h + 0.15).floor() as u32).max(1);
        let named = self.plain_role(role);
        if let Some(f) = named {
            let k = k_for(f.font.height());
            // The role's font, unless its nearest size is far from the one wanted (a
            // tooltip's 17 px is not drawn in a 23 px font because it is "small").
            if (f.font.height() * k as f32 - desired).abs() <= 0.35 * desired {
                return Some((f, k));
            }
        }
        self.general()
            .filter(|f| f.font.height() > 0.0)
            .map(|f| {
                let k = k_for(f.font.height());
                let cost = (f.font.height() * k as f32 - desired).abs() + 0.15 * desired * (k - 1) as f32;
                (f, k, cost)
            })
            .min_by(|a, b| a.2.total_cmp(&b.2).then(a.1.cmp(&b.1)))
            .map(|(f, k, _)| (f, k))
    }

    /// The font and whole multiple for plain (unstyled) text, which has no role and was
    /// once drawn at exactly `size` in the font nearest `size` (STA64's old fractional
    /// path): the same face ([`pick`](Self::pick) of `size`) at the whole multiple whose
    /// drawn height is nearest to `desired` physical pixels (a tie takes the larger, so a
    /// label never shrinks on a tie), provided that lies within [`PLAIN_MIN_SHARE`] below
    /// and [`PLAIN_MAX_SHARE`] above the request. When the face has no such multiple, each
    /// of the mod's fonts is tried at its own nearest multiple and the nearest drawn height
    /// inside both bounds wins. `None` when no font fits both bounds (a request below the
    /// smallest font, a gap between sizes, a size of zero or less): the caller then draws
    /// the text at exactly the requested size on the fractional path, never a crisp size
    /// outside the bounds.
    pub fn crisp_plain(&self, size: f32, desired: f32) -> Option<(&LoadedFont, u32)> {
        if !(size > 0.0 && desired > 0.0) {
            return None;
        }
        let (floor, ceil) = (desired * PLAIN_MIN_SHARE, desired * PLAIN_MAX_SHARE);
        // The multiples of one font bracketing `desired`; the nearer (the larger on a tie).
        let best_k = |h: f32| -> (u32, f32) {
            let lo = ((desired / h).floor() as u32).max(1);
            let hi = lo + 1;
            let (dl, dh) = ((h * lo as f32 - desired).abs(), (h * hi as f32 - desired).abs());
            let k = if dh <= dl { hi } else { lo };
            (k, h * k as f32)
        };
        let inside = |drawn: f32| drawn >= floor && drawn <= ceil;
        if let Some(f) = self.pick(size).filter(|f| f.font.height() > 0.0) {
            let (k, drawn) = best_k(f.font.height());
            if inside(drawn) {
                return Some((f, k));
            }
        }
        // Nearest drawn height, the larger on a tie, then the smaller multiple.
        self.general()
            .filter(|f| f.font.height() > 0.0)
            .map(|f| {
                let (k, drawn) = best_k(f.font.height());
                (f, k, drawn)
            })
            .filter(|c| inside(c.2))
            .min_by(|a, b| {
                let (da, db) = ((a.2 - desired).abs(), (b.2 - desired).abs());
                da.total_cmp(&db).then(b.2.total_cmp(&a.2)).then(a.1.cmp(&b.1))
            })
            .map(|(f, k, _)| (f, k))
    }

    /// Like [`crisp`](Self::crisp) but never smaller than `desired` (less 0.5 px): when the
    /// choice falls short, the font that reaches it with the smallest height, at the fewest
    /// whole multiples. A font a size up at 1x beats doubling the one just below (A2 stock
    /// at 1024x768: 15 px wanted 16, doubling gave 30; the 19 px font is the answer).
    pub fn crisp_at_least(&self, role: Option<FontRole>, desired: f32) -> Option<(&LoadedFont, u32)> {
        let (f, k) = self.crisp(role, desired)?;
        if f.font.height() * k as f32 >= desired - 0.5 {
            return Some((f, k));
        }
        self.general()
            .filter(|f| f.font.height() > 0.0)
            .map(|f| {
                let k = ((desired - 0.5) / f.font.height()).ceil().max(1.0) as u32;
                (f, k, f.font.height() * k as f32)
            })
            .min_by(|a, b| a.2.total_cmp(&b.2).then(a.1.cmp(&b.1)))
            .map(|(f, k, _)| (f, k))
    }

    /// The fonts a text without a stock role may take: all but the extra small set where the font rule has that
    /// role (the Fleet Operations hooks open it for nothing else), and but the file a rule keeps for one role
    /// (Armada I's title font).
    fn general(&self) -> impl Iterator<Item = &LoadedFont> {
        let own_role = self.rule.is_some_and(|rule| rule.base(StockRole::Small).is_some());
        let own_file = self.rule.and_then(FontRule::own_file);
        self.fonts
            .iter()
            .filter(move |(name, _)| !own_role || !name.to_ascii_lowercase().starts_with(ROOTS_SMALL_PREFIX))
            .filter(move |(name, _)| own_file.is_none_or(|stem| !name.eq_ignore_ascii_case(stem)))
            .map(|(_, f)| f)
            .filter(|f| !f.is_finer())
    }

    /// The font whose glyph height is nearest `size` px.
    pub fn pick(&self, size: f32) -> Option<&LoadedFont> {
        self.general().min_by(|a, b| {
            (a.font.height() - size)
                .abs()
                .total_cmp(&(b.font.height() - size).abs())
        })
    }
}

/// The `Sprites/Font*.spr` files the VFS shows, parsed (no textures).
pub fn read_fonts(vfs: &Vfs) -> Vec<SpriteFont> {
    let mut out = Vec::new();
    for path in vfs.list("sprites") {
        let file = path.rsplit('/').next().unwrap_or(&path);
        let lower = file.to_ascii_lowercase();
        if !lower.starts_with("font") || !lower.ends_with(".spr") {
            continue;
        }
        let Some(Ok(bytes)) = vfs.read(&path) else {
            continue;
        };
        let stem = &file[..file.len() - 4];
        if let Some(f) = read_font(vfs, stem, &String::from_utf8_lossy(&bytes), &mut { MAX_FONT_INCLUDES }) {
            out.push(f);
        }
    }
    out
}

/// The font of the one file `Sprites/<stem>.spr`, for a font file whose name does not start with `font`
/// ([`FontRule::own_file`]). `None` when the file is missing or holds no font.
pub fn read_named_font(vfs: &Vfs, stem: &str) -> Option<SpriteFont> {
    let wanted = format!("{stem}.spr");
    let path = vfs.list("sprites").into_iter().find(|p| p.rsplit('/').next().is_some_and(|f| f.eq_ignore_ascii_case(&wanted)))?;
    let bytes = vfs.read(&path)?.ok()?;
    read_font(vfs, stem, &String::from_utf8_lossy(&bytes), &mut { MAX_FONT_INCLUDES })
}

/// Most files one font file may open through `@include`: a loop ends here (STA64's own limit).
const MAX_FONT_INCLUDES: u32 = 16;

/// The font of the file `text`, or of the first file it `@include`s that holds one, under the name `stem`:
/// Fleet Operations' installs give most sizes of a font set as one line that names another size's file (read
/// from data). Each file is read with settings of its own, as the originals do (read from the executable,
/// static). An included file that is missing counts as empty, and a file with glyphs of its own keeps to
/// them (both STA64's own; no install has such a file).
fn read_font(vfs: &Vfs, stem: &str, text: &str, budget: &mut u32) -> Option<SpriteFont> {
    if let Some(font) = SpriteFont::parse(stem, text) {
        return Some(font);
    }
    for line in text.lines() {
        let mut words = line.split('#').next().unwrap_or("").split_whitespace();
        if !words.next().is_some_and(|w| w.eq_ignore_ascii_case("@include")) {
            continue;
        }
        *budget = budget.checked_sub(1)?;
        let Some(Ok(bytes)) = words.next().and_then(|name| vfs.read(&format!("sprites/{name}"))) else { continue };
        if let Some(font) = read_font(vfs, stem, &String::from_utf8_lossy(&bytes), budget) {
            return Some(font);
        }
    }
    None
}

/// Decode a page texture: its pixels and size.
fn decode_page(vfs: &Vfs, texture: &str) -> Option<(Vec<u8>, UVec2)> {
    let (path, fmt) = sta_assets::find_texture(vfs, texture)?;
    let rgba = sta_assets::decode_rgba(vfs, &path, fmt).ok()?;
    Some((rgba.pixels, UVec2::new(rgba.width, rgba.height)))
}

/// Upload a page: the nearest-sampled image and, when `linear`, a copy sampled linearly
/// (both clamp to edge).
fn upload_page(pixels: Vec<u8>, size: UVec2, images: &mut Assets<Image>, linear: bool) -> ((Handle<Image>, UVec2), Option<Handle<Image>>) {
    let mut img = Image::new(
        Extent3d {
            width: size.x,
            height: size.y,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        pixels,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    img.sampler = ImageSampler::nearest(); // "No filtering, ever" (the fonts' own note).
    let smooth = linear.then(|| {
        let mut copy = img.clone();
        copy.sampler = ImageSampler::linear();
        images.add(copy)
    });
    ((images.add(img), size), smooth)
}

/// (Re)load the fonts when the mounted install changes.
fn load_fonts(
    vfs: Option<Res<Mounted>>,
    images: Option<ResMut<Assets<Image>>>,
    words: Option<Res<GlyphWords>>,
    mut fonts: ResMut<SpriteFonts>,
) {
    let (Some(vfs), Some(mut images)) = (vfs, images) else {
        return;
    };
    if !vfs.is_changed() {
        return;
    }
    fonts.fonts.clear();
    let profile = sta_content::Profile::detect(&vfs.0);
    let rule = FontRule::of(profile);
    fonts.rule = rule;
    let words = words.map(|w| w.clone()).unwrap_or_default();
    let own = rule.and_then(FontRule::own_file).and_then(|stem| read_named_font(&vfs.0, stem));
    for mut font in read_fonts(&vfs.0).into_iter().chain(own) {
        if rule.is_some_and(|r| !r.opens(&font.name.to_ascii_lowercase())) {
            continue;
        }
        let decoded: Vec<_> = font
            .pages
            .iter()
            .filter_map(|p| decode_page(&vfs.0, &p.texture))
            .collect();
        if decoded.len() != font.pages.len() {
            continue;
        }
        let mut unit = Vec2::ONE;
        if rule.is_some_and(FontRule::draws_picture_texels) {
            for (i, (page, (_, size))) in font.pages.iter_mut().zip(&decoded).enumerate() {
                let Some((drawn, sampled)) = picture_space(page.reference, *size) else { continue };
                page.reference = Some(sampled);
                if i == 0 {
                    unit = drawn;
                }
            }
        }
        let least = if unit == Vec2::ONE { MIN_FIT } else { MIN_FIT_FINER };
        let fits = decoded
            .iter()
            .enumerate()
            .all(|(i, (px, size))| page_fit(&font, i, *size, px).is_none_or(|f| f >= least));
        if !fits {
            info!(
                "sprite font {} skipped: its strips do not fit its texture",
                font.name
            );
            continue;
        }
        for (i, (px, size)) in decoded.iter().enumerate() {
            font.mark_blank(i, *size, px, &words);
        }
        let coloured: BTreeSet<u8> = decoded
            .iter()
            .enumerate()
            .flat_map(|(i, (px, size))| coloured_glyphs(&font, i, *size, px))
            .collect();
        let (mut pages, mut linear) = (Vec::new(), Vec::new());
        for (i, (px, size)) in decoded.into_iter().enumerate() {
            // Linear copies only where linear can be drawn: a role-set font in the family that
            // runs the rule, or a page whose declared material says so.
            let role_set = rule.is_some_and(|r| r.is_role_set(&font.name.to_ascii_lowercase()));
            let wants = role_set || material_filter(font.pages[i].material.as_deref(), rule) == GlyphFilter::Linear;
            let (page, smooth) = upload_page(px, size, &mut images, wants);
            pages.push(page);
            linear.push(smooth);
        }
        let mut loaded = LoadedFont::new(font, pages);
        loaded.linear = linear;
        loaded.rule = rule;
        loaded.unit = unit;
        loaded.coloured = coloured;
        fonts.fonts.insert(loaded.font.name.clone(), loaded);
    }
    info!("sprite fonts: {} loaded", fonts.fonts.len());
}

/// Text to draw in the mod's font when it has one, in the TTF otherwise. `size` is the
/// pixel size the TTF would be given; the nearest sprite font is drawn scaled to it.
#[derive(Component, Clone, Debug)]
pub struct SpriteText {
    pub text: String,
    pub size: f32,
    pub color: Color,
}

/// Opt in to scalable Bevy text even when the mounted install has sprite fonts.
/// For STA64's own screens only: text from a game or mod (HUD, stock menus) uses the mod's
/// sprite font (ADR 0007 T1) and does not carry this. Useful for authored UI slots whose bitmap font would shrink below readable ink size.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct ScalableText;

/// The bundle for a [`SpriteText`] (resolved on the next `PostUpdate`).
pub fn sprite_text(text: impl Into<String>, size: f32, color: Color) -> impl Bundle {
    (
        SpriteText {
            text: text.into(),
            size,
            color,
        },
        Pickable::IGNORE,
    )
}

/// Nominal sprite-font height per px of TTF size at equal ink height: 24 px fonts ink as
/// tall and as wide as the TTF at 18 px (A2 stock, measured on a 1080p frame).
pub const STOCK_INK: f32 = 1.25;
/// Baseline lift of a floored label, per px of TTF size.
pub const STOCK_LIFT: f32 = 1.0 / 6.0;

/// How a [`SpriteText`] is set, beyond its text, size and colour. Optional: without it
/// text is left aligned, unwrapped, in the font nearest `size`, as before.
#[derive(Component, Clone, Debug, Default, PartialEq)]
pub struct SpriteTextStyle {
    /// The game's named font; the nearest by height when the mod lacks it.
    pub role: Option<FontRole>,
    pub align: Align,
    /// Wrap to this width (px of the node's own space) and align inside it.
    pub wrap: Option<f32>,
    /// Draw the font at its own glyph height instead of scaling it to `size`.
    pub native: bool,
    /// Honor the requested logical size instead of rounding up to a whole glyph multiple.
    /// Compact HUD captions use this while retaining the mod's bitmap font and sampler.
    pub scaled: bool,
    /// Crisp only where a font and whole multiple of the mod come close to `size`, as plain text
    /// ([`SpriteFonts::crisp_plain`]); else drawn at exactly `size`. For a caption in a box of its own size: at a
    /// small UI scale the smallest font would overflow it.
    pub compact: bool,
    /// Tint coloured glyphs (resource symbols) like the rest; they are drawn untinted
    /// by default.
    pub tint_all: bool,
    /// Wrap to the parent's width once the text is wider than it (a notice line in a
    /// box with a maximum width). Kept up to date by `fit_wrap` from the last layout.
    pub wrap_parent: bool,
    /// Crisp text never draws below `size`: the multiple rounds up instead of down
    /// (HUD labels with a readable floor).
    pub min_size: bool,
    /// The text sits centred, both ways, in the box its parent authors (HUD readouts in a
    /// cfg text rectangle): the parent centres it and the baseline lift is not applied,
    /// since the lift would only move it off the centre.
    pub in_box: bool,
    /// Stock HUD text (Stock look only): of this role in the Armada II engine family's font
    /// rule ([`crate::render::stock_font`]) and, in every profile, sampled as the page's declared
    /// material says. `None` keeps the plain crisp path, as every other look does.
    pub stock: Option<StockRole>,
    /// Stock text outside a HUD (the loading screen's tip): the rule counts the whole window's width.
    pub in_window: bool,
    /// Where the line box sits in the text's layout rectangle on the stock path
    /// ([`stock_font::StockPlace`](crate::render::stock_font::StockPlace)). `None`, or a zero
    /// rectangle: the plain placement of the node.
    pub place: Option<StockPlace>,
    /// Indices of characters of the text to draw underlined, in the text colour, on the stock path
    /// ([`SpriteFont::underline_rects`]), also where a letter the font lacks takes the text off it.
    /// Ignored where the stock rule does not apply.
    pub underline: Vec<usize>,
    /// Render through the scalable sans-serif TTF path instead of a mounted sprite font.
    pub scalable: bool,
}

/// A rule drawn under a glyph of a [`SpriteTextStyle::underline`] mark.
#[derive(Component)]
pub struct UnderlineRule;

impl SpriteTextStyle {
    pub fn role(role: FontRole) -> Self {
        SpriteTextStyle { role: Some(role), ..default() }
    }
    pub fn with_scalable(mut self, scalable: bool) -> Self {
        self.scalable = scalable;
        self
    }
    pub fn centered(mut self) -> Self {
        self.align = Align::Center;
        self
    }
    pub fn right(mut self) -> Self {
        self.align = Align::Right;
        self
    }
    pub fn wrap_to_parent(mut self) -> Self {
        self.wrap_parent = true;
        self
    }
    pub fn centered_in_box(mut self) -> Self {
        self.in_box = true;
        self
    }
    pub fn compact(mut self) -> Self {
        self.compact = true;
        self
    }
    pub fn at_least_size(mut self) -> Self {
        self.min_size = true;
        self
    }
    /// How the stock HUD draws its labels (UI-16): crisp, never below the readable size,
    /// every glyph (resource symbols too) in the label colour like the TTF text it replaces.
    pub fn stock_label(self) -> Self {
        let stock = self.stock.or(Some(StockRole::Default));
        SpriteTextStyle { tint_all: true, stock, ..self.at_least_size() }
    }
    /// How the stock HUD draws a label that is STA64's fallback and has no counterpart in the
    /// original (a command button's text where its sprite is missing, the page buttons): the
    /// plain path with today's font, size and wrapping, outside the stock font rule.
    pub fn stock_fallback(self) -> Self {
        SpriteTextStyle { tint_all: true, ..self.at_least_size() }
    }
    /// Place the line box in a rectangle of the stock path (the rectangle's size is set where
    /// the text is spawned).
    pub fn placed(mut self, h: HAlign, v: VAlign) -> Self {
        self.place = Some(StockPlace { h, v, rect: Vec2::ZERO });
        self
    }
    /// Stock HUD text of `role` (see [`stock`](Self::stock)).
    pub fn stock_role(mut self, role: StockRole) -> Self {
        self.stock = Some(role);
        self
    }
    /// Stock text of `role` that no HUD holds (see [`in_window`](Self::in_window)).
    pub fn stock_role_in_window(mut self, role: StockRole) -> Self {
        self.in_window = true;
        self.stock_role(role)
    }
    pub fn wrapped(mut self, width: f32) -> Self {
        self.wrap = Some(width);
        self
    }
}

/// A text of the stock HUD's font rule, by role: the text takes the rule only while the one stock
/// gate ([`stock_tip`]: the look and the font rule of one Armada II family engine,
/// a stock HUD on screen) holds; otherwise it keeps the style it was spawned with. The
/// optional placement is `(horizontal, vertical, rectangle, canvas of its own sheet)`, both in the
/// sheet's units, and applies on the stock path only; the rectangle is scaled by the HUD over that canvas. Grade: the roles read from the executable, static; the placements measured on
/// native frames (see [`StockPlace`](crate::render::stock_font::StockPlace)).
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct StockRoleMark {
    /// `None`: a text whose role is not established; it keeps its own font.
    pub role: Option<StockRole>,
    pub place: Option<(HAlign, VAlign, Vec2, Vec2)>,
}

impl StockRoleMark {
    pub fn new(role: StockRole) -> Self {
        Self { role: Some(role), place: None }
    }

    /// A text of a role the rule does not cover (it keeps today's path).
    pub fn none() -> Self {
        Self { role: None, place: None }
    }

    /// The same text placed in a rectangle of a sheet (`x y w h`, only its size is used) whose
    /// canvas is `canvas` (what the sheet's own layout uses, not a fixed reference).
    pub fn placed(role: StockRole, h: HAlign, v: VAlign, rect: [f32; 4], canvas: (f32, f32)) -> Self {
        Self { role: Some(role), place: Some((h, v, Vec2::new(rect[2], rect[3]), Vec2::new(canvas.0, canvas.1))) }
    }
}

/// The one condition for the stock tooltip box and the role-marked texts: the Armada II look with the stock
/// font rule, or the Fleet Operations look with the Fleet Operations engines' rule, and a stock HUD on screen.
/// Everything else (STA64's own HUD, Armada I, a look on another engine's install, no HUD) keeps the plain box.
pub fn stock_tip(profile: Option<&crate::shared::ui_profile::UiProfile>, fonts: Option<&SpriteFonts>, canvas: Option<&StockTextCanvas>) -> bool {
    use crate::shared::ui_profile::UiProfile;
    let own_rule = matches!(
        (profile, fonts.and_then(|f| f.rule)),
        (Some(UiProfile::Armada2), Some(FontRule::Stock)) | (Some(UiProfile::FleetOps), Some(FontRule::Roots))
    );
    own_rule && canvas.is_some_and(|c| c.0.is_some())
}

/// Switch every [`StockRoleMark`] text to the stock rule while the gate holds, and back when not.
pub(crate) fn apply_stock_roles(
    profile: Option<Res<crate::shared::ui_profile::UiProfile>>,
    fonts: Res<SpriteFonts>,
    canvas: Option<Res<StockTextCanvas>>,
    mut texts: Query<(&StockRoleMark, &mut SpriteTextStyle)>,
) {
    let on = stock_tip(profile.as_deref(), Some(&fonts), canvas.as_deref());
    let hud = canvas.as_deref().and_then(|c| c.0).map(|c| c.hud);
    for (mark, mut style) in &mut texts {
        let role = on.then_some(mark.role).flatten();
        let place = match (on, mark.place, hud) {
            (true, Some((h, v, rect, sheet)), Some(hud)) if mark.role.is_some() && sheet.x > 0.0 && sheet.y > 0.0 => Some(StockPlace { h, v, rect: rect * hud / sheet }),
            _ => None,
        };
        if style.stock != role {
            style.stock = role;
        }
        if style.place != place {
            style.place = place;
        }
    }
}

/// What a [`SpriteText`] was last laid out as: a change of colour alone (a fade) then
/// recolours the glyphs instead of laying the text out again.
#[derive(Component, Clone, Debug)]
pub struct SpriteLaid {
    text: String,
    size: f32,
    /// Per glyph quad: drawn untinted.
    untinted: Vec<bool>,
    /// Laid out as rows of sprite and TTF runs (T4): a recolour lays it out again.
    mixed: bool,
}

/// A [`sprite_text`] bundle with a style (and the `Node` a UI entity needs).
pub fn sprite_text_styled(
    text: impl Into<String>,
    size: f32,
    color: Color,
    style: SpriteTextStyle,
) -> impl Bundle {
    (sprite_text(text, size, color), style, Node::default())
}

/// Load the mod's `[Glyphs]` table (see [`GlyphWords`]) when the install changes.
fn load_glyph_words(vfs: Option<Res<Mounted>>, mut words: ResMut<GlyphWords>) {
    let Some(vfs) = vfs else { return };
    if !vfs.is_changed() {
        return;
    }
    *words = glyph_words(&vfs.0);
}

/// The glyph table of a mounted install: the mod's own, else the built-in one of its family, else none.
fn glyph_words(vfs: &Vfs) -> GlyphWords {
    let found = ["ui.ini", "info.ini"].into_iter().find_map(|name| {
        let bytes = vfs.read(name)?.ok()?;
        let table = GlyphWords::parse(&sta_vfs::text::decode_text(&bytes));
        (!table.0.is_empty()).then_some(table)
    });
    // Roots' fonts draw its resource icons and unit classes as pictures: without a table
    // from the mod, the TTF shows the words Refit's fleetops set names for them.
    let builtin = || (sta_content::Profile::detect(vfs) == sta_content::Profile::Fo4).then(|| GlyphWords::parse(include_str!("../../assets/ui/glyphs-fleetops.ini")));
    found.or_else(builtin).unwrap_or_default()
}

/// One glyph quad as a UI image child.
fn glyph_node(f: &LoadedFont, q: &GlyphQuad, inv: f32, crisp: bool, colour: Color, filter: GlyphFilter) -> Option<impl Bundle> {
    let (_, tex) = f.pages.get(q.page)?;
    let image = f.image(q.page, filter)?;
    let rect = texel_rect(f.font.reference(q.page), *tex, q.src);
    Some((
        ImageNode { image: image.clone(), rect: Some(rect), color: colour, ..default() },
        // Crisp glyph offsets and sizes are whole physical pixels already; taffy's
        // per-node rounding of `cum + w` could move an edge by one at odd scales.
        bevy::ui::LayoutConfig { use_rounding: !crisp },
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(q.rect[0] * inv),
            top: Val::Px(q.rect[1] * inv),
            width: Val::Px(q.rect[2] * inv),
            height: Val::Px(q.rect[3] * inv),
            ..default()
        },
        Pickable::IGNORE,
    ))
}

/// Text holding characters the font lacks (ADR 0007 T4): rows of runs, the font's runs as
/// sprite glyphs and the others as TTF text of the label's size (the SDF face is not drawn
/// yet; the baked TTF is the same face). `unit` is the layout scale (the whole multiple for
/// crisp text), `inv` turns its units into logical px. Wrapping measures a lacking
/// character as the font's `?`, so a wrapped line can run a little over its box. `marks` are
/// the characters of the text to underline.
#[allow(clippy::too_many_arguments)]
fn spawn_mixed(
    commands: &mut Commands,
    e: Entity,
    f: &LoadedFont,
    t: &SpriteText,
    style: &SpriteTextStyle,
    unit: f32,
    inv: f32,
    crisp: bool,
    styled: bool,
    host: Option<&ScalableFonts>,
    marks: &[usize],
) {
    let wrap = style.wrap.map(|w| w / inv);
    let lines: Vec<String> = match wrap {
        Some(w) => wrap_lines(&t.text, w, &|s| f.font.measure(s, unit)),
        None => t.text.split('\n').map(str::to_owned).collect(),
    };
    let line_h = f.font.height() * unit;
    let to_align = |a: Align| match a {
        Align::Left => (AlignItems::FlexStart, JustifyContent::FlexStart),
        Align::Center => (AlignItems::Center, JustifyContent::Center),
        Align::Right => (AlignItems::FlexEnd, JustifyContent::FlexEnd),
    };
    let (items, justify) = to_align(style.align);
    let boxed = style.align != Align::Left && wrap.is_some();
    commands.entity(e).insert(Node {
        flex_direction: FlexDirection::Column,
        align_items: items,
        width: match (wrap, boxed) {
            (Some(w), true) => Val::Px(w * inv),
            _ => Val::Auto,
        },
        max_width: wrap.map_or(Val::Auto, |w| Val::Px(w * inv)),
        top: Val::Px(if crisp && style.min_size && !style.in_box { -t.size * STOCK_LIFT } else { 0.0 }),
        flex_shrink: 0.0,
        ..default()
    });
    commands.entity(e).despawn_related::<Children>();
    // The rule of a marked character, on the bottom row of the line (as `underline_rects` places it).
    let thick = unit.round().max(1.0);
    let rule = |left: Val, width: Val| {
        let node = Node { position_type: PositionType::Absolute, left, top: Val::Px((line_h - thick) * inv), width, height: Val::Px(thick * inv), ..default() };
        (UnderlineRule, node, BackgroundColor(t.color), Pickable::IGNORE)
    };
    let mut untinted = Vec::new();
    commands.entity(e).with_children(|p| {
        for (mut at, line) in line_starts(&t.text, &lines).into_iter().zip(&lines) {
            p.spawn((
                Node {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    justify_content: justify,
                    height: Val::Px(line_h * inv),
                    width: if boxed { Val::Percent(100.0) } else { Val::Auto },
                    flex_shrink: 0.0,
                    ..default()
                },
                Pickable::IGNORE,
            ))
            .with_children(|row| {
                for (lacking, run) in f.font.runs(line) {
                    let start = at;
                    at += run.chars().count();
                    let marked = |k: usize| marks.contains(&(start + k));
                    if lacking {
                        let face = host.and_then(|h| h.beyond_ascii(&run));
                        // A marked letter stands alone, so that its rule is as wide as it is.
                        let mut pieces: Vec<(bool, String)> = Vec::new();
                        for (k, c) in run.chars().enumerate() {
                            match pieces.last_mut() {
                                Some((false, s)) if !marked(k) => s.push(c),
                                _ => pieces.push((marked(k), c.to_string())),
                            }
                        }
                        for (ruled, piece) in pieces {
                            let text = (
                                Text::new(piece),
                                TextFont {
                                    font: face.clone().map(bevy::text::FontSource::from).unwrap_or_default(),
                                    font_size: bevy::text::FontSize::Px(t.size),
                                    ..default()
                                },
                                TextColor(t.color),
                                TextLayout::new(bevy::text::Justify::Left, bevy::text::LineBreak::NoWrap),
                                Node { flex_shrink: 0.0, ..default() },
                                Pickable::IGNORE,
                            );
                            if !ruled {
                                row.spawn(text);
                                continue;
                            }
                            let cell = Node { height: Val::Px(line_h * inv), align_items: AlignItems::Center, flex_shrink: 0.0, ..default() };
                            row.spawn((cell, Pickable::IGNORE)).with_children(|cell| {
                                cell.spawn(text);
                                cell.spawn(rule(Val::Px(0.0), Val::Percent(100.0)));
                            });
                        }
                        continue;
                    }
                    let lay = if crisp {
                        f.font.layout_physical(&run, unit as u32, None, Align::Left)
                    } else {
                        f.font.layout_block(&run, unit, None, Align::Left)
                    };
                    row.spawn((
                        Node {
                            width: Val::Px(lay.width * inv),
                            height: Val::Px(line_h * inv),
                            flex_shrink: 0.0,
                            ..default()
                        },
                        Pickable::IGNORE,
                    ))
                    .with_children(|run_node| {
                        for q in &lay.quads {
                            let picture = styled && !style.tint_all && f.coloured.contains(&q.code);
                            untinted.push(picture);
                            let colour = if picture { Color::WHITE } else { t.color };
                            let filter = if style.stock.is_some() { f.declared_filter(q.page) } else { GlyphFilter::Nearest };
                            if let Some(glyph) = glyph_node(f, q, inv, crisp, colour, filter) {
                                run_node.spawn(glyph);
                            }
                        }
                        let chars: Vec<char> = run.chars().collect();
                        let width = |chars: &[char]| f.font.measure(&chars.iter().collect::<String>(), unit);
                        for k in (0..chars.len()).filter(|k| marked(*k)) {
                            let (x, w) = (width(&chars[..k]), width(&chars[k..=k]));
                            let (x, w) = if crisp { (x.round(), w.round()) } else { (x, w) };
                            run_node.spawn(rule(Val::Px(x * inv), Val::Px(w * inv)));
                        }
                    });
                }
            });
        }
    });
    commands.entity(e).insert(SpriteLaid { text: t.text.clone(), size: t.size, untinted, mixed: true });
}

/// Proportional sans-serif TTF handles loaded from the host OS for scalable shell text
/// (Liberation Sans / Arial / Noto Sans / DejaVu Sans, regular and bold), falling back to
/// Bevy's default font when no system TTF is available. Letters borrowed for a label of a
/// sprite font come from here only until the baked font (`assets/ui/font-regular.bin`, which
/// has them all) can be drawn: ADR 0007 T4.
#[derive(Resource, Default)]
struct ScalableFonts {
    loaded: bool,
    regular: Option<Handle<Font>>,
    bold: Option<Handle<Font>>,
}

impl ScalableFonts {
    /// The face for `text` drawn outside the sprite fonts without the scalable look: Bevy's built-in face (`None`)
    /// holds ASCII only and shows a box for any other letter, so such a text takes the host's sans-serif
    /// (interim, ADR 0007 T4 names the baked font). Without one the box stays.
    fn beyond_ascii(&self, text: &str) -> Option<Handle<Font>> {
        if text.is_ascii() { None } else { self.regular.clone().or_else(|| self.bold.clone()) }
    }
}

fn load_system_ttf(paths: &[&str], fonts: &mut Assets<Font>) -> Option<Handle<Font>> {
    for path in paths {
        if let Ok(bytes) = std::fs::read(path) {
            return Some(fonts.add(Font::from_bytes(bytes)));
        }
    }
    None
}

fn load_scalable_fonts(mut cache: ResMut<ScalableFonts>, mut assets: Option<ResMut<Assets<Font>>>) {
    if cache.loaded {
        return;
    }
    let Some(assets) = assets.as_deref_mut() else { return };
    cache.loaded = true;
    const REGULAR_PATHS: &[&str] = &[
        "/usr/share/fonts/liberation/LiberationSans-Regular.ttf",
        "/usr/share/fonts/TTF/LiberationSans-Regular.ttf",
        "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
        "/usr/share/fonts/truetype/liberation2/LiberationSans-Regular.ttf",
        "/usr/share/fonts/liberation-sans/LiberationSans-Regular.ttf",
        "/usr/share/fonts/liberation-sans-fonts/LiberationSans-Regular.ttf",
        "/usr/share/fonts/noto/NotoSans-Regular.ttf",
        "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
        "/usr/share/fonts/TTF/DejaVuSans.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "/usr/share/fonts/dejavu/DejaVuSans.ttf",
        "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans.ttf",
        "/system/fonts/Roboto-Regular.ttf",
        "/system/fonts/NotoSans-Regular.ttf",
        "C:\\Windows\\Fonts\\arial.ttf",
        "C:\\Windows\\Fonts\\tahoma.ttf",
        "/System/Library/Fonts/Supplemental/Arial.ttf",
        "/Library/Fonts/Arial.ttf",
    ];
    const BOLD_PATHS: &[&str] = &[
        "/usr/share/fonts/liberation/LiberationSans-Bold.ttf",
        "/usr/share/fonts/TTF/LiberationSans-Bold.ttf",
        "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf",
        "/usr/share/fonts/truetype/liberation2/LiberationSans-Bold.ttf",
        "/usr/share/fonts/liberation-sans/LiberationSans-Bold.ttf",
        "/usr/share/fonts/liberation-sans-fonts/LiberationSans-Bold.ttf",
        "/usr/share/fonts/noto/NotoSans-Bold.ttf",
        "/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf",
        "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
        "/usr/share/fonts/dejavu/DejaVuSans-Bold.ttf",
        "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans-Bold.ttf",
        "/system/fonts/Roboto-Bold.ttf",
        "/system/fonts/NotoSans-Bold.ttf",
        "C:\\Windows\\Fonts\\arialbd.ttf",
        "C:\\Windows\\Fonts\\tahomabd.ttf",
        "/System/Library/Fonts/Supplemental/Arial Bold.ttf",
        "/Library/Fonts/Arial Bold.ttf",
    ];
    cache.regular = load_system_ttf(REGULAR_PATHS, assets);
    cache.bold = load_system_ttf(BOLD_PATHS, assets);
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn resolve_text(
    mut commands: Commands,
    fonts: Res<SpriteFonts>,
    scalable_fonts: Option<Res<ScalableFonts>>,
    words: Option<Res<GlyphWords>>,
    q: Query<(
        Entity,
        Ref<SpriteText>,
        Option<Ref<SpriteTextStyle>>,
        Option<Ref<ScalableText>>,
        Option<&SpriteLaid>,
    )>,
    ui_scale: Option<Res<UiScale>>,
    canvas: Option<Res<StockTextCanvas>>,
    window: Query<&Window, With<PrimaryWindow>>,
    mut last_px: Local<f32>,
    children: Query<&Children>,
    mut images: Query<&mut ImageNode>,
    mut texts: Query<&mut TextColor, With<Text>>,
    mut rules: Query<&mut BackgroundColor, With<UnderlineRule>>,
) {
    // Physical pixels per logical px (UI scale x the window's scale factor).
    let px = (ui_scale.map_or(1.0, |u| u.0) * window.single().map_or(1.0, |w| w.scale_factor())).max(0.1);
    let px_changed = (*last_px - px).abs() > 1e-4;
    *last_px = px;
    let all = fonts.is_changed()
        || px_changed
        || words.as_ref().is_some_and(|w| w.is_changed())
        || canvas.as_ref().is_some_and(|c| c.is_changed());
    let no_canvas = StockTextCanvas::default();
    let canvas = canvas.as_deref().unwrap_or(&no_canvas);
    let whole_window = StockTextCanvas(window.single().ok().map(|w| {
        let size = w.physical_size().as_vec2() / px;
        crate::render::stock_font::StockCanvas { hud: size, window: size, sheet: size.max(Vec2::ONE), fit: crate::shared::settings::HudFit::Stretched }
    }));
    for (e, t, style, scalable, laid) in &q {
        let dirty = all
            || t.is_changed()
            || style.as_ref().is_some_and(|s| s.is_changed())
            || scalable.as_ref().is_some_and(|s| s.is_added());
        if !dirty {
            continue;
        }
        // Only the colour changed: recolour what is there.
        let only_colour = !all
            && !style.as_ref().is_some_and(|s| s.is_changed())
            && !scalable.as_ref().is_some_and(|s| s.is_added())
            && laid.is_some_and(|l| l.text == t.text && l.size == t.size && !l.mixed);
        if only_colour {
            let laid = laid.unwrap();
            for (i, kid) in children.get(e).into_iter().flat_map(|c| c.iter()).enumerate() {
                if let Ok(mut img) = images.get_mut(kid) {
                    let want = if laid.untinted.get(i).copied().unwrap_or(false) { Color::WHITE } else { t.color };
                    if img.color != want {
                        img.color = want;
                    }
                } else if let Ok(mut c) = texts.get_mut(kid)
                    && c.0 != t.color
                {
                    c.0 = t.color;
                } else if let Ok(mut rule) = rules.get_mut(kid)
                    && rule.0 != t.color
                {
                    rule.0 = t.color;
                }
            }
            continue;
        }
        // Plain `sprite_text` (the HUD's) draws pictures tinted like the rest and shows no
        // glyph words; a `SpriteTextStyle` opts in to both. Its size and font are chosen by
        // `SpriteFonts::crisp_plain` below, not by a role.
        let styled = style.is_some();
        let style = style.as_deref().cloned().unwrap_or_default();
        let existing: Vec<Entity> = children
            .get(e)
            .map(|children| children.iter().collect())
            .unwrap_or_default();
        // Text is drawn crisp: a font and whole multiple that put glyph texels on whole physical
        // pixels, so a nearest-sampled sheet shows even strokes. Styled text picks by role and
        // size ([`SpriteFonts::crisp`]). Plain `sprite_text` (the Refit layout's labels, radar
        // captions) has no role and was drawn at exactly its size in the font nearest to it; it
        // keeps that face and takes the whole multiple whose drawn height is nearest to the
        // size, within [`PLAIN_MIN_SHARE`] and [`PLAIN_MAX_SHARE`] ([`SpriteFonts::crisp_plain`]),
        // so it may take another of the mod's fonts when the face has no multiple that close;
        // where no font fits it stays at exactly its size on the fractional path. `native` and
        // `scaled` text keeps its own fractional size.
        // Stock HUD text of an install with a font rule: the rule's font, glyph scale and filter.
        // Text holding a character the font lacks keeps the plain path (the TTF run has no scale).
        let ruled = style
            .stock
            .filter(|_| !style.native && !style.scaled && scalable.is_none())
            .and_then(|role| fonts.stock_choice(role, if style.in_window { &whole_window } else { canvas }, px));
        let marks: &[usize] = if ruled.is_some() { &style.underline } else { &[] };
        let stock = ruled.filter(|(f, ..)| f.font.draws(&t.text));
        let crisp = if stock.is_none() && !style.native && !style.scaled && scalable.is_none() {
            // A sprite font's nominal height carries leading above and below its ink; a
            // label with a readable floor asks for the font that inks as tall as the
            // TTF of that size (`STOCK_INK`), not one of that nominal height.
            let want = t.size * px * if style.min_size { STOCK_INK } else { 1.0 };
            if !styled || style.compact {
                fonts.crisp_plain(t.size, want)
            } else if style.min_size {
                fonts.crisp_at_least(style.role, want)
            } else {
                fonts.crisp(style.role, want)
            }
        } else {
            None
        };
        // The engine's own rule comes before the look's scalable text.
        let font = if let Some((f, ..)) = stock {
            Some(f)
        } else if scalable.is_some() || style.scalable {
            None
        } else if let Some((f, _)) = crisp {
            Some(f)
        } else {
            fonts.for_role(style.role, t.size)
        };
        let Some(f) = font else {
            // The TTF cannot draw the pictures; write the mod's words for them.
            let shown = words.as_ref().filter(|_| styled).map_or_else(|| t.text.clone(), |w| w.display(&t.text));
            let justify = match style.align {
                Align::Left => bevy::text::Justify::Left,
                Align::Center => bevy::text::Justify::Center,
                Align::Right => bevy::text::Justify::Right,
            };
            let ttf_handle = if scalable.is_some() || style.scalable {
                let want_bold = matches!(style.role, Some(FontRole::Medium | FontRole::Large));
                scalable_fonts.as_deref().and_then(|sf| {
                    if want_bold {
                        sf.bold.clone().or_else(|| sf.regular.clone())
                    } else {
                        sf.regular.clone().or_else(|| sf.bold.clone())
                    }
                })
            } else {
                scalable_fonts.as_deref().and_then(|sf| sf.beyond_ascii(&shown))
            };
            let label = (
                Text::new(shown),
                TextFont {
                    font: ttf_handle.map(bevy::text::FontSource::from).unwrap_or_default(),
                    font_size: bevy::text::FontSize::Px(t.size),
                    ..default()
                },
                TextColor(t.color),
                TextLayout::new(
                    justify,
                    if style.wrap.is_some() {
                        // A word wider than the box breaks, as `wrap_lines` does.
                        bevy::text::LineBreak::WordOrCharacter
                    } else {
                        bevy::text::LineBreak::NoWrap
                    },
                ),
                Pickable::IGNORE,
            );
            if let Some(w) = style.wrap {
                // The box is as wide as the text up to `w`; aligned text fills it.
                let node = if style.align == Align::Left {
                    Node { max_width: Val::Px(w), flex_shrink: 0.0, ..default() }
                } else {
                    Node { width: Val::Px(w), flex_shrink: 0.0, ..default() }
                };
                commands.entity(e).insert(node);
            }
            // Plain `sprite_text` carries no `Node` of its own (the glyph path adds one): without
            // it the TTF child is outside the UI tree and nothing is drawn (an install with no
            // loadable sprite font, such as Armada I's).
            commands.entity(e).insert_if_new(Node { flex_shrink: 0.0, ..default() });
            commands.entity(e).insert(SpriteLaid { text: t.text.clone(), size: t.size, untinted: Vec::new(), mixed: false });
            if let Some(&child) = existing.first().filter(|child| texts.contains(**child)) {
                commands.entity(child).insert(label);
                for &stale in &existing[1..] {
                    commands.entity(stale).despawn();
                }
            } else {
                for stale in existing {
                    commands.entity(stale).despawn();
                }
                commands.entity(e).with_child(label);
            }
            continue;
        };
        // A character the font lacks is drawn in the TTF, not as `?` (ADR 0007 T4).
        if t.text.chars().any(|c| f.font.lacks(c)) {
            let (unit, inv) = if let Some((_, k)) = crisp {
                (k as f32, 1.0 / px)
            } else if style.native {
                (1.0, 1.0)
            } else {
                (t.size / f.font.height(), 1.0)
            };
            spawn_mixed(&mut commands, e, f, &t, &style, unit, inv, crisp.is_some(), styled, scalable_fonts.as_deref(), marks);
            continue;
        }
        // `inv` turns the layout's units into logical px (physical for crisp text).
        let stock_pen = fonts.rule.map_or(Pen::Float, FontRule::pen);
        let (lay, inv) = if let Some((_, _, k)) = stock {
            (f.font.layout_block_xy(&t.text, k, stock_pen, style.wrap.map(|w| w * px), style.align), 1.0 / px)
        } else if let Some((_, k)) = crisp {
            (f.font.layout_physical(&t.text, k, style.wrap.map(|w| w * px), style.align), 1.0 / px)
        } else {
            let scale = if style.native { 1.0 } else { t.size / f.font.height() };
            (f.font.layout_block(&t.text, scale, style.wrap, style.align), 1.0)
        };
        let physical = crisp.is_some() || stock.is_some();
        // The stock path places the line box in its rectangle (R0 of the placement rule):
        // absolute, at a whole-pixel offset that may be negative; nothing is clipped.
        let placed = stock
            .and(style.place)
            .filter(|p| p.rect.x > 0.0 && p.rect.y > 0.0)
            .map(|p| snap(place_offset(&p, Vec2::new(lay.width, lay.height), px)));
        commands.entity(e).insert(Node {
            position_type: if placed.is_some() { PositionType::Absolute } else { PositionType::Relative },
            left: placed.map_or(Val::Auto, |o| Val::Px(o.x * inv)),
            width: Val::Px(if physical { lay.width * inv } else { lay.width.ceil() }),
            height: Val::Px(if physical { lay.height * inv } else { lay.height.ceil() }),
            // The taller font of a floored label sits on the TTF's baseline (A2 stock,
            // measured: its ink ends 3 px lower at 18 px without this).
            top: Val::Px(match placed {
                Some(o) => o.y * inv,
                None if stock.is_none() && crisp.is_some() && style.min_size && !style.in_box => -t.size * STOCK_LIFT,
                None => 0.0,
            }),
            flex_shrink: 0.0,
            ..default()
        });
        let mut used = 0;
        let mut untinted = Vec::new();
        for q in &lay.quads {
            let picture = styled && !style.tint_all && f.coloured.contains(&q.code);
            let colour = if picture { Color::WHITE } else { t.color };
            let filter = match stock {
                Some((_, choice, _)) => choice.filter,
                None if style.stock.is_some() => f.declared_filter(q.page),
                None => GlyphFilter::Nearest,
            };
            let Some(glyph) = glyph_node(f, q, inv, physical, colour, filter) else {
                continue;
            };
            untinted.push(picture);
            if let Some(&child) = existing.get(used).filter(|child| images.contains(**child)) {
                commands.entity(child).insert(glyph);
            } else {
                if let Some(&stale) = existing.get(used) {
                    commands.entity(stale).despawn();
                }
                commands.entity(e).with_child(glyph);
            }
            used += 1;
        }
        for &stale in existing.iter().skip(used) {
            commands.entity(stale).despawn();
        }
        if !marks.is_empty() {
            // The scale and wrap `lay` was laid out with.
            let (k, wrap) = match (stock, crisp) {
                (Some((_, _, k)), _) => (k, style.wrap.map(|w| w * px)),
                (None, Some((_, k))) => (Vec2::splat(k as f32), style.wrap.map(|w| w * px)),
                (None, None) => (Vec2::splat(if style.native { 1.0 } else { t.size / f.font.height() }), style.wrap),
            };
            for r in f.font.underline_rects(&t.text, marks, k, if stock.is_some() { stock_pen } else { Pen::Plain }, wrap, style.align) {
                let r = if physical { r.map(f32::round) } else { r };
                commands.entity(e).with_child((
                    UnderlineRule,
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Px(r[0] * inv),
                        top: Val::Px(r[1] * inv),
                        width: Val::Px(r[2] * inv),
                        height: Val::Px(r[3] * inv),
                        ..default()
                    },
                    BackgroundColor(t.color),
                    Pickable::IGNORE,
                ));
            }
        }
        commands.entity(e).insert(SpriteLaid { text: t.text.clone(), size: t.size, untinted, mixed: false });
    }
}

/// `wrap_parent` text wraps to its parent's content width once it is wider (from the
/// last frame's layout); a changed text starts unwrapped again.
fn fit_wrap(
    mut q: Query<(&ChildOf, &ComputedNode, &mut SpriteTextStyle, Ref<SpriteText>)>,
    parents: Query<&ComputedNode>,
) {
    for (parent, node, mut style, text) in &mut q {
        if !style.wrap_parent {
            continue;
        }
        let Ok(p) = parents.get(parent.parent()) else { continue };
        let k = p.inverse_scale_factor();
        let (pad, border) = (p.padding(), p.border());
        let avail = p.size().x * k - (pad.min_inset.x + pad.max_inset.x + border.min_inset.x + border.max_inset.x) * k;
        let own = node.size().x * node.inverse_scale_factor();
        let want = if avail > 1.0 && own > avail + 0.5 {
            Some(avail.floor())
        } else if text.is_changed() {
            None
        } else {
            style.wrap
        };
        if style.wrap != want {
            style.wrap = want;
        }
    }
}

pub struct SpriteFontPlugin;

impl Plugin for SpriteFontPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SpriteFonts>()
            .init_resource::<ScalableFonts>()
            .init_resource::<GlyphWords>()
            .add_systems(Update, fit_wrap)
            .add_systems(
                PostUpdate,
                (load_glyph_words, load_fonts, load_scalable_fonts, apply_stock_roles, resolve_text)
                    .chain()
                    .before(bevy::ui::UiSystems::Prepare)
                    .before(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "sprite_table\n@referenceWidth=256\n@referenceHeight=128\n\n@animation f_a_uv\noffset 3 0.0 step\n@keyframes\n0\t0\t# \n10\t0\t#!\n20\t0\t#\"\n\n@animation f_a_w\nwidth 3 0.0 step\n@keyframes\n5\n8.5\n6\n\n@animation f_b_uv\noffset 2 0.0 step\n@keyframes\n0\t30\n12\t30\n\n@animation f_b_w\nwidth 2 0.0 step\n@keyframes\n7\n9\n\npagea\ttex_a\t\t0\t0\t0\t12\t@anim=f_a_uv\t@anim=f_a_w\npageb\ttex_b\t\t0\t0\t0\t12\t@anim=f_b_uv\t@anim=f_b_w\n";

    #[test]
    fn parse_reads_pages_as_one_continuing_table() {
        let f = SpriteFont::parse("F", SAMPLE).unwrap();
        assert_eq!(
            (f.reference(0), f.pages.len(), f.len(), f.height()),
            (Some([256.0, 128.0]), 2, 5, 12.0)
        );
        assert_eq!(
            f.glyph(0x21),
            Some((
                0,
                GlyphEntry {
                    x: 10.0,
                    y: 0.0,
                    // Written 8.5: a width counts as a whole number.
                    w: 8.0
                }
            ))
        );
        // Code 0x23 is the first of page b.
        assert_eq!(
            f.glyph(0x23),
            Some((
                1,
                GlyphEntry {
                    x: 0.0,
                    y: 30.0,
                    w: 7.0
                }
            ))
        );
        assert_eq!(f.glyph(0x24).map(|g| g.1.w), Some(9.0));
        assert_eq!((f.glyph(0x25), f.glyph(0x1f)), (None, None));
    }

    #[test]
    fn layout_advances_by_glyph_width_and_breaks_lines() {
        let f = SpriteFont::parse("F", SAMPLE).unwrap();
        let l = f.layout(" !\n\"", 2.0);
        let rects: Vec<[f32; 4]> = l.quads.iter().map(|q| q.rect).collect();
        assert_eq!(
            rects,
            [
                [0.0, 0.0, 10.0, 24.0],
                [10.0, 0.0, 16.0, 24.0],
                [0.0, 24.0, 12.0, 24.0]
            ]
        );
        assert_eq!((l.width, l.height), (26.0, 48.0));
        assert_eq!(l.quads[1].src, [10.0, 0.0, 8.0, 12.0]);
        // A code the table lacks falls back to `?`, which this table lacks too: skipped.
        assert_eq!(f.layout("~", 1.0).quads.len(), 0);
    }

    #[test]
    fn windows_1252_maps_the_games_bytes() {
        assert_eq!(
            (
                windows_1252('A'),
                windows_1252('\u{e9}'),
                windows_1252('\u{2122}'),
                windows_1252('\u{4e2d}')
            ),
            (b'A', 0xe9, 0x99, b'?')
        );
    }

    #[test]
    fn nearest_font_by_height() {
        let mut fonts = SpriteFonts::default();
        assert!(fonts.pick(12.0).is_none());
        for (n, h) in [("S", 14.0), ("L", 23.0)] {
            let mut f = SpriteFont::parse(n, SAMPLE).unwrap();
            f.pages[0].height = h;
            fonts.fonts.insert(
                n.into(),
                LoadedFont::new(f, vec![]),
            );
        }
        assert_eq!(fonts.pick(12.0).unwrap().font.name, "S");
        assert_eq!(fonts.pick(22.0).unwrap().font.name, "L");
    }

    /// Resolves to glyph nodes with a font, to a plain `Text` without one.
    #[test]
    fn sprite_text_resolves_both_ways() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<SpriteFonts>()
            .add_systems(Update, resolve_text);
        let e = app
            .world_mut()
            .spawn(sprite_text("Hi", 12.0, Color::WHITE))
            .id();
        app.update();
        let kids = app.world().get::<Children>(e).unwrap();
        assert_eq!(
            app.world().get::<Text>(kids[0]).map(|t| t.0.as_str()),
            Some("Hi")
        );

        let mut f = SpriteFont::parse("F", SAMPLE).unwrap();
        f.set_reference(None);
        app.world_mut().resource_mut::<SpriteFonts>().fonts.insert(
            "F".into(),
            LoadedFont::new(
                f,
                vec![
                    (Handle::default(), UVec2::new(256, 128)),
                    (Handle::default(), UVec2::new(256, 128)),
                ],
            ),
        );
        let e = app
            .world_mut()
            .spawn(sprite_text("  ", 12.0, Color::WHITE))
            .id();
        app.update();
        let kids = app.world().get::<Children>(e).unwrap();
        assert_eq!(kids.len(), 2);
        assert!(
            app.world()
                .get::<ImageNode>(kids[0])
                .is_some_and(|i| i.rect.is_some())
        );
    }

    fn test_font() -> LoadedFont {
        LoadedFont::new(
            SpriteFont::parse("F", SAMPLE).unwrap(),
            vec![
                (Handle::default(), UVec2::new(256, 128)),
                (Handle::default(), UVec2::new(256, 128)),
            ],
        )
    }

    /// A floored stock label sits lifted onto the TTF baseline; one centred in its box
    /// by its parent is not lifted (the lift would move it off the centre).
    #[test]
    fn text_centred_in_its_box_is_not_lifted() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins).init_resource::<SpriteFonts>().add_systems(Update, resolve_text);
        app.world_mut().resource_mut::<SpriteFonts>().fonts.insert("F".into(), test_font());
        let plain = SpriteTextStyle::default().stock_label();
        let lifted = app.world_mut().spawn(sprite_text_styled("!!", 18.0, Color::WHITE, plain.clone())).id();
        let centred = app.world_mut().spawn(sprite_text_styled("!!", 18.0, Color::WHITE, plain.centered_in_box())).id();
        app.update();
        let top = |app: &App, e: Entity| app.world().get::<Node>(e).unwrap().top;
        assert!(matches!(top(&app, lifted), Val::Px(t) if t < 0.0), "the floored label keeps its lift");
        assert_eq!(top(&app, centred), Val::Px(0.0));
    }

    #[test]
    fn changing_sprite_text_reuses_glyphs_and_removes_only_surplus() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<SpriteFonts>()
            .add_systems(Update, resolve_text);
        app.world_mut()
            .resource_mut::<SpriteFonts>()
            .fonts
            .insert("F".into(), test_font());
        let label = app
            .world_mut()
            .spawn(sprite_text(" !", 12.0, Color::WHITE))
            .id();
        app.update();
        let original: Vec<Entity> = app
            .world()
            .get::<Children>(label)
            .unwrap()
            .iter()
            .collect();

        app.world_mut().get_mut::<SpriteText>(label).unwrap().text = "!!".into();
        app.update();
        let same: Vec<Entity> = app
            .world()
            .get::<Children>(label)
            .unwrap()
            .iter()
            .collect();
        assert_eq!(same, original);
        // Crisp text: the second glyph starts one glyph's width on.
        assert_eq!(app.world().get::<Node>(same[1]).unwrap().left, Val::Px(8.0));
        assert_eq!(
            app.world().get::<ImageNode>(same[0]).unwrap().rect,
            Some(Rect::new(10.0, 0.0, 18.0, 12.0))
        );

        app.world_mut().get_mut::<SpriteText>(label).unwrap().text = "!!#".into();
        app.update();
        let longer: Vec<Entity> = app
            .world()
            .get::<Children>(label)
            .unwrap()
            .iter()
            .collect();
        assert_eq!(&longer[..2], &original);
        assert_eq!(longer.len(), 3);
        assert!(app.world().get::<Pickable>(longer[2]).is_some());

        app.world_mut().get_mut::<SpriteText>(label).unwrap().text = "!".into();
        app.update();
        let shorter: Vec<Entity> = app
            .world()
            .get::<Children>(label)
            .unwrap()
            .iter()
            .collect();
        assert_eq!(shorter, vec![original[0]]);
        assert!(app.world().get_entity(original[1]).is_err());
        assert!(app.world().get_entity(longer[2]).is_err());
    }

    #[test]
    fn fallback_text_keeps_its_child_for_number_updates() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<SpriteFonts>()
            .add_systems(Update, resolve_text);
        let label = app
            .world_mut()
            .spawn(sprite_text("123", 12.0, Color::WHITE))
            .id();
        app.update();
        let child = app.world().get::<Children>(label).unwrap()[0];
        app.world_mut().get_mut::<SpriteText>(label).unwrap().text = "99".into();
        app.update();
        assert_eq!(app.world().get::<Children>(label).unwrap().len(), 1);
        assert_eq!(app.world().get::<Children>(label).unwrap()[0], child);
        assert_eq!(app.world().get::<Text>(child).unwrap().0, "99");
    }

    #[test]
    fn scalable_text_uses_ttf_with_valid_sprite_fonts_and_reuses_number_child() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<SpriteFonts>()
            .add_systems(Update, resolve_text);
        app.world_mut()
            .resource_mut::<SpriteFonts>()
            .fonts
            .insert("F".into(), test_font());
        let label = app
            .world_mut()
            .spawn(sprite_text("!!", 18.0, Color::WHITE))
            .id();
        app.update();
        assert_eq!(app.world().get::<Children>(label).unwrap().len(), 2);
        assert!(
            app.world()
                .get::<Children>(label)
                .unwrap()
                .iter()
                .all(|e| app.world().get::<ImageNode>(e).is_some())
        );

        // A late opt-in must resolve without changing SpriteText itself.
        app.world_mut().entity_mut(label).insert(ScalableText);
        app.update();
        let child = app.world().get::<Children>(label).unwrap()[0];
        assert_eq!(app.world().get::<Children>(label).unwrap().len(), 1);
        assert!(app.world().get::<ImageNode>(child).is_none());
        assert_eq!(app.world().get::<Text>(child).unwrap().0, "!!");
        assert_eq!(
            app.world().get::<TextFont>(child).unwrap().font_size,
            bevy::text::FontSize::Px(18.0)
        );

        app.world_mut().get_mut::<SpriteText>(label).unwrap().text = "99".into();
        app.update();
        assert_eq!(app.world().get::<Children>(label).unwrap()[0], child);
        assert_eq!(app.world().get::<Text>(child).unwrap().0, "99");
    }

    #[test]
    fn hud_label_style_is_crisp_wrapped_inside_its_cell_and_not_below_its_floor() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins).init_resource::<SpriteFonts>().add_systems(Update, resolve_text);
        app.world_mut().resource_mut::<SpriteFonts>().fonts.insert("F".into(), test_font());
        let cell = 52.0;
        let style = SpriteTextStyle::default().centered().wrapped(cell);
        let plain = app.world_mut().spawn(sprite_text_styled("!!!!!!!!!!", 18.0, Color::WHITE, style.clone())).id();
        let floored = app.world_mut().spawn(sprite_text_styled("!!!!!!!!!!", 18.0, Color::WHITE, style.at_least_size())).id();
        app.update();
        let node = |e: Entity| app.world().get::<Node>(e).unwrap().clone();
        for e in [plain, floored] {
            let kids = app.world().get::<Children>(e).unwrap();
            assert!(kids.iter().all(|k| app.world().get::<ImageNode>(k).is_some()), "glyphs, not TTF text");
            let Val::Px(w) = node(e).width else { panic!("width") };
            assert!(w <= cell + 0.01, "label wider than the cell: {w}");
        }
        // The 12 px font at 1x is under the 18 px asked for; the floor takes 2x.
        let one = |app: &mut App, s: SpriteTextStyle| app.world_mut().spawn(sprite_text_styled("!", 18.0, Color::WHITE, s)).id();
        let (a, b) = (one(&mut app, SpriteTextStyle::default()), one(&mut app, SpriteTextStyle::default().at_least_size()));
        app.update();
        let h = |e| match app.world().get::<Node>(e).unwrap().height { Val::Px(h) => h, _ => panic!("height") };
        assert!(h(a) < 18.0, "{}", h(a));
        assert!(h(b) >= 18.0, "{}", h(b));
    }

    /// A map's object names are free text: characters outside Windows-1252 (and astral ones)
    /// lay out as `?`/fallback runs without a panic, upper-cased as the HUD card does.
    #[test]
    fn non_ascii_object_names_lay_out_without_panicking() {
        let f = SpriteFont::parse("F", SAMPLE).unwrap();
        for name in ["Ångström Ω-2 \u{1F680}", "ß straße", "İstanbul", "\u{0}\u{7f}\u{80}\u{ff}\u{100}", ""] {
            for text in [name.to_owned(), name.to_uppercase(), name.chars().take(5).collect()] {
                let _ = f.layout(&text, 2.0);
                let _ = f.layout_block(&text, 2.0, Some(40.0), Align::Left);
                let _ = f.measure(&text, 2.0);
                let _ = f.runs(&text);
            }
        }
    }

    #[test]
    fn a_font_lacks_what_it_cannot_draw_and_runs_split_there() {
        let f = SpriteFont::parse("F", SAMPLE).unwrap();
        // The sample covers 0x20 to 0x24.
        for c in [' ', '!', '"', '#', '$', '?', '\n'] {
            assert!(!f.lacks(c), "{c:?}");
        }
        for c in ['A', '\u{e9}', '\u{20ac}', '\u{4e2d}'] {
            assert!(f.lacks(c), "{c:?}");
        }
        assert_eq!(
            f.runs("!!ab\u{4e2d}!"),
            vec![(false, "!!".to_owned()), (true, "ab\u{4e2d}".to_owned()), (false, "!".to_owned())]
        );
        assert!(f.runs("").is_empty());
    }

    /// Every letter of Windows-1252 above ASCII that a Western European text can
    /// hold (German, French, Spanish, Italian, Portuguese, the Nordic languages).
    fn western_letters() -> Vec<char> {
        (0xc0u32..=0xff).chain([0x8a, 0x8c, 0x8e, 0x9a, 0x9c, 0x9e, 0x9f, 0xaa, 0xba]).filter(|u| !matches!(*u, 0xd7 | 0xf7)).map(|u| sta_content::strings::decode_text(&[u as u8]).chars().next().unwrap()).collect()
    }

    /// An authored font in Armada II's form with a full table (0x20 to 0xff) on two pages,
    /// as the stock fonts of the larger sizes are built: the first page is `first` glyphs on
    /// a 64 x 64 sheet, the second holds the rest on a sheet half as high, and each page
    /// line has its own reference size above it. Cells are 4 x 4, sixteen to a row.
    fn two_page_font(first: usize) -> SpriteFont {
        SpriteFont::parse("two", &two_page_text(first)).expect("authored two-page font")
    }

    fn two_page_text(first: usize) -> String {
        let strips = |id: &str, n: usize| {
            let mut s = format!("@animation {id}_uv\noffset {n} 0.0 step\n@keyframes\n");
            for i in 0..n {
                s += &format!("{}\t{}\n", (i % 16) * 4, (i / 16) * 4);
            }
            s += &format!("\n@animation {id}_w\nwidth {n} 0.0 step\n@keyframes\n");
            for _ in 0..n {
                s += "3\n";
            }
            s
        };
        format!(
            "sprite_table\n@referenceWidth=64\n@referenceHeight=64\n@tmaterial=font\n\n{}\npagea\tfa\t0\t0\t0\t4\t@anim=fa_uv\t@anim=fa_w\r\n\n@referenceWidth=64\n@referenceHeight=32\n@tmaterial=font\n\n{}\npageb\tfb\t0\t0\t0\t4\t@anim=fb_uv\t@anim=fb_w\n",
            strips("fa", first),
            strips("fb", 224 - first)
        )
    }

    /// The fault behind umlauts drawn as another sign or as a gap in the larger font sizes:
    /// a font's later page has a reference size of its own, and its glyphs must be cut from
    /// the sheet with that size, not with the first page's.
    #[test]
    fn each_page_cuts_its_glyphs_with_its_own_reference_size() {
        // The second page starts at 0xc0, so every accented letter lives on it.
        let f = two_page_font(0xc0 - 0x20);
        assert_eq!((f.reference(0), f.reference(1)), (Some([64.0, 64.0]), Some([64.0, 32.0])));
        let sheets = [UVec2::new(64, 64), UVec2::new(64, 32)];
        for ch in western_letters() {
            let lay = f.layout(&ch.to_string(), 1.0);
            let q = lay.quads[0];
            assert_eq!(q.code, windows_1252(ch), "{ch}");
            let (page, g) = f.glyph(q.code).unwrap();
            assert_eq!(q.page, page, "{ch}");
            // Reference and sheet sizes are equal per page: the cell is cut where the strips say.
            let cut = texel_rect(f.reference(q.page), sheets[q.page], q.src);
            assert_eq!(cut, Rect::new(g.x, g.y, g.x + 3.0, g.y + 4.0), "{ch} ({:#x}) is cut from the wrong place of page {page}", q.code);
        }
        // A sheet stored at twice its reference size is scaled on both axes, per page.
        let q = f.layout("\u{fc}", 1.0).quads[0];
        let g = f.glyph(0xfc).unwrap().1;
        assert_eq!(texel_rect(f.reference(q.page), UVec2::new(128, 64), q.src), Rect::new(g.x * 2.0, g.y * 2.0, (g.x + 3.0) * 2.0, (g.y + 4.0) * 2.0));
    }

    /// A page line with no reference size above it takes none (the sheet's own size stands
    /// in), and a size declared for a later page does not reach back to it.
    #[test]
    fn a_reference_size_applies_from_its_line_on() {
        let text = SAMPLE.replace("@referenceWidth=256\n@referenceHeight=128\n", "").replace("pageb\t", "@referenceWidth=256\n@referenceHeight=128\npageb\t");
        let f = SpriteFont::parse("F", &text).unwrap();
        assert_eq!((f.reference(0), f.reference(1)), (None, Some([256.0, 128.0])));
    }

    /// A cell with a width and no ink is a letter the font was not drawn with: it counts as
    /// lacking, so the text falls to the scalable font instead of showing a gap. The space
    /// and cells with ink stay the font's.
    #[test]
    fn an_empty_cell_counts_as_a_letter_the_font_lacks() {
        let mut f = two_page_font(0xc0 - 0x20);
        let sheets = [UVec2::new(64, 64), UVec2::new(64, 32)];
        // Ink in every cell of both sheets, except three letters, a letter's code the font
        // uses for a picture, a spacer, a sign that is no letter, and the space.
        let pictures = GlyphWords::parse("[Glyphs]\nD8 = Picture\n");
        let empty = [0xe5u8, 0xeb, 0xf8, 0xd8, b'$', 0xa2, b' '];
        let mut pixels: Vec<Vec<u8>> = sheets.iter().map(|s| vec![0u8; (s.x * s.y * 4) as usize]).collect();
        for code in FIRST_CODE..=255u8 {
            let (page, g) = f.glyph(code).unwrap();
            if empty.contains(&code) {
                continue;
            }
            let i = ((g.y as usize + 1) * sheets[page].x as usize + g.x as usize + 1) * 4;
            pixels[page][i..i + 4].copy_from_slice(&[255; 4]);
        }
        // A faint stray pixel in an otherwise empty cell is no glyph.
        let (page, g) = f.glyph(0xeb).unwrap();
        let i = ((g.y as usize + 1) * sheets[page].x as usize + g.x as usize + 1) * 4;
        pixels[page][i..i + 4].copy_from_slice(&[64, 64, 64, 255]);
        // A thin letter as faint as that, but of two pixels, is one.
        let (page, g) = f.glyph(b'l').unwrap();
        let i = ((g.y as usize + 1) * sheets[page].x as usize + g.x as usize + 1) * 4;
        pixels[page][i..i + 8].copy_from_slice(&[64, 64, 64, 255, 64, 64, 64, 255]);
        assert!(western_letters().into_iter().all(|c| !f.lacks(c)), "nothing is known to be empty before the sheets are read");
        for (page, px) in pixels.iter().enumerate() {
            f.mark_blank(page, sheets[page], px, &pictures);
        }
        assert_eq!(f.blank, BTreeSet::from([0xe5, 0xeb, 0xf8]));
        for ch in western_letters() {
            assert_eq!(f.lacks(ch), matches!(ch, '\u{e5}' | '\u{eb}' | '\u{f8}'), "{ch}");
        }
        // What is empty on purpose stays a gap of its own width in the font.
        for ch in ['$', '\u{d8}', '\u{a2}'] {
            assert!(!f.lacks(ch), "{ch}");
            assert_eq!(f.layout(&ch.to_string(), 1.0).width, 3.0, "{ch}");
        }
        assert_eq!(f.runs("250$125"), vec![(false, "250$125".to_owned())]);
        assert!(!f.lacks(' ') && !f.lacks('\u{a0}'));
        assert_eq!(f.runs("Bl\u{e5}b\u{e6}r"), vec![(false, "Bl".to_owned()), (true, "\u{e5}".to_owned()), (false, "b\u{e6}r".to_owned())]);
    }

    /// Loading a mounted mod's fonts looks for their empty letters, after its glyph table: a code the table names is
    /// not borrowed. The table is read as Windows-1252 when it is not UTF-8.
    #[test]
    fn loading_the_fonts_marks_empty_letters_and_keeps_the_glyph_tables_codes() {
        let dir = std::env::temp_dir().join(format!("sta64-blankfont-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for d in ["Sprites", "Textures/RGB"] {
            std::fs::create_dir_all(dir.join(d)).unwrap();
        }
        let first = 0xc0 - 0x20;
        std::fs::write(dir.join("Sprites/font.spr"), two_page_text(first)).unwrap();
        std::fs::write(dir.join("ui.ini"), b"[Glyphs]\nD8 = Gr\xfcn\n").unwrap();
        let f = two_page_font(first);
        for (page, (name, w, h)) in [("fa", 64u16, 64u16), ("fb", 64, 32)].into_iter().enumerate() {
            let mut px = vec![0u8; usize::from(w) * usize::from(h) * 4];
            for code in (FIRST_CODE..=255).filter(|c| ![0xd8, 0xf8].contains(c)) {
                let (p, g) = f.glyph(code).unwrap();
                if p == page {
                    let i = ((g.y as usize + 1) * usize::from(w) + g.x as usize + 1) * 4;
                    px[i..i + 4].copy_from_slice(&[255; 4]);
                }
            }
            // Uncompressed, 32 bits, top row first.
            let mut tga = vec![0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0];
            tga.extend(w.to_le_bytes());
            tga.extend(h.to_le_bytes());
            tga.extend([32, 0x28]);
            tga.extend(px);
            std::fs::write(dir.join(format!("Textures/RGB/{name}.tga")), tga).unwrap();
        }
        let mut vfs = Vfs::default();
        vfs.push_dir("root".into(), dir.clone()).unwrap();
        let mut app = App::new();
        app.add_plugins(MinimalPlugins).init_resource::<Assets<Image>>().init_resource::<SpriteFonts>().init_resource::<GlyphWords>();
        app.insert_resource(Mounted(vfs)).add_systems(Update, (load_glyph_words, load_fonts).chain());
        app.update();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(app.world().resource::<GlyphWords>().0.get(&0xd8).map(String::as_str), Some("Gr\u{fc}n"));
        assert_eq!(app.world().resource::<SpriteFonts>().fonts["font"].font.blank, BTreeSet::from([0xf8]));
    }

    /// Install-gated: in every install's fonts that load, each page's reference size has
    /// the proportions of its own texture (a later page cut with the first page's size
    /// does not), and every Western European letter is either drawn from a cell with ink
    /// inside its sheet or counted as lacking, so it is drawn in the scalable font.
    #[test]
    fn installed_fonts_draw_every_western_letter_or_hand_it_to_the_scalable_font() {
        for (label, root, m) in installs() {
            let Ok(vfs) = Vfs::mount_install(&root, m.as_deref()) else {
                eprintln!("{label}: skipped");
                continue;
            };
            let pictures = glyph_words(&vfs);
            for mut f in read_fonts(&vfs) {
                let decoded: Vec<_> = f.pages.iter().filter_map(|p| decode_page(&vfs, &p.texture)).collect();
                if decoded.len() != f.pages.len() || !decoded.iter().enumerate().all(|(i, (px, size))| page_fit(&f, i, *size, px).is_none_or(|v| v >= MIN_FIT)) {
                    continue;
                }
                for (i, (px, size)) in decoded.iter().enumerate() {
                    if let Some([rw, rh]) = f.reference(i) {
                        let (sheet, declared) = (size.x as f32 / size.y as f32, rw / rh);
                        assert!((sheet / declared - 1.0).abs() < 0.03, "{label}: {} page {i} is {size} but is read in {rw} x {rh}", f.name);
                    }
                    f.mark_blank(i, *size, px, &pictures);
                }
                assert!(f.blank.iter().all(|c| is_letter(*c) && !pictures.0.contains_key(c)), "{label}: {} borrows a picture or a spacer", f.name);
                // No basic letter that has any ink is mistaken for an empty cell.
                let lost: Vec<(char, u32)> = f.blank.iter().filter(|c| c.is_ascii_graphic()).map(|c| {
                    let (page, g) = f.glyph(*c).unwrap();
                    let (px, size) = &decoded[page];
                    let r = texel_rect(f.reference(page), *size, [g.x, g.y, g.w, f.pages[page].height]);
                    let lightest = (r.min.y.round() as i64..r.max.y.round() as i64).flat_map(|y| (r.min.x.round() as i64..r.max.x.round() as i64).map(move |x| (x, y))).map(|(x, y)| light(*size, px, x, y)).max();
                    (char::from(*c), lightest.unwrap_or(0))
                }).filter(|(_, l)| *l > INK_LIGHT).collect();
                assert!(lost.is_empty(), "{label}: {} lost {lost:?}", f.name);
                let (mut own, mut handed) = (0, 0);
                for ch in western_letters().into_iter().filter(|c| !pictures.0.contains_key(&windows_1252(*c))) {
                    if f.lacks(ch) {
                        handed += 1;
                        continue;
                    }
                    own += 1;
                    let q = f.layout(&ch.to_string(), 1.0).quads[0];
                    let (px, size) = &decoded[q.page];
                    let r = texel_rect(f.reference(q.page), *size, q.src);
                    assert!(r.min.x >= 0.0 && r.min.y >= 0.0 && r.max.x <= size.x as f32 + 0.5 && r.max.y <= size.y as f32 + 0.5, "{label}: {} cuts {:#x} outside its sheet", f.name, q.code);
                    // A glyph has height; a stray pixel is not one.
                    let rows = (r.min.y.round() as i64..r.max.y.round() as i64).filter(|y| (r.min.x.round() as i64..r.max.x.round() as i64).any(|x| has_ink(*size, px, x, *y))).count();
                    assert!(rows as f32 >= (r.max.y - r.min.y) / 8.0, "{label}: {} would draw {:#x} as a gap", f.name, q.code);
                }
                eprintln!("{label}: {}: {own} letters its own, {handed} from the scalable font", f.name);
            }
        }
    }

    #[test]
    fn a_character_the_font_lacks_is_drawn_in_the_ttf_not_as_a_question_mark() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins).init_resource::<SpriteFonts>().add_systems(Update, resolve_text);
        app.world_mut().resource_mut::<SpriteFonts>().fonts.insert("F".into(), test_font());
        let styled = SpriteTextStyle::default().stock_label();
        let mixed = app.world_mut().spawn(sprite_text_styled("!A\u{4e2d}!", 18.0, Color::WHITE, styled.clone())).id();
        let plain = app.world_mut().spawn(sprite_text_styled("!!", 18.0, Color::WHITE, styled)).id();
        let wrapped = app
            .world_mut()
            .spawn(sprite_text_styled("!! A!", 18.0, Color::WHITE, SpriteTextStyle::default().centered().wrapped(40.0)))
            .id();
        app.update();
        // Every descendant: glyph images and TTF texts.
        let below = |app: &App, root: Entity| {
            let (mut images, mut texts, mut stack) = (0, Vec::new(), vec![root]);
            while let Some(e) = stack.pop() {
                if let Some(kids) = app.world().get::<Children>(e) {
                    stack.extend(kids.iter());
                }
                images += usize::from(app.world().get::<ImageNode>(e).is_some());
                if let Some(t) = app.world().get::<Text>(e) {
                    texts.push((t.0.clone(), app.world().get::<TextFont>(e).unwrap().font_size));
                }
            }
            (images, texts)
        };
        let (images, texts) = below(&app, mixed);
        assert_eq!(images, 2, "the two `!` stay sprite glyphs, no `?` quad for the others");
        assert_eq!(texts, vec![("A\u{4e2d}".to_owned(), bevy::text::FontSize::Px(18.0))]);
        // Text the font can draw is unchanged: sprite glyphs only.
        assert_eq!(below(&app, plain), (2, Vec::new()));
        // Wrapped: rows, the lacking run in the TTF.
        let (images, texts) = below(&app, wrapped);
        assert_eq!(images, 4, "three `!` and the space");
        assert_eq!(texts.len(), 1);
        assert_eq!(texts[0].0, "A");
        // A recolour lays the mixed text out again and reaches the TTF run.
        app.world_mut().get_mut::<SpriteText>(mixed).unwrap().color = Color::BLACK;
        app.update();
        let mut found = false;
        let mut q = app.world_mut().query::<&TextColor>();
        for c in q.iter(app.world()) {
            found |= c.0 == Color::BLACK;
        }
        assert!(found, "the TTF run took the new colour");
    }

    /// Bevy's built-in face holds ASCII only: a lacking letter beyond it is set in the host's sans-serif, in a
    /// label of the sprite font and in one that has no sprite font at all. ASCII keeps the built-in face.
    #[test]
    fn a_lacking_letter_beyond_ascii_takes_the_hosts_face() {
        let host = Assets::<Font>::default().reserve_handle();
        for with_font in [true, false] {
            let mut app = App::new();
            app.add_plugins(MinimalPlugins).init_resource::<SpriteFonts>().add_systems(Update, resolve_text);
            app.insert_resource(ScalableFonts { loaded: true, regular: Some(host.clone()), bold: None });
            if with_font {
                app.world_mut().resource_mut::<SpriteFonts>().fonts.insert("F".into(), test_font());
            }
            app.world_mut().spawn(sprite_text("!\u{c5}!", 18.0, Color::WHITE));
            app.world_mut().spawn(sprite_text("!A!", 18.0, Color::WHITE));
            app.update();
            let mut q = app.world_mut().query::<(&Text, &TextFont)>();
            let faces: Vec<(bool, bool)> = q.iter(app.world()).map(|(t, f)| (t.0.is_ascii(), f.font == bevy::text::FontSource::from(host.clone()))).collect();
            assert_eq!(faces.len(), 2, "one TTF run per label");
            assert!(faces.iter().all(|(ascii, hosts)| ascii != hosts), "{with_font}: {faces:?}");
        }
    }

    #[test]
    fn a_wrapped_ttf_fallback_breaks_a_word_wider_than_the_box() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins).init_resource::<SpriteFonts>().add_systems(Update, resolve_text);
        let e = app
            .world_mut()
            .spawn(sprite_text_styled("Constructor", 12.0, Color::WHITE, SpriteTextStyle::default().centered().wrapped(52.0)))
            .id();
        app.update();
        let child = app.world().get::<Children>(e).unwrap()[0];
        assert_eq!(app.world().get::<TextLayout>(child).unwrap().linebreak, bevy::text::LineBreak::WordOrCharacter);
    }

    #[test]
    fn new_glyphs_inherit_visibility_in_their_first_frame() {
        let mut app = App::new();
        app.init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<bevy::mesh::skinning::SkinnedMeshInverseBindposes>>()
            .add_plugins((MinimalPlugins, bevy::camera::visibility::VisibilityPlugin, SpriteFontPlugin));
        app.world_mut()
            .resource_mut::<SpriteFonts>()
            .fonts
            .insert("F".into(), test_font());
        let root = app.world_mut().spawn(Visibility::Visible).id();
        let label = app
            .world_mut()
            .spawn(sprite_text("!", 12.0, Color::WHITE))
            .id();
        app.world_mut().entity_mut(root).add_child(label);
        app.update();
        let first = app.world().get::<Children>(label).unwrap()[0];
        assert!(app.world().get::<InheritedVisibility>(first).unwrap().get());

        *app.world_mut().get_mut::<Visibility>(root).unwrap() = Visibility::Hidden;
        app.world_mut().get_mut::<SpriteText>(label).unwrap().text = "!!".into();
        app.update();
        let appended = app.world().get::<Children>(label).unwrap()[1];
        assert!(
            !app.world()
                .get::<InheritedVisibility>(appended)
                .unwrap()
                .get()
        );
    }

    /// `(label, install root, active mod)` for every install this machine may have.
    fn installs() -> Vec<(String, std::path::PathBuf, Option<String>)> {
        let roots = sta_testkit::game_root("Star Trek Armada II Fleet Operations Roots");
        let mut v = vec![
            (
                "FO4".to_owned(),
                roots.clone(),
                Some("Fleet Ops 4.0".to_owned()),
            ),
            (
                "Classic".to_owned(),
                roots.clone(),
                Some("STA2 Classic Mod".to_owned()),
            ),
            ("Roots".to_owned(), roots, None),
            (
                "FO".to_owned(),
                sta_testkit::game_root("Star Trek Armada II Fleet Operations"),
                None,
            ),
            (
                "DW".to_owned(),
                sta_testkit::game_root("Star Trek Armada II Dominion War"),
                None,
            ),
            (
                "A2".to_owned(),
                sta_testkit::game_root("Star Trek Armada II (Stock)"),
                None,
            ),
        ];
        if let Some(found) = sta_testkit::find(sta_testkit::Kind::Any) {
            v.push(("env".into(), found.root, found.active_mod));
        }
        v
    }

    /// Install-gated: every mounted install's fonts parse, every page's texture
    /// resolves, and the tables of different mods are not the same.
    #[test]
    fn glyph_tables_are_read_per_mod_and_differ() {
        let mut tables: Vec<(String, Vec<Page>)> = Vec::new();
        for (label, root, m) in installs() {
            let Ok(vfs) = Vfs::mount_install(&root, m.as_deref()) else {
                eprintln!("{label}: skipped");
                continue;
            };
            let fonts = read_fonts(&vfs);
            eprintln!(
                "{label}: {} fonts: {}",
                fonts.len(),
                fonts
                    .iter()
                    .map(|f| format!(
                        "{}({}p,{}g,h{})",
                        f.name,
                        f.pages.len(),
                        f.len(),
                        f.height()
                    ))
                    .collect::<Vec<_>>()
                    .join(" ")
            );
            for f in &fonts {
                for p in &f.pages {
                    // Some mod fonts name textures the mod does not ship (Classic's
                    // fontverylarge24); the loader skips those fonts. FontSmall must resolve.
                    let found = sta_assets::find_texture(&vfs, &p.texture).is_some();
                    if !found {
                        eprintln!("{label}: {} names missing texture {}", f.name, p.texture);
                    }
                    assert!(
                        found || !f.name.eq_ignore_ascii_case("FontSmall"),
                        "{label}: FontSmall names missing texture {}",
                        p.texture
                    );
                }
                assert!(
                    f.glyph(b'A').is_some_and(|(_, g)| g.w > 0.0),
                    "{label}: {} has no A",
                    f.name
                );
            }
            if let Some(f) = fonts
                .into_iter()
                .find(|f| f.name.eq_ignore_ascii_case("FontSmall"))
            {
                tables.push((label, f.pages));
            }
        }
        if tables.len() < 2 {
            eprintln!("fewer than two installs with FontSmall: difference not checked");
            return;
        }
        let differing = tables
            .iter()
            .skip(1)
            .filter(|(_, p)| *p != tables[0].1)
            .count();
        assert!(
            differing > 0,
            "every install's FontSmall table is identical: {:?}",
            tables.iter().map(|t| &t.0).collect::<Vec<_>>()
        );
    }

    /// Glyph rectangles of "DILITHIUM 4000" in Fleet Ops 4.0's FontSmall, read off the
    /// strips and checked by eye against the 1024x256 `all_interface_font20` sheet
    /// (texture and reference sizes are equal, so source texels are texture pixels).
    #[test]
    fn fo4_fontsmall_lays_out_known_strings() {
        let roots = sta_testkit::game_root("Star Trek Armada II Fleet Operations Roots");
        let Ok(vfs) = Vfs::mount_install(&roots, Some("Fleet Ops 4.0")) else {
            eprintln!("FO4 not installed: skipped");
            return;
        };
        let font = read_fonts(&vfs)
            .into_iter()
            .find(|f| f.name.eq_ignore_ascii_case("FontSmall"))
            .expect("FontSmall");
        assert_eq!(
            (font.reference(0), font.height()),
            (Some([1024.0, 256.0]), 23.0)
        );
        let l = font.layout("DILITHIUM 4000", 1.0);
        let want: [(u8, [f32; 4]); 14] = [
            (b'D', [561.0, 2.0, 11.0, 23.0]),
            (b'I', [632.0, 2.0, 5.0, 23.0]),
            (b'L', [669.0, 2.0, 7.0, 23.0]),
            (b'I', [632.0, 2.0, 5.0, 23.0]),
            (b'T', [789.0, 2.0, 9.0, 23.0]),
            (b'H', [616.0, 2.0, 10.0, 23.0]),
            (b'I', [632.0, 2.0, 5.0, 23.0]),
            (b'U', [804.0, 2.0, 10.0, 23.0]),
            (b'M', [680.0, 2.0, 16.0, 23.0]),
            (b' ', [0.0, 102.0, 6.0, 23.0]),
            (b'4', [291.0, 2.0, 12.0, 23.0]),
            (b'0', [234.0, 2.0, 12.0, 23.0]),
            (b'0', [234.0, 2.0, 12.0, 23.0]),
            (b'0', [234.0, 2.0, 12.0, 23.0]),
        ];
        assert_eq!(l.quads.len(), want.len());
        for (q, (c, src)) in l.quads.iter().zip(want) {
            assert_eq!((q.code, q.src), (c, src), "glyph {}", c as char);
        }
        // The pen advances by the widths: D 11, I 5, L 7, I 5, T 9, H 10, I 5, U 10, M 16.
        assert_eq!(
            l.quads[9].rect[0],
            11.0 + 5.0 + 7.0 + 5.0 + 9.0 + 10.0 + 5.0 + 10.0 + 16.0
        );
        let digits = font.layout("0123456789", 1.0);
        assert_eq!(digits.quads.len(), 10);
        let zero = digits.quads[0].src;
        assert_eq!((zero[0], zero[1]), (234.0, 2.0));
        // Equal texture and reference size: the texel rect is the source rect.
        let r = texel_rect(font.reference(0), UVec2::new(1024, 256), l.quads[0].src);
        assert_eq!(
            (r.min.x, r.min.y, r.max.x, r.max.y),
            (561.0, 2.0, 572.0, 25.0)
        );
    }

    /// Install-gated: the mod's FontSmall and the FontFinal4 pages fit their sheets;
    /// FontMedium/FontLarge/FontVeryLarge (strips cut for other sizes) do not.
    #[test]
    fn fo4_fonts_fit_or_are_rejected() {
        let roots = sta_testkit::game_root("Star Trek Armada II Fleet Operations Roots");
        let Ok(vfs) = Vfs::mount_install(&roots, Some("Fleet Ops 4.0")) else {
            eprintln!("FO4 not installed: skipped");
            return;
        };
        for mut f in read_fonts(&vfs) {
            let Some((px, size)) = decode_page(&vfs, &f.pages[0].texture) else {
                continue;
            };
            let declared = page_fit(&f, 0, size, &px).unwrap();
            if let Some((_, sampled)) = picture_space(f.pages[0].reference, size) {
                f.pages[0].reference = Some(sampled);
            }
            let fit = page_fit(&f, 0, size, &px).unwrap();
            eprintln!("{}: fit {fit:.2}", f.name);
            let n = f.name.to_ascii_lowercase();
            let good = matches!(
                n.as_str(),
                "fontsmall" | "fontfinal4_10" | "fontfinal4_13" | "fontfinal4_16"
            );
            let finer = matches!(n.as_str(), "fontmedium" | "fontlarge" | "fontverylarge");
            assert!(!good || fit >= MIN_FIT, "{} should fit: {fit}", f.name);
            assert!(!finer || fit >= MIN_FIT_FINER, "{} should fit: {fit}", f.name);
            assert!(!finer || declared < MIN_FIT, "{} does not fit by its declared reference: {declared}", f.name);
        }
    }

    /// A synthetic sheet: glyphs where the strips say pass, a wrong reference fails.
    #[test]
    fn page_fit_tells_aligned_from_shifted() {
        let mut f = SpriteFont::parse("F", SAMPLE).unwrap();
        f.pages.truncate(1);
        f.pages[0].glyphs = (0..0x60u32 - 0x20)
            .map(|n| GlyphEntry {
                x: 20.0 * (n % 12) as f32 + 2.0,
                y: 20.0 * (n / 12) as f32,
                w: 8.0,
            })
            .collect();
        f.pages[0].height = 10.0;
        f.set_reference(Some([256.0, 128.0]));
        let tex = UVec2::new(256, 128);
        let mut px = vec![0u8; 256 * 128 * 4];
        for g in &f.pages[0].glyphs {
            for y in 0..10 {
                for x in 0..8 {
                    let i = ((g.y as usize + y) * 256 + g.x as usize + x) * 4;
                    px[i..i + 4].copy_from_slice(&[255, 255, 255, 255]);
                }
            }
        }
        assert_eq!(page_fit(&f, 0, tex, &px), Some(1.0));
        // A reference twice the sheet: every rectangle lands at the wrong place.
        f.set_reference(Some([512.0, 256.0]));
        assert!(page_fit(&f, 0, tex, &px).unwrap() < MIN_FIT);
    }

    /// A sprite font whose glyph widths are the baked TTF's advances at `h` px: what the
    /// two layouts are compared on.
    fn ttf_like(h: f32) -> SpriteFont {
        let ttf = crate::render::ui_font::SdfFont::regular();
        let glyphs = (0x20u8..=0x7e)
            .map(|c| GlyphEntry {
                x: 0.0,
                y: 0.0,
                w: (ttf.glyph(c as char).unwrap().advance * h).round(),
            })
            .collect();
        SpriteFont {
            name: "T".into(),
            spacing: 0.0,
            pages: vec![Page { texture: "t".into(), height: h, glyphs, material: None, reference: None }],
            blank: BTreeSet::new(),
        }
    }

    const PARAGRAPH: &str = "Shields are down on the Defiant and the Cardassian fleet is closing fast, so hold the line until reinforcements arrive";

    #[test]
    fn wrapped_text_matches_the_ttf_layout_within_a_tolerance() {
        let ttf = crate::render::ui_font::SdfFont::regular();
        let (h, w) = (16.0, 220.0);
        let font = ttf_like(h);
        let sprite = wrap_lines(PARAGRAPH, w, &|s| font.measure(s, 1.0));
        let baked = wrap_lines(PARAGRAPH, w, &|s| ttf.measure(s, h));
        // Same rule, widths within half a pixel a glyph: the breaks agree or differ by one word.
        assert!(sprite.len().abs_diff(baked.len()) <= 1, "{sprite:?} vs {baked:?}");
        for line in &sprite {
            assert!(font.measure(line, 1.0) <= w, "{line:?} overflows");
        }
        // Nothing is lost or reordered.
        assert_eq!(sprite.join(" "), PARAGRAPH);
        // Block bounds: width is the widest line, height a glyph height per line, each
        // within a tolerance of the TTF block.
        let block = font.layout_block(PARAGRAPH, 1.0, Some(w), Align::Left);
        let widest = baked.iter().map(|l| ttf.measure(l, h)).fold(0.0, f32::max);
        let longest = baked.iter().map(|l| l.chars().count()).max().unwrap() as f32;
        assert!((block.width - widest).abs() <= 0.5 * longest, "{} vs {widest}", block.width);
        assert_eq!(block.height, h * sprite.len() as f32);
    }

    #[test]
    fn centred_and_right_text_sit_where_the_ttf_puts_it() {
        let ttf = crate::render::ui_font::SdfFont::regular();
        let (h, w) = (16.0, 300.0);
        let font = ttf_like(h);
        let text = "Federation";
        let at = |align| {
            let b = font.layout_block(text, 1.0, Some(w), align);
            (b.width, b.quads[0].rect[0])
        };
        let ink = ttf.measure(text, h);
        let (bw, centre) = at(Align::Center);
        assert_eq!(bw, w);
        // The TTF centres the same line at (w - ink) / 2; the sprite font's own widths differ
        // by rounding only.
        assert!((centre - (w - ink) / 2.0).abs() <= text.len() as f32 * 0.5);
        let (_, right) = at(Align::Right);
        assert!((right - (w - ink)).abs() <= text.len() as f32 * 0.5);
        assert_eq!(at(Align::Left).1, 0.0);
        // Left text takes the width it needs, not the box's.
        assert!(font.layout_block(text, 1.0, Some(w), Align::Left).width < w);
    }

    #[test]
    fn long_words_break_between_characters_and_newlines_hold() {
        let font = ttf_like(16.0);
        let lines = wrap_lines("Supercalifragilisticexpialidocious", 80.0, &|s| font.measure(s, 1.0));
        assert!(lines.len() > 1);
        assert!(lines.iter().all(|l| font.measure(l, 1.0) <= 80.0 || l.chars().count() == 1));
        assert_eq!(lines.concat(), "Supercalifragilisticexpialidocious");
        assert_eq!(wrap_lines("a\nb", 500.0, &|s| font.measure(s, 1.0)), ["a", "b"]);
        assert_eq!(wrap_lines("", 500.0, &|s| font.measure(s, 1.0)), [""]);
    }

    #[test]
    fn named_fonts_win_over_the_nearest_height() {
        let mut fonts = SpriteFonts::default();
        for (n, h) in [("fontsmall", 14.0), ("fontmedium", 23.0), ("fontlarge", 30.0)] {
            let mut f = SpriteFont::parse(n, SAMPLE).unwrap();
            f.pages[0].height = h;
            fonts.fonts.insert(n.into(), LoadedFont::new(f, vec![]));
        }
        // Medium is asked for at a size nearer FontLarge: the name decides.
        let pick = |r, size| fonts.for_role(r, size).unwrap().font.name.clone();
        assert_eq!(pick(Some(FontRole::Medium), 29.0), "fontmedium");
        assert_eq!(pick(Some(FontRole::Small), 30.0), "fontsmall");
        // A role the mod has no font for falls back to the nearest height; no role, as before.
        assert_eq!(pick(Some(FontRole::VeryLarge), 29.0), "fontlarge");
        assert_eq!(pick(None, 29.0), "fontlarge");
        assert_eq!(FontRole::from_name("FontMedium"), Some(FontRole::Medium));
        assert_eq!(FontRole::from_name("FontFinal4_16"), None);
        assert!(fonts.named("FONTSMALL").is_some());
    }

    #[test]
    fn coloured_glyphs_are_found_from_the_pixels() {
        let mut f = SpriteFont::parse("F", SAMPLE).unwrap();
        f.pages.truncate(1);
        f.pages[0].glyphs = (0..8)
            .map(|n| GlyphEntry { x: 12.0 * n as f32, y: 0.0, w: 10.0 })
            .collect();
        f.pages[0].height = 10.0;
        f.set_reference(Some([128.0, 16.0]));
        let tex = UVec2::new(128, 16);
        let mut px = vec![0u8; 128 * 16 * 4];
        let fill = |px: &mut Vec<u8>, n: usize, rgba: [u8; 4]| {
            for y in 0..10 {
                for x in 0..10 {
                    let i = (y * 128 + 12 * n + x) * 4;
                    px[i..i + 4].copy_from_slice(&rgba);
                }
            }
        };
        fill(&mut px, 0, [255, 255, 255, 255]); // 0x20: white, a letter's kind
        fill(&mut px, 1, [220, 30, 30, 255]); // 0x21: red
        fill(&mut px, 2, [200, 200, 200, 255]); // 0x22: grey
        fill(&mut px, 3, [30, 200, 60, 255]); // 0x23: green
        fill(&mut px, 4, [255, 0, 0, 0]); // 0x24: transparent
        assert_eq!(coloured_glyphs(&f, 0, tex, &px), vec![0x21, 0x23]);
    }

    #[test]
    fn glyph_words_follow_the_mods_table() {
        let words = GlyphWords::parse("[Other]\n85 = Nope\n[Glyphs]\n; red figures\n7F = 0\n81 = 1\n85 = Dilithium\n87 = Supply\n80 = s\n24 = \" \"\n");
        assert_eq!(words.0.get(&0x85).map(String::as_str), Some("Dilithium"));
        let c = |code: u8| {
            // The game's byte as the char the text carries.
            char::from(code)
        };
        // The red figures are digits; a resource icon is its word, set apart by spaces.
        let text = format!("{}{}{}{}250{}", c(0x7f), c(0x81), c(0x7f), c(0x85), c(0x87));
        assert_eq!(words.display(&text), "010 Dilithium 250 Supply");
        // Plain text and an empty table pass through.
        assert_eq!(words.display("Hull 100%"), "Hull 100%");
        assert_eq!(GlyphWords::default().display(&text), text);
        // `$` is the cost lines' spacer.
        assert_eq!(words.display("250$125"), "250 125");
    }

    /// Resolves styled text: the named font, untinted coloured glyphs, centring in a box.
    #[test]
    fn styled_sprite_text_uses_the_role_font_and_leaves_pictures_untinted() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins).init_resource::<SpriteFonts>().init_resource::<GlyphWords>().add_systems(Update, resolve_text);
        let mut big = test_font();
        big.font.name = "fontlarge".into();
        big.font.pages[0].height = 24.0;
        big.coloured.insert(b'!');
        app.world_mut().resource_mut::<SpriteFonts>().fonts.insert("fontsmall".into(), test_font());
        app.world_mut().resource_mut::<SpriteFonts>().fonts.insert("fontlarge".into(), big);
        // Size 12 is nearest FontSmall's 12; the role asks for FontLarge.
        let e = app
            .world_mut()
            .spawn(sprite_text_styled(" !", 24.0, Color::srgb(0.0, 1.0, 0.0), SpriteTextStyle::role(FontRole::Large)))
            .id();
        app.update();
        let kids: Vec<Entity> = app.world().get::<Children>(e).unwrap().iter().collect();
        assert_eq!(kids.len(), 2);
        let colour = |i: usize| app.world().get::<ImageNode>(kids[i]).unwrap().color;
        assert_eq!(colour(0), Color::srgb(0.0, 1.0, 0.0), "text is tinted");
        assert_eq!(colour(1), Color::WHITE, "a coloured picture is not");
        // Opting out tints everything.
        app.world_mut().entity_mut(e).insert(SpriteTextStyle { tint_all: true, ..SpriteTextStyle::role(FontRole::Large) });
        app.update();
        let kids: Vec<Entity> = app.world().get::<Children>(e).unwrap().iter().collect();
        assert_eq!(app.world().get::<ImageNode>(kids[1]).unwrap().color, Color::srgb(0.0, 1.0, 0.0));

        // Centred in a box wider than the text.
        let c = app
            .world_mut()
            .spawn(sprite_text_styled(" ", 12.0, Color::WHITE, SpriteTextStyle::role(FontRole::Small).centered().wrapped(100.0)))
            .id();
        app.update();
        let kid = app.world().get::<Children>(c).unwrap()[0];
        assert_eq!(app.world().get::<Node>(c).unwrap().width, Val::Px(100.0));
        assert_eq!(app.world().get::<Node>(kid).unwrap().left, Val::Px(48.0), "(100 - 5) / 2, rounded to a whole pixel");
    }

    /// A label built before the install is mounted picks up the mod's font once it loads.
    #[test]
    fn text_resolved_without_fonts_is_redone_when_fonts_arrive() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins).init_resource::<SpriteFonts>().init_resource::<GlyphWords>().add_systems(Update, resolve_text);
        let e = app.world_mut().spawn(sprite_text(" ", 12.0, Color::WHITE)).id();
        app.update();
        let first = app.world().get::<Children>(e).unwrap()[0];
        assert!(app.world().get::<Text>(first).is_some());
        app.world_mut().resource_mut::<SpriteFonts>().fonts.insert("F".into(), test_font());
        app.update();
        let kids = app.world().get::<Children>(e).unwrap();
        assert!(app.world().get::<ImageNode>(kids[0]).is_some());
    }

    /// With no sprite font loaded, plain text (the LCARS HUD's) still gets a layout node, so
    /// its TTF child is part of the UI tree and is drawn.
    #[test]
    fn plain_text_without_fonts_has_a_layout_node() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins).init_resource::<SpriteFonts>().init_resource::<GlyphWords>().add_systems(Update, resolve_text);
        let e = app.world_mut().spawn(sprite_text("6000", 12.0, Color::WHITE)).id();
        app.update();
        assert!(app.world().get::<Node>(e).is_some(), "the text entity has no Node");
        let kid = app.world().get::<Children>(e).unwrap()[0];
        assert_eq!(app.world().get::<Text>(kid).unwrap().0, "6000");
    }

    /// The TTF cannot draw the games' picture codes: the mod's words stand in.
    #[test]
    fn ttf_fallback_writes_the_glyph_words() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins).init_resource::<SpriteFonts>().insert_resource(GlyphWords::parse("[Glyphs]\n85 = Dilithium\n")).add_systems(Update, resolve_text);
        let e = app.world_mut().spawn(sprite_text_styled(format!("50{}", char::from(0x85u8)), 12.0, Color::WHITE, SpriteTextStyle::default())).id();
        app.update();
        let kid = app.world().get::<Children>(e).unwrap()[0];
        assert_eq!(app.world().get::<Text>(kid).unwrap().0, "50 Dilithium");
    }

    /// Install-gated: the mods' fonts, loaded as the client loads them, have letters in
    /// white and whatever pictures they carry flagged coloured.
    #[test]
    fn installed_fonts_keep_letters_untinted_free() {
        for (label, root, m) in installs() {
            let Ok(vfs) = Vfs::mount_install(&root, m.as_deref()) else {
                eprintln!("{label}: skipped");
                continue;
            };
            for font in read_fonts(&vfs) {
                let Some(decoded): Option<Vec<_>> = font.pages.iter().map(|p| decode_page(&vfs, &p.texture)).collect() else {
                    continue;
                };
                let mut codes = Vec::new();
                for (i, (px, size)) in decoded.iter().enumerate() {
                    if page_fit(&font, i, *size, px).is_some_and(|f| f < MIN_FIT) {
                        continue;
                    }
                    codes.extend(coloured_glyphs(&font, i, *size, px));
                }
                eprintln!("{label}: {} coloured codes {:02x?}", font.name, codes);
                assert!(
                    codes.iter().all(|c| !c.is_ascii_alphabetic()),
                    "{label}: {} flags a letter as a coloured picture",
                    font.name
                );
            }
        }
    }

    /// A fade changes only the colour: the glyph nodes are reused and recoloured.
    #[test]
    fn a_colour_change_recolours_without_laying_out_again() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins).init_resource::<SpriteFonts>().init_resource::<GlyphWords>().add_systems(Update, resolve_text);
        app.world_mut().resource_mut::<SpriteFonts>().fonts.insert("F".into(), test_font());
        let e = app.world_mut().spawn(sprite_text(" !", 12.0, Color::WHITE)).id();
        app.update();
        let before: Vec<Entity> = app.world().get::<Children>(e).unwrap().iter().collect();
        app.world_mut().get_mut::<SpriteText>(e).unwrap().color = Color::srgb(1.0, 0.0, 0.0);
        app.update();
        let after: Vec<Entity> = app.world().get::<Children>(e).unwrap().iter().collect();
        assert_eq!(before, after);
        assert_eq!(app.world().get::<ImageNode>(after[1]).unwrap().color, Color::srgb(1.0, 0.0, 0.0));
        // A changed text still lays out.
        app.world_mut().get_mut::<SpriteText>(e).unwrap().text = " ".into();
        app.update();
        assert_eq!(app.world().get::<Children>(e).unwrap().len(), 1);
    }

    #[test]
    fn the_builtin_fleetops_glyph_table_parses() {
        let t = GlyphWords::parse(include_str!("../../assets/ui/glyphs-fleetops.ini"));
        assert_eq!(t.0.get(&0x85).map(String::as_str), Some("Dilithium"));
        assert_eq!(t.0.get(&0x7f).map(String::as_str), Some("0"));
        assert_eq!(t.0.get(&0x24).map(String::as_str), Some(" "));
        assert_eq!(t.0.len(), 32);
    }

    fn font_of_height(name: &str, h: f32) -> LoadedFont {
        let mut f = ttf_like(h);
        f.name = name.into();
        LoadedFont::new(f, vec![])
    }

    #[test]
    fn crisp_choice_takes_a_whole_multiple_of_the_nearer_font() {
        let mut fonts = SpriteFonts::default();
        for (n, h) in [("a", 14.0), ("b", 19.0), ("c", 23.0)] {
            fonts.fonts.insert(n.into(), font_of_height(n, h));
        }
        let pick = |d: f32| {
            let (f, k) = fonts.crisp(None, d).unwrap();
            (f.font.name.clone(), k)
        };
        assert_eq!(pick(20.0), ("b".into(), 1));
        // 3440x1440 body text: 20 logical x 1.333 = 26.7 physical: the 23 px font at 1x, not a doubled 14.
        assert_eq!(pick(26.7), ("c".into(), 1));
        // 4K: 40 physical px takes the 19 px font at 2x (38).
        assert_eq!(pick(40.0), ("b".into(), 2));
        // A named font wins over the nearest height, at the whole multiple that fits.
        fonts.fonts.insert("fontmedium".into(), font_of_height("fontmedium", 17.0));
        let (f, k) = fonts.crisp(Some(FontRole::Medium), 40.0).unwrap();
        assert_eq!((f.font.name.as_str(), k), ("fontmedium", 2));
    }

    /// A label with a minimum height takes the next font up rather than a doubled smaller one.
    #[test]
    fn a_floored_label_takes_the_next_font_up_not_a_doubled_one_below() {
        let mut fonts = SpriteFonts::default();
        for (n, h) in [("a", 15.0), ("b", 19.0), ("c", 23.0)] {
            fonts.fonts.insert(n.into(), font_of_height(n, h));
        }
        let pick = |d: f32| {
            let (f, k) = fonts.crisp_at_least(None, d).unwrap();
            (f.font.name.clone(), k)
        };
        // 1024x768: 18 px x 0.711 x 1.25 = 16 wanted; the 15 px font is short, 2x of it is 30.
        assert_eq!(pick(16.0), ("b".into(), 1));
        // Long enough already: unchanged.
        assert_eq!(pick(15.0), ("a".into(), 1));
        assert_eq!(pick(22.5), ("c".into(), 1));
        // Past the biggest font: the smallest whole-multiple height that reaches it (45 px; 38 is short).
        assert_eq!(pick(40.0), ("a".into(), 3));
    }

    /// Glyph rectangles land on whole physical pixels and each pen position is the running
    /// total of the strips' advances, at every multiple and UI scale.
    #[test]
    fn crisp_layout_is_whole_pixels_with_exact_advances() {
        let h = 19.0;
        let font = ttf_like(h);
        let text = "Federation campaign";
        for k in 1..=3u32 {
            let lay = font.layout_physical(text, k, None, Align::Left);
            for (q, ch) in lay.quads.iter().zip(text.chars()) {
                assert_eq!(q.rect.map(|v| v.fract()), [0.0; 4], "{ch}: {:?} at {k}x", q.rect);
                assert_eq!(q.rect[2], font.glyph(windows_1252(ch)).unwrap().1.w * k as f32, "{ch}: width is the strip's advance x {k}");
                assert_eq!(q.rect[3], h * k as f32);
            }
            // Positions are the running sum of advances x k.
            let mut x = 0.0;
            let mut want = Vec::new();
            for c in text.chars() {
                let w = font.glyph(windows_1252(c)).unwrap().1.w * k as f32;
                want.push(x); // spaces have a (blank) quad too
                x += w;
            }
            let got: Vec<f32> = lay.quads.iter().map(|q| q.rect[0]).collect();
            assert_eq!(got, want, "{k}x");
            assert_eq!(lay.width, x);
        }
        // Centred and right aligned text in a wider box rounds the offset to a whole pixel too.
        let lay = font.layout_physical(text, 2, Some(500.0), Align::Center);
        assert!(lay.quads.iter().all(|q| q.rect.iter().all(|v| v.fract() == 0.0)));
    }

    /// Resolves styled text crisp at the window's physical scale: whole-pixel glyph nodes.
    #[test]
    fn styled_text_resolves_to_whole_physical_pixels_under_a_ui_scale() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<SpriteFonts>()
            .init_resource::<GlyphWords>()
            .insert_resource(UiScale(1440.0 / 1080.0))
            .add_systems(Update, resolve_text);
        let mut f = ttf_like(19.0);
        f.name = "fontmedium".into();
        let mut lf = LoadedFont::new(f, vec![(Handle::default(), UVec2::new(256, 256))]);
        lf.font.set_reference(None);
        app.world_mut().resource_mut::<SpriteFonts>().fonts.insert("fontmedium".into(), lf);
        let e = app.world_mut().spawn(sprite_text_styled("Federation campaign", 20.0, Color::WHITE, SpriteTextStyle::role(FontRole::Medium))).id();
        app.update();
        let ui = 1440.0f32 / 1080.0;
        let kids: Vec<Entity> = app.world().get::<Children>(e).unwrap().iter().collect();
        assert!(!kids.is_empty());
        for k in kids {
            let n = app.world().get::<Node>(k).unwrap();
            for v in [n.left, n.top, n.width, n.height] {
                let Val::Px(v) = v else { panic!("px") };
                let phys = v * ui;
                assert!((phys - phys.round()).abs() < 1e-3, "{phys} is not a whole physical pixel");
            }
        }
        // A UI scale change re-resolves.
        app.insert_resource(UiScale(2.0));
        app.update();
        let kid = app.world().get::<Children>(e).unwrap()[0];
        let Val::Px(w) = app.world().get::<Node>(kid).unwrap().width else { panic!() };
        assert!(((w * 2.0) - (w * 2.0).round()).abs() < 1e-3);
    }

    /// Drawn glyph height in physical pixels of plain `sprite_text` of `size` logical px at
    /// UiScale `ui` in a mod whose fonts have the given heights, and whether every node edge
    /// sat on a whole physical pixel (the crisp path); `None` when nothing was drawn.
    fn plain_drawn(heights: &[f32], size: f32, ui: f32) -> Option<(f32, bool)> {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<SpriteFonts>()
            .init_resource::<GlyphWords>()
            .insert_resource(UiScale(ui))
            .add_systems(Update, resolve_text);
        for (i, h) in heights.iter().enumerate() {
            let mut f = ttf_like(*h);
            f.name = format!("font{i}");
            let mut lf = LoadedFont::new(f, vec![(Handle::default(), UVec2::new(256, 256))]);
            lf.font.set_reference(None);
            app.world_mut().resource_mut::<SpriteFonts>().fonts.insert(format!("font{i}"), lf);
        }
        let e = app.world_mut().spawn(sprite_text("Federation campaign", size, Color::WHITE)).id();
        app.update();
        let kids: Vec<Entity> = app.world().get::<Children>(e)?.iter().collect();
        let mut whole = true;
        let mut drawn = 0.0;
        for k in kids {
            let n = app.world().get::<Node>(k).unwrap();
            for v in [n.left, n.top, n.width, n.height] {
                let Val::Px(v) = v else { panic!("px") };
                let phys = v * ui;
                whole &= (phys - phys.round()).abs() < 1e-3;
            }
            let Val::Px(h) = n.height else { panic!("px") };
            drawn = h * ui;
        }
        (drawn > 0.0).then_some((drawn, whole))
    }

    /// The crisp drawn height (every edge on a whole physical pixel), or a failure.
    fn plain_crisp(heights: &[f32], size: f32, ui: f32) -> f32 {
        let (drawn, whole) = plain_drawn(heights, size, ui).expect("drawn");
        assert!(whole, "{drawn} is not on whole physical pixels");
        drawn
    }

    /// Plain `sprite_text` (no style) is crisp too: whole physical pixels at a non-integer UI
    /// scale, and its drawn height stays near the requested height (nearest whole multiple,
    /// within `PLAIN_MIN_SHARE` below and `PLAIN_MAX_SHARE` above it), on the same face as
    /// before when that face has a multiple that close.
    #[test]
    fn plain_sprite_text_resolves_to_whole_physical_pixels_at_a_fractional_scale() {
        let ui = 1440.0f32 / 1080.0;
        // 21 logical px ask for 28 physical px.
        let want = 21.0 * ui;
        // Fonts of 14 and 30: the nearest-by-height face (14) has an exact multiple (2x = 28).
        let drawn = plain_crisp(&[14.0, 30.0], 21.0, ui);
        assert!((drawn - 28.0).abs() < 1e-3, "kept the face and doubled it: {drawn}");
        // Fonts of 19 and 30: the nearest face (19) only offers 19 (68%); the mod's 30 px font
        // is nearer to the request and inside the bounds.
        let drawn = plain_crisp(&[19.0, 30.0], 21.0, ui);
        assert!((drawn - 30.0).abs() < 1e-3, "took the font nearest the request: {drawn}");
        assert!(drawn >= want * PLAIN_MIN_SHARE && drawn <= want * PLAIN_MAX_SHARE, "{drawn} vs {want}");
        // A face whose nearest multiple is inside the lower bound but over the upper one is
        // not kept: 23 px doubles to 46 for a 35 px request; the mod's 30 px font is taken.
        let drawn = plain_crisp(&[23.0, 30.0], 26.0, ui);
        assert!((drawn - 30.0).abs() < 1e-3, "{drawn}");
        // A small request: 12 logical px at this scale is 16 physical; 8 and 15 px fonts.
        let drawn = plain_crisp(&[8.0, 15.0], 12.0, ui);
        assert!((drawn - 16.0).abs() < 1.0 + 1e-3, "within a pixel of the request: {drawn}");
    }

    /// A mod with a single font size: the whole multiple nearest the request (the larger on a
    /// tie) while it is inside the bounds; outside them the text is not crisp.
    #[test]
    fn plain_sprite_text_with_one_font_size_takes_the_nearest_multiple() {
        let ui = 1440.0f32 / 1080.0;
        // 60 logical px = 80 physical: 76 (4 away) beats 95.
        assert!((plain_crisp(&[19.0], 60.0, ui) - 76.0).abs() < 1e-3);
        // Font 25, request 30 physical (22.5 logical): 25 is 17% under, 50 is far over, so
        // nothing fits and the text keeps its exact size.
        let (drawn, _) = plain_drawn(&[25.0], 22.5, ui).expect("drawn");
        assert!((drawn - 30.0).abs() < 0.01, "{drawn}");
        // Font 16, request 24 physical (18 logical): 16 and 32 are 8 away each (a tie that
        // would take the larger), but 32 is 33% over and 16 is 33% under: exact size.
        let (drawn, _) = plain_drawn(&[16.0], 18.0, ui).expect("drawn");
        assert!((drawn - 24.0).abs() < 0.01, "{drawn}");
        // Font 10, request 20 physical (15 logical): exact at 2x.
        assert!((plain_crisp(&[10.0], 15.0, ui) - 20.0).abs() < 1e-3);
    }

    /// Nothing fits both bounds: the text is drawn at exactly the requested size on the old
    /// fractional path, never a crisp size outside the bounds.
    #[test]
    fn plain_sprite_text_outside_every_bound_keeps_its_exact_size() {
        // UI scale below 1 and a request smaller than every font of the mod: 10 logical px at
        // 0.5 is 5 physical; the smallest font is 14 (2.8 times too large at 1x).
        let ui = 0.5f32;
        let (drawn, _) = plain_drawn(&[14.0, 30.0], 10.0, ui).expect("drawn");
        assert!((drawn - 5.0).abs() < 0.01, "exact requested size, not the 14 px font: {drawn}");
        // Fonts 14 and 30, a 100 px request: 3x of 30 is 90, inside the bounds, so crisp.
        let ui = 1.0f32;
        let drawn = plain_crisp(&[14.0, 30.0], 100.0, ui);
        assert!((drawn - 90.0).abs() < 1e-3, "{drawn}");
        // A gap where nothing fits: only a 30 px font, a 50 px request (30 is 40% under, 60 is
        // 20% over): exact size.
        let (drawn, _) = plain_drawn(&[30.0], 50.0, ui).expect("drawn");
        assert!((drawn - 50.0).abs() < 0.01, "{drawn}");
        // A size of zero or less draws nothing.
        assert!(plain_drawn(&[14.0, 30.0], 0.0, ui).is_none());
        assert!(plain_drawn(&[14.0, 30.0], -3.0, ui).is_none());
    }

    #[test]
    fn scaled_sprite_style_keeps_compact_logical_size_at_every_ui_scale() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins).init_resource::<SpriteFonts>()
            .init_resource::<GlyphWords>().add_systems(Update, resolve_text);
        let mut font = ttf_like(23.0);
        font.name = "fontsmall".into();
        let mut loaded = LoadedFont::new(font, vec![(Handle::default(), UVec2::new(256,256))]);
        loaded.font.set_reference(None);
        app.world_mut().resource_mut::<SpriteFonts>().fonts.insert("fontsmall".into(), loaded);
        let e = app.world_mut().spawn(sprite_text_styled("USS Dunlop", 12.0, Color::WHITE,
            SpriteTextStyle { scaled: true, ..SpriteTextStyle::role(FontRole::Small).wrapped(86.0) })).id();
        for scale in [1.0, 2.0 / 3.0, 4.0 / 3.0] {
            app.insert_resource(UiScale(scale));
            app.update();
            let node = app.world().get::<Node>(e).unwrap();
            let (Val::Px(width), Val::Px(height)) = (node.width,node.height) else { panic!("unresolved sprite text") };
            assert!(width <= 86.0 && height <= 13.0, "scaled caption {width}x{height} at {scale}");
            let children = app.world().get::<Children>(e).unwrap();
            assert!(!children.is_empty());
            assert!(children.iter().all(|c| app.world().get::<ImageNode>(c).is_some()), "the mod's sprite font must be retained");
        }
    }

    /// A compact caption keeps its size where the mod's smallest font is much larger, and is drawn crisp where a
    /// font fits it.
    #[test]
    fn a_compact_caption_never_outgrows_its_size() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins).init_resource::<SpriteFonts>()
            .init_resource::<GlyphWords>().add_systems(Update, resolve_text);
        let mut font = ttf_like(23.0);
        font.name = "fontsmall".into();
        let mut loaded = LoadedFont::new(font, vec![(Handle::default(), UVec2::new(256, 256))]);
        loaded.font.set_reference(None);
        app.world_mut().resource_mut::<SpriteFonts>().fonts.insert("fontsmall".into(), loaded);
        let height = |app: &mut App, style: SpriteTextStyle, scale: f32| {
            app.insert_resource(UiScale(scale));
            let e = app.world_mut().spawn(sprite_text_styled("Engage", 12.0, Color::WHITE, style)).id();
            app.update();
            let Val::Px(height) = app.world().get::<Node>(e).unwrap().height else { panic!("unresolved sprite text") };
            height
        };
        let compact = || SpriteTextStyle::default().centered().compact();
        assert!(height(&mut app, SpriteTextStyle::default().centered(), 2.0 / 3.0) > 30.0, "without the rule: 23 px at two thirds");
        for scale in [2.0 / 3.0, 1.0, 4.0 / 3.0] {
            let drawn = height(&mut app, compact(), scale);
            assert!(drawn <= 13.0, "{drawn} at {scale}");
        }
        let drawn = height(&mut app, compact(), 2.0);
        assert!((drawn - 11.5).abs() < 0.6, "one whole glyph at twice the scale: {drawn}");
    }

    /// Install-gated: the installs' own fonts, at the multiples the menus would use.
    #[test]
    fn installed_fonts_lay_out_crisp() {
        for (label, root, m) in installs() {
            let Ok(vfs) = Vfs::mount_install(&root, m.as_deref()) else { continue };
            for font in read_fonts(&vfs) {
                if !matches!(font.name.as_str(), "fontsmall" | "fontfinal4_13") {
                    continue;
                }
                for k in 1..=2u32 {
                    let lay = font.layout_physical("Federation campaign", k, None, Align::Left);
                    let mut x = 0.0f32;
                    let mut want = Vec::new();
                    for c in "Federation campaign".chars() {
                        let g = font.glyph(windows_1252(c)).map_or(0.0, |g| g.1.w) * k as f32;
                        want.push(x.round());
                        x += g;
                    }
                    let got: Vec<f32> = lay.quads.iter().map(|q| q.rect[0]).collect();
                    assert_eq!(got, want, "{label}: {} at {k}x", font.name);
                    assert!(lay.quads.iter().all(|q| q.rect.iter().all(|v| v.fract() == 0.0)), "{label}: {}", font.name);
                }
            }
        }
    }

    /// An authored font in Armada I's form: one `@reference`, comment-only labels inside the
    /// strips, a trailing `char` line instead of `page` lines. Arbitrary numbers.
    fn a1_form(n: usize) -> String {
        let mut s = String::from("sprite_table\r\n\r\n@skip=off\r\n\r\n@reference=64\r\n@tmaterial=x #c\r\n\r\n@animation f_uv\r\noffset 99 0.0 step\r\n@keyframes\r\n# Space\r\n");
        for i in 0..n {
            if i == 3 {
                s.push_str("# 'D'\r\n");
            }
            s.push_str(&format!("{}\t{}\t#c\r\n", (i % 8) * 7, (i / 8) * 9));
        }
        s.push_str("\r\n\r\n@animation f_w\r\nwidth 99 0.0 step\r\n@keyframes\r\n# Space\r\n");
        for i in 0..n {
            if i == 2 {
                s.push_str("# label\r\n");
            }
            s.push_str(&format!("{}\t\r\n", 3 + i % 3));
        }
        s.push_str("\r\n# Name  File  U V W H\r\nchar\tsheet\t0\t0\t0\t8\t@anim=f_uv\t@anim=f_w\r\n");
        s
    }

    #[test]
    fn armada_i_form_parses_with_labels_and_a_single_reference() {
        let f = SpriteFont::parse("font", &a1_form(20)).unwrap();
        assert_eq!(f.reference(0), Some([64.0, 64.0]));
        assert_eq!((f.pages.len(), f.len(), f.height()), (1, 20, 8.0));
        assert_eq!(f.pages[0].texture, "sheet");
        // Code 0x2A is glyph 10: column 2, row 1; widths cycle 3, 4, 5.
        assert_eq!(f.glyph(0x2A).unwrap().1, GlyphEntry { x: 14.0, y: 9.0, w: 4.0 });
        // Advances are the strip widths; the line is one glyph height.
        let l = f.layout("01\n23", 1.0);
        assert_eq!(l.height, 16.0);
        assert_eq!(l.quads.len(), 4);
        // Both forms parse by content: the Armada II sample still reads as two pages.
        assert_eq!(SpriteFont::parse("F", SAMPLE).unwrap().pages.len(), 2);
    }

    /// Armada I's pen advances by the strip width plus one texel; the quad stays the strip
    /// width. Armada II's form (the sample) advances by the strip width alone.
    #[test]
    fn armada_i_pen_adds_a_texel_and_armada_ii_does_not() {
        let a1 = SpriteFont::parse("font", &a1_form(20)).unwrap();
        assert_eq!(a1.spacing, 1.0);
        // '0' (glyph 16) is 4 wide, '1' (17) 5: widths cycle 3, 4, 5 from 0x20.
        let (w0, w1) = (a1.glyph(b'0').unwrap().1.w, a1.glyph(b'1').unwrap().1.w);
        let l = a1.layout("01", 2.0);
        assert_eq!(l.quads[1].rect[0], (w0 + 1.0) * 2.0);
        assert_eq!(l.quads[0].rect[2], w0 * 2.0);
        assert_eq!(l.width, (w0 + 1.0 + w1 + 1.0) * 2.0);
        // A line's pitch is the glyph height alone.
        assert_eq!(a1.layout("0\n1", 1.0).quads[1].rect[1], 8.0);
        let a2 = SpriteFont::parse("F", SAMPLE).unwrap();
        assert_eq!(a2.spacing, 0.0);
        let l = a2.layout("  !", 1.0);
        assert_eq!((l.quads[1].rect[0], l.quads[2].rect[0], l.width), (5.0, 10.0, 18.0));
    }

    #[test]
    fn armada_i_form_without_matching_strips_is_no_font() {
        let broken = a1_form(20).replace("@anim=f_w", "@anim=f_x");
        assert!(SpriteFont::parse("font", &broken).is_none());
        // A corner with no width at the end is dropped; a width with no corner is damage.
        let extra_corner = a1_form(20).replacen("\r\n\r\n\r\n@animation f_w", "\r\n99\t99\r\n\r\n@animation f_w", 1);
        assert_eq!(SpriteFont::parse("font", &extra_corner).unwrap().len(), 20);
        let fewer_uv = a1_form(20).replacen("0\t0\t#c\r\n", "", 1);
        assert!(SpriteFont::parse("font", &fewer_uv).is_none());
    }

    /// Armada II's `page` form: a comment-only line labels a run of glyphs and does not end the strip, and a corner
    /// without a width takes the last width. A width without a corner is damage: the page is dropped.
    #[test]
    fn page_form_reads_labelled_and_short_width_strips() {
        let whole = SpriteFont::parse("F", SAMPLE).unwrap();
        let labelled = SAMPLE.replacen("@keyframes\n0\t0", "@keyframes\n# label\n0\t0", 1).replacen("\n8.5\n", "\n# label\n8.5\n", 1);
        assert_eq!(SpriteFont::parse("F", &labelled).unwrap().pages, whole.pages);
        let short = SpriteFont::parse("F", &SAMPLE.replacen("8.5\n6\n", "8.5\n", 1)).unwrap();
        assert_eq!((short.len(), short.glyph(0x22).unwrap().1.w), (whole.len(), 8.0));
        // A label at the end of a strip, with the page line right behind it: both pages are whole.
        let unspaced = SAMPLE.replacen("7\n9\n\npagea", "7\n9\n# end\npagea", 1);
        assert_ne!(unspaced, SAMPLE);
        assert_eq!(SpriteFont::parse("F", &unspaced).unwrap().pages, whole.pages);
        let fewer_corners = SAMPLE.replacen("10\t0\t#!\n", "", 1);
        assert_eq!(SpriteFont::parse("F", &fewer_corners).unwrap().pages.len(), 1);
    }

    /// A centred line of stock text starts on a whole pixel, and so does the rule under its marked letter.
    #[test]
    fn centred_stock_lines_start_on_whole_pixels() {
        let font = SpriteFont::parse("F", SAMPLE).unwrap();
        let first = |pen, wrap: Option<f32>, align| font.layout_block_xy("#", Vec2::ONE, pen, wrap, align).quads[0].rect[0];
        let (left, line) = (first(Pen::Float, None, Align::Left), font.layout_xy("#", Vec2::ONE, Pen::Float).width);
        for spare in [4.0, 5.0, 5.5] {
            let wrap = Some(line + spare);
            assert_eq!(first(Pen::Float, wrap, Align::Center) - left, 2.0, "{spare}");
            assert_eq!(font.underline_rects("#", &[0], Vec2::ONE, Pen::Float, wrap, Align::Center)[0][0], 2.0, "{spare}");
        }
        let line = font.measure("#", 1.0);
        assert_eq!(first(Pen::Plain, Some(line + 5.0), Align::Center) - first(Pen::Plain, None, Align::Left), 2.5, "other text is not moved");
    }

    /// Only its own role draws in the extra small set; a small text without a role keeps the nearest other font.
    /// Under a rule without that role the files are fonts like any other.
    #[test]
    fn the_small_set_is_no_choice_for_other_texts() {
        let mut fonts = SpriteFonts { rule: Some(FontRule::Roots), ..default() };
        for (name, h) in [("fontsmall_5", 10.0), ("fontfinal4_9", 14.0)] {
            fonts.fonts.insert(name.into(), font_of_height(name, h));
        }
        let names = [fonts.pick(9.0), fonts.crisp(None, 10.0).map(|f| f.0), fonts.crisp_plain(14.0, 14.0).map(|f| f.0), fonts.crisp_at_least(None, 10.0).map(|f| f.0)]
            .map(|f| f.map(|f| f.font.name.clone()));
        assert_eq!(names, std::array::from_fn(|_| Some("fontfinal4_9".to_owned())));
        assert!(fonts.named("fontsmall_5").is_some());
        for rule in [None, Some(FontRule::Stock)] {
            fonts.rule = rule;
            assert_eq!(fonts.pick(9.0).unwrap().font.name, "fontsmall_5", "{rule:?}");
        }
    }

    /// Install-gated: every size of the small set that holds glyphs is read on the Fleet Operations family.
    #[test]
    fn the_small_font_loads_on_the_installed_fleet_operations_family() {
        for (label, root, m) in installs() {
            let Ok(vfs) = Vfs::mount_install(&root, m.as_deref()) else { continue };
            let Some(file) = vfs.list("sprites").into_iter().find(|p| p.to_ascii_lowercase().ends_with("/fontsmall_5.spr")) else { continue };
            let fonts = read_fonts(&vfs);
            let font = fonts.iter().find(|f| f.name.eq_ignore_ascii_case("fontsmall_5")).unwrap_or_else(|| panic!("{label}: {file} not read"));
            let (px, size) = decode_page(&vfs, &font.pages[0].texture).expect("its texture");
            assert!(page_fit(font, 0, size, &px).is_some_and(|fit| fit >= MIN_FIT), "{label}: glyphs beside their sheet");
        }
    }

    /// The same authored table drawn through a mod's `Sprites/font.spr` is found by
    /// `read_fonts` next to nothing else.
    #[test]
    fn read_fonts_loads_armada_i_named_files() {
        let dir = std::env::temp_dir().join(format!("sta64-a1font-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("Sprites")).unwrap();
        for name in ["font.spr", "font_jag.spr"] {
            std::fs::write(dir.join("Sprites").join(name), a1_form(95)).unwrap();
        }
        let mut vfs = Vfs::default();
        vfs.push_dir("root".into(), dir.clone()).unwrap();
        let mut names: Vec<_> = read_fonts(&vfs).into_iter().map(|f| f.name).collect();
        names.sort();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(names, ["font", "font_jag"]);
    }

    /// A size given as one `@include` line is the included file under its own name, whatever the case; a loop
    /// ends, and a missing file is passed over.
    #[test]
    fn a_font_file_that_only_includes_another_loads_under_its_own_name() {
        let dir = std::env::temp_dir().join(format!("sta64-incfont-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("Sprites")).unwrap();
        for (name, text) in [
            ("FontFinal4_13.spr", SAMPLE),
            ("FontFinal4_14.spr", "sprite_table\r\n\r\n@include fontfinal4_13.SPR  # same glyphs"),
            ("FontFinal4_18.spr", "@include FontFinal4_14.spr"),
            ("FontFinal4_24.spr", "@include FontFinal4_24.spr\n@include FontFinal4_24.spr"),
            ("FontFinal4_30.spr", "@include absent.spr"),
            ("FontFinal4_31.spr", "@reference=7\n@include absent.spr\n@include FontFinal4_13.spr"),
        ] {
            std::fs::write(dir.join("Sprites").join(name), text).unwrap();
        }
        let mut vfs = Vfs::default();
        vfs.push_dir("root".into(), dir.clone()).unwrap();
        let mut fonts = read_fonts(&vfs);
        let _ = std::fs::remove_dir_all(&dir);
        fonts.sort_by(|a, b| a.name.cmp(&b.name));
        assert_eq!(fonts.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["fontfinal4_13", "fontfinal4_14", "fontfinal4_18", "fontfinal4_31"]);
        // The settings of the including file do not reach the included one.
        assert!(fonts.iter().all(|f| f.height() == fonts[0].height() && f.pages.len() == fonts[0].pages.len() && f.reference(0) == fonts[0].reference(0)));
    }

    /// Install-gated: Armada I's `font.spr` and `font_jag.spr` load, and every printable
    /// ASCII glyph has a non-empty rectangle inside its texture (letters and digits have ink). Asserts general rules only; nothing of the files is kept.
    #[test]
    fn armada_i_installed_fonts_load() {
        let root = sta_testkit::game_root("Star Trek Armada");
        let Ok(vfs) = Vfs::mount_install(&root, None) else {
            eprintln!("Armada I not installed: skipped");
            return;
        };
        let fonts = read_fonts(&vfs);
        for stem in ["font", "font_jag"] {
            let Some(f) = fonts.iter().find(|f| f.name.eq_ignore_ascii_case(stem)) else {
                if vfs.read(&format!("sprites/{stem}.spr")).is_some() {
                    panic!("{stem}: not read");
                }
                eprintln!("{stem}: not in this install: skipped");
                continue;
            };
            assert!(f.height() > 0.0, "{stem}: no line height");
            let (px, size) = decode_page(&vfs, &f.pages[0].texture)
                .unwrap_or_else(|| panic!("{stem}: texture {} missing", f.pages[0].texture));
            for code in 0x20u8..0x7f {
                let (p, g) = f.glyph(code).unwrap_or_else(|| panic!("{stem}: no glyph {code:#x}"));
                assert!(g.w > 0.0, "{stem}: empty glyph {code:#x}");
                let r = texel_rect(f.reference(p), size, [g.x, g.y, g.w, f.pages[p].height]);
                assert!(
                    r.min.x >= 0.0 && r.min.y >= 0.0 && r.max.x <= size.x as f32 && r.max.y <= size.y as f32,
                    "{stem}: glyph {code:#x} outside its texture"
                );
                if code.is_ascii_alphanumeric() {
                    let ink = (r.min.y as usize..r.max.y as usize)
                        .flat_map(|y| (r.min.x as usize..r.max.x as usize).map(move |x| (x, y)))
                        .any(|(x, y)| px[(y * size.x as usize + x) * 4 + 3] > 0);
                    assert!(ink, "{stem}: glyph {code:#x} has no ink");
                }
            }
            assert!(page_fit(f, 0, size, &px).is_none_or(|v| v >= MIN_FIT), "{stem}: strips do not fit the sheet");
        }
    }

    // ---- Stock HUD text: role rule, per-axis scale, filters (authored data only) ----

    /// An authored font named `name` whose glyphs are all `w` texels wide and `h` tall, its
    /// one page declaring `material`.
    fn authored(name: &str, h: f32, w: f32, material: Option<&str>) -> SpriteFont {
        SpriteFont {
            name: name.into(),
            spacing: 0.0,
            pages: vec![Page {
                texture: "t".into(),
                height: h,
                glyphs: (0x20u8..=0x7e).map(|_| GlyphEntry { x: 0.0, y: 0.0, w }).collect(),
                material: material.map(str::to_owned),
                reference: None,
            }],
            blank: BTreeSet::new(),
        }
    }

    /// Authored role sets: the default role's four sizes, three sizes for the title role
    /// (the one for the top tier left out) and one for the big role.
    fn authored_family(images: &mut Assets<Image>) -> SpriteFonts {
        let mut fonts = SpriteFonts { rule: Some(FontRule::Stock), ..default() };
        for n in [10u32, 13, 16, 20, 15, 19, 24] {
            let name = format!("fontfinal4_{n}");
            let near = images.add(Image::default());
            let lin = images.add(Image::default());
            let mut f = LoadedFont::new(authored(&name, n as f32, 5.5, Some("font")), vec![(near, UVec2::new(256, 256))]);
            f.linear = vec![Some(lin)];
            fonts.fonts.insert(name, f);
        }
        fonts
    }

    fn canvas(hud: Vec2, window: Vec2, fit: crate::shared::settings::HudFit) -> StockTextCanvas {
        StockTextCanvas(Some(crate::render::stock_font::StockCanvas { hud, window, sheet: Vec2::new(1600.0, 1200.0), fit }))
    }

    #[test]
    fn page_materials_are_read_in_file_order() {
        let text = SAMPLE
            .replace("@referenceHeight=128\n", "@referenceHeight=128\n@tmaterial=Wormhole #smooth\n")
            .replace("pageb\t", "@tmaterial=font\npageb\t");
        let f = SpriteFont::parse("f", &text).unwrap();
        let mats: Vec<_> = f.pages.iter().map(|p| p.material.as_deref()).collect();
        assert_eq!(mats, [Some("wormhole"), Some("font")]);
        assert_eq!(SpriteFont::parse("f", SAMPLE).unwrap().pages[0].material, None);
        for m in ["wormhole", "default", "alpha"] {
            assert_eq!(material_filter(Some(m), None), GlyphFilter::Linear, "{m}");
        }
        for m in [Some("interface"), Some("font"), Some("nofilter"), Some("other"), None] {
            for rule in [None, Some(FontRule::Stock), Some(FontRule::Armada1)] {
                assert_eq!(material_filter(m, rule), GlyphFilter::Nearest, "{m:?} {rule:?}");
            }
            let smooth = if m == Some("interface") { GlyphFilter::Linear } else { GlyphFilter::Nearest };
            assert_eq!(material_filter(m, Some(FontRule::Roots)), smooth, "{m:?}");
        }
    }

    /// The two measured frames and the two wide windows, with sets of the same shape.
    #[test]
    fn the_stock_rule_picks_font_scale_and_filter_from_the_hud() {
        use crate::shared::settings::HudFit::{Centred, Stretched};
        let mut images = Assets::<Image>::default();
        let fonts = authored_family(&mut images);
        let pick = |role, hud: Vec2, win: Vec2, fit| {
            let c = canvas(hud, win, fit);
            let (f, ch, k) = fonts.stock_choice(role, &c, 1.0).unwrap();
            (f.font.name.clone(), ch.filter, k)
        };
        let d = StockRole::Default;
        // 1600x1200: the default role 1:1 nearest; the title role's 24 at the third tier's scale, linear.
        let sq = Vec2::new(1600.0, 1200.0);
        assert_eq!(pick(d, sq, sq, Centred), ("fontfinal4_20".into(), GlyphFilter::Nearest, Vec2::ONE));
        assert_eq!(pick(StockRole::Title, sq, sq, Centred), ("fontfinal4_24".into(), GlyphFilter::Linear, Vec2::splat(1.25)));
        // 1280x720 stretched: 16, one on x, three quarters on y, nearest.
        let wide = Vec2::new(1280.0, 720.0);
        assert_eq!(pick(d, wide, wide, Stretched), ("fontfinal4_16".into(), GlyphFilter::Nearest, Vec2::new(1.0, 0.75)));
        // 3440x1440 centred: the canvas is 1920x1440, so the largest default size at 1.2.
        let (name, filter, k) = pick(d, Vec2::new(1920.0, 1440.0), Vec2::new(3440.0, 1440.0), Centred);
        assert_eq!((name.as_str(), filter), ("fontfinal4_20", GlyphFilter::Linear));
        assert!((k - Vec2::splat(1.2)).abs().max_element() < 1e-5, "{k:?}");
        // 1920x1080 centred: the canvas is 1440x1080, the 16 at 1.125, linear.
        let (name, filter, k) = pick(d, Vec2::new(1440.0, 1080.0), Vec2::new(1920.0, 1080.0), Centred);
        assert_eq!((name.as_str(), filter), ("fontfinal4_16", GlyphFilter::Linear));
        assert!((k - Vec2::splat(1.125)).abs().max_element() < 1e-5, "{k:?}");
        // The same window stretched: the window's width decides.
        let (name, ..) = pick(d, Vec2::new(1920.0, 1080.0), Vec2::new(1920.0, 1080.0), Stretched);
        assert_eq!(name, "fontfinal4_20");
        // Another family, or no HUD shown: no choice.
        let mut other = authored_family(&mut images);
        other.rule = None;
        assert!(other.stock_choice(d, &canvas(sq, sq, Centred), 1.0).is_none());
        assert!(fonts.stock_choice(d, &StockTextCanvas::default(), 1.0).is_none());
        // Physical pixels: the same HUD at twice the pixels per unit decides as the double width.
        let (_, ch, _) = fonts.stock_choice(d, &canvas(Vec2::new(800.0, 600.0), sq, Centred), 2.0).unwrap();
        assert_eq!((ch.size, ch.tier), (20, 1600));
    }

    /// Roots' sets (authored): the default role at its smaller sizes with one texel per pixel and
    /// linear sampling, the extra small role from its own set; the stock family is unchanged.
    #[test]
    fn the_roots_rule_picks_its_own_sets_scale_and_filter() {
        use crate::shared::settings::HudFit::{Centred, Stretched};
        let mut images = Assets::<Image>::default();
        let mut fonts = SpriteFonts { rule: Some(FontRule::Roots), ..default() };
        for (prefix, sizes) in [("fontfinal4_", [9u32, 12, 14, 18, 15, 19, 24]), ("fontsmall_", [5, 6, 8, 10, 0, 0, 0])] {
            for n in sizes.into_iter().filter(|n| *n > 0) {
                let name = format!("{prefix}{n}");
                let near = images.add(Image::default());
                let lin = images.add(Image::default());
                let mut f = LoadedFont::new(authored(&name, n as f32, 5.5, Some("font")), vec![(near, UVec2::new(256, 256))]);
                f.linear = vec![Some(lin)];
                fonts.fonts.insert(name, f);
            }
        }
        let pick = |role, hud: Vec2, win: Vec2, fit| {
            let (f, ch, k) = fonts.stock_choice(role, &canvas(hud, win, fit), 1.0).unwrap();
            (f.font.name.clone(), ch.filter, k)
        };
        let sq = Vec2::new(1600.0, 1200.0);
        // 1600 wide: default 18 is the target, drawn linear at one texel per pixel; small 10 likewise.
        assert_eq!(pick(StockRole::Default, sq, sq, Centred), ("fontfinal4_18".into(), GlyphFilter::Linear, Vec2::ONE));
        assert_eq!(pick(StockRole::Small, sq, sq, Centred), ("fontsmall_10".into(), GlyphFilter::Linear, Vec2::ONE));
        // Title keeps the stock size but not the stock scale or sampling.
        assert_eq!(pick(StockRole::Title, sq, sq, Centred), ("fontfinal4_24".into(), GlyphFilter::Linear, Vec2::ONE));
        // 1280x720 stretched: target 14 is loaded: linear, scale 1 on both axes (the stock rule gives 0.75 on y).
        let wide = Vec2::new(1280.0, 720.0);
        assert_eq!(pick(StockRole::Default, wide, wide, Stretched), ("fontfinal4_14".into(), GlyphFilter::Linear, Vec2::ONE));
        // 1920 wide: target 22 is above the largest size: linear as well.
        let hd = Vec2::new(1920.0, 1080.0);
        assert_eq!(pick(StockRole::Default, hd, hd, Stretched), ("fontfinal4_18".into(), GlyphFilter::Linear, Vec2::ONE));
        // The stock family keeps its rule (title at 1.25 here) and has no small role.
        let stock = authored_family(&mut images);
        let (_, ch, k) = stock.stock_choice(StockRole::Title, &canvas(sq, sq, Centred), 1.0).unwrap();
        assert_eq!((ch.filter, k), (GlyphFilter::Linear, Vec2::splat(1.25)));
        assert!(stock.stock_choice(StockRole::Small, &canvas(sq, sq, Centred), 1.0).is_none());
        // No rule: the plain path.
        assert!(SpriteFonts::default().stock_choice(StockRole::Default, &canvas(sq, sq, Centred), 1.0).is_none());
    }

    /// A picture of 96 x 96 whose table counts in 48 x 48: a unit is drawn at two texels and sampled at two times
    /// 96 over 128.
    #[test]
    fn a_finer_picture_is_drawn_by_its_size_and_sampled_as_a_part_of_a_power_of_two() {
        assert_eq!(picture_space(Some([48.0, 48.0]), UVec2::splat(96)), Some((Vec2::splat(2.0), [64.0, 64.0])));
        assert_eq!(picture_space(Some([256.0, 128.0]), UVec2::new(256, 128)), Some((Vec2::ONE, [256.0, 128.0])), "nothing changes");
        assert_eq!(picture_space(Some([128.0, 64.0]), UVec2::new(256, 64)), Some((Vec2::new(2.0, 1.0), [128.0, 64.0])), "per axis");
        assert_eq!(picture_space(None, UVec2::splat(96)), None);
    }

    /// A mod's fonts as files: one in the picture of its own size, and one in a finer picture that is not a power of
    /// two, both with boxes of ink at the cells the engine samples. The stock rule loads and draws the finer one at
    /// its picture's size; the plain path passes over it.
    #[test]
    fn a_font_in_a_finer_picture_loads_and_draws_larger_under_the_stock_rule_only() {
        use crate::shared::settings::HudFit::Centred;
        // 95 cells of 4 x 6 units, 16 to a row, in rows of 8. `per` texels to a unit in the picture.
        let sheet = |side: u16, per: f32| {
            let mut tga = vec![0u8; 18];
            (tga[2], tga[16], tga[17]) = (2, 32, 0x28);
            tga[12..14].copy_from_slice(&side.to_le_bytes());
            tga[14..16].copy_from_slice(&side.to_le_bytes());
            let mut px = vec![0u8; usize::from(side).pow(2) * 4];
            for i in 1..95usize {
                let (x, y) = ((i % 16) as f32 * 4.0 * per, (i / 16) as f32 * 8.0 * per);
                for row in y as usize..(y + 6.0 * per) as usize {
                    for col in x as usize + 1..(x + 4.0 * per) as usize - 1 {
                        let at = (row * usize::from(side) + col) * 4;
                        px[at..at + 4].fill(255);
                    }
                }
            }
            tga.extend(px);
            tga
        };
        let table = |texture: &str, reference: u32| {
            let corners: String = (0..95).map(|i| format!("{}\t{}\n", i % 16 * 4, i / 16 * 8)).collect();
            // The space is written with a fraction, which does not count.
            let widths: String = (0..95).map(|i| if i == 0 { "4.9\n" } else { "4\n" }).collect();
            format!("@referenceWidth={reference}\n@referenceHeight={reference}\n@tmaterial=font\n@animation a_uv\n@keyframes\n{corners}\n@animation a_w\n@keyframes\n{widths}\npagea\t{texture}\t0\t0\t0\t6\t@anim=a_uv\t@anim=a_w\n").into_bytes()
        };
        // 192 over 64 is 3 drawn; times 192 over 256 is 2.25 sampled.
        let files = [
            ("sprites/fontfinal4_9.spr", table("even", 128)), ("sprites/fontfinal4_18.spr", table("fine", 64)), ("sprites/fontmedium.spr", table("fine", 64)),
            ("textures/rgb/even.tga", sheet(128, 1.0)), ("textures/rgb/fine.tga", sheet(192, 2.25)),
        ];
        let root = std::env::temp_dir().join(format!("sta64-fine-font-{}", std::process::id()));
        for (name, bytes) in &files {
            let path = root.join("Data").join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, bytes).unwrap();
        }
        std::fs::write(root.join("Data/manifest.toml"), "[mod]\nid = \"f\"\nname = \"F\"\nversion = \"1.0.0\"\nprofile = \"fo4\"\n").unwrap();
        let vfs = Vfs::mount_install(&root, None).unwrap();
        assert_eq!(sta_content::Profile::detect(&vfs), sta_content::Profile::Fo4);
        let mut app = App::new();
        app.insert_resource(Assets::<Image>::default()).init_resource::<SpriteFonts>().insert_resource(Mounted(vfs)).add_systems(Update, load_fonts);
        app.update();
        std::fs::remove_dir_all(&root).unwrap();
        let fonts = app.world().resource::<SpriteFonts>();
        let sq = Vec2::new(1600.0, 1200.0);
        let (f, choice, k) = fonts.stock_choice(StockRole::Default, &canvas(sq, sq, Centred), 1.0).unwrap();
        assert_eq!((choice.size, k), (18, Vec2::splat(3.0)), "the finer font is loaded, at its picture's size");
        let lay = f.font.layout_xy("a b", k, Pen::Float);
        assert_eq!((lay.width, lay.height), (36.0, 18.0), "a space is four units wide, not 4.9");
        let b = lay.quads[2];
        assert_eq!(b.rect, [24.0, 0.0, 12.0, 18.0]);
        // Code 0x62 is cell 66: the third of the fifth row.
        assert_eq!(texel_rect(f.font.reference(0), f.pages[0].1, b.src), Rect::new(18.0, 72.0, 27.0, 85.5));
        // The plain path keeps to the font whose texels are its units.
        assert_eq!(fonts.for_role(Some(FontRole::Medium), 20.0).unwrap().font.name, "fontfinal4_9");
        assert_eq!(fonts.crisp(Some(FontRole::Medium), 20.0).unwrap().0.font.name, "fontfinal4_9");
    }

    /// Armada II's pen adds the scaled width as it is, so a line does not drift; Armada I's rounds each up.
    #[test]
    fn each_rules_pen_advances_by_the_scaled_width() {
        let f = authored("f", 10.0, 5.5, None);
        let xs = |pen| f.layout_xy("abc", Vec2::new(1.2, 0.75), pen).quads.iter().map(|q| q.rect[0]).collect::<Vec<f32>>();
        for (x, want) in xs(FontRule::Stock.pen()).into_iter().zip([0.0, 6.6, 13.2]) {
            assert!((x - want).abs() < 1e-5, "{x} {want}");
        }
        assert_eq!(xs(FontRule::Roots.pen()), xs(Pen::Float));
        assert_eq!(xs(Pen::Plain), xs(Pen::Float));
        assert_eq!(xs(FontRule::Armada1.pen()), [0.0, 7.0, 14.0], "5.5 * 1.2 = 6.6 advances 7");
        let lay = f.layout_xy("abc", Vec2::new(1.2, 0.75), Pen::Float);
        assert!((lay.quads[0].rect[2] - 6.6).abs() < 1e-5 && (lay.quads[0].rect[3] - 7.5).abs() < 1e-5);
        assert!((lay.width - 19.8).abs() < 1e-4, "{}", lay.width);
        // A whole advance does not round up past itself.
        let w = authored("w", 10.0, 17.0, None).layout_xy("ab", Vec2::ONE, Pen::RoundedUp);
        assert_eq!(w.quads[1].rect[0], 17.0);
    }

    #[test]
    fn a_control_code_is_skipped_with_no_advance() {
        let f = authored("f", 10.0, 5.5, None);
        let scale = Vec2::splat(1.2);
        for text in ["a\tb", "\tab", "\t\ta\tb\t\tc", "a\u{1}b\u{1f}", "a\r"] {
            let plain = text.chars().filter(|c| (*c as u32) >= 0x20).collect::<String>();
            // The stock HUD's text and every other sprite text (tooltips, menus) alike.
            for pen in [Pen::Plain, Pen::Float, Pen::RoundedUp] {
                let (got, want) = (f.layout_xy(text, scale, pen), f.layout_xy(&plain, scale, pen));
                assert_eq!(got.quads.iter().map(|q| q.rect).collect::<Vec<_>>(), want.quads.iter().map(|q| q.rect).collect::<Vec<_>>(), "{text:?}");
                assert_eq!(got.width, want.width, "{text:?}");
            }
        }
        // A line break stays a line break.
        assert_eq!(f.layout_xy("a\nb", scale, Pen::Float).quads.len(), 2);
        assert!(f.layout("a\nb", 1.0).quads[1].rect[1] > 0.0);
    }

    fn resolve_app(fonts: SpriteFonts, canvas: StockTextCanvas) -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<GlyphWords>()
            .insert_resource(fonts)
            .insert_resource(canvas)
            .add_systems(Update, resolve_text);
        app
    }

    /// Stock text draws with the role's font at the HUD's scale and the rule's sampler;
    /// the same text without the stock style keeps the plain crisp path and nearest.
    #[test]
    fn stock_text_takes_the_rule_and_other_text_is_unchanged() {
        use crate::shared::settings::HudFit::Centred;
        let mut images = Assets::<Image>::default();
        let fonts = authored_family(&mut images);
        let nears: Vec<Handle<Image>> = fonts.fonts.values().map(|f| f.pages[0].0.clone()).collect();
        let lin = fonts.named("fontfinal4_20").unwrap().linear[0].clone().unwrap();
        let mut app = resolve_app(fonts, canvas(Vec2::new(1920.0, 1440.0), Vec2::new(3440.0, 1440.0), Centred));
        let stock = app.world_mut().spawn(sprite_text_styled("ab", 18.0, Color::WHITE, SpriteTextStyle::default().stock_label())).id();
        let plain = app.world_mut().spawn(sprite_text_styled("ab", 18.0, Color::WHITE, SpriteTextStyle::default().at_least_size())).id();
        app.update();
        let glyphs = |app: &App, e: Entity| -> Vec<(Handle<Image>, Node)> {
            app.world().get::<Children>(e).unwrap().iter().map(|k| (app.world().get::<ImageNode>(k).unwrap().image.clone(), app.world().get::<Node>(k).unwrap().clone())).collect()
        };
        let s = glyphs(&app, stock);
        assert_eq!(s.len(), 2);
        assert!(s.iter().all(|(i, _)| *i == lin), "20 is not the target 24: linear");
        let px = |v: Val| if let Val::Px(v) = v { v } else { panic!("px") };
        assert!((px(s[0].1.width) - 6.6).abs() < 1e-4 && (px(s[0].1.height) - 24.0).abs() < 1e-4);
        assert!((px(s[1].1.left) - 6.6).abs() < 1e-4, "the advance is not rounded");
        // No baseline lift on the rule's path.
        assert_eq!(px(app.world().get::<Node>(stock).unwrap().top), 0.0);
        // Outside the stock style: nearest, and none of the rule's scale.
        let p = glyphs(&app, plain);
        assert!(!p.is_empty() && p.iter().all(|(i, _)| nears.contains(i)), "plain text samples nearest");
    }

    /// A look that sets its text in a scalable font still draws the engine's own texts by the rule.
    #[test]
    fn the_rule_comes_before_scalable_text() {
        use crate::shared::settings::HudFit::Centred;
        let mut images = Assets::<Image>::default();
        let sq = Vec2::new(1600.0, 1200.0);
        let mut app = resolve_app(authored_family(&mut images), canvas(sq, sq, Centred));
        let style = |stock| SpriteTextStyle { stock, ..SpriteTextStyle::default().with_scalable(true) };
        let ruled = app.world_mut().spawn(sprite_text_styled("ab", 18.0, Color::WHITE, style(Some(StockRole::Default)))).id();
        let plain = app.world_mut().spawn(sprite_text_styled("ab", 18.0, Color::WHITE, style(None))).id();
        app.update();
        let glyphs = |e: Entity| app.world().get::<Children>(e).unwrap().iter().filter(|k| app.world().get::<ImageNode>(*k).is_some()).count();
        assert_eq!((glyphs(ruled), glyphs(plain)), (2, 0));
    }

    /// Stock text no HUD holds takes the rule at the window's own width.
    #[test]
    fn stock_text_in_the_window_needs_no_hud() {
        let mut images = Assets::<Image>::default();
        let mut fonts = authored_family(&mut images);
        fonts.rule = Some(FontRule::Roots);
        // The size this rule asks for at 1600 px; the authored family holds the stock rule's sizes only.
        let mut own = LoadedFont::new(authored("fontfinal4_18", 18.0, 5.5, Some("font")), vec![(images.add(Image::default()), UVec2::new(256, 256))]);
        own.linear = vec![Some(images.add(Image::default()))];
        fonts.fonts.insert("fontfinal4_18".into(), own);
        let expected = {
            let size = Vec2::new(1600.0, 900.0);
            let whole = canvas(size, size, crate::shared::settings::HudFit::Stretched);
            let (font, ..) = fonts.stock_choice(StockRole::Default, &whole, 1.0).unwrap();
            [font.pages[0].0.clone(), font.linear[0].clone().unwrap_or_default()]
        };
        let mut app = resolve_app(fonts, StockTextCanvas::default());
        app.world_mut().spawn((Window { resolution: (1600, 900).into(), ..default() }, PrimaryWindow));
        let e = app.world_mut().spawn(sprite_text_styled("ab", 60.0, Color::WHITE, SpriteTextStyle::default().stock_role_in_window(StockRole::Default))).id();
        app.update();
        let glyph = app.world().get::<Children>(e).unwrap()[0];
        assert!(expected.contains(&app.world().get::<ImageNode>(glyph).unwrap().image));
    }

    /// A page that declares a linear material gets the linear copy for stock text outside the
    /// role rule (an install without the rule), and only for stock text.
    #[test]
    fn a_linear_page_is_drawn_through_a_linear_sampler_for_stock_text_only() {
        let mut images = Assets::<Image>::default();
        let (near, lin) = (images.add(Image::default()), images.add(Image::default()));
        let mut f = LoadedFont::new(authored("font", 12.0, 6.0, Some("wormhole")), vec![(near.clone(), UVec2::new(64, 64))]);
        f.linear = vec![Some(lin.clone())];
        let mut fonts = SpriteFonts::default();
        fonts.fonts.insert("font".into(), f);
        let mut app = resolve_app(fonts, StockTextCanvas::default());
        let stock = app.world_mut().spawn(sprite_text_styled("a", 12.0, Color::WHITE, SpriteTextStyle::default().stock_label())).id();
        let other = app.world_mut().spawn(sprite_text_styled("a", 12.0, Color::WHITE, SpriteTextStyle::default())).id();
        app.update();
        let image = |e: Entity| app.world().get::<ImageNode>(app.world().get::<Children>(e).unwrap()[0]).unwrap().image.clone();
        assert_eq!(image(stock), lin);
        assert_eq!(image(other), near);
    }

    /// Armada I's rule: its one font at the HUD's scale over the base screen, whatever the role, sampled as
    /// its page declares.
    #[test]
    fn armada_one_draws_every_role_in_its_one_font() {
        use crate::shared::settings::HudFit::Centred;
        let mut images = Assets::<Image>::default();
        let mut fonts = SpriteFonts { rule: Some(FontRule::Armada1), ..default() };
        for (name, h) in [("Font", 10.0), ("fontsmall", 20.0)] {
            let near = images.add(Image::default());
            fonts.fonts.insert(name.into(), LoadedFont::new(authored(name, h, 5.5, None), vec![(near, UVec2::new(256, 256))]));
        }
        let c = StockTextCanvas(Some(crate::render::stock_font::StockCanvas {
            hud: Vec2::new(1440.0, 1080.0), window: Vec2::new(1920.0, 1080.0), sheet: Vec2::new(640.0, 480.0), fit: Centred,
        }));
        for role in [StockRole::Default, StockRole::Title] {
            let (f, ch, k) = fonts.stock_choice(role, &c, 1.0).unwrap();
            assert_eq!((f.font.name.as_str(), ch.filter, k), ("Font", GlyphFilter::Nearest, Vec2::splat(2.25)));
        }
    }

    /// Armada I's typed mission title is drawn in its title font, at the same scale; where an install has no
    /// such file the text font stands in. No other text takes the title font, by role or by size.
    #[test]
    fn armada_one_draws_a_mission_title_in_its_title_font_and_nothing_else() {
        use crate::shared::settings::HudFit::Centred;
        let mut images = Assets::<Image>::default();
        let mut fonts = SpriteFonts { rule: Some(FontRule::Armada1), ..default() };
        let mut add = |fonts: &mut SpriteFonts, name: &str, h: f32| {
            let near = images.add(Image::default());
            fonts.fonts.insert(name.into(), LoadedFont::new(authored(name, h, 5.5, None), vec![(near, UVec2::new(256, 256))]));
        };
        add(&mut fonts, "font", 10.0);
        let c = StockTextCanvas(Some(crate::render::stock_font::StockCanvas {
            hud: Vec2::new(1440.0, 1080.0), window: Vec2::new(1920.0, 1080.0), sheet: Vec2::new(640.0, 480.0), fit: Centred,
        }));
        let name = |fonts: &SpriteFonts, role| fonts.stock_choice(role, &c, 1.0).map(|(f, ch, k)| (f.font.name.clone(), ch.size, k));
        assert_eq!(name(&fonts, StockRole::MissionTitle), Some(("font".into(), 10, Vec2::splat(2.25))), "no title file: the text font");
        add(&mut fonts, "Title", 30.0);
        assert_eq!(name(&fonts, StockRole::MissionTitle), Some(("Title".into(), 30, Vec2::splat(2.25))));
        for role in [StockRole::Default, StockRole::Title, StockRole::Big, StockRole::Small] {
            assert_eq!(name(&fonts, role), Some(("font".into(), 10, Vec2::splat(2.25))), "{role:?}");
        }
        // A text without a stock role never takes it either, however near its size is.
        assert_eq!(fonts.pick(30.0).unwrap().font.name, "font");
        assert_eq!(fonts.crisp(None, 30.0).unwrap().0.font.name, "font");
        // The other rules keep a font of that name like any other, and give the mission title their title role.
        fonts.rule = Some(FontRule::Stock);
        assert_eq!(fonts.pick(30.0).unwrap().font.name, "Title");
        let stock = authored_family(&mut images);
        let sq = Vec2::new(1600.0, 1200.0);
        let pick = |role| stock.stock_choice(role, &canvas(sq, sq, Centred), 1.0).map(|(f, ch, k)| (f.font.name.clone(), ch, k));
        assert_eq!(pick(StockRole::MissionTitle), pick(StockRole::Title));
        assert!(pick(StockRole::MissionTitle).is_some());
    }

    /// The title font is read by its own name, whatever the case of the file, and only when asked for:
    /// `read_fonts` keeps to the `font*` files.
    #[test]
    fn the_title_font_file_is_read_by_name() {
        let dir = std::env::temp_dir().join(format!("sta64-a1title-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("Sprites")).unwrap();
        for name in ["font.spr", "Title.spr"] {
            std::fs::write(dir.join("Sprites").join(name), a1_form(95)).unwrap();
        }
        let mut vfs = Vfs::default();
        vfs.push_dir("root".into(), dir.clone()).unwrap();
        let listed: Vec<_> = read_fonts(&vfs).into_iter().map(|f| f.name).collect();
        let title = read_named_font(&vfs, crate::render::stock_font::ARMADA1_TITLE_FONT).map(|f| (f.name, f.pages.len()));
        let missing = read_named_font(&vfs, "headline").is_none();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(listed, ["font"]);
        assert_eq!(title, Some(("title".to_owned(), 1)));
        assert!(missing);
    }

    #[test]
    fn uploaded_pages_carry_the_samplers_and_clamp_to_edge() {
        let mut images = Assets::<Image>::default();
        let ((near, _), smooth) = upload_page(vec![255; 4 * 4 * 4], UVec2::new(4, 4), &mut images, true);
        let smooth = smooth.unwrap();
        assert_eq!(images.get(&near).unwrap().sampler, ImageSampler::nearest());
        assert_eq!(images.get(&smooth).unwrap().sampler, ImageSampler::linear());
        let linear = images.get(&smooth).unwrap();
        assert_eq!(linear.data, images.get(&near).unwrap().data);
        let bevy::image::ImageSampler::Descriptor(d) = &linear.sampler else { panic!("descriptor") };
        assert_eq!(d.address_mode_u, bevy::image::ImageAddressMode::ClampToEdge);
        assert!(upload_page(vec![0; 4], UVec2::new(1, 1), &mut images, false).1.is_none());
    }

    /// Install-gated: every installed profile's default text finds a font through its rule.
    /// Skips without installs.
    #[test]
    fn installed_role_sets_resolve_by_their_profiles_rule() {
        use crate::shared::settings::HudFit::Centred;
        for (label, root, m) in installs() {
            let Ok(vfs) = Vfs::mount_install(&root, m.as_deref()) else { continue };
            let profile = sta_content::Profile::detect(&vfs);
            eprintln!("{label}: {profile:?}");
            let mut fonts = SpriteFonts { rule: FontRule::of(profile), ..default() };
            for f in read_fonts(&vfs) {
                fonts.fonts.insert(f.name.clone(), LoadedFont::new(f, vec![]));
            }
            let sq = Vec2::new(1600.0, 1200.0);
            let c = canvas(sq, sq, Centred);
            let got = fonts.stock_choice(StockRole::Default, &c, 1.0);
            match fonts.rule {
                Some(FontRule::Stock | FontRule::Roots) if fonts.fonts.keys().any(|k| k.to_ascii_lowercase().starts_with("fontfinal4_")) => {
                    let (f, ch, _) = got.unwrap_or_else(|| panic!("{label}: no default font"));
                    assert!(f.font.name.eq_ignore_ascii_case(&format!("fontfinal4_{}", ch.size)), "{label}: {}", f.font.name);
                }
                Some(FontRule::Armada1) => assert!(got.is_some(), "{label}: Armada I's one font"),
                Some(_) => {}
                None => assert!(got.is_none(), "{label}: {profile:?} keeps the plain path"),
            }
        }
    }

    /// The placed stock text of authored fonts: the line box sits in its rectangle by the rule,
    /// with a negative offset when it is taller, a snapped origin, no wrap and no clip.
    #[test]
    fn placed_stock_text_follows_the_rule_in_its_rectangle() {
        use crate::shared::settings::HudFit::Centred;
        let mut images = Assets::<Image>::default();
        let fonts = authored_family(&mut images);
        let sq = Vec2::new(1600.0, 1200.0);
        let mut app = resolve_app(fonts, canvas(sq, sq, Centred));
        let spawn = |app: &mut App, text: &str, h, v, rect: Vec2| {
            let mut style = SpriteTextStyle::default().stock_label().placed(h, v);
            style.place.as_mut().unwrap().rect = rect;
            app.world_mut().spawn(sprite_text_styled(text, 18.0, Color::WHITE, style)).id()
        };
        // The default role draws its 20-high font 1:1 here (a line box of 20) with 5.5-wide
        // glyphs. A 10-high rectangle: (9 - 20) / 2 = -5.5, snapped to -5.
        let left = spawn(&mut app, "ab", HAlign::Left, VAlign::Centre, Vec2::new(50.0, 10.0));
        // Centred both ways: x (49 - 11) / 2 = 19.
        let both = spawn(&mut app, "ab", HAlign::Centre, VAlign::Centre, Vec2::new(50.0, 10.0));
        // Wider than its rectangle: negative x, not wrapped (one row), not clipped.
        let wide = spawn(&mut app, "abcd", HAlign::Centre, VAlign::Top, Vec2::new(10.0, 40.0));
        app.update();
        let px = |v: Val| if let Val::Px(v) = v { v } else { panic!("px") };
        let node = |app: &App, e: Entity| app.world().get::<Node>(e).unwrap().clone();
        let n = node(&app, left);
        assert_eq!((n.position_type, px(n.left), px(n.top)), (PositionType::Absolute, 0.0, -5.0));
        assert_eq!(px(n.height), 20.0);
        let n = node(&app, both);
        assert_eq!((px(n.left), px(n.top), px(n.width)), (19.0, -5.0, 11.0));
        let n = node(&app, wide);
        assert_eq!((px(n.left), px(n.top), px(n.width), px(n.height)), (-6.0, 0.0, 22.0, 20.0), "(9 - 22) / 2 = -6.5 snaps to -6; one line");
        assert!(node(&app, wide).overflow == Overflow::visible());
    }

    /// Marked glyphs of stock text get a one-pixel rule on the bottom row of their cell, in the text
    /// colour; the same style outside the stock rule draws none, and a recolour recolours the rule.
    #[test]
    fn marked_stock_glyphs_get_a_rule_in_the_text_colour() {
        use crate::shared::settings::HudFit::Centred;
        let mut images = Assets::<Image>::default();
        let fonts = authored_family(&mut images);
        let sq = Vec2::new(1600.0, 1200.0);
        let mut app = resolve_app(fonts, canvas(sq, sq, Centred));
        let red = Color::srgb(1.0, 0.0, 0.0);
        let marked = SpriteTextStyle { underline: vec![1], ..SpriteTextStyle::default().stock_label() };
        let a = app.world_mut().spawn(sprite_text_styled("ab", 18.0, red, marked.clone())).id();
        let outside = SpriteTextStyle { underline: vec![1], ..SpriteTextStyle::default().at_least_size() };
        let b = app.world_mut().spawn(sprite_text_styled("ab", 18.0, red, outside)).id();
        app.update();
        let px = |v: Val| if let Val::Px(v) = v { v } else { panic!("px") };
        let rules = |app: &App, e: Entity| -> Vec<(Node, Color)> {
            app.world().get::<Children>(e).unwrap().iter().filter(|k| app.world().get::<UnderlineRule>(*k).is_some()).map(|k| (app.world().get::<Node>(k).unwrap().clone(), app.world().get::<BackgroundColor>(k).unwrap().0)).collect()
        };
        let r = rules(&app, a);
        assert_eq!(r.len(), 1);
        // The default role draws its 20-high font 1:1: 'b' starts after one 6-wide advance; the rule is
        // one pixel on the cell's last row.
        assert_eq!((px(r[0].0.left), px(r[0].0.top), px(r[0].0.width), px(r[0].0.height)), (6.0, 19.0, 6.0, 1.0));
        assert_eq!(r[0].1, red);
        assert_eq!(app.world().get::<Children>(a).unwrap().len(), 3, "two glyphs and the rule");
        assert!(rules(&app, b).is_empty(), "outside the stock rule nothing is underlined");
        // A recolour recolours the rule without laying the text out again.
        let green = Color::srgb(0.0, 1.0, 0.0);
        app.world_mut().get_mut::<SpriteText>(a).unwrap().color = green;
        app.update();
        assert_eq!(rules(&app, a)[0].1, green);
        // The marks gone: the rule goes with them.
        app.world_mut().get_mut::<SpriteTextStyle>(a).unwrap().underline.clear();
        app.update();
        assert!(rules(&app, a).is_empty());
        assert_eq!(app.world().get::<Children>(a).unwrap().len(), 2);
    }

    /// A letter the font lacks takes the text off the stock path, not its underline: the rule stays under the
    /// marked character, a glyph of the font or the borrowed letter itself, also on a later wrapped line.
    #[test]
    fn a_borrowed_letter_keeps_the_underline() {
        use crate::shared::settings::HudFit::Centred;
        let mut images = Assets::<Image>::default();
        let fonts = authored_family(&mut images);
        let sq = Vec2::new(1600.0, 1200.0);
        let mut app = resolve_app(fonts, canvas(sq, sq, Centred));
        let red = Color::srgb(1.0, 0.0, 0.0);
        let marked = |at: usize, wrap: Option<f32>| SpriteTextStyle { underline: vec![at], wrap, ..SpriteTextStyle::default().stock_label() };
        let rules = |app: &App, root: Entity| {
            let (mut out, mut stack) = (Vec::new(), vec![root]);
            while let Some(e) = stack.pop() {
                let Some(kids) = app.world().get::<Children>(e) else { continue };
                for k in kids.iter() {
                    if app.world().get::<UnderlineRule>(k).is_some() {
                        assert_eq!(app.world().get::<BackgroundColor>(k).unwrap().0, red);
                        let beside: Vec<String> = kids.iter().filter_map(|s| app.world().get::<Text>(s).map(|t| t.0.clone())).collect();
                        let n = app.world().get::<Node>(k).unwrap();
                        out.push((beside, n.left, n.width));
                    }
                    stack.push(k);
                }
            }
            out
        };
        let mut spawn = |text: &str, style| app.world_mut().spawn(sprite_text_styled(text, 18.0, red, style)).id();
        let glyph = spawn("\u{4e2d}ab", marked(2, None));
        let borrowed = spawn("a\u{4e2d}\u{4e2d}", marked(2, None));
        let wrapped = spawn("\u{4e2d} ab", marked(3, Some(1.0)));
        let outside = spawn("\u{4e2d}ab", SpriteTextStyle { underline: vec![2], ..SpriteTextStyle::default().at_least_size() });
        app.update();
        let r = rules(&app, glyph);
        assert_eq!(r.len(), 1);
        assert!(r[0].0.is_empty() && r[0].1 == r[0].2, "`b` follows one advance as wide as itself: {r:?}");
        assert_eq!(rules(&app, borrowed), vec![(vec!["\u{4e2d}".to_owned()], Val::Px(0.0), Val::Percent(100.0))]);
        assert_eq!(rules(&app, wrapped).len(), 1);
        assert!(rules(&app, outside).is_empty(), "outside the stock rule nothing is underlined");
    }

    /// STA64's fallback labels keep the plain path: no role font, no placement, the same
    /// nodes as the style they had before the stock rule.
    #[test]
    fn fallback_labels_take_the_plain_path_like_before() {
        use crate::shared::settings::HudFit::Centred;
        let mut images = Assets::<Image>::default();
        let fonts = authored_family(&mut images);
        let sq = Vec2::new(1600.0, 1200.0);
        let mut app = resolve_app(fonts, canvas(sq, sq, Centred));
        let fallback = SpriteTextStyle::default().centered().wrapped(40.0).stock_fallback();
        assert_eq!(fallback.stock, None);
        assert_eq!(fallback.place, None);
        let before = SpriteTextStyle { tint_all: true, ..SpriteTextStyle::default().centered().wrapped(40.0).at_least_size() };
        assert_eq!(fallback, before);
        let a = app.world_mut().spawn(sprite_text_styled("STOP", 18.0, Color::WHITE, fallback)).id();
        let b = app.world_mut().spawn(sprite_text_styled("STOP", 18.0, Color::WHITE, before)).id();
        app.update();
        let kids = |e: Entity| -> Vec<(Handle<Image>, Node)> {
            app.world().get::<Children>(e).unwrap().iter().map(|k| (app.world().get::<ImageNode>(k).unwrap().image.clone(), app.world().get::<Node>(k).unwrap().clone())).collect()
        };
        assert_eq!(kids(a).len(), kids(b).len());
        assert_eq!(app.world().get::<Node>(a).unwrap().top, app.world().get::<Node>(b).unwrap().top);
        assert_eq!(app.world().get::<Node>(a).unwrap().position_type, PositionType::Relative);
    }

    fn role_app(fonts: SpriteFonts, canvas: StockTextCanvas, profile: crate::shared::ui_profile::UiProfile) -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<GlyphWords>()
            .insert_resource(fonts)
            .insert_resource(canvas)
            .insert_resource(profile)
            .add_systems(Update, (apply_stock_roles, resolve_text).chain());
        app
    }

    fn first_image(app: &App, e: Entity) -> Handle<Image> {
        app.world().get::<ImageNode>(app.world().get::<Children>(e).unwrap()[0]).unwrap().image.clone()
    }

    /// Marked texts take the rule of their role (the same font and sampler the HUD's roles get) at
    /// two window widths, and only while the one stock gate holds.
    #[test]
    fn marked_texts_take_their_roles_font_and_filter_at_two_widths() {
        use crate::shared::settings::HudFit::{Centred, Stretched};
        use crate::shared::ui_profile::UiProfile;
        for (hud, window, fit) in [
            (Vec2::new(1600.0, 1200.0), Vec2::new(1600.0, 1200.0), Centred),
            (Vec2::new(1280.0, 720.0), Vec2::new(1280.0, 720.0), Stretched),
        ] {
            let mut images = Assets::<Image>::default();
            let fonts = authored_family(&mut images);
            let c = canvas(hud, window, fit);
            let want = |role| {
                let (f, ch, _) = fonts.stock_choice(role, &c, 1.0).unwrap();
                f.image(0, ch.filter).unwrap().clone()
            };
            let (title_want, default_want) = (want(StockRole::Title), want(StockRole::Default));
            assert_ne!(title_want, default_want);
            let mut app = role_app(fonts, c, UiProfile::Armada2);
            let spawn = |app: &mut App, role: Option<StockRole>| {
                let mark = role.map_or_else(StockRoleMark::none, StockRoleMark::new);
                app.world_mut().spawn((mark, sprite_text_styled("ab", 18.0, Color::WHITE, SpriteTextStyle::default()))).id()
            };
            let (title, default, none) = (spawn(&mut app, Some(StockRole::Title)), spawn(&mut app, Some(StockRole::Default)), spawn(&mut app, None));
            app.update();
            assert_eq!(first_image(&app, title), title_want, "{hud}");
            assert_eq!(first_image(&app, default), default_want, "{hud}");
            assert_eq!(app.world().get::<SpriteTextStyle>(title).unwrap().stock, Some(StockRole::Title));
            assert_eq!(app.world().get::<SpriteTextStyle>(none).unwrap().stock, None, "a text without a role keeps its path");
        }
    }

    /// The Fleet Operations engines' rule reaches marked texts under the Fleet Operations look only.
    #[test]
    fn marked_texts_take_the_fleet_operations_rule_under_its_look() {
        use crate::shared::settings::HudFit::Centred;
        use crate::shared::ui_profile::UiProfile;
        let sq = Vec2::new(1600.0, 1200.0);
        for (rule, profile, want) in [
            (Some(FontRule::Roots), UiProfile::FleetOps, Some(StockRole::Default)),
            (None, UiProfile::FleetOps, None),
            (Some(FontRule::Roots), UiProfile::Lcars, None),
            (Some(FontRule::Roots), UiProfile::Armada2, None),
            (Some(FontRule::Armada1), UiProfile::Armada1, None),
        ] {
            let mut images = Assets::<Image>::default();
            let mut fonts = authored_family(&mut images);
            fonts.rule = rule;
            let mut app = role_app(fonts, canvas(sq, sq, Centred), profile);
            let e = app.world_mut().spawn((StockRoleMark::new(StockRole::Default), sprite_text_styled("ab", 18.0, Color::WHITE, SpriteTextStyle::default()))).id();
            app.update();
            assert_eq!(app.world().get::<SpriteTextStyle>(e).unwrap().stock, want, "{rule:?} {profile:?}");
        }
    }

    /// Outside the gate (STA64's own look, Fleet Operations' look, an install without the rule, no
    /// HUD on screen) the marked texts keep the plain path of the style they were spawned with.
    #[test]
    fn marked_texts_keep_their_path_outside_the_stock_gate() {
        use crate::shared::settings::HudFit::Centred;
        use crate::shared::ui_profile::UiProfile;
        let sq = Vec2::new(1600.0, 1200.0);
        let spawn_plain = |app: &mut App, marked: bool| {
            let text = sprite_text_styled("ab", 18.0, Color::WHITE, SpriteTextStyle::default());
            if marked { app.world_mut().spawn((StockRoleMark::placed(StockRole::Title, HAlign::Left, VAlign::Top, [0.0, 0.0, 50.0, 20.0], (1600.0, 1200.0)), text)).id() } else { app.world_mut().spawn(text).id() }
        };
        let cases: [(UiProfile, bool, bool); 4] = [
            (UiProfile::Lcars, true, true),
            (UiProfile::FleetOps, true, true),
            (UiProfile::Armada2, false, true),
            (UiProfile::Armada2, true, false),
        ];
        for (profile, family, hud) in cases {
            let mut images = Assets::<Image>::default();
            let mut fonts = authored_family(&mut images);
            fonts.rule = family.then_some(FontRule::Stock);
            let canvas = if hud { canvas(sq, sq, Centred) } else { StockTextCanvas::default() };
            let mut app = role_app(fonts, canvas, profile);
            let (marked, plain) = (spawn_plain(&mut app, true), spawn_plain(&mut app, false));
            app.update();
            let style = app.world().get::<SpriteTextStyle>(marked).unwrap();
            assert_eq!((style.stock, style.place), (None, None), "{profile:?} {family} {hud}");
            let nodes = |e: Entity| -> Vec<Node> { app.world().get::<Children>(e).unwrap().iter().map(|k| app.world().get::<Node>(k).unwrap().clone()).collect() };
            assert_eq!(nodes(marked), nodes(plain), "{profile:?} {family} {hud}");
            assert_eq!(app.world().get::<Node>(marked).unwrap().position_type, PositionType::Relative);
        }
    }

    /// The placement of a marked text is its sheet rectangle scaled to the HUD, on the stock path only.
    #[test]
    fn a_marked_placement_scales_its_sheet_rectangle_to_the_hud() {
        use crate::shared::settings::HudFit::Centred;
        use crate::shared::ui_profile::UiProfile;
        let mut images = Assets::<Image>::default();
        let fonts = authored_family(&mut images);
        let mut app = role_app(fonts, canvas(Vec2::new(1920.0, 1440.0), Vec2::new(3440.0, 1440.0), Centred), UiProfile::Armada2);
        let e = app.world_mut().spawn((StockRoleMark::placed(StockRole::Title, HAlign::Centre, VAlign::Centre, [10.0, 20.0, 360.0, 40.0], (1600.0, 1200.0)), sprite_text_styled("ab", 18.0, Color::WHITE, SpriteTextStyle::default()))).id();
        app.update();
        let place = app.world().get::<SpriteTextStyle>(e).unwrap().place.unwrap();
        assert_eq!((place.h, place.v), (HAlign::Centre, VAlign::Centre));
        assert!((place.rect - Vec2::new(432.0, 48.0)).abs().max_element() < 1e-3, "{:?}", place.rect);
    }

    /// A sheet with its own canvas (not the 1600x1200 reference): the centred text ends up centred in
    /// the box the sheet's layout gives, i.e. the rectangle scaled by the HUD over that canvas.
    #[test]
    fn a_centred_text_of_a_sheet_with_its_own_canvas_ends_up_centred() {
        use crate::shared::settings::HudFit::Centred;
        use crate::shared::ui_profile::UiProfile;
        let mut images = Assets::<Image>::default();
        let fonts = authored_family(&mut images);
        // A 1600x1200 HUD; the sheet is 800x600 with a 360x40 title rectangle: the box is 720x80 units.
        let sq = Vec2::new(1600.0, 1200.0);
        let mut app = role_app(fonts, canvas(sq, sq, Centred), UiProfile::Armada2);
        let e = app.world_mut().spawn((StockRoleMark::placed(StockRole::Title, HAlign::Centre, VAlign::Centre, [20.0, 10.0, 360.0, 40.0], (800.0, 600.0)), sprite_text_styled("ab", 18.0, Color::WHITE, SpriteTextStyle::default()))).id();
        app.update();
        let node = app.world().get::<Node>(e).unwrap().clone();
        let px = |v: Val| if let Val::Px(v) = v { v } else { panic!("px") };
        // The title font at this HUD is 24 high (frame) at 1.25, glyphs 5.5 wide: the block is
        // 13.75 wide and 30 high in a 720 x 80 box: ((719 - 13.75) / 2, (79 - 30) / 2) = (352.6, 24.5).
        assert_eq!(node.position_type, PositionType::Absolute);
        assert_eq!((px(node.left), px(node.top), px(node.width), px(node.height)), (353.0, 25.0, 13.75, 30.0));
    }
}
