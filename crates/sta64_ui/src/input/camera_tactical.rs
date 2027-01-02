//! Armada II's player-controlled tactical view. The stock `toggle_tactical`
//! action passes the current interest point to the tactical camera, then looks
//! for the nearest visible entity within cfgTACTICAL_SNAP_DISTANCE (read from the
//! executable, static). The overview camera takes back the tactical interest
//! point when the player switches back.
//!
//! The original shot director can compose shots from several entities and tracks.
//! This camera follows one subject using the recovered viewing distance, and goes on with the ship
//! that takes the subject's place and name ([`SimEvent::NameHandedOn`]); a replacement that does
//! not keep the name leaves it where it is (read from the Fleet Operations hooks, static).

use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll, MouseScrollUnit};
use bevy::prelude::*;
use sta_sim::view::UnitFlags;
use sta_sim::{EntityId, PlayerId, SimEvent, UnitView, WorldView};

use crate::shared::keys::{Action, KeyBindings};
use super::select::CameraFocus;
use crate::shared::camera_speed::CameraSpeed;
use crate::shared::camera::MainCamera;
use crate::render::units::to_bevy;
use crate::shared::local_player::LocalPlayer;
use crate::sim_link::{ContentRes, SimLink, SimMsg};
use crate::shared::camera::Orbit;

use crate::shared::camera::{
    TacticalView, DEFAULT_TACTICAL_PITCH, FocusBounds, TacticalFraming as Framing, TacticalShot as Shot,
};

/// The mounted `RTS_CFG.h`'s settings of the tactical camera.
#[derive(Resource, Clone, Copy)]
pub struct TacticalConfig {
    snap: f32,
    zoom: f32,
}

impl Default for TacticalConfig {
    fn default() -> Self {
        Self::from_cfg(None)
    }
}

impl TacticalConfig {
    pub fn from_cfg(cfg: Option<&sta_assets::cfg_h::CfgH>) -> Self {
        let value = |key| cfg.and_then(|c| c.f32(key)).filter(|v| v.is_finite());
        Self {
            snap: value("cfgTACTICAL_SNAP_DISTANCE").unwrap_or(800.0).max(0.0),
            zoom: value("cfg_DEFAULT_TACTICAL_ZOOM")
                .unwrap_or(10.0)
                .clamp(1.0, 20.0),
        }
    }
}

/// Turn the shot to `unit`, or to `point` where there is none.
fn aim(shot: &mut Shot, unit: Option<&UnitView>, point: Vec3) {
    shot.focus = unit.map_or(point, |u| to_bevy(u.pos.to_f32()));
    shot.subject = unit.map(|u| u.id);
}

fn visible(view: &WorldView, player: Option<PlayerId>, id: EntityId) -> bool {
    player.is_none_or(|p| {
        view.visibility.is_empty()
            || view
                .visibility
                .binary_search_by_key(&p, |(owner, _)| *owner)
                .is_ok_and(|index| view.visibility[index].1.binary_search(&id).is_ok())
    })
}

fn can_follow(db: &sta_content::ContentDb, unit: &UnitView) -> bool {
    db.unit(unit.def).is_some_and(|def| {
        use sta_sim::world::EntityKind;
        matches!(
            EntityKind::of_def(def),
            EntityKind::Craft | EntityKind::Station
        )
    }) && unit.flags.contains(UnitFlags::SELECTABLE)
        && !unit.flags.contains(UnitFlags::DYING)
        && unit.hull[0] > sta_sim::Fixed::ZERO
}

fn nearest<'a>(
    view: &'a WorldView,
    db: &sta_content::ContentDb,
    player: Option<PlayerId>,
    at: Vec3,
    snap: f32,
) -> Option<&'a UnitView> {
    let at = at.xz();
    view.units
        .iter()
        .filter_map(|u| {
            let distance = to_bevy(u.pos.to_f32()).xz().distance_squared(at);
            (distance < snap * snap && can_follow(db, u) && visible(view, player, u.id))
                .then_some((distance, u))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.id.cmp(&b.1.id)))
        .map(|(_, u)| u)
}

fn behind(u: &UnitView) -> f32 {
    (-u.heading.0.to_f32()).atan2(u.heading.1.to_f32())
}

/// How far a held key turns the camera in a second, in radians, and how much closer it brings it (a power of e).
pub const KEY_TURN: f32 = 1.5;
pub const KEY_ZOOM: f32 = 1.5;

