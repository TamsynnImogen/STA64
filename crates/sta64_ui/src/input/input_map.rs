//! The install's input map: named controls, each pressed by one or more key chords.
//!
//! The Armada II family (stock Armada II, Fleet Operations 3.x, Fleet Operations 4, Roots) reads it once at start
//! from the input map file in the engine's working directory, which is the installed data directory (read from the
//! executable, static; the Roots engine and the Fleet Operations hooks leave the reader as it is). STA64 reads it
//! through the mounted file system, so a mod layer's copy wins over the install's (ADR 0004 D2, D6).
//!
//! STA64 uses it for the command hotkey table (`ui::hud::stock::toggles`): a table pair's label is looked up among
//! the map's controls, case ignored; a label the map lacks is never pressed (read from the executable, static). Its
//! special-weapon controls, whose label is a fixed prefix and a weapon's file name, are the special-weapon hotkeys
//! (`ui::hud::special_hotkeys`), and its build controls, a second prefix and an item's ODF name, are the build keys
//! (`ui::hud::build_hotkeys`).
//!
//! The format, as the original reads it (read from the executable, static):
//! - `#` starts a comment to the end of the line; blank lines are skipped.
//! - A block starts with a line whose first word is the control's label (`label {`) and holds up to eight lines
//!   `+ device key` or `- device key`, up to a line that starts with `}`. A `+` key must be down and a `-` key up for
//!   the chord to hold.
//! - Labels, device names and key names compare with case ignored. A label given in two blocks keeps both chords,
//!   either of which presses it.
//! - A line whose device or key is unknown adds no condition; when the block's last line is such a line, the
//!   whole block gives no chord.
//! - A key word that starts with a digit is read as a number: the place of the key in the device's fixed table
//!   (read from the executable, static). A place past the table's end stands for no key in STA64 (the original
//!   reads past its table there).
//! - A mouse line (`+ mouse LeftBtn`) is tested the way a key line is: the button must be down (`+`) or up (`-`)
//!   (read from the executable, static). The position and speed channels are no key of a chord: a line naming one
//!   adds no condition, as an unknown key does (read from the executable, static). A double-click channel
//!   (`LeftBtnDblClk` and the other two) is a button of the mouse's table like the plain ones (read from the
//!   executable, static); STA64 holds it from a button press that comes within its own double-click window of the
//!   same button's previous press until that button is released ([`DoubleClicks`]). INTERIM: the original's window
//!   and how long its double-click bit stays set are not traced.
//! - The engine's own held controls ([`HELD_CONTROLS`]: camera, zoom, scroll, the three modifiers, the mouse holds,
//!   waypoint entry and the two save keys) are pressed on every frame their chord holds. Every other control, so
//!   every one the map adds (the command hotkey labels, the special-weapon labels), is pressed on the frame its chord
//!   becomes true, not while it holds (read from the executable, static). [`Control::fires`] gives either.

use bevy::prelude::*;

use crate::shared::keys::{Action, KeyBindings, PROFILES};

/// The input map's file name, opened from the engine's working directory (fixed path; read from the executable,
/// static; Armada II family).
pub const INPUT_MAP_FILE: &str = "input.map";

/// The most lines one chord takes (read from the executable, static).
const CHORD_LINES: usize = 8;

/// The engine's built-in controls that are pressed while their chord holds, not only on the frame it becomes true
/// (lookup names of the original's control table, compared with case ignored; read from the executable, static).
pub const HELD_CONTROLS: [&str; 22] = [
    "camera_rotate_plus", "camera_rotate_minus", "camera_rotate_reset", "zoom_factor_plus", "zoom_factor_minus",
    "zoom_factor_reset", "scroll_right", "scroll_left", "scroll_up", "scroll_down", "control", "shift", "alt",
    "left_hold", "middle_hold", "right_hold", "left_double_hold", "middle_double_hold", "right_double_hold",
    "enter_waypoint", "chapter_save", "multiplayer_save",
];

/// One chord line: the keys, mouse buttons or mouse double clicks (by their button) that stand for its key name, and
/// whether they must be down (`+`) or up (`-`). A line with none is a key or channel STA64 has no input for: never
/// down.
#[derive(Clone, Debug, PartialEq)]
pub struct ChordLine {
    pub down: bool,
    pub keys: &'static [KeyCode],
    pub buttons: &'static [MouseButton],
    pub doubles: &'static [MouseButton],
}

/// The mouse buttons that have a double-click channel, in the order of the mouse's table.
const DOUBLE_BUTTONS: [MouseButton; 3] = [MouseButton::Left, MouseButton::Middle, MouseButton::Right];

/// The mouse's double-click channels: whether each button's current press is the second of a double click, this
/// frame and the frame before. STA64's reading (INTERIM, the original's rule is not traced): a press of a button
/// within [`crate::input::select::DOUBLE`] seconds of that button's previous press is a double click, held until the
/// button is released; the press after a double click starts a new pair.
#[derive(Resource, Default, Debug, Clone, PartialEq)]
pub struct DoubleClicks {
    /// Each button's last press that did not end a double click, in seconds.
    last: [Option<f64>; 3],
    now: [bool; 3],
    before: [bool; 3],
}

impl DoubleClicks {
    /// Step to this frame's buttons, at `now` seconds of real time.
    pub fn update(&mut self, mouse: &ButtonInput<MouseButton>, now: f64) {
        self.before = self.now;
        for (place, button) in DOUBLE_BUTTONS.into_iter().enumerate() {
            if mouse.just_pressed(button) {
                let double = self.last[place].is_some_and(|last| now - last <= super::select::DOUBLE);
                self.now[place] = double;
                self.last[place] = if double { None } else { Some(now) };
            }
            if !mouse.pressed(button) {
                self.now[place] = false;
            }
        }
    }

    fn place(button: MouseButton) -> Option<usize> {
        DOUBLE_BUTTONS.iter().position(|&b| b == button)
    }

    /// Whether `button`'s double-click channel is down this frame.
    pub fn down(&self, button: MouseButton) -> bool {
        Self::place(button).is_some_and(|place| self.now[place])
    }

    /// Whether `button`'s double-click channel was down the frame before.
    pub fn was_down(&self, button: MouseButton) -> bool {
        Self::place(button).is_some_and(|place| self.before[place])
    }
}

