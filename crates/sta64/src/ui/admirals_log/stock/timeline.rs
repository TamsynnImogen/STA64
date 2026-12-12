//! The Timeline screen in the classic looks (LOG-C): the stacked strength graph in `timeLineArea`,
//! the colonisation and battle icons on it, and the legend. The rules are in
//! `sta_content::admirals_log::timeline`; this file draws them. Records come from the client's own
//! report (`Report::timeline`).
//!
//! INTERIM (N): the strength is STA64's live ship and station count per seat, the snapshots come
//! every `cfgTIMELINE_FREQ` per game minute (unit not measured), the first seat is stacked at the top,
//! and the legend text colour is the general text colour.

use sta_content::admirals_log::timeline::{self as rules, TimelineLayout};

use super::*;
use crate::ui::admirals_log::report::Timeline;

/// The graph as RGBA pixels, row-major, `width` by `height`: every column stacks the seats' shares
/// of its snapshot (the first seat on top), each in its colour, so a column with any strength is
/// opaque from top to bottom; a column without any is transparent.
pub(in crate::ui::admirals_log) fn graph_pixels(width: i32, height: i32, snapshots: &[Vec<u32>], colours: &[[u8; 3]]) -> Vec<u8> {
    let (w, h) = (width.max(0) as usize, height.max(0) as usize);
    let mut pixels = vec![0u8; w * h * 4];
    if snapshots.is_empty() { return pixels; }
    for x in 0..w {
        let snapshot = &snapshots[rules::snapshot_of(x as i32, width, snapshots.len())];
        let mut y = 0usize;
        for (seat, rows) in rules::stack_column(height, snapshot).into_iter().enumerate() {
            let colour = colours.get(seat).copied().unwrap_or([255; 3]);
            for row in y..(y + rows.max(0) as usize).min(h) {
                let at = (row * w + x) * 4;
                pixels[at..at + 4].copy_from_slice(&[colour[0], colour[1], colour[2], 255]);
            }
            y += rows.max(0) as usize;
        }
    }
    pixels
}

/// The icons drawn on the graph, as `(centre x, battle)`: colonisation points first, then the spaced
/// battle points; no planet points without the planet icon key.
pub(in crate::ui::admirals_log) fn icon_points(t: &Timeline, layout: &TimelineLayout) -> Vec<(i32, bool)> {
    let width = layout.area.w;
    let x = |tick: u64| rules::icon_x(tick, t.from, t.to, width);
    let planets = layout.has_planets().then(|| t.colonies.iter().map(|&tick| (x(tick), false))).into_iter().flatten();
    let mut battles: Vec<i32> = t.battles.iter().map(|&tick| x(tick)).collect();
    battles.sort_unstable();
    planets.chain(rules::spaced_battles(&battles).into_iter().map(|x| (x, true))).collect()
}

pub(super) fn draw(s: &mut ChildSpawnerCommands, report: &Report, l: &LogLayout, k: f32, f: &mut Frame, fo: bool) {
    let tl = &l.timeline;
    let data = report.timeline();
    let colours: Vec<[u8; 3]> = data.seats.iter().map(|&id| srgb8(f.colours.owner_colour(id).unwrap_or(Color::WHITE))).collect();
    let area = tl.area;
    let image = |handle: &Handle<Image>| ImageNode { image: handle.clone(), image_mode: bevy::ui::widget::NodeImageMode::Stretch, ..default() };
    if area.w > 0 && area.h > 0 && let Some(images) = f.images.as_deref_mut() {
        let pixels = graph_pixels(area.w, area.h, &data.snapshots, &colours);
        let mut graph = Image::new(
            Extent3d { width: area.w as u32, height: area.h as u32, depth_or_array_layers: 1 },
            TextureDimension::D2, pixels, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::default(),
        );
        graph.sampler = ImageSampler::nearest();
        let handle = images.add(graph);
        s.spawn((image(&handle), Pickable::IGNORE, at(area, Vec2::ZERO, k)));
    }
    let battle_art = tl.battles_icon.as_deref().and_then(|p| f.load(p, fo, None));
    let planet_art = tl.planet_icon.as_deref().filter(|_| tl.has_planets()).and_then(|p| f.load(p, fo, None));
    // Icons overflow the graph's box, so they are children of an unclipped node at its corner.
    s.spawn((Node { overflow: Overflow::visible(), ..at(area, Vec2::ZERO, k) }, Pickable::IGNORE)).with_children(|g| {
        for (x, battle) in icon_points(&data, tl) {
            let art = if battle { &battle_art } else { &planet_art };
            let Some((handle, _)) = art else { continue };
            g.spawn((image(handle), Pickable::IGNORE, Node { overflow: Overflow::visible(), ..at(rules::icon_rect(x, battle, area), Vec2::ZERO, k) }));
        }
    });
    let colour = rgb(l.general_text_colour);
    let size = LINE * k;
    let label = |s: &mut ChildSpawnerCommands, r: Rect, key: &str| {
        s.spawn((at(r, Vec2::ZERO, k), Pickable::IGNORE)).with_children(|h| { h.spawn(text(f, f.label(key), size, colour, false)); });
    };
    label(s, tl.text_area, rules::TITLE_LABEL);
    label(s, tl.battles_area, rules::BATTLE_LABEL);
    if tl.has_planets() { label(s, tl.planet_area, rules::PLANET_LABEL); }
    for (r, art) in [(tl.battles_icon_area, &battle_art), (tl.planet_icon_area, &planet_art)] {
        let Some((handle, _)) = art else { continue };
        if r == Rect::default() { continue; }
        let size = if r.w > 0 && r.h > 0 { Vec2::new(r.w as f32, r.h as f32) } else { Vec2::splat(rules::ICON_SIZE as f32) };
        s.spawn((image(handle), Pickable::IGNORE, at(Rect { w: size.x as i32, h: size.y as i32, ..r }, Vec2::ZERO, k)));
    }
}
