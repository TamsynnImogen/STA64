//! The install's input map: named controls, each pressed by one or more key chords.
//!
//! The Armada II family (stock Armada II, Fleet Operations 3.x, Fleet Operations 4, Roots) reads it once at start
//! from the input map file in the engine's working directory, which is the installed data directory (read from the
//! executable, static; the Roots engine and the Fleet Operations hooks leave the reader as it is). STA64 reads it
//! through the mounted file system, so a mod layer's copy wins over the install's (ADR 0004 D2, D6).
//!
//! STA64 uses it for the command hotkey table (`ui::hud::stock::toggles`): a table pair's label is looked up among
//! the map's controls, case ignored; a label the map lacks is never pressed (read from the executable, static).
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
//! - A control the map adds (every command hotkey label) is pressed on the frame its chord becomes true, not while
//!   it holds.

use bevy::prelude::*;

/// The input map's file name, opened from the engine's working directory (fixed path; read from the executable,
/// static; Armada II family).
pub const INPUT_MAP_FILE: &str = "input.map";

/// The most lines one chord takes (read from the executable, static).
const CHORD_LINES: usize = 8;

/// One chord line: the keys that stand for its key name, and whether they must be down (`+`) or up (`-`). An
/// empty key list is a key STA64 has no key for: never down.
#[derive(Clone, Debug, PartialEq)]
pub struct ChordLine {
    pub down: bool,
    pub keys: &'static [KeyCode],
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

/// A key state to test chords against: whether a key is down.
pub trait KeyState {
    fn down(&self, key: KeyCode) -> bool;
}

/// The keys down this frame.
pub struct Now<'a>(pub &'a ButtonInput<KeyCode>);

/// The keys that were down the frame before.
pub struct Before<'a>(pub &'a ButtonInput<KeyCode>);

impl KeyState for Now<'_> {
    fn down(&self, key: KeyCode) -> bool {
        self.0.pressed(key)
    }
}

impl KeyState for Before<'_> {
    fn down(&self, key: KeyCode) -> bool {
        self.0.just_released(key) || (self.0.pressed(key) && !self.0.just_pressed(key))
    }
}

/// Whether every line of `chord` holds. A chord with no lines always holds, so it never becomes true.
pub fn holds(chord: &[ChordLine], keys: &impl KeyState) -> bool {
    chord.iter().all(|line| line.keys.iter().any(|&key| keys.down(key)) == line.down)
}