/// Step [`DoubleClicks`] once a frame, after the input systems.
pub fn track_double_clicks(mouse: Option<Res<ButtonInput<MouseButton>>>, time: Res<Time<Real>>, mut doubles: ResMut<DoubleClicks>) {
    if let Some(mouse) = mouse {
        doubles.update(&mouse, time.elapsed_secs_f64());
    }
}

/// One control of the map: its label as first written and every chord that presses it.
#[derive(Clone, Debug, PartialEq)]
pub struct Control {
    pub label: String,
    pub chords: Vec<Vec<ChordLine>>,
}

/// The controls of an input map, in file order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct InputMap {
    controls: Vec<Control>,
}

/// A key and button state to test chords against: whether a key, a mouse button or a button's double click is down.
pub trait KeyState {
    fn down(&self, key: KeyCode) -> bool;
    fn button_down(&self, button: MouseButton) -> bool;
    fn double_down(&self, button: MouseButton) -> bool;
}

/// The keys, buttons and double clicks down this frame.
pub struct Now<'a>(pub &'a ButtonInput<KeyCode>, pub &'a ButtonInput<MouseButton>, pub &'a DoubleClicks);

/// The keys, buttons and double clicks that were down the frame before.
pub struct Before<'a>(pub &'a ButtonInput<KeyCode>, pub &'a ButtonInput<MouseButton>, pub &'a DoubleClicks);

impl KeyState for Now<'_> {
    fn down(&self, key: KeyCode) -> bool {
        self.0.pressed(key)
    }

    fn button_down(&self, button: MouseButton) -> bool {
        self.1.pressed(button)
    }

    fn double_down(&self, button: MouseButton) -> bool {
        self.2.down(button)
    }
}

impl KeyState for Before<'_> {
    fn down(&self, key: KeyCode) -> bool {
        self.0.just_released(key) || (self.0.pressed(key) && !self.0.just_pressed(key))
    }

    fn button_down(&self, button: MouseButton) -> bool {
        self.1.just_released(button) || (self.1.pressed(button) && !self.1.just_pressed(button))
    }

    fn double_down(&self, button: MouseButton) -> bool {
        self.2.was_down(button)
    }
}

/// Whether every line of `chord` holds. A chord with no lines always holds, so it never becomes true.
pub fn holds(chord: &[ChordLine], keys: &impl KeyState) -> bool {
    chord.iter().all(|line| (line.keys.iter().any(|&key| keys.down(key))
        || line.buttons.iter().any(|&button| keys.button_down(button))
        || line.doubles.iter().any(|&button| keys.double_down(button))) == line.down)
}

impl ChordLine {
    /// The line's key as a `KeyCode` name (either side's modifier without its side), or its mouse button.
    fn name(&self) -> String {
        match (self.keys, self.buttons, self.doubles) {
            (&[key], ..) => format!("{key:?}"),
            (&[key, ..], ..) => format!("{key:?}").trim_end_matches("Left").to_owned(),
            (_, &[button, ..], _) => format!("Mouse{button:?}"),
            (_, _, &[button, ..]) => format!("Mouse{button:?}Double"),
            _ => String::new(),
        }
    }
}

impl Control {
    /// Whether STA64 has the inputs of one of the control's chords.
    pub fn usable(&self) -> bool {
        self.chords.iter().any(|chord| usable(chord))
    }

    /// Whether one of the control's chords became true this frame.
    pub fn just_pressed(&self, keys: &ButtonInput<KeyCode>, mouse: &ButtonInput<MouseButton>, doubles: &DoubleClicks) -> bool {
        self.pressed_chords(keys, mouse, doubles).next().is_some()
    }

    /// The control's chords that became true this frame.
    pub fn pressed_chords<'a>(&'a self, keys: &'a ButtonInput<KeyCode>, mouse: &'a ButtonInput<MouseButton>, doubles: &'a DoubleClicks) -> impl Iterator<Item = &'a [ChordLine]> {
        self.chords.iter().map(Vec::as_slice)
            .filter(move |chord| holds(chord, &Now(keys, mouse, doubles)) && !holds(chord, &Before(keys, mouse, doubles)))
    }

    /// Whether the control is one of the engine's held controls ([`HELD_CONTROLS`]).
    pub fn held(&self) -> bool {
        HELD_CONTROLS.iter().any(|name| name.eq_ignore_ascii_case(&self.label))
    }

    /// Whether the control is pressed this frame: a held control while one of its chords holds, any other on the
    /// frame one becomes true. STA64's reading: a chord with no lines never presses a held control (it would hold
    /// for ever).
    pub fn fires(&self, keys: &ButtonInput<KeyCode>, mouse: &ButtonInput<MouseButton>, doubles: &DoubleClicks) -> bool {
        if self.held() {
            self.chords.iter().any(|chord| !chord.is_empty() && holds(chord, &Now(keys, mouse, doubles)))
        } else {
            self.just_pressed(keys, mouse, doubles)
        }
    }
}

/// The input map's special-weapon controls (Armada II family; `ui::hud::special_hotkeys`), kept by the HUD while a
/// match has them. The originals give such a control's key only the control; STA64's own fixed keys (the formation
/// keys, the order height key) yield to it on the keys it claims.
#[derive(Resource, Default, Debug, Clone, PartialEq)]
pub struct SpecialControls(pub Vec<Control>);

/// The input map's controls that press the palette's stop command (Armada II family; `ui::hud::stock::toggles`), kept
/// by the HUD while a match has them; only those STA64 can press ([`Control::usable`]). While there is one and the
/// player has not rebound the stop key, these keys give the stop; else STA64's own stop keys give the same command
/// (`ui::hud::press`).
#[derive(Resource, Default, Debug, Clone, PartialEq)]
pub struct StopControls(pub Vec<Control>);

impl StopControls {
    /// Whether the map's controls give the stop instead of STA64's own stop keys: a player's rebinding wins.
    pub fn give_stop(&self, bindings: &KeyBindings) -> bool {
        !self.0.is_empty() && !bindings.rebound(Action::Stop)
    }

    /// The key of the first chord when it is that one key alone, as a button's text shows it.
    pub fn plain_key(&self) -> Option<KeyCode> {
        let mut down = usable_chords(&self.0).next()?.iter().filter(|line| line.down);
        match (down.next()?.keys, down.next()) {
            (&[key], None) => Some(key),
            _ => None,
        }
    }
}

