//! The front end's side of the mission conversion (LUA-15k): what turns the hook core
//! ([`super::mission_convert`], LUA-15j) into something the player never has to think about.
//!
//! * **When it runs.** When the player starts a mission whose script is made from the install's own
//!   mission file ([`Campaigns::converts_on_start`]): one that has no script yet, and one that runs a
//!   converted script, which is checked against the file and the converter and made again when either
//!   changed (the converter's cache answers an unchanged one at once). [`prepare`] takes the
//!   [`StartMission`], puts the loading screen up with its script stage and sends the hook's
//!   [`StartConversion`] for that mission only; the run is the hook's worker thread, so the screen
//!   keeps drawing and [`show_progress`] moves its bar with the run's steps. Nothing is converted
//!   before a mission is asked for, and no button asks for it. The hook decides what is allowed (the
//!   mod family's own base game is refused, a mod's missions follow that mod: D6).
//! * **When it ends.** [`finished`] loads the campaigns again when a script appeared or was made
//!   anew (keeping the player's place), and starts the mission, which goes on into its load behind
//!   the same screen. A mission that could not be made ready takes the screen down, stays on the
//!   mission list and is told in a notice and the log; the converter writes each script whole or
//!   not at all, so nothing half-made is left.
//! * **Escape** while it runs ([`cancel_on_escape`]) gives the list back at once and asks the run to
//!   stop; what it wrote stays and is used the next time.
//!
//! All missions of an install at once are the converter's own command line (`sta_mission_convert`),
//! and the hook's [`StartConversion`] with no mission named.
//!
//! Nothing here runs the conversion; DLLs are only read as bytes by the converter (D2) and converted
//! Lua runs in the same restricted state as every script (D13).

use std::path::Path;
use std::sync::Arc;

use bevy::prelude::*;

use super::flow::{FlowConfig, apply_campaigns};
use super::mission_convert::{CancelConversion, ConversionFinished, ConversionState, Outcome, StartConversion};
use crate::app::AppState;
use crate::frontend::campaign::{Campaigns, MissionState, Preparation, StartMission, campaign_name, mission_name};
use crate::frontend::loading::{LoadInfo, LoadProgress, LoadReport, LoadStage};
use crate::frontend::screens::ActiveMod;
use crate::media::campaign::MissionMovies;
use crate::shared::notices::{Notice, Severity};
use crate::shared::mounted::Mounted;

/// What loads the campaigns again after a run: the game's own [`super::mission_host::load_campaigns`]
/// unless a test puts another in its place (so it can keep the player's progress files out of it).
#[derive(Resource, Clone)]
pub struct CampaignLoader(pub Arc<LoadFn>);

pub type LoadFn = dyn Fn(&sta_vfs::Vfs, Option<&Path>, Option<&str>) -> Option<(Campaigns, MissionMovies)> + Send + Sync;

impl Default for CampaignLoader {
    fn default() -> Self {
        CampaignLoader(Arc::new(super::mission_host::load_campaigns))
    }
}

/// The steps of the loading screen's script stage: the run is planned (the install is read), the
/// mission is being converted, its script is written. The last one is reported when the mission starts.
const SCRIPT_STEPS: u32 = 3;

/// A start of a mission whose script is made from the install: the loading screen comes up and the
/// conversion of that mission begins. Every other start is `mission_host`'s alone.
#[allow(clippy::too_many_arguments)]
pub(super) fn prepare(
    mut starts: MessageReader<StartMission>,
    campaigns: Option<Res<Campaigns>>,
    flow: Option<Res<FlowConfig>>,
    active: Option<Res<ActiveMod>>,
    mut prep: ResMut<Preparation>,
    mut next: ResMut<NextRun>,
    mut notices: MessageWriter<Notice>,
    (progress, info): (Option<ResMut<LoadProgress>>, Option<ResMut<LoadInfo>>),
) {
    let Some(StartMission { campaign, mission }) = starts.read().last().cloned() else { return };
    let Some(campaigns) = campaigns else { return };
    if *prep != Preparation::Idle || !campaigns.converts_on_start(&campaign, mission) {
        return;
    }
    let Some((c, m)) = campaigns.mission(&campaign, mission) else { return };
    let Some(root) = flow.as_ref().and_then(|f| f.install_root.clone()) else {
        notices.write(Notice::new(Severity::Bad, format!("Cannot start {}: no game install is available to make its script from", mission_name(m))));
        return;
    };
    if let Some(mut info) = info {
        *info = LoadInfo { kicker: format!("{} {}", campaign_name(c), mission + 1), title: mission_name(m), ..LoadInfo::default() };
    }
    if let Some(mut p) = progress {
        p.begin_with_script();
        p.report(&LoadReport::counts(LoadStage::Script, 0, SCRIPT_STEPS));
    }
    info!("mission: {} ({campaign}, {}): its script is checked against the install first", mission_name(m), m.stem());
    // The converter knows a mission by its own name or by the map that runs it.
    let only = vec![m.stem().to_ascii_lowercase()];
    let request = StartConversion { install_root: root, active_mod: active.as_ref().and_then(|a| a.0.clone()), forced: false, replace_edited: false, only };
    next.0 = Some((request, 0));
    *prep = Preparation::Running { campaign, mission };
}

/// The run the player's start asks for, until it begins, and the frames it has waited. It begins once
/// the loading screen has been drawn (planning a run reads the install on the main thread) and a run
/// that is still ending after Escape is over.
#[derive(Resource, Default)]
pub(super) struct NextRun(Option<(StartConversion, u8)>);

/// Frames after which the loading screen is on the player's monitor.
const SCREEN_DRAWN_FRAMES: u8 = 3;

fn launch_next(mut next: ResMut<NextRun>, state: Res<ConversionState>, mut start: MessageWriter<StartConversion>) {
    let Some((_, waited)) = next.0.as_mut() else { return };
    *waited = waited.saturating_add(1);
    if *waited >= SCREEN_DRAWN_FRAMES
        && !state.running
        && let Some((request, _)) = next.0.take()
    {
        start.write(request);
    }
}

