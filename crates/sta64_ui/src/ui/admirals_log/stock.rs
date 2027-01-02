//! The Admiral's Log in the classic looks (LOG-A): the window, tabs, player buttons, save and done
//! buttons and the three table screens, laid out from the layout ODF (`sta_content::admirals_log`)
//! and drawn with the install's own art, read at run time.
//!
//! Rules, in our own words (read from the executable, static, unless marked):
//! - The window is drawn on the game's shell canvas; every screen is a child at the layout's dialog
//!   rectangle. A layout that reaches beyond that canvas enlarges it (`window_canvas`, STA64's own).
//! - One player button per seat, the first at the layout's first button, each next one lower by the
//!   button height plus the gap. Its highlighted art shows only for the selected player and only on
//!   the four individual screens (Battles, Ships, Build, Tally); the table screens ignore the
//!   selection. Text: the seat name (at most 15 characters), a line with its team or with how the
//!   player stands to it (`Report::second_line`), and the winner label for a winner. The race icon
//!   is the layout's `<race name>RaceIcon` (or `RaceIconH` when selected) drawn bit-masked with the
//!   player colour.
//! - Tabs: the current tab's art differs from the others; the label is centred with a fixed top
//!   offset.
//! - Table screens: header labels from the label file's log section in the general text colour,
//!   cells in each player's colour (read from the executable, static).
//! - Fleet Operations hooks load a `.png` before the named file at every location, so a mod's own
//!   file of either kind comes before both of a mod below it or of the game (Fleet Operations 3.x
//!   read from its hook, static; 4.0 and Roots inferred: the same patch set).
//!
//! The four individual screens are in `individual`, the Timeline in `timeline`.

mod individual;
mod timeline;

#[cfg(test)]
pub(super) use timeline::{graph_pixels as timeline_graph_pixels, icon_list as timeline_icon_list};
#[cfg(test)]
pub(super) use individual::{OverlayCut, TallyEffectiveness, killer_lines};

use std::collections::HashMap;

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use sta_assets::Rgba;
use sta_content::Profile;
use sta_content::admirals_log::{LABEL_SECTION, LogLayout, Rect, TABLE_LABELS};
use sta_sim::view::Relation;

use super::report::{Report, SecondLine, Tab};
use super::{Action, Dialog, LOG_Z, LogRoot};
use crate::shared::i18n::{Strings, tr};
use crate::render::sprite_font::{SpriteTextStyle, sprite_text_styled};
use crate::ui::theme::{Theme, font_role};
use crate::shared::widgets::{UiButton, WidgetState};

/// The shell canvas the log is laid out on, in pixels: the Armada II family's 800x600, and Roots'
/// larger shell canvas, whose layout file is authored for it (read from data and the Roots engine's
/// display defaults).
pub(super) fn canvas(profile: Profile) -> Vec2 {
    if profile == Profile::Fo4 { Vec2::new(1200.0, 900.0) } else { Vec2::new(800.0, 600.0) }
}

/// The largest canvas a layout can ask for, in pixels; STA64's own rule, with room beyond the largest shell canvas.
const LARGEST_CANVAS: Vec2 = Vec2::new(1600.0, 1200.0);

/// The canvas the log window takes. It is the game's shell canvas as long as every tab, button and
/// the screen rectangle of the layout lie on it, so a layout made for its game keeps its place and
/// size. A layout that puts one of them beyond it (one made for a larger canvas than the game it is
/// loaded under has) enlarges it just enough to hold them, so the log is scaled into the window with
/// its buttons. A rectangle that reaches beyond [`LARGEST_CANVAS`] (a button parked off the screen, a
/// mistyped spacing) is left out: it stays cut off and does not shrink the rest. The background
/// picture does not count; what of it lies beyond the canvas is cut off. STA64's own rule; what the
/// engines draw of such a layout is not measured.
pub(super) fn window_canvas(shell: Vec2, l: &LogLayout, seats: usize) -> Vec2 {
    (0..Tab::ALL.len()).map(|i| l.tab(i))
        .chain((0..seats).map(|i| l.player_button(i)))
        .chain([l.save_rect, l.done_rect, l.dialog_rect])
        .filter(|r| r.w > 0 && r.h > 0)
        .map(|r| Vec2::new(r.x.saturating_add(r.w) as f32, r.y.saturating_add(r.h) as f32))
        .filter(|corner| corner.cmple(LARGEST_CANVAS).all())
        .fold(shell, Vec2::max)
}

