//! Rebindable keys: named actions mapped to [`KeyCode`]s.
//!
//! Defaults follow Refit's `qol/README.md` (QOL-1, 4, 5): plain digit recalls,
//! Ctrl+digit replaces, Shift+digit adds, Alt+digit recalls and centres.
//!
//! Systems ask [`KeyBindings`] "is this action pressed" instead of naming a
//! key, so rebinding changes which key triggers the action. Control groups
//! (the ten digits) and the Shift/Ctrl modifiers are bound the same way.
//!
//! Persistence is plain text, one `action = Key` line each (see
//! [`KeyBindings::to_text`] / [`KeyBindings::from_text`]). The lines are part of
//! STA64's settings file (`ui/settings.rs`, UI-29), which loads them at startup
//! and writes them after a rebind.
//! Orders read Stop and Formation from here too. In the Armada II family the install's input map gives the stop key
//! (`input::input_map::StopControls`) until the player rebinds it.

mod file_keys;
mod rules;

use std::collections::BTreeMap;

use bevy::prelude::*;
use sta_content::Profile;
use sta_sim::movement::{FORM_COLUMN, FORM_LINE, FORM_WEDGE};

pub use crate::engine::actions::Action;
pub use file_keys::{CameraMove, FileKeys, KeyChord};

/// The one table from action to keys. An action fires on any of its keys: STA64's defaults, over them the install's
/// input map ([`FileKeys`]), over that the player's own.
#[derive(Resource, Debug, Clone)]
pub struct KeyBindings {
    keys: BTreeMap<Action, Vec<KeyCode>>,
    /// "Shift queues orders (legacy)": the add modifier (Shift) queues a move, as STA64 did before, and the
    /// order point's height gesture moves to [`Action::HeightModifier`]. Off by default: in Armada II Shift lifts
    /// the order point and moves are queued with [`Action::EnterWaypoint`] (read from the executable, static).
    pub shift_queues: bool,
    /// What the running match's input map gives. No setting: it is neither saved nor compared.
    file: Option<FileKeys>,
}

impl PartialEq for KeyBindings {
    fn eq(&self, other: &Self) -> bool {
        self.keys == other.keys && self.shift_queues == other.shift_queues
    }
}

/// The settings line of [`KeyBindings::shift_queues`].
pub const SHIFT_QUEUES_SETTING: &str = "shift_queues_orders";

/// Whether no modifier key (Shift, Control, Alt, Super) is held.
pub fn plain_modifiers(keys: &ButtonInput<KeyCode>) -> bool {
    !keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight, KeyCode::ControlLeft, KeyCode::ControlRight,
        KeyCode::AltLeft, KeyCode::AltRight, KeyCode::SuperLeft, KeyCode::SuperRight])
}

const DIGITS: [KeyCode; 10] = [
    KeyCode::Digit1,
    KeyCode::Digit2,
    KeyCode::Digit3,
    KeyCode::Digit4,
    KeyCode::Digit5,
    KeyCode::Digit6,
    KeyCode::Digit7,
    KeyCode::Digit8,
    KeyCode::Digit9,
    KeyCode::Digit0,
];

/// The games with key bindings of their own, in the order of the settings file.
pub const PROFILES: [Profile; 6] = [
    Profile::Native, Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4,
];

const MODIFIERS: [Action; 7] = [
    Action::AddModifier, Action::GroupModifier, Action::CentreModifier, Action::RevealModifier, Action::MoveModeModifier,
    Action::EnterWaypoint, Action::HeightModifier,
];

fn needs_shift(action: Action, profile: Profile) -> bool {
    matches!((action, profile), (Action::PriorityRepair, Profile::Sta2Classic | Profile::Fo3 | Profile::Native)
        | (Action::Decommission | Action::Scout | Action::PointDefence | Action::StandDown | Action::HeroTransport, Profile::Sta1Classic))
}

/// The modifiers `action`'s key is pressed with, for the conflict check: 0 any, 1 none, 2 Shift, 3 Ctrl or Alt.
fn chord_kind(action: Action, profile: Profile) -> u8 {
    match action {
        Action::Group(_) => 0, // Group digits can fire with held modifiers.
        Action::Capture | Action::RevealFog | Action::RevealShroud | Action::GridToggle => 3,
        _ if MODIFIERS.contains(&action) => 0,
        _ if needs_shift(action, profile) => 2,
        _ => 1,
    }
}

