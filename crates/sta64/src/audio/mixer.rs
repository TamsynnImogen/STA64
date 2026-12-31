//! Backend trait, buses, volumes and the real `kira` backend.

use std::collections::HashMap;
use std::sync::Arc;

use bevy::prelude::*;
use bevy::tasks::{AsyncComputeTaskPool, Task, futures_lite::future};
use kira::sound::{PlaybackState, SoundData};
use kira::sound::static_sound::{StaticSoundData, StaticSoundHandle, StaticSoundSettings};
use kira::track::{TrackBuilder, TrackHandle};
use kira::{AudioManager, AudioManagerSettings, Decibels, DefaultBackend, Frame, Panning, Tween};

use crate::media::PcmStream;
use crate::shared::sound::MixBus;
use crate::sim_link::Bus;

/// Decoded stereo audio, cheap to clone.
#[derive(Debug, Clone)]
pub struct Sound {
    pub name: String,
    pub sample_rate: u32,
    pub frames: Arc<[[f32; 2]]>,
}

/// One error a device's output stream reported (a lost device, `POLLERR`, an xrun).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamFault {
    pub message: String,
    /// A glitch the stream survives (underrun, rerouted device); anything else needs a reopen.
    pub benign: bool,
}

/// What the game needs from an audio device.
pub trait AudioBackend {
    fn name(&self) -> &'static str;
    /// Play `sound` on `bus`; `at` is a map-space position, `None` for non-positional.
    fn play(&mut self, sound: &Sound, bus: Bus, at: Option<[f32; 3]>);
    /// Like [`AudioBackend::play`], for a stream a mission script started and may stop by its
    /// `tag` (the script's message id) without touching anything else on the bus. The default
    /// plays it untagged, so a backend that cannot stop one stream falls back to bus cuts.
    fn play_tagged(&mut self, _tag: u32, sound: &Sound, bus: Bus, at: Option<[f32; 3]>) {
        self.play(sound, bus, at);
    }
    /// Like [`AudioBackend::play`] at `at`, for a sound that moves with the object `source` ([`AudioBackend::set_source`]);
    /// one not `heard` starts muted. The default plays it where it starts, if it is heard.
    fn play_from(&mut self, _source: Source, sound: &Sound, bus: Bus, at: [f32; 3], heard: bool) {
        if heard {
            self.play(sound, bus, Some(at));
        }
    }
    /// The objects whose sounds are playing.
    fn sources(&self) -> Vec<Source> {
        Vec::new()
    }
    /// Where `source` is now and how it moves; its sounds follow, muted (and playing on) while not heard.
    fn set_source(&mut self, _source: Source, _motion: SourceMotion) {}
    /// Ends every sound of `source`.
    fn stop_source(&mut self, _source: Source) {}
    /// Stops the stream played with `tag` and nothing else; an unknown or finished tag is a no-op.
    fn stop_tag(&mut self, _tag: u32) {}
    /// Like [`AudioBackend::stop_tag`], fading the stream out over `secs` first. The default cuts at once.
    fn fade_tag(&mut self, tag: u32, _secs: f32) {
        self.stop_tag(tag);
    }
    /// Whether a bus still has audible playback (including an in-progress stop).
    fn bus_busy(&self, bus: Bus) -> bool;
    /// Advance a headless backend's playback clock; real devices use their own clock.
    fn advance(&mut self, _seconds: f64) {}
    /// Start pulling `stream` (a movie's audio, MED-03) at the device's pace on `bus`;
    /// the backend calls `stream.mark_attached()` when it will. The default takes nothing,
    /// and the movie then runs on the wall clock, silent.
    fn play_stream(&mut self, _stream: &PcmStream, _bus: Bus) {}
    fn set_bus_volume(&mut self, bus: MixBus, volume: f32);
    fn stop_all(&mut self);
    /// Stop what is playing on one bus (music switches tracks without cutting sfx).
    fn stop_bus(&mut self, bus: Bus);
    /// Fades what plays on `bus` out over `secs`; what starts on it later is not touched. The default cuts at once.
    fn fade_bus(&mut self, bus: Bus, _secs: f32) {
        self.stop_bus(bus);
    }
    /// Listener position and its right-hand direction.
    fn set_listener(&mut self, pos: [f32; 3], right: [f32; 3]);
    /// The listener's velocity (map units per second, from the camera's movement), for Doppler shift; what plays is
    /// placed again for the moved listener. The default ignores it.
    fn set_listener_velocity(&mut self, _velocity: [f32; 3]) {}
    /// How positional sounds fade with distance from now on; `None`: STA64's own fade (no `audio.odf`).
    fn set_distance_model(&mut self, _model: Option<DistanceModel>) {}
    /// Starts `sound` looping on `bus`, silent until [`AudioBackend::mix_tag`] sets its level; stopped by
    /// [`AudioBackend::stop_tag`]. The default plays nothing.
    fn play_loop(&mut self, _tag: u32, _sound: &Sound, _bus: Bus) {}
    /// Sets the gain (linear, 0 to 1) and the pan (-1 left to 1 right) of the loop played with `tag`.
    fn mix_tag(&mut self, _tag: u32, _gain: f32, _pan: f32) {}
    /// Where the loop played with `tag` sounds from, for the Doppler shift of the listener's motion; the object's own
    /// motion does not shift a loop.
    fn place_loop(&mut self, _tag: u32, _at: [f32; 3]) {}
    /// Move up to `max` queued stream errors into `out` (never blocks, never logs) and return
    /// how many more the device dropped unreported since the last call. Devices without an
    /// error channel report nothing. [`Resilient`](super::resilient::Resilient) polls this.
    fn poll_errors(&mut self, _max: usize, _out: &mut Vec<StreamFault>) -> u64 {
        0
    }
}