/// Drawing constants the engine keeps in code, not in the layout (read from the executable, static;
/// Roots' engine changes these four and nothing else of the log window).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Metrics {
    /// The race icon inside a player button: `x y w h` relative to the button.
    pub icon: [f32; 4],
    /// Left and top inset of a player button's text.
    pub text_inset: Vec2,
    /// A tab label's offset from the tab's top.
    pub tab_text_top: f32,
    /// The button font's height.
    pub font_height: f32,
}

const ARMADA2: Metrics = Metrics { icon: [95.0, 11.0, 26.0, 26.0], text_inset: Vec2::new(8.0, 5.0), tab_text_top: 24.0, font_height: 16.0 };
const ROOTS: Metrics = Metrics { icon: [127.0, 16.0, 41.0, 41.0], text_inset: Vec2::new(6.0, 5.0), tab_text_top: 40.0, font_height: 18.0 };

impl Metrics {
    pub(super) fn of(profile: Profile) -> Metrics {
        if profile == Profile::Fo4 { ROOTS } else { ARMADA2 }
    }
}

/// Characters of the seat name a player button shows (read from the executable, static).
const NAME_CHARS: usize = 15;
/// The least height of a player button's text line, in canvas pixels: smaller text cannot be read, and is cut instead.
const LEAST_LINE: f32 = 10.0;
/// Text lines of the table cells and entry lists, in canvas pixels (INTERIM: the engine's label
/// fonts are not established).
const LINE: f32 = 16.0;

/// The game strings the frame reads (lookup names of the install's string table; read from the
/// executable, static).
const TAB_LABELS: [&str; 8] = [
    "ADLOG_SCORE_TAB", "ADLOG_MILITARY_TAB", "ADLOG_ECONOMY_TAB", "ADLOG_TIMELINE_TAB",
    "ADLOG_BATTLES_TAB", "ADLOG_SHIPS_TAB", "ADLOG_BUILD_TAB", "ADLOG_TALLY_TAB",
];
const WINNER_LABEL: &str = "ADLOG_WINNER_LABEL";
const SAVE_LABEL: &str = "ADLOG_SAVE";
const DONE_LABEL: &str = "ADLOG_DONE";
const TEAM_LABEL: &str = "ADLOG_TEAM_LABEL";
/// How the player stands to a seat, on its button in a match without teams (lookup names of the install's string
/// table; read from the executable, static).
const ALLY_LABEL: &str = "ADLOG_ALLY_LABEL";
const NEUTRAL_LABEL: &str = "ADLOG_NEUTRAL_LABEL";
const ENEMY_LABEL: &str = "ADLOG_ENEMY_LABEL";
const NO_RELATION_LABEL: &str = "ADLOG_NORELATION_LABEL";

/// Whether the selected player's button shows its highlighted art on this screen.
pub(super) fn highlights_player(tab: Tab) -> bool {
    matches!(tab, Tab::Battles | Tab::Ships | Tab::Build | Tab::Tally)
}

/// A player button's lines: the name cut to its length, the second line, and for a winner its label. The engine
/// writes the label behind the second line, in a narrow face (read from the executable, static). In the wider fonts
/// STA64 draws with it would end under the race icon, so it has a line of its own (STA64's own).
pub(super) fn player_lines(name: &str, second: String, winner: Option<String>) -> Vec<String> {
    let name = name.chars().take(NAME_CHARS).collect();
    [name, second].into_iter().chain(winner).collect()
}