// Installed Input.map action keys, with profile-specific cases in game_keys.
const ORDER_KEYS: [(Action, KeyCode); 13] = [
    (Action::Move, KeyCode::KeyM), (Action::OrdersMenu, KeyCode::KeyO),
    (Action::Repair, KeyCode::KeyR), (Action::PriorityRepair, KeyCode::KeyR),
    (Action::Attack, KeyCode::KeyA), (Action::Guard, KeyCode::KeyG),
    (Action::Patrol, KeyCode::KeyP), (Action::Scout, KeyCode::KeyE),
    (Action::Search, KeyCode::KeyK), (Action::Transport, KeyCode::KeyT),
    (Action::HeroTransport, KeyCode::KeyT),
    (Action::Colonize, KeyCode::Insert), (Action::Decommission, KeyCode::Delete),
];

impl Default for KeyBindings {
    fn default() -> Self {
        let mut m = BTreeMap::new();
        m.insert(Action::AddModifier, vec![KeyCode::ShiftLeft, KeyCode::ShiftRight]);
        m.insert(Action::GroupModifier, vec![KeyCode::ControlLeft, KeyCode::ControlRight]);
        m.insert(Action::CentreModifier, vec![KeyCode::AltLeft, KeyCode::AltRight]);
        m.insert(Action::SelectType, vec![KeyCode::KeyY]);
        m.insert(Action::Stop, vec![KeyCode::KeyS, KeyCode::Space]);
        m.insert(Action::StandDown, vec![KeyCode::KeyS]);
        for (action, key) in ORDER_KEYS {
            m.insert(action, vec![key]);
        }
        m.insert(Action::PointDefence, vec![KeyCode::KeyO]);
        m.insert(Action::Formation(FORM_LINE), vec![KeyCode::F1]);
        m.insert(Action::Formation(FORM_COLUMN), vec![KeyCode::F2]);
        m.insert(Action::Formation(FORM_WEDGE), vec![KeyCode::F3]);
        m.insert(Action::Capture, vec![KeyCode::F12]);
        m.insert(Action::GameMenu, vec![KeyCode::Escape]);
        m.insert(Action::RevealModifier, vec![KeyCode::AltLeft, KeyCode::AltRight]);
        m.insert(Action::RevealFog, vec![KeyCode::KeyF]);
        m.insert(Action::RevealShroud, vec![KeyCode::KeyV]);
        m.insert(Action::PauseGame, vec![KeyCode::Pause]);
        m.insert(Action::SelectNextShip, vec![KeyCode::BracketLeft]);
        m.insert(Action::GridToggle, vec![KeyCode::KeyG]);
        m.insert(Action::ToggleTactical, vec![KeyCode::CapsLock]);
        m.insert(Action::MoveModeModifier, vec![KeyCode::ControlLeft, KeyCode::ControlRight]);
        m.insert(Action::BuildMenu, vec![KeyCode::KeyB]);
        m.insert(Action::Recrew, vec![KeyCode::KeyR]);
        m.insert(Action::EnterWaypoint, vec![KeyCode::Tab]);
        m.insert(Action::HeightModifier, vec![KeyCode::Backquote]);
        for (n, k) in DIGITS.into_iter().enumerate() {
            m.insert(Action::Group(n as u8), vec![k]);
        }
        KeyBindings { keys: m, shift_queues: false, file: None }
    }
}

/// For tests.
impl KeyBindings {
    pub fn keys(&self, a: Action) -> &[KeyCode] {
        self.keys.get(&a).map_or(&[], |v| v.as_slice())
    }

    /// Replace all keys of `a` with `key`.
    pub fn rebind(&mut self, a: Action, key: KeyCode) {
        self.keys.insert(a, vec![key]);
    }

    /// Whether the player bound `a` to other keys than its defaults.
    pub fn rebound(&self, a: Action) -> bool {
        self.keys(a) != Self::default().keys(a)
    }

