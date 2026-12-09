//! The headless mission renderer (docs/TESTBENCH.md, "Mission frames"): a campaign mission played
//! through the whole client, drawn offscreen, with frames and the presentation state dumped on
//! triggers, so presentation bugs of a mission (cutscenes, fades, the bridge scene, movies) can be
//! reproduced without a window.
//!
//! `sta64 --mission-render <map stem> --plan <plan.lua> [--dump-on shot,bridge,movie,fade,...]
//! [--dump-at <secs,..>] [--dump-every <frames>] [--fast-until <secs>] [--stop-at <secs>]
//! [--frame-size WxH] [--frame-dir DIR]`
//!
//! # How a mission point is reached: real play
//!
//! The run is the player's own client (`lib.rs` `run`, the front end's plugins and resources),
//! started the way a player starts a mission (`StartMission`, the loading screen, the match), on
//! the converted missions of the player's user data. Nothing is skipped or forced: the scripted
//! player of the sim-only playthrough tool ([`sta_mission::playthrough::Plan`], the same plan file
//! `tools/mission_playthrough.py` takes) plays the human seat. It is resumed every
//! [`PLAN_EVERY`] ticks over the client's own sim view and mission runtime and its orders go
//! through the sim link as the local player's commands. The script therefore reaches its ending
//! only through its own objectives and flags, as in a played game. Prompts that wait for the
//! player (a message box, the objectives panel, a script's wait for Enter) are answered with Enter
//! after [`PROMPT_FRAMES`] frames, as the sim-only playthrough's stand-in host does, and the
//! deployment screen enters on its own (the player option for that).
//!
//! `--keep-alive <label,..>` is a test aid, not play: it makes the labelled units immortal
//! through the sandbox edit, for plans that cannot yet win the fights on their own. It is logged
//! as such in `plan.jsonl`, and a dump reached with it must say so. There is no "win now" or jump.
//!
//! The renderer attaches to that live run instead of loading a save taken at the point of
//! interest. A save would also have to come from such a client run, the client refuses to save
//! while a cutscene or movie plays (which is where presentation bugs are), and a mission's AI
//! plans are not in a save (`game::mission_host`, "Not replay-safe"). The run is fast-forwarded
//! instead: before `--fast-until` every frame runs [`FAST_TICKS`] sim ticks, after it one tick a
//! frame, and Bevy's clocks advance by the same simulated time (`TimeUpdateStrategy`), so fades,
//! titles, the cineractive camera and movies keep step with the sim at either speed.
//!
//! # Dumps
//!
//! A dump is due on a presentation event of the kinds `--dump-on` names (each script shot, a
//! cineractive turning on or off, the bridge calls, movie requests and the client's movie start
//! and end, fade requests and their end, titles), at a sim time of `--dump-at`, or every
//! `--dump-every` frames after `--fast-until`. The sim and every clock are then held (a frame step
//! of 0) while the picture settles for [`SETTLE`] frames, a PNG of the offscreen frame is written,
//! and one JSON line of the presentation state as drawn goes to `state.jsonl` ([`sample`]: fade,
//! cineractive, bridge scene and overlay, movies, cameras, visible entities, sky). Events of
//! frames that ran several ticks are dumped after the last of them. The plan's notes and the
//! orders it gave are in `plan.jsonl`.
//!
//! # Offscreen
//!
//! The app has a primary [`Window`] (the chosen size, so the UI lays out as for a window of that
//! size) but no window system: winit is not added and the window has no surface. Every camera the
//! client makes for the window draws into one offscreen image instead ([`retarget`]), and the
//! highest-ordered of them is the UI's default camera, as the window's would be.
//!
//! # Movies
//!
//! Movies play as in a window: the client's decoder fills the movie panels and the bridge
//! screen at the simulated time, and their end is reported to the script by the same path as in
//! a played game. Audio goes to the null backend; no sound device is opened.
//!
//! Without a renderer (a test app on `MinimalPlugins`) the same triggers write the state lines
//! with no PNG.

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use bevy::asset::RenderAssetUsages;
use bevy::camera::{CameraUpdateSystems, ImageRenderTarget, RenderTarget};
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk};
use bevy::time::TimeUpdateStrategy;
use bevy::window::WindowRef;
use sta_mission::playthrough::{Event, PLAN_EVERY, Plan, PlanWorld};
use sta_sim::SimEvent;
use sta_sim::present::{Arg, Presentation};

use crate::app::{AppState, GameSet};
use crate::clock::AnimClock;
use crate::frontend::campaign::{Campaigns, StartMission};
use crate::game::mission_host::{MissionHandle, MissionLaunch};
use crate::sim_link::{ContentRes, SimLink, SimMsg};

