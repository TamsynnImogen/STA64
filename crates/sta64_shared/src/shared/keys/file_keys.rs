//! The keys the install's input map gives STA64's actions and camera moves: the middle layer of [`KeyBindings`], over
//! STA64's default keys and under the player's own.
//!
//! - A key the map gives an action takes the place of STA64's default key. An action whose word the map lacks, or
//!   whose chords STA64 cannot press, keeps its default.
//! - The camera moves keep STA64's keys; a key the map gives one is added, unless another camera move has that chord
//!   (decision: Cedric, 2027-01-02).
//! - A key the player set always wins: an action the player rebound takes nothing from the map, and a map chord on a
//!   key the player gave another action is silent.

use std::collections::BTreeMap;

use bevy::prelude::*;
use sta_content::Profile;

use super::{Action, KeyBindings};

/// A camera move that goes on while its key is held. STA64's keys for them are fixed ([`CameraMove::own`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CameraMove {
    Up,
    Down,
    Left,
    Right,
    RotatePlus,
    RotateMinus,
    ZoomIn,
    ZoomOut,
}

impl CameraMove {
    pub const ALL: [CameraMove; 8] = [
        CameraMove::Up, CameraMove::Down, CameraMove::Left, CameraMove::Right,
        CameraMove::RotatePlus, CameraMove::RotateMinus, CameraMove::ZoomIn, CameraMove::ZoomOut,
    ];

    /// STA64's own key of the move, and whether Control is held with it.
    pub fn own(self) -> (KeyCode, bool) {
        match self {
            CameraMove::Up => (KeyCode::ArrowUp, false),
            CameraMove::Down => (KeyCode::ArrowDown, false),
            CameraMove::Left => (KeyCode::ArrowLeft, false),
            CameraMove::Right => (KeyCode::ArrowRight, false),
            CameraMove::RotatePlus => (KeyCode::ArrowRight, true),
            CameraMove::RotateMinus => (KeyCode::ArrowLeft, true),
            CameraMove::ZoomIn => (KeyCode::ArrowUp, true),
            CameraMove::ZoomOut => (KeyCode::ArrowDown, true),
        }
    }
}

const SHIFT: [KeyCode; 2] = [KeyCode::ShiftLeft, KeyCode::ShiftRight];
const CONTROL: [KeyCode; 2] = [KeyCode::ControlLeft, KeyCode::ControlRight];
const ALT: [KeyCode; 2] = [KeyCode::AltLeft, KeyCode::AltRight];

/// One chord of the map: each entry of `down` has a key held, none of `up` has. An entry holds the keys one name of
/// the map stands for (either Shift, for example).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct KeyChord {
    pub down: Vec<&'static [KeyCode]>,
    pub up: Vec<&'static [KeyCode]>,
}

impl KeyChord {
    fn when(&self, is_down: impl Fn(KeyCode) -> bool) -> bool {
        let any = |keys: &&[KeyCode]| keys.iter().any(|&key| is_down(key));
        !self.down.is_empty() && self.down.iter().all(any) && !self.up.iter().any(any)
    }

    pub fn holds(&self, keys: &ButtonInput<KeyCode>) -> bool {
        self.when(|key| keys.pressed(key))
    }

    /// Whether the chord became true this frame.
    pub fn just_pressed(&self, keys: &ButtonInput<KeyCode>) -> bool {
        self.holds(keys) && !self.when(|key| keys.just_released(key) || keys.pressed(key) && !keys.just_pressed(key))
    }

