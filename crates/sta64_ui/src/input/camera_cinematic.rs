//! Scripted camera shots from mission presentation requests (UI-30, UI-36).
//!
//! What a mission asks of the camera arrives as `SimEvent::Present` (see
//! `sta_sim::present`). Every request goes through the same shot model the mission
//! runtime keeps ([`sta_mission::cineractive::Cineractive`]): the A1/A2 `CineractiveShot`
//! and `CineractiveCameraOffset` calls, A2 `CineractiveConstantSpeed`, the MMM
//! `Cineractive:lookFrom` / `lookAt` / `setCameraOffset` requests. So the camera plays
//! the shot the script's `isCineractiveDone` waits on, on the same sim ticks: eye and
//! target follow their path (segments per second of game time, Hermite curve), object
//! or point, the offset is applied in the eye's frame, and a new shot cuts.
//!
//! - `Presentation::Cineractive { on }`: on takes the camera from the player (the map's
//!   own input systems still run, but their result is replaced every frame by the shot's
//!   pose) and remembers where it was; off gives it back there: the original's
//!   `CineractiveEnd` pops its view, so the strategy camera returns exactly as it was
//!   (A1 and A2 executables, static). Before the script places its first shot, the camera
//!   holds where it was.
//! - [`ScriptReply::CineractiveReleased`] (the host's forced end: the caps of
//!   `ui::presentation`, a script fault, the mission's end) gives it back too. A player's
//!   skip ([`ScriptReply::CineractiveSkipped`]) does not: it sets `isCineractiveCancel`
//!   and the script ends the cineractive (fed1 plays its zoom-out first).
//! - A unit a shot follows that is dying or gone, replaced ones included, is kept at its last place until the
//!   next shot: the shot neither ends nor goes over to the replacement (Armada II family; read from
//!   the executables, static, and measured in Roots).
//! - A `Presentation::Shot` outside a cineractive moves the camera once (at most once a
//!   second) and holds nothing; `A1.CenterCamera` and `A2.CenterCamera` move the focus there. A
//!   unit replaced in the same update stands where its replacement is.
//! - `A2.SetCameraZoom` (MMM `Camera:zoom`) sets the strategy camera's height, see [`ZoomHeights`].
//!
//! The paths are the map's AiPaths in game space ([`ScenePaths`], filled by the mission
//! host from the launch). A shot is timed from the tick the script raised it (one tick
//! before the view that carries its event) and placed at the interpolated sim time. A frame
//! that runs several ticks at once stamps their requests with its last tick (`SimMsg` carries
//! no tick): the camera then trails the script's timing by those ticks, display only.
//!
//! **Not consumed, listed once in [`Unhandled`]**: offsets outside a cineractive.

use bevy::prelude::*;
use sta_mission::cineractive::{Cineractive, Track, V3};
use sta_sim::{EntityId, SimEvent};
use sta_sim::present::{Arg, Presentation, Spot};

use crate::sim_link::{SimLink, SimMsg};
use crate::ui::presentation::{ScriptReply, Unhandled};
use crate::shared::camera::Orbit;

use crate::shared::camera::{CinematicCamera, Pose, camera_translation, pose_looking, Place};

/// The map's named paths in game space, file order (the mission's `A2.paths` / `A1` paths).
#[derive(Resource, Default, Debug, Clone)]
pub struct ScenePaths(pub Vec<(String, Vec<[f32; 3]>)>);

/// The strategy camera's lowest and highest eye height (`OVERVIEW_MIN_HEIGHT` and
/// `OVERVIEW_MAX_HEIGHT` of `RTS_CFG.h`), the range a script's zoom level spans: level 0 is the lowest,
/// 1 the highest, a level outside them ends at the nearer one (Armada II family; read from the
/// executable, static).
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct ZoomHeights {
    min: f32,
    max: f32,
}

impl Default for ZoomHeights {
    fn default() -> Self {
        Self::from_cfg(None)
    }
}

impl ZoomHeights {
    /// The executable's compiled heights stand in for an entry the header lacks.
    pub fn from_cfg(cfg: Option<&sta_assets::cfg_h::CfgH>) -> Self {
        let value = |key| cfg.and_then(|c| c.f32(key)).filter(|v| v.is_finite());
        Self { min: value("OVERVIEW_MIN_HEIGHT").unwrap_or(25.0), max: value("OVERVIEW_MAX_HEIGHT").unwrap_or(400.0) }
    }

    fn height(&self, level: f32) -> f32 {
        (self.min + level * (self.max - self.min)).min(self.max).max(self.min)
    }

