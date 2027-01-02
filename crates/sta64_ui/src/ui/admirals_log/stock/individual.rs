//! The four individual screens in the classic looks (LOG-B): Battles, Ships, Build and Tally, laid
//! out from the layout ODF's own keys (rules in `sta_content::admirals_log::individual`). Every
//! rectangle is relative to the screen's dialog rectangle. Records come from the client's own
//! report, as for the table screens.
//!
//! The overlay pictures are drawn last, over the lists: each at its rectangle's top-left corner at the
//! picture's own size, cut to the rectangle (never stretched); a rectangle with no size draws nothing
//! (read from the executable, static).
//!
//! Column headers come from the label file's log section, the Ships filter texts and the lines that end
//! a destroyed ship's entry from the string table, and the Build and Tally class names go through the
//! string table (read from the executable, static). STA64's own word stands where the install has no
//! such text, and for the first filter button.
//!
//! INTERIM, and not read from the original (N): the Battles cells' texts, the Tally effectiveness
//! formula and wording, what the Build date column shows, and the lines of a Ships entry for the
//! fleets it joined and the ships it defeated, which STA64 does not write.

use sta_content::admirals_log::individual::{
    self as rules, FILTER_BUTTONS, IndividualLayout, ScrollRects, SortKey, filter_button, filter_group, scroll_max, scroll_tab, ship_image_path,
};
use sta_content::admirals_log::{BATTLES_LABELS, BUILD_LABELS, TALLY_LABELS};

use super::*;
use crate::ui::admirals_log::report::{BattleRow, SALVAGED_LABEL, ShipEnd, ShipEntry, change_label, clock, taken_label};
use crate::ui::admirals_log::{ScrollTrack, Step};

/// The string-table keys of the Ships filter buttons after the first, in button order (lookup names; read from the
/// executable, static). The first button's text is STA64's own word.
const FILTER_LABELS: [&str; FILTER_BUTTONS - 1] =
    ["ADLOG_FILTER_ASSAULT", "ADLOG_FILTER_BATTLESHIP", "ADLOG_FILTER_DESTROYER", "ADLOG_FILTER_SCIENCE", "ADLOG_FILTER_OTHER"];
/// The string-table keys of the line that ends a destroyed ship's entry, and of what stands in it when no craft is
/// known to have done it (lookup names; read from the executable, static).
const DESTROYED_BY_LABEL: &str = "ADM_DESTROYED_BY";
const UNKNOWN_LABEL: &str = "ADM_UNKNOWN";
/// What the engine sets before the bracket with a killer's class and side, on a line of its own (read from the
/// executable, static).
const KILLER_INDENT: &str = "                 ";

/// What a screen reports back: the list's scroll range and its window height.
type Range = (i32, i32);

/// Draws the screen the dialog is on, inside its dialog node.
pub(super) fn draw(s: &mut ChildSpawnerCommands, report: &Report, dialog: &Dialog, l: &LogLayout, k: f32, f: &mut Frame, fo: bool) -> Range {
    let colour = f.colours.owner_colour(dialog.seat).unwrap_or(Color::WHITE);
    let range = match dialog.tab {
        Tab::Ships => ships(s, report, dialog, l, k, f, fo, colour),
        Tab::Battles => battles(s, report, dialog, l, k, f, fo, colour),
        Tab::Build => build(s, report, dialog, l, k, f, fo, colour),
        Tab::Tally => { tally(s, report, dialog, l, k, f, colour); (0, 0) }
        _ => (0, 0),
    };
    overlays(s, l, srgb8(colour), k, f, fo);
    range
}

/// The two overlay pictures of each direction at their `_0` and `_1` rectangles, tinted with the
/// selected player's colour like the race icon, drawn after everything else on the screen. Each
/// picture keeps its own size from the rectangle's top-left corner and is cut to the rectangle; a
/// rectangle with no width or height draws nothing (read from the executable, static).
fn overlays(s: &mut ChildSpawnerCommands, l: &LogLayout, colour: [u8; 3], k: f32, f: &mut Frame, fo: bool) {
    for (path, rects) in [(&l.vertical_overlay, &l.vertical_overlay_rects), (&l.horizontal_overlay, &l.horizontal_overlay_rects)] {
        let Some(art) = path.as_deref().and_then(|p| f.load(p, fo, Some(colour))) else { continue };
        for r in rects.iter().filter(|r| r.w > 0 && r.h > 0) {
            s.spawn((OverlayCut, Pickable::IGNORE, Node {
                position_type: PositionType::Absolute, left: px(r.x as f32 * k), top: px(r.y as f32 * k),
                width: px(r.w as f32 * k), height: px(r.h as f32 * k), overflow: Overflow::clip(), ..default()
            })).with_children(|cut| {
                cut.spawn((image_node(&art.0), Pickable::IGNORE, Node {
                    position_type: PositionType::Absolute, left: px(0.0), top: px(0.0),
                    width: px(art.1.x * k), height: px(art.1.y * k), ..default()
                }));
            });
        }
    }
}

