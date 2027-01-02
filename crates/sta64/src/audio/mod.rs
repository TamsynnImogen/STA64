//! Audio: buses, volumes, `PlaySound` playback (AUD-01, docs/WORKPLAN.md S8/D5).
//!
//! `kira` is used directly. [`AudioPlugin`] drains [`PlaySound`](crate::sim_link::PlaySound)
//! in `GameSet::Audio` and hands the sound to the [`Mixer`]'s backend: [`KiraAudio`]
//! normally, [`NullAudio`] (records calls) when headless or when no sound device
//! opens. Name to sound resolution is `sta_assets::audio` (CON-10): [`BankResolver`]
//! wraps it and `plugins.rs` installs it when there is an install to read. Without
//! one the [`StubResolver`] stays and every sound resolves to nothing (one log
//! line, AUD-06). Generated tones named `audio-test:<hz>` are heard only under
//! `--audio-test` ([`AudioTestTones`]).

// The API is for AUD-02..05 and tests; the binary does not use all of it yet.
#![expect(dead_code, reason = "module-wide for now: this module has items no non-test code uses yet; they are to be removed or given their own expect, item by item")]
#![allow(unused_imports)]

mod ambient;
mod event_gate;
mod mixer;
mod music;
mod null;
mod pause_warning;
mod resilient;
mod rules;
mod sfx;
mod ui;
mod voices;
mod warp_sfx;

use std::collections::HashSet;
use std::sync::Arc;

use bevy::prelude::*;
use bevy::tasks::{AsyncComputeTaskPool, Task, futures_lite::future};
use bevy::time::Real;

pub use ambient::AmbientSound;
pub use event_gate::{Admit, EventGate, EventInfo, Said};
pub use mixer::{
    AudioBackend, DistanceModel, Doppler, KiraAudio, ListenerClamp, Mixer, Sound, SoundSystem, Source,
    SourceMotion, StreamFault,
};
use crate::shared::sound::{MixBus, Volumes};
pub use resilient::{Policy, Resilient};
pub use music::{Context as MusicContext, MusicConfig, MusicPlugin};
pub use null::{Call, CallLog, NullAudio};
pub use sfx::{SfxConfig, SfxNames, SfxPlugin, VoiceLimiter};
pub use ui::{UiContext, UiSound, UiSoundPlugin, UiSounds};
pub use voices::{VoiceConfig, VoiceNames, VoicePlugin};

use crate::app::{GameSet, Mode};
use crate::shared::sound::{ReportsSoundLengths, SoundMute, SoundStarted};
use crate::sim_link::{Bus, EventMarker, EventShow, EventShown, FadeScriptSound, PlayScriptSound, PlaySound, StopScriptSound, StopSounds};

/// Turns a bare sound name into decoded audio.
pub trait SoundResolver: Send + Sync {
    fn resolve(&mut self, name: &str) -> Option<Sound>;

    /// The real bank asks for the context only when it first reports a failure.
    fn resolve_with_context(&mut self, name: &str, _context: &dyn Fn() -> String) -> Option<Sound> {
        self.resolve(name)
    }

    /// Like [`SoundResolver::resolve`] for a music track, which may take several frames to decode: asked for again
    /// until it is ready. The default decodes it at once.
    fn track(&mut self, name: &str) -> Track {
        self.resolve(name).map_or(Track::Missing, Track::Ready)
    }

    /// The decoded copy of the file `name` is not needed for now, unless `keep` is the same file
    /// under another name. Resolvers without a cache ignore it.
    fn forget(&mut self, _name: &str, _keep: &str) {}

    /// The race whose lines event names pick (`federation`, `klingon`, ...); `None` takes
    /// any. [`VoicePlugin`] sets it from the local player's units. Resolvers that do not
    /// know races ignore it.
    fn set_race(&mut self, _race: Option<&str>) {}

    /// The race last given to [`SoundResolver::set_race`].
    fn race(&self) -> Option<String> {
        None
    }

    /// The events table entry named exactly `name`; `None` for a name the table does not have
    /// (or a resolver without tables).
    fn event(&self, _name: &str) -> Option<EventInfo> {
        None
    }

    /// What the event `name` shows beside its sound.
    fn event_show(&self, _name: &str) -> EventShow {
        EventShow::default()
    }

    /// The install's `audio.odf`; `None` when it has none (or the resolver reads no install).
    fn audio_params(&self) -> Option<sta_assets::audio::AudioParams> {
        None
    }

    /// The game the mounted install plays as, which decides how `audio.odf`'s Doppler keys act; `None` when the
    /// resolver reads no install.
    fn profile(&self) -> Option<sta_content::Profile> {
        None
    }

    /// Whether `name` is a sound file the mount has. A resolver that reads no install accepts
    /// every name (it has nothing to check against).
    fn has_sound(&self, _name: &str) -> bool {
        true
    }
}

/// What [`SoundResolver::track`] has of a track.
pub enum Track {
    Ready(Sound),
    /// Being decoded.
    Pending,
    /// There is no such sound, or it does not decode.
    Missing,
}

/// Resolves nothing and says so once: without an install there is no sound data (AUD-06).
#[derive(Default)]
pub struct StubResolver {
    warned: bool,
}

impl SoundResolver for StubResolver {
    fn resolve(&mut self, name: &str) -> Option<Sound> {
        if !std::mem::replace(&mut self.warned, true) {
            info!("audio: no game install, so sound is silent (first request: {name:?})");
        }
        None
    }
}

/// Whether generated `audio-test:<hz>` tones are audible: only for the manual
/// `sta64 --audio-test` check. The plugin sets it from the command line unless a
/// test inserted it first.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AudioTestTones(pub bool);

#[derive(Resource)]
pub struct Resolver(pub Box<dyn SoundResolver>);

/// The real resolver (CON-10): file names and event names through the install's
/// sound tables, decoded once and cached. Owns its own mount of the install
/// (the `Vfs` a viewer holds is a resource the resolver trait cannot reach).
pub struct BankResolver {
    vfs: sta_vfs::Vfs,
    bank: sta_assets::audio::SoundBank,
    /// Race tag for event names (`federation`, `klingon`, ...); `None` takes any.
    pub race: Option<String>,
    /// Rolls the random pick among an event's sounds for the race (the engine picks at random).
    /// Voices are client-side, so a fixed seed and no sync with the sim are fine.
    rng: u64,
    warned: HashSet<String>,
    params: Option<sta_assets::audio::AudioParams>,
    profile: sta_content::Profile,
    /// The music track being decoded, by its file.
    loading: Option<(String, Task<Result<sta_assets::audio::Audio, String>>)>,
}

