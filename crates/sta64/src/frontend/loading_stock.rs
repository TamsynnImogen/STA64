//! The stock loading screen: the look the original front end gives a load, read from the
//! mounted content instead of drawn from STA64's theme.
//!
//! The content's loading-screen ODF (found like any ODF, so a mod's copy wins over the base
//! one) gives the progress bar and the tips; the logo model gives the backdrop; `ART_CFG.h`
//! gives how long the finished bar is held. Everything here is data and pure geometry; the
//! screen itself ([`super::loading`]) spawns it. Stock Armada II reads no such ODF: it shows the
//! logo model with a plain bar of its own ([`BarCfg::armada_two`]). A mount without the ODF, or
//! without the model in Armada II, and the other profiles keep STA64's own screen.
//!
//! Evidence grades are given per name below: "exe" is read from the executable (static),
//! "data" is read from the install's data.

use bevy::prelude::*;
use sta_content::OdfIndex;
use sta_vfs::Vfs;

use crate::shared::i18n::Strings;

/// ODF the load hook opens by this fixed name (exe, static; data: present in a Fleet
/// Operations layer). Looked up through the ODF index, so a mod's copy wins.
pub const LOADSCREEN_ODF: &str = "loadscreen.odf";
/// Bar colour at 0 and at 100 percent, three components each in 0..1 (exe, static; data).
const KEY_COLOR_START: &str = "loadbarColorStart";
const KEY_COLOR_END: &str = "loadbarColorEnd";
/// Bar opacity at 0 and at 100 percent (exe, static; data).
const KEY_ALPHA_START: &str = "loadbarTransparencyStart";
const KEY_ALPHA_END: &str = "loadbarTransparencyEnd";
/// Bar size and position, fractions of the window (exe, static; data: they match a frame).
const KEY_BAR_HEIGHT: &str = "loadbarHeight";
const KEY_BAR_WIDTH: &str = "loadbarWidth";
const KEY_BAR_X: &str = "loadbarPositionX";
const KEY_BAR_Y: &str = "loadbarPositionY";
/// Bar runs top to bottom, and backwards (exe, static).
const KEY_BAR_VERTICAL: &str = "loadbarVertical";
const KEY_BAR_INVERT: &str = "loadbarInvert";
/// Tip text position and wrap width, fractions of the window (exe, static; data).
const KEY_TIP_X: &str = "tipPositionX";
const KEY_TIP_Y: &str = "tipPositionY";
const KEY_TIP_WIDTH: &str = "tipWidth";
/// Tip sprite position and size, fractions of the window (exe, static; data).
const KEY_SPRITE_X: &str = "tipSpriteX";
const KEY_SPRITE_Y: &str = "tipSpriteY";
const KEY_SPRITE_SIZE: &str = "tipSpriteSize";
/// Number of tips; tip `N` is the string key `tip<N>` and its sprite `tip<N>Sprite` (exe, static; data).
const KEY_TIP_COUNT: &str = "numberOfTips";
const TIP_PREFIX: &str = "tip";
const TIP_SPRITE_SUFFIX: &str = "Sprite";
/// Milliseconds the full bar stays up after the load (exe, static; data: `ART_CFG.h`).
pub const KEY_LOAD_DELAY: &str = "LOAD_DELAY";
/// The model whose quads are the backdrop, found as any model (data, static; the file's
/// own name in the install's model folder).
pub const LOGO_MODEL: &str = "logo";
/// The sky the Armada II engine draws behind the logo model, in every game of the family (exe, static;
/// measured in Roots). Found by [`sky_model`], so a mod may bring its own.
pub const SKY_MODEL: &str = "mbg02";

/// The engine shows the logo model straight ahead through a camera with this vertical field of
/// view, at this distance from the model's origin (exe, static; the resulting size and place
/// measured at 5:4, 4:3, 16:9 and 21:9). So the window's height alone sets the scale: the picture
/// is never squeezed, a wide window shows the sky beside it and a narrow one cuts its sides.
pub const PICTURE_FOV: f32 = std::f32::consts::FRAC_PI_4;
const PICTURE_DISTANCE: f32 = 700.0;

/// Tile edges closer than this (model units, well under a pixel) are one edge.
const EDGE_WELD: f32 = 0.25;

/// The tip is white in the engine's default text font at the window's size, by the hooks' font rule (read from the
/// hooks, static). This is the size where the install lacks that font, in 1080-line UI units (STA64's own).
pub const TIP_TEXT_SIZE: f32 = 22.0;
// INTERIM: the sprite key gives one size only; the screen draws the sprite square, that
// fraction of the window's width (the sprite's anchor is its top left corner).

// What the hook uses for a key the ODF lacks (read from the hook, static; the same in every
// hook build). Window fractions: bar `[x, y, width, height]`, tip and sprite positions, and
// sizes (the sprite's side is that fraction of the window's width).
const DEFAULT_BAR: [f32; 4] = [0.0375, 0.9625, 0.925, 0.0167];
const DEFAULT_TIP_POS: [f32; 2] = [0.8, 0.8];
const DEFAULT_TIP_WIDTH: f32 = 0.3;
const DEFAULT_SPRITE_POS: [f32; 2] = [0.1, 0.1];
const DEFAULT_SPRITE_SIZE: f32 = 0.1;
// Both bar colours default to the zero colour; the end colour does not fall back to the
// start colour (read from the hook, static; the zero value is read from the file image).
const DEFAULT_BAR_COLOR: [f32; 3] = [0.0; 3];
// Both bar opacities default to fully opaque (read from the hook, static).
const DEFAULT_BAR_ALPHA: f32 = 1.0;

/// Only the Fleet Operations hook reads the loading-screen ODF; neither Armada I nor stock
/// Armada II opens it, so under their profiles a mounted copy is ignored (read from the
/// executables, static).
pub fn profile_reads_loadscreen(profile: sta_content::Profile) -> bool {
    profile.has_fo_hook()
}

/// The bar's look and place.
#[derive(Debug, Clone, PartialEq)]
pub struct BarCfg {
    /// RGB at 0 percent and at 100 percent.
    pub color_start: [f32; 3],
    pub color_end: [f32; 3],
    pub alpha_start: f32,
    pub alpha_end: f32,
    /// `[x, y, width, height]`, fractions of the window.
    pub rect: [f32; 4],
    pub vertical: bool,
    pub invert: bool,
    /// Stock Armada II's place in pixels, in place of the four fields above.
    pub margin: Option<BarMargin>,
}

/// A bar along the foot of the window, in pixels whatever the window's size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BarMargin {
    /// Left of the empty bar and right of the full one.
    pub side: f32,
    /// From the bar's top to the window's foot.
    pub bottom: f32,
    pub thickness: f32,
}