/// Sim ticks a frame runs before `--fast-until` (the clock's own cap per frame).
pub const FAST_TICKS: u32 = AnimClock::MAX_TICKS_PER_FRAME;
/// Frames the picture is held still before it is captured: pipelines, textures and the UI
/// layout of the held state settle.
pub const SETTLE: u32 = 8;
/// Frames in the front end before the mission is started.
const FRONT_END_FRAMES: u32 = 4;
/// Frames a prompt stays open before the scripted player answers it with Enter.
const PROMPT_FRAMES: u32 = 4;
/// Frames a mission may take to start (front end, loading) before the run gives up.
const START_FRAMES: u64 = 20_000;

/// The kinds of presentation events that dump a frame (`--dump-on`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Triggers {
    pub shot: bool,
    pub cineractive: bool,
    pub bridge: bool,
    pub movie: bool,
    pub fade: bool,
    pub title: bool,
}

impl Triggers {
    pub fn parse(list: &str) -> Result<Triggers, String> {
        let mut t = Triggers::default();
        for w in list.split(',').map(str::trim).filter(|w| !w.is_empty()) {
            match w {
                "shot" => t.shot = true,
                "cineractive" => t.cineractive = true,
                "bridge" => t.bridge = true,
                "movie" => t.movie = true,
                "fade" => t.fade = true,
                "title" => t.title = true,
                "all" => t = Triggers { shot: true, cineractive: true, bridge: true, movie: true, fade: true, title: true },
                other => return Err(format!("--dump-on {other} (shot, cineractive, bridge, movie, fade, title or all)")),
            }
        }
        Ok(t)
    }
}

/// `--mission-render` and its options.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Opts {
    /// The mission's map stem, as the campaign lists it.
    pub mission: String,
    /// The scripted player (a playthrough plan file).
    pub plan: Option<PathBuf>,
    pub dump_on: Triggers,
    /// Sim seconds to dump at.
    pub dump_at: Vec<f64>,
    pub dump_every: Option<u32>,
    /// Sim seconds run at [`FAST_TICKS`] a frame.
    pub fast_until: f64,
    /// Sim seconds after which the run ends (default: when the mission has ended).
    pub stop_at: Option<f64>,
    /// `--keep-alive <label,..>`: a test aid, not play. These labelled units of the map are made
    /// immortal (they keep one hull point) when the mission is in game, for a plan that plays the
    /// script's steps but cannot win its fights. The aid is logged in `plan.jsonl`.
    pub keep_alive: Vec<String>,
}

/// The flags [`Opts::set`] reads; each takes a value.
pub const FLAGS: [&str; 8] = ["--mission-render", "--plan", "--dump-on", "--dump-at", "--dump-every", "--fast-until", "--stop-at", "--keep-alive"];

impl Opts {
    /// One flag and its value.
    pub fn set(&mut self, flag: &str, value: Option<&str>) -> Result<(), String> {
        let v = value.ok_or_else(|| format!("{flag} needs a value"))?;
        let secs = |v: &str| v.parse::<f64>().ok().filter(|s| s.is_finite() && *s >= 0.0).ok_or_else(|| format!("{flag} {v} (needs seconds)"));
        match flag {
            "--mission-render" => self.mission = v.to_ascii_lowercase(),
            "--plan" => self.plan = Some(PathBuf::from(v)),
            "--dump-on" => self.dump_on = Triggers::parse(v)?,
            "--dump-at" => {
                self.dump_at = v.split(',').map(|s| secs(s.trim())).collect::<Result<_, _>>()?;
                self.dump_at.sort_by(f64::total_cmp);
            }
            "--dump-every" => self.dump_every = Some(v.parse().ok().filter(|n| *n > 0).ok_or_else(|| format!("{flag} {v} (needs a frame count)"))?),
            "--fast-until" => self.fast_until = secs(v)?,
            "--stop-at" => self.stop_at = Some(secs(v)?),
            "--keep-alive" => self.keep_alive = v.split(',').map(str::trim).filter(|l| !l.is_empty()).map(str::to_owned).collect(),
            other => return Err(format!("{other} is not a mission render flag")),
        }
        Ok(())
    }

    /// Where the dumps go when `--frame-dir` gives no folder: `mission-frames/<stem>-<unix secs>`
    /// in the user data directory.
    pub fn default_dir(&self) -> Option<PathBuf> {
        let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        crate::platform::data_dir().map(|d| d.join("mission-frames").join(format!("{}-{secs}", self.mission)))
    }
}

/// The front end's campaigns as a player's start loads them (the converted missions of the user
/// data mounted), with every mission open and no progress read or written: a render run leaves
/// the player's campaign progress as it was.
pub fn campaigns(vfs: &sta_vfs::Vfs, install_root: Option<&Path>, active_mod: Option<&str>) -> Option<(Campaigns, crate::media::campaign::MissionMovies)> {
    let converted = install_root.and_then(|r| crate::platform::converted_missions_dir(r, active_mod.filter(|m| !m.is_empty())));
    let (mut campaigns, movies) = crate::game::mission_host::load_campaigns_with(vfs, install_root, active_mod, converted.as_deref(), |_| crate::frontend::campaign::ProgressStore::none())?;
    let mut open = campaigns.book.clone();
    open.give_all_missions = true;
    campaigns.progress.apply_give_all(&open);
    Some((campaigns, movies))
}