    /// The orbit distance that puts the eye at the level's height. The original zooms along a
    /// parabola; here the pitch stays the player's, as for the player's own zoom. `None` for a view
    /// too flat to have a height.
    fn distance(&self, level: f32, pose: &Pose) -> Option<f32> {
        let s = pose.pitch.sin();
        (s > 0.05).then(|| ((self.height(level) - pose.focus.y) / s).max(1.0))
    }
}

/// The replacements of one update, old unit to new one.
type Replaced = [(EntityId, EntityId)];

fn of(o: &Orbit) -> Pose {
    Pose { focus: o.focus, yaw: o.yaw, pitch: o.pitch, dist: o.dist }
}

/// A shot outside a cineractive moves the camera at most this often (real seconds): a script that
/// issues one every tick would otherwise pin the camera with nothing the player could skip.
const LOOSE_SHOT_EVERY_SECS: f32 = 1.0;

fn bevy(p: V3) -> Vec3 {
    crate::render::units::to_bevy([p[0] as f32, p[1] as f32, p[2] as f32])
}

/// A place in Bevy space, if it can be told (shots outside a cineractive). A unit that is gone is
/// where the unit that replaced it in this update is.
fn spot(s: &Spot, link: Option<&SimLink>, paths: &ScenePaths, replaced: &Replaced) -> Option<Vec3> {
    match s {
        Spot::Entity(id) => {
            let view = link?.curr();
            let next = |id: &EntityId| replaced.iter().find(|(old, _)| old == id).map(|(_, new)| *new);
            // At most one step per replacement, whatever the list holds.
            let u = std::iter::successors(Some(*id), next).take(replaced.len() + 1).find_map(|id| view.unit(id))?;
            Some(crate::render::units::to_bevy(u.pos.to_f32()))
        }
        Spot::Position(p) => Some(crate::render::units::to_bevy(p.to_f32())),
        Spot::PathPoint { path, index } => paths.0.iter().find(|(n, _)| n == path)?.1.get(*index as usize).map(|p| crate::render::units::to_bevy(*p)),
        _ => None,
    }
}

fn release(cam: &mut CinematicCamera, orbit: &mut Query<&mut Orbit>) {
    cam.locked = false;
    cam.target = None;
    if let (Some(saved), Some(mut o)) = (cam.saved.take(), orbit.iter_mut().next()) {
        (o.focus, o.yaw, o.pitch, o.dist) = (saved.focus, saved.yaw, saved.pitch, saved.dist);
    }
}

/// The units the running shot follows.
fn followed(model: &Cineractive) -> impl Iterator<Item = EntityId> + '_ {
    model.shot.iter().flat_map(|shot| std::iter::once(&shot.eye).chain(shot.target.as_ref())).filter_map(|track| match &track.what {
        Track::Object(id) => Some(*id),
        Track::Lead(lead) => Some(lead.object),
        Track::Fixed(_) | Track::Path(_) => None,
    })
}

fn place_of(unit: &sta_sim::UnitView) -> Place {
    (unit.pos.to_f32().map(f64::from), [f64::from(unit.heading.0.to_f32()), 0.0, f64::from(unit.heading.1.to_f32())])
}