/// The input map's controls that press the palette's other order commands which have an action of STA64's own, by that
/// action (Armada II family; `ui::hud::stock::toggles`), kept by the HUD while a match has them. While the player has
/// not rebound the action, these keys give the order.
#[derive(Resource, Default, Debug, Clone, PartialEq)]
pub struct OrderControls(pub Vec<(Action, Vec<Control>)>);

/// What the install's input map presses in a match, for the Controls page.
#[derive(Default, Debug, Clone, PartialEq)]
pub struct MapControls {
    pub stop: StopControls,
    pub orders: OrderControls,
    pub specials: SpecialControls,
    /// The controls of STA64's other actions (`input::map_keys`).
    pub file: super::map_keys::FileControls,
}

impl MapControls {
    fn orders(&self) -> impl Iterator<Item = (Action, &[Control])> {
        std::iter::once((Action::Stop, &self.stop.0[..])).chain(self.orders.0.iter().map(|(action, controls)| (*action, &controls[..])))
    }

    /// The map's chords for `action` as the Controls page writes keys, `None` where the map gives it none.
    pub fn text(&self, action: Action) -> Option<String> {
        self.orders().chain(self.file.0.iter().map(|(a, controls)| (*a, &controls[..])))
            .find(|&(a, controls)| a == action && !controls.is_empty()).and_then(|(_, controls)| chords_text(controls))
    }

    /// A key the player gave another action that the map gives an order the player has not rebound. The map's own
    /// overlaps with STA64's default keys are no conflict: the originals share keys the same way, and the player could
    /// not resolve them here. Two commands of the palette may share a key ([`Action::command_table`]).
    pub fn conflict(&self, bindings: &KeyBindings) -> Option<String> {
        self.orders().filter(|&(order, _)| !bindings.rebound(order)).find_map(|(order, controls)| {
            let (key, action) = rebound_onto(controls, bindings).find(|(_, action)| !(action.command_table() && order.command_table()))?;
            Some(format!("{key:?} is shared by {} and {} in the install's input map", action.name(), order.name()))
        })
    }

    /// A key the player gave an action that also fires a special weapon through the map. No conflict: a weapon's key acts
    /// only while a selected craft carries the weapon, but the player should know.
    pub fn special_on_a_rebound_key(&self, bindings: &KeyBindings) -> Option<String> {
        self.specials.0.iter().find_map(|control| {
            let (key, action) = rebound_onto(std::slice::from_ref(control), bindings).next()?;
            Some(format!("{key:?} ({}) also fires the special weapon of {} in the install's input map", action.name(), control.label))
        })
    }
}

/// The keys of `controls` the player gave an action, each with that action.
fn rebound_onto<'a>(controls: &'a [Control], bindings: &'a KeyBindings) -> impl Iterator<Item = (KeyCode, Action)> + 'a {
    chord_keys(controls).filter_map(move |(key, shift, other)| {
        let kind = if other { 3 } else if shift { 2 } else { 1 };
        PROFILES.into_iter().filter(|&profile| super::rules::palette_commands(profile))
            .find_map(|profile| bindings.rebound_to(key, kind, profile)).map(|action| (key, action))
    })
}

fn usable_chords(controls: &[Control]) -> impl Iterator<Item = &Vec<ChordLine>> {
    controls.iter().flat_map(|control| &control.chords).filter(|chord| usable(chord))
}

/// The chords of `controls` as the Controls page writes keys (`KeyN`, `Shift+KeyN`, `MouseMiddle`), modifiers first,
/// `None` without one. The keys that must be up are not named.
pub fn chords_text(controls: &[Control]) -> Option<String> {
    let chords: Vec<_> = usable_chords(controls).map(|chord| {
        let (modifiers, rest): (Vec<_>, Vec<_>) = chord.iter().filter(|line| line.down)
            .partition(|line| line.keys.iter().any(|key| MODIFIER_KEYS.contains(key)));
        modifiers.into_iter().chain(rest).map(ChordLine::name).collect::<Vec<_>>().join("+")
    }).collect();
    (!chords.is_empty()).then(|| chords.join(", "))
}

/// The plain keys of the chords, each with the modifiers its chord asks for: (key, Shift, Ctrl or Alt).
fn chord_keys(controls: &[Control]) -> impl Iterator<Item = (KeyCode, bool, bool)> {
    usable_chords(controls).flat_map(|chord| {
        let held = |keys: &[KeyCode]| chord.iter().any(|line| line.down && line.keys.iter().any(|key| keys.contains(key)));
        let (shift, other) = (held(&MODIFIER_KEYS[..2]), held(&MODIFIER_KEYS[2..]));
        plain_keys(chord).map(move |key| (key, shift, other))
    })
}

/// Whether STA64 can press `chord`: a key or button must be down, and every one that must be is an input it has.
fn usable(chord: &[ChordLine]) -> bool {
    let mut down = chord.iter().filter(|line| line.down).peekable();
    down.peek().is_some() && down.all(|line| !(line.keys.is_empty() && line.buttons.is_empty() && line.doubles.is_empty()))
}

/// The keys `chord` needs down, without the modifiers.
pub fn plain_keys(chord: &[ChordLine]) -> impl Iterator<Item = KeyCode> + '_ {
    chord.iter().filter(|line| line.down).flat_map(|line| line.keys).copied().filter(|key| !MODIFIER_KEYS.contains(key))
}

/// The modifier keys, which a chord never claims from STA64's own keys.
const MODIFIER_KEYS: [KeyCode; 6] =
    [KeyCode::ShiftLeft, KeyCode::ShiftRight, KeyCode::ControlLeft, KeyCode::ControlRight, KeyCode::AltLeft, KeyCode::AltRight];

impl SpecialControls {
    /// Whether `key` is a `+` key (not a modifier) of a chord that became true this frame.
    pub fn takes_press(&self, key: KeyCode, keys: &ButtonInput<KeyCode>, mouse: &ButtonInput<MouseButton>, doubles: &DoubleClicks) -> bool {
        self.claims(key, |chord| holds(chord, &Now(keys, mouse, doubles)) && !holds(chord, &Before(keys, mouse, doubles)))
    }

