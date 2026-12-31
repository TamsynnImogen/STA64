//! Armada II overview right-drag with the selected A2FOCameraControls module.

use bevy::{input::mouse::AccumulatedMouseMotion, prelude::*, window::PrimaryWindow};

use crate::ui::hud::{HudPointer, HudState};
use crate::shared::mounted::Mounted;

#[derive(Default, Debug)]
enum Gesture {
    #[default]
    Idle,
    Pressed(Vec2),
    Dragging,
}

#[derive(Resource, Default)]
pub struct OverviewDrag {
    coefficient: Option<f32>,
    scroll: f32,
    gesture: Gesture,
    motion: Vec2,
    released: Option<bool>,
}

impl OverviewDrag {
    pub(crate) fn dragging(&self) -> bool {
        matches!(self.gesture, Gesture::Dragging)
    }

    pub(crate) fn click(&self, buttons: &ButtonInput<MouseButton>) -> bool {
        self.released.unwrap_or_else(|| buttons.just_pressed(MouseButton::Right))
    }

    pub fn displacement(&self, height: f32, start: f32) -> Vec2 {
        let rate = self.scroll / (start + (height - start).abs());
        self.motion * (2.0 * self.coefficient.unwrap_or(0.0) * rate)
    }

    fn update(&mut self, active: bool, on_map: bool, buttons: &ButtonInput<MouseButton>, motion: Vec2) {
        self.motion = Vec2::ZERO;
        self.released = active.then_some(false);
        if !active {
            self.gesture = Gesture::Idle;
            return;
        }
        let button = MouseButton::Right;
        if buttons.just_pressed(button) {
            self.gesture = if on_map { Gesture::Pressed(Vec2::ZERO) } else { Gesture::Idle };
        }
        if buttons.just_released(button) {
            self.released = Some(on_map && matches!(self.gesture, Gesture::Pressed(_)));
            self.gesture = Gesture::Idle;
        } else if !buttons.pressed(button) {
            self.gesture = Gesture::Idle;
        } else {
            match &mut self.gesture {
                Gesture::Pressed(delta) => {
                    *delta += motion;
                    // Armada II's overview accepts a drag once either axis passes 50 pixels.
                    // The native drag start also clears the accumulated input.
                    if delta.abs().max_element() > 50.0 {
                        self.gesture = Gesture::Dragging;
                    }
                }
                Gesture::Dragging => self.motion = motion,
                Gesture::Idle => {}
            }
        }
    }
}

pub(super) fn load(mounted: Option<Res<Mounted>>, mut drag: ResMut<OverviewDrag>) {
    let Some(mounted) = mounted else {
        if drag.coefficient.is_some() {
            *drag = OverviewDrag::default();
        }
        return;
    };
    if !mounted.is_changed() {
        return;
    }
    *drag = OverviewDrag::default();
    if let Some(speed) = sta_content::profile::a2fo_camera_pan(&mounted.0) {
        let cfg = sta_content::layered::cfg_h(&mounted.0, "RTS_CFG.h");
        let coefficient = |name| cfg.as_ref().and_then(|cfg| cfg.f32(name)).filter(|value| value.is_finite());
        // The extension multiplies the parsed key. A missing key keeps the compiled rate.
        drag.coefficient = Some(coefficient("FASTSCROLL_COEFFICIENT").map_or(0.005, |base| base * speed));
        drag.scroll = coefficient("SCROLL_COEFFICIENT").unwrap_or(90_000.0);
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn collect(
    mut drag: ResMut<OverviewDrag>,
    buttons: Option<Res<ButtonInput<MouseButton>>>,
    motion: Option<Res<AccumulatedMouseMotion>>,
    window: Query<&Window, With<PrimaryWindow>>,
    link: Option<Res<crate::sim_link::SimLink>>,
    (pointer, hud, menu, mission_window, cheat): (
        Option<Res<HudPointer>>, Option<Res<HudState>>, Option<Res<crate::shared::run::InGameMenu>>,
        Option<Res<crate::shared::run::MissionWindow>>,
        Option<Res<crate::shared::text_entry::CheatInput>>,
    ),
    cine: Option<Res<crate::shared::run::CineractiveState>>,
    tactical: Option<Res<crate::shared::camera::TacticalView>>,
    scene: Option<Res<crate::shared::run::MenuSceneOpen>>,
) {
    let focused = window.single().ok().is_some_and(|window| window.focused);
    let active = drag.coefficient.is_some() && focused && link.is_some() && scene.is_none()
        && crate::shared::run::menu_closed(menu, mission_window)
        && crate::shared::text_entry::game_input_free(cheat)
        && !crate::shared::run::cutscene_running(cine)
        && crate::shared::camera::overview_active(tactical);
    let on_map = crate::ui::hud::map_input_free(pointer, hud);
    if let Some(buttons) = buttons {
        drag.update(active, on_map, &buttons, motion.map_or(Vec2::ZERO, |motion| motion.delta));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn right_click_and_drag_are_exclusive_and_pan_uses_the_selected_coefficient() {
        let mut drag = OverviewDrag { coefficient: Some(0.0125), scroll: 90_000.0, ..Default::default() };
        let mut mouse = ButtonInput::default();
        mouse.press(MouseButton::Right);
        drag.update(true, true, &mouse, Vec2::ZERO);
        assert!(!drag.click(&mouse));
        mouse.clear();
        mouse.release(MouseButton::Right);
        drag.update(true, true, &mouse, Vec2::ZERO);
        assert!(drag.click(&mouse));

        mouse.clear();
        mouse.press(MouseButton::Right);
        drag.update(true, true, &mouse, Vec2::ZERO);
        mouse.clear();
        drag.update(true, true, &mouse, Vec2::new(50.0, 0.0));
        assert!(!drag.dragging());
        drag.update(true, true, &mouse, Vec2::new(1.0, 0.0));
        assert!(drag.dragging());
        assert_eq!(drag.displacement(1_000.0, 1_000.0), Vec2::ZERO);
        drag.update(true, false, &mouse, Vec2::new(10.0, -4.0));
        assert_eq!(drag.displacement(1_000.0, 1_000.0), Vec2::new(22.5, -9.0));
        assert_eq!(drag.displacement(2_000.0, 1_000.0), Vec2::new(11.25, -4.5));
        mouse.release(MouseButton::Right);
        drag.update(true, true, &mouse, Vec2::ZERO);
        assert!(!drag.dragging());
        assert!(!drag.click(&mouse));
    }
}
