//! Presentation: what a mission shows and plays without changing the world
//! (seam addition for LUA-05/LUA-06; docs/MISSION_DLL_API.md).
//!
//! Stock missions spend much of their engine calls on cineractives, camera
//! shots, fades, titles, audio messages, music and movies. None of it changes
//! the simulation, but every client and every replay must show it, and a
//! mission's only output is [`Command`](crate::command::Command)s. So a
//! mission sends [`Edit::Present`](crate::command::Edit::Present) from
//! [`PlayerId::SCRIPT`](sta_core::PlayerId::SCRIPT); the sim changes nothing
//! and raises [`SimEvent::Present`](crate::event::SimEvent::Present) that
//! tick. It travels in the command log like any edit, so lockstep peers and
//! replays see the same presentation, and the client's render, audio and
//! media systems consume it (they log what they cannot show yet).
//!
//! Names are the content's own (sound, music, movie and sprite names, map
//! path and label names) and resolve on the client. Durations are seconds.

use serde::{Deserialize, Serialize};
use sta_core::{EntityId, Fixed, Vec3};

/// A player's answer to mission presentation, recorded with game commands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MissionReply {
    MovieDone,
    MessageDismissed(u32),
    SoundDone(u32),
    CineractiveSkipped,
    CineractiveReleased,
    EnterKeyDone(u32),
}

/// A place a camera looks from or at.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum Spot {
    Entity(EntityId),
    /// A map path's point `index` (0 = its start).
    PathPoint { path: String, index: u32 },
    /// A whole map path, travelled over the shot.
    Path(String),
    Position(Vec3),
}

/// One argument of a [`Presentation::Call`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum Arg {
    Bool(bool),
    Int(i64),
    Num(Fixed),
    Text(String),
    Entity(EntityId),
    Position(Vec3),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum Presentation {
    /// Cineractive mode on (letterbox, input locked, `skippable` by the
    /// player) or off.
    Cineractive { on: bool, skippable: bool },
    /// A camera shot: from `from` looking at `at`, over `seconds`.
    Shot { from: Spot, at: Spot, seconds: Fixed },
    /// Offset of the camera from what it follows.
    CameraOffset { offset: Vec3, relative: bool },
    /// Fade the screen to (`out`) or from colour `rgb` over `seconds`.
    Fade { out: bool, seconds: Fixed, rgb: [u8; 3] },
    /// Show a title or subtitle (text by string id or literal) for `seconds`
    /// (`None`: until removed).
    Title { id: u32, text: String, subtitle: bool, seconds: Option<Fixed> },
    RemoveTitle { id: u32 },
    /// A voice or message sound; `id` lets a script stop it.
    Sound { id: u32, name: String, at: Option<EntityId> },
    StopSound { id: u32 },
    Music { name: String, looped: bool },
    StopMusic,
    /// A movie, full screen or in a panel (the bridge viewscreen).
    Movie { name: String, in_panel: bool, skippable: bool },
    StopMovie,
    /// A visual effect on an entity (`"transporter"`, ...).
    Effect { kind: String, on: EntityId },
    /// Wait for the player to press Enter; the client answers with a
    /// presentation-done command (LUA-05) carrying `id`.
    WaitForKey { id: u32 },
    /// Anything not typed yet, by the engine call's name: kept so nothing a
    /// script asks for is lost, and typed when a consumer needs it.
    Call { name: String, args: Vec<Arg> },
    /// Armada I's bridge clip. A negative count loops, and zero shows the first frame.
    BridgeMovie { name: String, plays: i32 },
    StopBridgeMovie,
    /// Overlay text (the Roots loader's `UI:addMessage` and its `print` lines): `text` as given, not
    /// looked up in the string table, at (`x`, `y`) of the game view with the engine's justification
    /// number `justify` (the loader's `UI.Justify` values), in colour `rgb` (unclamped), in the default
    /// font. `fade`: it fades in, and fades out when its time ends instead of going at once. It is
    /// taken down after `seconds` (`None`: until a [`Presentation::RemoveMessage`]). Read from the
    /// loader source and the executable, static.
    Message { id: u32, text: String, x: i32, y: i32, justify: u8, rgb: [Fixed; 3], fade: bool, seconds: Option<Fixed> },
    /// Takes overlay text `id` down at once; an id not shown changes nothing.
    RemoveMessage { id: u32 },
    /// The one team text line of the HUD: looked up in the string table first, shown until replaced;
    /// an empty text hides it (Armada II `SetTeamText`, the Roots loader's `UI.teamText`; read from
    /// the executable, static).
    TeamText { text: String },
    /// The chat box's prompt, on a client whose chat box is open now; nothing on any other (the Roots
    /// loader's `TextInput.prompt`; read from the executable, static).
    ChatPrompt { text: String },
    /// A nebula's three tumble weights, roll (about its front), pitch (about its right) and yaw (about its
    /// up), in place of the ones it has (the Roots loader's nebula `deltaRoll`, `deltaPitch` and
    /// `deltaYaw`; read from the loader source and the executable, static). `nebula` is a script-made
    /// nebula unit or one of the map's nebulae by its handle ([`map_region_of`]).
    NebulaSpin { nebula: EntityId, axes: [Fixed; 3] },
}

/// Mission scripts name the map's nebulae and asteroid fields (regions, not units) by handles from here
/// up: the handle is this plus the index into `MapDef::regions`. Unit ids stay far below it, and the
/// scripts' pending-spawn tokens start at [`MAP_REGION_HANDLE_END`].
pub const MAP_REGION_HANDLE_BASE: u32 = 0x3800_0000;

/// The end (exclusive) of the map region handles.
pub const MAP_REGION_HANDLE_END: u32 = 0x4000_0000;

/// The map region a script handle names, if it is a region handle.
pub fn map_region_of(id: EntityId) -> Option<u32> {
    (MAP_REGION_HANDLE_BASE..MAP_REGION_HANDLE_END).contains(&id.0).then(|| id.0 - MAP_REGION_HANDLE_BASE)
}

/// The script handle of map region `index`.
pub fn map_region_handle(index: u32) -> Option<EntityId> {
    index.checked_add(MAP_REGION_HANDLE_BASE).filter(|&h| h < MAP_REGION_HANDLE_END).map(EntityId)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Presentation requests travel in the command log: new kinds are appended, so the ones
    /// recorded earlier keep their numbers.
    #[test]
    fn the_script_text_and_spin_requests_append_variants_17_to_21() {
        let one = [Fixed::ONE; 3];
        for (p, tag) in [
            (Presentation::StopBridgeMovie, 16u8),
            (Presentation::Message { id: 1, text: "x".into(), x: 5, y: -5, justify: 0, rgb: one, fade: true, seconds: None }, 17),
            (Presentation::RemoveMessage { id: 1 }, 18),
            (Presentation::TeamText { text: String::new() }, 19),
            (Presentation::ChatPrompt { text: "?".into() }, 20),
            (Presentation::NebulaSpin { nebula: EntityId(3), axes: one }, 21),
        ] {
            let bytes = postcard::to_allocvec(&p).unwrap();
            assert_eq!(bytes[0], tag, "{p:?}");
            assert_eq!(postcard::from_bytes::<Presentation>(&bytes).unwrap(), p);
        }
    }
}
