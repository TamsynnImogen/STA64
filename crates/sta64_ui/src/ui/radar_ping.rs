//! A mission script's ping on the minimap (#1549, #1157): `MinimapMessage` of Armada I and
//! Armada II, and MMM's `UI:addMinimapMark`.
//!
//! The rule (Armada I: read from the executable, static, and measured on the original; Armada II:
//! read from the executable, static, its minimap mark routine is Armada I's, and a ring of this
//! look measured on the original): one thin outline of [`SEGMENTS`] straight sides round the
//! spot, no fill, [`GRID`] units spanning the minimap. The call gives a starting radius `r` and a
//! step time: the circle is drawn `r + 1` units out, loses one unit each step and is gone after
//! `r` steps; a script that calls again restarts it. It stands where the object or path point was
//! at the call, lies over the blips and fog and under the camera's outline, is cut at the
//! minimap's edge, and stands still while the game is paused. The mark of an events-table entry (`Marker`, shown for
//! an [`EventShown`]) is the same ring, which starts again until the mark's `time` is over. `MinimapMessage` draws white;
//! `UI:addMinimapMark` gives a position and a colour of its own (the loader hands the engine the
//! same mark, `mmm_loader` source). No call draws in the 3D view, shows text or plays a sound
//! (Armada II read from the executable, static: the mark routine does nothing else).

use bevy::picking::Pickable;
use bevy::prelude::*;
use sta_sim::present::{Arg, Presentation};
use sta_sim::{EntityId, SimEvent};

use super::radar::{RADAR_SIDE, RadarSquare, RadarState, line_node, square_inner};
use super::radar_layers::GRID;
use crate::app::AppState;
use crate::clock::AnimClock;
use crate::input::camera_cinematic::ScenePaths;
use crate::input::select::CameraFocus;
use crate::render::fog_objects::FogRegions;
use crate::sim_link::{EventShown, SimLink, SimMsg};

/// The outline's sides.
const SEGMENTS: usize = 20;
/// Over the blips and fog, under the camera's outline.
const LAYER: i32 = 4;

/// One running ping.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Ping {
    /// Map space (x, z).
    at: Vec2,
    /// Units still to lose.
    radius: u32,
    /// The radius the ring starts with, and starts again with as long as `life` lasts.
    full: u32,
    /// Seconds in which the ring starts again; 0 for one ring.
    life: f64,
    /// Seconds per unit.
    step: f64,
    /// Seconds into the current step.
    into: f64,
    color: Color,
}

#[derive(Resource, Debug, Default)]
struct Pings {
    list: Vec<Ping>,
    /// Animation time of the last frame.
    last: Option<f64>,
}

impl Pings {
    fn advance(&mut self, now: f64) {
        let dt = (now - self.last.replace(now).unwrap_or(now)).max(0.0);
        self.list.retain_mut(|p| {
            p.into += dt;
            // The margin keeps a step that ends exactly on this frame from waiting for the next.
            let steps = ((p.into + 1e-9) / p.step) as u32;
            p.into -= f64::from(steps) * p.step;
            p.radius = p.radius.saturating_sub(steps);
            p.life -= dt;
            if p.radius == 0 && p.life > 1e-9 {
                p.radius = p.full;
            }
            p.radius > 0
        });
    }
}

/// A mission left behind takes its pings with it.
fn reset(mut pings: ResMut<Pings>) {
    *pings = default();
}

/// Where the map object of a script's handle is: a unit, one that dies in this tick too, or one of the map's nebulae and
/// asteroid fields. The original asks only that the handle names an object of the map (read from the executable,
/// static).
fn object_place(id: EntityId, link: &SimLink, regions: Option<&FogRegions>) -> Option<Vec2> {
    let flat = |p: sta_sim::Vec3| Vec2::new(p.x.to_f32(), p.z.to_f32());
    let view = link.curr();
    let Some(index) = sta_sim::present::map_region_of(id) else {
        return view.unit(id).or_else(|| link.prev().unit(id)).map(|u| flat(u.pos));
    };
    if let Some((_, state)) = view.region_rows.iter().find(|(i, _)| *i == index) {
        return (!state.removed).then(|| flat(state.drawn));
    }
    if let Some((_, centre)) = view.field_centres.iter().find(|(i, _)| *i == index) {
        return Some(flat(*centre));
    }
    regions?.0.get(index as usize).filter(|r| r.shape_known).map(|r| r.centre)
}