/// The camera keys held, each as 1, 0 or -1: to the right, forward, turning and closer.
pub fn camera_moves(bindings: &KeyBindings, keys: &ButtonInput<KeyCode>) -> [f32; 4] {
    use crate::shared::keys::CameraMove::{Down, Left, Right, RotateMinus, RotatePlus, Up, ZoomIn, ZoomOut};
    [(Right, Left), (Up, Down), (RotatePlus, RotateMinus), (ZoomIn, ZoomOut)].map(|(plus, minus)| bindings.camera_axis(plus, minus, keys))
}

#[derive(bevy::ecs::system::SystemParam)]
pub struct TacticalInput<'w> {
    keys: Option<Res<'w, ButtonInput<KeyCode>>>,
    bindings: Option<Res<'w, KeyBindings>>,
    buttons: Option<Res<'w, ButtonInput<MouseButton>>>,
    motion: Option<Res<'w, AccumulatedMouseMotion>>,
    scroll: Option<Res<'w, AccumulatedMouseScroll>>,
    time: Res<'w, Time>,
    clock: Option<Res<'w, crate::clock::AnimClock>>,
    speed: Option<Res<'w, CameraSpeed>>,
    build: Option<Res<'w, crate::shared::keys::BuildKeys>>,
}

impl TacticalInput<'_> {
    fn held(&self, code: KeyCode) -> bool {
        self.keys.as_ref().is_some_and(|keys| keys.pressed(code))
    }

    fn pressed(&self, code: KeyCode) -> bool {
        self.keys
            .as_ref()
            .is_some_and(|keys| keys.just_pressed(code)) && !self.build.as_ref().is_some_and(|build| build.0.contains(&code))
    }

    fn modifier(&self, pair: [KeyCode; 2]) -> bool {
        pair.into_iter().any(|key| self.held(key))
    }

    fn control(&self) -> bool {
        self.modifier([KeyCode::ControlLeft, KeyCode::ControlRight])
    }

    /// The camera keys held: to the right, forward, turning and closer.
    fn moves(&self) -> [f32; 4] {
        let Some(keys) = self.keys.as_deref() else { return [0.0; 4] };
        match self.bindings.as_deref() {
            Some(bindings) => camera_moves(bindings, keys),
            None => camera_moves(&KeyBindings::default(), keys),
        }
    }

    fn reset(&self, profile: sta_content::Profile) -> bool {
        self.keys.as_deref().zip(self.bindings.as_deref()).is_some_and(|(keys, bindings)| bindings.game_just_pressed(Action::ResetView, profile, keys)
            && !self.build.as_ref().is_some_and(|build| build.take(Action::ResetView, bindings, profile)))
    }

    fn toggle(&self, profile: sta_content::Profile) -> bool {
        self.keys.as_ref().is_some_and(|keys| {
            self.bindings.as_deref().map_or_else(
                || {
                    let key = if profile == sta_content::Profile::Sta1Classic { KeyCode::KeyZ } else { KeyCode::CapsLock };
                    crate::shared::keys::plain_modifiers(keys) && keys.just_pressed(key)
                },
                |bindings| bindings.game_just_pressed(Action::ToggleTactical, profile, keys)
                    && !self.build.as_ref().is_some_and(|build| build.take(Action::ToggleTactical, bindings, profile)),
            )
        })
    }

    fn place(&self, shot: &mut Shot, transform: &mut Transform, bounds: &FocusBounds) {
        let dt = self.time.delta_secs().min(0.1);
        let speed = self.speed.as_deref().copied().unwrap_or_default();
        let [side, fore, turn, near] = self.moves();
        shot.framing.yaw -= turn * dt * KEY_TURN * speed.tactical_turn;
        shot.framing.zoom *= (-near * dt * KEY_ZOOM * speed.zoom).exp();
        if side != 0.0 || fore != 0.0 {
            shot.subject = None;
            let yaw = Quat::from_rotation_y(shot.framing.yaw);
            let movement = yaw * Vec3::new(side, 0.0, -fore);
            shot.focus =
                bounds.clamp(shot.focus + movement * shot.pose().dist.max(50.0) * 0.8 * speed.keys * dt);
        }
        if self
            .buttons
            .as_ref()
            .is_some_and(|buttons| buttons.pressed(MouseButton::Middle))
            && let Some(delta) = self.motion.as_ref().map(|motion| motion.delta)
        {
            shot.framing.yaw -= delta.x * 0.008 * speed.turn;
            shot.framing.pitch = (shot.framing.pitch + delta.y * 0.008 * speed.turn).clamp(-1.45, 1.45);
        }
        if let Some(scroll) = self.scroll.as_ref() {
            let lines = if scroll.unit == MouseScrollUnit::Line {
                scroll.delta.y
            } else {
                scroll.delta.y / 40.0
            };
            shot.framing.zoom *= 0.88_f32.powf(lines * speed.zoom);
        }
        shot.framing.zoom = shot.framing.zoom.clamp(1.0, 20.0);
        let pose = shot.pose();
        transform.translation = crate::shared::camera::camera_translation(&pose);
        transform.look_at(pose.focus, Vec3::Y);
    }
}