/// The box of a player button's text, in canvas pixels relative to the button: from the insets to the button's lower
/// edge, and to the race icon or, without one, to the right edge. Text beyond it is cut. The engine cuts at the
/// button's edges only and draws the icon over the text (read from the executable, static).
/// Three lines start at half the upper inset, so that the last one stays off the button's lower rim (STA64's own).
pub(super) fn text_box(metrics: Metrics, button: Rect, icon: bool, lines: usize) -> Rect {
    let (x, y) = (metrics.text_inset.x as i32, metrics.text_inset.y as i32);
    let y = if lines > 2 { y / 2 } else { y };
    let right = if icon { button.w.min(metrics.icon[0] as i32) } else { button.w };
    Rect { x, y, w: (right - x).max(0), h: (button.h - y).max(0) }
}

/// From one of a winner's text lines to the next, in canvas pixels: the button font's height, or less where that many
/// lines would not fit the height of their box, but never below [`LEAST_LINE`]. The letters keep their size: the font's
/// own room between two lines is what gets smaller.
pub(super) fn winner_line(metrics: Metrics, area: Rect, lines: usize) -> f32 {
    metrics.font_height.min(area.h as f32 / lines.max(1) as f32).max(LEAST_LINE)
}

/// The string-table key of a player button's second line, STA64's own word where the install has no such text, and
/// the team number that follows it.
pub(super) fn second_line_label(line: SecondLine) -> (&'static str, &'static str, Option<u32>) {
    match line {
        SecondLine::Team(number) => (TEAM_LABEL, "Group ", Some(number)),
        SecondLine::Standing(Some(Relation::Ally)) => (ALLY_LABEL, "Ally", None),
        SecondLine::Standing(Some(Relation::Neutral)) => (NEUTRAL_LABEL, "Neutral", None),
        SecondLine::Standing(None) => (NO_RELATION_LABEL, "", None),
        // `Relation` may grow; what is not peace is an enemy.
        SecondLine::Standing(Some(_)) => (ENEMY_LABEL, "Enemy", None),
    }
}

/// The files tried for a layout path, in order: a Fleet Operations hook tries the `.png` of the same
/// name first.
pub(super) fn candidates(path: &str, fo_hook: bool) -> Vec<String> {
    let png = std::path::Path::new(path).with_extension("png").to_string_lossy().replace('\\', "/");
    if fo_hook && !png.eq_ignore_ascii_case(path) { vec![png, path.to_owned()] } else { vec![path.to_owned()] }
}

/// The candidates in the order they are read: those of the topmost mount that has any first, there in the order
/// given, then the next mount's. `mount_of` gives the mount a file comes from, the topmost being 0, or `None` when no
/// mount has it. The hook asks for both files at one place before it goes on to the next (read from the hook,
/// static), so a mod's `.bmp` is drawn, not the `.png` of the game below it.
pub(super) fn by_mount(candidates: Vec<String>, mount_of: impl Fn(&str) -> Option<usize>) -> Vec<String> {
    let mut found: Vec<(usize, String)> = candidates.into_iter().filter_map(|file| Some((mount_of(&file)?, file))).collect();
    // A stable sort: within a mount the order given stays.
    found.sort_by_key(|(mount, _)| *mount);
    found.into_iter().map(|(_, file)| file).collect()
}

/// The race icon drawn through the player colour as a bit mask: every channel of the art ANDed with
/// the colour's channel (the engine's raster operation).
pub(super) fn mask(rgba: &mut Rgba, colour: [u8; 3]) {
    for px in rgba.pixels.chunks_exact_mut(4) {
        for (c, m) in px.iter_mut().zip(colour) { *c &= m; }
    }
}

fn srgb8(colour: Color) -> [u8; 3] {
    let c = colour.to_srgba();
    [c.red, c.green, c.blue].map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)
}

fn rgb(c: [f32; 3]) -> Color { Color::srgb(c[0], c[1], c[2]) }