    /// Whether `key` is a `+` key (not a modifier) of a chord that holds now.
    pub fn holds_key(&self, key: KeyCode, keys: &ButtonInput<KeyCode>, mouse: &ButtonInput<MouseButton>, doubles: &DoubleClicks) -> bool {
        self.claims(key, |chord| holds(chord, &Now(keys, mouse, doubles)))
    }

    fn claims(&self, key: KeyCode, active: impl Fn(&[ChordLine]) -> bool) -> bool {
        !MODIFIER_KEYS.contains(&key)
            && self.0.iter().flat_map(|control| &control.chords)
                .any(|chord| chord.iter().any(|line| line.down && line.keys.contains(&key)) && active(chord))
    }
}

/// What a chord line reads, before its keys are looked up.
enum Line<'a> {
    Chord(bool, &'a str, &'a str),
    End,
    Malformed,
}

/// A line without its comment, `None` when nothing but blanks is left.
fn content(line: &str) -> Option<&str> {
    let line = line.split('#').next().unwrap_or_default();
    (!line.trim().is_empty()).then_some(line)
}

fn chord_line(line: &str) -> Line<'_> {
    let line = line.trim_start();
    // STA64 also ends a block at an indented `}`; the original wants it at the start of the line.
    if line.starts_with('}') {
        return Line::End;
    }
    let mut chars = line.chars();
    let down = match chars.next() {
        Some('+') => true,
        Some('-') => false,
        _ => return Line::Malformed,
    };
    let mut words = chars.as_str().split_whitespace();
    match (words.next(), words.next()) {
        (Some(device), Some(key)) => Line::Chord(down, device, key),
        _ => Line::Malformed,
    }
}

/// What a device's key name stands for: keys, mouse buttons, mouse double clicks or (a name STA64 has nothing for)
/// none; `None` when the device or the name is unknown.
fn channel(device: &str, key: &str) -> Option<Channel> {
    if device.eq_ignore_ascii_case("keyboard") {
        keyboard_key(key).map(|keys| Channel { keys, ..Channel::NONE })
    } else if device.eq_ignore_ascii_case("mouse") {
        Some(match table_place(key) {
            Some(place) => MOUSE_CHANNELS.get(place).map_or(Channel::NONE, |&(_, channel)| channel),
            None => MOUSE_CHANNELS.iter().find(|(name, _)| name.eq_ignore_ascii_case(key))?.1,
        })
    } else {
        None
    }
}

/// The inputs one key name of a device stands for.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Channel {
    keys: &'static [KeyCode],
    buttons: &'static [MouseButton],
    doubles: &'static [MouseButton],
}

impl Channel {
    const NONE: Channel = Channel { keys: &[], buttons: &[], doubles: &[] };
}

/// The place in a device's key table a key word starting with a digit names, read as C's `atoi` reads it (the
/// leading digits); `None` for a word that does not start with a digit (read from the executable, static).
fn table_place(word: &str) -> Option<usize> {
    let digits = word.bytes().take_while(u8::is_ascii_digit).count();
    (digits > 0).then(|| word[..digits].parse().unwrap_or(usize::MAX))
}

impl InputMap {
    /// Read a map's text. Malformed blocks are skipped with a warning each; the rest of the file still counts.
    pub fn parse(text: &str) -> (InputMap, Vec<String>) {
        let mut map = InputMap::default();
        let mut warnings = Vec::new();
        let mut lines = text.lines().enumerate().filter_map(|(n, line)| Some((n + 1, content(line)?)));
        while let Some((number, header)) = lines.next() {
            let label = header.split_whitespace().next().unwrap_or_default().trim_end_matches('{');
            let mut chord = Vec::new();
            // Whether the last line read named a known device and key (the original's test for a usable block).
            let mut last_known = true;
            let mut broken = None;
            for (number, line) in lines.by_ref() {
                match chord_line(line) {
                    Line::End => break,
                    Line::Malformed => broken = broken.or(Some(format!("line {number}: expected `+` or `-`, a device and a key"))),
                    _ if chord.len() == CHORD_LINES => broken = broken.or(Some(format!("line {number}: more than {CHORD_LINES} lines in one chord"))),
                    Line::Chord(down, device, key) => {
                        last_known = match channel(device, key) {
                            Some(Channel { keys, buttons, doubles }) => {
                                chord.push(ChordLine { down, keys, buttons, doubles });
                                true
                            }
                            None => {
                                warnings.push(format!("input map line {number}: no key `{key}` on device `{device}`"));
                                false
                            }
                        };
                    }
                }
            }
            if let Some(reason) = broken {
                warnings.push(format!("input map block `{label}` (line {number}) skipped: {reason}"));
                continue;
            }
            if !last_known {
                continue;
            }
            match map.controls.iter_mut().find(|control| control.label.eq_ignore_ascii_case(label)) {
                Some(control) => control.chords.push(chord),
                None => map.controls.push(Control { label: label.to_owned(), chords: vec![chord] }),
            }
        }
        (map, warnings)
    }

    /// Every control, in file order (a label given in two blocks once, at its first block).
    pub fn controls(&self) -> &[Control] {
        &self.controls
    }

    /// The control of `label`, case ignored.
    pub fn control(&self, label: &str) -> Option<&Control> {
        self.controls.iter().find(|control| control.label.eq_ignore_ascii_case(label))
    }
}

/// The mouse's chord channels, in the order of the original's table: the three buttons and their double clicks
/// (read from the executable, static).
const MOUSE_CHANNELS: [(&str, Channel); 6] = [
    ("LeftBtn", Channel { buttons: &[MouseButton::Left], ..Channel::NONE }),
    ("MiddleBtn", Channel { buttons: &[MouseButton::Middle], ..Channel::NONE }),
    ("RightBtn", Channel { buttons: &[MouseButton::Right], ..Channel::NONE }),
    ("LeftBtnDblClk", Channel { doubles: &[MouseButton::Left], ..Channel::NONE }),
    ("MiddleBtnDblClk", Channel { doubles: &[MouseButton::Middle], ..Channel::NONE }),
    ("RightBtnDblClk", Channel { doubles: &[MouseButton::Right], ..Channel::NONE }),
];