impl Default for BarCfg {
    fn default() -> Self {
        BarCfg {
            color_start: DEFAULT_BAR_COLOR,
            color_end: DEFAULT_BAR_COLOR,
            alpha_start: DEFAULT_BAR_ALPHA,
            alpha_end: DEFAULT_BAR_ALPHA,
            rect: DEFAULT_BAR,
            vertical: false,
            invert: false,
            margin: None,
        }
    }
}

impl BarCfg {
    /// Stock Armada II's own bar: one opaque colour, no key changes it (read from the executable,
    /// static).
    fn armada_two() -> BarCfg {
        const COLOR: [f32; 3] = [0.0, 0.8, 0.99];
        BarCfg {
            color_start: COLOR,
            color_end: COLOR,
            margin: Some(BarMargin { side: 20.0, bottom: 25.0, thickness: 10.0 }),
            ..BarCfg::default()
        }
    }

    /// Colour of the fill at `fraction` (0..1): start to end, alpha too. The result is
    /// limited to what a display shows (the hook does not limit the keys' values).
    pub fn color_at(&self, fraction: f32) -> Color {
        let f = fraction.clamp(0.0, 1.0);
        let mix = |i: usize| (self.color_start[i] + (self.color_end[i] - self.color_start[i]) * f).clamp(0.0, 1.0);
        let alpha = self.alpha_start + (self.alpha_end - self.alpha_start) * f;
        Color::srgba(mix(0), mix(1), mix(2), alpha.clamp(0.0, 1.0))
    }

    /// The filled part at `fraction`, `[left, top, width, height]` as fractions of a window
    /// of `window` pixels (width, height). Nothing is clamped to the window (read from the
    /// hook, static). A horizontal bar has its origin at `(x·W, y·H)`, its length
    /// `width·W·f` to the right and its thickness `height·H` downward. A vertical bar swaps
    /// the axes: origin `(x·H, y·W)`, thickness `height·W` to the right, length `width·H·f`
    /// downward. Invert moves the origin by the full width (`W` or `H`) and negates length
    /// and thickness: leftward and upward for horizontal, upward and leftward for vertical
    /// (read from the hook, static; how the draw routine treats the negative thickness is
    /// not measured).
    pub fn fill_rect(&self, fraction: f32, window: [f32; 2]) -> [f32; 4] {
        let f = fraction.clamp(0.0, 1.0);
        let [w_px, h_px] = window;
        if let Some(m) = self.margin {
            // The engine cuts the length to whole pixels (read from the executable, static).
            let length = ((w_px - 2.0 * m.side).max(0.0).trunc() * f).trunc();
            return [m.side / w_px, (h_px - m.bottom).trunc() / h_px, length / w_px, m.thickness / h_px];
        }
        let [x, y, width, height] = self.rect;
        // Pixels: origin, extent along the bar's growing axis, extent across it.
        let (ox, oy, run_axis, length_unit, thick_unit) = if self.vertical { (x * h_px, y * w_px, h_px, h_px, w_px) } else { (x * w_px, y * h_px, w_px, w_px, h_px) };
        let (mut length, mut thick) = (width * length_unit * f, height * thick_unit);
        let mut origin_along = if self.vertical { oy } else { ox };
        if self.invert {
            origin_along += width * run_axis;
            length = -length;
            thick = -thick;
        }
        let origin_across = if self.vertical { ox } else { oy };
        // Signed extents become boxes with a positive size.
        let (a0, a1) = (origin_along, origin_along + length);
        let (c0, c1) = (origin_across, origin_across + thick);
        let (along, across) = ((a0.min(a1), (a1 - a0).abs()), (c0.min(c1), (c1 - c0).abs()));
        if self.vertical {
            [across.0 / w_px, along.0 / h_px, across.1 / w_px, along.1 / h_px]
        } else {
            [along.0 / w_px, across.0 / h_px, along.1 / w_px, across.1 / h_px]
        }
    }
}

/// One tip: the string key (or literal text) and its sprite. Each is looked up on its own: a tip
/// with a sprite but no text shows the sprite alone (read from the hook, static).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TipCfg {
    pub text_key: Option<String>,
    pub sprite: Option<String>,
}

/// Where the tip's text and sprite go, fractions of the window.
#[derive(Debug, Clone, PartialEq)]
pub struct TipLayout {
    pub text_pos: [f32; 2],
    pub text_width: f32,
    pub sprite_pos: [f32; 2],
    pub sprite_size: f32,
}

impl Default for TipLayout {
    fn default() -> Self {
        TipLayout { text_pos: DEFAULT_TIP_POS, text_width: DEFAULT_TIP_WIDTH, sprite_pos: DEFAULT_SPRITE_POS, sprite_size: DEFAULT_SPRITE_SIZE }
    }
}

/// The loading-screen ODF, read.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LoadScreenCfg {
    pub bar: BarCfg,
    pub tip_layout: TipLayout,
    /// One slot per declared tip (`numberOfTips`); a tip the ODF gives neither a string nor a
    /// sprite for is a gap, which the pick can still land on (exe, static: `Random(numberOfTips)`).
    pub tips: Vec<Option<TipCfg>>,
}

/// Three numbers, split on blanks, commas, semicolons and brackets (the install's own
/// separator is checked by the install-gated test).
fn rgb(odf: &sta_odf::Odf, key: &str) -> Option<[f32; 3]> {
    let text = odf.str(key)?;
    let v: Vec<f32> = text
        .split(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | '(' | ')' | '[' | ']'))
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.trim_end_matches('f').parse().ok())
        .collect();
    (v.len() >= 3 && v[..3].iter().all(|c| c.is_finite())).then(|| [v[0], v[1], v[2]])
}

/// A number key; absent or not finite takes the default. Values are not limited (the hook
/// has no range checks, read from the hook, static).
fn num(odf: &sta_odf::Odf, key: &str, default: f32) -> f32 {
    odf.f32(key).filter(|v| v.is_finite()).unwrap_or(default)
}