/// A label's text colour from `generalTextColor`: each part times 255, truncated toward zero, its low eight bits
/// (so a part past 1 or below 0 wraps; read from the executable, static). It colours the column headers of the
/// Score, Military, Economy, Battles and Tally screens and the Tally effectiveness text; the data rows take the
/// player's colour.
pub(super) fn label_colour(c: [f32; 3]) -> Color {
    let [r, g, b] = c.map(|v| ((f64::from(v) * 255.0).trunc() as i64 & 0xff) as u8);
    Color::srgb_u8(r, g, b)
}

/// The engine's default text colour of a log label that no layout key colours: the Timeline legend (read from the
/// executable, static; the same constant in every Armada II family engine).
pub(super) const LEGEND_COLOUR: Color = Color::srgb_u8(0xff, 0xbf, 0x00);

/// The layout of the match's mount and the game profile it was read for.
pub(crate) struct Classic {
    pub layout: std::sync::Arc<LogLayout>,
    pub profile: Profile,
}

/// A loaded picture and its size in pixels.
type Art = (Handle<Image>, Vec2);

/// Install art of the log, loaded on first use; cleared on a remount.
#[derive(Resource, Default)]
pub(crate) struct LogArt {
    images: HashMap<(String, Option<[u8; 3]>), Option<Art>>,
}

impl LogArt {
    pub(super) fn clear(&mut self) { self.images.clear(); }

    fn get(&mut self, vfs: Option<&sta_vfs::Vfs>, images: Option<&mut Assets<Image>>, path: &str, fo_hook: bool, mask_by: Option<[u8; 3]>) -> Option<Art> {
        self.images.entry((path.to_ascii_lowercase(), mask_by)).or_insert_with(|| {
            let (vfs, images) = (vfs?, images?);
            let files = by_mount(candidates(path, fo_hook), |file| vfs.resolve(file).map(|(mount, _)| mount));
            let mut rgba = files.iter().find_map(|file| read(vfs, file))?;
            if let Some(colour) = mask_by { mask(&mut rgba, colour); }
            let size = Vec2::new(rgba.width as f32, rgba.height as f32);
            let mut image = Image::new(
                Extent3d { width: rgba.width, height: rgba.height, depth_or_array_layers: 1 },
                TextureDimension::D2, rgba.pixels, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::default(),
            );
            image.sampler = ImageSampler::linear();
            Some((images.add(image), size))
        }).clone()
    }
}

fn read(vfs: &sta_vfs::Vfs, path: &str) -> Option<Rgba> {
    let bytes = vfs.read(path)?.ok()?;
    let ext = std::path::Path::new(path).extension()?.to_string_lossy().to_ascii_lowercase();
    match ext.as_str() {
        "bmp" => sta_assets::bmp::decode(&bytes).ok(),
        "tga" => sta_assets::decode_tga(path, &bytes).ok(),
        _ => {
            let decoded = image::load_from_memory(&bytes).ok()?;
            let has_alpha = decoded.color().has_alpha();
            let decoded = decoded.into_rgba8();
            Some(Rgba { width: decoded.width(), height: decoded.height(), pixels: decoded.into_raw(), has_alpha })
        }
    }
}

/// Swaps a button's art while it is pressed.
#[derive(Component, Clone)]
pub(super) struct PressArt {
    normal: Handle<Image>,
    /// While the pointer is over it, when the layout has art for that.
    over: Option<Handle<Image>>,
    pressed: Handle<Image>,
}

pub(super) fn press_art(mut buttons: Query<(&WidgetState, &PressArt, &mut ImageNode), Changed<WidgetState>>) {
    for (state, art, mut node) in &mut buttons {
        node.image = match state {
            WidgetState::Pressed => art.pressed.clone(),
            WidgetState::Hovered => art.over.clone().unwrap_or_else(|| art.normal.clone()),
            _ => art.normal.clone(),
        };
    }
}