/// The sounds of one object that carry equally far.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Source {
    /// The object ([`sta_sim::EntityId`]).
    pub id: u32,
    /// How many times `audio.odf`'s distances the sounds carry.
    pub range: u8,
}

/// Where a sound's object is, how it moves (map units per game second) and whether the player hears it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SourceMotion {
    pub at: [f32; 3],
    pub velocity: [f32; 3],
    pub heard: bool,
}

/// The mixer: owns the backend (a non-send resource: audio devices are not `Send` everywhere).
pub struct Mixer {
    pub backend: Box<dyn AudioBackend>,
}

impl Mixer {
    pub fn new(backend: Box<dyn AudioBackend>) -> Self {
        Self { backend }
    }
}

/// Distance at which positional sounds are fully panned and, without an `audio.odf`, 20 dB down.
const FALLOFF: f32 = 2000.0;

/// The rule a game's positional sounds fade by between `audio.odf`'s distances.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fade {
    /// Full volume within the minimum distance, then `min / (min + rolloff x (d - min))`, no further fade beyond the
    /// maximum distance (Armada I, stock Armada II, Fleet Operations 3.x: inferred from their sound systems' documented models).
    Inverse,
    /// `((max - d) / (max - min))²`, silent from the maximum distance on; `rolloffFactor` has no part in it. Evolution and Roots
    /// ask their sound system for this curve (read from the hook and the system, static; measured in Roots).
    Square,
}

impl Fade {
    pub fn for_profile(profile: Option<sta_content::Profile>) -> Self {
        use sta_content::Profile;
        if profile.is_some_and(Profile::is_fleet_ops4_family) { Fade::Square } else { Fade::Inverse }
    }
}

/// How a positional sound fades with distance: `audio.odf`'s `minimumDistance3D`, `maximumDistance3D` and
/// `rolloffFactor`, as the engines hand them to their 3D sound system (read from the executables and hooks, static).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DistanceModel {
    pub min: f32,
    pub max: f32,
    pub rolloff: f32,
    pub fade: Fade,
    /// The pitch shift from the listener's motion, `None` where the game has none (or STA64 does not model it).
    pub doppler: Option<Doppler>,
}

impl DistanceModel {
    /// From `audio.odf` as `profile` fades, without Doppler shift.
    pub fn from_params(p: &sta_assets::audio::AudioParams, profile: Option<sta_content::Profile>) -> Self {
        Self { min: p.minimum_distance_3d, max: p.maximum_distance_3d, rolloff: p.rolloff_factor, fade: Fade::for_profile(profile), doppler: None }
    }

    /// The model of a sound that carries `range` times as far.
    pub fn reaching(self, range: u8) -> Self {
        let range = f32::from(range);
        Self { min: self.min * range, max: self.max * range, ..self }
    }

    /// The linear gain at `dist` map units.
    pub fn gain(&self, dist: f32) -> f32 {
        let min = self.min.max(1e-3);
        let max = self.max.max(min);
        let d = dist.max(0.0).clamp(min, max);
        match self.fade {
            Fade::Inverse => min / (min + self.rolloff.max(0.0) * (d - min)),
            Fade::Square if max > min => ((max - d) / (max - min)).powi(2),
            Fade::Square => 1.0,
        }
    }
}

/// The 3D sound system a game hands `audio.odf`'s `distanceFactor` and `dopplerFactor` to, once at start-up (read
/// from the executables and hooks, static). The same number means opposite things in the two.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SoundSystem {
    /// Stock Armada II: DirectSound 3D, where `distanceFactor` is metres per map unit.
    DirectSound,
    /// The Fleet Operations hooks (3.x, Evolution, Roots): FMOD Ex, where `distanceFactor` is map units per metre.
    Fmod,
}

/// How a game bounds the listener's velocity before handing it to its sound system (read from the executables and
/// hooks, static).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ListenerClamp {
    /// Stock Armada II: no bound.
    None,
    /// Fleet Operations 3.x: the whole velocity is dropped when any component is larger than this.
    DropAbove(f32),
    /// Fleet Operations 4 (Evolution, Roots): each component is held to plus or minus this.
    PerAxis(f32),
}

/// Speed of sound of DirectSound 3D, metres per second (the systems' documented physical value; derived, not measured).
const DIRECTSOUND_SPEED_OF_SOUND: f32 = 343.0;
/// Speed of sound of FMOD Ex, metres per second, times `distancefactor` in map units (measured in Roots).
const FMOD_SPEED_OF_SOUND: f32 = 340.0;
/// Fleet Operations 3.x drops a listener velocity with a component above this, map units per second (read from the hook, static).
const FO3_LISTENER_DROP: f32 = 10_000.0;
/// Fleet Operations 4 holds each listener velocity component to this, map units per second (read from the hooks, static;
/// measured in Roots).
const FO4_LISTENER_CLAMP: f32 = 5_000.0;
/// INTERIM, stock Armada II: STA64's own bound on the shift (one octave either way); how far DirectSound lets the pitch
/// go is not measured. FMOD has no such bound (measured in Roots).
const DIRECTSOUND_RATE_BOUNDS: (f32, f32) = (0.5, 2.0);
/// The fastest playback handed to the device, whatever the factors: far past hearing, it only keeps the mixer's work finite.
const MAX_RATE: f32 = 256.0;
/// Fleet Operations 4 hands its sound system the listener's height times this in the normal view (read from the
/// hooks, static).
const FO4_LISTENER_HEIGHT: f32 = 0.3;

/// The height of the listener for a camera at height `y`: Fleet Operations 4 (Evolution, Roots) lowers it in the
/// normal view, not in the tactical view or a cineractive (read from the hooks, static).
pub fn listener_height(profile: Option<sta_content::Profile>, y: f32, normal_view: bool) -> f32 {
    use sta_content::Profile;
    if profile.is_some_and(Profile::is_fleet_ops4_family) && normal_view { y * FO4_LISTENER_HEIGHT } else { y }
}

