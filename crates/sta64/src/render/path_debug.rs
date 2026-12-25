//! The path debug overlay of the F11 debug mode: how the planner, steering, the moving-field judge
//! and the stuck-order watch see the selected craft, and (as a separate layer) what the planner
//! plans round.
//!
//! - **Keys.** F11 shows the debug mode, with the craft layer on. Shift+F11 shows or hides the
//!   craft layer, Ctrl+F11 the map layer (off at first). Both only while the debug mode shows.
//! - **Craft layer**, for the selected craft (nothing selected: nothing drawn, which keeps a busy
//!   map readable): the order's target (white cross) and queued legs (grey), the planned route
//!   (cyan, a tick at each turn point), the planner's aim (magenta) and steering's aim (yellow,
//!   with the line the craft steers along), a ring round the craft in the moving-field judge's
//!   colour (green clear, yellow pass, red wait) with an arc arrow for the side it goes round,
//!   each field the judge weighs (orange, red where the straight course meets it) with its ghost
//!   where it will be when the craft gets there and the ring's tangent points, the stuck-order
//!   watch's keep-out disc (red), and a line to a follower's formation leader (blue). A text panel
//!   on the right lists each craft's decision, side, fields, and the watch's time without
//!   progress.
//! - **Map layer:** station outlines, footprint boxes and static solids (white), costed hazards
//!   (orange, brighter for dearer, red where impassable, costs in the panel), and the moving
//!   fields with a velocity arrow (five seconds of motion).
//!
//! The picture comes from [`sta_sim::path_debug`], worked out on a scratch copy of the sim
//! whenever the tick or the selection changes: the overlay never changes the game. With the debug
//! mode off, none of this runs.

use bevy::prelude::*;
use sta_sim::path_debug::{MovingDecision, PathDebug, PlannerHazard};
use sta_sim::spatial::{Ellipse, Shape, Solid};
use sta_sim::{EntityId, Vec3 as SimVec3};

use crate::shared::run::DebugOverlay;
use crate::sim_link::{Selection, SimLink};

/// The most selected craft worked out at once.
const MOST: usize = 24;
/// Segments of a full circle.
const ROUND: usize = 32;
/// Seconds of motion a moving field's velocity arrow shows.
const ARROW_SECONDS: f32 = 5.0;

/// Which layers of the path debug overlay show while the F11 debug mode does.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq)]
pub struct PathDebugLayers {
    pub craft: bool,
    pub map: bool,
}

impl Default for PathDebugLayers {
    fn default() -> Self {
        PathDebugLayers { craft: true, map: false }
    }
}

/// The last picture, and what it was asked for.
#[derive(Resource, Default)]
pub struct PathDebugPicture {
    pub picture: Option<PathDebug>,
    asked: Option<(u64, Vec<EntityId>, bool)>,
}

#[derive(Component)]
struct PathDebugPanel;

pub struct PathDebugPlugin;

impl Plugin for PathDebugPlugin {
    fn build(&self, app: &mut App) {
        let on = |debug: Option<Res<DebugOverlay>>| debug.is_some_and(|d| d.0);
        app.init_resource::<PathDebugLayers>()
            .init_resource::<PathDebugPicture>()
            .add_systems(Update, (toggle_layers, refresh.run_if(resource_exists::<SimLink>), panel).chain().run_if(on))
            .add_systems(Update, hide_panel.run_if(not(on)))
            .add_systems(PostUpdate, draw.run_if(on).run_if(resource_exists::<bevy::gizmos::config::GizmoConfigStore>));
    }
}

fn shift_or_ctrl(keys: &ButtonInput<KeyCode>) -> (bool, bool) {
    (keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]), keys.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight]))
}

/// Whether F11 was pressed as the debug mode's own key (no Shift or Ctrl, which pick a layer).
pub(crate) fn plain_f11(keys: &ButtonInput<KeyCode>) -> bool {
    keys.just_pressed(KeyCode::F11) && shift_or_ctrl(keys) == (false, false)
}

fn toggle_layers(keys: Option<Res<ButtonInput<KeyCode>>>, mut layers: ResMut<PathDebugLayers>) {
    let Some(keys) = keys else { return };
    if !keys.just_pressed(KeyCode::F11) {
        return;
    }
    match shift_or_ctrl(&keys) {
        (true, false) => layers.craft = !layers.craft,
        (false, true) => layers.map = !layers.map,
        _ => {}
    }
}

/// Ask the sim for a new picture when the tick, the selection or the layers changed.
fn refresh(mut link: ResMut<SimLink>, selection: Option<Res<Selection>>, layers: Res<PathDebugLayers>, mut picture: ResMut<PathDebugPicture>) {
    let ids: Vec<EntityId> = if layers.craft { selection.map(|s| s.0.iter().copied().take(MOST).collect()).unwrap_or_default() } else { Vec::new() };
    let asked = (link.curr().tick, ids, layers.map);
    if picture.asked.as_ref() == Some(&asked) {
        return;
    }
    picture.picture = if asked.1.is_empty() && !asked.2 { None } else { link.path_debug(&asked.1, asked.2) };
    picture.asked = Some(asked);
}

