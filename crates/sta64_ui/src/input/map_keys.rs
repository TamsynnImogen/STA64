//! Which control of the install's input map stands for which of STA64's actions and camera moves, and the layer of
//! [`KeyBindings`] made from it. The palette commands of the Armada II family come from the command hotkey table
//! instead (`ui::hud::stock::toggles`).
//!
//! Each control is one the named engines look up and act on (lookup names; read from the executables, static). A
//! control the running game never looks up is ignored there, whatever the file says.

use bevy::prelude::*;
use sta_content::Profile;

use super::input_map::{Control, InputMap};
use crate::shared::selection::{GROUPS, group_digit};
use crate::shared::keys::{Action, CameraMove, FileKeys, KeyBindings, KeyChord};

/// The games that look a control up.
#[derive(Clone, Copy, PartialEq)]
enum Of {
    All,
    Armada1,
    /// Armada II and every game built on it.
    Armada2,
    /// The Fleet Operations hooks add it.
    Hooks,
}

impl Of {
    fn reads(self, profile: Profile) -> bool {
        match profile {
            Profile::Sta1Classic => matches!(self, Of::All | Of::Armada1),
            Profile::Sta2Classic => matches!(self, Of::All | Of::Armada2),
            Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => matches!(self, Of::All | Of::Armada2 | Of::Hooks),
            // STA64's own content follows its own keys.
            Profile::Native => false,
        }
    }
}

const WORDS: [(Action, &str, Of); 40] = [
    (Action::AddModifier, "shift", Of::All),
    (Action::GroupModifier, "control", Of::All),
    (Action::MoveModeModifier, "control", Of::All),
    (Action::CentreModifier, "alt", Of::All),
    (Action::EnterWaypoint, "enter_waypoint", Of::All),
    (Action::SelectAll, "select_all", Of::All),
    (Action::SelectNextShip, "select_next_ship", Of::All),
    (Action::NextCombatShip, "select_next_combat_ship", Of::Armada2),
    (Action::NextNonCombatShip, "select_next_non_combat_ship", Of::Armada2),
    (Action::NextConstructionShip, "select_next_construction_ship", Of::Armada2),
    (Action::NextTradeStation, "select_next_trade_station", Of::Armada2),
    (Action::FocusNext, "focus_next_selected", Of::Armada2),
    (Action::LeaveGroups, "group_deselect", Of::Armada2),
    (Action::LeaveGroups, "other_group_deselect", Of::Armada2),
    (Action::HideHud, "toggle_interface", Of::Armada2),
    (Action::ResetView, "reset_view", Of::Armada2),
    (Action::CentreStart, "center_player", Of::All),
    (Action::ToggleTactical, "toggle_tactical", Of::Armada2),
    (Action::ToggleTactical, "toggle_cinematic", Of::Armada1),
    (Action::GridToggle, "grid_toggle", Of::All),
    (Action::Screenshot, "snapshot", Of::All),
    (Action::CleanScreenshot, "cleanshot", Of::Hooks),
    (Action::QuickSave, "save_game", Of::Armada2),
    (Action::PauseGame, "pauseGame", Of::Armada2),
    (Action::GameMenu, "mainMenu", Of::Armada2),
    (Action::BuildMenu, "toggle_build", Of::Armada2),
    (Action::BuildMenu, "build", Of::Armada1),
    // Armada I's order keys. Where two share a key, the shown page decides (`ui::hud::stock::a1::keys`).
    (Action::Stop, "stop", Of::Armada1),
    (Action::StandDown, "stand", Of::Armada1),
    (Action::Move, "move", Of::Armada1),
    (Action::OrdersMenu, "orders", Of::Armada1),
    (Action::Repair, "repair", Of::Armada1),
    (Action::Attack, "attack", Of::Armada1),
    (Action::Guard, "guard", Of::Armada1),
    (Action::Patrol, "patrol", Of::Armada1),
    (Action::Scout, "scout", Of::Armada1),
    (Action::Search, "search", Of::Armada1),
    (Action::Transport, "transport", Of::Armada1),
    (Action::HeroTransport, "special", Of::Armada1),
    (Action::Decommission, "decomm", Of::Armada1),
];

const CAMERA: [(CameraMove, &str); 8] = [
    (CameraMove::Up, "scroll_up"),
    (CameraMove::Down, "scroll_down"),
    (CameraMove::Left, "scroll_left"),
    (CameraMove::Right, "scroll_right"),
    (CameraMove::RotatePlus, "camera_rotate_plus"),
    (CameraMove::RotateMinus, "camera_rotate_minus"),
    (CameraMove::ZoomIn, "zoom_factor_plus"),
    (CameraMove::ZoomOut, "zoom_factor_minus"),
];

/// The chords of `control` that need keys alone. One with a mouse button or an input STA64 lacks gives none.
pub fn key_chords(control: &Control) -> Vec<KeyChord> {
    control.chords.iter().filter_map(|chord| {
        let (down, up): (Vec<_>, Vec<_>) = chord.iter().partition(|line| line.down);
        (!down.is_empty() && down.iter().all(|line| !line.keys.is_empty())).then(|| KeyChord {
            down: down.into_iter().map(|line| line.keys).collect(),
            up: up.into_iter().map(|line| line.keys).filter(|keys| !keys.is_empty()).collect(),
        })
    }).collect()
}

/// The map's controls that stand for an action of STA64's, by that action, for the Controls page.
#[derive(Resource, Default, Debug, Clone, PartialEq)]
pub struct FileControls(pub Vec<(Action, Vec<Control>)>);

