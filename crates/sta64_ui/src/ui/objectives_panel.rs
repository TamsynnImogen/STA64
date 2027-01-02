//! The stock look of the briefing and objectives panel (the mission's objectives window and message box).
//!
//! **Rule.** In a stock presentation profile the panel is the game's own picture: the pieces of the gui
//! cfg's `objectivesBackgroundPanel` (`objectivesBackgroundPanelSize`, `objectivesBackgroundPanel_<n>`),
//! each cropped from the sprite `<name>.<n>` of `gui_global.spr`, with the text on the cfg's text rectangles and
//! the OK button on `objectivesOkayButtonArea`. The mission's text is STA64's own (objectives state from the
//! mission runtime). Evidence: the keys and sprite names are read from data (Armada I, Armada II, Fleet
//! Operations, Roots); the appearance of the Armada II window is seen in one frame of the original.
//!
//! **Placement (Armada II family).** Only the top left of `objectivesPanelArea` is used: every piece and every
//! child (text rectangles, OK button, black area) is drawn at that corner plus its own rectangle, stretched to it,
//! in list order (a later piece over an earlier one where they overlap), never clipped or scaled to the panel
//! area's size; pieces may reach past the panel area. Read from the executable, static (the Roots engine draws the
//! panel with the same code).
//!
//! **Group.** The panel is one art group, sized by what is drawn (the pieces, the black area, the text and OK
//! rectangles), not by the panel area's width and height. On a window whose aspect is not the cfg canvas's it keeps
//! its aspect and moves as a whole, centred with the HUD's sheet ([`HudFit::Centred`], ADR 0008 H1/H2), or fills the
//! window with the sheet when the player chose [`HudFit::Stretched`]. A group that reaches past the sheet's canvas
//! (Roots' art on its narrower sheets) is moved and, if need be, made smaller until all of it is on the canvas. The
//! original lets it run off the screen, OK button included (seen in one frame): a deliberate difference.
//!
//! **Black area.** A cfg that carries `objectivesBlackArea` has a black rectangle under the pieces
//! (Armada I's frame leaves its window to it); its opacity is **not measured** (drawn opaque, interim).
//!
//! **Fallback.** Without the cfg's pieces, a sprite or a texture, the panel keeps STA64's own look and the reason
//! is logged once; its box is the pieces' extent (else the panel area) at the panel's corner, fitted into the canvas.
//!
//! **Objective list (Armada II family).** A mark column at a fixed offset from the panel's left edge and a text
//! column after the wider of the two marks plus a fixed gap, both ending at the objectives heading's right edge;
//! entries step by their laid-out text height plus half the default font's height; a completed objective's text
//! takes a fixed colour, its mark stays white; there is no failed state. Read from the executable, static. The notes
//! after the list stand one more half line below it. Measured in Roots at three window sizes. The offsets
//! of both columns count in the engine's 1600 wide text space, not in the sheet's units ([`LIST_SPACE`]).
//!
//! **Long text (Armada II family).** Text is wrapped to its rectangle's width and runs on below it: nothing clips or
//! scrolls it. Read from the executable, static.
//!
//! **While it shows** the window holds a match that is not networked and takes the pointer and the keys
//! ([`crate::shared::run::MissionWindow`]; Armada II: seen on the bench).
//!
//! **Not measured here (interim, TODO).** Where Armada I's single text area starts (its text is set inside the black
//! area) and what it does with text longer than its rectangle (clipped here).

use std::sync::Arc;

use bevy::image::CompressedImageFormats;
use bevy::prelude::*;

use crate::render::gui_sprites::{self, GuiImageSampling, GuiSprites};
use super::hud::layout::R;
use super::hud::stock::layout::{StockLayout, fit_canvas};
use crate::shared::settings::HudFit;

/// One piece of the panel's picture.
#[derive(Clone, Debug)]
pub(crate) struct ArtPiece {
    #[cfg_attr(not(test), expect(dead_code, reason = "only tests use it"))]
    pub frame: usize,
    /// Panel-relative, in canvas units.
    pub rect: [f32; 4],
    pub image: Handle<Image>,
    pub crop: Rect,
}

/// The loaded picture of the panel.
#[derive(Clone, Debug)]
pub(crate) struct Art {
    pub pieces: Vec<ArtPiece>,
    /// `objectivesBlackArea`, panel-relative, in canvas units.
    pub black: Option<[f32; 4]>,
}