/// The offscreen app's plugin group: the client's own, with a primary window of `size` that no
/// window system backs (see the module header).
pub fn offscreen(plugins: bevy::app::PluginGroupBuilder, size: (u32, u32)) -> bevy::app::PluginGroupBuilder {
    use bevy::render::RenderPlugin;
    use bevy::window::ExitCondition;
    plugins
        .set(WindowPlugin {
            primary_window: Some(Window { title: "STA64 offscreen".into(), resolution: size.into(), ..default() }),
            exit_condition: ExitCondition::DontExit,
            close_when_requested: false,
            ..default()
        })
        .set(RenderPlugin { synchronous_pipeline_compilation: true, ..default() })
        .disable::<bevy::winit::WinitPlugin>()
}

/// Everything the renderer adds to the client's app.
pub struct MissionRenderPlugin {
    pub opts: Opts,
    pub dir: PathBuf,
    pub size: (u32, u32),
    /// The app has a renderer: frames are captured (without one only the state is written).
    pub render: bool,
}

/// The offscreen image every window camera draws into.
#[derive(Resource, Clone)]
pub struct FrameTarget(pub Handle<Image>);

/// A camera that was made for the window and now draws into the [`FrameTarget`].
#[derive(Component)]
struct Retargeted;

/// The run's progress.
#[derive(Resource)]
pub struct Run {
    opts: Opts,
    dir: PathBuf,
    render: bool,
    log: Option<BufWriter<File>>,
    plan_log: Option<BufWriter<File>>,
    frames: u64,
    front_end_frames: u32,
    started: bool,
    /// The mission has been in game.
    played: bool,
    next_at: usize,
    every: u32,
    pending: Vec<String>,
    phase: Phase,
    dumps: u32,
    fading: bool,
    last_report: u64,
    /// The outcome line printed at the end.
    pub exit: Option<i32>,
}

enum Phase {
    Idle,
    Settle { left: u32, reasons: Vec<String> },
    Reading { reasons: Vec<String>, png: String, state: serde_json::Value, saved: Arc<AtomicBool> },
}

impl Run {
    fn holding(&self) -> bool {
        !matches!(self.phase, Phase::Idle)
    }
}

/// The plan the human seat plays by, once the mission is in game.
pub(crate) struct PlanRun {
    source: Option<String>,
    plan: Option<Plan>,
    /// The tick of the last resume.
    last: Option<u64>,
    /// The ticks the plan was resumed at.
    pub(crate) resumes: Vec<u64>,
    /// Units the `--keep-alive` aid has been applied to.
    aided: std::collections::BTreeSet<sta_sim::EntityId>,
    /// Labels already warned about.
    warned: std::collections::BTreeSet<String>,
}

impl Plugin for MissionRenderPlugin {
    fn build(&self, app: &mut App) {
        if let Err(e) = std::fs::create_dir_all(&self.dir) {
            eprintln!("mission render: cannot create {}: {e}", self.dir.display());
        }
        let open = |name: &str| File::create(self.dir.join(name)).map(BufWriter::new).map_err(|e| eprintln!("mission render: {name}: {e}")).ok();
        let source = self.opts.plan.as_ref().and_then(|p| match std::fs::read_to_string(p) {
            Ok(s) => Some(s),
            Err(e) => {
                eprintln!("mission render: plan {}: {e}", p.display());
                None
            }
        });
        app.insert_resource(Run {
            opts: self.opts.clone(),
            dir: self.dir.clone(),
            render: self.render,
            log: open("state.jsonl"),
            plan_log: open("plan.jsonl"),
            frames: 0,
            front_end_frames: 0,
            started: self.opts.mission.is_empty(),
            played: false,
            next_at: 0,
            every: 0,
            pending: Vec::new(),
            phase: Phase::Idle,
            dumps: 0,
            fading: false,
            last_report: 0,
            exit: None,
        })
        .insert_non_send(PlanRun { source, plan: None, last: None, resumes: Vec::new(), aided: Default::default(), warned: Default::default() })
        // Read whether or not the app plays movies (a test app may have no media plugin).
        .add_message::<crate::media::PlayMovie>()
        .add_message::<crate::media::MovieFinished>()
        .add_message::<StartMission>()
        .add_message::<SimMsg>()
        .insert_resource(TimeUpdateStrategy::ManualDuration(step_of(1)))
        .add_systems(Update, (launch, drive_plan, watch, capture, pace, finish).chain().after(GameSet::Audio))
        .add_systems(PreUpdate, answer_prompts.after(bevy::input::InputSystems));
        if let Some(mut clock) = app.world_mut().get_resource_mut::<AnimClock>() {
            clock.set_bench_step(step_of(1).as_secs_f64());
        }
        if self.render {
            let (w, h) = self.size;
            let mut img = Image::new_target_texture(w, h, TextureFormat::Rgba8UnormSrgb, None);
            img.asset_usage = RenderAssetUsages::RENDER_WORLD;
            let handle = app.world_mut().resource_mut::<Assets<Image>>().add(img);
            app.insert_resource(FrameTarget(handle))
                .add_systems(Update, retarget.after(GameSet::Audio))
                .add_systems(PostUpdate, retarget.before(CameraUpdateSystems));
        }
    }
}

