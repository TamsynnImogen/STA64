//! Music: playlists, calm/battle switching from sim events, menu music (AUD-04).
//!
//! What the original games do (read from the installs, not guessed):
//!
//! - Armada I: each race ODF has a `// Music play list.` of `track0`, `track1`,
//!   `track2` (e.g. `mfed300.wav`, `mfed115.wav`, `mfed100.wav`, named by their
//!   length in seconds). There is no battle or calm data in any ODF.
//! - Armada II / Fleet Operations: each race's system ODF has one
//!   `singleplayermusic` and one `multiplayermusic` file (`Federation.mp3`,
//!   `borg.mp3` ...). Again no battle data.
//! - The menus have a list of their own, which `game::flow` builds per game
//!   (`MenuMusic`): one looped file, or in the Fleet Operations 4 engines the shell
//!   track followed by the shuffled music of every race. It plays from its first
//!   track each time the menus open and starts over after its last. As a match starts it is cut or fades out
//!   ([`menu_fade`]).
//! - A mission script may play a looped track of its own; it takes the place of the race's list until the script
//!   stops it ([`Director::set_script`]).
//!
//! So the playlist comes from the data (`sta_content::RaceDef::playlist`) and the
//! calm/battle split is STA64's own: [`MusicConfig::battle`] is an optional second
//! list, and with none configured the calm list simply keeps playing. The logic
//! lives in [`Director`], a pure state machine fed seconds and engagement weights,
//! so tests need no clock, no device and no Bevy; [`MusicPlugin`] only wires it to
//! [`SimMsg`], the app state and the mixer backend (observed through `NullAudio`).

use std::collections::HashMap;

use bevy::prelude::*;
use sta_sim::event::SimEvent;
use sta_sim::{EntityId, PlayerId};

use super::{Mixer, Resolver, Track};
use crate::app::{AppState, GameSet};
use crate::shared::local_player::LocalPlayer;
use crate::sim_link::{Bus, SimLink, SimMsg};

/// What the player is looking at, which picks the playlist family.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Context {
    /// Nothing plays (boot, model viewer).
    #[default]
    Silent,
    /// Front end and loading screens: the menu playlist.
    Menu,
    /// A match: calm, or battle when things heat up.
    Game,
}

/// What is playing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Menu,
    Calm,
    Battle,
    /// A mission script's own track, in place of the race's list.
    Script,
}

/// Playlists and the battle thresholds. Defaults play nothing.
#[derive(Resource, Debug, Clone, PartialEq)]
pub struct MusicConfig {
    pub menu: Vec<String>,
    pub calm: Vec<String>,
    /// Optional; empty means battle never starts a new track.
    pub battle: Vec<String>,
    /// Threat score at which calm turns into battle.
    pub battle_enter: f32,
    /// Threat lost per second.
    pub threat_decay: f32,
    /// Seconds without any engagement before battle returns to calm.
    pub battle_hold: f32,
    /// Seconds to wait after no track could be loaded, before trying again.
    pub retry: f32,
}

impl Default for MusicConfig {
    fn default() -> Self {
        Self {
            menu: Vec::new(),
            calm: Vec::new(),
            battle: Vec::new(),
            battle_enter: 3.0,
            threat_decay: 0.5,
            battle_hold: 20.0,
            retry: 10.0,
        }
    }
}

/// What the director asks the backend to do.
#[derive(Debug, Clone, PartialEq)]
pub enum Out {
    Play { name: String, mode: Mode },
    Stop,
}

/// What became of a track the director asked for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Load {
    /// It can start and lasts this many seconds.
    Ready(f32),
    /// Still being decoded: asked for again at the next step.
    Pending,
    /// It cannot be loaded.
    Missing,
}

#[derive(Debug, Clone, PartialEq)]
struct Playing {
    name: String,
    ends_at: f32,
}

/// The music state machine.
///
/// Time is the sum of `dt` given to [`Director::advance`]. Starting a track asks
/// the caller for its length so the next one starts when it ends.
#[derive(Debug, Clone)]
pub struct Director {
    cfg: MusicConfig,
    ctx: Context,
    mode: Option<Mode>,
    now: f32,
    threat: f32,
    last_engagement: f32,
    playing: Option<Playing>,
    retry_at: Option<f32>,
    /// The place of the next track in each [`Mode`]'s list.
    cursors: [usize; 4],
    /// Tracks in a row that could not be loaded.
    missed: usize,
    /// The mission script's track, none or one.
    script: Vec<String>,
    /// A cineractive is on: the ambient music is stopped and none starts (see [`Director::set_hold`]).
    hold: bool,
    /// The current stream or failed lookup belongs to a previous menu, mount or script track.
    restart: bool,
}

impl Director {
    pub fn new(cfg: MusicConfig) -> Self {
        Self {
            cfg,
            ctx: Context::Silent,
            mode: None,
            now: 0.0,
            threat: 0.0,
            last_engagement: f32::NEG_INFINITY,
            playing: None,
            retry_at: None,
            cursors: Default::default(),
            missed: 0,
            script: Vec::new(),
            hold: false,
            restart: false,
        }
    }