/// Why the picture could not be had.
#[derive(Debug)]
pub(crate) struct ArtError {
    /// No cfg or no install yet: tried again at the next call, not remembered.
    pub transient: bool,
    pub why: String,
}

impl ArtError {
    fn data(why: impl Into<String>) -> Self {
        Self { transient: false, why: why.into() }
    }
}

/// The picture, loaded once per mount and cfg; a failure from the data is kept and logged once.
#[derive(Resource, Default)]
pub struct ObjectivesArt {
    cache: GuiSprites,
    loaded: Option<Result<Arc<Art>, String>>,
    /// What the cfg said when `loaded` was made: a different cfg is read again.
    sig: Option<String>,
    /// Bumped on every load: a change of the picture redraws the panel.
    pub(crate) generation: u32,
}

impl ObjectivesArt {
    /// Whether a picture is held.
    #[cfg(test)]
    pub(crate) fn is_loaded(&self) -> bool {
        matches!(self.loaded, Some(Ok(_)))
    }

    /// Let go of a loaded picture and its sprite pages (the panel closed); a failure from the data stays.
    pub(crate) fn release(&mut self) {
        if matches!(self.loaded, Some(Ok(_))) {
            self.loaded = None;
            self.cache = GuiSprites::default();
        }
    }

    /// The picture, or `None` (and the reason logged once) when the data does not give one.
    pub(crate) fn get(
        &mut self,
        gui: Option<&sta_content::GuiLayout>,
        vfs: Option<&sta_vfs::Vfs>,
        race: Option<&str>,
        images: &mut Assets<Image>,
    ) -> Option<Arc<Art>> {
        if let Some(g) = gui {
            // The race's table is part of what was read: another race reads again.
            let sig = format!("{} {race:?}", signature(g));
            if self.sig.as_deref() != Some(&sig) {
                self.sig = Some(sig);
                self.loaded = None;
            }
        }
        if self.loaded.is_none() {
            let result = match (gui, vfs) {
                (Some(g), Some(v)) => load_art(g, v, race, images, &mut self.cache),
                _ => Err(ArtError { transient: true, why: "no install or gui cfg yet".to_owned() }),
            };
            match result {
                Ok(art) => {
                    self.generation += 1;
                    self.loaded = Some(Ok(Arc::new(art)));
                }
                Err(e) if e.transient => return None,
                Err(e) => {
                    warn!("objectives panel: {}; the panel keeps its own look", e.why);
                    self.generation += 1;
                    self.loaded = Some(Err(e.why));
                }
            }
        }
        self.loaded.as_ref().and_then(|r| r.as_ref().ok()).cloned()
    }
}

/// The cfg's panel keys, as one string to compare.
fn signature(gui: &sta_content::GuiLayout) -> String {
    let canvas = canvas_of(Some(gui));
    let stock = StockLayout::new(gui, Vec2::new(canvas.0, canvas.1));
    let pieces: Vec<_> = stock.pieces("objectivesBackgroundPanel").into_iter().map(|p| (p.frame, p.name, p.rect.x as i32, p.rect.y as i32, p.rect.w as i32, p.rect.h as i32)).collect();
    format!("{canvas:?} {:?} {:?} {pieces:?}", panel_area(Some(gui)), stock.rect("objectivesBlackArea").map(|r| (r.x, r.y, r.w, r.h)))
}

