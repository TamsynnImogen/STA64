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
//! (`ui::hud::special_hotkeys`).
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
//!   adds no condition, as an unknown key does (read from the executable, static). INTERIM: the double-click
//!   channels never hold in STA64.
//! - A control the map adds (every command hotkey label) is pressed on the frame its chord becomes true, not while
//!   it holds.

use bevy::prelude::*;

/// The input map's file name, opened from the engine's working directory (fixed path; read from the executable,
/// static; Armada II family).
pub const INPUT_MAP_FILE: &str = "input.map";

/// The most lines one chord takes (read from the executable, static).
const CHORD_LINES: usize = 8;

/// One chord line: the keys or mouse buttons that stand for its key name, and whether they must be down (`+`) or up
/// (`-`). A line with neither is a key or channel STA64 has no input for: never down.
#[derive(Clone, Debug, PartialEq)]
pub struct ChordLine {
    pub down: bool,
    pub keys: &'static [KeyCode],
    pub buttons: &'static [MouseButton],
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

/// A key and button state to test chords against: whether a key or a mouse button is down.
pub trait KeyState {
    fn down(&self, key: KeyCode) -> bool;
    fn button_down(&self, button: MouseButton) -> bool;
}

/// The keys and buttons down this frame.
pub struct Now<'a>(pub &'a ButtonInput<KeyCode>, pub &'a ButtonInput<MouseButton>);

/// The keys and buttons that were down the frame before.
pub struct Before<'a>(pub &'a ButtonInput<KeyCode>, pub &'a ButtonInput<MouseButton>);

impl KeyState for Now<'_> {
    fn down(&self, key: KeyCode) -> bool {
        self.0.pressed(key)
    }

    fn button_down(&self, button: MouseButton) -> bool {
        self.1.pressed(button)
    }
}

impl KeyState for Before<'_> {
    fn down(&self, key: KeyCode) -> bool {
        self.0.just_released(key) || (self.0.pressed(key) && !self.0.just_pressed(key))
    }

    fn button_down(&self, button: MouseButton) -> bool {
        self.1.just_released(button) || (self.1.pressed(button) && !self.1.just_pressed(button))
    }
}

/// Whether every line of `chord` holds. A chord with no lines always holds, so it never becomes true.
pub fn holds(chord: &[ChordLine], keys: &impl KeyState) -> bool {
    chord.iter().all(|line| (line.keys.iter().any(|&key| keys.down(key)) || line.buttons.iter().any(|&button| keys.button_down(button))) == line.down)
}

impl Control {
    /// Whether one of the control's chords became true this frame.
    pub fn just_pressed(&self, keys: &ButtonInput<KeyCode>, mouse: &ButtonInput<MouseButton>) -> bool {
        self.chords.iter().any(|chord| holds(chord, &Now(keys, mouse)) && !holds(chord, &Before(keys, mouse)))
    }
}

/// The input map's special-weapon controls (Armada II family; `ui::hud::special_hotkeys`), kept by the HUD while a
/// match has them. The originals give such a control's key only the control; STA64's own fixed keys (the formation
/// keys, the order height key) yield to it on the keys it claims.
#[derive(Resource, Default, Debug, Clone, PartialEq)]
pub struct SpecialControls(pub Vec<Control>);

/// The modifier keys, which a chord never claims from STA64's own keys.
const MODIFIER_KEYS: [KeyCode; 6] =
    [KeyCode::ShiftLeft, KeyCode::ShiftRight, KeyCode::ControlLeft, KeyCode::ControlRight, KeyCode::AltLeft, KeyCode::AltRight];

impl SpecialControls {
    /// Whether `key` is a `+` key (not a modifier) of a chord that became true this frame.
    pub fn takes_press(&self, key: KeyCode, keys: &ButtonInput<KeyCode>, mouse: &ButtonInput<MouseButton>) -> bool {
        self.claims(key, |chord| holds(chord, &Now(keys, mouse)) && !holds(chord, &Before(keys, mouse)))
    }