/// What one draw needs besides the report.
pub(super) struct Frame<'a> {
    pub theme: &'a Theme,
    pub strings: Option<&'a Strings>,
    pub colours: &'a crate::shared::team_colours::TeamColours,
    pub vfs: Option<&'a sta_vfs::Vfs>,
    pub images: Option<&'a mut Assets<Image>>,
    pub art: &'a mut LogArt,
    /// The window's logical size.
    pub avail: Vec2,
}

impl Frame<'_> {
    /// An install picture, loaded once.
    fn load(&mut self, path: &str, fo_hook: bool, mask_by: Option<[u8; 3]>) -> Option<Art> {
        self.art.get(self.vfs, self.images.as_deref_mut(), path, fo_hook, mask_by)
    }

    fn game_text(&self, key: &str, fallback: &str) -> String {
        self.strings.and_then(|s| s.native_text(key)).map_or_else(|| tr(fallback), str::to_owned)
    }

    /// A class name as the game shows it: looked up in the string table, else as written.
    fn class_text(&self, name: &str) -> String {
        self.strings.and_then(|s| s.native_text(name)).unwrap_or(name).to_owned()
    }

    fn label(&self, key: &str) -> String {
        self.strings.and_then(|s| s.section_label(LABEL_SECTION, key)).map_or_else(|| key.to_owned(), str::to_owned)
    }

    /// A column header from the label file's log section, or STA64's own word where the install has none.
    fn label_or(&self, key: &str, own: &str) -> String {
        self.strings.and_then(|s| s.section_label(LABEL_SECTION, key)).map_or_else(|| tr(own), str::to_owned)
    }
}

/// Canvas pixels to window pixels: the canvas fitted inside the window, never stretched.
pub(super) fn scale(avail: Vec2, canvas: Vec2) -> f32 {
    if avail.x <= 0.0 || avail.y <= 0.0 { 1.0 } else { (avail / canvas).min_element() }
}

/// A box whose text is centred across its width.
fn centred(r: Rect, k: f32) -> Node {
    Node { justify_content: JustifyContent::Center, ..at(r, Vec2::ZERO, k) }
}

fn at(r: Rect, origin: Vec2, k: f32) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: px((origin.x + r.x as f32) * k), top: px((origin.y + r.y as f32) * k),
        width: px(r.w.max(0) as f32 * k), height: px(r.h.max(0) as f32 * k),
        overflow: Overflow::clip(), ..default()
    }
}

fn text(f: &Frame, s: impl Into<String>, size: f32, colour: Color, centred: bool) -> impl Bundle {
    let style = SpriteTextStyle::role(font_role(f.theme, size)).wrap_to_parent();
    // The text bundle is not pickable already.
    sprite_text_styled(s, size, colour, if centred { style.centered() } else { style })
}