impl BankResolver {
    pub fn new(vfs: sta_vfs::Vfs) -> Self {
        let profile = sta_content::Profile::detect(&vfs);
        let bank = profile.sound_lookup().bank(&vfs);
        let params = sta_assets::audio::AudioParams::find(&vfs);
        Self { vfs, bank, race: None, rng: 0x9E37_79B9_7F4A_7C15, warned: HashSet::new(), params, profile, loading: None }
    }

    /// The UI sound names this install's `RTS_CFG.h` gives, limited to files it has (AUD-05/06).
    pub fn ui_sounds(&self) -> UiSounds {
        let asked = sta_content::layered::cfg_h(&self.vfs, "RTS_CFG.h").map_or_else(|| UiSounds::from_cfg(&sta_assets::cfg_h::CfgH::parse("")), |c| UiSounds::from_cfg(&c));
        asked.existing(|n| self.has_sound(n))
    }

    /// Mount `root` (+ `active_mod`) as the game's content does, the Roots settings-folder copy of
    /// each mod included (#2230: a mod's own sounds there were found by the content but not by
    /// sound); `None` and a warning when it fails.
    pub fn mount(root: &std::path::Path, active_mod: Option<&str>) -> Option<Self> {
        match sta_content::profile::mount_install(root, active_mod) {
            Ok((vfs, _)) => Some(Self::new(vfs)),
            Err(e) => {
                warn!("audio: cannot mount {} for sound ({e}); sound is off", root.display());
                None
            }
        }
    }
}

impl SoundResolver for BankResolver {
    fn set_race(&mut self, race: Option<&str>) {
        self.race = race.map(str::to_owned);
    }

    fn race(&self) -> Option<String> {
        self.race.clone()
    }

    fn audio_params(&self) -> Option<sta_assets::audio::AudioParams> {
        self.params
    }

    fn profile(&self) -> Option<sta_content::Profile> {
        Some(self.profile)
    }

    fn has_sound(&self, name: &str) -> bool {
        self.bank.find_file(&self.vfs, name).is_some()
    }

    fn forget(&mut self, name: &str, keep: &str) {
        self.bank.forget(&self.vfs, name, keep);
    }

    fn event(&self, name: &str) -> Option<EventInfo> {
        let id = self.bank.events.id(name.trim())?;
        let e = self.bank.events.by_id(id)?;
        Some(EventInfo { id, voice: e.voice, priority: e.priority(), interval: e.trigger_interval(), global: e.global })
    }

    fn event_show(&self, name: &str) -> EventShow {
        self.bank.events.get(name.trim()).map_or_else(EventShow::default, |e| EventShow {
            text: e.text.clone(),
            marker: e.marker.map(|m| EventMarker { radius: m.radius, shrink: m.shrink, time: m.time, color: m.color }),
        })
    }

    fn resolve(&mut self, name: &str) -> Option<Sound> {
        self.resolve_with_context(name, &String::new)
    }

    /// A track not decoded yet is read and decoded on a worker thread: whole tracks are minutes long.
    fn track(&mut self, name: &str) -> Track {
        if let Some((path, false)) = self.bank.file_of(&self.vfs, name)
            && let Some(workers) = AsyncComputeTaskPool::try_get()
        {
            let (_, task) = match self.loading.take().filter(|(loading, _)| *loading == path) {
                Some(running) => running,
                None => {
                    let (vfs, file) = (self.vfs.clone(), path.clone());
                    (path.clone(), workers.spawn(async move { sta_assets::audio::read(&vfs, &file) }))
                }
            };
            if !task.is_finished() {
                self.loading = Some((path, task));
                return Track::Pending;
            }
            self.bank.keep(path, future::block_on(task));
        }
        self.resolve(name).map_or(Track::Missing, Track::Ready)
    }

    fn resolve_with_context(&mut self, name: &str, context: &dyn Fn() -> String) -> Option<Sound> {
        // xorshift64
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        let roll = (self.rng >> 32) as usize;
        // Use the very same variant roll. Extra VFS lookups only run at debug level.
        debug!("sound request={name:?} asset={:?}", self.bank.resolve(&self.vfs, name, self.race.as_deref(), roll)
            .map(|r| self.vfs.provenance(&r.path)));
        match self.bank.audio(&self.vfs, name, self.race.as_deref(), roll) {
            Some(a) => Some(Sound { name: name.to_owned(), sample_rate: a.sample_rate, frames: a.frames.clone() }),
            None => {
                if self.warned.insert(name.to_owned()) {
                    match self.bank.failures.last() {
                        Some((path, why)) if self.bank.resolve(&self.vfs, name, self.race.as_deref(), 0).is_some() => {
                            warn!("audio: {name:?} ({path}) does not decode: {why}{}", context())
                        }
                        _ => info!("audio: no sound named {name:?}{}", context()),
                    }
                }
                None
            }
        }
    }
}

/// A short sine tone with a fade in and out.
pub fn tone(hz: f32) -> Sound {
    let rate = 44_100u32;
    let n = (rate as f32 * 0.4) as usize;
    let frames = (0..n)
        .map(|i| {
            let t = i as f32 / rate as f32;
            let env = (i as f32 / 800.0).min(1.0) * ((n - i) as f32 / 800.0).min(1.0);
            let s = (t * hz * std::f32::consts::TAU).sin() * 0.3 * env;
            [s, s]
        })
        .collect::<Vec<_>>();
    Sound { name: format!("audio-test:{hz}"), sample_rate: rate, frames: Arc::from(frames) }
}

pub(crate) fn builtin(name: &str) -> Option<Sound> {
    tone(name.strip_prefix("audio-test:")?.parse().ok()?).into()
}

/// The backend for a launch mode: Kira with a window, Null without or when the device fails.
pub fn choose_backend(mode: Mode) -> Box<dyn AudioBackend> {
    if !mode.has_window() {
        return Box::new(NullAudio::new().0);
    }
    // Opens now; a missing device or a later stream error leaves null audio and retries.
    Box::new(Resilient::new(Box::new(|| KiraAudio::new().map(|k| Box::new(k) as Box<dyn AudioBackend>)), Policy::default()))
}

/// Adds the mixer (unless one is already inserted), volumes and the playback systems.
pub struct AudioPlugin {
    pub mode: Mode,
}

impl Default for AudioPlugin {
    fn default() -> Self {
        Self { mode: Mode::Viewer }
    }
}