/// Every `objectivesBackgroundPanel_<n>` piece of the cfg cropped from its sprite `objectives_panel.<n>`
/// (the name the cfg's `objectivesBackgroundPanel` gives) in the interface's list: the table `race` (the local
/// race's, a path in the mount) first, then `gui_global.spr`. Each piece takes its alpha as its material does in the
/// mounted game ([`gui_sprites::interface_alpha`]).
pub(crate) fn load_art(gui: &sta_content::GuiLayout, vfs: &sta_vfs::Vfs, race: Option<&str>, images: &mut Assets<Image>, cache: &mut GuiSprites) -> Result<Art, ArtError> {
    let canvas = canvas_of(Some(gui));
    let stock = StockLayout::new(gui, Vec2::new(canvas.0, canvas.1));
    let pieces = stock.pieces("objectivesBackgroundPanel");
    if pieces.is_empty() {
        return Err(ArtError::data("the gui cfg has no `objectivesBackgroundPanel` pieces"));
    }
    let table = gui_sprites::InterfaceTables::read(vfs, race);
    let mut out = Vec::new();
    for piece in pieces {
        let name = format!("{}.{}", piece.name, piece.frame);
        let sprite = table.sprite(&name).ok_or_else(|| ArtError::data(format!("sprite `{name}` is not in gui_global.spr")))?;
        let (handle, size) = gui_sprites::interface_page(sprite, GuiImageSampling::Nearest, vfs, cache, images, CompressedImageFormats::empty())
            .ok_or_else(|| ArtError::data(format!("texture of `{name}` is missing")))?;
        let crop = gui_sprites::crop(sprite, size).ok_or_else(|| ArtError::data(format!("sprite `{name}` has no usable rectangle")))?;
        out.push(ArtPiece { frame: piece.frame, rect: [piece.rect.x, piece.rect.y, piece.rect.w, piece.rect.h], image: handle, crop });
    }
    let black = stock.rect("objectivesBlackArea").map(|r| [r.x, r.y, r.w, r.h]);
    Ok(Art { pieces: out, black })
}

/// The canvas of the cfg the panel is authored on; 1600 x 1200 without one.
pub(crate) fn canvas_of(gui: Option<&sta_content::GuiLayout>) -> (f32, f32) {
    gui.map(|g| g.canvas).filter(|c| c.0 > 0 && c.1 > 0).map_or((1600.0, 1200.0), |c| (c.0 as f32, c.1 as f32))
}

/// `objectivesPanelArea` (a panel key the cfg keeps with its panel), in canvas units.
pub(crate) fn panel_area(gui: Option<&sta_content::GuiLayout>) -> [f32; 4] {
    gui.and_then(|c| c.panels.iter().find(|(k, _)| k.eq_ignore_ascii_case("objectives")).and_then(|(_, p)| p.area))
        .filter(|r| r.w > 0 && r.h > 0)
        .map_or([192.0, 80.0, 1280.0, 1024.0], |r| [r.x as f32, r.y as f32, r.w as f32, r.h as f32])
}

/// The smallest rectangle (`x y w h`) holding every rectangle of `rects` that has a size; `None` without one.
pub(crate) fn extent(rects: impl IntoIterator<Item = [f32; 4]>) -> Option<[f32; 4]> {
    let mut out: Option<[f32; 4]> = None;
    for r in rects.into_iter().filter(|r| r[2] > 0.0 && r[3] > 0.0) {
        out = Some(match out {
            None => r,
            Some(o) => {
                let (x0, y0) = (o[0].min(r[0]), o[1].min(r[1]));
                let (x1, y1) = ((o[0] + o[2]).max(r[0] + r[2]), (o[1] + o[3]).max(r[1] + r[3]));
                [x0, y0, x1 - x0, y1 - y0]
            }
        });
    }
    out
}

/// The panel's group on the canvas (`x y w h`, canvas units) and its scale: `drawn` (panel-relative, with a size) at
/// the panel area's top left. A group larger than the canvas is made smaller about its centre until it fits, and one
/// that reaches past an edge is moved back in, so the OK button can always be reached (STA64's own rule; the
/// original draws past the edge).
pub(crate) fn group_on_canvas(canvas: (f32, f32), area: [f32; 4], drawn: [f32; 4]) -> ([f32; 4], f32) {
    let scale = (canvas.0 / drawn[2]).min(canvas.1 / drawn[3]).min(1.0);
    let place = |corner: f32, size: f32, room: f32| (corner + size * (1.0 - scale) / 2.0).min(room - size * scale).max(0.0);
    ([place(area[0] + drawn[0], drawn[2], canvas.0), place(area[1] + drawn[1], drawn[3], canvas.1), drawn[2] * scale, drawn[3] * scale], scale)
}