/// The loading screen's script stage follows the run.
fn show_progress(prep: Res<Preparation>, next: Res<NextRun>, state: Res<ConversionState>, progress: Option<ResMut<LoadProgress>>) {
    let (true, None, Some(mut progress)) = (prep.is_running(), &next.0, progress) else { return };
    let done = if state.done > 0 {
        2
    } else if state.current.is_some() || state.total > 0 {
        1
    } else {
        0
    };
    if (progress.stage_fraction(LoadStage::Script) * SCRIPT_STEPS as f32).round() as u32 != done {
        progress.report(&LoadReport::counts(LoadStage::Script, done, SCRIPT_STEPS));
    }
}

/// Escape while a mission's script is made: the mission list is back at once and the run is asked to
/// stop. What the run wrote stays (each script is written whole), so nothing is left broken.
fn cancel_on_escape(
    keys: Option<Res<ButtonInput<KeyCode>>>,
    mut prep: ResMut<Preparation>,
    mut next: ResMut<NextRun>,
    mut cancel: MessageWriter<CancelConversion>,
    progress: Option<ResMut<LoadProgress>>,
) {
    if prep.is_running() && keys.is_some_and(|k| k.just_pressed(KeyCode::Escape)) {
        info!("mission: the start was cancelled while its script was made");
        // A run that has not begun is dropped; one that goes on is asked to stop.
        if next.0.take().is_none() {
            cancel.write(CancelConversion);
        }
        *prep = Preparation::Idle;
        if let Some(mut p) = progress {
            p.dismiss();
        }
    }
}

/// What the player reads when the converter could not make the script, whatever its reason was.
const NOT_MADE: &str = "its script could not be made from your game files. The log says why (Report a problem collects it)";

/// Why a mission could not be made ready, in one plain sentence for the player; the converter's own
/// words go to the log ([`failure_detail`]).
pub fn failure_text(outcome: &Outcome) -> String {
    match outcome {
        Outcome::Busy => "another STA64 is preparing this install's missions; try again in a moment".to_owned(),
        // What is missing and where to name it: written for the player.
        Outcome::Refused(r) => r.to_string(),
        Outcome::Cancelled { .. } => "it was cancelled".to_owned(),
        Outcome::Completed { total: 0, .. } => "the install has no mission file for it".to_owned(),
        _ => NOT_MADE.to_owned(),
    }
}

/// Why a mission could not be made ready, for the log.
fn failure_detail(outcome: &Outcome, state: &ConversionState, campaigns: Option<&Campaigns>, campaign: &str, mission: usize) -> String {
    let named = campaigns.and_then(|cs| {
        let (_, m) = cs.mission(campaign, mission)?;
        cs.conversion_failure(m, &state.failures).map(str::to_owned)
    });
    match (named, outcome) {
        (Some(why), _) => why,
        (None, Outcome::Aborted(why)) => why.clone(),
        (None, _) => match campaigns.map(|cs| cs.state(campaign, mission)) {
            Some(MissionState::Blocked(why)) => why,
            _ => failure_text(outcome),
        },
    }
}

/// Why the run did not check or make the script of a mission that has one all the same; none when it did.
fn went_wrong(outcome: &Outcome, state: &ConversionState, campaigns: &Campaigns, campaign: &str, mission: usize) -> Option<String> {
    let fine = matches!(outcome, Outcome::Skipped | Outcome::Completed { failed: 0, total: 1.., .. });
    (!fine).then(|| failure_detail(outcome, state, Some(campaigns), campaign, mission))
}

/// What has ended and still waits for the front end.
#[derive(Default)]
pub(super) struct Ended {
    outcome: Option<Outcome>,
    /// The output folder may be different now.
    changed: bool,
}

/// What a reload of the campaigns needs: the install, the active mod and the mounted files.
type MountFacts<'w> = (Option<Res<'w, FlowConfig>>, Option<Res<'w, ActiveMod>>, Option<Res<'w, Mounted>>);