impl Plugin for AudioPlugin {
    fn build(&self, app: &mut App) {
        if app.world().get_non_send::<Mixer>().is_none() {
            app.insert_non_send(Mixer::new(choose_backend(self.mode)));
        }
        let tones = std::env::args().any(|a| a == "--audio-test");
        app.world_mut().get_resource_or_insert_with(|| AudioTestTones(tones));
        app.add_plugins((MusicPlugin, UiSoundPlugin, SfxPlugin, VoicePlugin, ambient::AmbientPlugin))
            .add_message::<PlaySound>()
            .add_message::<StopSounds>()
            .add_message::<PlayScriptSound>()
            .add_message::<StopScriptSound>()
            .add_message::<FadeScriptSound>()
            .add_message::<SoundStarted>()
            .add_message::<EventShown>()
            .init_resource::<ReportsSoundLengths>()
            .init_resource::<VoiceGate>()
            .init_resource::<Volumes>()
            .init_resource::<SoundMute>()
            .insert_resource(Resolver(Box::new(StubResolver::default())))
            .add_systems(Update, remount_sound.after(GameSet::Ui).before(GameSet::Audio)
                .run_if(resource_exists_and_changed::<crate::shared::mounted::Mounted>)
                .run_if(not(resource_added::<crate::shared::mounted::Mounted>)))
            .add_systems(Update, (sync_volumes, sync_distance_model, sync_listener, play_sounds, move_sources, play_script_sounds, stop_sounds, stop_script_sounds, fade_script_sounds, audio_test_key).chain().in_set(GameSet::Audio).in_set(crate::app::AudioStep::Play));
        // Manual check: `sta64 --audio-test` plays a tone on each bus at startup, F9 repeats it.
        if tones {
            app.add_systems(Startup, test_tones);
        }
    }
}

/// Follow the accepted mount before any music or effect resolves. A rejected
/// menu choice never commits Mounted and must leave the current bank alone.
/// Vfs clones share the layer indices and archive handles.
fn remount_sound(mounted: Res<crate::shared::mounted::Mounted>, mut resolver: ResMut<Resolver>, mut commands: Commands) {
    let mut fresh = BankResolver::new(mounted.0.clone());
    fresh.race = resolver.0.race();
    commands.insert_resource(fresh.ui_sounds());
    resolver.0 = Box::new(fresh);
}

fn sync_volumes(volumes: Res<Volumes>, mute: Option<Res<SoundMute>>, mut mixer: NonSendMut<Mixer>, mut sent: Local<Option<[f32; MixBus::ALL.len()]>>) {
    let mute = mute.map_or_else(SoundMute::default, |m| *m);
    let levels = MixBus::ALL.map(|b| mute.level(&volumes, b));
    for (i, b) in MixBus::ALL.into_iter().enumerate() {
        if sent.is_none_or(|s| s[i] != levels[i]) {
            mixer.backend.set_bus_volume(b, levels[i]);
        }
    }
    *sent = Some(levels);
}

/// The install's `audio.odf` 3D settings, to the backend when they change (a remount can bring others). Without one
/// the backend keeps STA64's own fade. `distanceFactor` and `dopplerFactor` act on Doppler shift only, as the
/// profile's sound system reads them ([`Doppler`]).
fn sync_distance_model(resolver: Res<Resolver>, mut mixer: NonSendMut<Mixer>, mut sent: Local<Option<DistanceModel>>) {
    // A backend starts with STA64's own fade (`None`).
    let profile = resolver.0.profile();
    let model = resolver.0.audio_params().map(|p| DistanceModel {
        doppler: profile.and_then(|profile| Doppler::for_profile(profile, &p)),
        ..DistanceModel::from_params(&p, profile)
    });
    if *sent != model {
        mixer.backend.set_distance_model(model);
        *sent = model;
    }
}

/// Which view the camera shows, for every system that places the listener.
#[derive(bevy::ecs::system::SystemParam)]
struct CameraView<'w> {
    cine: Option<Res<'w, crate::shared::run::CineractiveState>>,
    tactical: Option<Res<'w, crate::shared::camera::TacticalView>>,
}

impl CameraView<'_> {
    /// Neither the tactical view nor a cineractive.
    fn is_normal(&self) -> bool {
        crate::render::units::overview_camera(self.tactical.as_deref(), self.cine.as_deref())
    }
}

/// The listener: the camera's position and right-hand direction, and its velocity, the camera's movement over the
/// frame's time (zero on the first frame and on a frame with no time), as every game of the Armada II family sets it
/// each frame (read from the executables and hooks, static). The Fleet Operations games take the frame's game time
/// ([`Doppler::in_game_time`]), so a camera sweep shifts more in a slower game and not at all in a paused one, and
/// Fleet Operations 4 lowers the listener ([`mixer::listener_height`]); the velocity is the camera's own.
fn sync_listener(
    cam: Query<&GlobalTransform, crate::shared::camera::MainCamera>,
    time: Option<Res<Time<Real>>>,
    clock: Option<Res<crate::clock::AnimClock>>,
    camera: CameraView,
    resolver: Res<Resolver>,
    mut mixer: NonSendMut<Mixer>,
    mut last: Local<Option<[f32; 3]>>,
) {
    if let Some(t) = cam.iter().next() {
        let doppler = resolver.0.profile().zip(resolver.0.audio_params()).and_then(|(profile, p)| Doppler::for_profile(profile, &p));
        // Sounds are placed in map space; the renderer mirrors Z, so mirror the camera back.
        let (p, r) = (t.translation(), t.right());
        let pos = [p.x, p.y, -p.z];
        let height = mixer::listener_height(resolver.0.profile(), p.y, camera.is_normal());
        mixer.backend.set_listener([p.x, height, -p.z], [r.x, r.y, -r.z]);
        let rate = clock.filter(|_| doppler.is_some_and(|d| d.in_game_time())).map_or(1.0, |c| c.game_rate() as f32);
        let dt = time.map_or(0.0, |t| t.delta_secs()) * rate;
        mixer.backend.set_listener_velocity(listener_velocity(last.replace(pos), pos, dt));
    } else {
        *last = None;
    }
}