fn hide_panel(mut panels: Query<&mut Visibility, With<PathDebugPanel>>, mut picture: ResMut<PathDebugPicture>) {
    for mut v in &mut panels {
        if *v != Visibility::Hidden {
            *v = Visibility::Hidden;
        }
    }
    // A stale picture is never drawn when the debug mode comes back.
    if picture.asked.is_some() {
        *picture = PathDebugPicture::default();
    }
}

fn panel(mut commands: Commands, picture: Res<PathDebugPicture>, mut panels: Query<(&mut Text, &mut Visibility), With<PathDebugPanel>>) {
    let text = picture.picture.as_ref().map(panel_text).unwrap_or_default();
    let want = if text.is_empty() { Visibility::Hidden } else { Visibility::Inherited };
    if let Some((mut t, mut v)) = panels.iter_mut().next() {
        if t.0 != text {
            t.0 = text;
        }
        if *v != want {
            *v = want;
        }
        return;
    }
    if text.is_empty() {
        return;
    }
    commands.spawn((
        crate::shared::match_markers::MatchEntity,
        PathDebugPanel,
        Text::new(text),
        TextFont { font_size: bevy::text::FontSize::Px(13.0), ..default() },
        Node { position_type: PositionType::Absolute, top: Val::Px(40.0), right: Val::Px(12.0), max_width: Val::Px(460.0), ..default() },
    ));
}

/// The panel's lines: one per craft, then the map layer's hazards by cost.
pub fn panel_text(p: &PathDebug) -> String {
    let mut lines = Vec::new();
    for u in &p.units {
        let mut line = format!("#{}", u.id.0);
        if u.order.is_none() {
            line.push_str(" no move order");
        } else if !u.route.is_empty() {
            line.push_str(&format!(" route {} pts", u.route.len()));
        } else {
            line.push_str(" straight");
        }
        if let Some(m) = &u.moving {
            let decision = match m.decision {
                MovingDecision::Clear => "clear",
                MovingDecision::Pass => "PASS",
                MovingDecision::Wait => "WAIT",
            };
            let side = if m.side > 0 { "ccw" } else { "cw" };
            let met = m.fields.iter().filter(|f| f.met.is_some()).count();
            line.push_str(&format!(" | fields {decision} {side} {} weighed {met} met{}", m.fields.len(), if m.may_wait { " may-wait" } else { "" }));
        }
        if let Some(w) = u.watch {
            line.push_str(&format!(" | watch {:.1}/{:.0}s{}", w.stalled.to_f32(), if w.replanned { w.give_up_after.to_f32() } else { w.replan_after.to_f32() }, if w.replanned { " replanned" } else { "" }));
            if w.keep_out.is_some() {
                line.push_str(" keep-out");
            }
        }
        if let Some(l) = u.leader {
            line.push_str(&format!(" | follows #{}", l.0));
        }
        lines.push(line);
    }
    if let Some(map) = &p.map {
        let mut costs: Vec<(u32, bool, usize)> = Vec::new();
        for h in &map.hazards {
            match costs.iter_mut().find(|c| c.0 == h.cost && c.1 == h.blocked) {
                Some(c) => c.2 += 1,
                None => costs.push((h.cost, h.blocked, 1)),
            }
        }
        costs.sort_unstable();
        let costs: Vec<String> = costs.iter().map(|&(cost, blocked, n)| if blocked { format!("{n} blocked") } else { format!("{n} x{:.1}", cost as f32 / map.default_cost.max(1) as f32) }).collect();
        lines.push(format!("map: {} solids, {} moving fields, hazards {}", map.solids.len(), map.moving.len(), if costs.is_empty() { "none".to_string() } else { costs.join(", ") }));
    }
    lines.join("\n")
}

/// A line to draw, in render space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Segment {
    pub a: Vec3,
    pub b: Vec3,
    pub colour: Color,
}

/// Sim map space to render space (the renderer mirrors Z).
fn render(p: SimVec3) -> Vec3 {
    let [x, y, z] = p.to_f32();
    Vec3::new(x, y, -z)
}

/// The closed outline through `points` (map space, f32), as segments.
fn closed(out: &mut Vec<Segment>, points: &[[f32; 3]], colour: Color) {
    for i in 0..points.len() {
        let (a, b) = (points[i], points[(i + 1) % points.len()]);
        out.push(Segment { a: Vec3::new(a[0], a[1], -a[2]), b: Vec3::new(b[0], b[1], -b[2]), colour });
    }
}