/// The plain box drawn when the art cannot be had, panel-relative: the cfg's pieces' extent, else the panel area's
/// size, at the panel's corner. The caller fits it into the canvas ([`group_on_canvas`]). STA64's own rule (QoL):
/// the original has no such box.
pub(crate) fn fallback_extent(gui: Option<&sta_content::GuiLayout>) -> [f32; 4] {
    let area = panel_area(gui);
    let pieces = gui.map(|g| {
        let canvas = canvas_of(Some(g));
        StockLayout::new(g, Vec2::new(canvas.0, canvas.1)).pieces("objectivesBackgroundPanel").into_iter().map(|p| [p.rect.x, p.rect.y, p.rect.w, p.rect.h]).collect::<Vec<_>>()
    });
    pieces.and_then(extent).unwrap_or([0.0, 0.0, area[2], area[3]])
}

/// The width the list's two offsets are counted in, whatever the sheet's own canvas is: the engine's text space
/// (`stock_font::STOCK_SPACE`). Measured in Roots on a sheet of this width and on a wider one.
pub(crate) const LIST_SPACE: f32 = crate::render::stock_font::STOCK_SPACE.x;
/// The mark column's left edge, in units of [`LIST_SPACE`] from the panel's left edge (Armada II family). Read from
/// the executable, static.
pub(crate) const LIST_MARK_X: f32 = 15.0;
/// The text column's left edge is the wider mark's width plus this, in units of [`LIST_SPACE`] from the panel's left edge
/// (Armada II family). Read from the executable, static.
pub(crate) const LIST_TEXT_AFTER_MARK: f32 = 21.0;
/// Entries step by their laid-out text height plus this many default-font heights (Armada II family). Read from
/// the executable, static.
pub(crate) const LIST_SPACING_LINES: f32 = 0.5;
/// A completed objective's text colour; its mark keeps [`LIST_COLOUR`] (Armada II family). Read from the
/// executable, static.
pub(crate) const LIST_COMPLETE_COLOUR: Color = Color::srgb(0.6, 0.6, 1.0);
/// The colour of the objective marks, the open objectives' text and the notes after the list (Armada II family).
/// Read from the executable, static.
pub(crate) const LIST_COLOUR: Color = Color::WHITE;

/// A rectangle on the canvas on a window of `aspect`, as fractions of the window (`x y w h`): the cfg canvas keeps
/// its aspect and is centred (the group, [`HudFit::Centred`]) or fills the window ([`HudFit::Stretched`]), and the
/// rectangle sits in it as the cfg places it.
pub(crate) fn panel_fractions(canvas: (f32, f32), area: [f32; 4], aspect: f32, fit: HudFit) -> [f32; 4] {
    let aspect = if aspect.is_finite() && aspect > 0.0 { aspect } else { 4.0 / 3.0 };
    let screen = Vec2::new(aspect * 1000.0, 1000.0);
    let group = match fit {
        HudFit::Centred => fit_canvas(Vec2::new(canvas.0, canvas.1), screen).1,
        HudFit::Stretched => R::new(0.0, 0.0, screen.x, screen.y),
    };
    let (sx, sy) = (group.w / canvas.0, group.h / canvas.1);
    [(group.x + area[0] * sx) / screen.x, (group.y + area[1] * sy) / screen.y, area[2] * sx / screen.x, area[3] * sy / screen.y]
}

/// A piece's edges rounded to whole units of the panel so neighbours abut without seams: the left and top
/// edges are the rounded origins, the size the difference of the rounded far edges.
pub(crate) fn snapped(rect: [f32; 4]) -> [f32; 4] {
    let (x0, y0) = (rect[0].round(), rect[1].round());
    let (x1, y1) = ((rect[0] + rect[2]).round(), (rect[1] + rect[3]).round());
    [x0, y0, x1 - x0, y1 - y0]
}

/// The objective line's mark in the stock panel: open `[  ]`, complete `[X]` (Armada II family: read from the
/// executable, static; the open mark also seen in one frame of the Armada II window).
pub(crate) fn mark(done: bool) -> &'static str {
    if done { "[X]" } else { "[  ]" }
}

/// Authored data for the tests: a cfg, a sprite table and a texture that match no stock sheet.
#[cfg(test)]
pub(crate) mod fixtures {
    use std::fs;