/// The engine's fixed keyboard table, in its order: each key name of the original's input map and the keys it stands
/// for (read from the executable, static). The table follows the keyboard's scan codes, so the plain arrow, home,
/// end, page, insert and delete names are the number pad's keys and the grey names the separate block's, and the
/// last three are either side's modifier. Names the table has that STA64 has no key for stand for no key.
///
/// `PrintScreen`: the original's entry is the system request scan code, which the keyboard sends for Print Screen
/// with Alt held; plain Print Screen cannot be bound there. STA64 keeps the plain key, a deliberate divergence (it is a
/// screenshot key; the engine's table, read from the executable, static).
const KEYBOARD_TABLE: [(&str, &[KeyCode]); 125] = {
    use KeyCode::*;
    [
        ("*Esc", &[Escape]),
        ("One", &[Digit1]), ("Two", &[Digit2]), ("Three", &[Digit3]), ("Four", &[Digit4]), ("Five", &[Digit5]),
        ("Six", &[Digit6]), ("Seven", &[Digit7]), ("Eight", &[Digit8]), ("Nine", &[Digit9]), ("Zero", &[Digit0]),
        ("Minus", &[Minus]), ("Equal", &[Equal]), ("Backspace", &[Backspace]), ("Tab", &[Tab]),
        ("Q", &[KeyQ]), ("W", &[KeyW]), ("E", &[KeyE]), ("R", &[KeyR]), ("T", &[KeyT]), ("Y", &[KeyY]), ("U", &[KeyU]),
        ("I", &[KeyI]), ("O", &[KeyO]), ("P", &[KeyP]), ("LeftBracket", &[BracketLeft]), ("RightBracket", &[BracketRight]),
        ("Enter", &[Enter]), ("LeftControl", &[ControlLeft]),
        ("A", &[KeyA]), ("S", &[KeyS]), ("D", &[KeyD]), ("F", &[KeyF]), ("G", &[KeyG]), ("H", &[KeyH]), ("J", &[KeyJ]),
        ("K", &[KeyK]), ("L", &[KeyL]), ("Semicolon", &[Semicolon]), ("Quote", &[Quote]), ("BackQuote", &[Backquote]),
        ("LeftShift", &[ShiftLeft]), ("BackSlash", &[Backslash]),
        ("Z", &[KeyZ]), ("X", &[KeyX]), ("C", &[KeyC]), ("V", &[KeyV]), ("B", &[KeyB]), ("N", &[KeyN]), ("M", &[KeyM]),
        ("Comma", &[Comma]), ("Period", &[Period]), ("Slash", &[Slash]), ("RightShift", &[ShiftRight]),
        ("GreyStar", &[NumpadMultiply]), ("LeftAlt", &[AltLeft]), ("Space", &[Space]), ("CAPSLock", &[CapsLock]),
        ("F1", &[F1]), ("F2", &[F2]), ("F3", &[F3]), ("F4", &[F4]), ("F5", &[F5]), ("F6", &[F6]), ("F7", &[F7]),
        ("F8", &[F8]), ("F9", &[F9]), ("F10", &[F10]), ("Pause", &[Pause]), ("ScrollLock", &[ScrollLock]),
        ("Home", &[Numpad7]), ("UpArrow", &[Numpad8]), ("PageUp", &[Numpad9]), ("GreyMinus", &[NumpadSubtract]),
        ("LeftArrow", &[Numpad4]), ("Keypad5", &[Numpad5]), ("RightArrow", &[Numpad6]), ("GreyPlus", &[NumpadAdd]),
        ("End", &[Numpad1]), ("DownArrow", &[Numpad2]), ("PageDown", &[Numpad3]), ("Insert", &[Numpad0]),
        ("Delete", &[NumpadDecimal]), ("PrintScreen", &[PrintScreen]), ("KeypadEnter", &[NumpadEnter]),
        ("LeftBackSlash", &[IntlBackslash]), ("F11", &[F11]), ("F12", &[F12]), ("GreySlash", &[NumpadDivide]),
        ("PA1", &[]), ("F13", &[F13]), ("F14", &[F14]), ("F15", &[F15]),
        ("GreyHome", &[Home]), ("GreyUpArrow", &[ArrowUp]), ("GreyPageUp", &[PageUp]), ("GreyLeftArrow", &[ArrowLeft]),
        ("GreyRightArrow", &[ArrowRight]), ("GreyEnd", &[End]), ("GreyDownArrow", &[ArrowDown]),
        ("GreyPageDown", &[PageDown]), ("GreyInsert", &[Insert]), ("GreyDelete", &[Delete]),
        // INTERIM: the keys behind these four names are not traced; they stand for no key.
        ("F21", &[]), ("F22", &[]), ("F23", &[]), ("F24", &[]),
        ("UNNAMED_1", &[]), ("EraseEOF", &[]), ("Key110", &[]), ("CopyPlay", &[]),
        ("RightCtrl", &[ControlRight]), ("RightAlt", &[AltRight]),
        ("CRSel", &[]), ("Key115", &[]), ("EXSel", &[]), ("UNNAMED_2", &[]), ("Clear", &[]),
        ("Shift", &[ShiftLeft, ShiftRight]), ("Control", &[ControlLeft, ControlRight]), ("Alt", &[AltLeft, AltRight]),
        ("Key122", &[]), ("Key123", &[]), ("Key124", &[]), ("Key125", &[]),
    ]
};