impl LoadScreenCfg {
    /// Read the keys; any the ODF lacks takes the hook's default. A tip without a string key
    /// is left out; a tip without a sprite key has no picture.
    pub fn parse(odf: &sta_odf::Odf) -> LoadScreenCfg {
        let d = BarCfg::default();
        let bar = BarCfg {
            color_start: rgb(odf, KEY_COLOR_START).unwrap_or(d.color_start),
            color_end: rgb(odf, KEY_COLOR_END).unwrap_or(d.color_end),
            alpha_start: num(odf, KEY_ALPHA_START, d.alpha_start),
            alpha_end: num(odf, KEY_ALPHA_END, d.alpha_end),
            rect: [
                num(odf, KEY_BAR_X, d.rect[0]),
                num(odf, KEY_BAR_Y, d.rect[1]),
                num(odf, KEY_BAR_WIDTH, d.rect[2]),
                num(odf, KEY_BAR_HEIGHT, d.rect[3]),
            ],
            vertical: odf.bool(KEY_BAR_VERTICAL).unwrap_or(false),
            invert: odf.bool(KEY_BAR_INVERT).unwrap_or(false),
            margin: None,
        };
        let l = TipLayout::default();
        let tip_layout = TipLayout {
            text_pos: [num(odf, KEY_TIP_X, l.text_pos[0]), num(odf, KEY_TIP_Y, l.text_pos[1])],
            text_width: num(odf, KEY_TIP_WIDTH, l.text_width),
            sprite_pos: [num(odf, KEY_SPRITE_X, l.sprite_pos[0]), num(odf, KEY_SPRITE_Y, l.sprite_pos[1])],
            sprite_size: num(odf, KEY_SPRITE_SIZE, l.sprite_size),
        };
        // Bounded so a hostile count cannot make a long list of lookups.
        let count = odf.i64(KEY_TIP_COUNT).unwrap_or(0).clamp(0, 4096) as usize;
        let tips = (0..count)
            .map(|n| {
                let text_key = odf.str(&format!("{TIP_PREFIX}{n}")).filter(|s| !s.trim().is_empty()).map(str::to_owned);
                let sprite = odf.str(&format!("{TIP_PREFIX}{n}{TIP_SPRITE_SUFFIX}")).filter(|s| !s.trim().is_empty()).map(str::to_owned);
                (text_key.is_some() || sprite.is_some()).then_some(TipCfg { text_key, sprite })
            })
            .collect();
        LoadScreenCfg { bar, tip_layout, tips }
    }

    /// Read the ODF from the mount (the highest layer's copy, includes followed), or `None`
    /// where the mount has none.
    pub fn load(vfs: &Vfs) -> Option<LoadScreenCfg> {
        let (index, _) = OdfIndex::build(vfs);
        let odf = sta_odf::resolve_layered(LOADSCREEN_ODF, &mut |name, version| index.load(vfs, name, version)).ok()?;
        Some(LoadScreenCfg::parse(&odf))
    }
}

/// The hold after the load, in seconds, from `ART_CFG.h`'s delay in milliseconds. `None` where
/// the file has no usable value (the screen's own hold stands).
pub fn hold_secs(vfs: &Vfs) -> Option<f32> {
    let text = vfs.read("ART_CFG.h").and_then(Result::ok)?;
    let cfg = sta_assets::cfg_h::CfgH::parse(&String::from_utf8_lossy(&text));
    delay_to_secs(cfg.f32(KEY_LOAD_DELAY)?)
}

fn delay_to_secs(ms: f32) -> Option<f32> {
    (ms.is_finite() && ms >= 0.0).then_some(ms / 1000.0)
}

/// Pick a tip of `count`, uniformly, from a seed. Not part of the sim: the caller seeds it
/// from the OS (or fixes it for a frame run).
pub fn pick_tip(count: usize, seed: u64) -> Option<usize> {
    (count > 0).then(|| (crate::clock::splitmix64(seed) % count as u64) as usize)
}

/// The words of a tip: the game's string for the key where the table has one, else the key
/// itself as written (exe, static: the original shows the raw value when no string matches).
/// A tip without a text key has no words.
pub fn tip_text(strings: Option<&Strings>, key: Option<&str>) -> String {
    key.map_or_else(String::new, |key| strings.map_or(key, |s| s.game_text(key)).to_owned())
}

/// One piece of the logo model, flattened to screen axes: its vertices and its texture.
#[derive(Debug, Clone, PartialEq)]
pub struct LogoPart {
    pub points: Vec<[f32; 3]>,
    pub texture: String,
}

/// A backdrop quad: its texture and where it sits, `[left, top, right, bottom]` in model units
/// from the model's origin (the middle of the window), right and down positive.
#[derive(Debug, Clone, PartialEq)]
pub struct LogoQuad {
    pub texture: String,
    pub edges: [f32; 4],
}

/// The sky model behind the picture: the mount's, else the one in the game's own model folder beside `Data`,
/// which the mount leaves out. Installs of the Fleet Operations family keep it only there, and the engine
/// draws it all the same (measured in Roots). `None` when neither has one.
pub fn sky_model(vfs: &Vfs) -> Result<Option<sta_assets::model::Model>, sta_assets::AssetError> {
    if let Some((path, format)) = sta_assets::find_model(vfs, SKY_MODEL) {
        return sta_assets::load_model(vfs, &path, format).map(Some);
    }
    let Some(path) = sta_content::profile::game_folder_file(vfs, "sod", &format!("{SKY_MODEL}.sod")) else { return Ok(None) };
    let name = path.display().to_string();
    let data = std::fs::read(&path).map_err(|e| sta_assets::AssetError::Io(name.clone(), e))?;
    let sod = sta_assets::a2fmt::sod::Sod::parse(&data).map_err(|e| sta_assets::AssetError::Sod(name, e))?;
    Ok(Some(sta_assets::model::Model::from_sod(&sod)))
}

/// The model's parts as quads. The two axes of widest span are the picture's; each quad shows its
/// whole texture, whatever its size in pixels. Edges that neighbours share come out equal, so
/// [`LogoQuad::pixels`] rounds them to the same pixel.
pub fn logo_quads(parts: &[LogoPart]) -> Vec<LogoQuad> {
    let all = parts.iter().flat_map(|p| p.points.iter().copied());
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    for p in all {
        for a in 0..3 {
            lo[a] = lo[a].min(p[a]);
            hi[a] = hi[a].max(p[a]);
        }
    }
    if lo[0] > hi[0] {
        return Vec::new();
    }
    let span = |a: usize| hi[a] - lo[a];
    let mut axes = [0usize, 1, 2];
    axes.sort_by(|&a, &b| span(b).total_cmp(&span(a)));
    let [mut u, mut v] = [axes[0], axes[1]];
    if u > v {
        std::mem::swap(&mut u, &mut v);
    }
    if span(u) <= 0.0 || span(v) <= 0.0 {
        return Vec::new();
    }
    let mut quads: Vec<LogoQuad> = parts
        .iter()
        .filter(|p| !p.points.is_empty() && !p.texture.is_empty())
        .map(|p| {
            let range = |a: usize| p.points.iter().fold((f32::MAX, f32::MIN), |(mn, mx), q| (mn.min(q[a]), mx.max(q[a])));
            let (x0, x1) = range(u);
            let (y0, y1) = range(v);
            // Model Y points up, the screen's down.
            let (top, bottom) = if v == 1 { (-y1, -y0) } else { (y0, y1) };
            LogoQuad { texture: p.texture.clone(), edges: [x0, top, x1, bottom] }
        })
        .collect();
    weld_edges(&mut quads, [0, 2]);
    weld_edges(&mut quads, [1, 3]);
    quads
}

