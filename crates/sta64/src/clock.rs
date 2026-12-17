//! The animation clock (docs/WORKPLAN.md S9, docs/TESTBENCH.md "Determinism
//! and the animation clock").
//!
//! Anything that moves on screen reads [`AnimClock`], never Bevy's `Time`.
//! Cosmetic random sequences take their seed from [`AnimClock::seed`], per
//! object from [`AnimClock::entity_key`] (the sim's id, never a Bevy
//! `Entity`). Effects integrated per frame advance in fixed
//! [`AnimClock::SUBSTEP`]s. Bevy's `Time` is for what is not seen: logs,
//! file polling, profiling, and this clock's own wall input.
//!
//! The clock also decides how many sim ticks a frame runs; the sim link
//! asks it with [`AnimClock::begin_frame`] and reports each tick it ran.

use bevy::prelude::*;
use sta_sim::{EntityId, TICK_HZ, Tick};

/// Where frame time comes from.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum ClockMode {
    /// Players: real frame time; cosmetic loops may follow [`AnimClock::wall`]
    /// while the sim is paused.
    #[default]
    Wall,
    /// The bench: every `App::update` is one frame of `step` seconds (the
    /// scene's `Step=`), so every frame's alpha is the same on every run, and
    /// `wall` is sim-driven too.
    Bench { step: f64 },
}

/// The player's game-speed choice for a local Instant Action match. It is no clock state of its
/// own: at the start of the match it becomes a write of the session's game-speed setting
/// ([`MatchSpeed::setting`]), the same setting a mission script writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MatchSpeed {
    Slow,
    #[default]
    Normal,
    Fast,
}

impl MatchSpeed {
    pub fn next(self) -> Self {
        match self {
            Self::Slow => Self::Normal,
            Self::Normal => Self::Fast,
            Self::Fast => Self::Slow,
        }
    }

    pub fn label(self) -> &'static str {
        // Stock sprite fonts need the ASCII multiplier suffix.
        match self {
            Self::Slow => "0.5x",
            Self::Normal => "1x",
            Self::Fast => "2x",
        }
    }

    /// The session setting this choice writes, `None` for the profile's default setting (no
    /// write). STA64's 1x stands for the default setting; "0.5x" writes half the default, rounded
    /// up and at least one, so it is only near half where the default is odd, and "2x" writes
    /// twice it. Interim, an STA64 rule: the shell's own setting steps are not offered
    /// (docs/todo/mission-gamespeed-shared.md).
    pub fn setting(self, speed: sta_content::GameSpeed) -> Option<u16> {
        let default = speed.default_setting.clamp(1, i64::from(u16::MAX)) as u32;
        let setting = match self {
            Self::Slow => default.div_ceil(2),
            Self::Normal => return None,
            Self::Fast => default * 2,
        };
        Some(u16::try_from(setting).unwrap_or(u16::MAX).max(1))
    }
}

/// The pace the session's game-speed setting (lockstep state the sim keeps, written by a mission
/// script's `Game.gameSpeed` and by the player's speed choice alike, the last writer winning) sets,
/// relative to the session's default setting. The engines run the simulation at the setting
/// times `GAMESPEED_SCALING` of real time (read from the executable, static); STA64's 1x stands
/// for the profile's default setting, so the setting scales the clock by its ratio to that
/// default. 1 until someone writes one.
pub fn game_speed_factor(setting: Option<u16>, speed: sta_content::GameSpeed) -> f64 {
    match setting {
        Some(n) if speed.default_setting > 0 => f64::from(n) / speed.default_setting as f64,
        _ => 1.0,
    }
}

/// The pace a session starts at, relative to real time: the profile's default setting times
/// `GAMESPEED_SCALING` (`cfgDEFAULT_GAMESPEED`, read from the executable, static), worked out in
/// single precision as the engine does, so the compiled values give real time exactly. STA64's 1x
/// and the session's setting ([`game_speed_factor`]) are relative to this pace.
pub fn session_pace(speed: sta_content::GameSpeed) -> f64 {
    let pace = speed.default_setting as f32 * speed.scaling.to_f32();
    if pace.is_finite() && pace > 0.0 { f64::from(pace) } else { 1.0 }
}