#[allow(clippy::too_many_arguments)]
pub fn consume(
    mut events: MessageReader<SimMsg>,
    link: Option<Res<SimLink>>,
    paths: Res<ScenePaths>,
    heights: Res<ZoomHeights>,
    mut cam: ResMut<CinematicCamera>,
    mut unhandled: ResMut<Unhandled>,
    mut orbit: Query<&mut Orbit>,
    mut replies: MessageReader<ScriptReply>,
    time: Res<Time<Real>>,
) {
    // The host ended the cineractive (cap, fault, mission end): the camera is the player's again.
    if replies.read().any(|r| *r == ScriptReply::CineractiveReleased) && cam.locked {
        release(&mut cam, &mut orbit);
        cam.model.observe(&Presentation::Cineractive { on: false, skippable: false }, 0, &[]);
    }
    // The script raised these on the tick before the view that carries them.
    let tick = link.as_deref().map_or(0, |l| l.curr().tick.saturating_sub(1));
    let batch: Vec<&SimEvent> = events.read().map(|SimMsg(e)| e).collect();
    // A replacement's event may come after the request that names the old unit.
    let replaced: Vec<(EntityId, EntityId)> = batch
        .iter()
        .filter_map(|e| match e {
            SimEvent::Replaced { old, new, .. } => Some((*old, *new)),
            _ => None,
        })
        .collect();
    for e in batch {
        // A frame that ran several ticks may never have seen the old unit where a shot asks for it: its
        // replacement stands in its place.
        if let SimEvent::Replaced { old, new, .. } = e {
            if let Some(unit) = link.as_deref().and_then(|l| l.curr().unit(*new))
                && !cam.last.iter().any(|(id, _)| id == old)
            {
                cam.last.push((*old, place_of(unit)));
            }
            continue;
        }
        let SimEvent::Present(p) = e else { continue };
        let placed = cam.model.shot_placed.then(|| cam.model.shot.clone());
        cam.model.observe(p, tick, &paths.0);
        if cam.model.shot_placed && placed != Some(cam.model.shot.clone()) {
            cam.shots += 1;
        }
        let current = orbit.iter().next().map(of);
        match p {
            Presentation::Cineractive { on, .. } => {
                if *on && !cam.locked {
                    cam.locked = true;
                    cam.saved = current;
                    cam.target = current;
                } else if !*on && cam.locked {
                    release(&mut cam, &mut orbit);
                }
            }
            // A shot outside cineractive mode is one move of the camera, not a hold: the
            // scripts bracket shots in cineractive mode, and a hold nothing brackets would have
            // no end the player could count on.
            Presentation::Shot { from, at, .. } if !cam.locked => {
                let (Some(f), Some(a)) = (spot(from, link.as_deref(), &paths, &replaced), spot(at, link.as_deref(), &paths, &replaced)) else {
                    unhandled.note("Shot with a path spot or a vanished entity");
                    continue;
                };
                let now = time.elapsed_secs();
                if cam.loose_at.is_some_and(|at| now - at < LOOSE_SHOT_EVERY_SECS) {
                    unhandled.note("Shot outside a cineractive, more than once a second");
                    continue;
                }
                cam.loose_at = Some(now);
                let pose = pose_looking(f, a);
                if let Some(mut o) = orbit.iter_mut().next() {
                    (o.focus, o.yaw, o.pitch, o.dist) = (pose.focus, pose.yaw, pose.pitch, pose.dist);
                }
            }
            Presentation::Call { name, args } if matches!(name.as_str(), "A1.CenterCamera" | "A2.CenterCamera" | "Camera.center") => {
                // An entity (A2 `CenterCamera`, MMM `Camera:center(entity)`), a path point (A1 and A2) or a
                // place (`Camera:center(Vector)`).
                let path_point = match args.as_slice() {
                    [Arg::Text(path), Arg::Int(i)] => u32::try_from(*i).ok().map(|index| Spot::PathPoint { path: path.clone(), index }),
                    _ => None,
                };
                let height = cam.saved.as_ref().filter(|_| cam.locked).or(current.as_ref()).map(|c| c.focus.y);
                let path_point = path_point.and_then(|s| spot(&s, link.as_deref(), &paths, &replaced)).map(|mut at| {
                    // Armada I takes the point's ground position only: the camera's height is its own
                    // (read from the executable, static; measured on the original).
                    if name == "A1.CenterCamera" {
                        at.y = height.unwrap_or(at.y);
                    }
                    at
                });
                let place = path_point.or_else(|| args.iter().find_map(|a| match a {
                    Arg::Entity(id) => spot(&Spot::Entity(*id), link.as_deref(), &paths, &replaced),
                    // A place keeps the camera's current height: a script's `Vector(x, 0, z)` names
                    // the ground point, not a height (MMM's own handling not measured).
                    Arg::Position(p) => {
                        let mut at = crate::render::units::to_bevy(p.to_f32());
                        at.y = height.unwrap_or(at.y);
                        Some(at)
                    }
                    _ => None,
                }));
                match (place, orbit.iter_mut().next()) {
                    // During a cineractive the strategy camera behind it moves (the original's
                    // RTS camera is not the one the shots drive): it comes back there.
                    (Some(at), Some(_)) if cam.locked => {
                        if let Some(saved) = cam.saved.as_mut() {
                            saved.focus = at;
                        }
                    }
                    (Some(at), Some(mut o)) => o.focus = at,
                    _ => {
                        unhandled.note(name);
                    }
                }
            }
            Presentation::CameraOffset { .. } if !cam.locked => {
                unhandled.note("CameraOffset outside a cineractive");
            }
            Presentation::Call { name, args } if name == "A2.SetCameraZoom" => {
                let level = args.iter().find_map(|a| match a {
                    Arg::Num(v) => Some(v.to_f32()),
                    _ => None,
                });
                // The strategy camera's zoom: during a cineractive the one behind it, as above.
                let pose = if cam.locked { cam.saved } else { current };
                match level.zip(pose).and_then(|(level, pose)| heights.distance(level, &pose)) {
                    Some(dist) if cam.locked => {
                        if let Some(saved) = cam.saved.as_mut() {
                            saved.dist = dist;
                        }
                    }
                    Some(dist) => {
                        if let Some(mut o) = orbit.iter_mut().next() {
                            o.dist = dist;
                        }
                    }
                    None => {
                        unhandled.note(name);
                    }
                }
            }
            Presentation::Call { name, .. } if name.ends_with(".CenterCamera") => {
                unhandled.note(name);
            }
            _ => {}
        }
    }
}