/// `n` points on the flat circle round `centre` (map space).
pub fn circle_points(centre: [f32; 3], radius: f32, n: usize) -> Vec<[f32; 3]> {
    (0..n).map(|i| {
        let a = i as f32 / n as f32 * std::f32::consts::TAU;
        [centre[0] + radius * a.cos(), centre[1], centre[2] + radius * a.sin()]
    }).collect()
}

/// `n` points on a station's flat shield outline (map space): its own x and z semi-axes turned to
/// its heading, as [`Ellipse::world`] turns them.
pub fn ellipse_points(e: &Ellipse, n: usize) -> Vec<[f32; 3]> {
    let [cx, cy, cz] = e.centre.to_f32();
    let (rx, rz) = (e.radii.0.to_f32(), e.radii.1.to_f32());
    let (hx, hz) = (e.heading.0.to_f32(), e.heading.1.to_f32());
    (0..n).map(|i| {
        let a = i as f32 / n as f32 * std::f32::consts::TAU;
        let (lx, lz) = (rx * a.cos(), rz * a.sin());
        [cx + lx * hz + lz * hx, cy, cz - lx * hx + lz * hz]
    }).collect()
}

fn circle(out: &mut Vec<Segment>, centre: SimVec3, radius: f32, colour: Color) {
    closed(out, &circle_points(centre.to_f32(), radius, ROUND), colour);
}

fn cross(out: &mut Vec<Segment>, at: SimVec3, size: f32, colour: Color) {
    let c = render(at);
    out.push(Segment { a: c - Vec3::new(size, 0.0, size), b: c + Vec3::new(size, 0.0, size), colour });
    out.push(Segment { a: c - Vec3::new(size, 0.0, -size), b: c + Vec3::new(size, 0.0, -size), colour });
}

fn diamond(out: &mut Vec<Segment>, at: SimVec3, size: f32, colour: Color) {
    let [x, y, z] = at.to_f32();
    closed(out, &[[x + size, y, z], [x, y, z + size], [x - size, y, z], [x, y, z - size]], colour);
}

fn line(out: &mut Vec<Segment>, a: SimVec3, b: SimVec3, colour: Color) {
    out.push(Segment { a: render(a), b: render(b), colour });
}

/// An arrow from `from` (map space) along `by` (map space), with a head.
pub fn arrow(from: [f32; 3], by: [f32; 2], colour: Color) -> Vec<Segment> {
    let to = [from[0] + by[0], from[1], from[2] + by[1]];
    let len = (by[0] * by[0] + by[1] * by[1]).sqrt();
    let flip = |p: [f32; 3]| Vec3::new(p[0], p[1], -p[2]);
    let mut out = vec![Segment { a: flip(from), b: flip(to), colour }];
    if len > f32::EPSILON {
        let (ux, uz) = (by[0] / len, by[1] / len);
        let head = (len * 0.25).min(40.0);
        for s in [1.0f32, -1.0] {
            let back = [to[0] - ux * head + s * -uz * head * 0.5, to[1], to[2] - uz * head + s * ux * head * 0.5];
            out.push(Segment { a: flip(to), b: flip(back), colour });
        }
    }
    out
}

/// An arc of a third of a turn round `centre` (map space), with a head at the end it turns to:
/// anticlockwise in map space for `side` +1.
pub fn side_arc(centre: [f32; 3], radius: f32, side: i8, colour: Color) -> Vec<Segment> {
    let sign = if side > 0 { 1.0 } else { -1.0 };
    let steps = 8;
    let point = |i: usize| {
        let a = sign * (i as f32 / steps as f32) * std::f32::consts::TAU / 3.0;
        [centre[0] + radius * a.cos(), centre[1], centre[2] + radius * a.sin()]
    };
    let flip = |p: [f32; 3]| Vec3::new(p[0], p[1], -p[2]);
    let mut out: Vec<Segment> = (0..steps).map(|i| Segment { a: flip(point(i)), b: flip(point(i + 1)), colour }).collect();
    let end = std::f32::consts::TAU / 3.0 * sign;
    // The arc's direction at its end, then the head's two barbs.
    let (tx, tz) = (-end.sin() * sign, end.cos() * sign);
    let tip = point(steps);
    let head = radius * 0.4;
    for s in [1.0f32, -1.0] {
        let back = [tip[0] - tx * head + s * -tz * head * 0.5, tip[1], tip[2] - tz * head + s * tx * head * 0.5];
        out.push(Segment { a: flip(tip), b: flip(back), colour });
    }
    out
}

fn decision_colour(d: MovingDecision) -> Color {
    match d {
        MovingDecision::Clear => Color::srgb(0.2, 0.9, 0.3),
        MovingDecision::Pass => Color::srgb(1.0, 0.85, 0.1),
        MovingDecision::Wait => Color::srgb(1.0, 0.2, 0.2),
    }
}