    /// The keys that are no modifier.
    pub fn plain(&self) -> impl Iterator<Item = KeyCode> + '_ {
        self.down.iter().copied().flatten().copied().filter(|key| !is_modifier(*key))
    }

    fn asks(&self, modifier: [KeyCode; 2]) -> bool {
        self.down.iter().any(|keys| keys.iter().any(|key| modifier.contains(key)))
    }

    /// The modifiers of the chord as the conflict check of [`KeyBindings`] counts them.
    fn kind(&self) -> u8 {
        if self.asks(CONTROL) || self.asks(ALT) { 3 } else if self.asks(SHIFT) { 2 } else { 1 }
    }

    /// Whether the chord is `own`'s key with its modifiers.
    fn is(&self, (key, control): (KeyCode, bool)) -> bool {
        self.plain().eq([key]) && self.asks(CONTROL) == control && !self.asks(SHIFT) && !self.asks(ALT)
    }
}

fn is_modifier(key: KeyCode) -> bool {
    SHIFT.contains(&key) || CONTROL.contains(&key) || ALT.contains(&key)
}

/// What the install's input map gives, as [`KeyBindings::set_file_keys`] takes it.
#[derive(Clone, Debug, PartialEq)]
pub struct FileKeys {
    pub profile: Profile,
    actions: BTreeMap<Action, Vec<KeyChord>>,
    camera: BTreeMap<CameraMove, Vec<KeyChord>>,
}

impl FileKeys {
    pub fn new(profile: Profile) -> Self {
        Self { profile, actions: BTreeMap::new(), camera: BTreeMap::new() }
    }

    /// Give `action` the chords; none leaves it to STA64's keys.
    pub fn give(&mut self, action: Action, chords: Vec<KeyChord>) {
        if !chords.is_empty() {
            self.actions.insert(action, chords);
        }
    }

    /// Add the chords to `to`'s keys, without those another camera move has as its own.
    pub fn add(&mut self, to: CameraMove, chords: Vec<KeyChord>) {
        let free = |chord: &KeyChord| !CameraMove::ALL.into_iter().any(|other| other != to && chord.is(other.own()));
        let chords: Vec<_> = chords.into_iter().filter(free).collect();
        if !chords.is_empty() {
            self.camera.insert(to, chords);
        }
    }
}

impl KeyBindings {
    /// Put the map's layer in, or take it out. The player's settings stay as they are.
    pub fn set_file_keys(&mut self, file: Option<FileKeys>) {
        self.file = file;
    }

    pub fn file_keys(&self) -> Option<&FileKeys> {
        self.file.as_ref()
    }

    /// Whether the player gave the chord's key, with its modifiers, to an action.
    fn taken_by_player(&self, chord: &KeyChord, profile: Profile) -> bool {
        chord.plain().any(|key| self.rebound_to(key, chord.kind(), profile).is_some())
    }

    /// The map's chords for `action`: `None` where STA64's default or the player's key counts.
    fn chords(&self, action: Action) -> Option<impl Iterator<Item = &KeyChord>> {
        let file = self.file.as_ref().filter(|_| !self.rebound(action))?;
        Some(file.actions.get(&action)?.iter().filter(|chord| !self.taken_by_player(chord, file.profile)))
    }

    /// Whether a chord of the map became true for `action`; `None` where the map does not count.
    pub(super) fn file_just_pressed(&self, action: Action, keys: &ButtonInput<KeyCode>) -> Option<bool> {
        Some(self.chords(action)?.any(|chord| chord.just_pressed(keys)))
    }

    pub(super) fn file_pressed(&self, action: Action, keys: &ButtonInput<KeyCode>) -> Option<bool> {
        Some(self.chords(action)?.any(|chord| chord.holds(keys)))
    }

    /// Whether the map gives `key` alone to an action: a default key of an action the map does not name gives way.
    pub(super) fn file_gives(&self, key: KeyCode) -> bool {
        self.file.as_ref().is_some_and(|file| file.actions.keys()
            .any(|&action| self.chords(action).is_some_and(|mut chords| chords.any(|chord| chord.kind() == 1 && chord.plain().any(|k| k == key)))))
    }

