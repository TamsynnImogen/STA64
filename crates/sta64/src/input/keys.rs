//! Rebindable keys: named actions mapped to [`KeyCode`]s.
//!
//! Defaults follow Refit's `qol/README.md` (QOL-1, 4, 5): plain digit recalls,
//! Ctrl+digit replaces, Shift+digit adds, Alt+digit recalls and centres.
//!
//! Systems ask [`KeyBindings`] "is this action pressed" instead of naming a
//! key, so rebinding changes which key triggers the action. Control groups
//! (digits 1..9) and the Shift/Ctrl modifiers are bound the same way.
//!
//! Persistence is plain text, one `action = Key` line each (see
//! [`KeyBindings::to_text`] / [`KeyBindings::from_text`]). The lines are part of
//! STA64's settings file (`ui/settings.rs`, UI-29), which loads them at startup
//! and writes them after a rebind.
//! Orders read Stop and Formation from here too.

use std::collections::BTreeMap;

use bevy::prelude::*;
use sta_content::Profile;
use sta_sim::movement::{FORM_COLUMN, FORM_LINE, FORM_WEDGE};

/// A bindable action. The file names are the [`Action::name`]s.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Action {
    /// Held: clicks and group keys add to the selection or group.
    AddModifier,
    /// Held with a digit: assign the selection to that control group.
    GroupModifier,
    /// Held with a digit: select the group and centre the camera at once
    /// (stock's Shift+N, moved to Alt by QOL-4).
    CentreModifier,
    /// Select every own unit of the selected units' class.
    SelectType,
    /// Control group 1..=9 (index 0..=8).
    Group(u8),
    /// Stop the selected units.
    Stop,
    StandDown,
    Move,
    OrdersMenu,
    Repair,
    PriorityRepair,
    Attack,
    Guard,
    Patrol,
    Scout,
    Search,
    Transport,
    HeroTransport,
    Colonize,
    Decommission,
    /// Toggle the selected units' point defence (UI-31).
    PointDefence,
    /// Set the selection's formation: one of the `movement::FORM_*` kinds.
    Formation(u8),
    /// Held with `GroupModifier` (Ctrl): write a playtest capture folder (TOOL-14).
    Capture,
    /// Open the in-game menu (UI-34). The stock games bind `mainMenu` to Esc.
    GameMenu,
    /// Held with a reveal key to toggle a client-only visibility layer.
    RevealModifier,
    /// Toggle the fog of war while the reveal modifier is held.
    RevealFog,
    /// Toggle the shroud while the reveal modifier is held.
    RevealShroud,
    /// Pause or resume a single-player match (UI-48; the stock games bind
    /// `pauseGame` to the Pause key).
    PauseGame,
    /// `select_next_ship` (UI-32): on Roots every damaged combat ship on screen, elsewhere the
    /// next own ship. Stock A2 binds it to `[` and Roots to W.
    SelectNextShip,
    /// Held with the reveal modifier: cycle the map grid's mode (grid, grid with height bars, none). STA64's own
    /// binding (interim); Alt+G by default.
    GridToggle,
    /// Toggle the cinematic view (stock `Input.map` binds it to CapsLock).
    ToggleTactical,
    /// Held while giving a group move order to flip between formation and group move
    /// (ADR 0011 G4; `Input.map` binds `control` to Control in all four games).
    MoveModeModifier,
    /// Show or leave the build page (stock `toggle_build`, B in every game).
    BuildMenu,
    /// Recrew the selected stations. Only the Armada II family's command hotkey table gives it a command
    /// (`ui::hud::stock::toggles`); `Input.map` binds it to R, on Roots to Q.
    Recrew,
    /// Held: right-clicks lay the points of a move path instead of moving; letting go sends the path, one order
    /// per point, each after the one before (the originals' `enter_waypoint`, on Tab). Tab also cycles the strategic icons when no point was laid while it was held.
    EnterWaypoint,
    /// Held without a mouse button: the order point stays put and moving the mouse up or down raises or lowers
    /// it. Only while "Shift queues orders (legacy)" is on ([`KeyBindings::shift_queues`]); otherwise Shift
    /// ([`Action::AddModifier`]) lifts the point, as in Armada II. STA64's own binding: the backquote key.
    HeightModifier,
}

