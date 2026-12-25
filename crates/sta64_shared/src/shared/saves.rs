//! Asking for a save or a load, and the answers (UI-55, ADR 0010). `save` carries them out.

use std::path::PathBuf;

use bevy::prelude::*;
use sta_sim::PlayerId;
use sta_sim::save::{Header, SaveError};

/// Save the running match. `description` goes into the header; the file is a new one under a
/// generated name, or `overwrite` (a file name in `saves/`, which the caller has asked about).
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct SaveMatch {
    pub description: String,
    pub overwrite: Option<String>,
}

/// Load a save: from the front end or from a running match (which is left only once the save is
/// known to load).
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct LoadMatch {
    pub path: PathBuf,
}

/// Why Save is not allowed (V7). `Display` is the reason the menu shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveBlock {
    NotInMatch,
    Networked,
    Observer,
    /// A replay playback, a bench or a link that keeps no journal.
    NoJournal,
    Mission,
    MissionDisabled,
    MissionWait,
    Cutscene,
    Movie,
    /// A computer player that cannot be saved (yet); the seat is named.
    Controller(PlayerId),
    /// A generated map, or one started from the editor, has no file to name.
    NoMapFile,
    /// A seat is under the MCP bridge: its orders do not pass through the link's in-flight list.
    McpSeat,
    NoSaveFolder,
}

impl std::fmt::Display for SaveBlock {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SaveBlock::NotInMatch => write!(f, "There is no match to save"),
            SaveBlock::Networked => write!(f, "A networked game cannot be saved"),
            SaveBlock::Observer => write!(f, "A game watched as an observer cannot be saved"),
            SaveBlock::NoJournal => write!(f, "This game keeps no record of its orders (a replay or test session) and cannot be saved"),
            SaveBlock::Mission => write!(f, "The mission cannot be saved at this point"),
            SaveBlock::MissionDisabled => write!(f, "The mission script has disabled saving"),
            SaveBlock::MissionWait => write!(f, "Finish the mission's current message or input prompt before saving"),
            SaveBlock::Cutscene => write!(f, "A game cannot be saved while a cutscene plays"),
            SaveBlock::Movie => write!(f, "A game cannot be saved while a movie plays"),
            SaveBlock::Controller(seat) => write!(f, "The computer player of seat {} cannot be saved yet", seat.0),
            SaveBlock::NoMapFile => write!(f, "This match needs a map file or a reproducible map seed before it can be saved"),
            SaveBlock::McpSeat => write!(f, "A game with a seat under the MCP bridge cannot be saved"),
            SaveBlock::NoSaveFolder => write!(f, "No folder for saves is known on this machine"),
        }
    }
}

/// The answer to a [`SaveMatch`]. Written by `save`.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub enum SaveOutcome {
    Saved { path: PathBuf, tick: u64 },
    NotAllowed(SaveBlock),
    /// The container or the disk refused.
    Refused(SaveError),
}

/// The answer to a [`LoadMatch`]. Written by `save`.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub enum LoadOutcome {
    /// The match is running from the save. `left_out` names what of the client's record could not be read.
    Loaded { path: PathBuf, tick: u64, left_out: Vec<String> },
    /// The file cannot be loaded here; `reason` is the container's message. A running match is still running.
    Refused { path: PathBuf, reason: String },
}

/// Whether Save is allowed now (V7), refreshed every frame from cheap state. Written by `save`.
#[derive(Resource, Debug, Default, Clone, PartialEq, Eq)]
pub struct SaveAvailability(pub Option<SaveBlock>);

/// A load waits for its match to be built. Inserted and removed by `save`, together with its own `PendingLoad`.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct LoadPending;

/// Read the saves folder; [`SavesListed`] answers in the same frame.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ListSaves;

/// The answer to a [`ListSaves`]: every file of the saves folder, newest first. Written by `save`.
#[derive(Message, Debug, Clone)]
pub struct SavesListed {
    pub saves: Vec<ListedSave>,
    /// What went wrong with the folder itself, if anything.
    pub error: Option<String>,
}

/// One save on disk.
#[derive(Debug, Clone)]
pub struct ListedSave {
    pub file_name: String,
    pub path: PathBuf,
    /// The header, when the file's start could be read.
    pub header: Option<Header>,
    /// Why this build cannot load it; `None` for a save that can be loaded as far as its header says.
    pub refusal: Option<String>,
}

impl ListedSave {
    /// Whether it can be loaded as far as its header says.
    pub fn loadable(&self) -> bool {
        self.refusal.is_none()
    }

    /// Whether this row stands for a file of its own that can be deleted (the listing's "?" row for an
    /// unreadable folder entry carries the folder's path).
    pub fn deletable(&self) -> bool {
        self.path.file_name().is_some_and(|n| n == self.file_name.as_str())
    }

    /// The description, else the file name.
    pub fn title(&self) -> String {
        self.header.as_ref().map(|h| h.description.trim()).filter(|d| !d.is_empty()).map_or_else(|| self.file_name.clone(), str::to_owned)
    }
}

/// `save` answers [`ListSaves`] in this set: after the menu asked, before it draws the list.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SavesRead;