/// Doppler shift: the playback rate of a positional sound from the listener's and the source's motion. Every game of
/// the Armada II family sets the listener's velocity each frame from the camera's movement and the source's from its
/// object's, and its sound system shifts the pitch (read from the executables and hooks, static). FMOD's formula is
/// measured in Roots; Evolution and FO 3.x use the same system (static); DirectSound's is its documented model.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Doppler {
    pub system: SoundSystem,
    pub distance_factor: f32,
    pub doppler_factor: f32,
    pub listener_clamp: ListenerClamp,
}

impl Doppler {
    /// The shift `profile` makes with `audio.odf`'s factors. Armada I and Native make none in STA64 (INTERIM for Armada I,
    /// whose listener and source velocities are not traced).
    pub fn for_profile(profile: sta_content::Profile, p: &sta_assets::audio::AudioParams) -> Option<Self> {
        use sta_content::Profile;
        let (system, listener_clamp) = match profile {
            Profile::Sta2Classic => (SoundSystem::DirectSound, ListenerClamp::None),
            Profile::Fo3 => (SoundSystem::Fmod, ListenerClamp::DropAbove(FO3_LISTENER_DROP)),
            Profile::FleetOps4 | Profile::Fo4 => (SoundSystem::Fmod, ListenerClamp::PerAxis(FO4_LISTENER_CLAMP)),
            Profile::Sta1Classic | Profile::Native => return None,
        };
        Some(Self { system, distance_factor: p.distance_factor, doppler_factor: p.doppler_factor, listener_clamp })
    }

    /// The speed of sound in map units per second; `None` when the factors leave it undefined.
    pub fn speed_of_sound(&self) -> Option<f32> {
        let f = self.distance_factor;
        if !(f.is_finite() && f > 0.0) {
            return None;
        }
        Some(match self.system {
            SoundSystem::DirectSound => DIRECTSOUND_SPEED_OF_SOUND / f,
            SoundSystem::Fmod => FMOD_SPEED_OF_SOUND * f,
        })
    }

    /// Whether the listener's velocity is taken over game time, not real time: the Fleet Operations hooks (measured in
    /// Roots; the others run the same hook code, static). INTERIM: stock Armada II's clock is not established.
    pub fn in_game_time(&self) -> bool {
        self.system == SoundSystem::Fmod
    }

    /// The listener velocity the game hands its sound system for the camera's `raw` velocity (map units per second).
    pub fn listener_velocity(&self, raw: [f32; 3]) -> [f32; 3] {
        match self.listener_clamp {
            ListenerClamp::None => raw,
            ListenerClamp::DropAbove(limit) => if raw.iter().any(|c| c.abs() > limit) { [0.0; 3] } else { raw },
            ListenerClamp::PerAxis(limit) => raw.map(|c| c.clamp(-limit, limit)),
        }
    }

    /// The playback rate of a sound at `source` moving at `source_vel`, heard from `listener` moving at `listener_vel`
    /// (map space, units per second), with `c` the speed of sound, `s` the Doppler factor, `vl` the listener's speed
    /// towards the source and `vs` the source's speed away from the listener. FMOD: `1 + s·(vl - vs) / c`, linear in the
    /// closing speed and without a bound; receding faster than sound it stands still. DirectSound:
    /// `(c + s·vl) / (c + s·vs)`. 1 when neither moves along the line between them, when the factor is 0 and when the
    /// two are at one point.
    pub fn rate(&self, listener: [f32; 3], listener_vel: [f32; 3], source: [f32; 3], source_vel: [f32; 3]) -> f32 {
        let s = self.doppler_factor;
        let Some(c) = self.speed_of_sound().filter(|_| s.is_finite() && s > 0.0) else { return 1.0 };
        let d = [source[0] - listener[0], source[1] - listener[1], source[2] - listener[2]];
        let dist = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        if dist < 1e-3 {
            return 1.0;
        }
        let along = |v: [f32; 3]| (v[0] * d[0] + v[1] * d[1] + v[2] * d[2]) / dist;
        let lv = self.listener_velocity(listener_vel);
        let (vl, vs) = (along(lv), along(source_vel));
        let rate = match self.system {
            SoundSystem::Fmod => (1.0 + s * (vl - vs) / c).clamp(0.0, MAX_RATE),
            SoundSystem::DirectSound if c + s * vs <= 0.0 => DIRECTSOUND_RATE_BOUNDS.1,
            SoundSystem::DirectSound => ((c + s * vl) / (c + s * vs)).clamp(DIRECTSOUND_RATE_BOUNDS.0, DIRECTSOUND_RATE_BOUNDS.1),
        };
        if rate.is_finite() { rate } else { 1.0 }
    }
}

/// The gain and pan of a sound at `p` heard from `listener` (position, right vector).
pub fn place(model: Option<&DistanceModel>, listener: ([f32; 3], [f32; 3]), p: [f32; 3]) -> (f32, f32) {
    let (lp, r) = listener;
    let d = [p[0] - lp[0], p[1] - lp[1], p[2] - lp[2]];
    let dist = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    let far = (dist / FALLOFF).min(1.0);
    let side = if dist > 1e-3 { (d[0] * r[0] + d[1] * r[1] + d[2] * r[2]) / dist } else { 0.0 };
    let gain = match model {
        Some(m) => m.gain(dist),
        None => 10f32.powf(-far),
    };
    (gain, (side * far).clamp(-1.0, 1.0))
}