    /// Give `a` its default keys back.
    pub fn reset(&mut self, a: Action) {
        match Self::default().keys(a) {
            [] => drop(self.keys.remove(&a)),
            keys => drop(self.keys.insert(a, keys.to_vec())),
        }
    }

    /// The action whose key, held without a mouse button, lifts the order point: Shift (the add modifier), as
    /// in Armada II, or the height modifier while Shift queues orders.
    pub fn height_action(&self) -> Action {
        if self.shift_queues { Action::HeightModifier } else { Action::AddModifier }
    }

    pub fn pressed(&self, a: Action, keys: &ButtonInput<KeyCode>) -> bool {
        self.file_pressed(a, keys).unwrap_or_else(|| self.keys(a).iter().any(|k| keys.pressed(*k)))
    }

    pub fn just_pressed(&self, a: Action, keys: &ButtonInput<KeyCode>) -> bool {
        self.file_just_pressed(a, keys).unwrap_or_else(|| self.keys(a).iter().any(|k| keys.just_pressed(*k)))
    }

    /// Effective match defaults follow the mounted behaviour profile. User keys take precedence.
    pub fn game_keys(&self, action: Action, profile: Profile) -> &[KeyCode] {
        use Action::*;
        use KeyCode::*;
        use sta_content::Profile::*;
        let keys = self.keys(action);
        match (action, profile, keys) {
            (PriorityRepair, Sta1Classic, _) => &[],
            (OrdersMenu | StandDown | HeroTransport, profile, _) if profile != Sta1Classic => &[],
            (Formation(_), Sta1Classic, _) => &[],
            (PriorityRepair, Fo4 | FleetOps4, [KeyR]) => &[KeyX],
            // Armada I's palette reads no command hotkey table, so the key gives it nothing.
            (Recrew, Sta1Classic, _) => &[],
            (Recrew, Fo4, [KeyR]) => &[KeyQ],
            (Guard, Sta1Classic, [KeyG]) => &[KeyU],
            (Search, Sta1Classic, [KeyK]) => &[KeyD],
            (Decommission, Sta1Classic, [Delete]) => &[KeyD],
            (SelectNextShip, _, [BracketLeft]) => rules::next_ship(profile),
            (Stop, ..) => self.stop_keys(profile),
            (ToggleTactical, Sta1Classic, [CapsLock]) => &[KeyZ],
            _ => keys,
        }
    }

    /// The stop keys: one of the two default keys the player gives another action leaves Stop, while Stop has the other
    /// (the settings are shared across installs, and most take Stop's key from their input map).
    pub fn stop_keys(&self, profile: Profile) -> &[KeyCode] {
        let keys = self.keys(Action::Stop);
        let [first, second] = keys else { return keys };
        if self.rebound(Action::Stop) {
            return keys;
        }
        let taken = |key: &KeyCode| Action::ALL.into_iter().any(|a| a != Action::Stop && chord_kind(a, profile) <= 1 && self.game_keys(a, profile).contains(key));
        match (taken(first), taken(second)) {
            (true, false) => &keys[1..],
            (false, true) => &keys[..1],
            _ => keys,
        }
    }

    /// The stop keys where no game is asked, as on the Controls page: those of STA64's own content.
    pub fn own_stop_keys(&self) -> &[KeyCode] {
        self.stop_keys(rules::NO_GAME)
    }