/// The keys a keyboard key word of the original's input map stands for, case ignored: a name of
/// [`KEYBOARD_TABLE`], or a number giving a place in it (no key past its end); `None` for a name the table does not
/// have (read from the executable, static).
fn keyboard_key(word: &str) -> Option<&'static [KeyCode]> {
    if let Some(place) = table_place(word) {
        return Some(KEYBOARD_TABLE.get(place).map_or(&[], |&(_, keys)| keys));
    }
    KEYBOARD_TABLE.iter().find(|(known, _)| known.eq_ignore_ascii_case(word)).map(|(_, keys)| *keys)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NO_DOUBLES: DoubleClicks = DoubleClicks { last: [None; 3], now: [false; 3], before: [false; 3] };

    /// Invented labels throughout.
    const MAP: &str = "# an invented map\r\n\
        zz_alpha {\r\n\
        \t+ keyboard\tQ   # trailing comment\r\n\
        \t- keyboard\tControl\r\n\
        }\r\n\
        \r\n\
        ZZ_Beta {\n\
        + KEYBOARD x\n\
        + keyboard shift\n\
        }\n\
        zz_beta {\n\
        + keyboard GreyDelete\n\
        }\n\
        zz_tail_unknown {\n\
        + keyboard Q\n\
        + keyboard zz_no_such_key\n\
        }\n\
        zz_middle_unknown {\n\
        + joystick Q\n\
        + keyboard W\n\
        }\n\
        zz_long {\n\
        + keyboard A\n+ keyboard B\n+ keyboard C\n+ keyboard D\n+ keyboard E\n+ keyboard F\n+ keyboard G\n+ keyboard H\n+ keyboard I\n\
        }\n\
        zz_mouse {\n\
        + mouse LeftBtn\n\
        }\n\
        zz_after {\n\
        + keyboard End\n\
        }\n";

    fn input(down: &[KeyCode], pressed_now: &[KeyCode]) -> ButtonInput<KeyCode> {
        let mut keys = ButtonInput::default();
        for &key in down {
            keys.press(key);
        }
        keys.clear();
        for &key in pressed_now {
            keys.press(key);
        }
        keys
    }

    fn mouse(down: &[MouseButton], pressed_now: &[MouseButton]) -> ButtonInput<MouseButton> {
        let mut buttons = ButtonInput::default();
        for &button in down {
            buttons.press(button);
        }
        buttons.clear();
        for &button in pressed_now {
            buttons.press(button);
        }
        buttons
    }

    #[test]
    fn a_rebinding_onto_the_input_maps_stop_key_is_a_conflict_and_the_maps_own_overlap_is_not() {
        let map = |text: &str| MapControls { stop: StopControls(InputMap::parse(text).0.controls().to_vec()), ..Default::default() };
        let on_h = map("stop {\n+ keyboard H\n}\n");
        let mut bindings = crate::shared::keys::KeyBindings::default();
        assert_eq!(on_h.conflict(&bindings), None);
        assert_eq!(map("stop {\n+ keyboard G\n}\n").conflict(&bindings), None, "guard's default key");
        bindings.rebind(crate::shared::keys::Action::SelectType, KeyCode::KeyH);
        assert_eq!(bindings.conflict(), None);
        assert!(on_h.conflict(&bindings).unwrap().contains("KeyH"));
        assert_eq!(map("stop {\n+ keyboard H\n+ keyboard Shift\n}\n").conflict(&bindings), None, "another chord");
        assert_eq!(MapControls::default().conflict(&bindings), None);
        bindings.rebind(crate::shared::keys::Action::Stop, KeyCode::KeyJ);
        assert_eq!(on_h.conflict(&bindings), None, "the map's key stops no more");
    }

    #[test]
    fn a_rebinding_onto_another_orders_key_conflicts_and_onto_a_weapons_key_is_only_told() {
        use crate::shared::keys::Action;
        let controls = |text: &str| InputMap::parse(text).0.controls().to_vec();
        let map = MapControls {
            orders: OrderControls(vec![(Action::Attack, controls("attack {\n+ keyboard H\n}\n"))]),
            specials: SpecialControls(controls("wc_zz_beam {\n+ keyboard J\n+ keyboard Shift\n}\nwc_zz_mine {\n+ keyboard L\n}\n")),
            ..Default::default()
        };
        let bound = |action, key| {
            let mut bindings = KeyBindings::default();
            bindings.rebind(action, key);
            bindings
        };
        assert_eq!(map.text(Action::Attack).as_deref(), Some("KeyH"));
        assert_eq!((map.text(Action::Guard), map.text(Action::Stop)), (None, None));
        assert!(map.conflict(&bound(Action::SelectType, KeyCode::KeyH)).unwrap().contains("KeyH"));
        assert_eq!(map.conflict(&bound(Action::Guard, KeyCode::KeyH)), None, "two palette commands may share a key");
        let mut moved = bound(Action::SelectType, KeyCode::KeyH);
        moved.rebind(Action::Attack, KeyCode::KeyL);
        assert_eq!(map.conflict(&moved), None, "the player moved the order away");
        assert_eq!(map.special_on_a_rebound_key(&KeyBindings::default()), None);
        assert_eq!(map.special_on_a_rebound_key(&bound(Action::SelectType, KeyCode::KeyJ)), None, "another chord");
        let clash = bound(Action::SelectType, KeyCode::KeyL);
        assert!(map.special_on_a_rebound_key(&clash).unwrap().contains("wc_zz_mine"));
        assert_eq!(map.conflict(&clash), None);
    }

    #[test]
    fn blocks_parse_with_comments_case_and_repeated_labels() {
        let (map, warnings) = InputMap::parse(MAP);
        let alpha = map.control("ZZ_ALPHA").unwrap();
        assert_eq!(alpha.chords, [vec![
            ChordLine { down: true, keys: &[KeyCode::KeyQ], buttons: &[], doubles: &[] },
            ChordLine { down: false, keys: &[KeyCode::ControlLeft, KeyCode::ControlRight], buttons: &[], doubles: &[] },
        ]]);
        let beta = map.control("zz_beta").unwrap();
        assert_eq!(beta.label, "ZZ_Beta", "the first spelling stays");
        assert_eq!(beta.chords.len(), 2, "a second block adds a chord");
        assert_eq!(beta.chords[1], [ChordLine { down: true, keys: &[KeyCode::Delete], buttons: &[], doubles: &[] }]);
        assert_eq!(map.control("zz_tail_unknown"), None, "the last line names no key: no chord");
        assert_eq!(map.control("zz_middle_unknown").unwrap().chords, [vec![ChordLine { down: true, keys: &[KeyCode::KeyW], buttons: &[], doubles: &[] }]],
            "an unknown line before the last adds no condition");
        assert_eq!(map.control("zz_long"), None, "more than eight lines");
        assert_eq!(map.control("zz_mouse").unwrap().chords, [vec![ChordLine { down: true, keys: &[], buttons: &[MouseButton::Left], doubles: &[] }]]);
        assert_eq!(map.control("zz_after").unwrap().chords, [vec![ChordLine { down: true, keys: &[KeyCode::Numpad1], buttons: &[], doubles: &[] }]],
            "the plain names are the number pad's keys; reading goes on after a skipped block");
        assert!(warnings.iter().any(|w| w.contains("zz_long")), "{warnings:?}");
        assert_eq!(map.control("zz_missing"), None);
    }

    #[test]
    fn a_control_is_pressed_on_the_frame_its_chord_becomes_true() {
        let (map, _) = InputMap::parse(MAP);
        let alpha = map.control("zz_alpha").unwrap();
        assert!(alpha.just_pressed(&input(&[], &[KeyCode::KeyQ]), &mouse(&[], &[]), &NO_DOUBLES));
        assert!(!alpha.just_pressed(&input(&[KeyCode::KeyQ], &[]), &mouse(&[], &[]), &NO_DOUBLES), "held: no second press");
        assert!(!alpha.just_pressed(&input(&[KeyCode::ControlRight], &[KeyCode::KeyQ]), &mouse(&[], &[]), &NO_DOUBLES), "a `-` key held");
        // Releasing the `-` key while the key is held makes the chord true: that is a press too.
        let mut keys = input(&[KeyCode::ControlLeft, KeyCode::KeyQ], &[]);
        keys.release(KeyCode::ControlLeft);
        assert!(alpha.just_pressed(&keys, &mouse(&[], &[]), &NO_DOUBLES));

        let beta = map.control("zz_beta").unwrap();
        assert!(beta.just_pressed(&input(&[KeyCode::ShiftRight], &[KeyCode::KeyX]), &mouse(&[], &[]), &NO_DOUBLES), "either Shift");
        assert!(!beta.just_pressed(&input(&[], &[KeyCode::KeyX]), &mouse(&[], &[]), &NO_DOUBLES));
        assert!(beta.just_pressed(&input(&[], &[KeyCode::Delete]), &mouse(&[], &[]), &NO_DOUBLES), "the second chord");
        assert!(!map.control("zz_mouse").unwrap().just_pressed(&input(&[], &[KeyCode::KeyQ]), &mouse(&[], &[]), &NO_DOUBLES));
    }

    #[test]
    fn a_mouse_line_is_tested_like_a_key_line() {
        let (map, _) = InputMap::parse(
            "zz_click {\n+ mouse LeftBtn\n- keyboard Control\n}\nzz_right {\n+ MOUSE rightbtn\n}\n\
             zz_axis {\n+ mouse HorizPos\n}\nzz_double {\n+ mouse LeftBtnDblClk\n}\n",
        );
        let click = map.control("zz_click").unwrap();
        assert!(click.just_pressed(&input(&[], &[]), &mouse(&[], &[MouseButton::Left]), &NO_DOUBLES));
        assert!(!click.just_pressed(&input(&[], &[]), &mouse(&[MouseButton::Left], &[]), &NO_DOUBLES), "held: no second press");
        assert!(!click.just_pressed(&input(&[], &[]), &mouse(&[], &[MouseButton::Right]), &NO_DOUBLES), "another button");
        assert!(!click.just_pressed(&input(&[KeyCode::ControlLeft], &[]), &mouse(&[], &[MouseButton::Left]), &NO_DOUBLES), "a `-` key held");
        // Releasing the `-` key while the button is held makes the chord true.
        let mut keys = input(&[KeyCode::ControlLeft], &[]);
        keys.release(KeyCode::ControlLeft);
        assert!(click.just_pressed(&keys, &mouse(&[MouseButton::Left], &[]), &NO_DOUBLES));
        assert!(map.control("zz_right").unwrap().just_pressed(&input(&[], &[]), &mouse(&[], &[MouseButton::Right]), &NO_DOUBLES));
        // A position or speed channel is no key of a chord: as the block's last line, no chord.
        assert_eq!(map.control("zz_axis"), None);
        // A double-click line is no plain button line: a single press does not hold it.
        assert_eq!(map.control("zz_double").unwrap().chords, [vec![ChordLine { down: true, keys: &[], buttons: &[], doubles: &[MouseButton::Left] }]]);
        assert!(!map.control("zz_double").unwrap().just_pressed(&input(&[], &[]), &mouse(&[], &[MouseButton::Left]), &NO_DOUBLES));
    }

    /// Step `doubles` through one frame in which `button` is pressed (`true`) or released at `at` seconds.
    fn click(doubles: &mut DoubleClicks, buttons: &mut ButtonInput<MouseButton>, button: MouseButton, press: bool, at: f64) {
        buttons.clear();
        if press { buttons.press(button) } else { buttons.release(button) }
        doubles.update(buttons, at);
    }

    #[test]
    fn a_double_click_channel_holds_from_the_second_press_until_release() {
        let (map, _) = InputMap::parse("zz_double {\n+ mouse LeftBtnDblClk\n}\nzz_numbered_double {\n+ mouse 5\n}\n");
        let double = map.control("zz_double").unwrap();
        let keys = input(&[], &[]);
        let mut doubles = DoubleClicks::default();
        let mut buttons = ButtonInput::<MouseButton>::default();
        click(&mut doubles, &mut buttons, MouseButton::Left, true, 1.0);
        assert!(!double.just_pressed(&keys, &buttons, &doubles), "the first click");
        click(&mut doubles, &mut buttons, MouseButton::Left, false, 1.1);
        click(&mut doubles, &mut buttons, MouseButton::Left, true, 1.2);
        assert!(double.just_pressed(&keys, &buttons, &doubles), "the second click within the window");
        assert!(doubles.down(MouseButton::Left) && !doubles.down(MouseButton::Right));
        buttons.clear();
        doubles.update(&buttons, 1.3);
        assert!(doubles.down(MouseButton::Left), "held while the button stays down");
        assert!(!double.just_pressed(&keys, &buttons, &doubles), "pressed once");
        click(&mut doubles, &mut buttons, MouseButton::Left, false, 1.4);
        assert!(!doubles.down(MouseButton::Left), "released");
        click(&mut doubles, &mut buttons, MouseButton::Left, true, 1.5);
        assert!(!doubles.down(MouseButton::Left), "a third click starts a new pair");
        click(&mut doubles, &mut buttons, MouseButton::Left, false, 1.6);
        click(&mut doubles, &mut buttons, MouseButton::Left, true, 3.0);
        assert!(!doubles.down(MouseButton::Left), "too late for a double click");
        // A number names the same channel: the right button's double click is the table's last place.
        let mut doubles = DoubleClicks::default();
        click(&mut doubles, &mut buttons, MouseButton::Right, true, 5.0);
        click(&mut doubles, &mut buttons, MouseButton::Right, false, 5.1);
        click(&mut doubles, &mut buttons, MouseButton::Right, true, 5.2);
        assert!(map.control("zz_numbered_double").unwrap().just_pressed(&keys, &buttons, &doubles));
    }

    #[test]
    fn a_held_control_fires_on_every_frame_its_chord_holds() {
        // Two of the engine's held names, the first written in upper case.
        let (name, other) = (HELD_CONTROLS[0], HELD_CONTROLS[1]);
        let (map, _) = InputMap::parse(&format!("{} {{\n+ keyboard Q\n}}\nzz_added {{\n+ keyboard Q\n}}\n{other} {{\n}}\n", name.to_ascii_uppercase()));
        let held = map.control(name).unwrap();
        let added = map.control("zz_added").unwrap();
        assert!(held.held() && !added.held(), "the engine's held names, case ignored; an added name is not one");
        let none = mouse(&[], &[]);
        let first = input(&[], &[KeyCode::KeyQ]);
        let later = input(&[KeyCode::KeyQ], &[]);
        assert!(held.fires(&first, &none, &NO_DOUBLES) && held.fires(&later, &none, &NO_DOUBLES), "pressed while held");
        assert!(!held.fires(&input(&[], &[]), &none, &NO_DOUBLES));
        assert!(added.fires(&first, &none, &NO_DOUBLES) && !added.fires(&later, &none, &NO_DOUBLES), "pressed once");
        assert!(!map.control(other).unwrap().fires(&input(&[], &[]), &none, &NO_DOUBLES), "a chord with no lines");
        assert!(HELD_CONTROLS.iter().all(|name| name.chars().all(|c| c.is_ascii_lowercase() || c == '_')));
    }

    #[test]
    fn an_analog_mouse_line_adds_no_condition() {
        let (map, _) = InputMap::parse("zz_axis_first {\n+ mouse HorizVel\n+ keyboard Q\n}\n");
        let control = map.control("zz_axis_first").unwrap();
        assert_eq!(control.chords, [vec![ChordLine { down: true, keys: &[KeyCode::KeyQ], buttons: &[], doubles: &[] }]]);
        assert!(control.just_pressed(&input(&[], &[KeyCode::KeyQ]), &mouse(&[], &[]), &NO_DOUBLES));
    }

    #[test]
    fn a_number_names_a_place_in_the_devices_table() {
        assert_eq!(keyboard_key("15"), Some(&[KeyCode::KeyQ][..]));
        assert_eq!(keyboard_key("0"), Some(&[KeyCode::Escape][..]));
        assert_eq!(keyboard_key("15zz"), Some(&[KeyCode::KeyQ][..]), "the leading digits");
        assert_eq!(keyboard_key("99999"), Some(&[][..]), "past the table: no key");
        assert_eq!(channel("mouse", "2"), Some(Channel { keys: &[], buttons: &[MouseButton::Right], doubles: &[] }));
        assert_eq!(channel("mouse", "6"), Some(Channel { keys: &[], buttons: &[], doubles: &[] }));
        assert_eq!(channel("mouse", "HorizPos"), None);
        // Every name is found at its own place.
        for (place, (name, keys)) in KEYBOARD_TABLE.iter().enumerate() {
            assert_eq!(keyboard_key(&place.to_string()), Some(*keys), "{name}");
            assert_eq!(keyboard_key(name), Some(*keys), "{name}");
        }
        let (map, _) = InputMap::parse("zz_numbered {\n+ keyboard 15\n}\n");
        assert!(map.control("zz_numbered").unwrap().just_pressed(&input(&[], &[KeyCode::KeyQ]), &mouse(&[], &[]), &NO_DOUBLES));
    }

    #[test]
    fn the_table_has_no_place_zero_name_and_keeps_print_screen_plain() {
        assert_eq!(keyboard_key("Key000"), None);
        assert_eq!(keyboard_key("PA1"), Some(&[][..]));
        assert_eq!(keyboard_key("F21"), Some(&[][..]));
        assert_eq!(keyboard_key("Pause"), Some(&[KeyCode::Pause][..]));
        // The recorded divergence: the plain key, no Alt.
        assert_eq!(keyboard_key("PrintScreen"), Some(&[KeyCode::PrintScreen][..]));
    }

    #[test]
    fn special_controls_claim_their_plain_keys_only() {
        let (map, _) = InputMap::parse("wc_zz_a {\n+ keyboard F1\n}\nwc_zz_b {\n+ keyboard Backquote\n+ keyboard Shift\n}\n");
        let special = SpecialControls(map.controls().to_vec());
        let none = mouse(&[], &[]);
        assert!(special.takes_press(KeyCode::F1, &input(&[], &[KeyCode::F1]), &none, &NO_DOUBLES));
        assert!(!special.takes_press(KeyCode::F1, &input(&[KeyCode::F1], &[]), &none, &NO_DOUBLES), "held: no second press");
        assert!(special.holds_key(KeyCode::F1, &input(&[KeyCode::F1], &[]), &none, &NO_DOUBLES));
        assert!(!special.takes_press(KeyCode::F2, &input(&[], &[KeyCode::F2]), &none, &NO_DOUBLES), "a key no control has");
        let both = input(&[KeyCode::ShiftLeft], &[KeyCode::Backquote]);
        assert!(special.takes_press(KeyCode::Backquote, &both, &none, &NO_DOUBLES));
        assert!(!special.holds_key(KeyCode::Backquote, &input(&[], &[KeyCode::Backquote]), &none, &NO_DOUBLES), "its chord needs Shift too");
        assert!(!special.holds_key(KeyCode::ShiftLeft, &both, &none, &NO_DOUBLES), "a modifier is never claimed");
    }

    #[test]
    fn keyboard_names_ignore_case_and_unknown_devices_are_refused() {
        assert_eq!(channel("Keyboard", "greyuparrow"), Some(Channel { keys: &[KeyCode::ArrowUp], buttons: &[], doubles: &[] }));
        assert_eq!(channel("keyboard", "UpArrow"), Some(Channel { keys: &[KeyCode::Numpad8], buttons: &[], doubles: &[] }));
        assert_eq!(channel("keyboard", "zz_none"), None);
        assert_eq!(channel("zz_device", "Q"), None);
        assert_eq!(channel("keyboard", "Clear"), Some(Channel { keys: &[], buttons: &[], doubles: &[] }), "a table key STA64 has no key for is never down");
    }
}