/// The frame step of `ticks` sim ticks.
fn step_of(ticks: u32) -> std::time::Duration {
    std::time::Duration::from_secs_f64(f64::from(ticks) / f64::from(sta_core::TICK_HZ))
}

/// Point every camera made for the window at the frame image, and make the highest-ordered one
/// the UI's default camera (Bevy's rule for a window: its highest-ordered camera).
#[allow(clippy::type_complexity)]
fn retarget(
    mut commands: Commands,
    target: Res<FrameTarget>,
    mut cameras: Query<(Entity, &Camera, &mut RenderTarget, Has<Retargeted>, Has<bevy::ui::IsDefaultUiCamera>)>,
    mut scaled: Query<&mut crate::render::render_scale::SceneScaled>,
) {
    let frame = RenderTarget::Image(ImageRenderTarget { handle: target.0.clone(), scale_factor: 1.0 });
    for mut s in &mut scaled {
        if matches!(s.output, RenderTarget::Window(WindowRef::Primary)) {
            s.output = frame.clone();
        }
    }
    let mut top: Option<(isize, Entity)> = None;
    for (e, camera, mut t, was, _) in &mut cameras {
        let window = matches!(*t, RenderTarget::Window(_));
        if window {
            *t = frame.clone();
            commands.entity(e).insert(Retargeted);
        }
        if (window || was) && top.is_none_or(|(o, te)| (camera.order, e) > (o, te)) {
            top = Some((camera.order, e));
        }
    }
    for (e, _, _, _, default) in &cameras {
        let want = top.is_some_and(|(_, t)| t == e);
        if want && !default {
            commands.entity(e).insert(bevy::ui::IsDefaultUiCamera);
        } else if !want && default {
            commands.entity(e).remove::<bevy::ui::IsDefaultUiCamera>();
        }
    }
}

/// Start the mission from the front end, as its campaign screen does.
fn launch(
    mut run: ResMut<Run>,
    state: Res<State<AppState>>,
    campaigns: Option<Res<Campaigns>>,
    settings: Option<ResMut<crate::frontend::screens::Settings>>,
    mut start: MessageWriter<StartMission>,
) {
    run.frames += 1;
    if *state.get() == AppState::InGame {
        run.played = true;
    }
    if run.started {
        if !run.played && run.frames > START_FRAMES {
            eprintln!("mission render: {} did not start in {START_FRAMES} frames (state {:?})", run.opts.mission, state.get());
            run.exit = Some(2);
        }
        return;
    }
    if *state.get() != AppState::FrontEnd {
        return;
    }
    run.front_end_frames += 1;
    if run.front_end_frames < FRONT_END_FRAMES {
        return;
    }
    run.started = true;
    // The player's own option: the match is entered as soon as it is loaded, without the click on
    // the deployment screen (the screen's briefing and arrival still play).
    if let Some(mut settings) = settings {
        settings.deployment.auto_entry = true;
    }
    let Some(campaigns) = campaigns else {
        eprintln!("mission render: no campaigns in this install");
        run.exit = Some(2);
        return;
    };
    let found = campaigns.book.campaigns.iter().find_map(|c| c.missions.iter().find(|m| m.stem().eq_ignore_ascii_case(&run.opts.mission)).map(|m| (c.id.clone(), m.index)));
    match found {
        Some((campaign, mission)) => {
            println!("mission render: starting {} (campaign {campaign}, mission {mission})", run.opts.mission);
            start.write(StartMission { campaign, mission });
        }
        None => {
            eprintln!("mission render: no campaign mission {}", run.opts.mission);
            run.exit = Some(2);
        }
    }
}

/// The scripted player's key: a mission prompt (message box, objectives panel, Enter wait) that
/// has been open [`PROMPT_FRAMES`] frames is answered with Enter, as the sim-only playthrough's
/// stand-in host answers it; the key is let go on the next frame.
fn answer_prompts(world: &mut World, mut open: Local<u32>) {
    let in_game = world.get_resource::<State<AppState>>().is_some_and(|s| *s.get() == AppState::InGame);
    let holding = world.get_resource::<Run>().is_none_or(Run::holding);
    let waits = crate::ui::presentation::waits_for_enter(world);
    let Some(mut keys) = world.get_resource_mut::<ButtonInput<KeyCode>>() else { return };
    if keys.pressed(KeyCode::Enter) {
        keys.release(KeyCode::Enter);
        return;
    }
    if !in_game || holding || !waits {
        *open = 0;
        return;
    }
    *open += 1;
    if *open >= PROMPT_FRAMES {
        *open = 0;
        keys.press(KeyCode::Enter);
    }
}