/// A run ended: the campaigns are loaded again when a script appeared or was made anew, and the
/// mission the player asked for starts, or the player is told why it cannot.
#[allow(clippy::too_many_arguments)]
pub(super) fn finished(
    mut done: MessageReader<ConversionFinished>,
    mut ended: Local<Ended>,
    state: Res<ConversionState>,
    app_state: Option<Res<State<AppState>>>,
    (flow, active, mounted): MountFacts,
    old: Option<Res<Campaigns>>,
    loader: Res<CampaignLoader>,
    (mut prep, next): (ResMut<Preparation>, Res<NextRun>),
    progress: Option<ResMut<LoadProgress>>,
    mut notices: MessageWriter<Notice>,
    mut starts: MessageWriter<StartMission>,
    mut commands: Commands,
) {
    for f in done.read() {
        // The answer to a second request while a run goes on; the run ends with its own message.
        if f.outcome == Outcome::AlreadyRunning {
            continue;
        }
        if !state.moved_aside.is_empty() {
            info!("mission conversion: {} files were moved aside at the start", state.moved_aside.len());
        }
        ended.changed |= f.outcome.changed();
        ended.outcome = Some(f.outcome.clone());
    }
    // A match is going: wait for the front end (the campaigns resource is the match's host).
    if ended.outcome.is_none() || app_state.is_some_and(|s| *s.get() != AppState::FrontEnd) {
        return;
    }
    let Some(outcome) = ended.outcome.take() else { return };
    let changed = std::mem::take(&mut ended.changed);
    let waiting = match &*prep {
        // With a run still to begin, the one that ended is an earlier, cancelled start's.
        Preparation::Running { campaign, mission } if next.0.is_none() => Some((campaign.clone(), *mission)),
        _ => None,
    };
    // The mission ran a script already and the run found it unchanged (the cache answered): the
    // book is as it was, nothing is loaded again.
    let unchanged = waiting.as_ref().is_some_and(|(c, m)| old.as_ref().is_some_and(|o| o.state(c, *m) == MissionState::Ready))
        && state.summary.as_ref().is_some_and(|s| s.missions.iter().all(|m| m.cached || !m.converted));
    let mut loaded = None;
    if changed && !unchanged
        && let (Some(flow), Some(mounted)) = (&flow, &mounted)
    {
        let mod_name = active.as_ref().and_then(|a| a.0.as_deref());
        loaded = Some((loader.0)(&mounted.0, flow.install_root.as_deref(), mod_name).map(|(mut c, m)| {
            if let Some(o) = old.as_deref() {
                keep_place(&mut c, o);
            }
            (c, m)
        }));
    }
    if let Some((campaign, mission)) = waiting {
        let now: Option<&Campaigns> = match &loaded {
            Some(l) => l.as_ref().map(|(c, _)| c),
            None => old.as_deref(),
        };
        let mut progress = progress;
        if now.is_some_and(|cs| cs.state(&campaign, mission) == MissionState::Ready) {
            // An earlier conversion is there: better an older script than no mission.
            if let Some(why) = now.and_then(|cs| went_wrong(&outcome, &state, cs, &campaign, mission)) {
                warn!("mission: the script of {campaign} {mission} could not be made again, the earlier one is played: {why}");
            }
            if let Some(p) = progress.as_mut() {
                p.report(&LoadReport::finished(LoadStage::Script));
            }
            starts.write(StartMission { campaign: campaign.clone(), mission });
            *prep = Preparation::Ready { campaign, mission };
        } else {
            let name = now.and_then(|cs| cs.mission(&campaign, mission)).map_or_else(|| campaign.clone(), |(_, m)| mission_name(m));
            let detail = failure_detail(&outcome, &state, now, &campaign, mission);
            warn!("mission: {name} ({campaign} {mission}) could not be made ready: {detail} ({outcome:?})");
            notices.write(Notice::new(Severity::Bad, format!("{name} cannot be started: {}", failure_text(&outcome))));
            if let Some(p) = progress.as_mut() {
                p.dismiss();
            }
            *prep = Preparation::Idle;
        }
    } else if let Outcome::Aborted(why) = &outcome {
        warn!("mission conversion: stopped: {why}");
    }
    if let Some(loaded) = loaded {
        apply_campaigns(&mut commands, loaded);
    }
}

/// A prepared start that did not reach its load (the mission could not be launched after all)
/// leaves nothing behind: the screens take clicks again and the next start is checked afresh.
fn settle(mut prep: ResMut<Preparation>, mut starts: MessageReader<StartMission>, mut waited: Local<u8>, progress: Option<ResMut<LoadProgress>>) {
    let asked = starts.read().count() > 0;
    if matches!(*prep, Preparation::Ready { .. }) && !asked {
        *waited += 1;
        if *waited > 2 {
            *prep = Preparation::Idle;
            if let Some(mut p) = progress {
                p.dismiss();
            }
        }
    } else {
        *waited = 0;
    }
}

/// The player's place in the screens, carried over to the campaigns loaded again: the list they are on,
/// the picked mission, the debrief, and the progress as it is in memory (a save may have failed).
pub fn keep_place(new: &mut Campaigns, old: &Campaigns) {
    if new.book.digest() != old.book.digest() {
        return;
    }
    new.progress = old.progress.clone();
    new.load_warning = old.load_warning.clone();
    new.debrief = old.debrief.clone();
    if let Some(c) = old.campaign.as_deref().and_then(|id| new.book.campaign(id)) {
        let last = c.missions.len().saturating_sub(1);
        new.campaign = Some(c.id.clone());
        new.mission = old.mission.min(last);
    }
}

pub struct ConvertFrontendPlugin;