/// The box of the Tally effectiveness text.
#[derive(Component)]
pub(in crate::ui::admirals_log) struct TallyEffectiveness;

/// The rectangle an overlay picture is cut to.
#[derive(Component)]
pub(in crate::ui::admirals_log) struct OverlayCut;

fn image_node(handle: &Handle<Image>) -> ImageNode {
    ImageNode { image: handle.clone(), image_mode: bevy::ui::widget::NodeImageMode::Stretch, ..default() }
}

/// A button of the layout: its art (pressed art optional), its text centred, its action.
fn button(s: &mut ChildSpawnerCommands, r: Rect, art: &[Option<Art>], label: Option<(String, Color)>, action: Action, k: f32, f: &Frame) {
    if r.w <= 0 || r.h <= 0 { return; }
    let mut node = s.spawn((at(r, Vec2::ZERO, k), UiButton, crate::shared::widgets::WidgetState::Normal, action));
    if let Some((normal, _)) = art.first().and_then(Option::as_ref) {
        node.insert(image_node(normal));
        let handle = |i: usize| art.get(i).and_then(Option::as_ref).map(|a| a.0.clone());
        node.insert(PressArt { normal: normal.clone(), over: handle(1), pressed: handle(2).unwrap_or_else(|| normal.clone()) });
    }
    if let Some((label, colour)) = label {
        node.with_children(|b| {
            b.spawn((Node { width: percent(100), height: percent(100), align_items: AlignItems::Center, justify_content: JustifyContent::Center, ..default() }, Pickable::IGNORE))
                .with_children(|b| { b.spawn(text(f, label, LINE * k, colour, true)); });
        });
    }
}

/// The scroll bar of a screen: both arrows with their three arts, the slider, and the area either
/// side of the slider as page buttons.
#[allow(clippy::too_many_arguments)]
fn scrollbar(s: &mut ChildSpawnerCommands, rects: &ScrollRects, il: &IndividualLayout, offset: i32, max: i32, k: f32, f: &mut Frame, fo: bool) {
    let mut load = |paths: &[Option<String>; 3]| paths.each_ref().map(|p| p.as_deref().and_then(|p| f.load(p, fo, None)));
    let (up, down) = (load(&il.scroll_art.up), load(&il.scroll_art.down));
    button(s, rects.up, &up, None, Action::Scroll(Step::Line(-1)), k, f);
    button(s, rects.down, &down, None, Action::Scroll(Step::Line(1)), k, f);
    let tab = scroll_tab(rects.area, il.scroll_art.tab_w, il.scroll_art.tab_h, offset, max);
    let area = rects.area;
    if area.w > 0 && area.h > 0 {
        // Where the pointer is on the bar, for dragging the slider; the page buttons below take the presses.
        s.spawn((ScrollTrack { height: area.h, tab_top: tab.y - area.y, tab_height: tab.h, max }, bevy::ui::RelativeCursorPosition::default(),
            Pickable::IGNORE, at(area, Vec2::ZERO, k)));
    }
    button(s, Rect { h: tab.y - area.y, ..area }, &[], None, Action::Scroll(Step::Page(-1)), k, f);
    let below = tab.y + tab.h;
    button(s, Rect { y: below, h: area.y + area.h - below, ..area }, &[], None, Action::Scroll(Step::Page(1)), k, f);
    if let Some((handle, _)) = il.scroll_art.tab.as_deref().and_then(|p| f.load(p, fo, None)) {
        s.spawn((image_node(&handle), Pickable::IGNORE, at(tab, Vec2::ZERO, k)));
    }
}

/// A clipped list between two screen rows, over the whole screen width; items are placed with their
/// own screen-relative y and shifted up by the scroll offset.
struct Window { top: i32, bottom: i32, offset: i32, width: i32 }

impl Window {
    fn node(&self, k: f32) -> Node {
        Node { overflow: Overflow::clip(), ..at(Rect { x: 0, y: self.top, w: self.width, h: (self.bottom - self.top).max(0) }, Vec2::ZERO, k) }
    }