impl FileControls {
    pub fn of(map: &InputMap, profile: Profile) -> Self {
        let mut found: Vec<(Action, Vec<Control>)> = Vec::new();
        let words = WORDS.iter().filter(|(_, _, of)| of.reads(profile)).map(|&(action, word, _)| (action, word.to_owned()));
        let groups = (0..GROUPS as u8).filter(|_| Of::All.reads(profile)).map(|n| (Action::Group(n), format!("group_select_{}", group_digit(n))));
        for (action, word) in words.chain(groups) {
            let Some(control) = map.control(&word).filter(|control| !key_chords(control).is_empty()) else { continue };
            match found.iter_mut().find(|(a, _)| *a == action) {
                Some((_, controls)) => controls.push(control.clone()),
                None => found.push((action, vec![control.clone()])),
            }
        }
        Self(found)
    }
}

/// The layer `map` gives [`KeyBindings`] in `profile`.
pub fn file_keys(map: &InputMap, profile: Profile) -> FileKeys {
    let mut keys = FileKeys::new(profile);
    for (action, controls) in FileControls::of(map, profile).0 {
        let mut chords: Vec<_> = controls.iter().flat_map(key_chords).collect();
        if action == Action::EnterWaypoint {
            // Shift lifts the order point while the key is held and must not end the path, so only the key counts.
            chords.iter_mut().for_each(|chord| chord.up.clear());
        }
        keys.give(action, chords);
    }
    for (to, word) in CAMERA.into_iter().filter(|_| Of::All.reads(profile)) {
        keys.add(to, map.control(word).map(key_chords).unwrap_or_default());
    }
    keys
}

/// Keep the map's layer of the bindings to the match's input map: `None` outside a match. The player's settings are
/// untouched, so this is no change of theirs.
pub fn put(bindings: &mut ResMut<KeyBindings>, layer: Option<FileKeys>) {
    if bindings.file_keys() != layer.as_ref() {
        bindings.bypass_change_detection().set_file_keys(layer);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use KeyCode::*;

    fn bindings(text: &str, profile: Profile) -> KeyBindings {
        let mut bindings = KeyBindings::default();
        bindings.set_file_keys(Some(file_keys(&InputMap::parse(text).0, profile)));
        bindings
    }

    fn held(keys: &[KeyCode]) -> ButtonInput<KeyCode> {
        let mut input = ButtonInput::default();
        keys.iter().for_each(|&key| input.press(key));
        input
    }

    /// A game acts only on the controls it looks up.
    #[test]
    fn each_game_follows_its_own_words() {
        let map = "toggle_tactical {\n+ keyboard J\n}\ntoggle_cinematic {\n+ keyboard L\n}\ncleanshot {\n+ keyboard U\n}\nscout {\n+ keyboard I\n}\n";
        let fires = |profile, action, key| bindings(map, profile).game_just_pressed(action, profile, &held(&[key]));
        for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            assert!(fires(profile, Action::ToggleTactical, KeyJ) && !fires(profile, Action::ToggleTactical, KeyL), "{profile:?}");
            assert!(!fires(profile, Action::Scout, KeyI), "its palette commands come from the hotkey table");
            assert_eq!(fires(profile, Action::CleanScreenshot, KeyU), profile != Profile::Sta2Classic);
        }
        assert!(fires(Profile::Sta1Classic, Action::ToggleTactical, KeyL) && !fires(Profile::Sta1Classic, Action::ToggleTactical, KeyJ));
        assert!(fires(Profile::Sta1Classic, Action::Scout, KeyI));
        assert!(!fires(Profile::Native, Action::ToggleTactical, KeyJ) && fires(Profile::Native, Action::ToggleTactical, CapsLock));
    }

    #[test]
    fn modifiers_groups_and_two_words_for_one_action() {
        let b = bindings("group_select_0 {\n+ keyboard Seven\n}\ncontrol {\n+ keyboard Tab\n}\ngroup_deselect {\n+ keyboard J\n}\nother_group_deselect {\n+ keyboard L\n}\n", Profile::Fo4);
        assert!(b.just_pressed(Action::Group(9), &held(&[Digit7])) && !b.just_pressed(Action::Group(9), &held(&[Digit0])));
        assert!(b.pressed(Action::GroupModifier, &held(&[Tab])) && b.pressed(Action::MoveModeModifier, &held(&[Tab])));
        assert!(b.pressed(Action::AddModifier, &held(&[ShiftRight])), "a word the file lacks keeps STA64's key");
        for key in [KeyJ, KeyL] {
            assert!(b.game_just_pressed(Action::LeaveGroups, Profile::Fo4, &held(&[key])));
        }
    }

    #[test]
    fn the_waypoint_key_holds_with_shift_and_a_mouse_chord_gives_nothing() {
        let b = bindings("enter_waypoint {\n+ keyboard J\n- keyboard Shift\n}\nselect_all {\n+ mouse MiddleBtn\n}\ngrid_toggle {\n+ keyboard L\n- keyboard Alt\n}\n", Profile::Sta2Classic);
        assert!(b.pressed(Action::EnterWaypoint, &held(&[KeyJ, ShiftLeft])));
        assert!(b.effective_keys(Action::SelectAll, Profile::Sta2Classic).is_empty());
        assert!(b.just_pressed_with(Action::RevealModifier, Action::GridToggle, &held(&[KeyL])), "the chord names its modifiers itself");
        assert!(!b.just_pressed_with(Action::RevealModifier, Action::GridToggle, &held(&[KeyG, AltLeft])));
    }
}