/// Resume the plan every [`PLAN_EVERY`] ticks over the client's world; its orders are the local
/// player's commands.
#[allow(clippy::too_many_arguments)]
fn drive_plan(
    mut plans: NonSendMut<PlanRun>,
    mut run: ResMut<Run>,
    state: Res<State<AppState>>,
    link: Option<ResMut<SimLink>>,
    handle: Option<Res<MissionHandle>>,
    content: Option<Res<ContentRes>>,
    launch: Option<Res<MissionLaunch>>,
    mounted: Option<Res<crate::viewer::Mounted>>,
) {
    let (Some(mut link), Some(handle), Some(content)) = (link, handle, content) else { return };
    if *state.get() != AppState::InGame || run.holding() {
        return;
    }
    let plans = &mut *plans;
    if !run.opts.keep_alive.is_empty() {
        let labels = handle.with(|rt| rt.labels());
        for name in &run.opts.keep_alive.clone() {
            let found: Vec<_> = labels.iter().filter(|(id, l)| l == name && plans.aided.insert(*id)).map(|(id, _)| *id).collect();
            for id in &found {
                link.submit_sandbox(sta_sim::command::CommandKind::Edit(sta_sim::command::Edit::Immortal(*id, true)));
            }
            let tick = link.real_curr().tick;
            if !found.is_empty() {
                let what = format!("test aid, not play: --keep-alive {name} ({} unit{})", found.len(), if found.len() == 1 { "" } else { "s" });
                log_plan(&mut run, &Event { tick, kind: "aid", what });
            } else if plans.warned.insert(name.clone()) && !labels.iter().any(|(_, l)| l == name) {
                let what = format!("WARNING: --keep-alive {name} matches no unit; units that appear later under that label are covered when they do");
                eprintln!("mission render: {what}");
                log_plan(&mut run, &Event { tick, kind: "aid-warning", what });
            }
        }
    }
    if plans.plan.is_none()
        && let Some(src) = plans.source.take()
    {
        let paths = match (&launch, &mounted) {
            (Some(l), Some(m)) => sta_mission::campaign::read_map_paths(&m.0, &l.bzn),
            _ => Vec::new(),
        };
        match Plan::new(&src, &paths) {
            Ok(p) => plans.plan = Some(p),
            Err(e) => log_plan(&mut run, &Event { tick: 0, kind: "plan-error", what: e.to_string() }),
        }
    }
    let Some(plan) = plans.plan.as_mut() else { return };
    // Exactly the sim-only playthrough's rule: at a tick that is a multiple of PLAN_EVERY, once.
    // `pace` stops the frame's ticks on those ticks, so none is stepped over.
    let tick = link.real_curr().tick;
    if !tick.is_multiple_of(PLAN_EVERY) || plans.last == Some(tick) {
        return;
    }
    plans.last = Some(tick);
    let mut events = Vec::new();
    resume_plan(plan, &mut link, &handle, &content.0, &mut events);
    plans.resumes.push(tick);
    for e in &events {
        log_plan(&mut run, e);
    }
}

/// One resume of the plan over the client's sim link and mission runtime; its orders are the
/// local player's commands, taken by the sim on the next tick (as the sim-only run's are).
pub(crate) fn resume_plan(plan: &mut Plan, link: &mut SimLink, handle: &MissionHandle, content: &sta_content::ContentDb, events: &mut Vec<Event>) {
    let tick = link.real_curr().tick;
    let view = link.real_curr().clone();
    let (labels, objectives, cineractive) = handle.with(|rt| (rt.labels(), rt.objectives(), rt.cineractive().active));
    let world = PlanWorld { view: &view, content, labels: labels.iter().map(|(id, l)| (*id, l.as_str())).collect(), objectives: &objectives, cineractive };
    for cmd in plan.resume(&world, tick, events) {
        link.submit(cmd.kind);
    }
}

fn log_plan(run: &mut Run, e: &Event) {
    let line = e.to_json();
    println!("{line}");
    if let Some(w) = run.plan_log.as_mut() {
        let _ = writeln!(w, "{line}");
    }
}

/// The trigger a presentation request is, if `--dump-on` asks for its kind.
fn reason_of(p: &Presentation, on: Triggers) -> Option<String> {
    match p {
        Presentation::Shot { seconds, .. } if on.shot => Some(format!("shot {:.1}s", seconds.to_f32())),
        Presentation::Cineractive { on: c, .. } if on.cineractive => Some(format!("cineractive {}", if *c { "on" } else { "off" })),
        Presentation::Fade { out, seconds, .. } if on.fade => Some(format!("fade {} {:.1}s", if *out { "out" } else { "in" }, seconds.to_f32())),
        Presentation::Title { text, .. } if on.title => Some(format!("title {text}")),
        Presentation::Movie { name, in_panel, .. } if on.movie => Some(format!("movie request {name}{}", if *in_panel { " (panel)" } else { "" })),
        Presentation::StopMovie if on.movie => Some("movie request stop".into()),
        Presentation::BridgeMovie { name, .. } if on.movie => Some(format!("bridge movie request {name}")),
        Presentation::StopBridgeMovie if on.movie => Some("bridge movie request stop".into()),
        Presentation::Call { name, args } if on.bridge && crate::ui::presentation::BridgeScene::from_call(name, args).is_some() => {
            let arg = args.first().map(|a| match a {
                Arg::Bool(b) => b.to_string(),
                Arg::Int(n) => n.to_string(),
                other => format!("{other:?}"),
            });
            Some(format!("{} {}", name.rsplit('.').next().unwrap_or(name), arg.unwrap_or_default()))
        }
        Presentation::Call { name, .. } if on.shot && name.ends_with("CineractiveShot") => Some(format!("shot call {name}")),
        _ => None,
    }
}