    /// An item's box inside the window.
    fn item(&self, r: Rect, k: f32) -> Node {
        at(Rect { y: r.y - self.top - self.offset, ..r }, Vec2::ZERO, k)
    }
}

fn header(s: &mut ChildSpawnerCommands, r: Rect, label: String, l: &LogLayout, k: f32, f: &Frame) {
    s.spawn((at(r, Vec2::ZERO, k), Pickable::IGNORE)).with_children(|h| { h.spawn(text(f, label, LINE * k, label_colour(l.general_text_colour), true)); });
}

#[allow(clippy::too_many_arguments)]
fn cell(list: &mut ChildSpawnerCommands, win: &Window, x: i32, w: i32, y: i32, label: String, k: f32, f: &Frame, colour: Color) {
    let lines = label.lines().count().max(1) as i32;
    list.spawn((win.item(Rect { x, y, w, h: lines * rules::LINE_HEIGHT }, k), Pickable::IGNORE))
        .with_children(|c| { c.spawn(text(f, label, LINE * k, colour, false)); });
}

#[allow(clippy::too_many_arguments)]
fn ships(s: &mut ChildSpawnerCommands, report: &Report, dialog: &Dialog, l: &LogLayout, k: f32, f: &mut Frame, fo: bool, colour: Color) -> Range {
    let il = &l.individual;
    let sh = &il.ships;
    let button_colour = rgb(l.button_text_colour);
    let filter_art = [sh.filter_art.as_deref(), sh.filter_art_selected.as_deref()].map(|p| p.and_then(|p| f.load(p, fo, None)));
    for i in 0..FILTER_BUTTONS {
        let art = if i == dialog.filter { [filter_art[1].clone()] } else { [filter_art[0].clone()] };
        let own = match (i, filter_group(i).first()) {
            (0, _) => "All".to_owned(),
            (_, Some(class)) => format!("{class:?}"),
            _ => "Other".to_owned(),
        };
        let label = match i.checked_sub(1).and_then(|n| FILTER_LABELS.get(n)) {
            Some(key) => f.game_text(key, &own),
            None => tr(&own),
        };
        button(s, filter_button(sh.filter_first, sh.filter_space, i), &art, Some((label, button_colour)), Action::Filter(i), k, f);
    }
    let entries = report.ships(dialog.seat, dialog.filter);
    let pictures: Vec<Option<Art>> = entries.iter().map(|e| f.load(&ship_image_path(&e.base), fo, None)).collect();
    let divider = il.divider.as_deref().and_then(|p| f.load(p, fo, None));
    let divider_h = divider.as_ref().map_or(0, |d| d.1.y as i32);
    let sizes: Vec<_> = entries.iter().zip(&pictures).map(|(e, p)| (e.line_count(), p.as_ref().map_or(0, |p| p.1.y as i32))).collect();
    let (placed, end) = rules::stack(sh.first_y, &sizes, divider_h, il.bar_height);
    let (top, bottom) = (il.ships_top(), il.bottom_y);
    let max = scroll_max(end, top, bottom);
    let win = Window { top, bottom, offset: dialog.scroll.clamp(0, max), width: l.dialog_rect.w };
    s.spawn((win.node(k), Pickable::IGNORE)).with_children(|list| {
        for ((entry, picture), at_y) in entries.iter().zip(&pictures).zip(&placed) {
            cell(list, &win, sh.text_x, sh.text_w, at_y.y, ship_text(entry, f), k, f, colour);
            if let Some((handle, size)) = picture {
                list.spawn((image_node(handle), Pickable::IGNORE,
                    win.item(Rect { x: sh.image_x, y: at_y.y, w: sh.image_w, h: size.y as i32 }, k)));
            }
            if let Some((handle, size)) = &divider {
                list.spawn((image_node(handle), Pickable::IGNORE,
                    win.item(Rect { x: rules::DIVIDER_X, y: at_y.divider_y, w: size.x as i32, h: size.y as i32 }, k)));
            }
        }
    });
    scrollbar(s, &sh.scroll, il, win.offset, max, k, f, fo);
    (max, bottom - top)
}

/// A Ships entry's first line: the ship's own name, then its class in brackets. The engine writes the brackets after an
/// empty name too (read from the executable, static).
pub(in crate::ui::admirals_log) fn heading(name: &str, class: &str) -> String {
    format!("{name} ({class})")
}