/// A sound `kira` plays.
struct Voice {
    bus: Bus,
    /// What a script may stop it by (its message id), or a loop's own tag.
    tag: Option<u32>,
    handle: StaticSoundHandle,
    /// Where it plays (map space), if positional.
    motion: Option<SourceMotion>,
    /// The object it moves with.
    source: Option<Source>,
    /// A loop's level is set by its owner ([`AudioBackend::mix_tag`]).
    looped: bool,
}

/// How a positional sound plays for a listener: gain, pan and playback rate.
fn voice_mix(model: Option<&DistanceModel>, listener: ([f32; 3], [f32; 3]), listener_velocity: [f32; 3], s: &SourceMotion) -> (f32, f32, f32) {
    let (gain, pan) = place(model, listener, s.at);
    let rate = model.and_then(|m| m.doppler).map_or(1.0, |d| d.rate(listener.0, listener_velocity, s.at, s.velocity));
    (if s.heard { gain } else { 0.0 }, pan, rate)
}

/// Whether a playing sound follows the listener and its object: one attached to an object (`source`) always does, with
/// or without an `audio.odf`; any other only where the game's sound system is modelled (the Armada II family), elsewhere
/// it keeps what it started with.
fn placed_again(modelled: bool, source: Option<Source>) -> bool {
    modelled || source.is_some()
}

/// Most sounds that may start muted while as many are muted already: the device plays a limited number at once, and one nobody hears must not
/// keep an audible one out (STA64's own bound).
const MUTED_VOICES: usize = 32;

/// Whether a sound starts while `muted` others play muted ([`MUTED_VOICES`]); one that is `heard` always does.
fn starts(heard: bool, muted: usize) -> bool {
    heard || muted < MUTED_VOICES
}

/// The samples as the device takes them.
fn frames(samples: &[[f32; 2]]) -> Arc<[Frame]> {
    samples.iter().map(|f| Frame::new(f[0], f[1])).collect()
}

/// Real output through `kira`: one sub-track per bus, all routed to the main (master) track.
pub struct KiraAudio {
    manager: AudioManager<DefaultBackend>,
    tracks: HashMap<Bus, TrackHandle>,
    playing: Vec<Voice>,
    /// The music track being made ready to start.
    track: Option<(Sound, Task<Arc<[Frame]>>)>,
    listener: ([f32; 3], [f32; 3]),
    listener_velocity: [f32; 3],
    distance: Option<DistanceModel>,
    /// `num_stream_errors_discarded` at the last poll.
    discarded_seen: u64,
    /// Last time the device's audio callback reported in (see `poll_errors`).
    last_beat: std::time::Instant,
    stalled_reported: bool,
}

impl KiraAudio {
    /// Fails (rather than panics) when there is no sound device.
    pub fn new() -> Result<Self, String> {
        let mut manager = AudioManager::<DefaultBackend>::new(AudioManagerSettings::default()).map_err(|e| e.to_string())?;
        let mut tracks = HashMap::new();
        for bus in [Bus::Music, Bus::Sfx, Bus::Voice, Bus::Ui, Bus::ScriptVoice, Bus::ScriptMusic, Bus::Movie] {
            tracks.insert(bus, manager.add_sub_track(TrackBuilder::new()).map_err(|e| e.to_string())?);
        }
        Ok(Self { manager, tracks, playing: Vec::new(), track: None, listener: ([0.0; 3], [1.0, 0.0, 0.0]), listener_velocity: [0.0; 3], distance: None, discarded_seen: 0, last_beat: std::time::Instant::now(), stalled_reported: false })
    }
}

impl KiraAudio {
    /// Starts `sound` on `bus`, kept for the bus cuts and, with a `tag`, for [`AudioBackend::stop_tag`].
    fn start(&mut self, sound: &Sound, bus: Bus, motion: Option<SourceMotion>, tag: Option<u32>, source: Option<Source>, looped: bool) {
        self.start_frames(sound, frames(&sound.frames), bus, motion, tag, source, looped);
    }

    #[allow(clippy::too_many_arguments)]
    fn start_frames(&mut self, sound: &Sound, frames: Arc<[Frame]>, bus: Bus, motion: Option<SourceMotion>, tag: Option<u32>, source: Option<Source>, looped: bool) {
        let mut settings = StaticSoundSettings::new();
        if let Some(m) = &motion {
            // Pan by the listener's right vector and fade with distance.
            let (gain, pan, rate) = self.mix(m, source);
            settings = settings.panning(Panning(pan)).volume(db(gain)).playback_rate(f64::from(rate));
        }
        if looped {
            settings = settings.loop_region(..).volume(Decibels::SILENCE);
        }
        let data = StaticSoundData { sample_rate: sound.sample_rate, frames, settings, slice: None };
        self.playing.retain(|v| v.handle.state() != PlaybackState::Stopped);
        if let Some(t) = self.tracks.get_mut(&bus) {
            match t.play(data) {
                Ok(handle) => self.playing.push(Voice { bus, tag, handle, motion, source, looped }),
                Err(e) => warn!("audio: playing {:?} failed: {e}", sound.name),
            }
        }
    }

    fn mix(&self, m: &SourceMotion, source: Option<Source>) -> (f32, f32, f32) {
        let model = self.distance.map(|d| d.reaching(source.map_or(1, |s| s.range)));
        voice_mix(model.as_ref(), self.listener, self.listener_velocity, m)
    }

    /// Places the playing positional sounds `of` again: level, pan and pitch.
    fn place_again(&mut self, of: impl Fn(&Voice) -> bool) {
        let modelled = self.distance.is_some_and(|m| m.doppler.is_some());
        let mixes: Vec<_> = self
            .playing
            .iter()
            .map(|v| v.motion.as_ref().filter(|_| of(v) && placed_again(modelled, v.source)).map(|m| self.mix(m, v.source)))
            .collect();
        for (v, mix) in self.playing.iter_mut().zip(mixes) {
            let Some((gain, pan, rate)) = mix else { continue };
            v.handle.set_playback_rate(f64::from(rate), Tween::default());
            if !v.looped {
                v.handle.set_volume(db(gain), Tween::default());
                v.handle.set_panning(Panning(pan), Tween::default());
            }
        }
    }
}