fn hazard_colour(h: &PlannerHazard, default_cost: u32) -> Color {
    if h.blocked {
        return Color::srgb(1.0, 0.15, 0.15);
    }
    let dear = (h.cost as f32 / default_cost.max(1) as f32).log2().clamp(0.0, 6.0) / 6.0;
    Color::srgba(1.0, 0.45 + 0.35 * (1.0 - dear), 0.1, 0.35 + 0.65 * dear)
}

fn solid(out: &mut Vec<Segment>, s: &Solid, colour: Color) {
    match *s {
        Solid::Sphere { centre, radius } => circle(out, centre, radius.to_f32(), colour),
        Solid::Box { min, max } => {
            let ([x0, y, z0], [x1, _, z1]) = (min.to_f32(), max.to_f32());
            closed(out, &[[x0, y, z0], [x1, y, z0], [x1, y, z1], [x0, y, z1]], colour);
        }
    }
}

/// Everything the overlay draws for `p`.
pub fn segments(p: &PathDebug) -> Vec<Segment> {
    let mut out = Vec::new();
    let white = Color::srgb(0.95, 0.95, 0.95);
    let grey = Color::srgba(0.7, 0.7, 0.7, 0.6);
    let cyan = Color::srgb(0.2, 0.9, 1.0);
    let magenta = Color::srgb(1.0, 0.3, 1.0);
    let yellow = Color::srgb(1.0, 0.9, 0.1);
    let orange = Color::srgb(1.0, 0.55, 0.1);
    let ghost = Color::srgba(1.0, 0.75, 0.4, 0.45);
    let red = Color::srgb(1.0, 0.15, 0.15);
    let blue = Color::srgb(0.3, 0.5, 1.0);
    if let Some(map) = &p.map {
        for s in &map.solids {
            match s {
                Shape::Solid(s) => solid(&mut out, s, white),
                Shape::Ellipse(e) => closed(&mut out, &ellipse_points(e, ROUND), white),
            }
        }
        for h in &map.hazards {
            solid(&mut out, &h.shape, hazard_colour(h, map.default_cost));
        }
        for &(centre, radius, (vx, vz)) in &map.moving {
            circle(&mut out, centre, radius.to_f32(), orange);
            out.extend(arrow(centre.to_f32(), [vx.to_f32() * ARROW_SECONDS, vz.to_f32() * ARROW_SECONDS], orange));
        }
    }
    for u in &p.units {
        if let Some(order) = u.order {
            cross(&mut out, order, 20.0, white);
            let mut from = order;
            for &leg in &u.queued {
                line(&mut out, from, leg, grey);
                cross(&mut out, leg, 14.0, grey);
                from = leg;
            }
        }
        let mut from = u.pos;
        for &point in &u.route {
            line(&mut out, from, point, cyan);
            cross(&mut out, point, 10.0, cyan);
            from = point;
        }
        if let Some(aim) = u.planner_aim.filter(|&a| Some(a) != u.order) {
            diamond(&mut out, aim, 16.0, magenta);
        }
        if let Some(aim) = u.steering_aim {
            line(&mut out, u.pos, aim, yellow);
            diamond(&mut out, aim, 12.0, yellow);
        }
        if let Some(m) = &u.moving {
            let colour = decision_colour(m.decision);
            circle(&mut out, u.pos, 30.0, colour);
            if m.decision != MovingDecision::Clear {
                out.extend(side_arc(u.pos.to_f32(), 45.0, m.side, colour));
            }
            if let Some(pass) = m.pass {
                diamond(&mut out, pass, 20.0, colour);
            }
            for f in &m.fields {
                let edge = if f.met.is_some() { red } else { orange };
                circle(&mut out, f.centre, f.radius.to_f32(), edge);
                circle(&mut out, f.ghost, f.radius.to_f32(), ghost);
                line(&mut out, f.centre, f.ghost, ghost);
                for &t in &f.tangents {
                    line(&mut out, u.pos, t, ghost);
                    cross(&mut out, t, 8.0, edge);
                }
            }
        }
        if let Some(w) = u.watch
            && let Some((centre, radius)) = w.keep_out
        {
            circle(&mut out, centre, radius.to_f32(), red);
        }
        if let Some(leader) = u.leader.and_then(|l| p.units.iter().find(|o| o.id == l)) {
            line(&mut out, u.pos, leader.pos, blue);
        }
    }
    out
}

fn draw(picture: Res<PathDebugPicture>, mut gizmos: Gizmos) {
    let Some(p) = &picture.picture else { return };
    for s in segments(p) {
        gizmos.line(s.a, s.b, s.colour);
    }
}

#[cfg(test)]
#[path = "path_debug_tests.rs"]
mod tests;