    pub fn game_just_pressed(&self, action: Action, profile: Profile, keys: &ButtonInput<KeyCode>) -> bool {
        if let Some(pressed) = self.file_just_pressed(action, keys) {
            return pressed;
        }
        let blocked_by_modifier = [Action::GroupModifier, Action::CentreModifier, Action::RevealModifier, Action::MoveModeModifier]
            .into_iter().any(|modifier| self.pressed(modifier, keys));
        !blocked_by_modifier
            && keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]) == needs_shift(action, profile)
            && !keys.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight, KeyCode::AltLeft, KeyCode::AltRight, KeyCode::SuperLeft, KeyCode::SuperRight])
            && self.game_keys(action, profile).iter().any(|key| keys.just_pressed(*key) && (self.rebound(action) || !self.file_gives(*key)))
    }

    /// Check the effective bindings in each profile because settings are shared across installs.
    pub fn conflict(&self) -> Option<(Action, Option<Action>, String)> {
        use Action::*;
        use KeyCode::*;
        for profile in PROFILES {
            let mut used = BTreeMap::new();
            for action in Action::ALL {
                let chord = chord_kind(action, profile);
                for &key in self.game_keys(action, profile) {
                    let modifier = match action {
                        Capture => self.keys(GroupModifier),
                        RevealFog | RevealShroud | GridToggle => self.keys(RevealModifier),
                        _ => &[],
                    };
                    // Tab is the strategic icons' key; the waypoint key shares it (the icons cycle only when no
                    // point was laid while it was held).
                    let reserved = matches!(key, ArrowUp | ArrowDown | ArrowLeft | ArrowRight | Home | F7 | F8 | F9 | F10 | F11)
                        || key == Tab && action != EnterWaypoint
                        || profile == Profile::Sta1Classic && matches!(key, F1 | F2 | F3 | F4 | F5)
                        || key == KeyV && modifier.iter().any(|key| matches!(key, ControlLeft | ControlRight))
                        || key == KeyO && modifier.iter().any(|key| matches!(key, AltLeft | AltRight));
                    if reserved {
                        return Some((action, None, format!("{key:?} is reserved in {profile:?}")));
                    }
                    if let Some((_, &other)) = used.iter().find(|&(&(bound, kind), &other)| {
                        key == bound && action != other
                            && (kind == chord || kind == 0 || chord == 0)
                            && !matches!((other, action), (GroupModifier, MoveModeModifier) | (CentreModifier, RevealModifier))
                            // Two palette commands of the command hotkey table may share a key (the originals bind
                            // repair and recrew to one): the selection decides which command takes.
                            && !(other.command_table() && action.command_table())
                    }) {
                        return Some((action, Some(other), format!("{key:?} is shared by {} and {} in {profile:?}", other.name(), action.name())));
                    }
                    used.insert((key, chord), action);
                }
            }
        }
        None
    }

    /// The action the player rebound to `key` with the modifiers `kind` ([`chord_kind`]).
    pub fn rebound_to(&self, key: KeyCode, kind: u8, profile: Profile) -> Option<Action> {
        Action::ALL.into_iter().filter(|&a| self.rebound(a)).find(|&a| {
            let chord = chord_kind(a, profile);
            self.game_keys(a, profile).contains(&key) && (chord == 0 || chord == kind)
        })
    }

    /// Whether `key`, with the modifiers held in `keys`, is one the player gave an action under Controls. A default
    /// key is none.
    pub fn player_gave(&self, key: KeyCode, profile: Profile, keys: &ButtonInput<KeyCode>) -> bool {
        use KeyCode::*;
        let kind = if keys.any_pressed([ControlLeft, ControlRight, AltLeft, AltRight]) { 3 } else if keys.any_pressed([ShiftLeft, ShiftRight]) { 2 } else { 1 };
        self.rebound_to(key, kind, profile).is_some()
    }

    /// Recover hand-edited and older files while preserving unrelated custom bindings.
    pub fn restore_conflicting_defaults(&mut self) -> Vec<String> {
        let defaults = Self::default();
        let mut warnings = Vec::new();
        while let Some((action, other, message)) = self.conflict() {
            let reset = if self.keys(action) != defaults.keys(action) { action } else {
                other.expect("default bindings have no conflicts")
            };
            self.keys.insert(reset, defaults.keys(reset).to_vec());
            warnings.push(format!("{message}. Restored the default for {}", reset.name()));
        }
        warnings
    }

    /// `action = Key, Key` lines.
    pub fn to_text(&self) -> String {
        let mut s = String::new();
        for (a, ks) in self.keys.iter().filter(|(_, ks)| !ks.is_empty()) {
            let ks: Vec<String> = ks.iter().map(|k| format!("{k:?}")).collect();
            s += &format!("{} = {}\n", a.name(), ks.join(", "));
        }
        s += &format!("{SHIFT_QUEUES_SETTING} = {}\n", self.shift_queues);
        s
    }

    /// Defaults overridden by whatever `text` binds; unknown keys and actions are skipped.
    pub fn from_text(text: &str) -> KeyBindings {
        let mut b = KeyBindings::default();
        for line in text.lines() {
            if let Some((name, keys)) = line.split_once('=') {
                if let Some(a) = Action::from_name(name.trim()) {
                    let _ = b.bind_from_text(a, keys);
                } else if name.trim() == SHIFT_QUEUES_SETTING
                    && let Some(on) = parse_flag(keys)
                {
                    b.shift_queues = on;
                }
            }
        }
        b
    }

    /// Bind `a` to the keys of a `Key, Key` list. Keys the list names that are not
    /// bindable are reported in the error and skipped; a list with no bindable key
    /// leaves the binding as it was.
    pub fn bind_from_text(&mut self, a: Action, keys: &str) -> Result<(), String> {
        let mut ok = Vec::new();
        let mut bad = Vec::new();
        for k in keys.split(',').map(str::trim).filter(|k| !k.is_empty()) {
            match parse_key(k) {
                Some(k) if !ok.contains(&k) => ok.push(k),
                Some(_) => {}
                None => bad.push(k),
            }
        }
        if !ok.is_empty() {
            self.keys.insert(a, ok);
        }
        if !bad.is_empty() {
            Err(format!("{}: unknown key(s) '{}'", a.name(), bad.join(", ")))
        } else if keys.trim().is_empty() {
            Err(format!("{}: no key given", a.name()))
        } else {
            Ok(())
        }
    }
}