impl Action {
    pub const ALL: [Action; 46] = [
        Action::AddModifier,
        Action::GroupModifier,
        Action::CentreModifier,
        Action::SelectType,
        Action::Group(0),
        Action::Group(1),
        Action::Group(2),
        Action::Group(3),
        Action::Group(4),
        Action::Group(5),
        Action::Group(6),
        Action::Group(7),
        Action::Group(8),
        Action::Stop,
        Action::StandDown,
        Action::Formation(FORM_LINE),
        Action::Formation(FORM_COLUMN),
        Action::Formation(FORM_WEDGE),
        Action::Capture,
        Action::GameMenu,
        Action::RevealModifier,
        Action::RevealFog,
        Action::RevealShroud,
        Action::PauseGame,
        Action::SelectNextShip,
        Action::PointDefence,
        Action::GridToggle,
        Action::ToggleTactical,
        Action::MoveModeModifier,
        Action::Move,
        Action::OrdersMenu,
        Action::Repair,
        Action::PriorityRepair,
        Action::Attack,
        Action::Guard,
        Action::Patrol,
        Action::Scout,
        Action::Search,
        Action::Transport,
        Action::HeroTransport,
        Action::Colonize,
        Action::Decommission,
        Action::BuildMenu,
        Action::Recrew,
        Action::EnterWaypoint,
        Action::HeightModifier,
    ];

    pub fn name(self) -> String {
        match self {
            Action::AddModifier => "add_modifier".into(),
            Action::GroupModifier => "group_modifier".into(),
            Action::CentreModifier => "centre_modifier".into(),
            Action::SelectType => "select_type".into(),
            Action::Group(n) => format!("group{}", n + 1),
            Action::Stop => "stop".into(),
            Action::StandDown => "stand_down".into(),
            Action::Move => "move".into(),
            Action::OrdersMenu => "orders_menu".into(),
            Action::Repair => "repair".into(),
            Action::PriorityRepair => "priority_repair".into(),
            Action::Attack => "attack".into(),
            Action::Guard => "guard".into(),
            Action::Patrol => "patrol".into(),
            Action::Scout => "scout".into(),
            Action::Search => "search".into(),
            Action::Transport => "transport".into(),
            Action::HeroTransport => "hero_transport".into(),
            Action::Colonize => "colonize".into(),
            Action::Decommission => "decommission".into(),
            Action::PointDefence => "point_defence".into(),
            Action::Formation(FORM_LINE) => "formation_line".into(),
            Action::Formation(FORM_COLUMN) => "formation_column".into(),
            Action::Formation(_) => "formation_wedge".into(),
            Action::Capture => "capture".into(),
            Action::GameMenu => "game_menu".into(),
            Action::RevealModifier => "reveal_modifier".into(),
            Action::RevealFog => "reveal_fog".into(),
            Action::RevealShroud => "reveal_shroud".into(),
            Action::PauseGame => "pause_game".into(),
            Action::SelectNextShip => "select_next_ship".into(),
            Action::GridToggle => "grid_toggle".into(),
            Action::ToggleTactical => "toggle_tactical".into(),
            Action::MoveModeModifier => "move_mode_modifier".into(),
            Action::BuildMenu => "build_menu".into(),
            Action::Recrew => "recrew".into(),
            Action::EnterWaypoint => "enter_waypoint".into(),
            Action::HeightModifier => "height_modifier".into(),
        }
    }

    /// Whether an Armada II family palette with a command hotkey table gives this action's command
    /// (`ui::hud::stock::toggles`).
    pub fn command_table(self) -> bool {
        matches!(self, Action::Transport | Action::Attack | Action::Guard | Action::Patrol | Action::Repair
            | Action::PriorityRepair | Action::Scout | Action::Search | Action::Decommission | Action::Recrew)
    }

    pub fn from_name(s: &str) -> Option<Action> {
        Action::ALL.into_iter().find(|a| a.name() == s)
    }
}

/// Action to keys. An action fires on any of its keys.
#[derive(Resource, Debug, Clone, PartialEq)]
pub struct KeyBindings {
    keys: BTreeMap<Action, Vec<KeyCode>>,
    /// "Shift queues orders (legacy)": the add modifier (Shift) queues a move, as STA64 did before, and the
    /// order point's height gesture moves to [`Action::HeightModifier`]. Off by default: in Armada II Shift lifts
    /// the order point and moves are queued with [`Action::EnterWaypoint`] (read from the executable, static).
    pub shift_queues: bool,
}

/// The settings line of [`KeyBindings::shift_queues`].
pub const SHIFT_QUEUES_SETTING: &str = "shift_queues_orders";