/// Give edges of one axis (`sides` of [`LogoQuad::edges`]) that nearly coincide one value.
fn weld_edges(quads: &mut [LogoQuad], sides: [usize; 2]) {
    let mut lines: Vec<f32> = quads.iter().flat_map(|q| sides.map(|s| q.edges[s])).collect();
    lines.sort_by(f32::total_cmp);
    lines.dedup_by(|next, kept| *next - *kept < EDGE_WELD);
    for q in quads {
        for s in sides {
            // The kept lines are ascending: an edge belongs to the last one not beyond it.
            let at = lines.partition_point(|l| *l <= q.edges[s]);
            q.edges[s] = lines[at.max(1) - 1];
        }
    }
}

impl LogoQuad {
    /// The quad in a window of `window` physical pixels: `[left, top, width, height]`, whole
    /// pixels. Each edge is rounded by itself, so two quads that share an edge neither overlap
    /// nor leave a gap. The rectangle may run past the window, which cuts it.
    pub fn pixels(&self, window: [f32; 2]) -> [f32; 4] {
        let scale = window[1] / (2.0 * PICTURE_DISTANCE * (PICTURE_FOV * 0.5).tan());
        let at = |edge: f32, extent: f32| (extent * 0.5 + edge * scale).round();
        let [left, top, right, bottom] = self.edges;
        let (l, t) = (at(left, window[0]), at(top, window[1]));
        [l, t, at(right, window[0]) - l, at(bottom, window[1]) - t]
    }
}

/// The parts of a parsed model in model space.
pub fn parts_of(sod: &sta_assets::a2fmt::sod::Sod) -> Vec<LogoPart> {
    sod.nodes
        .iter()
        .enumerate()
        .filter_map(|(i, node)| {
            let mesh = node.mesh()?;
            let m = sod.model_transform(i);
            Some(LogoPart { points: mesh.positions.iter().map(|&p| m.transform_point(p)).collect(), texture: mesh.diffuse_texture()?.to_owned() })
        })
        .collect()
}

/// What the screen shows for one load: read once when the screen first goes up, kept until
/// the load is over (a theme change rebuilds the nodes, not the pick).
#[derive(Debug, Clone, PartialEq)]
pub struct StockPlan {
    pub cfg: LoadScreenCfg,
    pub tip: Option<usize>,
    pub quads: Vec<LogoQuad>,
    pub hold_secs: Option<f32>,
}

impl StockPlan {
    /// The stock screen for this mount, when the look is stock and the mount has what the
    /// profile's engine draws it from: the ODF ([`profile_reads_loadscreen`]), or in stock
    /// Armada II the logo model.
    pub fn build(vfs: &Vfs, stock_look: bool, profile: sta_content::Profile, seed: u64) -> Option<StockPlan> {
        if !stock_look {
            return None;
        }
        let quads = || {
            sta_assets::find_model(vfs, LOGO_MODEL)
                .and_then(|(path, _)| sta_assets::load_sod(vfs, &path).ok())
                .map(|sod| logo_quads(&parts_of(&sod)))
                .unwrap_or_default()
        };
        if profile == sta_content::Profile::Sta2Classic {
            let quads = quads();
            let cfg = LoadScreenCfg { bar: BarCfg::armada_two(), ..LoadScreenCfg::default() };
            // The engine has no tips and does not know the delay key (read from the executable, static).
            return (!quads.is_empty()).then_some(StockPlan { cfg, tip: None, quads, hold_secs: None });
        }
        if !profile_reads_loadscreen(profile) {
            return None;
        }
        let cfg = LoadScreenCfg::load(vfs)?;
        let tip = pick_tip(cfg.tips.len(), seed);
        Some(StockPlan { cfg, tip, quads: quads(), hold_secs: hold_secs(vfs) })
    }

    pub fn current_tip(&self) -> Option<&TipCfg> {
        self.cfg.tips.get(self.tip?)?.as_ref()
    }
}

/// The plan of the load in hand, if the stock screen is up. Cleared when the load ends.
#[derive(Resource, Debug, Default)]
pub struct StockLoadScreen {
    pub plan: Option<StockPlan>,
    /// Fixed seed for the tip pick (a frame run, tests); the OS gives one otherwise.
    pub seed: Option<u64>,
}