#[allow(clippy::too_many_arguments)]
pub fn update(
    mut mode: ResMut<TacticalView>,
    input: TacticalInput,
    (config, bounds): (Res<TacticalConfig>, Res<FocusBounds>),
    link: Option<Res<SimLink>>,
    content: Option<Res<ContentRes>>,
    local: Option<Res<LocalPlayer>>,
    script: Option<Res<crate::shared::camera::CinematicCamera>>,
    editing: Option<Res<crate::shared::run::EditorOpen>>,
    mut focus_events: MessageReader<CameraFocus>,
    mut radar_events: MessageReader<crate::ui::radar::RadarClick>,
    mut events: MessageReader<SimMsg>,
    mut camera: Query<(&mut Orbit, &mut Transform), MainCamera>,
) {
    for SimMsg(event) in events.read() {
        if let SimEvent::NameHandedOn { old, new } = *event
            && let Some(shot) = mode.shot.as_mut()
            && shot.subject == Some(old)
        {
            shot.subject = Some(new);
        }
    }
    let radar_focus = radar_events
        .read()
        .filter_map(crate::ui::radar::camera_point)
        .last()
        .map(|p| bounds.clamp(Vec3::new(p.x, 0.0, -p.y)));
    let sent = focus_events.read().last().map(|msg| msg.0);
    let requested_focus = sent.or(radar_focus);
    // A click on the minimap with Alt held aims at the point itself, not at the craft nearest to it (read from the
    // executable, static, Armada II).
    let to_the_point = sent.is_none() && radar_focus.is_some() && input.modifier([KeyCode::AltLeft, KeyCode::AltRight]);
    let clicked = std::mem::take(&mut mode.toggle_requested);
    let (Some(link), Some(db), Ok((mut orbit, mut transform))) =
        (link, content, camera.single_mut())
    else {
        *mode = TacticalView::default();
        return;
    };
    if editing.is_some() {
        *mode = TacticalView::default();
        return;
    }
    if script.is_some_and(|c| c.locked) {
        return;
    }
    let player = local.as_ref().and_then(|local| local.0);
    let view = link.curr();
    if clicked || input.toggle(db.0.profile()) {
        if let Some(shot) = mode.shot.take() {
            mode.framing = Some(shot.framing);
            let focus = bounds.clamp(shot.focus);
            orbit.focus.x = focus.x;
            orbit.focus.z = focus.z;
            return;
        }
        let point = requested_focus.unwrap_or(orbit.focus);
        let nearest = nearest(view, &db.0, player, point, config.snap);
        let framing = mode.framing.unwrap_or_else(|| Framing {
            yaw: nearest.map_or(orbit.yaw, behind),
            pitch: DEFAULT_TACTICAL_PITCH,
            zoom: config.zoom,
        });
        let mut shot = Shot::enter(point, framing);
        aim(&mut shot, nearest, point);
        mode.shot = Some(shot);
    } else if let (Some(shot), Some(point)) = (mode.shot.as_mut(), requested_focus) {
        let near = nearest(view, &db.0, player, point, config.snap).filter(|_| !to_the_point);
        aim(shot, near, point);
    }
    let Some(shot) = mode.shot.as_mut() else {
        return;
    };
    if let Some(id) = shot.subject {
        let alpha = input.clock.as_ref().map_or(1.0, |clock| clock.alpha());
        if visible(view, player, id)
            && view.unit(id).is_some_and(|unit| can_follow(&db.0, unit))
            && let Some((pos, _)) = link.interpolate(id, alpha)
        {
            shot.focus = to_bevy(pos);
        } else {
            shot.subject = None;
        }
    }
    if input.reset(db.0.profile())
        || input.control()
        && !input.modifier([KeyCode::ShiftLeft, KeyCode::ShiftRight])
        && !input.modifier([KeyCode::AltLeft, KeyCode::AltRight])
        && input.pressed(KeyCode::KeyV)
    {
        shot.framing.zoom = config.zoom;
        shot.framing.pitch = DEFAULT_TACTICAL_PITCH;
        if let Some(u) = shot.subject.and_then(|id| view.unit(id)) {
            shot.framing.yaw = behind(u);
        }
    }
    input.place(shot, &mut transform, &bounds);
}