/// The sounds that play from an object follow it, with its velocity, and are heard only while the player sees it
/// ([`sfx::Hearing`]; own and allied objects are in the player's sight). The Fleet Operations games mute one that is not
/// heard and play it on, so it is back when the object is seen again; stock Armada II ends it for good. A sound whose
/// object is gone ends (all read from the executables and hooks, static; muting and return of a gate's measured in Roots).
/// A muted sound stays where it was last heard.
#[allow(clippy::too_many_arguments)]
fn move_sources(
    link: Option<Res<crate::sim_link::SimLink>>,
    content: Option<Res<crate::sim_link::ContentRes>>,
    local: Option<Res<crate::shared::local_player::LocalPlayer>>,
    camera: CameraView,
    cfg: Option<Res<sfx::SfxConfig>>,
    cam: Query<&GlobalTransform, crate::shared::camera::MainCamera>,
    mut mixer: NonSendMut<Mixer>,
    mut last: Local<std::collections::HashMap<Source, SourceMotion>>,
) {
    let (Some(link), Some(content)) = (link, content) else {
        last.clear();
        return;
    };
    let profile = content.0.profile();
    let sources = mixer.backend.sources();
    last.retain(|id, _| sources.contains(id));
    if sources.is_empty() || !profile.is_armada2() {
        return;
    }
    let view = link.curr();
    let hearing = sfx::Hearing::new(view, &content.0, local.and_then(|l| l.0), &camera, sfx::camera_map_pos(&cam), cfg.map_or(f32::INFINITY, |c| c.max_distance));
    for source in sources {
        let unit = view.unit(sta_sim::EntityId(source.id));
        let heard = unit.is_some_and(|u| hearing.hears(u.id, u.owner, &u.pos, source.range));
        let Some(u) = unit.filter(|_| heard || sfx::plays_on_unheard(profile)) else {
            last.remove(&source);
            mixer.backend.stop_source(source);
            continue;
        };
        let motion = match last.get(&source) {
            Some(m) if !heard => SourceMotion { velocity: [0.0; 3], heard, ..*m },
            _ => {
                let speed = u.speed.to_f32();
                SourceMotion { at: u.pos.to_f32(), velocity: [u.heading.0.to_f32() * speed, 0.0, u.heading.1.to_f32() * speed], heard }
            }
        };
        if last.insert(source, motion) != Some(motion) {
            mixer.backend.set_source(source, motion);
        }
    }
}

/// The listener's velocity from its position a frame ago (`None` on the first frame) and now, `dt` seconds apart.
fn listener_velocity(before: Option<[f32; 3]>, now: [f32; 3], dt: f32) -> [f32; 3] {
    match before {
        Some(b) if dt > 1e-6 => [(now[0] - b[0]) / dt, (now[1] - b[1]) / dt, (now[2] - b[2]) / dt],
        _ => [0.0; 3],
    }
}

/// The event audio rules of the voice bus ([`EventGate`]).
#[derive(Resource, Default)]
pub struct VoiceGate(pub EventGate);

#[allow(clippy::too_many_arguments)]
fn play_sounds(
    mut msgs: MessageReader<PlaySound>,
    mut mixer: NonSendMut<Mixer>,
    mut resolver: ResMut<Resolver>,
    tones: Res<AudioTestTones>,
    content: Option<Res<crate::sim_link::ContentRes>>,
    time: Option<Res<Time<Real>>>,
    mut gate: ResMut<VoiceGate>,
    mut started: MessageWriter<SoundStarted>,
    mut shown: MessageWriter<EventShown>,
) {
    mixer.backend.advance(time.as_ref().map_or(0.0, |t| t.delta_secs_f64()));
    let now = time.map_or(0.0, |t| t.elapsed_secs_f64());
    let tones = tones.0;
    let start = |name: &str, bus: Bus, at: Option<[f32; 3]>, source: Option<crate::sim_link::SoundSource>, impact: Option<crate::sim_link::ImpactCue>, mixer: &mut Mixer, resolver: &mut Resolver, started: &mut MessageWriter<SoundStarted>| {
        let mut seconds = None;
        if let Some(sound) = tones.then(|| builtin(name)).flatten().or_else(|| resolver.0.resolve_with_context(name, &|| {
            if let Some(cue) = impact {
                let weapon = content.as_deref().and_then(|db| db.0.weapon(cue.weapon));
                format!(" (impact shooter={:?} target={:?} weapon_key={} weapon={:?} ordnance={:?} shield_damage={} cue={})",
                    cue.shooter, cue.target, cue.weapon.0, weapon.map(|w| w.odf.as_str()),
                    weapon.and_then(|w| w.raw.str("ordName")), cue.shield_damage, cue.reason)
            } else {
                format!(" (bus={bus:?})")
            }
        })) {
            if sound.sample_rate > 0 {
                seconds = Some(sound.frames.len() as f32 / sound.sample_rate as f32);
            }
            match (source, at) {
                (Some(s), Some(at)) => mixer.backend.play_from(Source { id: s.id.0, range: s.range }, &sound, bus, at, s.heard),
                _ => mixer.backend.play(&sound, bus, at),
            }
        }
        started.write(SoundStarted { name: name.to_owned(), bus, seconds, script_id: None });
        seconds
    };
    // Admission belongs here so advisor, mission and unit lines share the same voice bus. An
    // event's line follows the event audio rules; a file named directly is dropped (never
    // queued or decoded) while a voice line plays.
    let mut events = Vec::new();
    for m in msgs.read() {
        if m.bus == Bus::Voice {
            if let Some(info) = resolver.0.event(&m.name) {
                if gate.0.trigger(now, &info) {
                    shown.write(EventShown { at: m.at, show: resolver.0.event_show(&m.name) });
                    events.push((Said { name: m.name.clone(), race: m.race.clone() }, info));
                }
                continue;
            }
            if mixer.backend.bus_busy(Bus::Voice) {
                started.write(SoundStarted { name: m.name.clone(), bus: m.bus, seconds: None, script_id: None });
                continue;
            }
        }
        // A voice line is heard without a position; its place is for the minimap.
        let at = m.at.filter(|_| m.bus != Bus::Voice);
        start(&m.name, m.bus, at.map(|p| p.to_f32()), m.source, m.impact, &mut mixer, &mut resolver, &mut started);
    }
    let busy = mixer.backend.bus_busy(Bus::Voice);
    for admit in gate.0.frame(now, busy, events) {
        let (Admit::Voice(said) | Admit::Effect(said)) = &admit;
        // A line in another race's words: the resolver picks by race, the local player's otherwise.
        let own_race = said.race.as_deref().map(|race| {
            let own = resolver.0.race();
            resolver.0.set_race(Some(race));
            own
        });
        let secs = start(&said.name, Bus::Voice, None, None, None, &mut mixer, &mut resolver, &mut started);
        if let Some(own) = own_race {
            resolver.0.set_race(own.as_deref());
        }
        if matches!(admit, Admit::Effect(_)) {
            gate.0.effect_started(now, secs);
        }
    }
}