/// The ping `MinimapMessage(object, radius, step)` or `MinimapMessage(path, radius, step, point)`
/// asks for; `None` where the original does nothing (no such object, path or point). Armada II
/// passes the object as its raw handle, which is the entity id.
fn ping_of(args: &[Arg], place: impl Fn(EntityId) -> Option<Vec2>, paths: &ScenePaths) -> Option<Ping> {
    let (at, radius, step) = match args {
        [Arg::Entity(id), Arg::Int(radius), Arg::Num(step)] => (place(*id)?, radius, step),
        [Arg::Int(handle), Arg::Int(radius), Arg::Num(step)] => (place(EntityId(u32::try_from(*handle).ok()?))?, radius, step),
        [Arg::Text(path), Arg::Int(radius), Arg::Num(step), Arg::Int(point)] => {
            let points = &paths.0.iter().find(|(name, _)| name == path)?.1;
            let p = points.get(usize::try_from(*point).ok()?)?;
            (Vec2::new(p[0], p[2]), radius, step)
        }
        _ => return None,
    };
    let radius = u32::try_from(*radius).ok().filter(|r| *r > 0)?;
    let step = f64::from(step.to_f32());
    (step > 0.0).then_some(Ping { at, radius, full: radius, life: 0.0, step, into: 0.0, color: Color::WHITE })
}

/// The ring `UI:addMinimapMark(position, radius, step, colour)` asks for (`sta_mission`'s
/// `minimap_mark`: x, y, z, radius, step, r, g, b); `None` for an empty one, as for `ping_of`.
fn mark_of(args: &[Arg]) -> Option<Ping> {
    let [Arg::Num(x), Arg::Num(_), Arg::Num(z), Arg::Int(radius), Arg::Num(step), Arg::Num(r), Arg::Num(g), Arg::Num(b)] = args else {
        return None;
    };
    let radius = u32::try_from(*radius).ok().filter(|r| *r > 0)?;
    let step = f64::from(step.to_f32());
    let color = Color::srgb(r.to_f32(), g.to_f32(), b.to_f32());
    (step > 0.0).then_some(Ping { at: Vec2::new(x.to_f32(), z.to_f32()), radius, full: radius, life: 0.0, step, into: 0.0, color })
}

/// The ring of an event's `Marker`; `None` for an empty one, as for `ping_of`, for an event raised at nothing and for a
/// place outside the map (read from the executables, static).
fn event_ping(EventShown { at, show }: &EventShown, state: Option<&RadarState>) -> Option<Ping> {
    let marker = show.marker?;
    let radius = u32::try_from(marker.radius).ok().filter(|r| *r > 0)?;
    let [red, green, blue] = marker.color;
    let at = at.map(|at| Vec2::new(at.x.to_f32(), at.z.to_f32())).filter(|&at| state.is_some_and(|s| s.inside_map(at)))?;
    (marker.shrink > 0.0).then_some(Ping {
        at, radius, full: radius, life: marker.time.into(), step: marker.shrink.into(), into: 0.0, color: Color::srgb(red, green, blue),
    })
}

#[allow(clippy::too_many_arguments)]
fn update(
    mut shown: MessageReader<EventShown>,
    mut events: MessageReader<SimMsg>,
    link: Option<Res<SimLink>>,
    paths: Option<Res<ScenePaths>>,
    clock: Option<Res<AnimClock>>,
    (state, regions): (Option<Res<RadarState>>, Option<Res<FogRegions>>),
    mut pings: ResMut<Pings>,
    mut focus: MessageWriter<CameraFocus>,
) {
    pings.advance(clock.map_or(0.0, |c| c.now()));
    pings.list.extend(shown.read().filter_map(|e| event_ping(e, state.as_deref())));
    let none = ScenePaths::default();
    for SimMsg(e) in events.read() {
        if let SimEvent::SpyPlanted { observer, at } = e {
            if link.as_ref().is_some_and(|link| link.player() == *observer) {
                let [x, y, z] = at.to_f32();
                focus.write(CameraFocus(Vec3::new(x, y, -z)));
            }
            continue;
        }
        if let SimEvent::CloakPing { owner, at, radius, shrink, color, ticks } = e {
            if link.as_ref().is_some_and(|link| link.player() == *owner) && *ticks > 0 && *radius > sta_core::Fixed::ZERO {
                let radius = radius.to_f32().ceil().min(GRID as f32) as u32;
                let duration = *ticks as f64 / f64::from(sta_core::TICK_HZ);
                let step = if *shrink > sta_core::Fixed::ZERO {
                    f64::from(shrink.to_f32()).max(duration / f64::from(radius))
                } else {
                    duration / f64::from(radius)
                };
                let [red, green, blue] = color.map(sta_core::Fixed::to_f32);
                pings.list.push(Ping { at: Vec2::new(at.x.to_f32(), at.z.to_f32()), radius, full: radius, life: 0.0, step, into: 0.0, color: Color::srgb(red, green, blue) });
            }
            continue;
        }
        let SimEvent::Present(Presentation::Call { name, args }) = e else { continue };
        match name.as_str() {
            "A1.MinimapMessage" | "A2.MinimapMessage" => {
                pings.list.extend(ping_of(args, |id| object_place(id, link.as_deref()?, regions.as_deref()), paths.as_deref().unwrap_or(&none)));
            }
            "UI.addMinimapMark" => pings.list.extend(mark_of(args)),
            _ => {}
        }
    }
}