/// While a cineractive holds the camera, put it at the shot's pose, over what input just did.
pub fn hold(link: Option<Res<SimLink>>, clock: Option<Res<crate::clock::AnimClock>>, mut cam: ResMut<CinematicCamera>, mut q: Query<(&mut Orbit, &mut Transform)>) {
    if !cam.locked {
        if !cam.last.is_empty() {
            cam.last.clear();
        }
        return;
    }
    let alpha = clock.map_or(1.0, |c| c.alpha().clamp(0.0, 1.0));
    // The interpolated sim time, in ticks: units are drawn between the last two views.
    let now = link.as_deref().map_or(0.0, |l| l.curr().tick as f64 - 1.0 + f64::from(alpha));
    let CinematicCamera { model, last, .. } = &mut *cam;
    let ids: Vec<EntityId> = followed(model).collect();
    last.retain(|(id, _)| ids.contains(id));
    for id in ids {
        // A dying unit is gone for the shot too.
        let alive = |unit: &&sta_sim::UnitView| !unit.flags.contains(sta_sim::view::UnitFlags::DYING);
        let place = link.as_deref().and_then(|link| match link.curr().unit(id).filter(alive).and_then(|_| link.interpolate(id, alpha)) {
            Some((p, h)) => Some((p.map(f64::from), [f64::from(h[0]), 0.0, f64::from(h[1])])),
            None => link.prev().unit(id).filter(alive)
                .or_else(|| link.curr().unit(id).filter(|_| !last.iter().any(|(known, _)| *known == id)))
                .map(place_of),
        });
        if let Some(place) = place {
            last.retain(|(known, _)| *known != id);
            last.push((id, place));
        }
    }
    let locate = |id| last.iter().find(|(known, _)| *known == id).map(|(_, place)| *place);
    if let Some((eye, look)) = model.pose(now, &locate) {
        cam.target = Some(pose_looking(bevy(eye), bevy(look)));
    }
    let Some(pose) = cam.target else { return };
    for (mut o, mut tf) in &mut q {
        (o.focus, o.yaw, o.pitch, o.dist) = (pose.focus, pose.yaw, pose.pitch, pose.dist);
        tf.translation = camera_translation(&pose);
        tf.look_at(pose.focus, Vec3::Y);
    }
}

pub struct CinematicCameraPlugin;

