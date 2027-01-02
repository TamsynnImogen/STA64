//! `NullAudio`: records every request instead of making sound (headless runs,
//! CI, tests of everything that sends `PlaySound`).

use std::sync::{Arc, Mutex};

use super::mixer::{AudioBackend, Sound, Source};
use crate::shared::sound::MixBus;
use crate::media::PcmStream;
use crate::sim_link::Bus;

/// One request the backend received.
#[derive(Debug, Clone, PartialEq)]
pub enum Call {
    Play { name: String, bus: Bus, at: Option<[f32; 3]> },
    /// A sound of the object `source`, muted when not `heard`.
    PlayFrom { source: Source, name: String, bus: Bus, at: [f32; 3], heard: bool },
    SetSource { source: Source, motion: super::mixer::SourceMotion },
    StopSource { source: Source },
    /// Where a loop sounds from.
    PlaceLoop { tag: u32, at: [f32; 3] },
    ListenerVelocity([f32; 3]),
    /// A movie's audio stream was attached (`PlayStream` of `sample_rate` Hz).
    PlayStream { sample_rate: u32, bus: Bus },
    /// A script's stream, stoppable by its `tag` ([`Call::StopTag`]).
    PlayTagged { tag: u32, name: String, bus: Bus },
    StopTag { tag: u32 },
    BusVolume { bus: MixBus, volume: f32 },
    StopAll,
    StopBus { bus: Bus },
    FadeBus { bus: Bus, secs: f32 },
    Listener { pos: [f32; 3], right: [f32; 3] },
    /// A loop started by `play_loop`, silent until mixed.
    PlayLoop { tag: u32, name: String, bus: Bus },
    /// A loop's gain and pan.
    MixTag { tag: u32, gain: f32, pan: f32 },
    DistanceModel(Option<super::mixer::DistanceModel>),
}

/// Shared view of the recorded calls; keep it after handing the backend to the mixer.
#[derive(Clone, Default)]
pub struct CallLog(Arc<Mutex<Vec<Call>>>);

impl CallLog {
    pub fn calls(&self) -> Vec<Call> {
        self.0.lock().unwrap().clone()
    }
    /// Take and clear the recorded calls.
    pub fn drain(&self) -> Vec<Call> {
        std::mem::take(&mut *self.0.lock().unwrap())
    }
}

#[derive(Default)]
pub struct NullAudio {
    log: CallLog,
    voice_remaining: f64,
    streams: Vec<PcmStream>,
    /// Every object that ever sounded: a silent device has no sound's end to go by.
    sources: Vec<Source>,
}

impl NullAudio {
    pub fn new() -> (Self, CallLog) {
        let log = CallLog::default();
        (Self { log: log.clone(), voice_remaining: 0.0, streams: Vec::new(), sources: Vec::new() }, log)
    }
    fn push(&self, c: Call) {
        self.log.0.lock().unwrap().push(c);
    }
}

impl AudioBackend for NullAudio {
    fn name(&self) -> &'static str {
        "null"
    }
    fn play(&mut self, sound: &Sound, bus: Bus, at: Option<[f32; 3]>) {
        if bus == Bus::Voice {
            self.voice_remaining = if sound.sample_rate == 0 { 0.0 } else { sound.frames.len() as f64 / sound.sample_rate as f64 };
        }
        self.push(Call::Play { name: sound.name.clone(), bus, at });
    }
    fn play_tagged(&mut self, tag: u32, sound: &Sound, bus: Bus, _at: Option<[f32; 3]>) {
        self.push(Call::PlayTagged { tag, name: sound.name.clone(), bus });
    }
    fn play_from(&mut self, source: Source, sound: &Sound, bus: Bus, at: [f32; 3], heard: bool) {
        if !self.sources.contains(&source) {
            self.sources.push(source);
        }
        self.push(Call::PlayFrom { source, name: sound.name.clone(), bus, at, heard });
    }
    fn sources(&self) -> Vec<Source> {
        self.sources.clone()
    }
    fn set_source(&mut self, source: Source, motion: super::mixer::SourceMotion) {
        self.push(Call::SetSource { source, motion });
    }
    fn stop_source(&mut self, source: Source) {
        self.sources.retain(|s| *s != source);
        self.push(Call::StopSource { source });
    }
    fn place_loop(&mut self, tag: u32, at: [f32; 3]) {
        self.push(Call::PlaceLoop { tag, at });
    }
    fn set_listener_velocity(&mut self, velocity: [f32; 3]) {
        self.push(Call::ListenerVelocity(velocity));
    }
    fn stop_tag(&mut self, tag: u32) {
        self.push(Call::StopTag { tag });
    }
    fn play_stream(&mut self, stream: &PcmStream, bus: Bus) {
        stream.mark_attached();
        self.streams.push(stream.clone());
        self.push(Call::PlayStream { sample_rate: stream.sample_rate(), bus });
    }
    fn bus_busy(&self, bus: Bus) -> bool {
        bus == Bus::Voice && self.voice_remaining > 0.0
    }
    fn advance(&mut self, seconds: f64) {
        if seconds.is_finite() && seconds > 0.0 {
            // A silent device consumes streams in real time, so movies keep their clock.
            self.streams.retain(|s| !s.is_cancelled() && !s.is_drained());
            let mut sink = [[0.0f32; 2]; 1024];
            for s in &self.streams {
                let mut want = (seconds * s.sample_rate() as f64).round() as usize;
                while want > 0 {
                    let n = s.pull(&mut sink[..want.min(1024)]);
                    if n == 0 {
                        break;
                    }
                    want -= n;
                }
            }
            self.voice_remaining = (self.voice_remaining - seconds).max(0.0);
        }
    }
    fn set_bus_volume(&mut self, bus: MixBus, volume: f32) {
        self.push(Call::BusVolume { bus, volume });
    }
    fn stop_all(&mut self) {
        self.voice_remaining = 0.0;
        self.push(Call::StopAll);
    }
    fn stop_bus(&mut self, bus: Bus) {
        if bus == Bus::Voice {
            self.voice_remaining = 0.0;
        }
        self.push(Call::StopBus { bus });
    }
    fn fade_bus(&mut self, bus: Bus, secs: f32) {
        self.push(Call::FadeBus { bus, secs });
    }
    fn set_listener(&mut self, pos: [f32; 3], right: [f32; 3]) {
        self.push(Call::Listener { pos, right });
    }
    fn set_distance_model(&mut self, model: Option<super::mixer::DistanceModel>) {
        self.push(Call::DistanceModel(model));
    }
    fn play_loop(&mut self, tag: u32, sound: &Sound, bus: Bus) {
        self.push(Call::PlayLoop { tag, name: sound.name.clone(), bus });
    }
    fn mix_tag(&mut self, tag: u32, gain: f32, pan: f32) {
        self.push(Call::MixTag { tag, gain, pan });
    }
}