    /// A 4:3 canvas of 800 x 600 with a 400 x 300 panel of two pieces, a black area, and its text rectangles.
    pub(crate) const CFG: &str = "\
screenWidth = 800
screenHeight = 600
objectivesPanelArea = 100 50 400 300
objectivesBackgroundPanel = \"objectives_panel\"
objectivesBackgroundPanelSize = 2
objectivesBackgroundPanel_0 = 0 0 200 300
objectivesBackgroundPanel_1 = 200 0 200 300
objectivesBlackArea = 20 60 360 180
objectivesTitleInformationArea = 20 10 360 40
objectivesSummaryInformationArea = 20 60 360 30
objectivesTextInformationArea = 20 90 360 100
objectivesHeaderInformationArea = 20 200 360 30
objectivesOkayButtonArea = 250 260 120 30
";

    /// The same panel with the single text area of a cfg that has no title rectangle.
    pub(crate) const CFG_SINGLE: &str = "\
screenWidth = 800
screenHeight = 600
objectivesPanelArea = 100 50 400 300
objectivesBackgroundPanel = \"objectives_panel\"
objectivesBackgroundPanelSize = 2
objectivesBackgroundPanel_0 = 0 0 200 300
objectivesBackgroundPanel_1 = 200 0 200 300
objectivesBlackArea = 20 60 360 180
objectivesTextInformationArea = 20 4 350 224
objectivesTextColor = 1.0 0.5 0.0
objectivesOkayButtonArea = 250 260 120 30
";

    /// A cfg whose pieces reach past its panel area and overlap (the second over the first), whose text rectangles
    /// are wider than the panel area, and whose art reaches past the canvas's right edge (100 + 750 > 800).
    pub(crate) const CFG_OVERSIZE: &str = "\
screenWidth = 800
screenHeight = 600
objectivesPanelArea = 100 50 400 500
objectivesBackgroundPanel = \"objectives_panel\"
objectivesBackgroundPanelSize = 2
objectivesBackgroundPanel_0 = 0 0 400 300
objectivesBackgroundPanel_1 = 350 0 400 300
objectivesTitleInformationArea = 20 10 600 40
objectivesSummaryInformationArea = 20 60 600 30
objectivesTextInformationArea = 30 90 600 100
objectivesHeaderInformationArea = 20 200 600 30
objectivesOkayButtonArea = 450 250 120 30
";

    /// Under a blended material, so that the picture's alpha counts in every game.
    pub(crate) const SPR: &[u8] = b"@tmaterial=alpha\nobjectives_panel.0 tile 0 0 1 1\nobjectives_panel.1 tile 1 0 1 1\n";

    pub(crate) fn gui(text: &str) -> sta_content::GuiLayout {
        let (cfg, warnings) = sta_content::GuiCfg::parse("synthetic.cfg", text);
        assert!(warnings.is_empty(), "{warnings:?}");
        cfg.layout((800, 600))
    }

    /// A 2x1 true-colour TGA with alpha: one translucent pixel and one opaque.
    pub(crate) fn tga() -> Vec<u8> {
        let mut bytes = vec![0u8; 18];
        bytes[2] = 2;
        bytes[12] = 2;
        bytes[14] = 1;
        bytes[16] = 32;
        bytes[17] = 0x28;
        bytes.extend_from_slice(&[40, 50, 60, 128, 90, 90, 90, 255]);
        bytes
    }

