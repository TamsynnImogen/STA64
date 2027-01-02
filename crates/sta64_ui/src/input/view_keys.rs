//! Keys that change what the player looks at, not what is selected or ordered: the next selected unit, the view's
//! start angle and distance, the start position, and hiding the HUD ([`HudHidden`]).

use bevy::prelude::*;
use sta_sim::EntityId;

use super::more_picks;
use super::select::CameraFocus;
use crate::shared::camera::{MainCamera, Orbit, TacticalView, overview_active};
use crate::shared::keys::{Action, BuildKeys, KeyBindings};
use crate::sim_link::{ContentRes, Selection, SimLink};

/// How much of the HUD is hidden (Armada II family, `toggle_interface`; read from the executable, static): 0 nothing,
/// 1 the cinematic window, 2 the other panels too, 3 the minimap as well. The original keeps the state in the
/// player's profile; in STA64 it ends with the match and with the game menu's key, so nobody is left without a HUD
/// (decision: Coordinator, 2027-01-02).
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct HudHidden(pub u8);

impl HudHidden {
    const STATES: u8 = 4;

    pub fn step(&mut self) {
        self.0 = (self.0 + 1) % Self::STATES;
    }

    pub fn window(self) -> bool {
        self.0 >= 1
    }

    pub fn panels(self) -> bool {
        self.0 >= 2
    }

    pub fn minimap(self) -> bool {
        self.0 >= 3
    }
}

/// The overview camera's angles as the map opened, and the start they belong to.
#[derive(Default)]
pub struct StartView {
    home: Option<(Vec3, f32)>,
    angles: (f32, f32),
}

impl StartView {
    /// Keep the angles of a start the camera was just given.
    fn watch(&mut self, orbit: &Orbit) {
        if self.home != Some(orbit.home) {
            *self = StartView { home: Some(orbit.home), angles: (orbit.yaw, orbit.pitch) };
        }
    }
}

/// The keys of a running match. The tactical camera resets itself (`camera_tactical`).
#[allow(clippy::too_many_arguments)]
pub fn view_keys(
    keys: Res<ButtonInput<KeyCode>>,
    bindings: Res<KeyBindings>,
    build: Option<Res<BuildKeys>>,
    content: Option<Res<ContentRes>>,
    link: Res<SimLink>,
    selection: Res<Selection>,
    tactical: Option<Res<TacticalView>>,
    mut hidden: ResMut<HudHidden>,
    mut focus: MessageWriter<CameraFocus>,
    mut orbit: Query<&mut Orbit, MainCamera>,
    (mut start, mut shown): (Local<StartView>, Local<Option<EntityId>>),
) {
    let profile = super::rules::profile_of(content.as_deref().map(|c| &*c.0));
    let fires = |action: Action| bindings.game_just_pressed(action, profile, &keys)
        && !build.as_deref().is_some_and(|build| build.take(action, &bindings, profile));
    let (reset, centre) = (fires(Action::ResetView), fires(Action::CentreStart));
    let overview = overview_active(tactical);
    for mut o in &mut orbit {
        start.watch(&o);
        if overview && (reset || centre) {
            (o.yaw, o.pitch) = start.angles;
            o.dist = o.home.1;
        }
        if centre {
            focus.write(CameraFocus(o.home.0));
        }
    }
    if fires(Action::FocusNext)
        && let Some(id) = more_picks::next_selected(&selection.0, *shown)
        && let Some(unit) = link.curr().unit(id)
    {
        *shown = Some(id);
        focus.write(CameraFocus(crate::render::units::to_bevy(unit.pos.to_f32())));
    }
    if fires(Action::HideHud) {
        hidden.step();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hud_hides_in_steps_and_comes_back() {
        let mut hidden = HudHidden::default();
        let mut seen = Vec::new();
        for _ in 0..5 {
            seen.push((hidden.window(), hidden.panels(), hidden.minimap()));
            hidden.step();
        }
        assert_eq!(seen, [(false, false, false), (true, false, false), (true, true, false), (true, true, true), (false, false, false)]);
    }
}