/// The two lines that end the entry of a ship a known craft destroyed: the label, the killer by its own name (by its
/// class when it has none) and the time; then, set in, its class and its side in brackets (read from the executable,
/// static; the engine writes the date first, as on every line: STA64's lines end with their time).
pub(in crate::ui::admirals_log) fn killer_lines(label: &str, name: &str, class: &str, side: &str, when: &str) -> [String; 2] {
    let who = if name.is_empty() { class } else { name };
    [format!("{} {who} {when}", label.trim_end()), format!("{KILLER_INDENT}({class}, {side})")]
}

/// A Ships entry's lines: which ship it is, how it came, how it ended.
fn ship_text(e: &ShipEntry, f: &Frame) -> String {
    let mut lines = vec![heading(&e.name, &f.class_text(&e.class))];
    if e.says_origin() {
        let came = match change_label(e.origin) {
            Some((key, fallback)) => f.game_text(key, fallback),
            None if e.built => f.game_text(&e.creation_key, "Commissioned"),
            None => tr("Entered fleet"),
        };
        lines.push(format!("{} {}", came.trim_end(), clock(e.born)));
    }
    match &e.end {
        Some((tick, ShipEnd::Destroyed(Some(by)))) => {
            lines.extend(killer_lines(&f.game_text(DESTROYED_BY_LABEL, "Destroyed by"), &by.name, &f.class_text(&by.class), &by.side, &clock(*tick)));
        }
        Some((tick, ShipEnd::Destroyed(None))) => {
            lines.push(format!("{} {} {}", f.game_text(DESTROYED_BY_LABEL, "Destroyed by").trim_end(), f.game_text(UNKNOWN_LABEL, "an unknown cause").trim_end(), clock(*tick)));
        }
        Some((tick, ShipEnd::Recycled)) => lines.push(format!("{} {}", f.game_text(&e.recycled_key, "Recycled").trim_end(), clock(*tick))),
        Some((tick, ShipEnd::Became(how))) => if let Some((key, fallback)) = change_label(*how) {
            lines.push(format!("{} {}", f.game_text(key, fallback).trim_end(), clock(*tick)));
        },
        Some((tick, ShipEnd::Taken(by, how))) => {
            let (key, fallback) = taken_label(*how);
            lines.push(format!("{} {by} {}", f.game_text(key, fallback).trim_end(), clock(*tick)));
        }
        Some((tick, ShipEnd::Salvaged)) => {
            let (key, fallback) = SALVAGED_LABEL;
            lines.push(format!("{} {}", f.game_text(key, fallback).trim_end(), clock(*tick)));
        }
        Some((_, ShipEnd::Gone)) | None => {}
    }
    lines.join("\n")
}

#[allow(clippy::too_many_arguments)]
fn battles(s: &mut ChildSpawnerCommands, report: &Report, dialog: &Dialog, l: &LogLayout, k: f32, f: &mut Frame, fo: bool, colour: Color) -> Range {
    let il = &l.individual;
    let b = &il.battles;
    for ((r, key), own) in b.columns.iter().zip(BATTLES_LABELS).zip(["Battle", "Own fleet", "Allied", "Enemy"]) {
        header(s, *r, f.label_or(key, own), l, k, f);
    }
    let rows = report.battle_rows(dialog.seat);
    let divider = il.divider.as_deref().and_then(|p| f.load(p, fo, None));
    let divider_h = divider.as_ref().map_or(0, |d| d.1.y as i32);
    let (placed, end) = rules::stack(b.first_y, &vec![(2, 0); rows.len()], divider_h, il.bar_height);
    let (top, bottom) = (b.top_y, il.bottom_y);
    let max = scroll_max(end, top, bottom);
    let win = Window { top, bottom, offset: dialog.scroll.clamp(0, max), width: l.dialog_rect.w };
    s.spawn((win.node(k), Pickable::IGNORE)).with_children(|list| {
        for (row, at_y) in rows.iter().zip(&placed) {
            let BattleRow { number, start, own, allied, enemy } = row;
            let ships = |n: &u32| format!("{n} {}", tr("lost"));
            let texts = [format!("{} {number}\n{}", tr("Battle"), clock(*start)), ships(own), ships(allied), ships(enemy)];
            for (r, t) in b.columns.iter().zip(texts) { cell(list, &win, r.x, r.w, at_y.y, t, k, f, colour); }
            if let Some((handle, size)) = &divider {
                list.spawn((image_node(handle), Pickable::IGNORE,
                    win.item(Rect { x: rules::DIVIDER_X, y: at_y.divider_y, w: size.x as i32, h: size.y as i32 }, k)));
            }
        }
    });
    scrollbar(s, &b.scroll, il, win.offset, max, k, f, fo);
    (max, bottom - top)
}