pub(crate) fn plain_modifiers(keys: &ButtonInput<KeyCode>) -> bool {
    !keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight, KeyCode::ControlLeft, KeyCode::ControlRight,
        KeyCode::AltLeft, KeyCode::AltRight, KeyCode::SuperLeft, KeyCode::SuperRight])
}

const DIGITS: [KeyCode; 9] = [
    KeyCode::Digit1,
    KeyCode::Digit2,
    KeyCode::Digit3,
    KeyCode::Digit4,
    KeyCode::Digit5,
    KeyCode::Digit6,
    KeyCode::Digit7,
    KeyCode::Digit8,
    KeyCode::Digit9,
];

const PROFILES: [Profile; 6] = [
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
        KeyBindings { keys: m, shift_queues: false }
    }
}

#[allow(dead_code)] // rebind: the options screen (UI-20) calls it
impl KeyBindings {
    pub fn keys(&self, a: Action) -> &[KeyCode] {
        self.keys.get(&a).map_or(&[], |v| v.as_slice())
    }

    /// Replace all keys of `a` with `key`.
    pub fn rebind(&mut self, a: Action, key: KeyCode) {
        self.keys.insert(a, vec![key]);
    }

    /// The action whose key, held without a mouse button, lifts the order point: Shift (the add modifier), as
    /// in Armada II, or the height modifier while Shift queues orders.
    pub fn height_action(&self) -> Action {
        if self.shift_queues { Action::HeightModifier } else { Action::AddModifier }
    }

    pub fn pressed(&self, a: Action, keys: &ButtonInput<KeyCode>) -> bool {
        self.keys(a).iter().any(|k| keys.pressed(*k))
    }

    pub fn just_pressed(&self, a: Action, keys: &ButtonInput<KeyCode>) -> bool {
        self.keys(a).iter().any(|k| keys.just_pressed(*k))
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
            (SelectNextShip, Sta1Classic, [BracketLeft]) => &[KeyN],
            (SelectNextShip, Fo4 | FleetOps4, [BracketLeft]) => &[KeyW],
            (ToggleTactical, Sta1Classic, [CapsLock]) => &[KeyZ],
            _ => keys,
        }
    }

    pub fn game_just_pressed(&self, action: Action, profile: Profile, keys: &ButtonInput<KeyCode>) -> bool {
        let blocked_by_modifier = [Action::GroupModifier, Action::CentreModifier, Action::RevealModifier, Action::MoveModeModifier]
            .into_iter().any(|modifier| self.pressed(modifier, keys));
        !blocked_by_modifier
            && keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]) == needs_shift(action, profile)
            && !keys.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight, KeyCode::AltLeft, KeyCode::AltRight, KeyCode::SuperLeft, KeyCode::SuperRight])
            && self.game_keys(action, profile).iter().any(|key| keys.just_pressed(*key))
    }

    /// Check the effective bindings in each profile because settings are shared across installs.
    pub fn conflict(&self) -> Option<(Action, Option<Action>, String)> {
        use Action::*;
        use KeyCode::*;
        for profile in PROFILES {
            let mut used = BTreeMap::new();
            for action in Action::ALL {
                let chord = match action {
                    Group(_) => 0, // Group digits can fire with held modifiers.
                    Capture | RevealFog | RevealShroud | GridToggle => 3,
                    _ if MODIFIERS.contains(&action) => 0,
                    _ if needs_shift(action, profile) => 2,
                    _ => 1,
                };
                for &key in self.game_keys(action, profile) {
                    let modifier = match action {
                        Capture => self.keys(GroupModifier),
                        RevealFog | RevealShroud | GridToggle => self.keys(RevealModifier),
                        _ => &[],
                    };
                    // Tab is the strategic icons' key; the waypoint key shares it (the icons cycle only when no
                    // point was laid while it was held).
                    let reserved = matches!(key, ArrowUp | ArrowDown | ArrowLeft | ArrowRight | Home | KeyH | F7 | F8 | F9 | F10 | F11)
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
        for (a, ks) in &self.keys {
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
#[allow(dead_code)]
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn match_defaults_leave_each_shortcut_a_single_owner() {
        assert_eq!(KeyBindings::default().conflict(), None);
        let mut bindings = KeyBindings::default();
        bindings.rebind(Action::Repair, KeyCode::KeyS);
        assert!(matches!(bindings.conflict(), Some((Action::Repair, Some(Action::Stop), _))));
        bindings.rebind(Action::Repair, KeyCode::F7);
        assert!(matches!(bindings.conflict(), Some((Action::Repair, None, _))));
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