/// A mission script's sounds (`AudioMessage`, `PlayMusic`): each is its own stream on the bus of its kind,
/// mixed with whatever plays (no queue, no cut, no admission), tagged with the script's id so that
/// `StopAudioMessage(id)` stops that one and nothing else. Read from the executable, static: the
/// script audio overlay makes a new stream per call and stops by id.
fn play_script_sounds(mut msgs: MessageReader<PlayScriptSound>, mut mixer: NonSendMut<Mixer>, mut resolver: ResMut<Resolver>, mut started: MessageWriter<SoundStarted>) {
    for m in msgs.read() {
        let mut seconds = None;
        if let Some(sound) = resolver.0.resolve(&m.name) {
            if sound.sample_rate > 0 {
                seconds = Some(sound.frames.len() as f32 / sound.sample_rate as f32);
            }
            mixer.backend.play_tagged(m.id, &sound, m.bus(), None);
        }
        started.write(SoundStarted { name: m.name.clone(), bus: m.bus(), seconds, script_id: Some(m.id) });
    }
}

fn stop_script_sounds(mut msgs: MessageReader<StopScriptSound>, mut mixer: NonSendMut<Mixer>) {
    for m in msgs.read() {
        mixer.backend.stop_tag(m.id);
    }
}

fn fade_script_sounds(mut msgs: MessageReader<FadeScriptSound>, mut mixer: NonSendMut<Mixer>) {
    for m in msgs.read() {
        mixer.backend.fade_tag(m.id, m.secs);
    }
}

/// A mission's `Media:stopSounds()`: what plays on the bus stops (not queued, not decoded).
fn stop_sounds(mut msgs: MessageReader<StopSounds>, mut mixer: NonSendMut<Mixer>, mut gate: ResMut<VoiceGate>) {
    for m in msgs.read() {
        if m.bus == Bus::Voice {
            gate.0.clear();
        }
        mixer.backend.stop_bus(m.bus);
    }
}

fn tone_requests() -> impl Iterator<Item = PlaySound> {
    [(Bus::Music, 262), (Bus::Sfx, 330), (Bus::Voice, 392), (Bus::Ui, 523)]
        .into_iter()
        .map(|(bus, hz)| PlaySound { name: format!("audio-test:{hz}"), at: None, bus, source: None, impact: None, race: None })
}

fn test_tones(mut out: MessageWriter<PlaySound>) {
    out.write_batch(tone_requests());
}