#[allow(clippy::too_many_arguments)]
fn build(s: &mut ChildSpawnerCommands, report: &Report, dialog: &Dialog, l: &LogLayout, k: f32, f: &mut Frame, fo: bool, colour: Color) -> Range {
    let il = &l.individual;
    let b = &il.build;
    let button_colour = rgb(l.button_text_colour);
    let sort_art = [b.sort_art.as_deref(), b.sort_art_selected.as_deref()].map(|p| p.and_then(|p| f.load(p, fo, None)));
    // A sort button's text is its column's header.
    for (i, ((key, label), own)) in SortKey::ALL.into_iter().zip(BUILD_LABELS).zip(["Class", "Stardate", "Built", "Lost"]).enumerate() {
        let art = if key == dialog.sort.key { [sort_art[1].clone()] } else { [sort_art[0].clone()] };
        button(s, il.sort_button(i), &art, Some((f.label_or(label, own), button_colour)), Action::Sort(key), k, f);
    }
    let rows = report.build_rows(dialog.seat, dialog.sort);
    let end = b.first_y + rows.len() as i32 * b.row_height;
    let (top, bottom) = (b.top_y, il.bottom_y);
    let max = scroll_max(end, top, bottom);
    let win = Window { top, bottom, offset: dialog.scroll.clamp(0, max), width: l.dialog_rect.w };
    s.spawn((win.node(k), Pickable::IGNORE)).with_children(|list| {
        for (i, row) in rows.iter().enumerate() {
            let y = b.first_y + i as i32 * b.row_height;
            let stardate = if row.stardate == u64::MAX { "-".to_owned() } else { clock(row.stardate) };
            let texts = [f.class_text(&row.class), stardate, row.built.to_string(), row.lost.to_string()];
            for (r, t) in b.columns.iter().zip(texts) { cell(list, &win, r.x, r.w, y, t, k, f, colour); }
        }
    });
    scrollbar(s, &b.scroll, il, win.offset, max, k, f, fo);
    (max, bottom - top)
}

fn tally(s: &mut ChildSpawnerCommands, report: &Report, dialog: &Dialog, l: &LogLayout, k: f32, f: &Frame, colour: Color) {
    let il = &l.individual;
    let t = &il.tally;
    for ((r, key), own) in t.columns.iter().zip(TALLY_LABELS).zip(["Class", "Built", "Lost", "Kills", "Destroyed"]) {
        header(s, *r, f.label_or(key, own), l, k, f);
    }
    // No scroll bar and no `bottomY`: every row is laid out, and the screen's rectangle cuts what runs past it (read
    // from the executable, static). The rows stand by their class names as shown (which compare the engine uses is
    // not read, I).
    let mut rows: Vec<_> = report.tally_rows(dialog.seat).into_iter().map(|row| (f.class_text(&row.class), row)).collect();
    rows.sort_by(|a, b| a.0.cmp(&b.0));
    for (i, (class, row)) in rows.iter().enumerate() {
        let y = t.first_y + i as i32 * t.row_height;
        let texts = [class.clone(), row.built.to_string(), row.lost.to_string(), row.kills.to_string(), row.destroyed.to_string()];
        for (r, text_) in t.columns.iter().zip(texts) {
            s.spawn((at(Rect { x: r.x, y, w: r.w, h: t.row_height }, Vec2::ZERO, k), Pickable::IGNORE))
                .with_children(|c| { c.spawn(text(f, text_, LINE * k, colour, false)); });
        }
    }
    let e = report.effectiveness(dialog.seat);
    let mut lines = vec![match e.rating {
        Some(rating) => format!("{} {rating}%", tr("Effectiveness")),
        None => format!("{} -", tr("Effectiveness")),
    }];
    lines.extend(e.most.map(|c| format!("{} {}", tr("Most effective:"), f.class_text(&c))));
    lines.extend(e.least.map(|c| format!("{} {}", tr("Least effective:"), f.class_text(&c))));
    lines.extend(e.versus.iter().map(|(name, kills, lost)| format!("{} {name}: {kills} / {lost}", tr("Against"))));
    // The effectiveness text takes the general text colour, not the player's (read from the executable, static).
    s.spawn((TallyEffectiveness, at(t.effectiveness, Vec2::ZERO, k), Pickable::IGNORE))
        .with_children(|c| { c.spawn(text(f, lines.join("\n"), LINE * k, label_colour(l.general_text_colour), false)); });
}
