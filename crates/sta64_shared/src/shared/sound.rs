//! What the client's parts tell the audio layer about loudness, and what it reports back.

use bevy::prelude::*;

use crate::sim_link::Bus;

/// Mixer buses: the [`Bus`]es plus the master they all route to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MixBus {
    Master,
    Music,
    Sfx,
    Voice,
    Ui,
    ScriptVoice,
    ScriptMusic,
    Movie,
}

impl MixBus {
    pub const ALL: [MixBus; 8] = [MixBus::Master, MixBus::Music, MixBus::Sfx, MixBus::Voice, MixBus::Ui, MixBus::ScriptVoice, MixBus::ScriptMusic, MixBus::Movie];
}

impl From<Bus> for MixBus {
    fn from(b: Bus) -> Self {
        match b {
            Bus::Music => MixBus::Music,
            Bus::Sfx => MixBus::Sfx,
            Bus::Voice => MixBus::Voice,
            Bus::Ui => MixBus::Ui,
            Bus::ScriptVoice => MixBus::ScriptVoice,
            Bus::ScriptMusic => MixBus::ScriptMusic,
            Bus::Movie => MixBus::Movie,
        }
    }
}

/// Linear volumes (0 = silent, 1 = full). Written by `ui::ingame_menu` from the settings and by `media`, which
/// takes the music down under a fullscreen movie.
#[derive(Resource, Debug, Clone, Copy, PartialEq)]
pub struct Volumes {
    pub master: f32,
    pub music: f32,
    pub sfx: f32,
    pub voice: f32,
    pub ui: f32,
}

impl Default for Volumes {
    fn default() -> Self {
        Self { master: 1.0, music: 0.7, sfx: 1.0, voice: 1.0, ui: 1.0 }
    }
}

impl Volumes {
    pub fn get(&self, b: MixBus) -> f32 {
        match b {
            MixBus::Master => self.master,
            MixBus::Music | MixBus::ScriptMusic => self.music,
            MixBus::Sfx => self.sfx,
            MixBus::Voice | MixBus::ScriptVoice => self.voice,
            MixBus::Ui | MixBus::Movie => self.ui,
        }
    }
}

/// What became of a sound request: the clip's length once it was resolved and handed to
/// the backend, `None` when it resolved to nothing or the bus dropped it. A mission waiting for
/// its message to end (`IsAudioMessageDone`) is answered from this (`ui::presentation`); the
/// length is the clip's own (frames over sample rate), so it is the time the player hears.
#[derive(Message, Debug, Clone, PartialEq)]
pub struct SoundStarted {
    pub name: String,
    pub bus: Bus,
    pub seconds: Option<f32>,
    /// The stream's mission handle, for AudioMessage or script music.
    pub script_id: Option<u32>,
}

/// Inserted by `audio::AudioPlugin`: the audio layer reports [`SoundStarted`] for every request, so a
/// mission's message ends when its clip does. Without it (a build with no audio layer) a message
/// ends at once.
#[derive(Resource, Debug, Default)]
pub struct ReportsSoundLengths;

/// A mission script's `MuteSounds(f)`: a linear multiplier on every sound the game makes (world
/// and effect sounds, event voices, the ambient music, the interface's clicks) except the script's own streams
/// (`AudioMessage`, `PlayMusic`), which stay at full level. Read from the Armada II executable,
/// static: every sound's volume is its class volume times this unless it is a script stream; the
/// engine's only writer is the script call, which the stock scripts pair with an un-mute. STA64
/// resets it when the front end is entered. A movie's sound is exempt too
/// (inferred, not measured: the mute exists to make room for the narration and the movie).
/// Fleet Operations and Roots run the same code; Armada I has no such call. Not measured on the running original.
#[derive(Resource, Debug, Clone, Copy, PartialEq)]
pub struct SoundMute(pub f32);

impl Default for SoundMute {
    fn default() -> Self {
        Self(1.0)
    }
}

impl SoundMute {
    /// Sets the multiplier from a script's argument; a value that is not a number is ignored and
    /// one outside 0 to 1 is held to it (a bus cannot be louder than the user set it).
    pub fn set(&mut self, factor: f32) {
        if factor.is_finite() {
            self.0 = factor.clamp(0.0, 1.0);
        }
    }

    /// The volume `bus` plays at: the user's, times the multiplier for a bus whose sounds the game makes.
    pub fn level(self, v: &Volumes, bus: MixBus) -> f32 {
        match bus {
            MixBus::Music | MixBus::Sfx | MixBus::Voice | MixBus::Ui => v.get(bus) * self.0,
            MixBus::Master | MixBus::ScriptVoice | MixBus::ScriptMusic | MixBus::Movie => v.get(bus),
        }
    }
}