/// Draws the log; returns how far the current screen's list can scroll and how tall its window is.
pub(super) fn draw(commands: &mut Commands, report: &Report, dialog: &Dialog, classic: &Classic, f: &mut Frame) -> (i32, i32) {
    let mut range = (0, 0);
    let l = &*classic.layout;
    let metrics = Metrics::of(classic.profile);
    let fo = classic.profile.has_fo_hook();
    let screen = Tab::ALL.iter().position(|&t| t == dialog.tab).unwrap_or(0);
    let art = |f: &mut Frame, path: Option<&str>, mask_by: Option<[u8; 3]>| {
        path.and_then(|p| f.art.get(f.vfs, f.images.as_deref_mut(), p, fo, mask_by))
    };
    let background = art(f, Some(&l.background), None);
    let canvas = window_canvas(canvas(classic.profile), l, report.seats().count());
    let k = scale(f.avail, canvas);
    let frame = art(f, l.screen_backgrounds[screen].as_deref(), None);
    let tabs: Vec<_> = (0..Tab::ALL.len()).map(|i| {
        let path = if i == screen { &l.tab_art_current[i] } else { &l.tab_art[i] };
        art(f, path.as_deref(), None)
    }).collect();
    let buttons = [(l.save_rect, &l.save_art, &l.save_art_pressed, (SAVE_LABEL, "Save to text"), Action::Export),
        (l.done_rect, &l.done_art, &l.done_art_pressed, (DONE_LABEL, "Close log"), Action::Done)]
        .map(|(r, n, p, (key, own), action)| (r, art(f, n.as_deref(), None), art(f, p.as_deref(), None), f.game_text(key, own), action));
    let seats: Vec<_> = report.seats().enumerate().map(|(i, (id, name))| {
        let colour = srgb8(f.colours.owner_colour(id).unwrap_or(Color::WHITE));
        let selected = id == dialog.seat && highlights_player(dialog.tab);
        let button = art(f, if selected { &l.player_button_art_selected } else { &l.player_button_art }.as_deref(), None);
        let icon = art(f, report.race(id).and_then(|race| l.race_icon(race, selected)), Some(colour));
        let (key, own, number) = second_line_label(report.second_line(id));
        let team = format!("{}{}", f.game_text(key, own), number.map_or_else(String::new, |n| n.to_string()));
        let winner = report.is_winner(id).then(|| f.game_text(WINNER_LABEL, "Victor"));
        (i, id, button, icon, player_lines(name, team, winner))
    }).collect();
    let button_colour = rgb(l.button_text_colour);
    let font = metrics.font_height * k;
    let image = |handle: &Handle<Image>| ImageNode { image: handle.clone(), image_mode: bevy::ui::widget::NodeImageMode::Stretch, ..default() };

    commands.spawn((
        LogRoot, GlobalZIndex(LOG_Z), Pickable { should_block_lower: true, is_hoverable: false },
        Node { position_type: PositionType::Absolute, width: percent(100), height: percent(100),
            align_items: AlignItems::Center, justify_content: JustifyContent::Center, ..default() },
        BackgroundColor(Color::BLACK.with_alpha(0.75)),
    )).with_children(|root| {
        let mut window = root.spawn((Node { width: px(canvas.x * k), height: px(canvas.y * k), overflow: Overflow::clip(), ..default() },
            BackgroundColor(Color::BLACK)));
        if let Some((handle, size)) = &background {
            window.insert(children![(image(handle), Pickable::IGNORE, Node { position_type: PositionType::Absolute, width: px(size.x * k), height: px(size.y * k), ..default() })]);
        }
        window.with_children(|w| {
            // The current screen, at the dialog rectangle.
            w.spawn((at(l.dialog_rect, Vec2::ZERO, k), Pickable::IGNORE)).with_children(|s| {
                if let Some((handle, size)) = &frame {
                    s.spawn((image(handle), Pickable::IGNORE, Node { position_type: PositionType::Absolute, width: px(size.x * k), height: px(size.y * k), ..default() }));
                }
                range = screen_body(s, report, dialog, l, screen, k, f, fo);
            });
            for (i, tab) in Tab::ALL.into_iter().enumerate() {
                let r = l.tab(i);
                let mut node = w.spawn((at(r, Vec2::ZERO, k), UiButton, WidgetState::Normal, Action::Tab(tab)));
                if let Some((handle, _)) = &tabs[i] { node.insert(image(handle)); }
                node.with_children(|t| {
                    t.spawn((Node { position_type: PositionType::Absolute, top: px(metrics.tab_text_top * k), width: percent(100),
                        justify_content: JustifyContent::Center, ..default() }, Pickable::IGNORE))
                        .with_children(|t| { t.spawn(text(f, f.game_text(TAB_LABELS[i], tab.title()), font, button_colour, true)); });
                });
            }
            for (r, normal, pressed, label, action) in &buttons {
                let mut node = w.spawn((at(*r, Vec2::ZERO, k), UiButton, WidgetState::Normal, *action));
                if let Some((handle, _)) = normal {
                    node.insert(image(handle));
                    if let Some((down, _)) = pressed { node.insert(PressArt { normal: handle.clone(), over: None, pressed: down.clone() }); }
                }
                node.with_children(|b| {
                    b.spawn((Node { width: percent(100), height: percent(100), align_items: AlignItems::Center, justify_content: JustifyContent::Center, ..default() }, Pickable::IGNORE))
                        .with_children(|b| { b.spawn(text(f, label.clone(), font, button_colour, true)); });
                });
            }
            for (i, id, button, icon, lines) in &seats {
                let r = l.player_button(*i);
                let mut node = w.spawn((at(r, Vec2::ZERO, k), UiButton, WidgetState::Normal, Action::Seat(*id)));
                if let Some((handle, _)) = button { node.insert(image(handle)); }
                node.with_children(|b| {
                    let area = text_box(metrics, r, icon.is_some(), lines.len());
                    b.spawn((Node { flex_direction: FlexDirection::Column, ..at(area, Vec2::ZERO, k) }, Pickable::IGNORE)).with_children(|b| {
                        let style = SpriteTextStyle::role(font_role(f.theme, font));
                        if lines.len() > 2 {
                            // Closer together than the font sets them, so that the winner's line stays on the button.
                            let line = winner_line(metrics, area, lines.len()) * k;
                            for s in lines {
                                b.spawn((Node { height: px(line), flex_shrink: 0.0, align_items: AlignItems::FlexStart, ..default() }, Pickable::IGNORE)).with_children(|b| {
                                    b.spawn(sprite_text_styled(s.as_str(), font, button_colour, style.clone()));
                                });
                            }
                        } else {
                            for s in lines { b.spawn(sprite_text_styled(s.as_str(), font, button_colour, style.clone())); }
                        }
                    });
                    if let Some((handle, _)) = icon {
                        let [x, y, w, h] = metrics.icon;
                        b.spawn((image(handle), Pickable::IGNORE, Node { position_type: PositionType::Absolute, left: px(x * k), top: px(y * k), width: px(w * k), height: px(h * k), ..default() }));
                    }
                });
            }
            if let Some(status) = &dialog.status {
                let r = l.dialog_rect;
                w.spawn((Node { position_type: PositionType::Absolute, left: px(r.x as f32 * k), top: px(r.y.saturating_add(r.h) as f32 * k), width: px(r.w as f32 * k), ..default() }, Pickable::IGNORE))
                    .with_children(|s| { s.spawn(text(f, status.clone(), LINE * k, button_colour, false)); });
            }
        });
    });
    range
}

