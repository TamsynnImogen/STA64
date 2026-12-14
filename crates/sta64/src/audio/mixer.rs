//! Backend trait, buses, volumes and the real `kira` backend.

use std::collections::HashMap;
use std::sync::Arc;

use bevy::prelude::*;
use kira::sound::{PlaybackState, SoundData};
use kira::sound::static_sound::{StaticSoundData, StaticSoundHandle, StaticSoundSettings};
use kira::track::{TrackBuilder, TrackHandle};
use kira::{AudioManager, AudioManagerSettings, Decibels, DefaultBackend, Frame, Panning, Tween};

use crate::media::PcmStream;
use crate::sim_link::Bus;

/// Mixer buses: the four `PlaySound` buses plus the master they all route to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MixBus {
    Master,
    Music,
    Sfx,
    Voice,
    Ui,
}

impl MixBus {
    pub const ALL: [MixBus; 5] = [MixBus::Master, MixBus::Music, MixBus::Sfx, MixBus::Voice, MixBus::Ui];
}

impl From<Bus> for MixBus {
    fn from(b: Bus) -> Self {
        match b {
            Bus::Music => MixBus::Music,
            Bus::Sfx => MixBus::Sfx,
            Bus::Voice => MixBus::Voice,
            Bus::Ui => MixBus::Ui,
        }
    }
}

/// Linear volumes (0 = silent, 1 = full); defaults until a settings struct exists.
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
            MixBus::Music => self.music,
            MixBus::Sfx => self.sfx,
            MixBus::Voice => self.voice,
            MixBus::Ui => self.ui,
        }
    }
}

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
    /// Listener position and its right-hand direction.
    fn set_listener(&mut self, pos: [f32; 3], right: [f32; 3]);
    /// How positional sounds fade with distance from now on; `None`: STA64's own fade (no `audio.odf`).
    fn set_distance_model(&mut self, _model: Option<DistanceModel>) {}
    /// Starts `sound` looping on `bus`, silent until [`AudioBackend::mix_tag`] sets its level; stopped by
    /// [`AudioBackend::stop_tag`]. The default plays nothing.
    fn play_loop(&mut self, _tag: u32, _sound: &Sound, _bus: Bus) {}
    /// Sets the gain (linear, 0 to 1) and the pan (-1 left to 1 right) of the loop played with `tag`.
    fn mix_tag(&mut self, _tag: u32, _gain: f32, _pan: f32) {}
    /// Move up to `max` queued stream errors into `out` (never blocks, never logs) and return
    /// how many more the device dropped unreported since the last call. Devices without an
    /// error channel report nothing. [`Resilient`](super::resilient::Resilient) polls this.
    fn poll_errors(&mut self, _max: usize, _out: &mut Vec<StreamFault>) -> u64 {
        0
    }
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

/// How a positional sound fades with distance: `audio.odf`'s `minimumDistance3D`, `maximumDistance3D` and
/// `rolloffFactor`, as the engines hand them to their 3D sound system (read from the executables and hooks, static).
/// The fade is the inverse-distance rule both systems use: full volume within the minimum distance, then
/// `min / (min + rolloff x (d - min))`, no further fade beyond the maximum distance (inferred from those systems'
/// documented models; not measured on the running original).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DistanceModel {
    pub min: f32,
    pub max: f32,
    pub rolloff: f32,
}

impl DistanceModel {
    /// From `audio.odf`.
    pub fn from_params(p: &sta_assets::audio::AudioParams) -> Self {
        Self { min: p.minimum_distance_3d, max: p.maximum_distance_3d, rolloff: p.rolloff_factor }
    }

    /// The linear gain at `dist` map units.
    pub fn gain(&self, dist: f32) -> f32 {
        let min = self.min.max(1e-3);
        let d = dist.max(0.0).clamp(min, self.max.max(min));
        min / (min + self.rolloff.max(0.0) * (d - min))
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

/// Real output through `kira`: one sub-track per bus, all routed to the main (master) track.
pub struct KiraAudio {
    manager: AudioManager<DefaultBackend>,
    tracks: HashMap<Bus, TrackHandle>,
    /// What plays, with the tag of a stream a script may stop by itself (its message id).
    playing: Vec<(Bus, Option<u32>, StaticSoundHandle)>,
    listener: ([f32; 3], [f32; 3]),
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
        for bus in [Bus::Music, Bus::Sfx, Bus::Voice, Bus::Ui] {
            tracks.insert(bus, manager.add_sub_track(TrackBuilder::new()).map_err(|e| e.to_string())?);
        }
        Ok(Self { manager, tracks, playing: Vec::new(), listener: ([0.0; 3], [1.0, 0.0, 0.0]), distance: None, discarded_seen: 0, last_beat: std::time::Instant::now(), stalled_reported: false })
    }
}

impl KiraAudio {
    /// Starts `sound` on `bus`, kept for the bus cuts and, with a `tag`, for [`AudioBackend::stop_tag`].
    fn start(&mut self, sound: &Sound, bus: Bus, at: Option<[f32; 3]>, tag: Option<u32>) {
        self.start_with(sound, bus, at, tag, false);
    }