/// A settings flag: `true`/`on`/`yes`/`1` or `false`/`off`/`no`/`0`, any case.
pub fn parse_flag(v: &str) -> Option<bool> {
    match v.trim().to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" | "on" => Some(true),
        "false" | "0" | "no" | "off" => Some(false),
        _ => None,
    }
}

/// A key by its `Debug` name, for the keys worth binding.
fn parse_key(s: &str) -> Option<KeyCode> {
    use KeyCode::*;
    const CANDIDATES: &[KeyCode] = &[
        KeyA, KeyB, KeyC, KeyD, KeyE, KeyF, KeyG, KeyH, KeyI, KeyJ, KeyK, KeyL, KeyM, KeyN, KeyO, KeyP, KeyQ, KeyR,
        KeyS, KeyT, KeyU, KeyV, KeyW, KeyX, KeyY, KeyZ, Digit0, Digit1, Digit2, Digit3, Digit4, Digit5, Digit6,
        Digit7, Digit8, Digit9, F1, F2, F3, F4, F5, F6, F7, F8, F9, F10, F11, F12, ShiftLeft, ShiftRight,
        ControlLeft, ControlRight, AltLeft, AltRight, Space, Tab, Backquote, CapsLock, Home, End, Numpad0, Numpad1,
        Numpad2, Insert, Delete,
        Numpad3, Numpad4, Numpad5, Numpad6, Numpad7, Numpad8, Numpad9, Escape, Pause, BracketLeft, BracketRight,
    ];
    CANDIDATES.iter().copied().find(|k| format!("{k:?}") == s)
}

/// The keys that press an item of the selected producers this frame (`ui::hud::build_hotkeys`, which
/// sets it before every `Update`). STA64's own fixed keys (formations, selection, groups, the camera, the strategic
/// icons, the build page, F7 to F11) yield to
/// it; a key the player bound under Controls is never in it.
#[derive(Resource, Default, Debug, Clone, PartialEq)]
pub struct BuildKeys(pub Vec<KeyCode>);

impl BuildKeys {
    /// Whether one of `action`'s keys presses an item this frame.
    pub fn take(&self, action: Action, bindings: &KeyBindings, profile: sta_content::Profile) -> bool {
        !self.0.is_empty() && bindings.effective_keys(action, profile).iter().any(|key| self.0.contains(key))
    }
}

/// STA64's own fixed keys (F7 to F11, the camera's reset, the strategic icons'), which yield to a selected producer's items ([`BuildKeys`]).
#[derive(bevy::ecs::system::SystemParam)]
pub struct FunctionKeys<'w> {
    keys: Option<Res<'w, ButtonInput<KeyCode>>>,
    build: Option<Res<'w, BuildKeys>>,
}