    /// Whether `key` is a `+` key (not a modifier) of a chord that holds now.
    pub fn holds_key(&self, key: KeyCode, keys: &ButtonInput<KeyCode>, mouse: &ButtonInput<MouseButton>) -> bool {
        self.claims(key, |chord| holds(chord, &Now(keys, mouse)))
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

/// What a device's key name stands for: keys, mouse buttons or (a name STA64 has nothing for) neither; `None` when
/// the device or the name is unknown.
fn channel(device: &str, key: &str) -> Option<(&'static [KeyCode], &'static [MouseButton])> {
    if device.eq_ignore_ascii_case("keyboard") {
        keyboard_key(key).map(|keys| (keys, &[][..]))
    } else if device.eq_ignore_ascii_case("mouse") {
        let buttons: &'static [MouseButton] = match table_place(key) {
            Some(place) => MOUSE_CHANNELS.get(place).map_or(&[], |&(_, buttons)| buttons),
            None => MOUSE_CHANNELS.iter().find(|(name, _)| name.eq_ignore_ascii_case(key))?.1,
        };
        Some((&[], buttons))
    } else {
        None
    }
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
                            Some((keys, buttons)) => {
                                chord.push(ChordLine { down, keys, buttons });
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
/// (read from the executable, static). INTERIM: the double clicks stand for no button in STA64 (never down).
const MOUSE_CHANNELS: [(&str, &[MouseButton]); 6] = [
    ("LeftBtn", &[MouseButton::Left]), ("MiddleBtn", &[MouseButton::Middle]), ("RightBtn", &[MouseButton::Right]),
    ("LeftBtnDblClk", &[]), ("MiddleBtnDblClk", &[]), ("RightBtnDblClk", &[]),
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
    fn blocks_parse_with_comments_case_and_repeated_labels() {
        let (map, warnings) = InputMap::parse(MAP);
        let alpha = map.control("ZZ_ALPHA").unwrap();
        assert_eq!(alpha.chords, [vec![
            ChordLine { down: true, keys: &[KeyCode::KeyQ], buttons: &[] },
            ChordLine { down: false, keys: &[KeyCode::ControlLeft, KeyCode::ControlRight], buttons: &[] },
        ]]);
        let beta = map.control("zz_beta").unwrap();
        assert_eq!(beta.label, "ZZ_Beta", "the first spelling stays");
        assert_eq!(beta.chords.len(), 2, "a second block adds a chord");
        assert_eq!(beta.chords[1], [ChordLine { down: true, keys: &[KeyCode::Delete], buttons: &[] }]);
        assert_eq!(map.control("zz_tail_unknown"), None, "the last line names no key: no chord");
        assert_eq!(map.control("zz_middle_unknown").unwrap().chords, [vec![ChordLine { down: true, keys: &[KeyCode::KeyW], buttons: &[] }]],
            "an unknown line before the last adds no condition");
        assert_eq!(map.control("zz_long"), None, "more than eight lines");
        assert_eq!(map.control("zz_mouse").unwrap().chords, [vec![ChordLine { down: true, keys: &[], buttons: &[MouseButton::Left] }]]);
        assert_eq!(map.control("zz_after").unwrap().chords, [vec![ChordLine { down: true, keys: &[KeyCode::Numpad1], buttons: &[] }]],
            "the plain names are the number pad's keys; reading goes on after a skipped block");
        assert!(warnings.iter().any(|w| w.contains("zz_long")), "{warnings:?}");
        assert_eq!(map.control("zz_missing"), None);
    }

    #[test]
    fn a_control_is_pressed_on_the_frame_its_chord_becomes_true() {
        let (map, _) = InputMap::parse(MAP);
        let alpha = map.control("zz_alpha").unwrap();
        assert!(alpha.just_pressed(&input(&[], &[KeyCode::KeyQ]), &mouse(&[], &[])));
        assert!(!alpha.just_pressed(&input(&[KeyCode::KeyQ], &[]), &mouse(&[], &[])), "held: no second press");
        assert!(!alpha.just_pressed(&input(&[KeyCode::ControlRight], &[KeyCode::KeyQ]), &mouse(&[], &[])), "a `-` key held");
        // Releasing the `-` key while the key is held makes the chord true: that is a press too.
        let mut keys = input(&[KeyCode::ControlLeft, KeyCode::KeyQ], &[]);
        keys.release(KeyCode::ControlLeft);
        assert!(alpha.just_pressed(&keys, &mouse(&[], &[])));

        let beta = map.control("zz_beta").unwrap();
        assert!(beta.just_pressed(&input(&[KeyCode::ShiftRight], &[KeyCode::KeyX]), &mouse(&[], &[])), "either Shift");
        assert!(!beta.just_pressed(&input(&[], &[KeyCode::KeyX]), &mouse(&[], &[])));
        assert!(beta.just_pressed(&input(&[], &[KeyCode::Delete]), &mouse(&[], &[])), "the second chord");
        assert!(!map.control("zz_mouse").unwrap().just_pressed(&input(&[], &[KeyCode::KeyQ]), &mouse(&[], &[])));
    }

    #[test]
    fn a_mouse_line_is_tested_like_a_key_line() {
        let (map, _) = InputMap::parse(
            "zz_click {\n+ mouse LeftBtn\n- keyboard Control\n}\nzz_right {\n+ MOUSE rightbtn\n}\n\
             zz_axis {\n+ mouse HorizPos\n}\nzz_double {\n+ mouse LeftBtnDblClk\n}\n",
        );
        let click = map.control("zz_click").unwrap();
        assert!(click.just_pressed(&input(&[], &[]), &mouse(&[], &[MouseButton::Left])));
        assert!(!click.just_pressed(&input(&[], &[]), &mouse(&[MouseButton::Left], &[])), "held: no second press");
        assert!(!click.just_pressed(&input(&[], &[]), &mouse(&[], &[MouseButton::Right])), "another button");
        assert!(!click.just_pressed(&input(&[KeyCode::ControlLeft], &[]), &mouse(&[], &[MouseButton::Left])), "a `-` key held");
        // Releasing the `-` key while the button is held makes the chord true.
        let mut keys = input(&[KeyCode::ControlLeft], &[]);
        keys.release(KeyCode::ControlLeft);
        assert!(click.just_pressed(&keys, &mouse(&[MouseButton::Left], &[])));
        assert!(map.control("zz_right").unwrap().just_pressed(&input(&[], &[]), &mouse(&[], &[MouseButton::Right])));
        // A position or speed channel is no key of a chord: as the block's last line, no chord.
        assert_eq!(map.control("zz_axis"), None);
        // INTERIM: the double clicks never hold.
        assert!(!map.control("zz_double").unwrap().just_pressed(&input(&[], &[]), &mouse(&[], &[MouseButton::Left])));
    }

    #[test]
    fn an_analog_mouse_line_adds_no_condition() {
        let (map, _) = InputMap::parse("zz_axis_first {\n+ mouse HorizVel\n+ keyboard Q\n}\n");
        let control = map.control("zz_axis_first").unwrap();
        assert_eq!(control.chords, [vec![ChordLine { down: true, keys: &[KeyCode::KeyQ], buttons: &[] }]]);
        assert!(control.just_pressed(&input(&[], &[KeyCode::KeyQ]), &mouse(&[], &[])));
    }

    #[test]
    fn a_number_names_a_place_in_the_devices_table() {
        assert_eq!(keyboard_key("15"), Some(&[KeyCode::KeyQ][..]));
        assert_eq!(keyboard_key("0"), Some(&[KeyCode::Escape][..]));
        assert_eq!(keyboard_key("15zz"), Some(&[KeyCode::KeyQ][..]), "the leading digits");
        assert_eq!(keyboard_key("99999"), Some(&[][..]), "past the table: no key");
        assert_eq!(channel("mouse", "2"), Some((&[][..], &[MouseButton::Right][..])));
        assert_eq!(channel("mouse", "6"), Some((&[][..], &[][..])));
        assert_eq!(channel("mouse", "HorizPos"), None);
        // Every name is found at its own place.
        for (place, (name, keys)) in KEYBOARD_TABLE.iter().enumerate() {
            assert_eq!(keyboard_key(&place.to_string()), Some(*keys), "{name}");
            assert_eq!(keyboard_key(name), Some(*keys), "{name}");
        }
        let (map, _) = InputMap::parse("zz_numbered {\n+ keyboard 15\n}\n");
        assert!(map.control("zz_numbered").unwrap().just_pressed(&input(&[], &[KeyCode::KeyQ]), &mouse(&[], &[])));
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
        assert!(special.takes_press(KeyCode::F1, &input(&[], &[KeyCode::F1]), &none));
        assert!(!special.takes_press(KeyCode::F1, &input(&[KeyCode::F1], &[]), &none), "held: no second press");
        assert!(special.holds_key(KeyCode::F1, &input(&[KeyCode::F1], &[]), &none));
        assert!(!special.takes_press(KeyCode::F2, &input(&[], &[KeyCode::F2]), &none), "a key no control has");
        let both = input(&[KeyCode::ShiftLeft], &[KeyCode::Backquote]);
        assert!(special.takes_press(KeyCode::Backquote, &both, &none));
        assert!(!special.holds_key(KeyCode::Backquote, &input(&[], &[KeyCode::Backquote]), &none), "its chord needs Shift too");
        assert!(!special.holds_key(KeyCode::ShiftLeft, &both, &none), "a modifier is never claimed");
    }

    #[test]
    fn keyboard_names_ignore_case_and_unknown_devices_are_refused() {
        assert_eq!(channel("Keyboard", "greyuparrow"), Some((&[KeyCode::ArrowUp][..], &[][..])));
        assert_eq!(channel("keyboard", "UpArrow"), Some((&[KeyCode::Numpad8][..], &[][..])));
        assert_eq!(channel("keyboard", "zz_none"), None);
        assert_eq!(channel("zz_device", "Q"), None);
        assert_eq!(channel("keyboard", "Clear"), Some((&[][..], &[][..])), "a table key STA64 has no key for is never down");
    }
}