    fn start_with(&mut self, sound: &Sound, bus: Bus, at: Option<[f32; 3]>, tag: Option<u32>, looped: bool) {
        let frames: Arc<[Frame]> = sound.frames.iter().map(|f| Frame::new(f[0], f[1])).collect();
        let mut settings = StaticSoundSettings::new();
        if let Some(p) = at {
            // Pan by the listener's right vector and fade with distance.
            let (gain, pan) = place(self.distance.as_ref(), self.listener, p);
            settings = settings.panning(Panning(pan)).volume(db(gain));
        }
        if looped {
            settings = settings.loop_region(..).volume(Decibels::SILENCE);
        }
        let data = StaticSoundData { sample_rate: sound.sample_rate, frames, settings, slice: None };
        self.playing.retain(|(_, _, h)| h.state() != PlaybackState::Stopped);
        if let Some(t) = self.tracks.get_mut(&bus) {
            match t.play(data) {
                Ok(h) => self.playing.push((bus, tag, h)),
                Err(e) => warn!("audio: playing {:?} failed: {e}", sound.name),
            }
        }
    }
}

fn db(v: f32) -> Decibels {
    if v <= 0.001 { Decibels::SILENCE } else { Decibels(20.0 * v.log10()) }
}

impl AudioBackend for KiraAudio {
    fn name(&self) -> &'static str {
        "kira"
    }

    fn play(&mut self, sound: &Sound, bus: Bus, at: Option<[f32; 3]>) {
        self.start(sound, bus, at, None);
    }

    fn play_tagged(&mut self, tag: u32, sound: &Sound, bus: Bus, at: Option<[f32; 3]>) {
        self.start(sound, bus, at, Some(tag));
    }

    fn stop_tag(&mut self, tag: u32) {
        self.playing.retain_mut(|(_, t, h)| {
            if *t == Some(tag) {
                h.stop(Tween::default());
            }
            *t != Some(tag)
        });
    }

    fn fade_tag(&mut self, tag: u32, secs: f32) {
        let tween = Tween { duration: std::time::Duration::from_secs_f32(secs.max(0.0)), ..Tween::default() };
        for (_, t, h) in &mut self.playing {
            if *t == Some(tag) {
                h.stop(tween);
            }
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
        self.playing.iter().any(|(b, _, handle)| *b == bus && handle.state() != PlaybackState::Stopped)
    }

    fn set_bus_volume(&mut self, bus: MixBus, volume: f32) {
        let v = db(volume);
        let t = Tween::default();
        match bus {
            MixBus::Master => self.manager.main_track().set_volume(v, t),
            MixBus::Music => self.tracks.get_mut(&Bus::Music).unwrap().set_volume(v, t),
            MixBus::Sfx => self.tracks.get_mut(&Bus::Sfx).unwrap().set_volume(v, t),
            MixBus::Voice => self.tracks.get_mut(&Bus::Voice).unwrap().set_volume(v, t),
            MixBus::Ui => self.tracks.get_mut(&Bus::Ui).unwrap().set_volume(v, t),
        }
    }

    fn stop_all(&mut self) {
        for (_, _, h) in &mut self.playing {
            h.stop(Tween::default());
        }
        // A stop can fade asynchronously. Retain voice handles until Kira
        // reports Stopped so a replacement cannot overlap the fading line.
        self.playing.retain(|(bus, _, h)| *bus == Bus::Voice && h.state() != PlaybackState::Stopped);
    }

    fn stop_bus(&mut self, bus: Bus) {
        self.playing.retain_mut(|(b, _, h)| {
            if *b == bus {
                h.stop(Tween::default());
            }
            *b != bus || (bus == Bus::Voice && h.state() != PlaybackState::Stopped)
        });
    }

    fn set_listener(&mut self, pos: [f32; 3], right: [f32; 3]) {
        self.listener = (pos, right);
    }

    fn set_distance_model(&mut self, model: Option<DistanceModel>) {
        self.distance = model;
    }

    fn play_loop(&mut self, tag: u32, sound: &Sound, bus: Bus) {
        self.start_with(sound, bus, None, Some(tag), true);
    }

    fn mix_tag(&mut self, tag: u32, gain: f32, pan: f32) {
        let tween = Tween { duration: std::time::Duration::from_millis(50), ..Tween::default() };
        for (_, t, h) in &mut self.playing {
            if *t == Some(tag) {
                h.set_volume(db(gain), tween);
                h.set_panning(Panning(pan.clamp(-1.0, 1.0)), tween);
            }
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
        let m = DistanceModel { min: 50.0, max: 3000.0, rolloff: 0.15 };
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
}