impl StockLoadScreen {
    /// The seed of this load's pick: the fixed one, else random bytes from the OS (the
    /// client's own RNG, not the sim's).
    pub fn next_seed(&self) -> u64 {
        self.seed.unwrap_or_else(|| {
            let mut b = [0u8; 8];
            getrandom::fill(&mut b).map_or(0, |()| u64::from_le_bytes(b))
        })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn odf(text: &str) -> sta_odf::Odf {
        let text = text.to_owned();
        sta_odf::resolve("loadscreen.odf", &mut |_| Some(text.clone())).unwrap()
    }

    pub(crate) const SAMPLE: &str = "[LoadScreen]\n\
        loadbarColorStart = \"0.5 0.0 0.2\"\nloadbarColorEnd = \"0.9 0.4 0.0\"\n\
        loadbarTransparencyStart = 0.2\nloadbarTransparencyEnd = 1.0\n\
        loadbarHeight = 0.05\nloadbarWidth = 0.5\nloadbarPositionX = 0.1\nloadbarPositionY = 0.8\n\
        tipPositionX = 0.3\ntipPositionY = 0.2\ntipWidth = 0.5\ntipSpriteX = 0.1\ntipSpriteY = 0.15\ntipSpriteSize = 0.06\n\
        numberOfTips = 4\ntip0 = \"INVENTED_A\"\ntip0Sprite = \"invented_sprite_a\"\ntip1 = \"INVENTED_B\"\n\
        tip3 = \"plain words\"\ntip3Sprite = \"invented_sprite_c\"\n";

    #[test]
    fn parses_every_key() {
        let cfg = LoadScreenCfg::parse(&odf(SAMPLE));
        assert_eq!(cfg.bar.color_start, [0.5, 0.0, 0.2]);
        assert_eq!(cfg.bar.color_end, [0.9, 0.4, 0.0]);
        assert_eq!((cfg.bar.alpha_start, cfg.bar.alpha_end), (0.2, 1.0));
        assert_eq!(cfg.bar.rect, [0.1, 0.8, 0.5, 0.05]);
        assert!(!cfg.bar.vertical && !cfg.bar.invert);
        assert_eq!(cfg.tip_layout, TipLayout { text_pos: [0.3, 0.2], text_width: 0.5, sprite_pos: [0.1, 0.15], sprite_size: 0.06 });
        // tip2 has no string: a gap; tip1 has no sprite: text only.
        let keys: Vec<_> = cfg.tips.iter().map(|t| t.as_ref().map(|t| (t.text_key.as_deref(), t.sprite.as_deref()))).collect();
        assert_eq!(keys, [Some((Some("INVENTED_A"), Some("invented_sprite_a"))), Some((Some("INVENTED_B"), None)), None, Some((Some("plain words"), Some("invented_sprite_c")))]);
    }

    #[test]
    fn a_tip_with_a_sprite_but_no_text_keeps_its_sprite() {
        let cfg = LoadScreenCfg::parse(&odf("[LoadScreen]\nnumberOfTips = 2\ntip0Sprite = \"invented_sprite\"\n"));
        assert_eq!(cfg.tips, [Some(TipCfg { text_key: None, sprite: Some("invented_sprite".into()) }), None]);
        assert_eq!(tip_text(None, None), "");
    }

    #[test]
    fn missing_keys_take_the_hooks_defaults_and_zero_tips() {
        let cfg = LoadScreenCfg::parse(&odf("[LoadScreen]\nloadbarVertical = 1\n"));
        assert_eq!(cfg.bar, BarCfg { vertical: true, ..BarCfg::default() });
        assert_eq!(cfg.bar.rect, DEFAULT_BAR);
        assert_eq!(cfg.tip_layout, TipLayout::default());
        assert_eq!(cfg.tip_layout, TipLayout { text_pos: DEFAULT_TIP_POS, text_width: DEFAULT_TIP_WIDTH, sprite_pos: DEFAULT_SPRITE_POS, sprite_size: DEFAULT_SPRITE_SIZE });
        assert_eq!((cfg.bar.alpha_start, cfg.bar.alpha_end), (DEFAULT_BAR_ALPHA, DEFAULT_BAR_ALPHA));
        assert!(cfg.tips.is_empty());
        assert_eq!(pick_tip(cfg.tips.len(), 7), None);
        // Absent colours are the zero colour, not the theme's.
        assert_eq!((cfg.bar.color_start, cfg.bar.color_end), ([0.0; 3], [0.0; 3]));
        // The end colour does not fall back to the start colour.
        let one = LoadScreenCfg::parse(&odf("[LoadScreen]\nloadbarColorStart = \"0.1 0.2 0.3\"\n"));
        assert_eq!((one.bar.color_start, one.bar.color_end), ([0.1, 0.2, 0.3], [0.0; 3]));
        let end_only = LoadScreenCfg::parse(&odf("[LoadScreen]\nloadbarColorEnd = \"0.4 0.5 0.6\"\n"));
        assert_eq!((end_only.bar.color_start, end_only.bar.color_end), ([0.0; 3], [0.4, 0.5, 0.6]));
        // Values are not limited to the window or to 0..1; only a number that is not one falls back.
        let wide = LoadScreenCfg::parse(&odf("[LoadScreen]\nloadbarPositionX = 0.25\nloadbarWidth = 7\nloadbarPositionY = 0.5\nloadbarHeight = 3\ntipWidth = 2.5\ntipPositionX = -0.5\n"));
        assert_eq!(wide.bar.rect, [0.25, 0.5, 7.0, 3.0]);
        assert_eq!((wide.tip_layout.text_width, wide.tip_layout.text_pos[0]), (2.5, -0.5));
        let bad = LoadScreenCfg::parse(&odf("[LoadScreen]\nloadbarWidth = nan\nnumberOfTips = -2\n"));
        assert_eq!(bad.bar.rect, DEFAULT_BAR);
        assert!(bad.tips.is_empty());
        // Colour separators: blanks, commas, brackets.
        for text in ["0.1 0.2 0.3", "0.1\t0.2\t0.3", "0.1, 0.2, 0.3", "(0.1,0.2,0.3)", "0.1f 0.2f 0.3f", "0.1;0.2;0.3"] {
            let c = LoadScreenCfg::parse(&odf(&format!("[LoadScreen]\nloadbarColorStart = \"{text}\"\n")));
            assert_eq!(c.bar.color_start, [0.1, 0.2, 0.3], "{text}");
        }
    }

    fn near(got: [f32; 4], want: [f32; 4]) {
        assert!(got.iter().zip(want).all(|(g, w)| (g - w).abs() < 1e-5), "{got:?} != {want:?}");
    }

    #[test]
    fn horizontal_bar_geometry_is_window_fractions_and_spills_past_the_window() {
        let sq = [1000.0, 1000.0];
        let bar = BarCfg { rect: [0.1, 0.8, 0.5, 0.05], ..BarCfg::default() };
        near(bar.fill_rect(0.0, sq), [0.1, 0.8, 0.0, 0.05]);
        near(bar.fill_rect(0.5, sq), [0.1, 0.8, 0.25, 0.05]);
        near(bar.fill_rect(2.0, sq), [0.1, 0.8, 0.5, 0.05]); // the load fraction is limited, not the keys
        // Invert: starts at the far end, grows leftward, and the negative thickness puts the bar above y.
        near(BarCfg { invert: true, ..bar.clone() }.fill_rect(0.25, sq), [0.475, 0.75, 0.125, 0.05]);
        // A width of 1.2 starting at 0.3 runs past the right edge; nothing pulls it back.
        let wide = BarCfg { rect: [0.3, 0.5, 1.2, 0.1], ..BarCfg::default() };
        near(wide.fill_rect(1.0, sq), [0.3, 0.5, 1.2, 0.1]);
        // The window's shape does not change a horizontal bar.
        near(bar.fill_rect(0.5, [2100.0, 900.0]), [0.1, 0.8, 0.25, 0.05]);
    }

    #[test]
    fn the_armada_two_bar_keeps_its_pixels_in_every_window() {
        let bar = BarCfg::armada_two();
        for win in [[640.0, 480.0], [1920.0, 1080.0], [3440.0, 1440.0]] {
            let [w, h] = win;
            near(bar.fill_rect(0.0, win), [20.0 / w, (h - 25.0) / h, 0.0, 10.0 / h]);
            near(bar.fill_rect(0.5, win), [20.0 / w, (h - 25.0) / h, (w - 40.0) / 2.0 / w, 10.0 / h]);
            near(bar.fill_rect(1.0, win), [20.0 / w, (h - 25.0) / h, (w - 40.0) / w, 10.0 / h]);
        }
        assert_eq!(bar.color_at(0.0), bar.color_at(1.0));
        assert_eq!(bar.color_at(0.5).to_srgba().alpha, 1.0);
    }

    #[test]
    fn vertical_bar_swaps_the_axes_and_grows_downward() {
        // 21:9 window: 2100 x 900 pixels. x uses the height, y the width, thickness the width,
        // length the height.
        let win = [2100.0, 900.0];
        let bar = BarCfg { rect: [0.1, 0.2, 0.5, 0.05], vertical: true, ..BarCfg::default() };
        // left = 0.1*900/2100, top = 0.2*2100/900, width = 0.05, height = 0.5*f
        near(bar.fill_rect(0.5, win), [0.1 * 900.0 / 2100.0, 0.2 * 2100.0 / 900.0, 0.05, 0.25]);
        near(bar.fill_rect(0.0, win), [0.1 * 900.0 / 2100.0, 0.2 * 2100.0 / 900.0, 0.05, 0.0]);
        // Invert: starts `width` further down, grows upward, thickness leftward.
        let inv = BarCfg { invert: true, ..bar };
        let top = 0.2 * 2100.0 / 900.0;
        near(inv.fill_rect(0.5, win), [0.1 * 900.0 / 2100.0 - 0.05, top + 0.5 - 0.25, 0.05, 0.25]);
    }

    #[test]
    fn only_the_fleet_operations_profiles_read_the_odf() {
        use sta_content::Profile;
        for p in Profile::ALL {
            assert_eq!(profile_reads_loadscreen(p), matches!(p, Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4), "{p:?}");
        }
    }

    #[test]
    fn colour_and_alpha_lerp_from_start_to_end() {
        let bar = LoadScreenCfg::parse(&odf(SAMPLE)).bar;
        let at = |f| bar.color_at(f).to_srgba();
        let (s, e, m) = (at(0.0), at(1.0), at(0.5));
        assert_eq!([s.red, s.green, s.blue, s.alpha], [0.5, 0.0, 0.2, 0.2]);
        assert_eq!([e.red, e.green, e.blue, e.alpha], [0.9, 0.4, 0.0, 1.0]);
        assert!((m.red - 0.7).abs() < 1e-6 && (m.green - 0.2).abs() < 1e-6 && (m.blue - 0.1).abs() < 1e-6 && (m.alpha - 0.6).abs() < 1e-6);
        // No colour in the ODF: black, whatever the load fraction.
        let plain = BarCfg::default().color_at(0.3).to_srgba();
        assert_eq!([plain.red, plain.green, plain.blue, plain.alpha], [0.0, 0.0, 0.0, 1.0]);
        // Start only: it fades to black, not to itself.
        let start = LoadScreenCfg::parse(&odf("[LoadScreen]\nloadbarColorStart = \"0.8 0.4 0.2\"\n")).bar;
        let end = start.color_at(1.0).to_srgba();
        assert_eq!([end.red, end.green, end.blue], [0.0, 0.0, 0.0]);
    }

    #[test]
    fn tip_pick_stays_in_range_and_follows_the_seed() {
        for count in [1usize, 2, 3, 35] {
            let picks: Vec<_> = (0..200).map(|s| pick_tip(count, s).unwrap()).collect();
            assert!(picks.iter().all(|&p| p < count));
            if count > 1 {
                assert!(picks.iter().collect::<std::collections::BTreeSet<_>>().len() > 1, "a pick that never varies");
            }
        }
        assert_eq!(pick_tip(5, 9), pick_tip(5, 9));
        assert_eq!(pick_tip(0, 9), None);
    }

    #[test]
    fn tip_text_is_the_string_or_the_key_as_written() {
        let strings = crate::shared::i18n::Strings::from_game("english", "\"INVENTED_A\", \"Invented words\"");
        assert_eq!(tip_text(Some(&strings), Some("INVENTED_A")), "Invented words");
        assert_eq!(tip_text(Some(&strings), Some("INVENTED_MISSING")), "INVENTED_MISSING");
        assert_eq!(tip_text(None, Some("INVENTED_A")), "INVENTED_A");
    }

    #[test]
    fn delay_becomes_seconds() {
        assert_eq!(delay_to_secs(0.0), Some(0.0));
        assert_eq!(delay_to_secs(2500.0), Some(2.5));
        assert_eq!(delay_to_secs(-1.0), None);
        assert_eq!(delay_to_secs(f32::NAN), None);
    }

    #[test]
    fn the_pick_covers_the_declared_count_gaps_included() {
        let cfg = LoadScreenCfg::parse(&odf("[LoadScreen]\nnumberOfTips = 6\ntip0 = \"A\"\ntip5 = \"F\"\n"));
        assert_eq!(cfg.tips.len(), 6);
        let plan = |seed| StockPlan { cfg: cfg.clone(), tip: pick_tip(cfg.tips.len(), seed), quads: vec![], hold_secs: None };
        let shown: Vec<bool> = (0..300).map(|s| plan(s).current_tip().is_some()).collect();
        assert!(shown.iter().any(|&b| b) && shown.iter().any(|&b| !b), "gaps are picked too");
        let hits = shown.iter().filter(|&&b| b).count();
        assert!((60..140).contains(&hits), "about a third of picks land on a string: {hits}");
    }

    fn part(x: [f32; 2], y: [f32; 2], texture: &str) -> LogoPart {
        LogoPart { points: vec![[x[0], y[0], 0.0], [x[1], y[0], 0.0], [x[1], y[1], 0.0], [x[0], y[1], 0.0]], texture: texture.into() }
    }

    /// Window shapes and sizes: 4:3, 5:4, 16:10, 16:9, 21:9, 32:9, small, odd (a title bar takes
    /// some lines), and taller than wide.
    pub(crate) const WINDOWS: [[f32; 2]; 14] = [
        [1024.0, 768.0], [1600.0, 1200.0], [1280.0, 1024.0], [1680.0, 1050.0], [1920.0, 1200.0], [1920.0, 1080.0], [2560.0, 1440.0],
        [3440.0, 1440.0], [5120.0, 1440.0], [640.0, 360.0], [801.0, 603.0], [1920.0, 1009.0], [1359.0, 979.0], [900.0, 1600.0],
    ];

    /// A picture of `cols` by `rows` equal square tiles of side `side`, the origin in its middle.
    pub(crate) fn grid(cols: i32, rows: i32, side: f32) -> Vec<LogoQuad> {
        let mut parts = Vec::new();
        for r in 0..rows {
            for c in 0..cols {
                let x = (c as f32 - cols as f32 / 2.0) * side;
                let y = (rows as f32 / 2.0 - r as f32) * side;
                parts.push(part([x, x + side], [y - side, y], &format!("invented_{r}_{c}")));
            }
        }
        logo_quads(&parts)
    }

    /// Three upright strips of uneven width, with the tiny misfits a model file can have.
    pub(crate) fn strips() -> Vec<LogoQuad> {
        logo_quads(&[
            part([-450.0, -170.02], [-250.0, 250.0], "invented_left"),
            part([-170.0, 169.98], [-250.0, 250.01], "invented_middle"),
            part([170.0, 450.0], [-250.01, 250.0], "invented_right"),
        ])
    }

    #[test]
    fn logo_quads_keep_model_units_about_the_origin() {
        // Off the middle to the right: the model's origin, not its extent, is the middle.
        let q = logo_quads(&[part([-30.0, -10.0], [-10.0, 10.0], "a"), part([-10.0, 10.0], [-10.0, 10.0], "b"), part([10.0, 50.0], [-10.0, 10.0], "c")]);
        let rects: Vec<_> = q.iter().map(|q| (q.texture.as_str(), q.edges)).collect();
        assert_eq!(rects, [("a", [-30.0, -10.0, -10.0, 10.0]), ("b", [-10.0, -10.0, 10.0, 10.0]), ("c", [10.0, -10.0, 50.0, 10.0])]);
        assert!(logo_quads(&[]).is_empty());
        assert!(logo_quads(&[part([0.0, 0.0], [0.0, 0.0], "flat")]).is_empty());
    }

    #[test]
    fn logo_quads_flip_model_y_to_screen_down() {
        let q = logo_quads(&[part([0.0, 10.0], [0.0, 5.0], "low"), part([0.0, 10.0], [5.0, 10.0], "high")]);
        assert_eq!(q[0].edges, [0.0, -5.0, 10.0, 0.0]);
        assert_eq!(q[1].edges, [0.0, -10.0, 10.0, -5.0]);
    }

    /// The window's height alone sets the picture's scale, the same on both axes.
    #[test]
    fn the_picture_is_undistorted_and_centred_in_every_window() {
        let picture = &logo_quads(&[part([-400.0, 400.0], [-250.0, 250.0], "whole")])[0];
        for [w, h] in WINDOWS {
            let [x, y, pw, ph] = picture.pixels([w, h]);
            // Rounding moves each edge by half a pixel at most.
            assert!((pw - ph * 1.6).abs() <= 2.7, "{w}x{h}: {pw}x{ph} is not 8:5");
            assert!((x + pw / 2.0 - w / 2.0).abs() <= 0.5 && (y + ph / 2.0 - h / 2.0).abs() <= 0.5, "{w}x{h}: off centre");
            let units = 2.0 * PICTURE_DISTANCE * (PICTURE_FOV / 2.0).tan();
            assert!((ph - 500.0 / units * h).abs() <= 1.0, "{w}x{h}: height {ph}");
        }
        // Same height, any width: the same size; a narrow window cuts the sides.
        let size = |w| { let [_, _, pw, ph] = picture.pixels([w, 1080.0]); [pw, ph] };
        assert_eq!(size(1440.0), size(1920.0));
        assert_eq!(size(1920.0), size(2520.0));
        assert!(picture.pixels([1080.0, 1080.0])[0] < 0.0);
    }

    /// Neighbours share their edge pixel in every window: no gap, no overlap, and whole pixels.
    #[test]
    fn tiles_meet_without_gap_or_overlap() {
        let end = |r: [f32; 4]| [r[0] + r[2], r[1] + r[3]];
        for window in WINDOWS.into_iter().chain((700..1100).map(|h| [1366.0, h as f32])) {
            for (cols, rows, side) in [(3, 2, 250.0), (4, 3, 171.3), (1, 1, 500.0), (5, 1, 99.9)] {
                let px: Vec<_> = grid(cols, rows, side).iter().map(|q| q.pixels(window)).collect();
                assert_eq!(px.len(), (cols * rows) as usize);
                for r in 0..rows as usize {
                    for c in 0..cols as usize {
                        let n = r * cols as usize + c;
                        assert!(px[n].iter().all(|v| v.fract() == 0.0) && px[n][2] > 0.0 && px[n][3] > 0.0, "{window:?}: {:?}", px[n]);
                        if c > 0 {
                            assert_eq!(end(px[n - 1])[0], px[n][0], "{window:?}: columns {} and {c}", c - 1);
                        }
                        if r > 0 {
                            assert_eq!(end(px[n - cols as usize])[1], px[n][1], "{window:?}: rows {} and {r}", r - 1);
                        }
                    }
                }
            }
            let px: Vec<_> = strips().iter().map(|q| q.pixels(window)).collect();
            assert_eq!([end(px[0])[0], end(px[1])[0]], [px[1][0], px[2][0]], "{window:?}: uneven strips");
            assert!(px.iter().all(|r| (r[1], r[3]) == (px[0][1], px[0][3])), "{window:?}: one top and one bottom");
        }
    }

    /// An authored picture with a bar frame painted into it, and the ODF rectangles that put the
    /// bar and the tip into it on a 16:9 window: they lie inside it at every 16:9 size.
    #[test]
    fn bar_and_tip_lie_in_the_frames_painted_into_the_picture() {
        let frame = |edges| LogoQuad { texture: "frame".into(), edges };
        // The painted places, in model units from the middle.
        let (bar_frame, tip_frame) = (frame([-360.0, 200.0, 360.0, 240.0]), frame([-300.0, -260.0, 300.0, -200.0]));
        let cfg = LoadScreenCfg::parse(&odf("[LoadScreen]\nloadbarPositionX = 0.16\nloadbarWidth = 0.68\nloadbarPositionY = 0.86\nloadbarHeight = 0.04\ntipPositionX = 0.22\ntipPositionY = 0.07\ntipWidth = 0.56\n"));
        for w in [640.0, 1280.0, 1600.0, 1920.0, 2560.0, 3840.0] {
            let window = [w, w * 9.0 / 16.0];
            let [x, y, fw, fh] = bar_frame.pixels(window);
            let b = cfg.bar.fill_rect(1.0, window);
            let (l, t, r, bottom) = (b[0] * window[0], b[1] * window[1], (b[0] + b[2]) * window[0], (b[1] + b[3]) * window[1]);
            assert!(l >= x && r <= x + fw && t >= y && bottom <= y + fh, "{window:?}: bar {l},{t}..{r},{bottom} in {x},{y} {fw}x{fh}");
            // It fills the frame rather than floating in it.
            assert!(r - l > fw * 0.9, "{window:?}");
            let [x, y, fw, fh] = tip_frame.pixels(window);
            let tip = &cfg.tip_layout;
            let (l, r, t) = (tip.text_pos[0] * window[0], (tip.text_pos[0] + tip.text_width) * window[0], tip.text_pos[1] * window[1]);
            assert!(l >= x && r <= x + fw && t >= y && t < y + fh, "{window:?}: tip {l}..{r} at {t}");
        }
    }

    const FO: sta_content::Profile = sta_content::Profile::Fo3;

    // The mount helpers: a loose layer with authored files.
    pub(crate) fn mount(base: &[(&str, &str)], modded: &[(&str, &str)]) -> (std::path::PathBuf, Vfs) {
        let root = std::env::temp_dir().join(format!("sta64-loadstock-{}-{:x}", std::process::id(), crate::clock::splitmix64(base.len() as u64 * 31 + modded.len() as u64 + std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos() as u64)));
        let write = |dir: &std::path::Path, files: &[(&str, &str)]| {
            for (name, text) in files {
                let path = dir.join(name);
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(path, text).unwrap();
            }
        };
        let (b, m) = (root.join("base"), root.join("mod"));
        std::fs::create_dir_all(&b).unwrap();
        std::fs::create_dir_all(&m).unwrap();
        write(&b, base);
        write(&m, modded);
        let mut vfs = Vfs::default();
        // The first layer pushed has the highest priority.
        vfs.push_dir("mod".into(), m).unwrap();
        vfs.push_dir("base".into(), b).unwrap();
        (root, vfs)
    }

    #[test]
    fn the_sky_comes_from_the_mount_else_from_the_folder_beside_data() {
        let sod = |materials: &[&str]| crate::render::model_scene::sod_with_texture_materials(materials);
        let (root, _) = mount(&[], &[]);
        let write = |path: &str, bytes: Vec<u8>| {
            let path = root.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, bytes).unwrap();
        };
        let nodes = || sky_model(&Vfs::mount_install(&root, None).unwrap()).unwrap().map(|m| m.nodes.len());
        write("Data/info.ini", b"[mod]\nName=Roots\n".to_vec());
        assert_eq!(nodes(), None);
        write(&format!("SOD/{SKY_MODEL}.SOD"), sod(&["default"]));
        let beside = nodes().expect("the game's own");
        write(&format!("Data/sod/{SKY_MODEL}.sod"), sod(&["default", "default"]));
        assert!(nodes().unwrap() > beside, "the mount's copy wins");
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn a_mounted_odf_is_read_and_a_mod_copy_wins() {
        let (root, vfs) = mount(&[("odf/system/loadscreen.odf", SAMPLE), ("ART_CFG.h", "float LOAD_DELAY = 1000.0;\r\n")], &[("odf/system/loadscreen.odf", "[LoadScreen]\nloadbarWidth = 0.25\nnumberOfTips = 1\ntip0 = \"MOD_TIP\"\n")]);
        let cfg = LoadScreenCfg::load(&vfs).unwrap();
        assert_eq!(cfg.bar.rect[2], 0.25, "the mod's file replaces the base file");
        assert_eq!(cfg.tips.len(), 1);
        assert_eq!(cfg.tips[0].as_ref().unwrap().text_key.as_deref(), Some("MOD_TIP"));
        assert_eq!(hold_secs(&vfs), Some(1.0));
        let plan = StockPlan::build(&vfs, true, FO, 3).unwrap();
        assert_eq!(plan.tip, Some(0));
        assert_eq!(plan.hold_secs, Some(1.0));
        assert!(plan.quads.is_empty(), "no model: the screen keeps its own backdrop");
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn no_odf_or_not_the_stock_look_means_no_stock_screen() {
        let (root, vfs) = mount(&[("ART_CFG.h", "float LOAD_DELAY = 1000.0;\r\n")], &[]);
        assert!(LoadScreenCfg::load(&vfs).is_none());
        assert!(StockPlan::build(&vfs, true, FO, 1).is_none());
        std::fs::remove_dir_all(&root).ok();
        let (root, vfs) = mount(&[("odf/system/loadscreen.odf", SAMPLE)], &[]);
        assert!(StockPlan::build(&vfs, false, FO, 1).is_none(), "the native look is untouched");
        assert!(StockPlan::build(&vfs, true, FO, 1).is_some());
        // A mounted file does nothing under the Armada profiles or STA64's own.
        for p in [sta_content::Profile::Sta1Classic, sta_content::Profile::Sta2Classic, sta_content::Profile::Native] {
            assert!(StockPlan::build(&vfs, true, p, 1).is_none(), "{p:?}");
        }
        assert_eq!(hold_secs(&vfs), None, "no ART_CFG.h: the screen's own hold");
        std::fs::remove_dir_all(root).ok();
    }

    /// Install-gated: stock Armada II has the model, and gets the bar without tips or a delay.
    #[test]
    fn the_armada_two_install_gives_the_picture_and_the_plain_bar() {
        let Some(vfs) = sta_testkit::install_with_mod(sta_testkit::Kind::StockSecond).and_then(|f| f.mount()) else {
            return;
        };
        let plan = StockPlan::build(&vfs, true, sta_content::Profile::Sta2Classic, 1).expect("the install has the logo model");
        assert!(!plan.quads.is_empty());
        assert_eq!(plan.cfg.bar, BarCfg::armada_two());
        assert_eq!((plan.tip, plan.hold_secs), (None, None));
        assert!(StockPlan::build(&vfs, false, sta_content::Profile::Sta2Classic, 1).is_none(), "the native look is untouched");
    }

    /// Install-gated: the Roots install's own files carry the keys (read at run time; nothing
    /// is kept).
    #[test]
    fn the_roots_install_has_the_keys() {
        let Some(vfs) = sta_testkit::install_with_mod(sta_testkit::Kind::ModFamily).and_then(|f| f.mount()) else {
            return;
        };
        let cfg = LoadScreenCfg::load(&vfs).expect("the install has the loading-screen ODF");
        assert!(cfg.bar.color_start != [0.0; 3] || cfg.bar.color_end != [0.0; 3], "the colour format parses");
        assert!(cfg.bar.rect[2] > 0.0 && cfg.bar.rect[3] > 0.0, "bar size parsed");
        assert!(!cfg.tips.is_empty(), "the tip count parsed");
        assert!(cfg.tips.iter().any(Option::is_some), "tips have strings");
        assert!(hold_secs(&vfs).is_some(), "the delay key is in the art config");
        let plan = StockPlan::build(&vfs, true, FO, 1).unwrap();
        assert!(!plan.quads.is_empty(), "the logo model gives a backdrop");
        // The picture is about as high as the window and its tiles leave no hole.
        let px: Vec<_> = plan.quads.iter().map(|q| q.pixels([1920.0, 1080.0])).collect();
        let fold = |f: fn(f32, f32) -> f32, v: fn(&[f32; 4]) -> f32| px.iter().map(v).reduce(f).unwrap();
        let (l, r) = (fold(f32::min, |p| p[0]), fold(f32::max, |p| p[0] + p[2]));
        let (t, b) = (fold(f32::min, |p| p[1]), fold(f32::max, |p| p[1] + p[3]));
        assert!((0.9..1.1).contains(&((b - t) / 1080.0)), "{px:?}");
        assert_eq!(px.iter().map(|p| p[2] * p[3]).sum::<f32>(), (r - l) * (b - t), "{px:?}");
    }
}