    /// The keys that give `action` in a match, without their modifiers: the map's, else [`Self::game_keys`].
    pub fn effective_keys(&self, action: Action, profile: Profile) -> Vec<KeyCode> {
        self.chords(action).map_or_else(|| self.game_keys(action, profile).to_vec(), |chords| chords.flat_map(KeyChord::plain).collect())
    }

    /// The keys of `action` while it is held, in any game: the map's without their modifiers, else [`Self::keys`].
    pub fn held_keys(&self, action: Action) -> Vec<KeyCode> {
        self.chords(action).map_or_else(|| self.keys(action).to_vec(), |chords| chords.flat_map(KeyChord::plain).collect())
    }

    /// The one key that gives `action` without a modifier, as a button's text shows it.
    pub fn shown_key(&self, action: Action, profile: Profile) -> Option<KeyCode> {
        match self.chords(action) {
            Some(mut chords) => chords.find(|chord| chord.down.len() == 1).and_then(|chord| chord.plain().next()),
            None => self.game_keys(action, profile).first().copied(),
        }
    }

    /// Whether `action`, whose default key goes with `modifier`, was pressed. A chord of the map names its modifiers
    /// itself.
    pub fn just_pressed_with(&self, modifier: Action, action: Action, keys: &ButtonInput<KeyCode>) -> bool {
        self.file_just_pressed(action, keys).unwrap_or_else(|| self.pressed(modifier, keys) && self.just_pressed(action, keys))
    }

    /// Whether the camera move goes on: STA64's own key is held, or a chord of the map.
    pub fn camera_held(&self, to: CameraMove, keys: &ButtonInput<KeyCode>) -> bool {
        let (key, control) = to.own();
        let modifiers = if control {
            keys.any_pressed(CONTROL) && !keys.any_pressed(SHIFT) && !keys.any_pressed(ALT)
        } else {
            super::plain_modifiers(keys)
        };
        modifiers && keys.pressed(key) || self.file.as_ref().is_some_and(|file| file.camera.get(&to).into_iter().flatten()
            .any(|chord| chord.holds(keys) && !self.taken_by_player(chord, file.profile)))
    }