impl Plugin for ConvertFrontendPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<StartMission>()
            .add_message::<Notice>()
            .init_resource::<Preparation>()
            .init_resource::<NextRun>()
            .init_resource::<CampaignLoader>()
            .add_systems(Update, (
                // The start is taken here before the mission host sees it.
                (prepare.run_if(in_state(AppState::FrontEnd)).before(super::mission_host::on_start_mission), launch_next.before_weak(super::mission_convert::start)).chain(),
                // After the mission list's own keys, which are off while a start is prepared: one press ends the start and
                // leaves the list up.
                cancel_on_escape.after_weak(crate::frontend::campaign::on_buttons),
                show_progress,
                // After the mission host: the start written here is read next frame, with the campaigns loaded again in place.
                // After `drain`: a run's end is read in the frame it is told, while `NextRun` still says whose it is.
                (finished, settle).chain().after(super::mission_host::on_start_mission).after(super::mission_convert::drain),
            ));
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use bevy::state::app::StatesPlugin;
    use sta_mission_convert::cache::Cache;
    use sta_mission_convert::install::{Env, Event, Install, MissionResult, Options, Summary};
    use sta_mission_convert::output::OutDir;

    use super::*;
    use crate::frontend::campaign::ProgressStore;
    use crate::frontend::campaign::tests::{MSHELL, WIN_AT_ONE_SECOND, temp_dir};
    use crate::game::mission_convert::{ConvertContext, ConverterFn, MissionConvertPlugin};
    use crate::game::mission_host::load_campaigns_with;

    /// A closure as the converter (spelled out so that its argument types are inferred).
    fn fake<F>(f: F) -> Arc<ConverterFn>
    where
        F: Fn(&Install, &Options, &mut OutDir, Option<&Cache>, &dyn Fn() -> bool, &mut dyn FnMut(&Event)) -> Summary + Send + Sync + 'static,
    {
        Arc::new(f)
    }

    fn loader<F>(f: F) -> CampaignLoader
    where
        F: Fn(&sta_vfs::Vfs, Option<&Path>, Option<&str>) -> Option<(Campaigns, MissionMovies)> + Send + Sync + 'static,
    {
        CampaignLoader(Arc::new(f))
    }

    const SCRIPT: &str = "MMM.register(function(t) if t >= 0.5 then Mission:finish(true, 0) end end)\n";

    /// A synthetic Armada II install (its files below `Data`): the install ships a script for the
    /// first federation mission only; the second has a rule DLL of junk bytes and no script.
    struct Site {
        tmp: PathBuf,
        root: PathBuf,
        data: PathBuf,
        conv: PathBuf,
    }

    fn site(tag: &str) -> Site {
        let tmp = temp_dir(tag);
        let (root, data) = (tmp.join("install"), tmp.join("data"));
        let d = root.join("Data");
        for dir in ["bzn", "missions"] {
            std::fs::create_dir_all(d.join(dir)).unwrap();
        }
        std::fs::write(root.join("Armada2.exe"), b"").unwrap();
        std::fs::write(d.join("mshell.set"), MSHELL).unwrap();
        std::fs::write(d.join("label.map"), "single_player {\n\t+ federation_campaign {First Fleet}\n}\nmission_select {\n\t+ syn_fed01.bzn {First Light}\n\t+ syn_fed02.bzn {Second Wind}\n}\n").unwrap();
        std::fs::write(d.join("ART_CFG.h"), "int GIVE_ALL_MISSIONS = 0;\r\n").unwrap();
        for b in ["syn_tut1", "syn_fed01", "syn_fed02", "syn_kl01"] {
            std::fs::write(d.join(format!("bzn/{b}.bzn")), "not parsed").unwrap();
        }
        std::fs::write(d.join("missions/syn_fed01.lua"), WIN_AT_ONE_SECOND).unwrap();
        std::fs::write(d.join("missions/syn_fed02S.dsl"), b"junk").unwrap();
        let conv = sta_mission::converted::dir_in(&data, &root, None);
        Site { tmp, root, data, conv }
    }

    impl Site {
        fn load(&self, pretend: bool) -> CampaignLoader {
            let (conv, tmp) = (self.conv.clone(), self.tmp.clone());
            loader(move |vfs, root, m| {
                let (mut c, movies) = load_campaigns_with(vfs, root, m, Some(&conv), |b| ProgressStore::in_dir(&tmp, b))?;
                if pretend {
                    // a converter that cannot help: the missions go on waiting
                    c.pretend_legacy();
                    c.convertible = true;
                }
                Some((c, movies))
            })
        }

        fn app(&self, converter: Arc<ConverterFn>, pretend: bool) -> App {
            let vfs = sta_vfs::Vfs::mount_install(&self.root, None).expect("mounts");
            let loader = self.load(pretend);
            let (mut cs, movies) = (loader.0)(&vfs, Some(&self.root), None).expect("campaigns");
            // the first load: the base game, nothing converted, the missions waiting
            cs.pretend_legacy();
            cs.convertible = true;
            let mut app = App::new();
            app.add_plugins((MinimalPlugins, StatesPlugin))
                .insert_state(AppState::FrontEnd)
                .add_plugins((MissionConvertPlugin, ConvertFrontendPlugin))
                .insert_resource(ConvertContext { data_dir: Some(self.data.clone()), env: Env::default(), converter })
                .insert_resource(FlowConfig { install_root: Some(self.root.clone()) })
                .insert_resource(ActiveMod(None))
                .insert_resource(Mounted(vfs))
                .insert_resource(loader)
                .insert_resource(cs)
                .insert_resource(movies)
                .init_resource::<LoadProgress>()
                .init_resource::<LoadInfo>()
                .init_resource::<ButtonInput<KeyCode>>()
                .init_resource::<Told>()
                .init_resource::<Seen>()
                .add_systems(Last, collect);
            // the first federation mission is won: the second can be started
            app.world_mut().resource_mut::<Campaigns>().finish("federation", 0, crate::frontend::campaign::RunResult::Won);
            app.update();
            app
        }
    }

    #[derive(Resource, Default)]
    struct Told(Vec<Notice>);

    /// What happened, frame by frame: the starts that were sent and the states the preparation went through.
    #[derive(Resource, Default)]
    struct Seen {
        starts: Vec<StartMission>,
        conversions: Vec<StartConversion>,
        prep: Vec<Preparation>,
    }

    fn collect(mut told: ResMut<Told>, mut seen: ResMut<Seen>, prep: Res<Preparation>, mut r: MessageReader<Notice>, mut s: MessageReader<StartMission>, mut c: MessageReader<StartConversion>) {
        told.0.extend(r.read().cloned());
        seen.starts.extend(s.read().cloned());
        seen.conversions.extend(c.read().cloned());
        if seen.prep.last() != Some(&*prep) {
            seen.prep.push(prep.clone());
        }
    }

    fn run_until_idle(app: &mut App) {
        for _ in 0..2_000_000 {
            app.update();
            let s = app.world().resource::<ConversionState>();
            if !s.running && s.runs > 0 {
                for _ in 0..6 {
                    app.update();
                }
                return;
            }
            std::thread::yield_now();
        }
        panic!("the run did not end");
    }

    /// Frames until the hook has been asked for `n` runs.
    fn until_asked(app: &mut App, n: usize) {
        for _ in 0..10 {
            if app.world().resource::<Seen>().conversions.len() >= n {
                return;
            }
            app.update();
        }
        panic!("no run was asked for");
    }

    fn press_escape(app: &mut App) {
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::Escape);
        app.update();
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.release(KeyCode::Escape);
        keys.clear();
    }

    const SECOND: (&str, usize) = ("federation", 1);

    fn start(app: &mut App, (campaign, mission): (&str, usize)) {
        app.world_mut().write_message(StartMission { campaign: campaign.into(), mission });
        app.update();
    }

    fn second() -> StartMission {
        StartMission { campaign: SECOND.0.into(), mission: SECOND.1 }
    }

    fn running() -> Preparation {
        Preparation::Running { campaign: SECOND.0.into(), mission: SECOND.1 }
    }

    fn ready() -> Preparation {
        Preparation::Ready { campaign: SECOND.0.into(), mission: SECOND.1 }
    }

    /// A converter that writes the one missing script, as a real run would, and counts its calls;
    /// a later call finds it in its cache.
    fn writes_the_script(calls: Arc<AtomicUsize>) -> Arc<ConverterFn> {
        fake(move |_i, _o, out, _c, _cancel, sink| {
            let earlier = calls.fetch_add(1, Ordering::SeqCst);
            sink(&Event::Planned { total: 1 });
            sink(&Event::Started { index: 0, total: 1, mission: "syn_fed02".into() });
            out.write("syn_fed02.lua", SCRIPT.as_bytes()).unwrap();
            out.finish().unwrap();
            sink(&Event::Done { index: 0, total: 1, mission: "syn_fed02".into() });
            let one = MissionResult { mission: "syn_fed02".into(), converted: true, cached: earlier > 0, written: vec!["syn_fed02.lua".into()], ..MissionResult::default() };
            Summary { total: 1, missions: vec![one], ..Summary::default() }
        })
    }

    /// A converter that does nothing useful and counts its calls.
    fn does_nothing(calls: Arc<AtomicUsize>) -> Arc<ConverterFn> {
        fake(move |_i, _o, out, _c, _cancel, _sink| {
            calls.fetch_add(1, Ordering::SeqCst);
            let _ = out.finish();
            Summary::default()
        })
    }

    fn blocked(app: &App) -> bool {
        app.world().resource::<Campaigns>().book.blocked().iter().any(|b| b.bzn == "syn_fed02.bzn")
    }

    #[test]
    fn nothing_is_converted_before_a_mission_is_started() {
        let site = site("idle");
        let calls = Arc::new(AtomicUsize::new(0));
        let mut app = site.app(does_nothing(calls.clone()), true);
        for _ in 0..8 {
            app.update();
        }
        assert_eq!((calls.load(Ordering::SeqCst), app.world().resource::<ConversionState>().runs), (0, 0));
        assert!(!app.world().resource::<LoadProgress>().is_active());
        // A mission with the install's own script is the mission host's alone: no run, no loading screen from here.
        start(&mut app, ("federation", 0));
        for _ in 0..4 {
            app.update();
        }
        assert_eq!(calls.load(Ordering::SeqCst), 0);
        assert_eq!(app.world().resource::<Seen>().prep, [Preparation::Idle]);
        assert!(!app.world().resource::<LoadProgress>().is_active());
        let _ = std::fs::remove_dir_all(&site.tmp);
    }

    #[test]
    fn starting_a_mission_converts_it_behind_the_loading_screen_and_then_starts_it() {
        let site = site("start");
        let calls = Arc::new(AtomicUsize::new(0));
        let mut app = site.app(writes_the_script(calls.clone()), false);
        assert!(blocked(&app), "before: the second mission has no script");
        {
            let mut cs = app.world_mut().resource_mut::<Campaigns>();
            cs.campaign = Some("federation".into());
            cs.mission = 1;
        }
        start(&mut app, SECOND);
        // The same frame: the loading screen is up with its script stage, and that mission alone is asked for.
        assert_eq!(*app.world().resource::<Preparation>(), running());
        let p = app.world().resource::<LoadProgress>();
        assert!(p.is_active() && p.has_script_stage());
        assert_eq!(p.current(), Some(LoadStage::Script));
        assert_eq!(app.world().resource::<LoadInfo>().title, "Second Wind");
        assert!(app.world().resource::<Seen>().conversions.is_empty(), "the run waits until the screen has been drawn");
        until_asked(&mut app, 1);
        let asked = &app.world().resource::<Seen>().conversions;
        assert_eq!((asked[0].only.as_slice(), asked[0].forced, asked[0].replace_edited), (&["syn_fed02".to_owned()][..], false, false));
        run_until_idle(&mut app);
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert!(!blocked(&app), "after: the converted script is mounted and the mission can run");
        let cs = app.world().resource::<Campaigns>();
        assert_eq!((cs.campaign.as_deref(), cs.mission), (Some("federation"), 1), "the player's place");
        assert!(cs.is_won("federation", 0), "the progress in memory is kept");
        let seen = app.world().resource::<Seen>();
        assert_eq!(seen.starts, [second(), second()], "the player's start, and the one that loads the mission");
        assert_eq!(seen.prep[..3], [Preparation::Idle, running(), ready()]);
        assert!(app.world().resource::<Told>().0.is_empty(), "nothing is said about a conversion that worked");
        let _ = std::fs::remove_dir_all(&site.tmp);
    }

    #[test]
    fn the_bar_moves_through_the_script_stage_and_the_load_goes_on_from_it() {
        let mut p = LoadProgress::default();
        p.begin_with_script();
        p.report(&LoadReport::counts(LoadStage::Script, 0, SCRIPT_STEPS));
        assert_eq!((p.percent(), p.current()), (0, Some(LoadStage::Script)));
        p.report(&LoadReport::counts(LoadStage::Script, 2, SCRIPT_STEPS));
        let midway = p.percent();
        assert!(midway > 0);
        p.report(&LoadReport::finished(LoadStage::Script));
        assert!(p.percent() > midway && p.percent() < 100);
        assert_eq!(p.current(), Some(LoadStage::Mount));
        for s in LoadStage::ALL {
            p.report(&LoadReport::finished(s));
        }
        assert_eq!(p.percent(), 100);
        // A load without the stage is not held back by it and does not count it.
        let mut p = LoadProgress::default();
        p.begin();
        p.report(&LoadReport::counts(LoadStage::Script, 1, SCRIPT_STEPS));
        assert_eq!((p.percent(), p.current()), (0, Some(LoadStage::Mount)));
        for s in LoadStage::ALL {
            p.report(&LoadReport::finished(s));
        }
        assert_eq!(p.percent(), 100);
    }

    #[test]
    fn a_converted_mission_is_checked_again_at_its_start_and_an_unchanged_one_loads_nothing_again() {
        let site = site("again");
        let calls = Arc::new(AtomicUsize::new(0));
        let loads = Arc::new(AtomicUsize::new(0));
        let mut app = site.app(writes_the_script(calls.clone()), false);
        let (inner, counter) = (site.load(false), loads.clone());
        app.insert_resource(loader(move |v, r, m| {
            counter.fetch_add(1, Ordering::SeqCst);
            (inner.0)(v, r, m)
        }));
        start(&mut app, SECOND);
        run_until_idle(&mut app);
        assert_eq!((calls.load(Ordering::SeqCst), loads.load(Ordering::SeqCst)), (1, 1));
        for _ in 0..6 {
            app.update();
        }
        assert_eq!(*app.world().resource::<Preparation>(), Preparation::Idle, "no mission host here: the prepared start is dropped");
        assert!(app.world().resource::<Campaigns>().converts_on_start(SECOND.0, SECOND.1), "a converted script is checked at every start");
        // The second start: the converter answers from its cache, the campaigns stay as they are.
        start(&mut app, SECOND);
        for _ in 0..2_000_000 {
            app.update();
            if app.world().resource::<ConversionState>().runs == 2 && !app.world().resource::<ConversionState>().running {
                break;
            }
            std::thread::yield_now();
        }
        for _ in 0..6 {
            app.update();
        }
        assert_eq!((calls.load(Ordering::SeqCst), loads.load(Ordering::SeqCst)), (2, 1));
        assert_eq!(app.world().resource::<Seen>().starts.len(), 4);
        let _ = std::fs::remove_dir_all(&site.tmp);
    }

    #[test]
    fn a_mission_that_cannot_be_made_ready_is_told_and_the_mission_list_stays() {
        let site = site("fails");
        let calls = Arc::new(AtomicUsize::new(0));
        let mut app = site.app(does_nothing(calls.clone()), true);
        start(&mut app, SECOND);
        assert!(app.world().resource::<LoadProgress>().is_active());
        run_until_idle(&mut app);
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert_eq!(*app.world().resource::<Preparation>(), Preparation::Idle);
        assert!(!app.world().resource::<LoadProgress>().is_active(), "the loading screen is taken down");
        let seen = app.world().resource::<Seen>();
        assert_eq!(seen.starts, [second()], "nothing is loaded");
        assert!(!seen.prep.contains(&ready()));
        let told = &app.world().resource::<Told>().0;
        assert_eq!(told.len(), 1, "{told:?}");
        assert_eq!(told[0].severity, Severity::Bad);
        assert!(told[0].text.starts_with("Second Wind cannot be started: "), "{:?}", told[0].text);
        // The next try runs again: nothing remembers the failure.
        start(&mut app, SECOND);
        assert_eq!(*app.world().resource::<Preparation>(), running());
        let _ = std::fs::remove_dir_all(&site.tmp);
    }

    #[test]
    fn a_converter_fault_names_the_missions_own_failure() {
        let site = site("fault");
        let mut app = site.app(
            fake(|_i, _o, out, _c, _cancel, sink| {
                sink(&Event::Planned { total: 1 });
                sink(&Event::Failed { mission: "syn_fed02".into(), name: "syn_fed02.lua".into(), message: "DecodeError: not a mission".into() });
                let _ = out.finish();
                let one = MissionResult { mission: "syn_fed02".into(), failures: vec!["DecodeError: not a mission".into()], ..MissionResult::default() };
                Summary { total: 1, missions: vec![one], ..Summary::default() }
            }),
            true,
        );
        start(&mut app, SECOND);
        run_until_idle(&mut app);
        let told = &app.world().resource::<Told>().0;
        assert_eq!(told.iter().map(|n| n.text.clone()).collect::<Vec<_>>(), [format!("Second Wind cannot be started: {NOT_MADE}")], "one plain sentence; the detail is the log's");
        let _ = std::fs::remove_dir_all(&site.tmp);
    }

    #[test]
    fn escape_while_the_script_is_made_gives_the_list_back_and_leaves_nothing_broken() {
        let site = site("escape");
        let calls = Arc::new(AtomicUsize::new(0));
        let counter = calls.clone();
        // A run that goes on until it is asked to stop, and has written nothing by then.
        let mut app = site.app(
            fake(move |_i, _o, out, _c, cancel, sink| {
                counter.fetch_add(1, Ordering::SeqCst);
                sink(&Event::Planned { total: 1 });
                while !cancel() {
                    std::thread::yield_now();
                }
                let _ = out.finish();
                Summary { total: 1, cancelled: true, ..Summary::default() }
            }),
            true,
        );
        start(&mut app, SECOND);
        until_asked(&mut app, 1);
        app.update();
        assert_eq!(*app.world().resource::<Preparation>(), running());
        press_escape(&mut app);
        assert_eq!(*app.world().resource::<Preparation>(), Preparation::Idle);
        assert!(!app.world().resource::<LoadProgress>().is_active());
        run_until_idle(&mut app);
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        let seen = app.world().resource::<Seen>();
        assert_eq!(seen.starts, [second()], "the cancelled start loads nothing");
        assert!(app.world().resource::<Told>().0.is_empty(), "the player's own cancel is not a fault");
        assert!(blocked(&app) && app.world().resource::<Campaigns>().can_start(SECOND.0, SECOND.1), "the mission is as it was and can be started again");
        assert!(!site.conv.join("missions/syn_fed02.lua").exists(), "no half-made script");
        let _ = std::fs::remove_dir_all(&site.tmp);
    }

    #[test]
    fn a_start_while_a_cancelled_run_is_still_ending_waits_for_it_behind_the_loading_screen() {
        let site = site("escape-again");
        let calls = Arc::new(AtomicUsize::new(0));
        let let_go = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (counter, gate) = (calls.clone(), let_go.clone());
        // The first run ends only when the test lets it; the second writes the script.
        let mut app = site.app(
            fake(move |_i, _o, out, _c, _cancel, sink| {
                if counter.fetch_add(1, Ordering::SeqCst) == 0 {
                    while !gate.load(Ordering::SeqCst) {
                        std::thread::yield_now();
                    }
                    let _ = out.finish();
                    return Summary { total: 1, cancelled: true, ..Summary::default() };
                }
                sink(&Event::Planned { total: 1 });
                out.write("syn_fed02.lua", SCRIPT.as_bytes()).unwrap();
                out.finish().unwrap();
                let one = MissionResult { mission: "syn_fed02".into(), converted: true, written: vec!["syn_fed02.lua".into()], ..MissionResult::default() };
                Summary { total: 1, missions: vec![one], ..Summary::default() }
            }),
            false,
        );
        start(&mut app, SECOND);
        until_asked(&mut app, 1);
        app.update();
        press_escape(&mut app);
        // Started again at once: the screen is up, and no second run is asked for while the first goes on.
        start(&mut app, SECOND);
        for _ in 0..8 {
            app.update();
        }
        assert_eq!(*app.world().resource::<Preparation>(), running());
        assert!(app.world().resource::<LoadProgress>().is_active());
        assert_eq!(app.world().resource::<Seen>().conversions.len(), 1);
        // Escape leaves this wait too, and a third start waits again.
        press_escape(&mut app);
        assert_eq!(*app.world().resource::<Preparation>(), Preparation::Idle);
        assert!(!app.world().resource::<LoadProgress>().is_active());
        start(&mut app, SECOND);
        // Past the frames the loading screen is given: the next run begins as soon as the first is over.
        for _ in 0..SCREEN_DRAWN_FRAMES + 3 {
            app.update();
        }
        let_go.store(true, Ordering::SeqCst);
        for _ in 0..2_000_000 {
            app.update();
            let s = app.world().resource::<ConversionState>();
            if s.runs == 2 && !s.running {
                break;
            }
            std::thread::yield_now();
        }
        for _ in 0..6 {
            app.update();
        }
        assert_eq!(calls.load(Ordering::SeqCst), 2);
        assert_eq!(app.world().resource::<Seen>().starts.len(), 4, "three starts of the player's and the one that loads the mission");
        assert!(!blocked(&app));
        assert!(app.world().resource::<Told>().0.is_empty(), "the cancelled run's end is not this start's");
        let _ = std::fs::remove_dir_all(&site.tmp);
    }

    /// The install's file changed, or the converter did, and the script cannot be made again: the earlier one is played.
    #[test]
    fn a_failed_conversion_of_a_mission_that_has_an_earlier_script_plays_that_script() {
        let site = site("earlier");
        let calls = Arc::new(AtomicUsize::new(0));
        let counter = calls.clone();
        let mut app = site.app(
            fake(move |_i, _o, out, _c, _cancel, sink| {
                let first = counter.fetch_add(1, Ordering::SeqCst) == 0;
                sink(&Event::Planned { total: 1 });
                let mut one = MissionResult { mission: "syn_fed02".into(), converted: first, ..MissionResult::default() };
                if first {
                    out.write("syn_fed02.lua", SCRIPT.as_bytes()).unwrap();
                    one.written = vec!["syn_fed02.lua".into()];
                } else {
                    sink(&Event::Failed { mission: "syn_fed02".into(), name: "syn_fed02.lua".into(), message: "DecodeError: not a mission".into() });
                    one.failures = vec!["DecodeError: not a mission".into()];
                }
                out.finish().unwrap();
                Summary { total: 1, missions: vec![one], ..Summary::default() }
            }),
            false,
        );
        start(&mut app, SECOND);
        run_until_idle(&mut app);
        for _ in 0..6 {
            app.update();
        }
        start(&mut app, SECOND);
        for _ in 0..2_000_000 {
            app.update();
            let s = app.world().resource::<ConversionState>();
            if s.runs == 2 && !s.running {
                break;
            }
            std::thread::yield_now();
        }
        app.update();
        app.update();
        let (state, cs) = (app.world().resource::<ConversionState>(), app.world().resource::<Campaigns>());
        let outcome = state.outcome.clone().expect("it ended");
        assert_eq!(went_wrong(&outcome, state, cs, SECOND.0, SECOND.1).as_deref(), Some("DecodeError: not a mission"), "what the log says");
        assert_eq!(app.world().resource::<Seen>().starts.len(), 4, "it starts all the same");
        assert!(app.world().resource::<Told>().0.is_empty());
        assert!(site.conv.join("missions/syn_fed02.lua").is_file(), "the earlier script is kept");
        let fine = Outcome::Completed { total: 1, converted: 1, cached: 1, failed: 0 };
        assert_eq!(went_wrong(&fine, &ConversionState::default(), cs, SECOND.0, SECOND.1), None);
        let _ = std::fs::remove_dir_all(&site.tmp);
    }

    #[test]
    fn a_start_without_an_install_is_told_and_starts_nothing() {
        let site = site("noinstall");
        let calls = Arc::new(AtomicUsize::new(0));
        let mut app = site.app(does_nothing(calls.clone()), true);
        app.insert_resource(FlowConfig { install_root: None });
        start(&mut app, SECOND);
        app.update();
        assert_eq!(calls.load(Ordering::SeqCst), 0);
        assert_eq!(*app.world().resource::<Preparation>(), Preparation::Idle);
        assert!(!app.world().resource::<LoadProgress>().is_active());
        assert_eq!(app.world().resource::<Told>().0.len(), 1);
        let _ = std::fs::remove_dir_all(&site.tmp);
    }

    #[test]
    fn with_a_mod_active_the_start_asks_for_that_mods_conversion() {
        let site = site("modstart");
        let calls = Arc::new(AtomicUsize::new(0));
        let mut app = site.app(does_nothing(calls.clone()), true);
        app.insert_resource(ActiveMod(Some("Some Mod".into())));
        start(&mut app, SECOND);
        until_asked(&mut app, 1);
        let asked = &app.world().resource::<Seen>().conversions;
        assert_eq!(asked.iter().map(|a| a.active_mod.as_deref()).collect::<Vec<_>>(), [Some("Some Mod")], "D6: the conversion follows the mod");
        // The install has no such mod: the hook refuses, and the player is told instead of waiting.
        for _ in 0..8 {
            app.update();
        }
        assert_eq!(calls.load(Ordering::SeqCst), 0);
        assert_eq!(*app.world().resource::<Preparation>(), Preparation::Idle);
        assert!(!app.world().resource::<LoadProgress>().is_active());
        assert_eq!(app.world().resource::<Told>().0.len(), 1);
        let _ = std::fs::remove_dir_all(&site.tmp);
    }

    #[test]
    fn why_a_mission_could_not_be_made_ready() {
        let state = ConversionState::default();
        let detail = failure_detail(&Outcome::Aborted("no room on the disk".into()), &state, None, "federation", 1);
        assert_eq!(detail, "no room on the disk");
        let one = |o: Outcome| failure_text(&o);
        assert_eq!(one(Outcome::Aborted("no room on the disk".into())), NOT_MADE);
        assert!(one(Outcome::Busy).starts_with("another STA64"));
        assert_eq!(one(Outcome::Cancelled { converted: 0 }), "it was cancelled");
        assert_eq!(one(Outcome::Completed { total: 0, converted: 0, cached: 0, failed: 0 }), "the install has no mission file for it");
    }

    /// The mod family's own base game: its mount detects the family's profile, so nothing converted is mounted
    /// under it (also where a converted folder of the stock campaign exists) and the campaigns are not
    /// convertible; a plain stock install keeps both. (#1407, D6)
    #[test]
    fn the_mod_familys_base_game_mounts_and_converts_nothing_while_a_stock_install_does_both() {
        for (family, mounts) in [(false, true), (true, false)] {
            let site = site(if family { "fam" } else { "plain" });
            std::fs::create_dir_all(site.conv.join("missions")).unwrap();
            std::fs::write(site.conv.join("missions/syn_fed02.lua"), SCRIPT).unwrap();
            if family {
                std::fs::write(site.root.join("Data/info.ini"), "[Mod]\nProfile=fo4\n").unwrap();
            }
            let vfs = sta_vfs::Vfs::mount_install(&site.root, None).expect("mounts");
            let (cs, _) = load_campaigns_with(&vfs, Some(&site.root), None, Some(&site.conv), |b| ProgressStore::in_dir(&site.tmp, b)).expect("campaigns");
            assert_eq!(!cs.converted.is_empty(), mounts, "family {family}: the converted folder is mounted");
            assert_eq!(cs.convertible, mounts, "family {family}: the game converts here");
            let _ = std::fs::remove_dir_all(&site.tmp);
        }
    }

    #[test]
    fn the_game_converts_for_the_base_game_and_for_the_active_mod() {
        // through the loader the game uses, not a flag set by hand
        let site = site("modrule");
        std::fs::create_dir_all(site.conv.join("missions")).unwrap();
        std::fs::write(site.conv.join("missions/syn_fed02.lua"), SCRIPT).unwrap();
        let mod_dir = site.root.join("Data/Mods/Some Mod");
        std::fs::create_dir_all(&mod_dir).unwrap();
        std::fs::write(mod_dir.join("info.ini"), "[Mod]\nName=Some Mod\n").unwrap();
        let store = |b: &sta_mission::campaign::CampaignBook| ProgressStore::in_dir(&site.tmp, b);
        let base = sta_vfs::Vfs::mount_install(&site.root, None).expect("the base game mounts");
        let (cs, _) = load_campaigns_with(&base, Some(&site.root), None, Some(&site.conv), store).expect("campaigns");
        assert!(cs.convertible, "the base game with a conversion mounted");
        let modded = sta_vfs::Vfs::mount_install(&site.root, Some("Some Mod")).expect("the mod mounts");
        let (cs, _) = load_campaigns_with(&modded, Some(&site.root), Some("Some Mod"), Some(&site.conv), store).expect("campaigns");
        assert!(cs.convertible, "with a mod active that mod's missions are converted (#1407); it is keyed to the mod (D6)");
        // and a mod's own converted folder is the one mounted for it, not the base game's: another folder
        assert_ne!(sta_mission::converted::dir_in(&site.data, &site.root, Some("Some Mod")), site.conv);
        let _ = std::fs::remove_dir_all(&site.tmp);
    }

    /// A Roots mod's copy in the install's settings folder is part of what the campaign loader
    /// reads, as it is part of the sim content: a mission script there is the mission's script.
    #[test]
    fn the_campaign_loader_reads_a_roots_mods_settings_folder_copy() {
        let site = site("rootscopy");
        let name = "Fleet Ops Fx";
        let mod_dir = site.root.join("Data/Mods").join(name);
        std::fs::create_dir_all(&mod_dir).unwrap();
        std::fs::write(mod_dir.join("info.ini"), format!("[Mod]\nName={name}\n")).unwrap();
        let copy = site.root.join("Data/settings_saves_logs/mods").join(name).join("missions");
        std::fs::create_dir_all(&copy).unwrap();
        std::fs::write(copy.join("syn_fed02.lua"), SCRIPT).unwrap();
        let (vfs, profile) = sta_content::profile::mount_install(&site.root, Some(name)).expect("the mod mounts");
        assert_eq!(profile, sta_content::Profile::Fo4);
        let store = |b: &sta_mission::campaign::CampaignBook| ProgressStore::in_dir(&site.tmp, b);
        let (cs, _) = load_campaigns_with(&vfs, Some(&site.root), Some(name), None, store).expect("campaigns");
        let script = cs.book.campaigns.iter().flat_map(|c| &c.missions).find(|m| m.stem() == "syn_fed02").map(|m| m.script.clone());
        assert_eq!(script, Some(sta_mission::campaign::MissionScript::Lua { path: "missions/syn_fed02.lua".into() }));
        let _ = std::fs::remove_dir_all(&site.tmp);
    }

}