/// A sound that stands at `at` and is heard.
fn still(at: [f32; 3]) -> SourceMotion {
    SourceMotion { at, velocity: [0.0; 3], heard: true }
}

fn db(v: f32) -> Decibels {
    if v <= 0.001 { Decibels::SILENCE } else { Decibels(20.0 * v.log10()) }
}

impl AudioBackend for KiraAudio {
    fn name(&self) -> &'static str {
        "kira"
    }

    /// A music track is minutes long: its samples are laid out for the device on a worker thread, and
    /// [`AudioBackend::advance`] starts it.
    fn play(&mut self, sound: &Sound, bus: Bus, at: Option<[f32; 3]>) {
        if bus == Bus::Music
            && let Some(workers) = AsyncComputeTaskPool::try_get()
        {
            let samples = sound.frames.clone();
            self.track = Some((sound.clone(), workers.spawn(async move { frames(&samples) })));
            return;
        }
        self.start(sound, bus, at.map(still), None, None, false);
    }

    fn advance(&mut self, _seconds: f64) {
        if self.track.as_ref().is_some_and(|(_, task)| task.is_finished())
            && let Some((sound, task)) = self.track.take()
        {
            self.start_frames(&sound, future::block_on(task), Bus::Music, None, None, None, false);
        }
    }

    fn play_tagged(&mut self, tag: u32, sound: &Sound, bus: Bus, at: Option<[f32; 3]>) {
        self.start(sound, bus, at.map(still), Some(tag), None, false);
    }

    fn play_from(&mut self, source: Source, sound: &Sound, bus: Bus, at: [f32; 3], heard: bool) {
        let muted = self.playing.iter().filter(|v| v.handle.state() != PlaybackState::Stopped && v.motion.is_some_and(|m| !m.heard)).count();
        if !starts(heard, muted) {
            return;
        }
        self.start(sound, bus, Some(SourceMotion { heard, ..still(at) }), None, Some(source), false);
    }

    fn stop_source(&mut self, source: Source) {
        self.playing.retain_mut(|v| {
            if v.source == Some(source) {
                v.handle.stop(Tween::default());
            }
            v.source != Some(source)
        });
    }

    fn sources(&self) -> Vec<Source> {
        let mut out: Vec<Source> = self.playing.iter().filter(|v| v.handle.state() != PlaybackState::Stopped).filter_map(|v| v.source).collect();
        out.sort_unstable();
        out.dedup();
        out
    }

    fn set_source(&mut self, source: Source, motion: SourceMotion) {
        for v in self.playing.iter_mut().filter(|v| v.source == Some(source)) {
            v.motion = Some(motion);
        }
        self.place_again(|v| v.source == Some(source));
    }

    fn stop_tag(&mut self, tag: u32) {
        self.playing.retain_mut(|v| {
            if v.tag == Some(tag) {
                v.handle.stop(Tween::default());
            }
            v.tag != Some(tag)
        });
    }

    fn fade_tag(&mut self, tag: u32, secs: f32) {
        let tween = Tween { duration: std::time::Duration::from_secs_f32(secs.max(0.0)), ..Tween::default() };
        for v in self.playing.iter_mut().filter(|v| v.tag == Some(tag)) {
            v.handle.stop(tween);
        }
    }

    fn play_stream(&mut self, stream: &PcmStream, bus: Bus) {
        let Some(t) = self.tracks.get_mut(&bus) else { return };
        match t.play(StreamData(stream.clone())) {
            Ok(()) => stream.mark_attached(),
            Err(e) => warn!("audio: starting a movie's sound failed: {e}"),
        }
    }

    fn bus_busy(&self, bus: Bus) -> bool {
        self.playing.iter().any(|v| v.bus == bus && v.handle.state() != PlaybackState::Stopped)
    }

    fn set_bus_volume(&mut self, bus: MixBus, volume: f32) {
        let v = db(volume);
        let t = Tween::default();
        for (at, track) in &mut self.tracks {
            if MixBus::from(*at) == bus {
                track.set_volume(v, t);
            }
        }
        if bus == MixBus::Master {
            self.manager.main_track().set_volume(v, t);
        }
    }

    fn stop_all(&mut self) {
        self.track = None;
        for v in &mut self.playing {
            v.handle.stop(Tween::default());
        }
        // A stop can fade asynchronously. Retain voice handles until Kira
        // reports Stopped so a replacement cannot overlap the fading line.
        self.playing.retain(|v| v.bus == Bus::Voice && v.handle.state() != PlaybackState::Stopped);
    }

    fn stop_bus(&mut self, bus: Bus) {
        if bus == Bus::Music {
            self.track = None;
        }
        self.playing.retain_mut(|v| {
            if v.bus == bus {
                v.handle.stop(Tween::default());
            }
            v.bus != bus || (bus == Bus::Voice && v.handle.state() != PlaybackState::Stopped)
        });
    }

    fn fade_bus(&mut self, bus: Bus, secs: f32) {
        if bus == Bus::Music {
            self.track = None;
        }
        let tween = Tween { duration: std::time::Duration::from_secs_f32(secs.max(0.0)), ..Tween::default() };
        for v in self.playing.iter_mut().filter(|v| v.bus == bus) {
            v.handle.stop(tween);
        }
    }

    fn set_listener(&mut self, pos: [f32; 3], right: [f32; 3]) {
        self.listener = (pos, right);
    }

    fn set_listener_velocity(&mut self, velocity: [f32; 3]) {
        self.listener_velocity = velocity;
        self.place_again(|_| true);
    }

    fn set_distance_model(&mut self, model: Option<DistanceModel>) {
        self.distance = model;
    }

    fn play_loop(&mut self, tag: u32, sound: &Sound, bus: Bus) {
        self.start(sound, bus, None, Some(tag), None, true);
    }

    fn place_loop(&mut self, tag: u32, at: [f32; 3]) {
        for v in self.playing.iter_mut().filter(|v| v.looped && v.tag == Some(tag)) {
            v.motion = Some(still(at));
        }
    }

    fn mix_tag(&mut self, tag: u32, gain: f32, pan: f32) {
        let tween = Tween { duration: std::time::Duration::from_millis(50), ..Tween::default() };
        for v in self.playing.iter_mut().filter(|v| v.tag == Some(tag)) {
            v.handle.set_volume(db(gain), tween);
            v.handle.set_panning(Panning(pan.clamp(-1.0, 1.0)), tween);
        }
    }

    /// cpal's error callback pushes into a 64-slot ring that kira's own thread forwards into
    /// a second ring; neither logs, and overflow is only counted. Here the second is drained.
    fn poll_errors(&mut self, max: usize, out: &mut Vec<StreamFault>) -> u64 {
        use kira::backend::cpal::cpal::ErrorKind;
        let backend = self.manager.backend_mut();
        for _ in 0..max {
            let Some(e) = backend.pop_error() else { break };
            let benign = matches!(e.kind(), ErrorKind::Xrun | ErrorKind::DeviceChanged | ErrorKind::RealtimeDenied);
            out.push(StreamFault { message: e.to_string(), benign });
        }
        // Liveness: kira's thread restarts a lost stream itself and panics (silently) if that
        // fails, which would leave no error at all. Every audio callback posts a CPU reading.
        let mut beat = false;
        for _ in 0..256 {
            if backend.pop_cpu_usage().is_none() {
                break;
            }
            beat = true;
        }
        if beat {
            self.last_beat = std::time::Instant::now();
            self.stalled_reported = false;
        } else if !self.stalled_reported && self.last_beat.elapsed() > std::time::Duration::from_secs(3) {
            self.stalled_reported = true;
            out.push(StreamFault { message: "the output stream stopped calling back".to_owned(), benign: false });
        }
        let total = backend.num_stream_errors_discarded().unwrap_or(0);
        let fresh = total.saturating_sub(self.discarded_seen);
        self.discarded_seen = total;
        fresh
    }
}