/// Collect this frame's triggers.
#[allow(clippy::too_many_arguments)]
fn watch(
    mut run: ResMut<Run>,
    mut msgs: MessageReader<SimMsg>,
    mut plays: MessageReader<crate::media::PlayMovie>,
    mut finished: MessageReader<crate::media::MovieFinished>,
    link: Option<Res<SimLink>>,
    fade: Option<Res<crate::ui::presentation::FadeState>>,
    state: Res<State<AppState>>,
) {
    let on = run.opts.dump_on;
    let mut reasons: Vec<String> = msgs.read().filter_map(|SimMsg(e)| if let SimEvent::Present(p) = e { reason_of(p, on) } else { None }).collect();
    if on.movie {
        reasons.extend(plays.read().map(|p| format!("movie start {}", p.name)));
        reasons.extend(finished.read().map(|f| format!("movie end {} {:?}", f.name, f.outcome)));
    } else {
        plays.clear();
        finished.clear();
    }
    let in_game = *state.get() == AppState::InGame;
    if let Some(fade) = fade.filter(|_| on.fade && in_game) {
        let settled = fade.alpha == 0.0 || fade.alpha == 1.0;
        if run.fading && settled {
            reasons.push(format!("fade done alpha {}", fade.alpha));
        }
        run.fading = !settled || reasons.iter().any(|r| r.starts_with("fade ") && !r.starts_with("fade done"));
    }
    let tick = link.as_ref().map_or(0, |l| l.real_curr().tick);
    let secs = tick as f64 / f64::from(sta_core::TICK_HZ);
    if in_game {
        while let Some(&at) = run.opts.dump_at.get(run.next_at) {
            if secs + 1e-9 < at {
                break;
            }
            reasons.push(format!("at {at}s"));
            run.next_at += 1;
        }
        if let Some(n) = run.opts.dump_every
            && secs >= run.opts.fast_until
            && !run.holding()
        {
            run.every += 1;
            if run.every >= n {
                run.every = 0;
                reasons.push(format!("every {n} frames"));
            }
        }
        if tick >= run.last_report + 30 * u64::from(sta_core::TICK_HZ) {
            run.last_report = tick;
            eprintln!("mission render: t={secs:.0}s tick {tick}, {} dumps", run.dumps);
        }
    }
    run.pending.extend(reasons);
}

/// Hold, settle, capture and log each due dump.
fn capture(world: &mut World) {
    let phase = std::mem::replace(&mut world.resource_mut::<Run>().phase, Phase::Idle);
    let next = match phase {
        Phase::Idle => {
            let mut run = world.resource_mut::<Run>();
            if run.pending.is_empty() {
                Phase::Idle
            } else {
                let reasons = std::mem::take(&mut run.pending);
                if run.render {
                    Phase::Settle { left: SETTLE, reasons }
                } else {
                    let state = sample(world);
                    write_dump(world, reasons, None, state);
                    Phase::Idle
                }
            }
        }
        Phase::Settle { left, reasons } if left > 0 => Phase::Settle { left: left - 1, reasons },
        Phase::Settle { reasons, .. } => {
            let state = sample(world);
            let n = world.resource::<Run>().dumps;
            let tick = state["tick"].as_u64().unwrap_or(0);
            let png = format!("{n:04}-tick-{tick:06}.png");
            let path = world.resource::<Run>().dir.join(&png);
            let saved = Arc::new(AtomicBool::new(false));
            let flag = saved.clone();
            let target = world.resource::<FrameTarget>().0.clone();
            world.spawn(Screenshot::image(target)).observe(save_to_disk(path)).observe(move |_: On<ScreenshotCaptured>| flag.store(true, Ordering::Release));
            Phase::Reading { reasons, png, state, saved }
        }
        Phase::Reading { reasons, png, state, saved } => {
            if saved.load(Ordering::Acquire) {
                write_dump(world, reasons, Some(png), state);
                Phase::Idle
            } else {
                Phase::Reading { reasons, png, state, saved }
            }
        }
    };
    world.resource_mut::<Run>().phase = next;
}

fn write_dump(world: &mut World, reasons: Vec<String>, png: Option<String>, mut state: serde_json::Value) {
    let mut run = world.resource_mut::<Run>();
    state["n"] = run.dumps.into();
    state["reasons"] = reasons.into();
    state["png"] = png.clone().map_or(serde_json::Value::Null, Into::into);
    run.dumps += 1;
    println!("dump {} tick {} {}", state["n"], state["tick"], png.as_deref().unwrap_or("(no frame)"));
    if let Some(w) = run.log.as_mut() {
        let _ = writeln!(w, "{state}");
        let _ = w.flush();
    }
}