/// The wall-clock pace of the sim, relative to real time, that the clock is set to each frame
/// ([`AnimClock::set_game_speed`]): the session's setting relative to the default
/// ([`game_speed_factor`]) times the session's own pace ([`session_pace`]). While a cineractive
/// runs it is real time exactly, whatever the setting and the pace: the engines' speed modifier is
/// 1.0 in their cineractive mode (Roots: the cineractive's constructor sets the view mode the
/// modifier tests; Armada I the same; read from the executable, static).
pub fn wall_pace(setting: Option<u16>, speed: sta_content::GameSpeed, cineractive: bool) -> f64 {
    if cineractive { 1.0 } else { game_speed_factor(setting, speed) * session_pace(speed) }
}

/// Anim time: sim time at the last tick plus `alpha` ticks. Stands while
/// the sim is paused.
#[derive(Resource, Debug, Clone)]
pub struct AnimClock {
    mode: ClockMode,
    /// The session's game speed relative to its default setting ([`game_speed_factor`]).
    game_speed: f64,
    /// Ticks the sim has run.
    tick: Tick,
    /// Frame time not yet turned into ticks, in seconds.
    debt: f64,
    alpha: f32,
    paused: bool,
    seed: u64,
    wall: f64,
    /// Seconds the last frame added to `wall`.
    frame_dt: f64,
    /// Seconds of frames shown while the game ran ([`played`](Self::played)).
    played: f64,
    /// The next frame adds no time and runs [`OPENING_TICKS`] (the sim starts with the first frame shown).
    skip_dt: bool,
}

/// The first tick of a mission, before any script has thought (the script thinks after a tick).
const OPENING_FIRST_TICK: u32 = 1;
/// A command the script queued in a think after tick N applies on tick N+1 (`SimLink::tick` steps
/// first and thinks after; pinned by `sim_link::tests::a_controller_command_applies_on_the_next_tick`):
/// the script's own first update.
const OPENING_APPLY: u32 = 1;
/// A set-up that waits one script update (a monitor whose hook fires on the update after the first).
const OPENING_ONE_UPDATE_LATE: u32 = 1;
/// A reply the set-up waits for (a shot aimed at a unit the set-up has just spawned).
const OPENING_REPLY: u32 = 1;

/// Ticks a launched mission runs before its first frame is shown: the host's latencies added up, so
/// that a script's start-of-mission set-up (removals, a cineractive, a shot) has applied before the
/// first frame is drawn, and not the default strategy camera over units the set-up replaces. A set-up
/// that is one more update late still shows its first frame early. No mission time is owed for the
/// ticks: they are the script's tick 0 (the original's own order is not measured).
pub const OPENING_TICKS: u32 = OPENING_FIRST_TICK + OPENING_APPLY + OPENING_ONE_UPDATE_LATE + OPENING_REPLY;

impl Default for AnimClock {
    fn default() -> Self {
        AnimClock::new(ClockMode::Wall, 0)
    }
}

impl AnimClock {
    /// Fixed step for anything integrated per frame (particles, trails).
    pub const SUBSTEP: f64 = 1.0 / 120.0;
    /// At most this many ticks per frame; a longer stall is dropped rather
    /// than caught up in a burst.
    pub const MAX_TICKS_PER_FRAME: u32 = 8;

    pub fn new(mode: ClockMode, seed: u64) -> AnimClock {
        AnimClock { mode, game_speed: 1.0, tick: 0, debt: 0.0, alpha: 0.0, paused: false, seed, wall: 0.0, frame_dt: 0.0, played: 0.0, skip_dt: false }
    }

    pub fn mode(&self) -> ClockMode {
        self.mode
    }

    /// A bench clock's frame step from now on (0 holds anim time and the sim still); a wall clock
    /// is left as it is. The headless mission renderer paces its run with it.
    pub fn set_bench_step(&mut self, step: f64) {
        if let ClockMode::Bench { step: s } = &mut self.mode {
            *s = step.max(0.0);
        }
    }

    /// Pace wall-clock ticks by the session's game speed ([`game_speed_factor`]); a bench clock
    /// keeps its fixed step.
    pub fn set_game_speed(&mut self, factor: f64) {
        self.game_speed = if factor.is_finite() && factor > 0.0 { factor } else { 1.0 };
    }

    /// Anim time in seconds: sim time at the last tick plus alpha of a tick.
    pub fn now(&self) -> f64 {
        (self.tick as f64 + self.alpha as f64) / TICK_HZ as f64
    }

    /// Interpolation between the last two ticks, 0..1.
    pub fn alpha(&self) -> f32 {
        self.alpha
    }

    /// Seconds of frames shown, running while paused: only for loops stock
    /// keeps running while paused (running lights, glows). In bench mode it
    /// counts frame steps, so it repeats too.
    pub fn wall(&self) -> f64 {
        self.wall
    }