impl Plugin for CinematicCameraPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CinematicCamera>()
            .init_resource::<ScenePaths>()
            .init_resource::<ZoomHeights>()
            .init_resource::<Unhandled>()
            .add_message::<ScriptReply>()
            // After the map's pan and orbit systems, so the shot, not the player's input
            // of this frame, is what is drawn.
            .add_systems(Update, (
                // The map's own systems come after this one: its Home key and a new map's view win over a script's shot
                // of the same frame (ordered in `map`).
                consume,
                hold.after(crate::shared::camera::OrbitCamera),
            ).chain().after(crate::app::GameSet::SimLink).before(crate::app::GameSet::Render));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sta_core::Fixed;

    fn app() -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins).add_message::<SimMsg>().add_plugins(CinematicCameraPlugin);
        // Time stands still: the once-a-second limit on loose shots is then not a race with the runner.
        app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(std::time::Duration::ZERO));
        app.world_mut().spawn((
            Orbit { focus: Vec3::new(1.0, 0.0, 2.0), yaw: 0.3, pitch: 0.7, dist: 400.0, home: (Vec3::ZERO, 1.0) },
            Transform::default(),
        ));
        app
    }

    fn sv(x: i32, y: i32, z: i32) -> sta_core::Vec3 {
        sta_core::Vec3 { x: Fixed::from_int(x), y: Fixed::from_int(y), z: Fixed::from_int(z) }
    }

    fn send(app: &mut App, p: Presentation) {
        app.world_mut().write_message(SimMsg(SimEvent::Present(p)));
        app.update();
    }

    fn orbit(app: &mut App) -> Pose {
        of(app.world_mut().query::<&Orbit>().single(app.world()).unwrap())
    }

    /// Armada I's `CenterCamera(path, point)` (#1479): the focus goes to the point's ground
    /// position and keeps its height.
    #[test]
    fn a1_center_camera_moves_the_focus_to_the_path_point() {
        let mut app = app();
        app.insert_resource(ScenePaths(vec![("p".into(), vec![[0.0, 0.0, 0.0], [300.0, 50.0, 400.0]])]));
        send(&mut app, Presentation::Call { name: "A1.CenterCamera".into(), args: vec![Arg::Text("p".into()), Arg::Int(1)] });
        let want = crate::render::units::to_bevy([300.0, 50.0, 400.0]);
        let o = orbit(&mut app);
        assert_eq!(o.focus, Vec3::new(want.x, 0.0, want.z));
        assert_eq!((o.yaw, o.pitch, o.dist), (0.3, 0.7, 400.0));
        assert!(app.world().resource::<Unhandled>().list().is_empty());
    }

    #[test]
    fn pose_round_trips_through_the_orbit_placement() {
        for (from, at) in [(Vec3::new(10.0, 5.0, -3.0), Vec3::new(-2.0, 1.0, 4.0)), (Vec3::new(0.0, 100.0, 40.0), Vec3::ZERO), (Vec3::new(-50.0, -20.0, -50.0), Vec3::new(5.0, 5.0, 5.0))] {
            let p = pose_looking(from, at);
            assert!(camera_translation(&p).distance(from) < 1e-3, "{from:?}");
        }
    }

    #[test]
    fn a_shot_in_cineractive_mode_takes_the_camera_and_off_gives_it_back() {
        let mut app = app();
        let before = orbit(&mut app);
        send(&mut app, Presentation::Cineractive { on: true, skippable: false });
        let (from, at) = (sv(100, 20, 30), sta_core::Vec3::ZERO);
        send(&mut app, Presentation::Shot { from: Spot::Position(from), at: Spot::Position(at), seconds: Fixed::ZERO });
        let during = orbit(&mut app);
        assert_ne!(during, before);
        let tf = *app.world_mut().query::<&Transform>().single(app.world()).unwrap();
        // x is kept, z mirrored (sim z 30 is Bevy -30).
        assert!(tf.translation.distance(Vec3::new(100.0, 20.0, -30.0)) < 1e-2, "{:?}", tf.translation);
        // The player's input cannot move it while locked.
        app.world_mut().query::<&mut Orbit>().single_mut(app.world_mut()).unwrap().dist = 5.0;
        app.update();
        assert_eq!(orbit(&mut app), during);
        send(&mut app, Presentation::Cineractive { on: false, skippable: false });
        assert_eq!(orbit(&mut app), before);
    }

    #[test]
    fn a_shot_outside_cineractive_mode_moves_the_camera_once_and_holds_nothing() {
        let mut app = app();
        let before = orbit(&mut app);
        send(&mut app, Presentation::Shot { from: Spot::Position(sv(100, 20, 30)), at: Spot::Position(sta_core::Vec3::ZERO), seconds: Fixed::ZERO });
        assert_ne!(orbit(&mut app), before);
        assert!(!app.world().resource::<CinematicCamera>().locked);
        // The player can move it away at once, and a second shot at once does not pin it back.
        app.world_mut().query::<&mut Orbit>().single_mut(app.world_mut()).unwrap().dist = 5.0;
        send(&mut app, Presentation::Shot { from: Spot::Position(sv(7, 7, 7)), at: Spot::Position(sta_core::Vec3::ZERO), seconds: Fixed::ZERO });
        assert_eq!(orbit(&mut app).dist, 5.0);
        assert_eq!(app.world().resource::<Unhandled>().count("Shot outside a cineractive, more than once a second"), 1);
    }

    #[test]
    fn releasing_the_cineractive_gives_the_camera_back() {
        let mut app = app();
        let before = orbit(&mut app);
        send(&mut app, Presentation::Cineractive { on: true, skippable: true });
        send(&mut app, Presentation::Shot { from: Spot::Position(sv(5, 5, 5)), at: Spot::Position(sta_core::Vec3::ZERO), seconds: Fixed::ZERO });
        assert_ne!(orbit(&mut app), before);
        app.world_mut().write_message(ScriptReply::CineractiveReleased);
        app.update();
        assert_eq!(orbit(&mut app), before);
        assert!(!app.world().resource::<CinematicCamera>().locked);
    }

    #[test]
    fn the_same_requests_give_the_same_pose() {
        let run = || {
            let mut app = app();
            send(&mut app, Presentation::Cineractive { on: true, skippable: true });
            let spot = |x| Spot::Position(sv(x, 7, -9));
            send(&mut app, Presentation::Shot { from: spot(30), at: spot(-4), seconds: Fixed::ZERO });
            orbit(&mut app)
        };
        assert_eq!(run(), run());
    }

    #[test]
    fn requests_it_cannot_place_are_listed_once() {
        let mut app = app();
        send(&mut app, Presentation::Shot { from: Spot::Path("p".into()), at: Spot::Position(sta_core::Vec3::ZERO), seconds: Fixed::ZERO });
        for x in [2, 3] {
            send(&mut app, Presentation::Call { name: "A2.CenterCamera".into(), args: vec![Arg::Entity(EntityId(x))] });
        }
        let u = app.world().resource::<Unhandled>();
        assert_eq!(u.count("A2.CenterCamera"), 2);
        assert!(!app.world().resource::<CinematicCamera>().locked);
    }

    fn zoom(level: f64) -> Presentation {
        Presentation::Call { name: "A2.SetCameraZoom".into(), args: vec![Arg::Num(Fixed::from_f64(level))] }
    }

    /// The zoom level spans the header's lowest to highest camera height, clamped to them; the
    /// focus and the angles stay the player's.
    #[test]
    fn a_scripts_zoom_level_sets_the_strategy_cameras_height() {
        let mut app = app();
        let cfg = sta_assets::cfg_h::CfgH::parse("float OVERVIEW_MIN_HEIGHT = 100.0;\nfloat OVERVIEW_MAX_HEIGHT = 500.0;\n");
        app.insert_resource(ZoomHeights::from_cfg(Some(&cfg)));
        let before = orbit(&mut app);
        for (level, height) in [(0.0, 100.0), (0.5, 300.0), (1.0, 500.0), (-1.0, 100.0), (4.0, 500.0)] {
            send(&mut app, zoom(level));
            let o = orbit(&mut app);
            assert!((camera_translation(&o).y - height).abs() < 0.1, "level {level}: {o:?}");
            assert_eq!((o.focus, o.yaw, o.pitch), (before.focus, before.yaw, before.pitch));
        }
        assert!(app.world().resource::<Unhandled>().list().is_empty());
    }

    /// During a cineractive the zoom is the strategy camera's behind it: the shot is not touched,
    /// and the camera comes back at the new height.
    #[test]
    fn a_zoom_during_a_cineractive_waits_for_its_end() {
        let mut app = app();
        send(&mut app, Presentation::Cineractive { on: true, skippable: false });
        send(&mut app, Presentation::Shot { from: Spot::Position(sv(100, 20, 30)), at: Spot::Position(sta_core::Vec3::ZERO), seconds: Fixed::ZERO });
        let shot = orbit(&mut app);
        send(&mut app, zoom(1.0));
        assert_eq!(orbit(&mut app), shot);
        send(&mut app, Presentation::Cineractive { on: false, skippable: false });
        let height = ZoomHeights::default().max;
        assert!((camera_translation(&orbit(&mut app)).y - height).abs() < 0.1);
    }

    /// Outside a cutscene a move onto a unit replaced in the same update goes to its replacement,
    /// whichever event came first.
    #[test]
    fn a_camera_move_follows_a_unit_replaced_in_the_same_update() {
        let (old, new, from, at) = (EntityId(7), EntityId(9), sv(100, 50, 40), sv(300, 0, 200));
        let refit = SimEvent::Replaced { old, new, select: true };
        let shot = SimEvent::Present(Presentation::Shot { from: Spot::Position(from), at: Spot::Entity(old), seconds: Fixed::ZERO });
        let center = SimEvent::Present(Presentation::Call { name: "A2.CenterCamera".into(), args: vec![Arg::Entity(old)] });
        for request in [shot, center] {
            for order in [[request.clone(), refit.clone()], [refit.clone(), request.clone()]] {
                let mut app = linked();
                feed(&mut app, 4, unit_at(new, at));
                for e in order {
                    app.world_mut().write_message(SimMsg(e));
                }
                app.update();
                assert_eq!(orbit(&mut app).focus, crate::render::units::to_bevy(at.to_f32()));
                assert!(app.world().resource::<Unhandled>().list().is_empty());
            }
        }
    }

    #[test]
    fn a_path_point_shot_uses_the_hosts_paths() {
        let mut app = app();
        // Game space: the Bevy camera lands at z mirrored.
        app.world_mut().resource_mut::<ScenePaths>().0.push(("cam".into(), vec![[0.0, 0.0, 50.0], [10.0, 10.0, 10.0]]));
        send(&mut app, Presentation::Cineractive { on: true, skippable: true });
        send(&mut app, Presentation::Shot { from: Spot::PathPoint { path: "cam".into(), index: 1 }, at: Spot::PathPoint { path: "cam".into(), index: 0 }, seconds: Fixed::ZERO });
        let tf = *app.world_mut().query::<&Transform>().single(app.world()).unwrap();
        assert!(tf.translation.distance(Vec3::new(10.0, 10.0, -10.0)) < 1e-2, "{:?}", tf.translation);
    }

    #[test]
    fn an_a1_path_shot_is_played_from_the_shot_model() {
        let mut app = app();
        app.world_mut().resource_mut::<ScenePaths>().0.push(("ZOOM".into(), vec![[0.0, 50.0, 0.0], [100.0, 50.0, 0.0], [200.0, 50.0, 0.0]]));
        app.world_mut().resource_mut::<ScenePaths>().0.push(("Camera_1".into(), vec![[100.0, 0.0, 500.0]]));
        send(&mut app, Presentation::Cineractive { on: true, skippable: true });
        // `CineractiveShot('ZOOM', 0.8, 'Camera_1', 0)`: no sim link here, so sim time stays at the
        // shot's own tick and the eye is at the path's first point.
        let shot = Presentation::Call { name: "A1.CineractiveShot".into(), args: vec![Arg::Text("ZOOM".into()), Arg::Num(Fixed::from_f64(0.8)), Arg::Text("Camera_1".into()), Arg::Int(0)] };
        send(&mut app, shot);
        let cam = app.world().resource::<CinematicCamera>();
        assert!(cam.locked);
        assert_eq!(cam.shots, 1);
        let tf = *app.world_mut().query::<&Transform>().single(app.world()).unwrap();
        assert!(tf.translation.distance(Vec3::new(0.0, 50.0, 0.0)) < 1e-2, "{:?}", tf.translation);
        // It looks at Camera_1's point (Bevy z mirrored).
        let ahead = tf.forward().as_vec3();
        let want = (Vec3::new(100.0, 0.0, -500.0) - tf.translation).normalize();
        assert!(ahead.dot(want) > 0.999, "{ahead:?} {want:?}");
    }

    /// A unit in view at `pos`, for the shots below.
    fn unit_at(id: EntityId, pos: sta_core::Vec3) -> sta_sim::UnitView {
        sta_sim::UnitView {
            id,
            def: sta_content::fake::db().key("fx_cruiser").unwrap(),
            owner: sta_sim::PlayerId(0),
            pos,
            heading: (Fixed::ZERO, Fixed::ONE),
            speed: Fixed::ZERO,
            hull: [Fixed::ONE; 2],
            shields: [[Fixed::ZERO; 2]; 4],
            crew: None,
            energy: None,
            autonomy: None,
            flags: sta_sim::view::UnitFlags::SELECTABLE,
            progress: None,
        }
    }

    fn feed(app: &mut App, tick: u64, unit: sta_sim::UnitView) {
        let view = sta_sim::WorldView { tick, units: vec![unit], ..default() };
        app.world_mut().resource_mut::<SimLink>().feed(std::sync::Arc::new(view));
    }

    fn linked() -> App {
        let mut app = app();
        app.insert_resource(SimLink::new(Box::new(sta_sim::Sim::new(1)), Box::new(sta_sim::command::LocalRouter::new()), sta_sim::PlayerId(0)));
        app
    }

    /// Where the camera is and whether it looks at `at` (map space).
    fn looks(app: &mut App, from: sta_core::Vec3, at: sta_core::Vec3) -> bool {
        let tf = *app.world_mut().query::<&Transform>().single(app.world()).unwrap();
        let [from, at] = [from, at].map(|p| crate::render::units::to_bevy(p.to_f32()));
        tf.translation.distance(from) < 1e-2 && tf.forward().as_vec3().dot((at - tf.translation).normalize()) > 0.999
    }

    /// #1252: a cutscene's first update places a shot on a unit that a refit replaces in the same
    /// update (the replacement's event before or after the shot's request). The first frame drawn
    /// is that shot, at the unit's place, not the play camera; also when the frame ran several ticks
    /// and no view kept shows the old unit.
    #[test]
    fn the_first_shot_shows_a_unit_replaced_in_the_same_update() {
        let (old, new) = (EntityId(7), EntityId(9));
        let (from, was) = (sv(100, 50, 40), sv(300, 0, 200));
        let on = SimEvent::Present(Presentation::Cineractive { on: true, skippable: true });
        let shot = SimEvent::Present(Presentation::Shot { from: Spot::Position(from), at: Spot::Entity(old), seconds: Fixed::ZERO });
        let refit = SimEvent::Replaced { old, new, select: true };
        for seen in [true, false] {
            for order in [[on.clone(), shot.clone(), refit.clone()], [refit.clone(), on.clone(), shot.clone()]] {
                let mut app = linked();
                if seen {
                    feed(&mut app, 3, unit_at(old, was));
                }
                feed(&mut app, 4, unit_at(new, if seen { sv(900, 0, -700) } else { was }));
                for e in order {
                    app.world_mut().write_message(SimMsg(e));
                }
                app.update();
                assert!(app.world().resource::<CinematicCamera>().locked);
                assert!(looks(&mut app, from, was), "seen {seen}: the shot, at the old unit's place");
            }
        }
    }

    /// A shot on a unit that dies stays where it was then, while the wreck drifts on.
    #[test]
    fn a_running_shot_stays_where_a_unit_died() {
        let id = EntityId(7);
        let (from, was) = (sv(100, 50, 40), sv(300, 0, 200));
        let mut app = linked();
        feed(&mut app, 1, unit_at(id, was));
        send(&mut app, Presentation::Cineractive { on: true, skippable: true });
        send(&mut app, Presentation::Shot { from: Spot::Position(from), at: Spot::Entity(id), seconds: Fixed::ZERO });
        for (tick, x) in [(2, 500), (3, 900)] {
            let mut wreck = unit_at(id, sv(x, 0, -400));
            wreck.flags = wreck.flags | sta_sim::view::UnitFlags::DYING;
            feed(&mut app, tick, wreck);
            app.update();
            assert!(looks(&mut app, from, was), "tick {tick}");
        }
    }

    /// A shot on a unit that is replaced later stays at the unit's last place, whether the
    /// replacement took its name or not, while the replacement flies on.
    #[test]
    fn a_running_shot_stays_where_a_replaced_unit_was() {
        let (old, new) = (EntityId(7), EntityId(9));
        let (from, was) = (sv(100, 50, 40), sv(300, 0, 200));
        for named in [true, false] {
            let mut app = linked();
            feed(&mut app, 1, unit_at(old, sv(250, 0, 200)));
            send(&mut app, Presentation::Cineractive { on: true, skippable: true });
            send(&mut app, Presentation::Shot { from: Spot::Position(from), at: Spot::Entity(old), seconds: Fixed::ZERO });
            feed(&mut app, 2, unit_at(old, was));
            app.update();
            if named {
                app.world_mut().write_message(SimMsg(SimEvent::NameHandedOn { old, new }));
            }
            app.world_mut().write_message(SimMsg(SimEvent::Replaced { old, new, select: false }));
            for (tick, x) in [(3, 300), (4, 500), (5, 900)] {
                feed(&mut app, tick, unit_at(new, sv(x, 0, -400)));
                app.update();
                assert!(looks(&mut app, from, was), "named {named}, tick {tick}: at the old unit's last place");
            }
            assert!(app.world().resource::<CinematicCamera>().locked, "the cutscene goes on");
        }
    }

    #[test]
    fn a_skip_leaves_the_camera_to_the_script_and_a_release_gives_it_back() {
        let mut app = app();
        let before = orbit(&mut app);
        send(&mut app, Presentation::Cineractive { on: true, skippable: true });
        send(&mut app, Presentation::Shot { from: Spot::Position(sv(5, 5, 5)), at: Spot::Position(sta_core::Vec3::ZERO), seconds: Fixed::ZERO });
        app.world_mut().write_message(ScriptReply::CineractiveSkipped);
        app.update();
        assert!(app.world().resource::<CinematicCamera>().locked, "the script ends it after a skip");
        app.world_mut().write_message(ScriptReply::CineractiveReleased);
        app.update();
        assert_eq!(orbit(&mut app), before);
        assert!(!app.world().resource::<CinematicCamera>().locked);
        assert!(!app.world().resource::<CinematicCamera>().model.active);
    }
}