/// The next frame's step: held while a dump settles, fast before `--fast-until` (stopping exactly
/// at a `--dump-at` time or the end of the fast part), else one tick.
fn pace(run: Res<Run>, plans: NonSend<PlanRun>, link: Option<Res<SimLink>>, mut clock: ResMut<AnimClock>, mut strategy: ResMut<TimeUpdateStrategy>) {
    let ticks = if run.holding() || !run.pending.is_empty() {
        0
    } else if link.is_none() {
        // The front end, the loading screens: real frames, one tick of time each.
        1
    } else {
        let tick = link.map_or(0, |l| l.real_curr().tick);
        let at = |secs: f64| (secs * f64::from(sta_core::TICK_HZ)).ceil() as u64;
        let fast_end = at(run.opts.fast_until);
        let ticks = if tick < fast_end {
            let next = run.opts.dump_at.get(run.next_at).map_or(u64::MAX, |s| at(*s)).min(fast_end);
            next.saturating_sub(tick).clamp(1, u64::from(FAST_TICKS)) as u32
        } else {
            1
        };
        // Stop on the next tick the plan is resumed at, whatever the frame's step, so the plan
        // sees and orders at exactly the ticks the sim-only run's does.
        if plans.plan.is_some() || plans.source.is_some() {
            let to_boundary = PLAN_EVERY - tick % PLAN_EVERY;
            ticks.min(to_boundary as u32)
        } else {
            ticks
        }
    };
    let step = step_of(ticks);
    clock.set_bench_step(step.as_secs_f64());
    if !matches!(*strategy, TimeUpdateStrategy::ManualDuration(d) if d == step) {
        *strategy = TimeUpdateStrategy::ManualDuration(step);
    }
}

/// End the run when the mission is over (back at the front end) or at `--stop-at`, once no dump
/// is in progress.
fn finish(mut run: ResMut<Run>, state: Res<State<AppState>>, link: Option<Res<SimLink>>, mut exit: MessageWriter<AppExit>) {
    let secs = link.map_or(0.0, |l| l.real_curr().tick as f64 / f64::from(sta_core::TICK_HZ));
    let over = run.played && *state.get() != AppState::InGame;
    let stop = run.played && run.opts.stop_at.is_some_and(|s| secs >= s);
    if run.exit.is_none() && (over || stop) && !run.holding() && run.pending.is_empty() {
        println!("mission render: {} at t={secs:.1}s, {} dumps in {}", if over { "mission over" } else { "stopped" }, run.dumps, run.dir.display());
        run.exit = Some(0);
    }
    if let Some(code) = run.exit {
        let run = &mut *run;
        for w in [run.log.as_mut(), run.plan_log.as_mut()].into_iter().flatten() {
            let _ = w.flush();
        }
        exit.write(if code == 0 { AppExit::Success } else { AppExit::from_code(code as u8) });
    }
}

fn kind_of(world: &World, e: Entity) -> &'static str {
    let has = |id: Option<bevy::ecs::component::ComponentId>| id.is_some_and(|id| world.entity(e).contains_id(id));
    let c = world.components();
    if has(c.component_id::<crate::map::BackgroundCamera>()) {
        "background"
    } else if has(c.component_id::<crate::ui::bridge_scene::view::BridgeCamera>()) {
        "bridge"
    } else if has(c.component_id::<crate::render::render_scale::CompositeCamera>()) {
        "composite"
    } else if has(c.component_id::<crate::render::action_camera::ActionCamera>()) {
        "action"
    } else if has(c.component_id::<crate::frontend::loading::LoadingCamera>()) {
        "loading"
    } else if has(c.component_id::<Camera3d>()) {
        "3d"
    } else {
        "2d"
    }
}