impl FunctionKeys<'_> {
    pub fn just_pressed(&self, key: KeyCode) -> bool {
        self.keys.as_ref().is_some_and(|keys| keys.just_pressed(key)) && !self.build.as_ref().is_some_and(|build| build.0.contains(&key))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn match_defaults_leave_each_shortcut_a_single_owner() {
        assert_eq!(KeyBindings::default().conflict(), None);
        let mut bindings = KeyBindings::default();
        bindings.rebind(Action::Stop, KeyCode::KeyS);
        bindings.rebind(Action::Repair, KeyCode::KeyS);
        assert!(matches!(bindings.conflict(), Some((Action::Repair, Some(Action::Stop), _))));
        bindings.rebind(Action::Repair, KeyCode::F7);
        assert!(matches!(bindings.conflict(), Some((Action::Repair, None, _))));
    }

    /// Space or S given to another action leaves Stop with the other one; both given away is a conflict.
    #[test]
    fn stop_gives_up_one_default_key_but_not_both() {
        for (given, left) in [(KeyCode::Space, KeyCode::KeyS), (KeyCode::KeyS, KeyCode::Space)] {
            let mut bindings = KeyBindings::default();
            bindings.rebind(Action::SelectType, given);
            assert_eq!(bindings.conflict(), None, "{given:?}");
            assert!(!bindings.rebound(Action::Stop));
            for profile in PROFILES {
                assert_eq!(bindings.game_keys(Action::Stop, profile), [left], "{profile:?}");
            }
            bindings.rebind(Action::BuildMenu, left);
            assert!(bindings.conflict().is_some_and(|(a, b, _)| a == Action::Stop || b == Some(Action::Stop)), "{given:?}");
        }
        assert_eq!(KeyBindings::default().game_keys(Action::Stop, Profile::Sta1Classic), [KeyCode::KeyS, KeyCode::Space]);
    }

    /// The next ship is on W in Roots alone (read from data).
    #[test]
    fn the_next_ship_key_per_game() {
        for profile in PROFILES {
            let key = match profile {
                Profile::Fo4 => KeyCode::KeyW,
                Profile::Sta1Classic => KeyCode::KeyN,
                Profile::Native | Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 => KeyCode::BracketLeft,
            };
            assert_eq!(KeyBindings::default().game_keys(Action::SelectNextShip, profile), [key], "{profile:?}");
        }
    }

    #[test]
    fn legacy_settings_conflicts_release_the_order_keys() {
        let mut bindings = KeyBindings::from_text("point_defence = KeyP\nselect_type = KeyT\nstop = KeyJ\n");
        assert_eq!(bindings.restore_conflicting_defaults().len(), 2);
        assert_eq!(bindings.keys(Action::PointDefence), [KeyCode::KeyO]);
        assert_eq!(bindings.keys(Action::SelectType), [KeyCode::KeyY]);
        assert_eq!(bindings.keys(Action::Stop), [KeyCode::KeyJ]);
    }

    #[test]
    fn stand_down_and_stop_own_distinct_chords_in_armada_one() {
        let bindings = KeyBindings::default();
        let mut keys = ButtonInput::default();
        keys.press(KeyCode::KeyS);
        assert!(bindings.game_just_pressed(Action::Stop, Profile::Sta1Classic, &keys));
        assert!(!bindings.game_just_pressed(Action::StandDown, Profile::Sta1Classic, &keys));
        keys.press(KeyCode::ShiftLeft);
        assert!(!bindings.game_just_pressed(Action::Stop, Profile::Sta1Classic, &keys));
        assert!(bindings.game_just_pressed(Action::StandDown, Profile::Sta1Classic, &keys));
        assert!(!bindings.game_just_pressed(Action::StandDown, Profile::Sta2Classic, &keys));
    }

    #[test]
    fn stock_repair_and_priority_repair_use_distinct_chords() {
        let bindings = KeyBindings::default();
        let mut keys = ButtonInput::default();
        keys.press(KeyCode::KeyR);
        assert!(bindings.game_just_pressed(Action::Repair, Profile::Sta2Classic, &keys));
        assert!(!bindings.game_just_pressed(Action::PriorityRepair, Profile::Sta2Classic, &keys));
        keys.press(KeyCode::ShiftLeft);
        assert!(!bindings.game_just_pressed(Action::Repair, Profile::Sta2Classic, &keys));
        assert!(bindings.game_just_pressed(Action::PriorityRepair, Profile::Sta2Classic, &keys));
        keys = ButtonInput::default();
        keys.press(KeyCode::KeyX);
        assert!(bindings.game_just_pressed(Action::PriorityRepair, Profile::Fo4, &keys));
        assert!(bindings.game_just_pressed(Action::PriorityRepair, Profile::FleetOps4, &keys));
        keys = ButtonInput::default();
        keys.press(KeyCode::AltLeft);
        keys.press(KeyCode::KeyG);
        assert!(!bindings.game_just_pressed(Action::Guard, Profile::Sta2Classic, &keys));
    }

    #[test]
    fn the_recrew_key_follows_each_games_input_map_and_shares_its_key_only_with_table_commands() {
        let bindings = KeyBindings::default();
        let mut keys = ButtonInput::default();
        keys.press(KeyCode::KeyR);
        for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4] {
            assert!(bindings.game_just_pressed(Action::Recrew, profile, &keys), "{profile:?}");
            assert!(bindings.game_just_pressed(Action::Repair, profile, &keys), "{profile:?}: one key, two commands");
        }
        assert!(!bindings.game_just_pressed(Action::Recrew, Profile::Fo4, &keys));
        assert!(!bindings.game_just_pressed(Action::Recrew, Profile::Sta1Classic, &keys), "no command hotkey table");
        keys = ButtonInput::default();
        keys.press(KeyCode::KeyQ);
        assert!(bindings.game_just_pressed(Action::Recrew, Profile::Fo4, &keys));
        assert_eq!(bindings.conflict(), None, "repair and recrew share a key by default");
        assert_eq!(Action::from_name("recrew"), Some(Action::Recrew));

        let mut select = KeyBindings::default();
        select.rebind(Action::SelectType, KeyCode::KeyQ);
        assert!(matches!(select.conflict(), Some((Action::Recrew, Some(Action::SelectType), _)) | Some((Action::SelectType, Some(Action::Recrew), _))),
            "{:?}", select.conflict());
        let mut reserved = KeyBindings::default();
        reserved.rebind(Action::Recrew, KeyCode::Tab);
        assert!(matches!(reserved.conflict(), Some((Action::Recrew, None, _))));
        let mut free = KeyBindings::default();
        free.rebind(Action::SelectType, KeyCode::KeyH);
        assert_eq!(free.conflict(), None, "H has no fixed use, so a command may take it");
        let mut guard = KeyBindings::default();
        guard.rebind(Action::Recrew, KeyCode::KeyG);
        assert!(!matches!(guard.conflict(), Some((Action::Recrew, Some(Action::Guard), _)) | Some((Action::Guard, Some(Action::Recrew), _))),
            "two table commands may share a key");
    }

    #[test]
    fn text_round_trips_and_overrides_defaults() {
        let mut b = KeyBindings::default();
        b.rebind(Action::SelectType, KeyCode::KeyL);
        assert_eq!(KeyBindings::from_text(&b.to_text()), b);
        let partial = KeyBindings::from_text("select_type = KeyZ\nbogus = KeyA\n");
        assert_eq!(partial.keys(Action::SelectType), [KeyCode::KeyZ]);
        assert_eq!(partial.keys(Action::Group(0)), [KeyCode::Digit1]);
    }

    /// UI-34: the in-game menu opens on Esc (the stock `mainMenu` binding) and the binding
    /// survives the settings file, which an older file without the line leaves at the default.
    #[test]
    fn the_game_menu_is_bound_to_escape_and_rebindable() {
        let mut b = KeyBindings::default();
        assert_eq!(b.keys(Action::GameMenu), [KeyCode::Escape]);
        assert_eq!(KeyBindings::from_text(&b.to_text()).keys(Action::GameMenu), [KeyCode::Escape]);
        assert_eq!(KeyBindings::from_text("stop = KeyS\n").keys(Action::GameMenu), [KeyCode::Escape]);
        b.rebind(Action::GameMenu, KeyCode::F9);
        assert_eq!(KeyBindings::from_text(&b.to_text()).keys(Action::GameMenu), [KeyCode::F9]);
    }

    #[test]
    fn reveal_actions_keep_defaults_and_round_trip_rebindings() {
        let mut b = KeyBindings::default();
        assert_eq!(b.keys(Action::RevealModifier), [KeyCode::AltLeft, KeyCode::AltRight]);
        assert_eq!(b.keys(Action::RevealFog), [KeyCode::KeyF]);
        assert_eq!(b.keys(Action::RevealShroud), [KeyCode::KeyV]);
        assert_eq!(KeyBindings::from_text("stop = KeyS\n").keys(Action::RevealModifier), b.keys(Action::RevealModifier));
        b.rebind(Action::RevealModifier, KeyCode::ControlRight);
        b.rebind(Action::RevealFog, KeyCode::KeyG);
        b.rebind(Action::RevealShroud, KeyCode::KeyH);
        assert_eq!(KeyBindings::from_text(&b.to_text()), b);
        assert_eq!(Action::from_name("reveal_modifier"), Some(Action::RevealModifier));
        assert_eq!(Action::from_name("reveal_fog"), Some(Action::RevealFog));
        assert_eq!(Action::from_name("reveal_shroud"), Some(Action::RevealShroud));
    }

    #[test]
    fn point_defence_defaults_and_rebinding_survive_settings_text() {
        let mut b = KeyBindings::default();
        assert_eq!(b.keys(Action::PointDefence), [KeyCode::KeyO]);
        assert_eq!(KeyBindings::from_text("stop = KeyS\n").keys(Action::PointDefence), [KeyCode::KeyO]);
        b.rebind(Action::PointDefence, KeyCode::KeyJ);
        assert_eq!(KeyBindings::from_text(&b.to_text()).keys(Action::PointDefence), [KeyCode::KeyJ]);
    }

    #[test]
    fn toggle_tactical_defaults_and_rebinding_survive_settings_text() {
        let mut b = KeyBindings::default();
        assert_eq!(b.keys(Action::ToggleTactical), [KeyCode::CapsLock]);
        assert_eq!(Action::from_name("toggle_tactical"), Some(Action::ToggleTactical));
        assert_eq!(
            KeyBindings::from_text("stop = KeyS\n").keys(Action::ToggleTactical),
            [KeyCode::CapsLock]
        );
        assert_eq!(
            KeyBindings::from_text("toggle_tactical = CapsLock\n")
                .keys(Action::ToggleTactical),
            [KeyCode::CapsLock]
        );
        b.rebind(Action::ToggleTactical, KeyCode::KeyZ);
        assert_eq!(KeyBindings::from_text(&b.to_text()), b);
    }

    #[test]
    fn move_mode_modifier_defaults_and_rebinding_survive_settings_text() {
        let mut b = KeyBindings::default();
        assert_eq!(b.keys(Action::MoveModeModifier), [KeyCode::ControlLeft, KeyCode::ControlRight]);
        assert_eq!(Action::from_name("move_mode_modifier"), Some(Action::MoveModeModifier));
        assert_eq!(
            KeyBindings::from_text("stop = KeyS\n").keys(Action::MoveModeModifier),
            [KeyCode::ControlLeft, KeyCode::ControlRight]
        );
        b.rebind(Action::MoveModeModifier, KeyCode::KeyM);
        assert_eq!(KeyBindings::from_text(&b.to_text()).keys(Action::MoveModeModifier), [KeyCode::KeyM]);
    }

    #[test]
    fn the_build_menu_key_defaults_to_b_and_survives_settings_text() {
        let mut b = KeyBindings::default();
        assert_eq!(b.keys(Action::BuildMenu), [KeyCode::KeyB]);
        assert_eq!(Action::from_name("build_menu"), Some(Action::BuildMenu));
        let mut keys = ButtonInput::default();
        keys.press(KeyCode::KeyB);
        for profile in PROFILES {
            assert!(b.game_just_pressed(Action::BuildMenu, profile, &keys));
        }
        b.rebind(Action::BuildMenu, KeyCode::KeyL);
        assert_eq!(KeyBindings::from_text(&b.to_text()), b);
    }
}