    /// While held the director plays nothing: the track it was playing is stopped at the next
    /// [`Director::advance`] and a new one starts when the hold ends. The cineractive holds it
    /// (the original's `CineractiveStart` stops the ambient jukebox, `CineractiveEnd` starts a
    /// track and the jukebox starts none while the cinematic view is on: read from the
    /// Armada II executable, static; applied to Armada I and the Fleet Operations family as well:
    /// not established there). A mission script's own music is not this stream and does not touch it.
    pub fn set_hold(&mut self, hold: bool) {
        self.hold = hold;
    }

    pub fn mode(&self) -> Option<Mode> {
        self.mode
    }

    pub fn threat(&self) -> f32 {
        self.threat
    }

    pub fn now_playing(&self) -> Option<&str> {
        self.playing.as_ref().map(|p| p.name.as_str())
    }

    fn invalidate_menu(&mut self) {
        self.cursors[Mode::Menu as usize] = 0;
        self.restart |= self.mode == Some(Mode::Menu);
    }

    /// The track a mission script plays, over and over, in place of the race's list; `None` once it is stopped.
    pub fn set_script(&mut self, track: Option<&str>) {
        if self.script.first().map(String::as_str) != track {
            self.script = track.map(str::to_owned).into_iter().collect();
            self.restart |= self.mode == Some(Mode::Script);
        }
    }

    pub fn set_config(&mut self, cfg: MusicConfig) {
        if self.cfg.menu != cfg.menu {
            self.invalidate_menu();
        }
        // A new play list starts at its first track.
        if self.cfg.calm != cfg.calm {
            self.cursors[Mode::Calm as usize] = 0;
        }
        if self.cfg.battle != cfg.battle {
            self.cursors[Mode::Battle as usize] = 0;
        }
        self.cfg = cfg;
    }

    /// Switch what the player is looking at; the new playlist starts on the next [`Director::advance`].
    pub fn set_context(&mut self, ctx: Context) {
        if ctx != self.ctx {
            self.ctx = ctx;
            if ctx == Context::Game {
                // Each match starts at the first track of its lists.
                self.cursors = Default::default();
                self.threat = 0.0;
                self.last_engagement = f32::NEG_INFINITY;
            }
        }
    }

    /// Something happened to or by the local player; `weight` is how much it matters.
    pub fn engage(&mut self, weight: f32) {
        if weight > 0.0 && self.ctx == Context::Game {
            self.threat += weight;
            self.last_engagement = self.now;
        }
    }

    fn list(&self, m: Mode) -> &[String] {
        match m {
            Mode::Menu => &self.cfg.menu,
            Mode::Calm => &self.cfg.calm,
            Mode::Battle => &self.cfg.battle,
            Mode::Script => &self.script,
        }
    }

    fn wanted(&self) -> Option<Mode> {
        // The hold is the race list's: a script's own music plays on.
        if self.ctx == Context::Game && !self.script.is_empty() {
            return Some(Mode::Script);
        }
        if self.hold {
            return None;
        }
        match self.ctx {
            Context::Silent => None,
            Context::Menu => Some(Mode::Menu),
            Context::Game => {
                let battle = !self.cfg.battle.is_empty()
                    && match self.mode {
                        Some(Mode::Battle) => self.now - self.last_engagement < self.cfg.battle_hold,
                        _ => self.threat >= self.cfg.battle_enter,
                    };
                Some(if battle { Mode::Battle } else { Mode::Calm })
            }
        }
    }

    /// Move time on by `dt` seconds. `load` asks for a track; one that cannot be loaded is
    /// skipped. Returns what to do, in order.
    pub fn advance(&mut self, dt: f32, load: &mut dyn FnMut(&str) -> Load) -> Vec<Out> {
        self.now += dt;
        self.threat = (self.threat - self.cfg.threat_decay * dt).max(0.0);
        let mut out = Vec::new();
        let want = self.wanted();
        let changed = std::mem::take(&mut self.restart) || want != self.mode;
        if changed {
            if self.playing.take().is_some() {
                out.push(Out::Stop);
            }
            if self.hold && self.mode == Some(Mode::Menu) {
                // The menu list starts over after a full-screen movie (inferred, not measured).
                self.cursors[Mode::Menu as usize] = 0;
            }
            self.mode = want;
            self.retry_at = None;
            self.missed = 0;
        }
        let Some(mode) = self.mode else {
            return out;
        };
        if self.playing.as_ref().is_some_and(|p| self.now >= p.ends_at) {
            self.playing = None;
        }
        if self.playing.is_none() && self.retry_at.is_none_or(|t| self.now >= t) {
            self.retry_at = None;
            let len = self.list(mode).len();
            while self.missed < len {
                let at = self.cursors[mode as usize] % len;
                let name = self.list(mode)[at].clone();
                let secs = match load(&name) {
                    Load::Pending => return out,
                    Load::Ready(secs) => Some(secs),
                    Load::Missing => None,
                };
                self.cursors[mode as usize] = (at + 1) % len;
                if let Some(secs) = secs {
                    self.missed = 0;
                    self.playing = Some(Playing { name: name.clone(), ends_at: self.now + secs.max(0.1) });
                    out.push(Out::Play { name, mode });
                    return out;
                }
                self.missed += 1;
            }
            self.missed = 0;
            if len > 0 {
                self.retry_at = Some(self.now + self.cfg.retry);
            }
        }
        out
    }
}