    /// Seconds of frames shown while the game was not paused, at the frames' own pace (not scaled by
    /// the game speed; a bench clock counts its frame steps). The pace of what the originals step
    /// once per drawn game cycle: their cycles run once per drawn frame, skip the pause and only
    /// scale their time step by the game speed (read from the executables, static). A frame with no
    /// sim to step ([`advance_idle`](Self::advance_idle): a map shown before its sim is linked, the
    /// model viewer) plays no time either.
    pub fn played(&self) -> f64 {
        self.played
    }

    /// Seconds the last frame added to [`wall`](Self::wall); the step for
    /// per-frame cosmetic motion that follows wall time (spin, light swing).
    pub fn frame_dt(&self) -> f32 {
        self.frame_dt as f32
    }

    /// Seed for cosmetic random sequences; fixed in bench mode.
    pub fn seed(&self) -> u64 {
        self.seed
    }

    /// Cosmetic seed for one sim entity: the same for that id on every run.
    pub fn entity_key(&self, id: EntityId) -> u64 {
        splitmix64(self.seed ^ splitmix64(id.0 as u64))
    }

    /// Ticks the sim has run.
    pub fn tick(&self) -> Tick {
        self.tick
    }

    pub fn paused(&self) -> bool {
        self.paused
    }

    pub fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
    }

    /// Start a frame `real_dt` seconds after the last one (ignored in bench
    /// mode) and say how many ticks are due. Run them, calling
    /// [`ticked`](Self::ticked) after each, then [`end_frame`](Self::end_frame).
    pub fn begin_frame(&mut self, real_dt: f64) -> u32 {
        // A start that is paused keeps its opening for the first unpaused frame.
        if self.skip_dt && !self.paused {
            self.skip_dt = false;
            // The first frame shown runs the mission's opening ticks and no more, so the script's
            // opening requests are on screen with it, not a frame later.
            self.frame_dt = 0.0;
            return OPENING_TICKS;
        }
        let dt = match self.mode {
            ClockMode::Wall => real_dt.max(0.0),
            ClockMode::Bench { step } => step,
        };
        self.wall += dt;
        self.frame_dt = dt;
        if self.paused {
            return 0;
        }
        self.played += dt;
        self.debt += match self.mode {
            ClockMode::Wall => dt * self.game_speed,
            ClockMode::Bench { .. } => dt,
        };
        ((self.debt * TICK_HZ as f64) as u32).min(Self::MAX_TICKS_PER_FRAME)
    }

    /// The sim is about to start (a mission shown after its load): drop the time owed and
    /// let the next frame, the first one shown, run the opening ticks and add no time.
    pub fn start_fresh(&mut self) {
        self.debt = 0.0;
        self.skip_dt = true;
    }

    /// A frame with no sim to step (the model viewer, a map before its sim is
    /// linked): only `wall` and `frame_dt` advance.
    pub fn advance_idle(&mut self, real_dt: f64) {
        let dt = match self.mode {
            ClockMode::Wall => real_dt.max(0.0),
            ClockMode::Bench { step } => step,
        };
        self.wall += dt;
        self.frame_dt = dt;
    }

    /// A frame the bench holds still (a frame settling, a paused session): nothing
    /// integrated per frame moves and `wall` stays, so a held picture is the one
    /// the last tick left, however many frames it is held for.
    pub fn hold(&mut self) {
        self.frame_dt = 0.0;
    }

    /// One tick ran.
    pub fn ticked(&mut self) {
        self.tick += 1;
        self.debt = (self.debt - 1.0 / TICK_HZ as f64).max(0.0);
    }

    /// Close the frame: drop debt beyond one tick (a stall or the per-frame
    /// cap; anim time does not race to catch up) and set alpha.
    pub fn end_frame(&mut self) {
        let tick_len = 1.0 / TICK_HZ as f64;
        if self.debt > tick_len {
            self.debt = tick_len;
        }
        self.alpha = (self.debt * TICK_HZ as f64).clamp(0.0, 1.0) as f32;
    }
}

/// Advances [`AnimClock::wall`] each frame when no sim link steps it. Add it
/// `run_if(not(resource_exists::<SimLink>))`, before the animation systems.
pub fn advance_idle_clock(time: Res<Time<Real>>, mut clock: ResMut<AnimClock>) {
    clock.advance_idle(time.delta_secs_f64());
}