/// A movie's audio as a `kira` sound: pulls from the stream and resamples it
/// (linear) to the device rate. Silent while the stream is starved; finished
/// when it is drained or cancelled.
struct StreamData(PcmStream);

impl SoundData for StreamData {
    type Error = std::convert::Infallible;
    type Handle = ();

    fn into_sound(self) -> Result<(Box<dyn kira::sound::Sound>, ()), Self::Error> {
        let rate = self.0.sample_rate() as f64;
        Ok((Box::new(StreamSound { stream: self.0, rate, local: vec![[0.0; 2]; 512], len: 0, at: 0, a: [0.0; 2], b: [0.0; 2], frac: 1.0 }), ()))
    }
}

struct StreamSound {
    stream: PcmStream,
    rate: f64,
    local: Vec<[f32; 2]>,
    len: usize,
    at: usize,
    a: [f32; 2],
    b: [f32; 2],
    /// Position between `a` and `b`; `>= 1` means the next source frame is needed.
    frac: f64,
}

impl StreamSound {
    fn next_source(&mut self) -> Option<[f32; 2]> {
        if self.at >= self.len {
            self.len = self.stream.pull(&mut self.local);
            self.at = 0;
            if self.len == 0 {
                return None;
            }
        }
        let f = self.local[self.at];
        self.at += 1;
        Some(f)
    }
}

impl kira::sound::Sound for StreamSound {
    fn process(&mut self, out: &mut [Frame], dt: f64, _info: &kira::info::Info) {
        let step = dt * self.rate;
        for o in out {
            while self.frac >= 1.0 {
                match self.next_source() {
                    Some(f) => {
                        self.a = self.b;
                        self.b = f;
                        self.frac -= 1.0;
                    }
                    None => break,
                }
            }
            if self.frac >= 1.0 {
                *o = Frame::ZERO; // starved: hold the clock until data arrives
                continue;
            }
            let t = self.frac as f32;
            *o = Frame::new(self.a[0] + (self.b[0] - self.a[0]) * t, self.a[1] + (self.b[1] - self.a[1]) * t);
            self.frac += step;
        }
    }

    fn finished(&self) -> bool {
        self.stream.is_cancelled() || (self.stream.is_drained() && self.at >= self.len && self.frac >= 1.0)
    }
}

#[cfg(test)]
mod distance_tests {
    use super::*;

    #[test]
    fn the_audio_odf_model_fades_by_inverse_distance_between_its_limits() {
        let m = DistanceModel { min: 50.0, max: 3000.0, rolloff: 0.15, fade: Fade::Inverse, doppler: None };
        assert_eq!(m.gain(0.0), 1.0);
        assert_eq!(m.gain(50.0), 1.0);
        assert!((m.gain(1000.0) - 50.0 / (50.0 + 0.15 * 950.0)).abs() < 1e-6);
        // No further fade beyond the maximum distance.
        assert_eq!(m.gain(9000.0), m.gain(3000.0));
        // Without a model, STA64's own fade: 20 dB down at the fall-off distance.
        let listener = ([0.0; 3], [1.0, 0.0, 0.0]);
        let (gain, pan) = place(None, listener, [FALLOFF, 0.0, 0.0]);
        assert!((gain - 0.1).abs() < 1e-6 && (pan - 1.0).abs() < 1e-6, "{gain} {pan}");
        assert!((place(Some(&m), listener, [1000.0, 0.0, 0.0]).0 - m.gain(1000.0)).abs() < 1e-6);
    }

