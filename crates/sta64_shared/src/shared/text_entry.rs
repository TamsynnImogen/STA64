//! The box for cheats and chat over a match, as other parts of the client ask for it. `cheats::input` draws it and
//! reads the keys.

use bevy::prelude::*;
use sta_sim::PlayerId;

/// The destinations selected in the match communications panel.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ChatTarget {
    #[default]
    All,
    Allies,
    Enemies,
    Private(PlayerId),
}

/// The box a player types cheats and chat into. `blocked_this_frame` also covers the frame that opens or closes entry.
/// Written by `cheats::input`; the HUD's communications page sets the target of the chat.
#[derive(Resource, Default, Debug)]
pub struct CheatInput {
    pub open: bool,
    pub text: String,
    pub blocked_this_frame: bool,
    pub chat_target: ChatTarget,
    /// The prompt a mission script set while the box was open (the Roots loader's `TextInput.prompt`),
    /// shown in place of the usual one until the box closes.
    pub prompt: Option<String>,
    /// A key used to type must be released before its repeats become a game hotkey.
    pub quarantined: Vec<KeyCode>,
}

/// Use on game input systems that read held buttons or accumulated scroll.
pub fn game_input_free(input: Option<Res<CheatInput>>) -> bool {
    input.is_none_or(|input| !input.open && !input.blocked_this_frame)
}

/// The keys typed into the box are taken in this set (`PreUpdate`), for what reads the keyboard after it.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TextEntryKeys;