/// SplitMix64 finaliser: a cheap, well-mixed, portable hash of a `u64`.
pub(crate) fn splitmix64(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn played_time_skips_the_pause_and_ignores_the_game_speed() {
        let mut clock = AnimClock::new(ClockMode::Wall, 0);
        clock.set_game_speed(2.0);
        clock.begin_frame(0.5);
        clock.end_frame();
        assert_eq!(clock.played(), 0.5, "not scaled by the game speed");
        clock.set_paused(true);
        clock.begin_frame(0.25);
        clock.end_frame();
        assert_eq!(clock.played(), 0.5, "paused: no time played");
        assert_eq!(clock.wall(), 0.75, "wall time runs on");
    }

    #[test]
    fn the_players_choice_writes_the_session_setting_and_the_clock_follows_the_setting_alone() {
        let rules = sta_content::GameSpeed { default_setting: 3, scaling: sta_content::Fixed::ONE };
        for (speed, label, setting) in [(MatchSpeed::Slow, "0.5x", Some(2)), (MatchSpeed::Normal, "1x", None), (MatchSpeed::Fast, "2x", Some(6))] {
            assert_eq!((speed.label(), speed.setting(rules)), (label, setting));
        }
        let one = sta_content::GameSpeed { default_setting: 1, ..rules };
        assert_eq!(MatchSpeed::Slow.setting(one), Some(1), "never below one");
        let rules = sta_content::GameSpeed { default_setting: 4, ..rules };
        assert_eq!(game_speed_factor(None, rules), 1.0);
        assert_eq!(game_speed_factor(Some(4), rules), 1.0);
        assert_eq!(game_speed_factor(Some(8), rules), 2.0);
        let four_ticks = 4.0 / TICK_HZ as f64;
        let mut wall = AnimClock::default();
        wall.set_game_speed(game_speed_factor(Some(8), rules));
        assert_eq!(frames(&mut wall, four_ticks, 1), [8]);
        assert_eq!(wall.wall(), four_ticks, "wall time stays real time");
        // A later write (the script's after the player's, or the other way) replaces the pace;
        // nothing multiplies on top.
        wall.set_game_speed(game_speed_factor(Some(1), rules));
        assert_eq!(frames(&mut wall, four_ticks, 1), [1]);
        wall.set_game_speed(f64::NAN);
        assert_eq!(frames(&mut wall, four_ticks, 1), [4], "a bad factor falls back to 1x");
        // A cineractive runs at real time: 1x where the default setting's modifier is one.
        wall.set_paused(true);
        assert_eq!(wall.begin_frame(four_ticks), 0, "a pause holds whatever the speed");
        let mut bench = AnimClock::new(ClockMode::Bench { step: four_ticks }, 0);
        bench.set_game_speed(2.0);
        assert_eq!(bench.begin_frame(1.0), 4, "a bench clock keeps its fixed step");
    }

    #[test]
    fn a_session_starts_at_the_default_setting_times_the_scaling() {
        use sta_content::{Fixed, GameSpeed, Profile, Rules};
        assert_eq!(session_pace(GameSpeed::compiled()), 1.0, "the compiled values are real time exactly");
        let doubled = GameSpeed { default_setting: 6, ..GameSpeed::compiled() };
        assert_eq!(session_pace(doubled), 2.0);
        let halved = GameSpeed { default_setting: 3, scaling: Fixed::from_f64(1.0 / 6.0) };
        assert!((session_pace(halved) - 0.5).abs() < 1e-6);
        assert_eq!(session_pace(GameSpeed { default_setting: 0, ..GameSpeed::compiled() }), 1.0);
        // Through the pace the clock is set to: the session's own pace, then a setting relative to it.
        let four_ticks = 4.0 / TICK_HZ as f64;
        let mut wall = AnimClock::default();
        wall.set_game_speed(wall_pace(None, doubled, false));
        assert_eq!(frames(&mut wall, four_ticks, 1), [8], "no setting written: the session's default pace");
        wall.set_game_speed(wall_pace(Some(3), doubled, false));
        assert_eq!(frames(&mut wall, four_ticks, 1), [4], "half the default setting: half the session's pace");
        // A cineractive runs at real time exactly, also where the header sets another pace.
        let header = Rules::from_header("int cfgDEFAULT_GAMESPEED = 6;\nfloat GAMESPEED_SCALING = 0.5;\n").0;
        let roots = header.game_speed(Profile::Fo4);
        assert_eq!(wall_pace(None, roots, false), 3.0);
        assert_eq!(wall_pace(Some(12), roots, false), 6.0);
        assert_eq!(wall_pace(Some(12), roots, true), 1.0);
        wall.set_game_speed(wall_pace(Some(12), roots, true));
        assert_eq!(frames(&mut wall, four_ticks, 1), [4]);
        // Every other profile ignores the keys: real time at the default setting.
        for other in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Sta1Classic] {
            assert_eq!(wall_pace(None, header.game_speed(other), false), 1.0, "{other:?}");
        }
    }

    /// Run frames of `dt` and return the ticks each frame ran.
    fn frames(clock: &mut AnimClock, dt: f64, n: usize) -> Vec<u32> {
        (0..n)
            .map(|_| {
                let due = clock.begin_frame(dt);
                for _ in 0..due {
                    clock.ticked();
                }
                clock.end_frame();
                due
            })
            .collect()
    }

    #[test]
    fn a_start_that_is_paused_runs_its_opening_on_the_first_unpaused_frame() {
        let mut c = AnimClock::new(ClockMode::Wall, 1);
        c.start_fresh();
        c.set_paused(true);
        assert_eq!(c.begin_frame(0.1), 0);
        c.end_frame();
        c.set_paused(false);
        assert_eq!(c.begin_frame(5.0), OPENING_TICKS);
    }

    #[test]
    fn wall_mode_runs_thirty_ticks_a_second() {
        let mut c = AnimClock::new(ClockMode::Wall, 1);
        let ran: u32 = frames(&mut c, 1.0 / 60.0, 120).iter().sum();
        assert!((59..=60).contains(&ran), "{ran}");
        assert!((c.now() - 2.0).abs() < 1.0 / 30.0, "{}", c.now());
        assert!((0.0..=1.0).contains(&c.alpha()));
        assert!((c.wall() - 2.0).abs() < 1e-9);
    }

    #[test]
    fn a_fresh_start_runs_the_opening_ticks_on_the_first_frame_whatever_dt_that_frame_had() {
        let mut c = AnimClock::new(ClockMode::Wall, 1);
        c.start_fresh();
        assert_eq!(c.begin_frame(5.0), OPENING_TICKS, "a load's long frame is not time owed");
        for _ in 0..OPENING_TICKS {
            c.ticked();
        }
        c.end_frame();
        assert_eq!(c.wall(), 0.0);
        // The next frame is an ordinary one: 0.1 s is three ticks, not a catch-up burst.
        assert_eq!(c.begin_frame(0.1), 3);
    }

    #[test]
    fn pause_holds_anim_time_but_not_wall() {
        let mut c = AnimClock::new(ClockMode::Wall, 1);
        frames(&mut c, 0.05, 10);
        let (now, wall) = (c.now(), c.wall());
        c.set_paused(true);
        assert_eq!(frames(&mut c, 0.05, 10), vec![0; 10]);
        assert_eq!(c.now(), now);
        assert!(c.wall() > wall);
    }

    #[test]
    fn long_frames_do_not_burst() {
        let mut c = AnimClock::new(ClockMode::Wall, 1);
        assert_eq!(frames(&mut c, 5.0, 1), vec![AnimClock::MAX_TICKS_PER_FRAME]);
        assert!(c.alpha() <= 1.0);
        // The rest of the five seconds is dropped, not caught up.
        let after: u32 = frames(&mut c, 0.0, 3).iter().sum();
        assert!(after <= 1, "{after}");
    }

    #[test]
    fn bench_mode_ignores_real_time() {
        let run = |dts: &[f64]| {
            let mut c = AnimClock::new(ClockMode::Bench { step: 1.0 / 60.0 }, 7);
            let ticks: Vec<u32> = dts.iter().flat_map(|&dt| frames(&mut c, dt, 1)).collect();
            (ticks, c.alpha(), c.now(), c.wall())
        };
        assert_eq!(run(&[0.001, 0.5, 0.016, 0.1]), run(&[0.3, 0.0, 0.02, 0.0]));
    }

    #[test]
    fn entity_keys_are_stable_and_distinct() {
        let c = AnimClock::new(ClockMode::Wall, 42);
        assert_eq!(c.entity_key(EntityId(3)), AnimClock::new(ClockMode::Wall, 42).entity_key(EntityId(3)));
        assert_ne!(c.entity_key(EntityId(3)), c.entity_key(EntityId(4)));
        assert_ne!(c.entity_key(EntityId(3)), AnimClock::new(ClockMode::Wall, 43).entity_key(EntityId(3)));
    }
}
