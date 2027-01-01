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
    /// A mission script's messages, at the voice volume; a script's mute passes them by
    /// ([`crate::shared::sound::SoundMute`]), as it does the two below.
    ScriptVoice,
    /// A mission script's own music tracks, at the music volume.
    ScriptMusic,
    /// A movie's sound.
    Movie,
}

/// A request to play a sound by bare name, positioned in map space or not.
#[derive(Debug, Clone)]
pub struct PlaySound {
    pub name: String,
    /// On [`Bus::Voice`]: the event's place, where its mark is drawn on the minimap ([`EventShown`]). The line itself is
    /// heard without a position.
    pub at: Option<SimVec3>,
    pub bus: Bus,
    /// The object a positioned sound comes from and moves with; `None` for one that stays where it starts.
    pub source: Option<SoundSource>,
    /// The hit that selected this cue, retained through voice admission for asset diagnostics.
    pub impact: Option<ImpactCue>,
    /// The race whose lines an entry of the events table plays; `None`: the local player's.
    pub race: Option<String>,
}

/// Identifiers from the hit event. Keeping keys here avoids copying definition names for every shot.
#[derive(Debug, Clone, Copy)]
pub struct ImpactCue {
    pub shooter: sta_sim::EntityId,
    pub target: sta_sim::EntityId,
    pub weapon: sta_sim::ContentKey,
    pub shield_damage: bool,
    pub reason: &'static str,
}

/// What an entry of the events table shows beside its sound.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct EventShow {
    /// `Text`: a label of the game's string table, or the text itself.
    pub text: Option<String>,
    /// `Marker`.
    pub marker: Option<EventMarker>,
}

/// A ring on the minimap, as the event's `Marker` line describes it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EventMarker {
    /// The ring's starting radius.
    pub radius: i32,
    /// The seconds it takes to lose one unit of radius.
    pub shrink: f32,
    /// The ring starts again whenever it has shrunk away, until this many seconds have passed.
    pub time: f32,
    /// Red, green and blue, 0 to 1.
    pub color: [f32; 3],
}

/// An event was admitted (its `TriggerInterval` has passed).
#[derive(Debug, Clone, PartialEq)]
pub struct EventShown {
    /// Where it was raised; `None` for one raised at nothing, whose text is shown and whose mark is not.
    pub at: Option<SimVec3>,
    pub show: EventShow,
}

/// The object a sound is attached to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SoundSource {
    pub id: sta_sim::EntityId,
    /// Whether the player hears it as it starts; one that is not heard plays on muted.
    pub heard: bool,
    /// How many times `audio.odf`'s distances it carries.
    pub range: u8,
}

/// A mission script's sound (`AudioMessage`, `PlayMusic`): its own stream, mixed with whatever else
/// plays and stopped by its `id` alone ([`StopScriptSound`]). The ids come from one
/// counter for voice lines and music tracks.
#[derive(Debug, Clone)]
pub struct PlayScriptSound {
    pub id: u32,
    pub name: String,
    /// A music track, which follows the music slider; a message follows the voice slider (Armada II family; read from
    /// the executable, static; applied to Armada I as well, where it was not read).
    pub music: bool,
}

impl PlayScriptSound {
    pub fn bus(&self) -> Bus {
        if self.music { Bus::ScriptMusic } else { Bus::ScriptVoice }
    }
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