fn audio_test_key(keys: crate::shared::keys::FunctionKeys, mut out: MessageWriter<PlaySound>) {
    if keys.just_pressed(KeyCode::F9) {
        out.write_batch(tone_requests());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::time::TimeUpdateStrategy;
    use sta_sim::Vec3 as SimVec3;
    use std::time::Duration;

    #[test]
    fn the_listener_s_velocity_is_per_game_second_and_its_height_lowered_in_the_later_games() {
        struct Game(sta_content::Profile);
        impl SoundResolver for Game {
            fn resolve(&mut self, _: &str) -> Option<Sound> {
                None
            }
            fn audio_params(&self) -> Option<sta_assets::audio::AudioParams> {
                Some(Default::default())
            }
            fn profile(&self) -> Option<sta_content::Profile> {
                Some(self.0)
            }
        }
        #[derive(Clone, Copy, PartialEq)]
        enum View { Normal, Tactical, Cineractive }
        let heard = |profile, speed: f64, paused: bool, view: View| {
            let (mut app, log) = app();
            app.insert_resource(Resolver(Box::new(Game(profile))));
            let mut clock = crate::clock::AnimClock::default();
            clock.set_game_speed(speed);
            clock.set_paused(paused);
            app.insert_resource(clock);
            app.insert_resource(crate::shared::run::CineractiveState { on: view == View::Cineractive, skippable: false });
            if view == View::Tactical {
                app.insert_resource(crate::shared::camera::TacticalView::active_for_test());
            }
            let mut time = Time::<Real>::default();
            time.update_with_duration(std::time::Duration::from_millis(500));
            time.update_with_duration(std::time::Duration::from_millis(500));
            app.insert_resource(time);
            let camera = app.world_mut().spawn((Camera3d::default(), GlobalTransform::from_xyz(0.0, 100.0, 0.0))).id();
            app.update();
            log.drain();
            app.world_mut().entity_mut(camera).insert(GlobalTransform::from_xyz(10.0, 120.0, 0.0));
            app.update();
            let calls = log.drain();
            let velocity = calls.iter().find_map(|c| if let Call::ListenerVelocity(v) = c { Some(*v) } else { None }).unwrap();
            let height = calls.iter().find_map(|c| if let Call::Listener { pos, .. } = c { Some(pos[1]) } else { None }).unwrap();
            (velocity, height)
        };
        use sta_content::Profile;
        let (one, height) = heard(Profile::Fo4, 1.0, false, View::Normal);
        assert!((one[0] - 20.0).abs() < 1e-3 && (one[1] - 40.0).abs() < 1e-3, "the camera's own height moves: {one:?}");
        assert!((height - 36.0).abs() < 1e-3, "{height}");
        // The same sweep in a game twice as fast covers half the distance per game second.
        assert!((heard(Profile::Fo4, 2.0, false, View::Normal).0[0] - 10.0).abs() < 1e-3);
        assert!((heard(Profile::Fo3, 2.0, false, View::Normal).0[0] - 10.0).abs() < 1e-3);
        assert_eq!(heard(Profile::Fo4, 1.0, true, View::Normal).0, [0.0; 3], "no game time passes while paused");
        assert!((heard(Profile::Sta2Classic, 2.0, false, View::Normal).0[0] - 20.0).abs() < 1e-3, "stock: real time (INTERIM)");
        for view in [View::Tactical, View::Cineractive] {
            assert_eq!(heard(Profile::Fo4, 1.0, false, view).1, 120.0, "a preset view keeps the camera's height");
        }
        assert_eq!(heard(Profile::Sta2Classic, 1.0, false, View::Normal).1, 120.0);
    }

    #[test]
    fn the_listener_velocity_is_the_cameras_movement_over_the_frame() {
        assert_eq!(listener_velocity(Some([0.0, 10.0, 0.0]), [5.0, 10.0, -2.0], 0.5), [10.0, 0.0, -4.0]);
        // The first frame and a frame with no time give no velocity.
        assert_eq!(listener_velocity(None, [5.0, 10.0, -2.0], 0.5), [0.0; 3]);
        assert_eq!(listener_velocity(Some([0.0; 3]), [5.0, 10.0, -2.0], 0.0), [0.0; 3]);
    }

    struct LongVoice;

    impl SoundResolver for LongVoice {
        fn resolve(&mut self, name: &str) -> Option<Sound> {
            (name != "missing").then(|| Sound {
                name: name.to_owned(),
                sample_rate: 10,
                frames: Arc::from(vec![[0.0, 0.0]; 20]),
            })
        }
    }

    fn voice_app() -> (App, CallLog) {
        let (null, log) = NullAudio::new();
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(500)))
            .insert_non_send(Mixer::new(Box::new(null)))
            .add_plugins(AudioPlugin::default())
            .insert_resource(Resolver(Box::new(LongVoice)));
        app.update();
        log.drain();
        (app, log)
    }

    fn request(app: &mut App, name: &str, bus: Bus) {
        app.world_mut().write_message(PlaySound { name: name.into(), at: None, bus, source: None, impact: None, race: None });
    }

    #[test]
    fn voice_bus_discards_overlaps_until_exact_completion() {
        let (mut app, log) = voice_app();
        request(&mut app, "first", Bus::Voice);
        request(&mut app, "overlap", Bus::Voice);
        request(&mut app, "ui", Bus::Ui);
        app.update();
        assert_eq!(log.drain(), vec![
            Call::Play { name: "first".into(), bus: Bus::Voice, at: None },
            Call::Play { name: "ui".into(), bus: Bus::Ui, at: None },
        ]);
        request(&mut app, "late_overlap", Bus::Voice);
        app.update(); // 0.5 of the 2.0-second clip has elapsed.
        assert!(log.drain().is_empty());
        app.update();
        app.update(); // 1.5 seconds elapsed; no queued line starts.
        assert!(log.drain().is_empty());
        request(&mut app, "after", Bus::Voice);
        app.update(); // Exactly 2.0 seconds elapsed.
        assert_eq!(log.drain(), vec![Call::Play { name: "after".into(), bus: Bus::Voice, at: None }]);
        app.update();
        assert!(log.drain().is_empty(), "discarded lines never replay");
    }

    #[test]
    fn missing_audio_and_explicit_stops_release_voice_admission() {
        let (mut app, log) = voice_app();
        request(&mut app, "missing", Bus::Voice);
        request(&mut app, "valid", Bus::Voice);
        app.update();
        assert_eq!(log.drain(), vec![Call::Play { name: "valid".into(), bus: Bus::Voice, at: None }]);
        app.world_mut().non_send_mut::<Mixer>().backend.stop_bus(Bus::Voice);
        log.drain();
        request(&mut app, "after_stop_bus", Bus::Voice);
        app.update();
        assert_eq!(log.drain(), vec![Call::Play { name: "after_stop_bus".into(), bus: Bus::Voice, at: None }]);
        app.world_mut().non_send_mut::<Mixer>().backend.stop_all();
        log.drain();
        request(&mut app, "after_stop_all", Bus::Voice);
        app.update();
        assert_eq!(log.drain(), vec![Call::Play { name: "after_stop_all".into(), bus: Bus::Voice, at: None }]);
    }

    fn app() -> (App, CallLog) {
        let (null, log) = NullAudio::new();
        let mut app = App::new();
        app.insert_non_send(Mixer::new(Box::new(null))).insert_resource(AudioTestTones(true));
        app.add_plugins(AudioPlugin::default());
        app.update();
        log.drain();
        (app, log)
    }

    fn play(app: &mut App, bus: Bus, at: Option<SimVec3>) {
        app.world_mut().write_message(PlaySound { name: "audio-test:440".into(), at, bus, source: None, impact: None, race: None });
        app.update();
    }

    #[test]
    fn each_bus_records_its_call_and_position() {
        let (mut app, log) = app();
        let pos = SimVec3::from_f32([10.0, 0.0, -5.0]);
        for (bus, at) in [(Bus::Music, None), (Bus::Sfx, Some(pos)), (Bus::Voice, None), (Bus::Ui, None)] {
            play(&mut app, bus, at);
            let calls = log.drain();
            assert_eq!(calls, vec![Call::Play { name: "audio-test:440".into(), bus, at: at.map(|p| p.to_f32()) }]);
        }
    }

    /// A mono 8 kHz 8-bit wav of `n` samples (authored here, not a game file).
    fn wav(n: usize) -> Vec<u8> {
        let mut w = b"RIFF\0\0\0\0WAVEfmt ".to_vec();
        w.extend([16, 0, 0, 0, 1, 0, 1, 0, 0x40, 0x1f, 0, 0, 0x40, 0x1f, 0, 0, 1, 0, 8, 0]);
        w.extend(b"data");
        w.extend((n as u32).to_le_bytes());
        w.extend(std::iter::repeat_n(200u8, n));
        w
    }

    /// A committed front end mount moves the resolver to the new mount and back:
    /// a Classic-style mod whose event names the base game lacks must not stay silent.
    #[test]
    fn a_mod_switch_remounts_the_sound_tables() {
        for direct_data in [false, true] {
            check_sound_remount(direct_data);
        }
    }

    fn check_sound_remount(direct_data: bool) {
        use crate::shared::mounted::Mounted;
        let dir = std::env::temp_dir().join(format!("sta64-voices-remount-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let data = dir.join("Data");
        let modd = data.join("Mods/Plain Mod");
        for d in [data.join("sounds/voiceover/ingame"), modd.join("sounds/voiceover/ingame")] {
            std::fs::create_dir_all(d).unwrap();
        }
        std::fs::write(data.join("sounds/voiceover/ingame/basehail.wav"), wav(3)).unwrap();
        std::fs::write(modd.join("sounds/voiceover/ingame/modhail.wav"), wav(5)).unwrap();
        std::fs::write(data.join("events.dat"), "BaseHail{\nTable\n\tSound <unitedfederation> \"basehail.wav\"\n}\n").unwrap();
        std::fs::write(modd.join("events.dat"), "ModHail{\nTable\n\tSound <federation> \"modhail.wav\"\n}\n").unwrap();
        std::fs::write(modd.join("info.ini"), "[Mod]\nstandalone = 1\n").unwrap();

        let (null, _log) = NullAudio::new();
        let mut app = App::new();
        app.insert_non_send(Mixer::new(Box::new(null)));
        app.add_plugins(AudioPlugin::default());
        let root = if direct_data { &data } else { &dir };
        app.insert_resource(Mounted(sta_content::profile::mount_install(root.as_path(), None).unwrap().0));
        let mut base = BankResolver::mount(root, None).unwrap();
        base.set_race(Some("federation"));
        app.insert_resource(Resolver(Box::new(base)));
        app.update();
        let frames = |app: &mut App, name: &str| app.world_mut().resource_mut::<Resolver>().0.resolve(name).map(|s| s.frames.len());
        assert_eq!((frames(&mut app, "BaseHail"), frames(&mut app, "ModHail")), (Some(3), None));

        app.insert_resource(Mounted(sta_content::profile::mount_install(root, Some("Plain Mod")).unwrap().0));
        app.update();
        assert_eq!((frames(&mut app, "BaseHail"), frames(&mut app, "ModHail")), (None, Some(5)), "the mod's tables after the switch");
        assert_eq!(app.world().resource::<Resolver>().0.race().as_deref(), Some("federation"), "the race the voices set survives");

        app.insert_resource(Mounted(sta_content::profile::mount_install(root.as_path(), None).unwrap().0));
        app.update();
        assert_eq!((frames(&mut app, "BaseHail"), frames(&mut app, "ModHail")), (Some(3), None), "and back to the base game");
        std::fs::remove_dir_all(dir).ok();
    }

    /// Install-gated (`STA64_TEST_ROOTS_INSTALL`, a Roots install with the STA2 Classic mod; override the
    /// folder with `STA64_TEST_ROOTS_MOD`): base mount, switch to the mod, switch back. For every race
    /// of the Instant Action list, the select and acknowledge events of its units resolve through
    /// the live resolver as they do on a fresh mount of the same layers. Prints the table.
    #[test]
    fn real_install_voices_follow_the_front_end_mod_switch() {
        use crate::shared::mounted::Mounted;
        let Some(found) = sta_testkit::install_with_mod(sta_testkit::Kind::ModFamily) else { return };
        let root = found.root_string();
        let modname = found.active_mod.clone().unwrap_or_else(|| "STA2 Classic Mod".into());
        let root = std::path::PathBuf::from(root);
        let Ok(mod_vfs) = sta_vfs::Vfs::mount_install(&root, Some(&modname)) else {
            eprintln!("SKIP: mod {modname:?} does not mount under {}", root.display());
            return;
        };
        let (index, _) = sta_content::OdfIndex::build(&mod_vfs);
        let (db, _) = sta_content::ContentDb::load(&mod_vfs, &index).unwrap();
        let (races, _) = sta_content::Races::load(&mod_vfs, &index);
        let names = |d: &sta_content::UnitDef| d.sounds.voice.names().map(str::to_owned).collect::<Vec<_>>();
        // How many of a race's voice references play through `r`.
        let count = |r: &mut dyn SoundResolver, race: &str| {
            r.set_race(Some(race));
            let norm = |s: &str| s.to_ascii_lowercase().trim_start_matches("united").trim_end_matches("empire").to_owned();
            let all: Vec<String> = db.units().filter(|d| norm(&d.race) == norm(race)).flat_map(names).collect();
            (all.iter().filter(|n| r.resolve(n).is_some()).count(), all.len())
        };
        let fresh = |m: Option<&str>| BankResolver::mount(&root, m).expect("mount");
        let (null, _log) = NullAudio::new();
        let mut app = App::new();
        app.insert_non_send(Mixer::new(Box::new(null)));
        app.add_plugins(AudioPlugin::default());
        app.insert_resource(Mounted(sta_content::profile::mount_install(root.as_path(), None).unwrap().0));
        app.insert_resource(Resolver(Box::new(fresh(None))));
        app.update();
        let race_list = sta_content::race::skirmish_races(&races, &db);
        assert!(!race_list.is_empty());
        let live = |app: &mut App, race: &str| count(&mut *app.world_mut().resource_mut::<Resolver>().0, race);
        let before: Vec<_> = race_list.iter().map(|r| live(&mut app, r)).collect();
        app.insert_resource(Mounted(sta_content::profile::mount_install(&root, Some(&modname)).unwrap().0));
        app.update();
        let after: Vec<_> = race_list.iter().map(|r| live(&mut app, r)).collect();
        app.insert_resource(Mounted(sta_content::profile::mount_install(root.as_path(), None).unwrap().0));
        app.update();
        let back: Vec<_> = race_list.iter().map(|r| live(&mut app, r)).collect();
        // A resolver advances its variant roll across races. Restarting the reference
        // for each race compares different clips if only some variants are available.
        let mut expected_mod = fresh(Some(&modname));
        for (i, race) in race_list.iter().enumerate() {
            let expected = count(&mut expected_mod, race);
            eprintln!("| {modname} | {race} | on base mount: {}/{} | after the switch: {}/{} | fresh mount: {}/{} | switched back: {}/{} |", before[i].0, before[i].1, after[i].0, after[i].1, expected.0, expected.1, back[i].0, back[i].1);
            // Skirmish slots can exist without any matching unit voice references.
            if expected.1 > 0 {
                assert!(expected.0 > 0, "{race} has no voice that resolves on the {modname} mount");
            }
            assert_eq!(after[i], expected, "{race}: after the switch the live resolver reads the mod's tables");
        }
        assert!(after.iter().any(|&(resolved, _)| resolved > 0), "no voices exercised on {modname}");
        // A switch back must reproduce the original base sequence for every race.
        assert_eq!(back, before, "switching back restores the base game's voice tables");
    }

    #[test]
    fn a_music_track_is_decoded_on_a_worker_and_then_kept() {
        AsyncComputeTaskPool::get_or_init(bevy::tasks::TaskPool::new);
        let dir = std::env::temp_dir().join(format!("sta64-track-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sounds/effects")).unwrap();
        std::fs::write(dir.join("sounds/effects/theme.wav"), wav(7)).unwrap();
        let mut vfs = sta_vfs::Vfs::default();
        vfs.push_dir("root".into(), dir.clone()).unwrap();
        let mut r = BankResolver::new(vfs);
        let start = std::time::Instant::now();
        let track = loop {
            match r.track("theme.wav") {
                Track::Pending => assert!(start.elapsed() < Duration::from_secs(60), "never decoded"),
                done => break done,
            }
            std::thread::yield_now();
        };
        let Track::Ready(sound) = track else { panic!("the track is there") };
        assert_eq!((sound.name.as_str(), sound.frames.len()), ("theme.wav", 7));
        assert!(r.loading.is_none() && matches!(r.track("theme.wav"), Track::Ready(_)), "decoded once");
        assert!(matches!(r.track("nope.wav"), Track::Missing));
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn bank_resolver_finds_files_and_events_and_plays_them() {
        let dir = std::env::temp_dir().join(format!("sta64-con10-hook-{}", std::process::id()));
        let mut wav = b"RIFF\x28\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x40\x1f\0\0\x01\0\x08\0data\x04\0\0\0".to_vec();
        wav.extend([128, 255, 0, 128]);
        std::fs::create_dir_all(dir.join("sounds/effects")).unwrap();
        std::fs::write(dir.join("sounds/effects/ping.wav"), &wav).unwrap();
        std::fs::write(dir.join("events.dat"), "Chirp{\nTable\n\tSound <borg> \"ping.wav\"\n}\n").unwrap();
        let mut vfs = sta_vfs::Vfs::default();
        vfs.push_dir("root".into(), dir.clone()).unwrap();

        let mut r = BankResolver::new(vfs);
        let s = r.resolve("PING.WAV").expect("file by name");
        assert_eq!((s.sample_rate, s.frames.len()), (8000, 4));
        assert!(r.resolve("Chirp").is_none(), "a table event has nothing for no race");
        r.set_race(Some("borg"));
        assert_eq!(r.resolve("Chirp").map(|s| s.frames.len()), Some(4), "event by name");
        assert!(r.resolve("chirp").is_none(), "event names are case-sensitive");
        assert_eq!(r.event("Chirp").map(|e| (e.id, e.voice, e.priority, e.interval)), Some((0, true, 0, 1.0)), "the engine defaults");
        assert!(r.resolve("nope.wav").is_none());

        let (null, log) = NullAudio::new();
        let mut app = App::new();
        app.insert_non_send(Mixer::new(Box::new(null)));
        app.add_plugins(AudioPlugin::default());
        app.insert_resource(Resolver(Box::new(r)));
        app.update();
        log.drain();
        app.world_mut().write_message(PlaySound { name: "ping.wav".into(), at: None, bus: Bus::Ui, source: None, impact: None, race: None });
        app.update();
        assert_eq!(log.drain(), vec![Call::Play { name: "ping.wav".into(), bus: Bus::Ui, at: None }]);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn without_an_install_or_audio_test_every_sound_is_silent() {
        let (null, log) = NullAudio::new();
        let mut app = App::new();
        app.insert_non_send(Mixer::new(Box::new(null)));
        app.add_plugins(AudioPlugin::default());
        app.update();
        log.drain();
        assert!(!app.world().resource::<AudioTestTones>().0, "tones are off without --audio-test");
        for bus in [Bus::Music, Bus::Sfx, Bus::Voice, Bus::Ui] {
            app.world_mut().write_message(PlaySound { name: "audio-test:440".into(), at: None, bus, source: None, impact: None, race: None });
            app.world_mut().write_message(PlaySound { name: "click.wav".into(), at: None, bus, source: None, impact: None, race: None });
        }
        app.update();
        assert!(log.calls().is_empty(), "nothing resolves, no tone plays");
    }

    #[test]
    fn the_stub_logs_once_and_resolves_nothing() {
        let mut r = StubResolver::default();
        assert!(r.resolve("a.wav").is_none() && r.resolve("b.wav").is_none());
        assert!(r.warned);
    }

    #[test]
    fn unknown_names_are_dropped() {
        let (mut app, log) = app();
        app.world_mut().write_message(PlaySound { name: "nope".into(), at: None, bus: Bus::Sfx, source: None, impact: None, race: None });
        app.update();
        assert!(log.calls().is_empty());
    }

    #[test]
    fn volume_changes_reach_the_backend() {
        let (mut app, log) = app();
        app.world_mut().resource_mut::<Volumes>().music = 0.25;
        app.update();
        // A script's music goes with the race's.
        use crate::shared::sound::MixBus;
        assert_eq!(log.drain(), [MixBus::Music, MixBus::ScriptMusic].map(|bus| Call::BusVolume { bus, volume: 0.25 }));
        app.update();
        assert!(log.calls().is_empty());
    }

    /// The script's mute scales the buses the game's own sounds are on (weapons and effects, event
    /// voices, the ambient music, the interface) and leaves the script's streams and a movie at the
    /// user's level.
    #[test]
    fn the_script_mute_scales_the_games_sounds_and_leaves_the_scripts_streams_alone() {
        let (mut app, log) = app();
        app.update();
        let _ = log.drain();
        app.world_mut().resource_mut::<SoundMute>().set(0.37);
        app.update();
        let calls = log.drain();
        let sent = |bus| calls.iter().find_map(|c| match c {
            Call::BusVolume { bus: b, volume } if *b == bus => Some(*volume),
            _ => None,
        });
        let user = *app.world().resource::<Volumes>();
        assert_eq!(sent(crate::shared::sound::MixBus::Sfx), Some(user.sfx * 0.37), "a weapon sound's bus is scaled");
        assert_eq!(sent(crate::shared::sound::MixBus::Voice), Some(user.voice * 0.37));
        assert_eq!(sent(crate::shared::sound::MixBus::Music), Some(user.music * 0.37));
        assert_eq!(sent(crate::shared::sound::MixBus::Ui), Some(user.ui * 0.37), "a button's click is a sound of the game");
        assert_eq!(sent(crate::shared::sound::MixBus::ScriptVoice), None, "the script's streams keep the user's level");
        assert_eq!(sent(crate::shared::sound::MixBus::ScriptMusic), None);
        assert_eq!(sent(crate::shared::sound::MixBus::Master), None);
        assert_eq!(sent(crate::shared::sound::MixBus::from(crate::media::MOVIE_BUS)), None, "a movie's sound keeps the user's level");
        // Un-muting restores the user's levels.
        app.world_mut().resource_mut::<SoundMute>().set(1.0);
        app.update();
        let back = log.drain();
        assert!(back.contains(&Call::BusVolume { bus: crate::shared::sound::MixBus::Sfx, volume: user.sfx }), "{back:?}");
    }

    #[test]
    fn a_mute_is_held_to_zero_to_one_and_a_non_number_is_ignored() {
        let mut m = SoundMute::default();
        m.set(2.0);
        assert_eq!(m.0, 1.0);
        m.set(-1.0);
        assert_eq!(m.0, 0.0);
        m.set(f32::NAN);
        assert_eq!(m.0, 0.0);
    }

    #[test]
    fn initial_volumes_are_sent_once() {
        let (null, log) = NullAudio::new();
        let mut app = App::new();
        app.insert_non_send(Mixer::new(Box::new(null)));
        app.add_plugins(AudioPlugin::default());
        app.update();
        assert_eq!(log.drain().len(), crate::shared::sound::MixBus::ALL.len());
    }

    #[test]
    fn headless_picks_null() {
        assert_eq!(choose_backend(Mode::Bench { headless: true, sim_only: false }).name(), "null");
        assert_eq!(choose_backend(Mode::Bench { headless: false, sim_only: true }).name(), "null");
    }

    // No test opens a real output device here: the open/recover logic is in `resilient`'s tests.
}
