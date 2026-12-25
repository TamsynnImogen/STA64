//! The running campaign mission's progress.

use bevy::prelude::*;
use sta_mission::campaign::MissionOutcome;

/// The running mission, from the start request to the debrief. Written by `game::mission_host`.
#[derive(Resource, Debug, Clone, PartialEq)]
pub struct MissionRun {
    pub campaign: String,
    pub mission: usize,
    /// `InGame` was reached (a failed load never gets here, and records nothing).
    pub began: bool,
    /// What the script ended the mission with.
    pub outcome: Option<MissionOutcome>,
    /// The sim tick the mission closes at (the script's delay after its end).
    pub close_at: Option<u64>,
    /// `LeaveMatch` was written.
    pub leaving: bool,
    /// Script errors already looked at.
    pub errors_seen: usize,
    /// The names of the unbound and unsupported uses behind a loss, when the mission ended in a
    /// loss after any: it is blocked, not lost (`sta_mission::blocked`).
    pub blocked: Option<String>,
}