impl Control {
    /// Whether one of the control's chords became true this frame.
    pub fn just_pressed(&self, keys: &ButtonInput<KeyCode>) -> bool {
        self.chords.iter().any(|chord| holds(chord, &Now(keys)) && !holds(chord, &Before(keys)))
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

/// The keys a device's key name stands for; `None` when the device or the name is unknown.
fn channel(device: &str, key: &str) -> Option<&'static [KeyCode]> {
    if device.eq_ignore_ascii_case("keyboard") {
        keyboard_key(key)
    } else if device.eq_ignore_ascii_case("mouse") {
        // INTERIM: the mouse's buttons and axes never press a control in STA64 (they take no command key).
        MOUSE_CHANNELS.iter().any(|name| name.eq_ignore_ascii_case(key)).then_some(&[])
    } else {
        None
    }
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
                            Some(keys) => {
                                chord.push(ChordLine { down, keys });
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

    /// The control of `label`, case ignored.
    pub fn control(&self, label: &str) -> Option<&Control> {
        self.controls.iter().find(|control| control.label.eq_ignore_ascii_case(label))
    }
}

/// The mouse's channel names in the original's input map (read from the executable, static).
const MOUSE_CHANNELS: [&str; 10] = [
    "HorizPos", "HorizVel", "VertPos", "VertVel", "LeftBtn", "MiddleBtn", "RightBtn", "LeftBtnDblClk", "MiddleBtnDblClk",
    "RightBtnDblClk",
];

/// The keys a keyboard key name of the original's input map stands for, case ignored; `None` for a name the engine's
/// fixed key table does not have. The names are that table's (read from the executable, static); the table follows
/// the keyboard's scan codes, so the plain arrow, home, end, page, insert and delete names are the number pad's keys
/// and the grey names the separate block's (read from the executable, static). Names the table has that STA64 has no
/// key for stand for no key. INTERIM: the physical keys behind the pause and print screen names are not traced (by
/// their place in the table they may be number lock and system request); STA64 takes the keys they are named for.
/// The original also takes a key by its place in the table (a number for the name); STA64 does not.
fn keyboard_key(name: &str) -> Option<&'static [KeyCode]> {
    use KeyCode::*;
    const NAMES: &[(&str, &[KeyCode])] = &[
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
        ("GreyHome", &[Home]), ("GreyUpArrow", &[ArrowUp]), ("GreyPageUp", &[PageUp]), ("GreyLeftArrow", &[ArrowLeft]),
        ("GreyRightArrow", &[ArrowRight]), ("GreyEnd", &[End]), ("GreyDownArrow", &[ArrowDown]),
        ("GreyPageDown", &[PageDown]), ("GreyInsert", &[Insert]), ("GreyDelete", &[Delete]),
        ("RightCtrl", &[ControlRight]), ("RightAlt", &[AltRight]), ("F13", &[F13]), ("F14", &[F14]), ("F15", &[F15]),
        // Either side's modifier.
        ("Shift", &[ShiftLeft, ShiftRight]), ("Control", &[ControlLeft, ControlRight]), ("Alt", &[AltLeft, AltRight]),
        // Table entries STA64 has no key for.
        ("Key000", &[]), ("UNNAMED_1", &[]), ("EraseEOF", &[]), ("Key110", &[]), ("CopyPlay", &[]), ("CRSel", &[]),
        ("Key115", &[]), ("EXSel", &[]), ("UNNAMED_2", &[]), ("Clear", &[]), ("Key122", &[]), ("Key123", &[]),
        ("Key124", &[]), ("Key125", &[]),
    ];
    NAMES.iter().find(|(known, _)| known.eq_ignore_ascii_case(name)).map(|(_, keys)| *keys)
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

    #[test]
    fn blocks_parse_with_comments_case_and_repeated_labels() {
        let (map, warnings) = InputMap::parse(MAP);
        let alpha = map.control("ZZ_ALPHA").unwrap();
        assert_eq!(alpha.chords, [vec![
            ChordLine { down: true, keys: &[KeyCode::KeyQ] },
            ChordLine { down: false, keys: &[KeyCode::ControlLeft, KeyCode::ControlRight] },
        ]]);
        let beta = map.control("zz_beta").unwrap();
        assert_eq!(beta.label, "ZZ_Beta", "the first spelling stays");
        assert_eq!(beta.chords.len(), 2, "a second block adds a chord");
        assert_eq!(beta.chords[1], [ChordLine { down: true, keys: &[KeyCode::Delete] }]);
        assert_eq!(map.control("zz_tail_unknown"), None, "the last line names no key: no chord");
        assert_eq!(map.control("zz_middle_unknown").unwrap().chords, [vec![ChordLine { down: true, keys: &[KeyCode::KeyW] }]],
            "an unknown line before the last adds no condition");
        assert_eq!(map.control("zz_long"), None, "more than eight lines");
        assert_eq!(map.control("zz_mouse").unwrap().chords, [vec![ChordLine { down: true, keys: &[] }]]);
        assert_eq!(map.control("zz_after").unwrap().chords, [vec![ChordLine { down: true, keys: &[KeyCode::Numpad1] }]],
            "the plain names are the number pad's keys; reading goes on after a skipped block");
        assert!(warnings.iter().any(|w| w.contains("zz_long")), "{warnings:?}");
        assert_eq!(map.control("zz_missing"), None);
    }

    #[test]
    fn a_control_is_pressed_on_the_frame_its_chord_becomes_true() {
        let (map, _) = InputMap::parse(MAP);
        let alpha = map.control("zz_alpha").unwrap();
        assert!(alpha.just_pressed(&input(&[], &[KeyCode::KeyQ])));
        assert!(!alpha.just_pressed(&input(&[KeyCode::KeyQ], &[])), "held: no second press");
        assert!(!alpha.just_pressed(&input(&[KeyCode::ControlRight], &[KeyCode::KeyQ])), "a `-` key held");
        // Releasing the `-` key while the key is held makes the chord true: that is a press too.
        let mut keys = input(&[KeyCode::ControlLeft, KeyCode::KeyQ], &[]);
        keys.release(KeyCode::ControlLeft);
        assert!(alpha.just_pressed(&keys));

        let beta = map.control("zz_beta").unwrap();
        assert!(beta.just_pressed(&input(&[KeyCode::ShiftRight], &[KeyCode::KeyX])), "either Shift");
        assert!(!beta.just_pressed(&input(&[], &[KeyCode::KeyX])));
        assert!(beta.just_pressed(&input(&[], &[KeyCode::Delete])), "the second chord");
        assert!(!map.control("zz_mouse").unwrap().just_pressed(&input(&[], &[KeyCode::KeyQ])));
    }

    #[test]
    fn keyboard_names_ignore_case_and_unknown_devices_are_refused() {
        assert_eq!(channel("Keyboard", "greyuparrow"), Some(&[KeyCode::ArrowUp][..]));
        assert_eq!(channel("keyboard", "UpArrow"), Some(&[KeyCode::Numpad8][..]));
        assert_eq!(channel("keyboard", "zz_none"), None);
        assert_eq!(channel("zz_device", "Q"), None);
        assert_eq!(channel("keyboard", "Clear"), Some(&[][..]), "a table key STA64 has no key for is never down");
    }
}