/// How much a sim event matters to `local`. `owner` maps a unit to its player.
pub fn threat_weight(ev: &SimEvent, local: PlayerId, owner: &dyn Fn(EntityId) -> Option<PlayerId>) -> f32 {
    use sta_sim::command::Target;
    let mine = |id: EntityId| owner(id) == Some(local);
    let hostile = |a: EntityId, b: EntityId| mine(a) != mine(b) && (mine(a) || mine(b));
    match ev {
        SimEvent::Fired { shooter, target: Target::Entity(t), .. } if hostile(*shooter, *t) => 0.25,
        SimEvent::Fired { shooter, target: Target::None | Target::Point(_), .. } if mine(*shooter) => 0.25,
        SimEvent::Hit { target, by, .. } if *by != EntityId::NONE && hostile(*target, *by) => 1.0,
        SimEvent::ShieldsDown { id, .. } if mine(*id) => 1.0,
        SimEvent::Destroyed { id, by, .. } => match by {
            Some(b) if hostile(*id, *b) => 3.0,
            None if mine(*id) => 3.0,
            _ => 0.0,
        },
        _ => 0.0,
    }
}

#[derive(Resource)]
struct MusicState {
    director: Director,
    /// Who owned each unit, kept after it dies so `Destroyed` can be read.
    owners: HashMap<EntityId, PlayerId>,
    /// The menu track that played last. Its decoded copy goes when the next one starts: a menu list
    /// can hold every race's music, too much to keep decoded at once.
    menu_track: Option<String>,
    /// The menu music may still be fading out ([`menu_fade`]).
    fading: bool,
}

/// Registers the music systems. [`MusicConfig`] and [`Context`] are resources the
/// front end and content loading set; they start empty and silent.
pub struct MusicPlugin;

impl Plugin for MusicPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<SimMsg>()
            .init_resource::<Context>()
            .init_resource::<MusicConfig>()
            .insert_resource(MusicState { director: Director::new(MusicConfig::default()), owners: HashMap::new(), menu_track: None, fading: false })
            .add_systems(OnEnter(AppState::Loading), forget_owners)
            .add_systems(OnExit(AppState::InGame), forget_owners)
            .add_systems(Update, (context_from_state, sync_director, run_music).chain().in_set(GameSet::Audio).in_set(crate::app::AudioStep::Music));
    }
}

/// A new sim's ids begin again: the owners of the last one's units must not answer for them.
fn forget_owners(mut st: ResMut<MusicState>) {
    st.owners.clear();
}

/// The seconds over which the menu music fades out as the menus close for a match. Evolution and Roots: 5, from the
/// moment the match starts to load (read from the executable, static; the unit is inferred). Stock Armada II cuts it
/// (read from the executable, static), as STA64 does in the other games (not read there); there it plays on until the
/// match begins.
fn menu_fade(profile: sta_content::Profile) -> Option<f32> {
    use sta_content::Profile;
    match profile {
        Profile::FleetOps4 | Profile::Fo4 => Some(5.0),
        Profile::Native | Profile::Sta1Classic | Profile::Sta2Classic | Profile::Fo3 => None,
    }
}

fn context_from_state(state: Option<Res<State<AppState>>>, menu: Option<Res<crate::game::flow::MenuMusic>>, resolver: Res<Resolver>, mut ctx: ResMut<Context>) {
    let Some(state) = state else { return };
    let want = match state.get() {
        // A track of the loading screen's own takes the place of the menu list (`game::flow`).
        AppState::Loading if resolver.0.profile().and_then(menu_fade).is_some() && menu.is_none_or(|m| m.loading.is_none()) => Context::Silent,
        AppState::FrontEnd | AppState::Loading => Context::Menu,
        AppState::InGame => Context::Game,
        AppState::Boot | AppState::Viewer => Context::Silent,
    };
    ctx.set_if_neq(want);
}

fn sync_director(
    ctx: Res<Context>,
    cfg: Res<MusicConfig>,
    mounted: Option<Res<crate::shared::mounted::Mounted>>,
    cine: Option<Res<crate::shared::run::CineractiveState>>,
    sounds: Option<Res<crate::ui::presentation::ScriptSounds>>,
    movies: Option<Res<crate::media::Movies>>,
    mut st: ResMut<MusicState>,
) {
    // A mod may supply different samples under exactly the same audio name.
    if mounted.is_some_and(|v| v.is_changed() && !v.is_added()) {
        st.director.invalidate_menu();
    }
    if cfg.is_changed() {
        st.director.set_config(cfg.clone());
    }
    st.director.set_context(*ctx);
    // Also held while the cutscene's own music fades out, so the two do not overlap (INTERIM, not measured).
    let cutscene = crate::shared::run::cutscene_running(cine) || sounds.as_ref().is_some_and(|s| s.music_fading());
    st.director.set_script(sounds.as_ref().and_then(|s| s.track()));
    // The menus open after the intro: their first track must not run out unheard under a movie.
    let movie = *ctx == Context::Menu && movies.is_some_and(|m| m.fullscreen_busy());
    st.director.set_hold(cutscene || movie);
}