    #[test]
    fn a_sound_of_twice_the_range_is_as_loud_twice_as_far_away() {
        for fade in [Fade::Inverse, Fade::Square] {
            let m = DistanceModel { min: 50.0, max: 3000.0, rolloff: 0.15, fade, doppler: None };
            for d in [10.0, 700.0, 2900.0] {
                assert!((m.reaching(2).gain(2.0 * d) - m.gain(d)).abs() < 1e-5, "{fade:?} {d}");
            }
            assert_eq!(m.reaching(1), m);
        }
    }

    #[test]
    fn a_limited_number_of_sounds_start_muted_and_one_that_is_heard_always_starts() {
        assert!(starts(false, MUTED_VOICES - 1) && !starts(false, MUTED_VOICES));
        assert!(starts(true, MUTED_VOICES));
    }

    fn params(distance: f32, doppler: f32) -> sta_assets::audio::AudioParams {
        sta_assets::audio::AudioParams { distance_factor: distance, doppler_factor: doppler, ..Default::default() }
    }

    fn doppler(profile: sta_content::Profile, distance: f32, factor: f32) -> Doppler {
        Doppler::for_profile(profile, &params(distance, factor)).unwrap()
    }

    /// The rate of a sound 500 units ahead on the X axis, the listener moving at `vl` and the source at `vs` along it.
    fn along_x(d: &Doppler, vl: f32, vs: f32) -> f32 {
        d.rate([0.0; 3], [vl, 0.0, 0.0], [500.0, 0.0, 0.0], [vs, 0.0, 0.0])
    }

