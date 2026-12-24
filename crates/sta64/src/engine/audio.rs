//! Sound requests from the UI, game and scripts to the mixer.
//! Positions stay in simulation map space until spatial playback.

use sta_sim::Vec3 as SimVec3;

/// Mixer bus a sound plays on (AUD-01).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Bus {
    Music,
    #[default]
    Sfx,
    Voice,
    Ui,
}

/// A request to play a sound by bare name, positioned in map space or not.
#[derive(Debug, Clone)]
pub struct PlaySound {
    pub name: String,
    pub at: Option<SimVec3>,
    pub bus: Bus,
    /// The object a positioned sound comes from and moves with; `None` for one that stays where it starts.
    pub source: Option<SoundSource>,
}

/// The object a sound is attached to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SoundSource {
    pub id: sta_sim::EntityId,
    /// Whether the player hears it as it starts; one that is not heard plays on muted.
    pub heard: bool,
}

/// A mission script's sound (`AudioMessage`, `PlayMusic`): its own stream, mixed with whatever else
/// plays and stopped by its `id` alone ([`StopScriptSound`]), on the UI bus. The ids come from one
/// counter for voice lines and music tracks.
#[derive(Debug, Clone)]
pub struct PlayScriptSound {
    pub id: u32,
    pub name: String,
}

/// Stops the script stream `id` and nothing else (`StopAudioMessage`); a finished or unknown id is
/// ignored.
#[derive(Debug, Clone, Copy)]
pub struct StopScriptSound {
    pub id: u32,
}

/// Fades the script stream `id` out over `secs` and then stops it (a finished or unknown id is ignored).
#[derive(Debug, Clone, Copy)]
pub struct FadeScriptSound {
    pub id: u32,
    pub secs: f32,
}

/// A request to cut what plays on one bus (a mission's `Media:stopSounds()`).
#[derive(Debug, Clone, Copy)]
pub struct StopSounds {
    pub bus: Bus,
}