/// The presentation state as drawn: one JSON object.
pub fn sample(world: &mut World) -> serde_json::Value {
    use crate::ui::presentation::{BridgeState, CineractiveState, FadeState};
    use serde_json::json;
    let tick = world.get_resource::<SimLink>().map_or(0, |l| l.real_curr().tick);
    let fade = world.get_resource::<FadeState>().copied().unwrap_or_default();
    let cine = world.get_resource::<CineractiveState>().copied().unwrap_or_default();
    let bridge = world.get_resource::<BridgeState>().cloned().unwrap_or_default();
    let overlay = world.get_resource::<crate::ui::bridge_scene::BridgeOverlay>().and_then(|o| o.drawn());
    let movies = world.get_resource::<crate::media::Movies>().map(|m| {
        let bridge_panel = world.get_resource::<crate::media::BridgeScreen>().is_some_and(|s| m.panel_busy_for(&s.image));
        json!({ "busy": m.busy(), "fullscreen": m.fullscreen_busy(), "panel": m.panel_busy(), "bridge_screen": bridge_panel })
    });
    let cam = world.get_resource::<crate::input::camera_cinematic::CinematicCamera>().map(|c| json!({ "locked": c.locked, "shots": c.shots, "shot_placed": c.model.shot_placed }));
    let frame = world.get_resource::<FrameTarget>().map(|t| t.0.id());
    let mut cameras = Vec::new();
    let mut q = world.query::<(Entity, &Camera, &RenderTarget, Option<&GlobalTransform>)>();
    let rows: Vec<_> = q.iter(world).map(|(e, c, t, g)| (e, c.order, c.is_active, t.clone(), g.map(|g| g.translation()))).collect();
    for (e, order, active, target, at) in rows {
        let target = match &target {
            RenderTarget::Image(i) if Some(i.handle.id()) == frame => "frame".to_owned(),
            RenderTarget::Image(_) => "image".to_owned(),
            RenderTarget::Window(_) => "window".to_owned(),
            other => format!("{other:?}"),
        };
        cameras.push(json!({ "kind": kind_of(world, e), "order": order, "active": active, "target": target, "at": at.map(|v| [v.x.round(), v.y.round(), v.z.round()]) }));
    }
    cameras.sort_by_key(|c| c["order"].as_i64());
    let mut units = world.query_filtered::<&ViewVisibility, With<crate::sim_link::SimEntity>>();
    let (units_visible, units_total) = units.iter(world).fold((0, 0), |(v, n), vis| (v + usize::from(vis.get()), n + 1));
    let mut meshes = world.query_filtered::<&ViewVisibility, With<Mesh3d>>();
    let meshes_visible = meshes.iter(world).filter(|v| v.get()).count();
    let mut sky = world.query_filtered::<(&InheritedVisibility, Option<&crate::map::BackgroundCube>), With<crate::map::Sky>>();
    let skies: Vec<_> = sky.iter(world).map(|(v, b)| json!({ "visible": v.get(), "background": b.map(|b| b.0.clone()) })).collect();
    let state = world.get_resource::<State<AppState>>().map(|s| format!("{:?}", s.get()));
    json!({
        "tick": tick,
        "secs": tick as f64 / f64::from(sta_core::TICK_HZ),
        "app_state": state,
        "fade": { "alpha": fade.alpha, "rgb": fade.rgb },
        "cineractive": { "on": cine.on, "skippable": cine.skippable },
        "bridge": {
            "shown": bridge.shown, "on_screen": bridge.on_screen, "race": bridge.race,
            "overlay": overlay.map(|(mode, picture)| json!({ "mode": format!("{mode:?}"), "picture": format!("{picture:?}") })),
        },
        "movies": movies,
        "camera": cam,
        "cameras": cameras,
        "visible": { "units": units_visible, "units_total": units_total, "meshes": meshes_visible },
        "sky": { "present": !skies.is_empty(), "entities": skies },
    })
}

/// The JSON lines of a finished run's `state.jsonl`.
pub fn read_states(dir: &Path) -> Vec<serde_json::Value> {
    std::fs::read_to_string(dir.join("state.jsonl")).unwrap_or_default().lines().filter_map(|l| serde_json::from_str(l).ok()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_parse_and_refuse_nonsense() {
        let mut o = Opts::default();
        o.set("--mission-render", Some("M01")).unwrap();
        o.set("--dump-on", Some("shot,fade")).unwrap();
        o.set("--dump-at", Some("12.5,3")).unwrap();
        o.set("--fast-until", Some("100")).unwrap();
        assert_eq!(o.mission, "m01");
        assert_eq!(o.dump_on, Triggers { shot: true, fade: true, ..Triggers::default() });
        assert_eq!(o.dump_at, vec![3.0, 12.5]);
        assert_eq!(o.fast_until, 100.0);
        assert!(o.set("--dump-on", Some("explosions")).is_err());
        assert!(o.set("--dump-every", Some("0")).is_err());
        assert!(o.set("--stop-at", Some("-1")).is_err());
        assert!(o.set("--plan", None).is_err());
        assert_eq!(Triggers::parse("all").unwrap(), Triggers { shot: true, cineractive: true, bridge: true, movie: true, fade: true, title: true });
    }

    #[test]
    fn presentation_requests_become_reasons_of_the_asked_kinds() {
        use sta_core::Fixed;
        let shots = Triggers { shot: true, ..Triggers::default() };
        let fade = Presentation::Fade { out: true, seconds: Fixed::from_int(3), rgb: [0; 3] };
        assert_eq!(reason_of(&fade, shots), None);
        assert_eq!(reason_of(&fade, Triggers { fade: true, ..Triggers::default() }).as_deref(), Some("fade out 3.0s"));
        let bridge = Presentation::Call { name: "A1.ShowBridgeScene".into(), args: vec![Arg::Bool(false)] };
        assert_eq!(reason_of(&bridge, Triggers { bridge: true, ..Triggers::default() }).as_deref(), Some("ShowBridgeScene false"));
        assert_eq!(reason_of(&bridge, shots), None);
    }
}