    #[test]
    fn doppler_raises_the_pitch_of_an_approach_and_lowers_it_of_a_recession() {
        use sta_content::Profile;
        for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            let d = doppler(profile, 0.25, 1.0);
            assert!(along_x(&d, 50.0, 0.0) > 1.0, "{profile:?}: listener closing in");
            assert!(along_x(&d, -50.0, 0.0) < 1.0, "{profile:?}: listener leaving");
            assert!(along_x(&d, 0.0, -50.0) > 1.0, "{profile:?}: source approaching");
            assert!(along_x(&d, 0.0, 50.0) < 1.0, "{profile:?}: source receding");
            // Motion across the line between them, or none, leaves the pitch alone.
            assert_eq!(d.rate([0.0; 3], [0.0, 0.0, 80.0], [500.0, 0.0, 0.0], [0.0, 60.0, 0.0]), 1.0, "{profile:?}");
            assert_eq!(along_x(&d, 0.0, 0.0), 1.0, "{profile:?}");
            // A factor of 0 means no shift.
            assert_eq!(along_x(&doppler(profile, 0.25, 0.0), 50.0, -50.0), 1.0, "{profile:?}");
        }
    }

    #[test]
    fn doppler_follows_each_sound_systems_speed_of_sound() {
        use sta_content::Profile;
        // DirectSound: `distanceFactor` is metres per unit, so a larger one shortens the speed of sound in units
        // and strengthens the shift; FMOD: units per metre, so a larger one weakens it.
        let ds = |f| along_x(&doppler(Profile::Sta2Classic, f, 1.0), 20.0, 0.0);
        let fmod = |f| along_x(&doppler(Profile::Fo4, f, 1.0), 20.0, 0.0);
        assert!(ds(0.2) > ds(0.02) && ds(0.02) > 1.0);
        assert!(fmod(0.25) > fmod(4.0) && fmod(4.0) > 1.0);
        let c = |p, f| doppler(p, f, 1.0).speed_of_sound().unwrap();
        assert!((c(Profile::Sta2Classic, 0.02) - DIRECTSOUND_SPEED_OF_SOUND / 0.02).abs() < 1e-2);
        assert!((c(Profile::Fo4, 0.25) - FMOD_SPEED_OF_SOUND * 0.25).abs() < 1e-4);
        // The shift scales with the Doppler factor.
        let weak = along_x(&doppler(Profile::Fo4, 0.25, 0.02), 50.0, 0.0);
        let strong = along_x(&doppler(Profile::Fo4, 0.25, 0.2), 50.0, 0.0);
        assert!(1.0 < weak && weak < strong);
        // Stock's rate stays within STA64's bounds, and a factor that leaves no speed of sound shifts nothing.
        assert_eq!(along_x(&doppler(Profile::Sta2Classic, 4.0, 1.0), -1.0e6, 0.0), DIRECTSOUND_RATE_BOUNDS.0);
        assert_eq!(along_x(&doppler(Profile::Sta2Classic, 4.0, 1.0), 0.0, -1.0e6), DIRECTSOUND_RATE_BOUNDS.1);
        assert_eq!(along_x(&doppler(Profile::Fo4, 0.0, 1.0), 50.0, 0.0), 1.0);
    }

    #[test]
    fn fmods_pitch_is_linear_in_the_closing_speed_with_no_octave_bound() {
        use sta_content::Profile;
        for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            let d = doppler(profile, 0.25, 1.0);
            let c = d.speed_of_sound().unwrap();
            // Either side's motion counts the same, and both add up.
            for closing in [-0.75, -0.2, 0.1, 0.8, 2.5, 7.0] {
                for (vl, vs) in [(closing, 0.0), (0.0, -closing), (closing / 2.0, -closing / 2.0)] {
                    let rate = along_x(&d, vl * c, vs * c);
                    assert!((rate - (1.0 + closing)).abs() < 1e-3, "{profile:?} {closing}: {rate}");
                }
            }
            // Receding at or past the speed of sound: the sound stands still, never backwards.
            assert_eq!(along_x(&d, 0.0, c), 0.0, "{profile:?}");
            assert_eq!(along_x(&d, 0.0, 1.0e9), 0.0, "{profile:?}");
            // What no device can play is held, and no bad number gets through.
            assert_eq!(along_x(&d, 0.0, -1.0e12), MAX_RATE, "{profile:?}");
            assert_eq!(along_x(&d, 0.0, f32::NAN), 1.0, "{profile:?}");
            assert_eq!(along_x(&doppler(profile, 0.25, 0.0), 0.0, -1.0e12), 1.0, "{profile:?}: factor 0");
            assert_eq!(along_x(&doppler(profile, 0.25, f32::INFINITY), 10.0, 0.0), 1.0, "{profile:?}");
        }
        // Roots holds each part of the listener's velocity, so a jump of the camera shifts no more than the clamp.
        let d = doppler(Profile::Fo4, 0.25, 0.01);
        assert_eq!(along_x(&d, 1.0e6, 0.0), along_x(&d, FO4_LISTENER_CLAMP, 0.0));
    }

    #[test]
    fn fleet_operations_four_lowers_the_listener_in_the_normal_view() {
        use sta_content::Profile;
        for profile in [Profile::FleetOps4, Profile::Fo4] {
            assert_eq!(listener_height(Some(profile), 1000.0, true), 1000.0 * FO4_LISTENER_HEIGHT);
            assert_eq!(listener_height(Some(profile), 1000.0, false), 1000.0);
        }
        for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::Native] {
            assert_eq!(listener_height(Some(profile), 1000.0, true), 1000.0, "{profile:?}");
        }
    }

    #[test]
    fn fleet_operations_four_fades_by_the_square_to_silence_at_the_maximum_distance() {
        use sta_content::Profile;
        let p = sta_assets::audio::AudioParams { minimum_distance_3d: 200.0, maximum_distance_3d: 1200.0, rolloff_factor: 0.5, ..Default::default() };
        for profile in [Profile::FleetOps4, Profile::Fo4] {
            let m = DistanceModel::from_params(&p, Some(profile));
            for (d, want) in [(0.0, 1.0), (200.0, 1.0), (450.0, 0.5625), (700.0, 0.25), (1100.0, 0.01), (1200.0, 0.0), (9000.0, 0.0)] {
                assert!((m.gain(d) - want).abs() < 1e-5, "{profile:?} {d}: {}", m.gain(d));
            }
            // The roll-off factor has no part in it.
            let steep = DistanceModel::from_params(&sta_assets::audio::AudioParams { rolloff_factor: 9.0, ..p }, Some(profile));
            assert_eq!(steep.gain(700.0), m.gain(700.0));
            assert_eq!(DistanceModel { max: 100.0, ..m }.gain(5000.0), 1.0, "a maximum inside the minimum: no fade");
        }
        for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::Native] {
            let m = DistanceModel::from_params(&p, Some(profile));
            assert!((m.gain(700.0) - 200.0 / 450.0).abs() < 1e-6 && m.gain(9000.0) > 0.0, "{profile:?}");
        }
    }

    #[test]
    fn a_sound_of_an_object_is_placed_again_without_an_audio_odf_too() {
        assert!(placed_again(false, Some(Source { id: 3, range: 1 })) && placed_again(true, None) && !placed_again(false, None));
        let at = |heard| voice_mix(None, ([0.0; 3], [1.0, 0.0, 0.0]), [0.0; 3], &SourceMotion { at: [100.0, 0.0, 0.0], velocity: [9.0, 0.0, 0.0], heard });
        assert!(at(true).0 > 0.0 && at(true).2 == 1.0);
        assert_eq!(at(false).0, 0.0);
    }

    #[test]
    fn a_sound_that_is_not_heard_is_silent_and_keeps_its_place() {
        let m = DistanceModel { min: 50.0, max: 3000.0, rolloff: 0.15, fade: Fade::Inverse, doppler: Some(doppler(sta_content::Profile::Fo4, 0.25, 1.0)) };
        let listener = ([0.0; 3], [1.0, 0.0, 0.0]);
        let heard = SourceMotion { at: [400.0, 0.0, 0.0], velocity: [-17.0, 0.0, 0.0], heard: true };
        let (gain, pan, rate) = voice_mix(Some(&m), listener, [0.0; 3], &heard);
        assert!(gain > 0.0 && pan > 0.0 && rate > 1.0, "{gain} {pan} {rate}");
        assert_eq!(voice_mix(Some(&m), listener, [0.0; 3], &SourceMotion { heard: false, ..heard }), (0.0, pan, rate));
    }

    #[test]
    fn each_game_bounds_the_listener_velocity_its_own_way() {
        use sta_content::Profile;
        let fast = [6_000.0, -7_000.0, 10.0];
        assert_eq!(doppler(Profile::Sta2Classic, 0.02, 1.0).listener_velocity(fast), fast);
        assert_eq!(doppler(Profile::Fo4, 0.25, 0.02).listener_velocity(fast), [FO4_LISTENER_CLAMP, -FO4_LISTENER_CLAMP, 10.0]);
        assert_eq!(doppler(Profile::FleetOps4, 0.25, 0.02).listener_velocity(fast), [FO4_LISTENER_CLAMP, -FO4_LISTENER_CLAMP, 10.0]);
        assert_eq!(doppler(Profile::Fo3, 1.0, 0.02).listener_velocity(fast), fast);
        assert_eq!(doppler(Profile::Fo3, 1.0, 0.02).listener_velocity([FO3_LISTENER_DROP + 1.0, 0.0, 0.0]), [0.0; 3]);
        // Armada I and Native shift nothing (INTERIM for Armada I).
        for profile in [Profile::Sta1Classic, Profile::Native] {
            assert_eq!(Doppler::for_profile(profile, &params(0.02, 1.0)), None, "{profile:?}");
        }
    }
}