/// The screen's content inside its dialog rectangle; the scroll range of its list.
#[allow(clippy::too_many_arguments)]
fn screen_body(s: &mut ChildSpawnerCommands, report: &Report, dialog: &Dialog, l: &LogLayout, screen: usize, k: f32, f: &mut Frame, fo: bool) -> (i32, i32) {
    let size = LINE * k;
    if let Some(table) = l.tables.get(screen) {
        for (i, key) in TABLE_LABELS[screen].iter().enumerate() {
            s.spawn((centred(table.header(i), k), Pickable::IGNORE))
                .with_children(|h| { h.spawn(text(f, f.label(key), size, label_colour(l.general_text_colour), true)); });
        }
        let text_of = |key: &str, fallback: &str| f.game_text(key, fallback);
        for (row, (id, cells)) in report.table(dialog.tab, &text_of).into_iter().enumerate() {
            let colour = f.colours.owner_colour(id).unwrap_or(Color::WHITE);
            for (i, cell) in cells.into_iter().enumerate() {
                s.spawn((centred(table.cell(row, i, l.between_player_space), k), Pickable::IGNORE))
                    .with_children(|c| { c.spawn(text(f, cell, size, colour, true)); });
            }
        }
        return (0, 0);
    }
    if matches!(dialog.tab, Tab::Battles | Tab::Ships | Tab::Build | Tab::Tally) {
        return individual::draw(s, report, dialog, l, k, f, fo);
    }
    timeline::draw(s, report, l, k, f, fo);
    (0, 0)
}