    /// A temporary install root, removed when dropped.
    pub(crate) struct Tmp(std::path::PathBuf);

    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    pub(crate) fn mount(files: &[(&str, Vec<u8>)]) -> (sta_vfs::Vfs, Tmp) {
        let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let root = std::env::temp_dir().join(format!("sta64-objectives-panel-{}-{nonce}", std::process::id()));
        let data = root.join("Data");
        for (name, bytes) in files {
            let path = data.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes).unwrap();
        }
        fs::create_dir_all(&data).unwrap();
        (sta_vfs::Vfs::mount_install(&root, None).unwrap(), Tmp(root))
    }

    /// An install with the panel's sprites and texture.
    pub(crate) fn art_install() -> (sta_vfs::Vfs, Tmp) {
        mount(&[("sprites/gui_global.spr", SPR.to_vec()), ("textures/rgb/tile.tga", tga())])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_panel_keeps_its_aspect_and_is_centred_as_a_whole_on_a_wide_window() {
        // A 4:3 canvas on a 4:3 window: the area is where the cfg puts it, as fractions of the window.
        let area = [192.0, 80.0, 1280.0, 1024.0];
        let f = panel_fractions((1600.0, 1200.0), area, 4.0 / 3.0, crate::shared::settings::HudFit::Centred);
        assert!((f[0] - 0.12).abs() < 1e-4 && (f[1] - 80.0 / 1200.0).abs() < 1e-4 && (f[2] - 0.8).abs() < 1e-4, "{f:?}");
        // 16:9: the group is 4:3 centred, so the panel is as high as before and 3/4 as wide in window terms.
        let w = panel_fractions((1600.0, 1200.0), area, 16.0 / 9.0, crate::shared::settings::HudFit::Centred);
        assert!((w[3] - f[3]).abs() < 1e-4, "same height fraction: {w:?}");
        let real_aspect = (w[2] * 16.0) / (w[3] * 9.0);
        assert!((real_aspect - 1280.0 / 1024.0).abs() < 1e-3, "the panel's own aspect is kept: {real_aspect}");
        let group_left = (1.0 - 0.75) / 2.0;
        assert!((w[0] - (group_left + 0.12 * 0.75)).abs() < 1e-3, "{w:?}");
        // Stretched fills the window per axis.
        let s = panel_fractions((1600.0, 1200.0), area, 16.0 / 9.0, crate::shared::settings::HudFit::Stretched);
        assert!((s[0] - 0.12).abs() < 1e-4 && (s[2] - 0.8).abs() < 1e-4, "{s:?}");
        // A canvas of another size (a 16:9 sheet) uses its own aspect.
        let sheet = panel_fractions((2134.0, 1200.0), [0.0, 0.0, 2134.0, 1200.0], 2134.0 / 1200.0, crate::shared::settings::HudFit::Centred);
        assert!(sheet[0].abs() < 1e-3 && (sheet[2] - 1.0).abs() < 1e-3, "{sheet:?}");
    }

    /// The plain fallback panel (no art) is placed by the same function: a panel centred on its canvas stays
    /// centred on the window whatever the window's aspect.
    #[test]
    fn a_panel_centred_on_its_canvas_stays_centred_on_any_window() {
        let area = [200.0, 100.0, 1200.0, 1000.0];
        for aspect in [4.0 / 3.0, 16.0 / 9.0, 21.0 / 9.0] {
            let f = panel_fractions((1600.0, 1200.0), area, aspect, crate::shared::settings::HudFit::Centred);
            assert!((f[0] + f[2] / 2.0 - 0.5).abs() < 1e-3, "aspect {aspect}: {f:?}");
        }
    }

    #[test]
    fn pieces_snap_so_neighbours_abut() {
        let a = snapped([0.4, 0.0, 85.4, 10.0]);
        let b = snapped([85.8, 0.0, 85.4, 10.0]);
        assert_eq!(a[0] + a[2], b[0], "{a:?} {b:?}");
        assert_eq!(snapped([0.0, 0.0, 256.0, 256.0]), [0.0, 0.0, 256.0, 256.0]);
    }

    #[test]
    fn the_marks_of_an_objective_line() {
        assert_eq!(mark(false), "[  ]");
        assert_eq!(mark(true), "[X]");
    }

    use super::fixtures::*;

    /// A 2x1 picture of 32 bits with the alphas 100 and 128.
    fn faint() -> Vec<u8> {
        let mut bytes = tga();
        (bytes[21], bytes[25]) = (100, 128);
        bytes
    }

    /// The panel's pieces take their alpha as their material does in the mounted game: cut at half in Armada I's
    /// `interface`, solid under `default`, blended elsewhere.
    #[test]
    fn the_pieces_follow_their_material_in_the_mounted_game() {
        for (profile, material, alphas) in [
            ("sta1-classic", "interface", (0, 255)), ("sta1-classic", "default", (255, 255)),
            ("sta2-classic", "interface", (100, 128)), ("sta2-classic", "default", (255, 255)),
            ("fo4", "interface", (100, 128)), ("native", "default", (100, 128)),
        ] {
            let manifest = format!("[mod]\nid = \"art\"\nname = \"Art\"\nversion = \"1.0.0\"\nprofile = \"{profile}\"\n");
            let table = String::from_utf8_lossy(SPR).replace("=alpha", &format!("={material}"));
            let (vfs, _t) = mount(&[("manifest.toml", manifest.into_bytes()), ("sprites/gui_global.spr", table.into_bytes()), ("textures/rgb/tile.tga", faint())]);
            assert_eq!(sta_content::Profile::detect(&vfs), sta_content::Profile::from_name(profile).unwrap());
            let mut images = Assets::<Image>::default();
            let mut cache = crate::render::gui_sprites::GuiSprites::default();
            let art = load_art(&gui(CFG), &vfs, None, &mut images, &mut cache).expect("art");
            let data = images.get(&art.pieces[0].image).unwrap().data.as_ref().unwrap().clone();
            assert_eq!((data[3], data[7]), alphas, "{profile}, {material}");
        }
    }

    /// The race's table defines a piece before the common one; a piece it does not define is the common one.
    #[test]
    fn the_races_table_defines_a_piece_before_the_common_one() {
        let (vfs, _t) = mount(&[
            ("sprites/gui_global.spr", SPR.to_vec()), ("sprites/gui_race.spr", b"objectives_panel.1 own 0 0 1 1\n".to_vec()),
            ("textures/rgb/tile.tga", tga()), ("textures/rgb/own.tga", faint()),
        ]);
        let mut images = Assets::<Image>::default();
        let mut art = ObjectivesArt::default();
        let with_race = art.get(Some(&gui(CFG)), Some(&vfs), Some("sprites/gui_race.spr"), &mut images).expect("loads");
        assert_ne!(with_race.pieces[0].image, with_race.pieces[1].image, "piece 1 is the race's picture");
        assert_eq!(with_race.pieces[1].crop, Rect::new(0.0, 0.0, 1.0, 1.0));
        let common = art.get(Some(&gui(CFG)), Some(&vfs), None, &mut images).expect("another race reads again");
        assert!(!Arc::ptr_eq(&with_race, &common));
        assert_eq!(common.pieces[0].image, common.pieces[1].image, "both pieces from the common table's page");
        assert_eq!(common.pieces[1].crop, Rect::new(1.0, 0.0, 2.0, 1.0));
    }

    #[test]
    fn the_art_is_the_cfg_pieces_cropped_from_the_table_and_keeps_the_texture_alpha() {
        let (vfs, _t) = art_install();
        let mut images = Assets::<Image>::default();
        let mut cache = crate::render::gui_sprites::GuiSprites::default();
        let art = load_art(&gui(CFG), &vfs, None, &mut images, &mut cache).expect("art");
        assert_eq!(art.pieces.iter().map(|p| p.frame).collect::<Vec<_>>(), [0, 1]);
        assert_eq!(art.pieces[1].rect, [200.0, 0.0, 200.0, 300.0]);
        assert_eq!(art.black, Some([20.0, 60.0, 360.0, 180.0]));
        let data = images.get(&art.pieces[0].image).unwrap().data.as_ref().unwrap().clone();
        assert_eq!((data[3], data[7]), (128, 255), "no colour key: the texture's own alpha");
        // A cfg without the black area has none.
        let plain = gui(&CFG.replace("objectivesBlackArea = 20 60 360 180\n", ""));
        assert_eq!(load_art(&plain, &vfs, None, &mut images, &mut cache).unwrap().black, None);
    }

    #[test]
    fn missing_keys_sprites_or_textures_give_no_art_and_say_why() {
        let mut images = Assets::<Image>::default();
        let mut cache = crate::render::gui_sprites::GuiSprites::default();
        let (no_table, _t1) = mount(&[]);
        let why = load_art(&gui(CFG), &no_table, None, &mut images, &mut cache).unwrap_err().why;
        assert!(why.contains("objectives_panel.0"), "{why}");
        let (no_texture, _t2) = mount(&[("sprites/gui_global.spr", SPR.to_vec())]);
        assert!(load_art(&gui(CFG), &no_texture, None, &mut images, &mut cache).unwrap_err().why.contains("texture"));
        let (vfs, _t3) = art_install();
        let why = load_art(&gui("screenWidth = 800\nscreenHeight = 600\n"), &vfs, None, &mut images, &mut cache).unwrap_err().why;
        assert!(why.contains("no `objectivesBackgroundPanel` pieces"), "{why}");
    }

    /// The engine places every piece at the panel's corner plus its own rectangle and never compares the pieces with
    /// the panel area's size: pieces past the area and overlapping pieces are read, in list order.
    #[test]
    fn pieces_past_the_panel_area_or_overlapping_are_read_in_order() {
        let (vfs, _t) = art_install();
        let mut images = Assets::<Image>::default();
        let mut cache = crate::render::gui_sprites::GuiSprites::default();
        let art = load_art(&gui(CFG_OVERSIZE), &vfs, None, &mut images, &mut cache).expect("art past the panel area");
        assert_eq!(art.pieces.iter().map(|p| (p.frame, p.rect)).collect::<Vec<_>>(), [(0, [0.0, 0.0, 400.0, 300.0]), (1, [350.0, 0.0, 400.0, 300.0])]);
    }

    #[test]
    fn the_group_is_what_is_drawn_at_the_panel_corner_fitted_into_the_canvas() {
        assert_eq!(extent([[0.0, 0.0, 400.0, 300.0], [350.0, 0.0, 400.0, 300.0], [450.0, 250.0, 120.0, 30.0], [5.0, 5.0, 0.0, 0.0]]), Some([0.0, 0.0, 750.0, 300.0]));
        assert_eq!(extent([[1.0, 1.0, 0.0, 9.0]]), None);
        // At the corner (100, 50) the art reaches 850 on an 800-wide canvas: moved in, at its own size.
        assert_eq!(group_on_canvas((800.0, 600.0), [100.0, 50.0, 400.0, 500.0], [0.0, 0.0, 750.0, 300.0]), ([50.0, 50.0, 750.0, 300.0], 1.0));
        // Wider than the canvas: made smaller about its centre, then moved in.
        assert_eq!(group_on_canvas((800.0, 600.0), [100.0, 50.0, 400.0, 500.0], [0.0, 0.0, 1600.0, 300.0]), ([0.0, 125.0, 800.0, 150.0], 0.5));
        // Inside the canvas nothing changes; the panel area's own size plays no part.
        assert_eq!(group_on_canvas((800.0, 600.0), [100.0, 50.0, 10.0, 10.0], [0.0, 0.0, 400.0, 300.0]), ([100.0, 50.0, 400.0, 300.0], 1.0));
    }

    /// The plain box (no art) is the pieces' extent, not a panel area taller than the canvas.
    #[test]
    fn the_fallback_box_is_the_pieces_extent_else_the_panel_area() {
        assert_eq!(fallback_extent(Some(&gui(CFG_OVERSIZE))), [0.0, 0.0, 750.0, 300.0]);
        let no_pieces = gui("screenWidth = 800\nscreenHeight = 600\nobjectivesPanelArea = 10 20 300 900\n");
        assert_eq!(fallback_extent(Some(&no_pieces)), [0.0, 0.0, 300.0, 900.0]);
        let (group, _) = group_on_canvas((800.0, 600.0), panel_area(Some(&no_pieces)), fallback_extent(Some(&no_pieces)));
        assert!(group[1] == 0.0 && (group[3] - 600.0).abs() < 0.01, "as high as the canvas: {group:?}");
    }

    #[test]
    fn a_transient_failure_is_retried_a_data_failure_is_kept_and_a_new_cfg_is_read_again() {
        let (vfs, _t) = art_install();
        let mut images = Assets::<Image>::default();
        let mut art = ObjectivesArt::default();
        assert!(art.get(None, Some(&vfs), None, &mut images).is_none() && art.generation == 0, "no cfg yet: nothing remembered");
        assert!(art.get(Some(&gui(CFG)), None, None, &mut images).is_none() && art.generation == 0);
        let first = art.get(Some(&gui(CFG)), Some(&vfs), None, &mut images).expect("loads");
        assert_eq!(art.generation, 1);
        assert!(Arc::ptr_eq(&first, &art.get(Some(&gui(CFG)), Some(&vfs), None, &mut images).unwrap()), "the same cfg is not read again");
        // A cfg the data cannot satisfy is kept as a failure (one log line), and a good one replaces it.
        let missing = CFG.replace("objectives_panel", "no_such_panel");
        assert!(art.get(Some(&gui(&missing)), Some(&vfs), None, &mut images).is_none());
        let after_failure = art.generation;
        assert!(art.get(Some(&gui(&missing)), Some(&vfs), None, &mut images).is_none() && art.generation == after_failure);
        assert!(art.get(Some(&gui(CFG)), Some(&vfs), None, &mut images).is_some());
    }
}