/// A straight piece of an outline, in the square's own units from its top left.
type Line = (Vec2, Vec2);

/// The part of `a..b` inside the square of size `side`.
fn clipped(a: Vec2, b: Vec2, side: Vec2) -> Option<Line> {
    let d = b - a;
    let (mut from, mut to) = (0.0_f32, 1.0_f32);
    for (step, room) in [(-d.x, a.x), (d.x, side.x - a.x), (-d.y, a.y), (d.y, side.y - a.y)] {
        if step == 0.0 {
            if room < 0.0 {
                return None;
            }
        } else if step < 0.0 {
            from = from.max(room / step);
        } else {
            to = to.min(room / step);
        }
    }
    (from < to).then(|| (a + d * from, a + d * to))
}

/// The outline of a circle `radius` units of the grid round `centre`.
fn outline(centre: Vec2, radius: u32, side: Vec2) -> impl Iterator<Item = Line> {
    let r = (radius as f32 + 1.0) * side / GRID as f32;
    let corner = move |i: usize| centre + r * Vec2::from_angle(i as f32 / SEGMENTS as f32 * std::f32::consts::TAU);
    (0..SEGMENTS).filter_map(move |i| clipped(corner(i), corner(i + 1), side))
}

#[derive(Component)]
struct RadarPing;

#[allow(clippy::type_complexity)]
fn draw(
    mut commands: Commands,
    pings: Res<Pings>,
    state: Res<RadarState>,
    square: Query<(Entity, &Node), (With<RadarSquare>, Without<RadarPing>)>,
    drawn: Query<(Entity, &ChildOf), With<RadarPing>>,
    mut last: Local<Vec<(Line, Color)>>,
) {
    let target = square.single().ok().zip(state.map);
    let side = target.map_or(Vec2::splat(RADAR_SIDE), |((_, node), _)| square_inner(node));
    let lines: Vec<(Line, Color)> = target.map_or_else(Vec::new, |(_, map)| {
        pings.list.iter().flat_map(|p| outline(map.to_square(p.at) * side, p.radius, side).map(|line| (line, p.color))).collect()
    });
    // A rebuilt square has lost its lines.
    let kept = drawn.iter().filter(|(_, parent)| target.is_some_and(|((e, _), _)| parent.parent() == e)).count();
    if *last == lines && kept == lines.len() {
        return;
    }
    for (e, _) in &drawn {
        commands.entity(e).try_despawn();
    }
    if let Some(((square, _), _)) = target {
        let width = side.x / GRID as f32;
        for &((a, b), color) in &lines {
            commands.spawn((
                RadarPing,
                line_node(a, b, width),
                BackgroundColor(color),
                ZIndex(LAYER),
                Pickable::IGNORE,
                ChildOf(square),
            ));
        }
    }
    *last = lines;
}

pub(crate) struct RadarPingPlugin;

/// Takes this frame's pings and asks for the camera where a spy reports.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct PingUpdate;

impl Plugin for RadarPingPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Pings>()
            .add_message::<SimMsg>()
            .add_message::<CameraFocus>()
            .add_message::<EventShown>()
            .add_systems(OnEnter(AppState::FrontEnd), reset)
            .add_systems(Update, (
                update.in_set(PingUpdate),
                draw,
            ).chain().after(super::radar::refresh).in_set(crate::app::GameSet::Ui));
    }
}

#[cfg(test)]
#[path = "radar_ping_tests.rs"]
mod tests;