#[allow(clippy::too_many_arguments)]
fn run_music(
    time: Option<Res<Time<Real>>>,
    link: Option<Res<SimLink>>,
    local: Option<Res<LocalPlayer>>,
    state: Option<Res<State<AppState>>>,
    mut msgs: MessageReader<SimMsg>,
    mut st: ResMut<MusicState>,
    mut resolver: ResMut<Resolver>,
    mut mixer: NonSendMut<Mixer>,
) {
    let st = &mut *st;
    if let Some(link) = &link {
        for u in &link.curr().units {
            st.owners.insert(u.id, u.owner);
        }
    }
    let me = local.and_then(|l| l.0).or_else(|| link.as_ref().map(|l| l.player()));
    for m in msgs.read() {
        if let Some(me) = me {
            let w = threat_weight(&m.0, me, &|id| st.owners.get(&id).copied());
            st.director.engage(w);
        }
    }
    let mut ready = None;
    let mut load = |name: &str| match super::builtin(name).map_or_else(|| resolver.0.track(name), Track::Ready) {
        Track::Ready(s) => {
            let secs = s.frames.len() as f32 / s.sample_rate.max(1) as f32;
            ready = Some(s);
            Load::Ready(secs)
        }
        Track::Pending => Load::Pending,
        Track::Missing => Load::Missing,
    };
    let dt = time.map_or(0.0, |t| t.delta_secs());
    let loading = state.is_some_and(|s| *s.get() == AppState::Loading);
    for o in st.director.advance(dt, &mut load) {
        match o {
            Out::Stop => {
                let fade = resolver.0.profile().and_then(menu_fade).filter(|_| loading && st.menu_track.is_some());
                st.fading = fade.is_some();
                match fade {
                    Some(secs) => mixer.backend.fade_bus(Bus::Music, secs),
                    None => mixer.backend.stop_bus(Bus::Music),
                }
            }
            Out::Play { name, mode } => {
                // A load that is over sooner than the fade, or fails: the next track does not start over its rest.
                if !loading && std::mem::take(&mut st.fading) {
                    mixer.backend.stop_bus(Bus::Music);
                }
                let now = (mode == Mode::Menu).then(|| name.clone());
                if let Some(old) = std::mem::replace(&mut st.menu_track, now) {
                    resolver.0.forget(&old, &name);
                }
                if let Some(s) = ready.take() {
                    mixer.backend.play(&s, Bus::Music, None);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::{Call, CallLog, NullAudio};
    use bevy::time::TimeUpdateStrategy;
    use std::time::Duration;
    use sta_sim::command::Target;
    use sta_sim::{ContentKey, Fixed, Vec3 as SimVec3};

    fn list(names: &[&str]) -> Vec<String> {
        names.iter().map(|s| s.to_string()).collect()
    }

    /// Tracks named `audio-test:<hz>` last 0.4 s in the plugin; the director tests use a table.
    fn secs(name: &str) -> Option<f32> {
        match name {
            "bad" => None,
            n if n.starts_with("menu") => Some(30.0),
            n if n.starts_with("calm") => Some(60.0),
            _ => Some(40.0),
        }
    }

    fn cfg() -> MusicConfig {
        MusicConfig {
            menu: list(&["menu1"]),
            calm: list(&["calm1", "calm2", "calm3"]),
            battle: list(&["war1", "war2"]),
            ..Default::default()
        }
    }

    fn step(d: &mut Director, dt: f32) -> Vec<Out> {
        d.advance(dt, &mut |name| secs(name).map_or(Load::Missing, Load::Ready))
    }

    fn play(name: &str, mode: Mode) -> Out {
        Out::Play { name: name.into(), mode }
    }

    #[test]
    fn replacing_menu_music_interrupts_the_previous_mount_and_its_retry() {
        let mut director = Director::new(cfg());
        director.set_context(Context::Menu);
        assert_eq!(step(&mut director, 0.0), [play("menu1", Mode::Menu)]);
        let mut next = cfg();
        next.menu = list(&["bad"]);
        director.set_config(next);
        assert_eq!(step(&mut director, 0.1), [Out::Stop]);
        director.set_config(cfg());
        assert_eq!(step(&mut director, 0.1), [play("menu1", Mode::Menu)]);
        director.set_config(cfg());
        assert!(step(&mut director, 0.1).is_empty());
    }

    #[test]
    fn silent_until_a_context_is_set() {
        let mut d = Director::new(cfg());
        assert!(step(&mut d, 1.0).is_empty());
        assert_eq!(d.mode(), None);
    }

    #[test]
    fn menu_music_loops_and_stops_for_the_match() {
        let mut d = Director::new(cfg());
        d.set_context(Context::Menu);
        assert_eq!(step(&mut d, 0.1), vec![play("menu1", Mode::Menu)]);
        assert!(step(&mut d, 29.0).is_empty());
        // The only track ends and starts again.
        assert_eq!(step(&mut d, 1.0), vec![play("menu1", Mode::Menu)]);
        d.set_context(Context::Game);
        assert_eq!(step(&mut d, 0.1), vec![Out::Stop, play("calm1", Mode::Calm)]);
    }

    #[test]
    fn a_new_match_starts_at_the_first_track() {
        let mut d = Director::new(cfg());
        d.set_context(Context::Game);
        assert_eq!(step(&mut d, 0.1), vec![play("calm1", Mode::Calm)]);
        assert_eq!(step(&mut d, 60.0), vec![play("calm2", Mode::Calm)]);
        // Back to the menu and into the next match: the cursor starts over.
        d.set_context(Context::Menu);
        step(&mut d, 0.1);
        d.set_context(Context::Game);
        let out = step(&mut d, 0.1);
        assert_eq!(out.last(), Some(&play("calm1", Mode::Calm)), "{out:?}");
        // A different play list in the same context also starts at its first track.
        step(&mut d, 60.0);
        let mut c = cfg();
        c.calm = list(&["calm4", "calm5"]);
        d.set_config(c);
        let out = step(&mut d, 60.0);
        assert_eq!(out, vec![play("calm4", Mode::Calm)]);
    }

    #[test]
    fn calm_playlist_goes_round_robin() {
        let mut d = Director::new(cfg());
        d.set_context(Context::Game);
        let mut names = vec![];
        for _ in 0..5 {
            for o in step(&mut d, 60.0) {
                if let Out::Play { name, .. } = o {
                    names.push(name);
                }
            }
        }
        assert_eq!(names, ["calm1", "calm2", "calm3", "calm1", "calm2"]);
    }

    #[test]
    fn heavy_engagement_switches_to_battle_and_back_after_the_hold() {
        let mut d = Director::new(cfg());
        d.set_context(Context::Game);
        step(&mut d, 0.1);
        d.engage(1.0);
        assert!(step(&mut d, 0.1).is_empty(), "one hit is not a battle");
        d.engage(3.0);
        assert_eq!(step(&mut d, 0.1), vec![Out::Stop, play("war1", Mode::Battle)]);
        assert_eq!(d.mode(), Some(Mode::Battle));
        // Quiet for just under the hold: still battle.
        assert!(step(&mut d, 19.0).is_empty());
        assert_eq!(d.mode(), Some(Mode::Battle));
        // Engagement during battle restarts the hold.
        d.engage(0.25);
        assert!(step(&mut d, 19.0).is_empty());
        assert_eq!(d.mode(), Some(Mode::Battle));
        // The calm playlist resumes where it left off.
        assert_eq!(step(&mut d, 1.5), vec![Out::Stop, play("calm2", Mode::Calm)]);
    }

    #[test]
    fn battle_track_ending_advances_the_battle_list() {
        let mut d = Director::new(MusicConfig { battle_hold: 100.0, ..cfg() });
        d.set_context(Context::Game);
        step(&mut d, 0.1);
        d.engage(5.0);
        assert_eq!(step(&mut d, 0.1), vec![Out::Stop, play("war1", Mode::Battle)]);
        d.engage(1.0);
        assert_eq!(step(&mut d, 40.0), vec![play("war2", Mode::Battle)]);
    }

    #[test]
    fn threat_decays() {
        let mut d = Director::new(cfg());
        d.set_context(Context::Game);
        step(&mut d, 0.1);
        d.engage(2.0);
        step(&mut d, 4.0); // decays 2.0 at 0.5/s
        assert_eq!(d.threat(), 0.0);
        d.engage(2.0);
        assert!(step(&mut d, 0.1).is_empty());
        assert_eq!(d.mode(), Some(Mode::Calm));
    }

    #[test]
    fn engagement_outside_a_match_is_ignored() {
        let mut d = Director::new(cfg());
        d.set_context(Context::Menu);
        d.engage(10.0);
        assert_eq!(d.threat(), 0.0);
    }

    #[test]
    fn without_a_battle_list_calm_keeps_playing() {
        let mut d = Director::new(MusicConfig { battle: vec![], ..cfg() });
        d.set_context(Context::Game);
        step(&mut d, 0.1);
        d.engage(50.0);
        assert!(step(&mut d, 0.1).is_empty());
        assert_eq!(d.mode(), Some(Mode::Calm));
        assert_eq!(d.now_playing(), Some("calm1"));
    }

    #[test]
    fn unloadable_tracks_are_skipped_then_retried() {
        let mut d = Director::new(MusicConfig { calm: list(&["bad", "calm2"]), ..cfg() });
        d.set_context(Context::Game);
        assert_eq!(step(&mut d, 0.1), vec![play("calm2", Mode::Calm)]);

        let mut d = Director::new(MusicConfig { calm: list(&["bad"]), retry: 10.0, ..cfg() });
        d.set_context(Context::Game);
        assert!(step(&mut d, 0.1).is_empty());
        assert!(step(&mut d, 9.0).is_empty(), "no spinning on a bad track");
        let mut found = 0;
        let mut again = |n: &str| {
            found += 1;
            if n == "bad" { Load::Ready(5.0) } else { Load::Missing }
        };
        assert_eq!(d.advance(1.0, &mut again), vec![play("bad", Mode::Calm)]);
        assert_eq!(found, 1);
    }

    #[test]
    fn a_track_still_decoding_is_waited_for_and_not_skipped() {
        let mut d = Director::new(cfg());
        d.set_context(Context::Game);
        let mut asked = Vec::new();
        for _ in 0..3 {
            assert!(d.advance(0.1, &mut |n| { asked.push(n.to_owned()); Load::Pending }).is_empty());
        }
        assert_eq!(asked, ["calm1"; 3]);
        assert_eq!(step(&mut d, 0.1), vec![play("calm1", Mode::Calm)]);
    }

    #[test]
    fn a_scripts_track_loops_in_place_of_the_race_list_until_it_is_stopped() {
        let mut d = Director::new(cfg());
        d.set_context(Context::Game);
        step(&mut d, 0.1);
        d.set_script(Some("theme"));
        assert_eq!(step(&mut d, 0.1), vec![Out::Stop, play("theme", Mode::Script)]);
        // A cineractive holds the race's list, not the script's track; neither does a battle end it.
        d.set_hold(true);
        d.engage(5.0);
        assert!(step(&mut d, 1.0).is_empty());
        assert_eq!(step(&mut d, 40.0), vec![play("theme", Mode::Script)], "over and over");
        d.set_script(Some("theme"));
        assert!(step(&mut d, 1.0).is_empty(), "the same track plays on");
        d.set_script(Some("other"));
        assert_eq!(step(&mut d, 0.1), vec![Out::Stop, play("other", Mode::Script)]);
        d.set_script(None);
        assert_eq!(step(&mut d, 0.1), vec![Out::Stop], "still held");
        d.set_hold(false);
        let out = step(&mut d, 30.0);
        assert_eq!(out, vec![play("calm2", Mode::Calm)], "the race's list goes on");
    }

    #[test]
    fn the_menu_list_skips_a_broken_track_and_wraps_to_its_first() {
        let mut d = Director::new(MusicConfig { menu: list(&["menu1", "bad", "menu2"]), ..cfg() });
        d.set_context(Context::Menu);
        assert_eq!(step(&mut d, 0.1), vec![play("menu1", Mode::Menu)]);
        assert_eq!(step(&mut d, 30.0), vec![play("menu2", Mode::Menu)]);
        assert_eq!(step(&mut d, 30.0), vec![play("menu1", Mode::Menu)]);
    }

    #[test]
    fn a_movie_over_the_menus_starts_the_list_over() {
        let mut d = Director::new(MusicConfig { menu: list(&["menu1", "menu2"]), ..cfg() });
        d.set_context(Context::Menu);
        d.set_hold(true);
        assert!(step(&mut d, 60.0).is_empty(), "nothing plays under the intro");
        d.set_hold(false);
        assert_eq!(step(&mut d, 0.1), vec![play("menu1", Mode::Menu)]);
        d.set_hold(true);
        assert_eq!(step(&mut d, 0.1), vec![Out::Stop]);
        d.set_hold(false);
        assert_eq!(step(&mut d, 0.1), vec![play("menu1", Mode::Menu)]);
    }

    #[test]
    fn empty_playlists_stay_silent() {
        let mut d = Director::new(MusicConfig::default());
        d.set_context(Context::Menu);
        assert!(step(&mut d, 1.0).is_empty());
        d.set_context(Context::Game);
        assert!(step(&mut d, 1.0).is_empty());
    }

    #[test]
    fn leaving_a_match_for_the_menu_swaps_lists() {
        let mut d = Director::new(cfg());
        d.set_context(Context::Game);
        step(&mut d, 0.1);
        d.set_context(Context::Menu);
        assert_eq!(step(&mut d, 0.1), vec![Out::Stop, play("menu1", Mode::Menu)]);
        d.set_context(Context::Silent);
        assert_eq!(step(&mut d, 0.1), vec![Out::Stop]);
        assert_eq!(d.now_playing(), None);
    }

    fn id(n: u32) -> EntityId {
        EntityId(n)
    }

    #[test]
    fn threat_weights_only_count_local_involvement() {
        let me = PlayerId(1);
        let owner = |e: EntityId| Some(PlayerId(if e.0 < 10 { 1 } else { 2 }));
        let w = |ev: SimEvent| threat_weight(&ev, me, &owner);
        let hit = |target: u32, by: u32| SimEvent::Hit {
            target: id(target),
            by: id(by),
            weapon: ContentKey::NONE,
            facing: 0,
            shield: Fixed::ZERO,
            hull: Fixed::ZERO,
            at: SimVec3::from_f32([0.0; 3]),
        };
        assert_eq!(w(hit(1, 11)), 1.0);
        assert_eq!(w(hit(11, 1)), 1.0);
        assert_eq!(w(hit(1, 2)), 0.0, "friendly fire");
        assert_eq!(w(hit(1, 0)), 0.0, "a blast that names no shooter");
        assert_eq!(w(hit(11, 12)), 0.0, "others fighting each other");
        assert_eq!(w(SimEvent::Destroyed { id: id(1), by: Some(id(11)), cause: sta_sim::Removal::Exploded }), 3.0);
        assert_eq!(w(SimEvent::Destroyed { id: id(11), by: Some(id(1)), cause: sta_sim::Removal::Exploded }), 3.0);
        assert_eq!(w(SimEvent::Destroyed { id: id(1), by: None, cause: sta_sim::Removal::Exploded }), 3.0);
        assert_eq!(w(SimEvent::Destroyed { id: id(11), by: None, cause: sta_sim::Removal::Exploded }), 0.0);
        assert_eq!(w(SimEvent::ShieldsDown { id: id(1), facing: 0 }), 1.0);
        assert_eq!(w(SimEvent::ShieldsDown { id: id(11), facing: 0 }), 0.0);
        let fired = |s: u32, t: Target| SimEvent::Fired { shooter: id(s), weapon: ContentKey::NONE, hardpoint: 0, target: t };
        assert_eq!(w(fired(1, Target::Entity(id(11)))), 0.25);
        assert_eq!(w(fired(11, Target::Entity(id(1)))), 0.25);
        assert_eq!(w(fired(11, Target::Entity(id(12)))), 0.0);
        assert_eq!(w(SimEvent::Spawned { id: id(1) }), 0.0);
    }

    // -- through Bevy and the null backend ------------------------------------

    fn app(cfg: MusicConfig, ctx: Context) -> (App, CallLog) {
        let (null, log) = NullAudio::new();
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(1.0)))
            .insert_non_send(Mixer::new(Box::new(null)))
            .insert_resource(crate::audio::AudioTestTones(true))
            .add_plugins(crate::audio::AudioPlugin::default())
            .insert_resource(cfg)
            .insert_resource(ctx);
        crate::app::configure_sets(&mut app);
        app.update();
        app.update();
        log.drain();
        (app, log)
    }

    fn plays(log: &CallLog) -> Vec<String> {
        log.drain()
            .into_iter()
            .filter_map(|c| match c {
                Call::Play { name, bus: Bus::Music, .. } => Some(name),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn remount_restarts_a_same_named_menu_track_once_even_before_it_ends() {
        use crate::shared::mounted::Mounted;

        let (mut app, log) = app(MusicConfig { menu: list(&["audio-test:100"]), ..default() }, Context::Silent);
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::ZERO));
        app.insert_resource(Mounted(sta_vfs::Vfs::default()));
        *app.world_mut().resource_mut::<Context>() = Context::Menu;
        app.update();
        assert_eq!(plays(&log), ["audio-test:100"]);
        app.world_mut().resource_mut::<Mounted>().0 = sta_vfs::Vfs::default();
        app.update();
        app.update();
        let calls: Vec<_> = log.drain().into_iter().filter(|c| matches!(c,
            Call::StopBus { bus: Bus::Music } | Call::Play { bus: Bus::Music, .. }
        )).collect();
        assert_eq!(calls, [
            Call::StopBus { bus: Bus::Music },
            Call::Play { name: "audio-test:100".into(), bus: Bus::Music, at: None },
        ]);
    }

    #[test]
    fn plugin_plays_the_menu_then_the_game_playlist_on_the_music_bus() {
        let c = MusicConfig {
            menu: list(&["audio-test:100"]),
            calm: list(&["audio-test:200", "audio-test:300"]),
            ..Default::default()
        };
        let (mut app, log) = app(c, Context::Silent);
        app.update();
        assert!(log.drain().is_empty());
        *app.world_mut().resource_mut::<Context>() = Context::Menu;
        app.update();
        assert_eq!(log.drain(), vec![Call::Play { name: "audio-test:100".into(), bus: Bus::Music, at: None }]);
        *app.world_mut().resource_mut::<Context>() = Context::Game;
        app.update();
        assert_eq!(
            log.drain(),
            vec![Call::StopBus { bus: Bus::Music }, Call::Play { name: "audio-test:200".into(), bus: Bus::Music, at: None }]
        );
        // Tones last 0.4 s, the clock moves 1 s a frame: the next track follows.
        app.update();
        assert_eq!(plays(&log), ["audio-test:300"]);
        app.update();
        assert_eq!(plays(&log), ["audio-test:200"]);
    }

    /// Evolution and Roots fade the menu music out over five seconds as a match loads, under the loading screen's own
    /// track where there is one, and cut what is left of it when the next track starts; the other games play it until the
    /// match begins and cut it.
    #[test]
    fn the_menu_music_fades_out_in_evolution_and_roots_and_is_cut_elsewhere() {
        struct Of(sta_content::Profile);
        impl super::super::SoundResolver for Of {
            fn resolve(&mut self, _: &str) -> Option<super::super::Sound> {
                None
            }
            fn profile(&self) -> Option<sta_content::Profile> {
                Some(self.0)
            }
        }
        let start = |name: &str| Call::Play { name: name.into(), bus: Bus::Music, at: None };
        let (fade, cut) = (Call::FadeBus { bus: Bus::Music, secs: 5.0 }, Call::StopBus { bus: Bus::Music });
        for profile in sta_content::Profile::ALL {
            let fades = matches!(profile, sta_content::Profile::FleetOps4 | sta_content::Profile::Fo4);
            for own in [None, Some("audio-test:110")] {
                let (mut app, log) = app(MusicConfig { menu: list(&["audio-test:100"]), calm: list(&["audio-test:200"]), ..default() }, Context::Silent);
                app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::ZERO));
                app.insert_resource(Resolver(Box::new(Of(profile))));
                app.insert_resource(crate::game::flow::MenuMusic { shell: None, pool: Vec::new(), loading: own.map(str::to_owned) });
                let heard = |app: &mut App, state: AppState| {
                    app.insert_resource(State::new(state));
                    app.update();
                    log.drain().into_iter().filter(|c| matches!(c, Call::StopBus { .. } | Call::FadeBus { .. } | Call::Play { .. })).collect::<Vec<_>>()
                };
                assert_eq!(heard(&mut app, AppState::FrontEnd), [start("audio-test:100")], "{profile:?}");
                if let Some(own) = own {
                    app.world_mut().resource_mut::<MusicConfig>().menu = list(&[own]);
                }
                let loading = match (own, fades) {
                    (None, true) => vec![fade.clone()],
                    (None, false) => vec![],
                    (Some(own), true) => vec![fade.clone(), start(own)],
                    (Some(own), false) => vec![cut.clone(), start(own)],
                };
                assert_eq!(heard(&mut app, AppState::Loading), loading, "{profile:?} {own:?}");
                assert_eq!(heard(&mut app, AppState::InGame), [cut.clone(), start("audio-test:200")], "{profile:?} {own:?}");
                if own.is_none() && fades {
                    // A load that fails while the music still fades.
                    heard(&mut app, AppState::FrontEnd);
                    assert_eq!(heard(&mut app, AppState::Loading), std::slice::from_ref(&fade), "{profile:?}");
                    assert_eq!(heard(&mut app, AppState::FrontEnd), [cut.clone(), start("audio-test:100")], "{profile:?}");
                }
            }
        }
    }

    #[test]
    fn a_full_screen_movie_holds_the_menu_music_but_not_a_match() {
        use crate::media::Movies;
        let c = MusicConfig { menu: list(&["audio-test:100", "audio-test:110"]), calm: list(&["audio-test:200"]), ..Default::default() };
        let (mut app, log) = app(c, Context::Silent);
        app.insert_resource(Movies::busy_for_test());
        *app.world_mut().resource_mut::<Context>() = Context::Menu;
        app.update();
        app.update();
        assert!(plays(&log).is_empty(), "the menu list waits for the movie");
        app.insert_resource(Movies::default());
        app.update();
        assert_eq!(plays(&log), ["audio-test:100"], "and starts from its first track");
        app.insert_resource(Movies::busy_for_test());
        app.update();
        assert!(log.drain().contains(&Call::StopBus { bus: Bus::Music }));
        app.insert_resource(Movies::default());
        app.update();
        assert_eq!(plays(&log), ["audio-test:100"], "again from the first track");
        app.insert_resource(Movies::busy_for_test());
        *app.world_mut().resource_mut::<Context>() = Context::Game;
        app.update();
        assert_eq!(plays(&log), ["audio-test:200"], "a match's music is not held");
    }

    #[test]
    fn plugin_goes_to_battle_on_sim_events_about_the_local_player() {
        use crate::sim_link::SimLinkPlugin;
        use sta_sim::command::LocalRouter;
        use sta_sim::fake::ScriptedSource;

        let db = sta_content::ContentDb::builder().build().unwrap();
        let script = "{ units: [
            { id: 1, owner: 1, hull: 100, rails: [{ at: 0, pos: { x: 0, y: 0, z: 0 } }] },
            { id: 2, owner: 2, hull: 100, rails: [{ at: 0, pos: { x: 9, y: 0, z: 0 } }] },
        ] }";
        let source = ScriptedSource::from_json5(script, &db).unwrap();
        let c = MusicConfig {
            calm: list(&["audio-test:200"]),
            battle: list(&["audio-test:900"]),
            // Long tracks are not available as tones, so keep the hold short and rely on StopBus ordering.
            battle_hold: 3.0,
            ..Default::default()
        };
        let (mut app, log) = app(c, Context::Game);
        app.add_plugins(SimLinkPlugin)
            .insert_resource(SimLink::new(Box::new(source), Box::new(LocalRouter::new()), PlayerId(1)));
        app.update();
        let first = plays(&log);
        assert!(first.iter().all(|n| n == "audio-test:200"), "{first:?}");

        let hit = SimEvent::Hit {
            target: id(1),
            by: id(2),
            weapon: ContentKey::NONE,
            facing: 0,
            shield: Fixed::ZERO,
            hull: Fixed::ZERO,
            at: SimVec3::from_f32([0.0; 3]),
        };
        for _ in 0..4 {
            app.world_mut().write_message(SimMsg(hit.clone()));
        }
        app.update();
        let calls = log.drain();
        assert!(calls.contains(&Call::StopBus { bus: Bus::Music }), "{calls:?}");
        assert!(calls.contains(&Call::Play { name: "audio-test:900".into(), bus: Bus::Music, at: None }), "{calls:?}");
        assert_eq!(app.world().resource::<MusicState>().director.mode(), Some(Mode::Battle));
    }

    /// The cineractive stops the ambient music, none starts while it is on, and a new track starts
    /// when it ends (a script's own music is another stream and does not come through here).
    #[test]
    fn a_cineractive_stops_the_ambient_music_and_a_new_track_starts_after_it() {
        use crate::shared::run::CineractiveState;
        let c = MusicConfig { calm: list(&["audio-test:200", "audio-test:300"]), ..Default::default() };
        let (mut app, log) = app(c, Context::Game);
        app.init_resource::<CineractiveState>();
        app.update();
        let _ = log.drain();
        app.world_mut().resource_mut::<CineractiveState>().on = true;
        app.update();
        let calls = log.drain();
        assert!(calls.contains(&Call::StopBus { bus: Bus::Music }), "{calls:?}");
        assert!(!calls.iter().any(|c| matches!(c, Call::Play { .. })), "no track starts under the cineractive: {calls:?}");
        app.update();
        app.update();
        assert!(plays(&log).is_empty(), "still none while it is on");
        app.world_mut().resource_mut::<CineractiveState>().on = false;
        app.update();
        assert_eq!(plays(&log).len(), 1, "a track starts when the cineractive ends");
    }
}