    /// The camera move along `plus` and against `minus`: 1, 0 or -1.
    pub fn camera_axis(&self, plus: CameraMove, minus: CameraMove, keys: &ButtonInput<KeyCode>) -> f32 {
        f32::from(self.camera_held(plus, keys)) - f32::from(self.camera_held(minus, keys))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use KeyCode::*;

    fn chord(down: &[&'static [KeyCode]], up: &[&'static [KeyCode]]) -> KeyChord {
        KeyChord { down: down.to_vec(), up: up.to_vec() }
    }

    fn held(keys: &[KeyCode]) -> ButtonInput<KeyCode> {
        let mut input = ButtonInput::default();
        keys.iter().for_each(|&key| input.press(key));
        input
    }

    fn with(give: impl FnOnce(&mut FileKeys)) -> KeyBindings {
        let mut file = FileKeys::new(Profile::Fo4);
        give(&mut file);
        let mut bindings = KeyBindings::default();
        bindings.set_file_keys(Some(file));
        bindings
    }

    /// Default, then the map, then the player: each takes the place of the one before.
    #[test]
    fn the_map_replaces_the_default_and_the_player_replaces_the_map() {
        let mut bindings = with(|f| f.give(Action::SelectType, vec![chord(&[&[KeyJ]], &[&CONTROL])]));
        let fires = |b: &KeyBindings, key| b.game_just_pressed(Action::SelectType, Profile::Fo4, &held(&[key]));
        assert!(fires(&bindings, KeyJ) && !fires(&bindings, KeyY));
        assert!(!bindings.game_just_pressed(Action::SelectType, Profile::Fo4, &held(&[KeyJ, ControlLeft])), "a minus line");
        bindings.rebind(Action::SelectType, KeyL);
        assert!(fires(&bindings, KeyL) && !fires(&bindings, KeyJ));
        bindings.set_file_keys(None);
        bindings.reset(Action::SelectType);
        assert!(fires(&bindings, KeyY));
    }

    /// A default key the map gives to something else is the map's, unless the player chose that key.
    #[test]
    fn a_default_gives_way_to_the_maps_use_of_its_key() {
        let mut bindings = with(|f| {
            f.give(Action::SelectAll, vec![chord(&[&[KeyY]], &[])]);
            f.give(Action::QuickSave, vec![chord(&[&[BracketLeft], &CONTROL], &[])]);
        });
        let fires = |b: &KeyBindings, action, key| b.game_just_pressed(action, Profile::Fo4, &held(&[key]));
        assert!(fires(&bindings, Action::SelectAll, KeyY) && !fires(&bindings, Action::SelectType, KeyY));
        assert!(fires(&bindings, Action::SelectNextShip, BracketLeft), "the map's chord there needs Control");
        bindings.rebind(Action::SelectAll, KeyL);
        assert!(fires(&bindings, Action::SelectType, KeyY));
    }

    #[test]
    fn a_key_the_player_gave_another_action_is_not_the_maps() {
        let mut bindings = with(|f| {
            f.give(Action::SelectAll, vec![chord(&[&[KeyJ]], &[])]);
            f.give(Action::QuickSave, vec![chord(&[&[KeyJ], &CONTROL], &[])]);
            f.add(CameraMove::ZoomIn, vec![chord(&[&[KeyJ]], &[])]);
        });
        let all = |b: &KeyBindings| b.game_just_pressed(Action::SelectAll, Profile::Fo4, &held(&[KeyJ]));
        assert!(all(&bindings) && bindings.camera_held(CameraMove::ZoomIn, &held(&[KeyJ])));
        bindings.rebind(Action::SelectType, KeyJ);
        assert!(!all(&bindings) && !bindings.camera_held(CameraMove::ZoomIn, &held(&[KeyJ])));
        assert!(bindings.game_just_pressed(Action::SelectType, Profile::Fo4, &held(&[KeyJ])));
        assert!(bindings.game_just_pressed(Action::QuickSave, Profile::Fo4, &held(&[ControlLeft, KeyJ])), "with Control it is another chord");
    }

    #[test]
    fn camera_keys_are_added_and_never_taken_from_another_move() {
        let bindings = with(|f| {
            f.add(CameraMove::Up, vec![chord(&[&[End]], &[])]);
            f.add(CameraMove::Down, vec![chord(&[&[ArrowLeft]], &[])]);
            f.add(CameraMove::ZoomOut, vec![chord(&[&[ArrowDown]], &[])]);
        });
        assert!(bindings.camera_held(CameraMove::Up, &held(&[End])) && bindings.camera_held(CameraMove::Up, &held(&[ArrowUp])));
        assert!(!bindings.camera_held(CameraMove::Down, &held(&[ArrowLeft])), "the left key scrolls left");
        assert!(!bindings.camera_held(CameraMove::ZoomOut, &held(&[ArrowDown])));
        assert!(bindings.camera_held(CameraMove::ZoomOut, &held(&[ArrowDown, ControlRight])));
        assert!(!bindings.camera_held(CameraMove::Down, &held(&[ArrowDown, ControlRight])));
    }

    /// Actions without a default key leave no line in the settings, and the map's layer never reaches them.
    #[test]
    fn the_saved_settings_do_not_know_the_map() {
        let bindings = with(|f| f.give(Action::SelectAll, vec![chord(&[&[KeyJ]], &[])]));
        assert_eq!(bindings, KeyBindings::default());
        assert_eq!(bindings.to_text(), KeyBindings::default().to_text());
        assert!(!bindings.to_text().contains("select_all"));
        let mut own = bindings.clone();
        own.rebind(Action::SelectAll, KeyL);
        assert_eq!(KeyBindings::from_text(&own.to_text()).keys(Action::SelectAll), [KeyL]);
    }
}
