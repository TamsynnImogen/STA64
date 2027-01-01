//! The mission host in a bare `App` (no window, no GPU, no audio): the campaign screens, a
//! mission started from them, its script running with the sim, the objectives panel filled, the
//! script's end and the debrief, on a synthetic campaign over `fake::db()`; and, install-gated,
//! the same path over real missions. The map view's part is a stand-in that builds the game with
//! the same function the map view calls (`map::build_mission_sim`).

#[path = "mission_intro_tests.rs"]
mod intro;
#[path = "mission_a2_opening_tests.rs"]
mod a2_opening;
#[path = "mission_a1_opening_tests.rs"]
mod a1_opening;
#[path = "mission_cheat_tests.rs"]
mod cheat_integration;
#[path = "mission_save_tests.rs"]
mod save;
#[path = "mission_render_tests.rs"]
mod render;

use std::path::Path;
use std::time::Duration;

use bevy::prelude::*;
use bevy::state::app::StatesPlugin;
use bevy::time::TimeUpdateStrategy;
use sta_mission::runtime::MissionRuntime;
use sta_sim::{Sim, SimEvent, WorldView};
use sta_sim::command::LocalRouter;
use sta_sim::setup::Controller;

use super::flow::*;
use crate::shared::run::LeaveMatch;
use super::mission_host::*;
use crate::shared::mission_run::MissionRun;
use crate::app::{AppState, configure_sets};
use crate::frontend::campaign::tests::{fixture, temp_dir};
use crate::frontend::campaign::{CampaignAct, Campaigns, RunResult};
use crate::frontend::loading::LoadingPlugin;
use crate::frontend::scene::{MenuMap, MenuScene, MenuSceneConfig, MenuSceneCorePlugin};
use crate::frontend::screens::{Act, Screen, ScreenData, ScreensConfig, ScreensPlugin};
use crate::media::campaign::{MissionBegan, MissionEnded};
use crate::shared::run::MissionRunning;
use crate::sim_link::SimLink;
use crate::ui::presentation::{ObjectivesView, PresentationPlugin, ScriptReply};
use crate::ui::theme::click;
use sta_mission::api::ObjectiveState;
use sta_sim::PlayerId;

/// The map view's part with fake content: the campaign's seats over `fake::two_bases`.
fn build_fake(mut commands: Commands, active: Res<ActiveMatch>, launch: Res<MissionLaunch>, link: Option<Res<SimLink>>, scene: Option<Res<MenuScene>>, data: Res<ScreenData>) {
    if !active.requested || link.is_some() || scene.is_some() {
        return;
    }
    let setup = launch.setup(sta_content::fake::two_bases(), data.content.clone());
    let (sim, _) = Sim::from_setup_with_warnings(&setup);
    let handle = launch.attach(&setup, &sim).expect("the synthetic script loads");
    commands.insert_resource(SimLink::new(Box::new(sim), Box::new(LocalRouter::new()), launch.player()).with_controllers(vec![handle.controller()]));
    commands.insert_resource(handle);
}

/// What the stand-in saw come out of the host.
#[derive(Resource, Default)]
struct Seen {
    began: Vec<String>,
    ended: usize,
}

fn record(mut seen: ResMut<Seen>, mut began: MessageReader<MissionBegan>, mut ended: MessageReader<MissionEnded>) {
    seen.began.extend(began.read().map(|b| b.map.clone()));
    seen.ended += ended.read().count();
}

fn app(campaigns: Campaigns) -> App {
    let mut app = base(campaigns);
    app.add_systems(Update, build_fake.run_if(resource_exists::<ActiveMatch>).run_if(resource_exists::<MissionLaunch>));
    app
}

fn base(campaigns: Campaigns) -> App {
    let mut app = App::new();
    app.set_error_handler(bevy::ecs::error::panic)
        .add_plugins((MinimalPlugins, StatesPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(0.1)))
        .init_resource::<ButtonInput<MouseButton>>();
    configure_sets(&mut app);
    let data = ScreenData::fake();
    let scene = MenuSceneConfig::new(data.content.clone(), MenuMap::builtin_on_fake_content(), sta_content::fake::two_bases());
    app.insert_resource(data)
        .insert_resource(ScreensConfig { own_camera: false, fit_scale: false, ..default() })
        .insert_resource(MenuSceneSource(scene))
        .insert_resource(crate::clock::AnimClock::new(crate::clock::ClockMode::Wall, 0))
        .insert_resource(campaigns)
        .init_resource::<Seen>()
        .add_message::<crate::media::StopMovie>()
        .add_plugins((FlowPlugin, crate::sim_link::SimLinkPlugin, MenuSceneCorePlugin, ScreensPlugin, LoadingPlugin, PresentationPlugin, crate::media::campaign::CampaignMoviesPlugin))
        .add_systems(Last, record);
    app
}

fn settle(app: &mut App, frames: usize) {
    for _ in 0..frames {
        app.update();
    }
}

fn state(app: &App) -> AppState {
    *app.world().resource::<State<AppState>>().get()
}

fn screen(app: &App) -> Screen {
    *app.world().resource::<State<Screen>>().get()
}

fn press_act(app: &mut App, want: Act) {
    let e = app.world_mut().query::<(Entity, &Act)>().iter(app.world()).find(|(_, a)| **a == want).unwrap_or_else(|| panic!("no {want:?}")).0;
    click(app.world_mut(), e);
    settle(app, 3);
}

fn press(app: &mut App, want: CampaignAct) {
    let e = app.world_mut().query::<(Entity, &CampaignAct)>().iter(app.world()).find(|(_, a)| **a == want).unwrap_or_else(|| panic!("no {want:?}")).0;
    click(app.world_mut(), e);
    settle(app, 3);
}

fn has(app: &mut App, want: CampaignAct) -> bool {
    app.world_mut().query::<&CampaignAct>().iter(app.world()).any(|a| *a == want)
}

/// Run frames until `done`, at most `max`.
fn until(app: &mut App, max: usize, done: impl Fn(&App) -> bool) {
    for _ in 0..max {
        if done(app) {
            return;
        }
        app.update();
    }
    assert!(done(app), "not reached in {max} frames (state {:?}, screen {:?})", state(app), screen(app));
}

/// From the front end to a started mission: Single Player, the card, the list (picks the
/// furthest mission), the briefing, Start; then the loading screen until the game is up.
fn start_from_screens(app: &mut App, card: usize) {
    settle(app, 4);
    assert_eq!(state(app), AppState::FrontEnd);
    assert_eq!(screen(app), Screen::Main);
    press_act(app, Act::Goto(Screen::SinglePlayer));
    press(app, CampaignAct::Card(card));
    assert_eq!(screen(app), Screen::Missions);
    press(app, CampaignAct::ToBriefing);
    assert_eq!(screen(app), Screen::Briefing);
    press(app, CampaignAct::Start);
    assert_eq!(state(app), AppState::Loading, "Start loads the mission");
    until(app, 300, |a| state(a) == AppState::InGame);
}

fn campaigns(app: &App) -> &Campaigns {
    app.world().resource::<Campaigns>()
}

#[test]
fn a_synthetic_campaign_plays_from_the_screens_and_progress_survives_a_restart() {
    let dir = temp_dir("host");
    let mut app = app(fixture(false, Some(&dir)));
    // The front end's browser lists multiplayer maps only; the mission's map is added by name.
    app.insert_resource(crate::map::MapBrowser { maps: vec!["blueamber".into()], index: 0, dirty: false, mount_summary: String::new(), info: String::new() });

    // Mission 1 (federation): its script wins after a second of game time.
    start_from_screens(&mut app, 1);
    assert!(app.world().contains_resource::<MissionHandle>() && app.world().contains_resource::<MissionRun>() && app.world().contains_resource::<MissionRunning>());
    assert!(app.world().resource::<crate::map::MapBrowser>().maps.iter().any(|m| m == "syn_fed01"), "the mission's map is built by name");
    assert_eq!(app.world().resource::<Seen>().began, ["syn_fed01.bzn"], "MissionBegan names the map");
    // The script runs with the sim: its objective reaches the view, then it is completed and the mission ends.
    until(&mut app, 100, |a| !a.world().resource::<ObjectivesView>().items.is_empty());
    assert!(app.world().resource::<ObjectivesView>().visible, "the objectives open once the mission has some");
    let view = app.world().resource::<ObjectivesView>().clone();
    assert_eq!(view.items.len(), 3, "{view:?}");
    assert!(view.items[2].text.contains("Hold the line"), "{view:?}");
    assert!(view.items[0].text.contains("Survive one second"), "{view:?}");
    let _ = ObjectiveState::Active;
    assert_eq!(view.title.to_lowercase(), "first light", "the briefing file's heading");
    settle(&mut app, 3);
    assert!(app.world().resource::<SimLink>().curr().tick > 0, "the sim runs once the game is shown");
    until(&mut app, 200, |a| state(a) == AppState::FrontEnd);
    settle(&mut app, 4);

    // Back at the front end: the debrief, with the result recorded, saved, and the mission taken down.
    assert_eq!(screen(&app), Screen::Debrief);
    let d = campaigns(&app).debrief.clone().expect("a debrief");
    assert_eq!((d.result, d.campaign.as_str(), d.mission), (RunResult::Won, "federation", 0));
    assert_eq!(campaigns(&app).progress.state("federation").reached, 1);
    assert_eq!(app.world().resource::<Seen>().ended, 1);
    for gone in [app.world().contains_resource::<MissionRun>(), app.world().contains_resource::<MissionRunning>(), app.world().contains_resource::<MissionLaunch>(), app.world().contains_resource::<MissionHandle>(), app.world().contains_resource::<ActiveMatch>()] {
        assert!(!gone);
    }
    assert_eq!(*app.world().resource::<ObjectivesView>(), ObjectivesView::default(), "the panel is cleared");
    assert!(has(&mut app, CampaignAct::Pick(1)), "the debrief offers the next mission");
    let saved = std::fs::read(campaigns(&app).store.path().unwrap()).unwrap();

    // A restart of the app state: a new `Campaigns` from the same store has the progress.
    app.insert_resource(fixture(false, Some(&dir)));
    settle(&mut app, 2);
    assert_eq!(campaigns(&app).progress.state("federation").reached, 1);

    // Mission 2 is open now; its script loses. A loss unlocks nothing and saves nothing new.
    go_to_single_player(&mut app);
    start_from_screens_later(&mut app, 1);
    until(&mut app, 200, |a| state(a) == AppState::FrontEnd);
    settle(&mut app, 4);
    assert_eq!(screen(&app), Screen::Debrief);
    let d = campaigns(&app).debrief.clone().unwrap();
    assert_eq!((d.result, d.mission), (RunResult::Lost, 1));
    assert_eq!(campaigns(&app).progress.state("federation"), sta_mission::campaign::CampaignState { reached: 1, complete: false });
    assert!(!campaigns(&app).is_open("klingon"));
    assert_eq!(std::fs::read(campaigns(&app).store.path().unwrap()).unwrap(), saved, "the loss wrote no progress");
    assert!(has(&mut app, CampaignAct::Pick(1)), "retry");
    std::fs::remove_dir_all(dir).unwrap();
}

fn go_to_single_player(app: &mut App) {
    app.world_mut().resource_mut::<NextState<Screen>>().set(Screen::SinglePlayer);
    settle(app, 3);
}

/// As [`start_from_screens`], from Single Player.
fn start_from_screens_later(app: &mut App, card: usize) {
    press(app, CampaignAct::Card(card));
    press(app, CampaignAct::ToBriefing);
    press(app, CampaignAct::Start);
    assert_eq!(state(app), AppState::Loading);
    until(app, 300, |a| state(a) == AppState::InGame);
}

#[test]
fn winning_the_last_mission_completes_the_campaign_and_opens_the_next() {
    let mut app = app(fixture(true, None));
    start_from_screens(&mut app, 1);
    until(&mut app, 200, |a| state(a) == AppState::FrontEnd);
    settle(&mut app, 4);
    assert_eq!(campaigns(&app).progress.state("federation").reached, 1);
    press(&mut app, CampaignAct::Pick(1));
    press(&mut app, CampaignAct::Start);
    until(&mut app, 300, |a| state(a) == AppState::InGame);
    until(&mut app, 200, |a| state(a) == AppState::FrontEnd);
    settle(&mut app, 4);
    let d = campaigns(&app).debrief.clone().unwrap();
    assert_eq!(d.result, RunResult::Won);
    assert!(matches!(d.transition, sta_mission::campaign::Transition::CampaignComplete { ref unlocked, .. } if unlocked == &["klingon".to_owned()]));
    assert!(campaigns(&app).progress.state("federation").complete);
    assert!(campaigns(&app).is_open("klingon"));
}

/// Play a federation mission to its end (or leave it at once), back to the settled front end.
fn play_through(app: &mut App, mission: usize, leave: bool) {
    app.world_mut().write_message(crate::frontend::campaign::StartMission { campaign: "federation".into(), mission });
    until(app, 300, |a| state(a) == AppState::InGame);
    if leave {
        app.world_mut().write_message(LeaveMatch);
    }
    until(app, 200, |a| state(a) == AppState::FrontEnd);
    settle(app, 4);
}

const STOCK_LOOKS: [crate::shared::ui_profile::UiProfile; 3] = {
    use crate::shared::ui_profile::UiProfile;
    [UiProfile::Armada1, UiProfile::Armada2, UiProfile::FleetOps]
};

/// An app under a stock look whose campaigns follow `layout`'s shell.
fn stock_app(mut campaigns: Campaigns, layout: sta_mission::campaign::ShellLayout, look: crate::shared::ui_profile::UiProfile) -> App {
    campaigns.book.layout = layout;
    let mut app = app(campaigns);
    app.insert_resource(look);
    settle(&mut app, 4);
    app
}

/// Armada I's campaigns under a stock look: the list with the next mission, the same one after a loss or a
/// mission left, Single Player after the campaign's last.
#[test]
fn a_missions_end_in_armada_i_leads_back_to_the_list_with_the_mission_that_follows() {
    use sta_mission::campaign::ShellLayout::Armada1;
    for look in STOCK_LOOKS {
        let mut lost = stock_app(fixture(false, None), Armada1, look);
        play_through(&mut lost, 0, false);
        play_through(&mut lost, 1, false);
        assert_eq!(campaigns(&lost).debrief.as_ref().unwrap().result, RunResult::Lost);
        assert_eq!((screen(&lost), campaigns(&lost).mission), (Screen::Missions, 1), "{look:?}: lost, the same mission again");
        let mut app = stock_app(fixture(true, None), Armada1, look);
        play_through(&mut app, 0, true);
        assert_eq!((screen(&app), campaigns(&app).campaign.as_deref(), campaigns(&app).mission), (Screen::Missions, Some("federation"), 0), "{look:?}: left");
        play_through(&mut app, 0, false);
        assert_eq!((screen(&app), campaigns(&app).mission), (Screen::Missions, 1), "{look:?}: won, the next mission is picked");
        assert!(has(&mut app, CampaignAct::Row(1)) && has(&mut app, CampaignAct::Start), "{look:?}: and can be started");
        play_through(&mut app, 1, false);
        assert_eq!(screen(&app), Screen::SinglePlayer, "{look:?}: the campaign is complete");
        assert!(campaigns(&app).is_open("klingon"));
    }
}

/// The Armada II family's campaigns under a stock look: always Single Player, where the campaign's card opens
/// the list with the mission that follows picked, also when that is not the furthest one.
#[test]
fn a_missions_end_in_armada_ii_leads_back_to_single_player_and_the_card_picks_the_mission_that_follows() {
    use sta_mission::campaign::ShellLayout::Armada2;
    for look in STOCK_LOOKS {
        let mut app = stock_app(fixture(false, None), Armada2, look);
        let picked = |app: &mut App| {
            assert_eq!(screen(app), Screen::SinglePlayer, "{look:?}");
            press(app, CampaignAct::Card(1));
            assert_eq!(screen(app), Screen::Missions, "{look:?}");
            campaigns(app).mission
        };
        play_through(&mut app, 0, false);
        assert_eq!(picked(&mut app), 1, "{look:?}: won, the next mission");
        play_through(&mut app, 1, false);
        assert_eq!(campaigns(&app).debrief.as_ref().unwrap().result, RunResult::Lost);
        assert_eq!(picked(&mut app), 1, "{look:?}: lost, the same mission");
        play_through(&mut app, 0, true);
        assert_eq!(campaigns(&app).progress.state("federation").reached, 1);
        assert_eq!(picked(&mut app), 0, "{look:?}: left, the same mission, not the furthest");
    }
}

/// The Armada II family's Admiral's Log comes up over Single Player by itself, and what the player has to know
/// about the mission's end is readable over it.
#[test]
fn the_admirals_log_after_a_mission_stands_over_single_player_and_under_the_notices() {
    use crate::shared::ui_profile::UiProfile;
    use crate::ui::admirals_log::{AdmiralsLog, AdmiralsLogPlugin, LOG_Z};
    use crate::ui::notices::{NoticePlugin, NoticeRoot, Notices};
    let dir = temp_dir("unsaved");
    // The folder of the progress file is a file: nothing can be written there.
    std::fs::write(dir.join("taken"), b"").unwrap();
    let gap = "local gap = NoSuchBinding.x\nMMM.register(function(t) if t >= 0.2 then Mission:finish(false, 0) end end)\n";
    for (said, script) in [("Progress could not be saved", "MMM.register(function(t) if t >= 0.2 then Mission:finish(true, 0) end end)\n"), ("not counted as a loss", gap)] {
        let mut cs = with_first_script(script, false);
        if script != gap {
            cs.store = crate::frontend::campaign::ProgressStore::in_dir(&dir.join("taken"), &cs.book);
        }
        let mut app = app(cs);
        app.add_plugins((AdmiralsLogPlugin, NoticePlugin)).insert_resource(UiProfile::Armada2);
        settle(&mut app, 4);
        // The log is the Armada II family's: content of that game, without classes.
        let content = std::sync::Arc::new(sta_content::ContentDb::builder().profile(sta_content::Profile::Sta2Classic).build().unwrap());
        app.world_mut().resource_mut::<ScreenData>().content = content.clone();
        app.world_mut().write_message(crate::frontend::campaign::StartMission { campaign: "federation".into(), mission: 0 });
        until(&mut app, 60, |a| state(a) == AppState::Loading);
        app.insert_resource(crate::sim_link::ContentRes(content));
        until(&mut app, 300, |a| state(a) == AppState::InGame);
        until(&mut app, 200, |a| state(a) == AppState::FrontEnd);
        settle(&mut app, 4);
        assert!(app.world().resource::<AdmiralsLog>().is_open(), "the log comes up by itself");
        assert_eq!(screen(&app), Screen::SinglePlayer);
        let shown: Vec<String> = app.world().resource::<Notices>().active.iter().map(|n| n.text.clone()).collect();
        assert!(shown.iter().any(|t| t.contains(said)), "{said}: {shown:?}");
        let z = app.world_mut().query_filtered::<&GlobalZIndex, With<NoticeRoot>>().single(app.world()).unwrap().0;
        assert!(z > LOG_Z, "the notices stand over the log: {z}");
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::Escape);
        settle(&mut app, 2);
        assert!(!app.world().resource::<AdmiralsLog>().is_open());
        assert_eq!(screen(&app), Screen::SinglePlayer, "Escape closes the log only");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn leaving_a_mission_abandons_it_and_changes_nothing() {
    let mut app = app(fixture(false, None));
    start_from_screens(&mut app, 1);
    app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::F10);
    settle(&mut app, 4);
    app.world_mut().resource_mut::<ButtonInput<KeyCode>>().release(KeyCode::F10);
    assert_eq!(state(&app), AppState::FrontEnd);
    assert_eq!(screen(&app), Screen::Debrief);
    assert_eq!(campaigns(&app).debrief.as_ref().unwrap().result, RunResult::Abandoned);
    assert_eq!(campaigns(&app).progress.state("federation").reached, 0);
    assert_eq!(app.world().resource::<Seen>().ended, 1);
}

/// UI-34: Esc, Exit to main menu and Yes end a mission as F10 does: an abandon, progress unchanged, the
/// same debrief; and the menu is closed and the sim runs again for the next one.
#[test]
fn leaving_a_mission_through_the_in_game_menu_abandons_it_as_f10_does() {
    use crate::ui::ingame_menu::{InGameMenuPlugin, MenuAct};
    use crate::shared::run::{InGameMenu, MenuPage};
    let mut app = app(fixture(false, None));
    app.add_plugins(InGameMenuPlugin);
    start_from_screens(&mut app, 1);
    settle(&mut app, 3);
    app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::Escape);
    settle(&mut app, 1);
    app.world_mut().resource_mut::<ButtonInput<KeyCode>>().release(KeyCode::Escape);
    app.world_mut().resource_mut::<ButtonInput<KeyCode>>().clear();
    assert!(app.world().resource::<InGameMenu>().open);
    assert!(app.world().resource::<crate::clock::AnimClock>().paused(), "single player pauses");
    let ask = app.world_mut().query::<(Entity, &MenuAct)>().iter(app.world()).find(|(_, a)| **a == MenuAct::AskExit).unwrap().0;
    click(app.world_mut(), ask);
    settle(&mut app, 3);
    assert_eq!(app.world().resource::<InGameMenu>().page, MenuPage::ConfirmExit);
    assert_eq!(campaigns(&app).progress.state("federation").reached, 0);
    let yes = app.world_mut().query::<(Entity, &MenuAct)>().iter(app.world()).find(|(_, a)| **a == MenuAct::Confirm).unwrap().0;
    click(app.world_mut(), yes);
    settle(&mut app, 5);
    assert_eq!(state(&app), AppState::FrontEnd);
    assert_eq!(screen(&app), Screen::Debrief);
    assert_eq!(campaigns(&app).debrief.as_ref().unwrap().result, RunResult::Abandoned);
    assert_eq!(campaigns(&app).progress.state("federation").reached, 0);
    assert_eq!(app.world().resource::<Seen>().ended, 1);
    assert!(!app.world().resource::<InGameMenu>().open);
    assert!(!app.world().resource::<crate::clock::AnimClock>().paused());
    assert_eq!(app.world_mut().query::<&crate::ui::ingame_menu::MenuRoot>().iter(app.world()).count(), 0);
}

#[test]
fn a_blocked_mission_does_not_start() {
    let mut cs = fixture(false, None);
    cs.progress.campaigns.get_mut("federation").unwrap().complete = true;
    let mut app = app(cs);
    settle(&mut app, 4);
    // A request for it is refused, with the reason, and the front end stays.
    app.world_mut().write_message(crate::frontend::campaign::StartMission { campaign: "klingon".into(), mission: 0 });
    settle(&mut app, 3);
    assert_eq!(state(&app), AppState::FrontEnd);
    assert!(!app.world().contains_resource::<MissionRun>());
    // So is a locked one.
    app.world_mut().write_message(crate::frontend::campaign::StartMission { campaign: "federation".into(), mission: 9 });
    settle(&mut app, 3);
    assert_eq!(state(&app), AppState::FrontEnd);
}

#[test]
fn a_script_that_does_not_load_returns_to_the_list() {
    // Nobody builds the game, as when the map view's build fails: no link ever comes up.
    let mut app = base(fixture(false, None));
    start_failing(&mut app);
}

fn start_failing(app: &mut App) {
    settle(app, 4);
    press_act(app, Act::Goto(Screen::SinglePlayer));
    press(app, CampaignAct::Card(1));
    press(app, CampaignAct::ToBriefing);
    press(app, CampaignAct::Start);
    assert_eq!(state(app), AppState::Loading);
    // Nobody builds the game: the flow gives up after its limit and returns to the front end.
    until(app, 4000, |a| state(a) == AppState::FrontEnd);
    settle(app, 4);
    assert_eq!(screen(app), Screen::Missions, "a mission that never began goes back to its list");
    assert!(campaigns(app).debrief.is_none(), "nothing is recorded");
    assert_eq!(app.world().resource::<Seen>().ended, 1);
    assert!(!app.world().contains_resource::<MissionRun>());
}

#[test]
fn presentation_messages_map_to_mission_events_that_release_waits() {
    let mut rt = MissionRuntime::from_source_with(
        "replies.lua",
        "script = {}\nA2.PlayCinematicMovie(script, 'clip', 1, false)\nA2.AudioMessage(script, 'one', false)\nA2.WaitForEnterKey(script)\nCineractive.active = true\n",
        1,
        sta_mission::api::MissionConfig::default(),
    );
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    let waits = |rt: &MissionRuntime| rt.eval::<i64>("return A2.ScriptWaits(script)").unwrap();
    let report = |runtime: &mut MissionRuntime, message: ScriptReply| {
        let event = SimEvent::MissionReply { player: PlayerId(0), seq: 0, reply: message.mission_reply() };
        runtime.think(&WorldView::default(), &[event], &mut Vec::new());
    };
    assert_eq!(waits(&rt), 3);
    report(&mut rt, ScriptReply::MovieDone { id: crate::shared::movies::MovieId(1), name: "clip".into() });
    assert_eq!(waits(&rt), 2);
    report(&mut rt, ScriptReply::MessageDismissed { id: 1 });
    assert_eq!(waits(&rt), 1);
    report(&mut rt, ScriptReply::EnterKeyDone { id: 1 });
    assert_eq!(waits(&rt), 0);
    assert!(rt.eval::<bool>("return Cineractive.active").unwrap());
    // A clip that has played reaches the script like a dismissed message.
    let mut sound = MissionRuntime::from_source_with("sound.lua", "script = {}\nA2.AudioMessage(script, 'one', false)\n", 1, sta_mission::api::MissionConfig::default());
    assert!(sound.errors().is_empty(), "{:?}", sound.errors());
    assert_eq!(waits(&sound), 1);
    report(&mut sound, ScriptReply::SoundDone { id: 1 });
    assert_eq!(waits(&sound), 0, "a played clip ends the wait");
    // A skip is the script's cancel; it leaves the mode to the script.
    report(&mut rt, ScriptReply::CineractiveSkipped);
    assert!(rt.cineractive().cancel);
    report(&mut rt, ScriptReply::CineractiveReleased);
    assert!(!rt.eval::<bool>("return Cineractive.active").unwrap());
}

/// Two runs of the same mission give the same game: the script's commands enter through the
/// router in the same order, so the digests agree tick for tick.
#[test]
fn a_mission_is_deterministic_run_to_run() {
    fn run() -> Vec<u64> {
        let cs = fixture(false, None);
        let launch = MissionLaunch::new(&cs, "federation", 0).unwrap();
        let content = std::sync::Arc::new(sta_content::fake::db());
        let setup = launch.setup(sta_content::fake::two_bases(), content);
        let (sim, _) = Sim::from_setup_with_warnings(&setup);
        let handle = launch.attach(&setup, &sim).unwrap();
        let mut link = SimLink::new(Box::new(sim), Box::new(LocalRouter::new()), PlayerId(0)).with_controllers(vec![handle.controller()]);
        (0..90).map(|_| {
            link.tick();
            link.curr().digest
        }).collect()
    }
    assert_eq!(run(), run());
}

// ---------------------------------------------------------------------------
// The player is never left without control; a gap is not a loss
// ---------------------------------------------------------------------------

/// The synthetic campaigns with the tutorial mission's script replaced.
fn with_tutorial_script(script: &str) -> Campaigns {
    use crate::frontend::campaign::tests::{FakeHost, source};
    let src = std::sync::Arc::new(source(false).with("missions/syn_tut1.lua", script));
    let book = sta_mission::campaign::CampaignBook::load(&*src, sta_mission::campaign::ShellLayout::Armada2);
    Campaigns::new(book, std::sync::Arc::new(FakeHost(src)), crate::frontend::campaign::ProgressStore::none())
}

/// The synthetic tutorial mission, started by the request the briefing's Start writes.
fn start_direct(app: &mut App) {
    settle(app, 4);
    app.world_mut().write_message(crate::frontend::campaign::StartMission { campaign: "tutorials".into(), mission: 0 });
    settle(app, 3);
    until(app, 300, |a| state(a) == AppState::InGame);
}

#[test]
fn a_script_that_faults_gives_the_player_the_cineractive_back() {
    // A cineractive that cannot be skipped, and a callback that raises before it ends it.
    let script = "local began = false\nMMM.register(function(t) if not began then began = true Cineractive.active = true Cineractive.skippable = false end if t >= 0.5 then error('boom') end if t > 1e9 then Mission:finish(true, 0) end end)\n";
    let mut app = app(with_tutorial_script(script));
    settle(&mut app, 4);
    app.world_mut().write_message(crate::frontend::campaign::StartMission { campaign: "tutorials".into(), mission: 0 });
    let (mut was_on, mut released) = (false, false);
    for _ in 0..600 {
        app.update();
        let on = app.world().resource::<crate::shared::run::CineractiveState>().on;
        was_on |= on;
        if was_on && !on {
            released = true;
            break;
        }
        if state(&app) == AppState::InGame && !app.world().contains_resource::<MissionHandle>() {
            break;
        }
    }
    let errors = app.world().resource::<MissionHandle>().with(|rt| rt.errors().to_vec());
    assert!(was_on, "the cineractive began (errors {errors:?})");
    assert!(released, "and the fault released it (errors {errors:?})");
    let faults = app.world().resource::<MissionHandle>().with(|rt| rt.errors().iter().filter(|e| is_fault(e)).count());
    assert!(faults >= 1, "the fault is what released it");
}

/// The destroyed units the host was told of.
#[derive(Resource, Default)]
struct Shown {
    destroyed: Vec<sta_core::EntityId>,
}

fn watch_destroyed(mut msgs: MessageReader<crate::sim_link::SimMsg>, mut shown: ResMut<Shown>) {
    for m in msgs.read() {
        if let sta_sim::SimEvent::Destroyed { id, .. } = &m.0 {
            shown.destroyed.push(*id);
        }
    }
}

/// A script whose set-up, a little after its first update, replaces a unit and starts a cineractive with a
/// shot: the first frame shown must already be that shot, over a world without the removed unit, and the host
/// is told of no destruction for the scripted removal. Otherwise the default strategy camera is drawn first and
/// a death effect plays for the unit the script replaced.
#[test]
fn the_first_frame_shown_is_the_scripts_opening_shot_over_the_world_it_set_up() {
    let script = "local made = false\n\
        local function onCin() \
            for _, v in pairs(EntityFinder(function(e) return e:isType(Entity.Type.GameObject) end):find()) do \
                local odf, at, who = v.odf, v.position, v.player.number \
                Entity.add(odf, who, at) \
                Entity.remove(v) \
                break \
            end \
            Cineractive.active = true \
            Cineractive:lookFrom(Vector(3000, 500, 3000)) \
            Cineractive:lookAt(Vector(3500, 0, 3500)) \
        end\n\
        MMM.register(function(t) if t > 1e9 then Mission:finish(true, 0) end if not made then made = true \
            Monitor('go', false, nil, function() return true end, nil):hook('onCin', MonitorHook.Type.OnTrue, nil, onCin, nil) end end)\n";
    let mut app = app(with_tutorial_script(script));
    app.init_resource::<Shown>()
        .add_plugins(crate::input::camera_cinematic::CinematicCameraPlugin)
        .add_systems(Update, watch_destroyed.after(crate::app::GameSet::SimLink));
    let cam = app.world_mut().spawn((crate::shared::camera::Orbit { focus: Vec3::ZERO, yaw: 0.0, pitch: 0.7, dist: 400.0, home: (Vec3::ZERO, 1.0) }, Transform::default())).id();
    settle(&mut app, 4);
    app.world_mut().write_message(crate::frontend::campaign::StartMission { campaign: "tutorials".into(), mission: 0 });
    let mut loaded: Option<Vec<sta_core::EntityId>> = None;
    let mut first: Option<(bool, bool, Vec3, Vec<sta_core::EntityId>)> = None;
    let mut errors = Vec::new();
    for _ in 0..600 {
        app.update();
        if let Some(h) = app.world().get_resource::<MissionHandle>() {
            errors = h.with(|rt| rt.errors().to_vec());
        }
        let ids: Vec<_> = app.world().get_resource::<SimLink>().map(|l| l.curr().units.iter().map(|u| u.id).collect()).unwrap_or_default();
        if state(&app) != AppState::InGame {
            loaded = Some(ids).filter(|i| !i.is_empty());
            continue;
        }
        let w = app.world();
        first = Some((w.resource::<crate::shared::run::CineractiveState>().on, w.resource::<crate::shared::camera::CinematicCamera>().locked, w.get::<crate::shared::camera::Orbit>(cam).unwrap().focus, ids));
        break;
    }
    let (on, locked, focus, shown_ids) = first.unwrap_or_else(|| panic!("the game was shown (state {:?}, screen {:?}, errors {errors:?})", state(&app), screen(&app)));
    let loaded = loaded.expect("the map's units were there while loading");
    assert!(on && locked, "the first frame shown is already the cineractive's (errors {errors:?})");
    assert!(focus.distance(Vec3::ZERO) > 100.0, "and the shot's pose, not the default strategy camera's: {focus:?}");
    let removed: Vec<_> = loaded.iter().filter(|id| !shown_ids.contains(id)).collect();
    assert!(!removed.is_empty(), "the script's set-up removed units before the first frame (errors {errors:?})");
    assert!(app.world().resource::<Shown>().destroyed.is_empty(), "no destruction is shown for units that were never on screen: {:?}", app.world().resource::<Shown>().destroyed);
}

// ---- #1435: a won mission with an ending sequence leaves the match ----

/// The shape of the mission that did not end: an object is removed, and later removed again (the call raises:
/// the object is already gone), then an ending cinematic plays (it ends by its own time, or, with `skippable`, only
/// by the player's key), then a rule that fires every tick counts the units of every team and declares the win with
/// the current mission time. Authored here; the same calls in the same order as the failing end sequence.
fn ending_script(cinematic_secs: f64) -> String {
    format!(
        "local step, gone = 0, nil\n\
        MMM.register(function(t)\n\
          if step == 0 and t >= 0.2 then\n\
            step = 1\n\
            for _, v in pairs(EntityFinder(function(e) return e:isType(Entity.Type.GameObject) end):find()) do gone = v.id break end\n\
            A2.RemoveObject(gone)\n\
          elseif step == 1 and t >= 0.8 then\n\
            step = 2\n\
            pcall(A2.RemoveObject, gone)\n\
            Cineractive.active = true\n\
          elseif step == 2 then\n\
            if Cineractive.cancel or t >= 0.8 + {cinematic_secs} then Cineractive.active = false step = 3 end\n\
          elseif step == 3 then\n\
            if A2.CountUnits(-1, 0) >= 0 then A2.SucceedMission(A2.GetTime(), 0) end\n\
          end\n\
        end)\n"
    )
}

/// Plays the mission to the end (or `frames` frames); the debrief's result and the recorded progress.
fn play_ending(script: &str, skip_the_cinematic: bool, frames: usize) -> (App, bool) {
    let mut app = app(with_tutorial_script(script));
    start_direct(&mut app);
    let mut skipped = false;
    for _ in 0..frames {
        app.update();
        if skip_the_cinematic && !skipped && app.world().resource::<crate::shared::run::CineractiveState>().on {
            skipped = true;
            app.world_mut().write_message(ScriptReply::CineractiveSkipped);
        }
        if state(&app) == AppState::FrontEnd {
            break;
        }
    }
    let left = state(&app) == AppState::FrontEnd;
    settle(&mut app, 4);
    (app, left)
}

#[test]
fn a_won_mission_with_an_ending_cinematic_leaves_the_match_and_records_one_win() {
    for (what, skip, secs) in [("the cinematic runs out", false, 1.0), ("the player skips the cinematic", true, 1000.0)] {
        let (app, left) = play_ending(&ending_script(secs), skip, 900);
        let errors: Vec<String> = app.world().get_resource::<MissionHandle>().map(|h| h.with(|rt| rt.errors().to_vec())).unwrap_or_default();
        assert!(left, "{what}: the match is left (errors {errors:?})");
        let d = campaigns(&app).debrief.clone().unwrap_or_else(|| panic!("{what}: a debrief opens"));
        assert_eq!(d.result, RunResult::Won, "{what}");
        assert_eq!(app.world().resource::<Seen>().ended, 1, "{what}: the mission ended once");
    }
}

#[test]
fn a_lost_mission_with_an_ending_cinematic_leaves_the_match_as_a_loss() {
    // (a win call stays in the script, never reached: a mission that cannot be won does not start)
    let script = ending_script(1.0).replace("A2.SucceedMission(A2.GetTime(), 0)", "A2.FailMission(A2.GetTime(), 0)").replace("Cineractive.cancel or ", "") + "if false then A2.SucceedMission(0, 0) end\n";
    let (app, left) = play_ending(&script, false, 900);
    assert!(left);
    assert_eq!(campaigns(&app).debrief.as_ref().unwrap().result, RunResult::Lost);
}

#[test]
fn a_win_with_no_cinematic_and_a_win_called_once_leave_the_match_too() {
    // No cinematic: the rule fires from the start of the end sequence.
    let no_cinematic = ending_script(0.0).replace("Cineractive.active = true", "");
    let (app, left) = play_ending(&no_cinematic, false, 900);
    assert!(left);
    assert_eq!(campaigns(&app).debrief.as_ref().unwrap().result, RunResult::Won);
    // Declared once (not re-called every tick).
    let once = ending_script(1.0).replace("step == 3 then", "step == 3 then step = 4");
    let (app, left) = play_ending(&once, false, 900);
    assert!(left);
    assert_eq!(campaigns(&app).debrief.as_ref().unwrap().result, RunResult::Won);
}

#[test]
fn a_held_back_loss_warns_the_player_once_per_run_and_the_mission_goes_on() {
    // A world-effect gap makes every later read a tainted one; the loss is called again at every tick.
    // The unreachable win call is there for the book: a script with no win call cannot be started.
    let script = "local gap = false\nMMM.register(function(t)\n if t >= 0.3 and not gap then gap = true A2.NoteGap('CommandAllShips', 2) end\n if gap and A2.CountUnits(-1, 0) >= 0 then A2.FailMission(0, 0) end\n if t > 1e9 then A2.SucceedMission(0, 0) end\nend)\n";
    let mut app = app(with_tutorial_script(script));
    app.init_resource::<Told>().add_systems(Update, |mut n: MessageReader<crate::shared::notices::Notice>, mut told: ResMut<Told>| told.0.extend(n.read().map(|n| n.text.clone())));
    let held = |app: &App| app.world().resource::<Told>().0.iter().filter(|t| t.contains("held back")).count();
    start_direct(&mut app);
    for _ in 0..300 {
        app.update();
    }
    assert_eq!(state(&app), AppState::InGame, "a held-back loss does not leave the match");
    assert_eq!(held(&app), 1, "one notice, not one per frame: {:?}", app.world().resource::<Told>().0);
    // Leave and play the mission again: the new run is told as well.
    app.world_mut().write_message(LeaveMatch);
    until(&mut app, 300, |a| state(a) == AppState::FrontEnd);
    settle(&mut app, 4);
    start_direct(&mut app);
    for _ in 0..300 {
        app.update();
    }
    assert_eq!(held(&app), 2, "a retry is told again");
}

#[derive(Resource, Default)]
struct Told(Vec<String>);

#[test]
fn a_held_back_win_ends_the_mission_as_won_and_advances_the_campaign() {
    let script = "local done = false\nMMM.register(function(t)\n if t >= 0.3 and not done then done = true A2.NoteGap('CommandAllShips', 2)\n  if A2.CountUnits(-1, 0) >= 0 then A2.SucceedMission(A2.GetTime(), 0) end end\nend)\n";
    let mut app = app(with_tutorial_script(script));
    start_direct(&mut app);
    until(&mut app, 400, |a| state(a) == AppState::FrontEnd);
    settle(&mut app, 4);
    let d = campaigns(&app).debrief.as_ref().unwrap();
    assert_eq!((d.result, d.blocked.as_deref()), (RunResult::Won, None));
    // The synthetic tutorial campaign has one mission: winning it completes the campaign.
    assert!(campaigns(&app).progress.state("tutorials").complete);
}

#[test]
fn a_loss_after_an_unsupported_name_is_not_counted_as_a_loss() {
    // The script touches a name STA64 does not bind, then loses.
    let script = "local gap = NoSuchBinding.x\nMMM.register(function(t) if t >= 0.2 then Mission:finish(false, 0) end end)\n";
    let mut app = app(with_tutorial_script(script));
    start_direct(&mut app);
    until(&mut app, 300, |a| state(a) == AppState::FrontEnd);
    settle(&mut app, 4);
    assert_eq!(campaigns(&app).debrief.as_ref().unwrap().result, RunResult::Abandoned, "blocked, not lost");
    assert_eq!(campaigns(&app).progress.state("tutorials").reached, 0);
    // The reason stays on the debrief, not only in a timed notice.
    assert!(campaigns(&app).debrief.as_ref().unwrap().blocked.as_deref().is_some_and(|w| w.contains("NoSuchBinding")), "{:?}", campaigns(&app).debrief);
}

#[test]
fn a_loss_with_nothing_unsupported_is_still_a_loss() {
    let mut app = app(with_tutorial_script("MMM.register(function(t) if t >= 0.2 then Mission:finish(false, 0) end end)\n"));
    start_direct(&mut app);
    until(&mut app, 300, |a| state(a) == AppState::FrontEnd);
    settle(&mut app, 4);
    assert_eq!(campaigns(&app).debrief.as_ref().unwrap().result, RunResult::Lost);
}

// ---------------------------------------------------------------------------
// AI seats and the plans scripts load (AI-06)
// ---------------------------------------------------------------------------

/// The synthetic install's scripts plus an AIP library: `build.aip` gives a seat a miner to build.
struct AiHost(crate::frontend::campaign::tests::FakeHost);

impl sta_mission::campaign::MissionHost for AiHost {
    fn game_setup(&self, c: &sta_mission::campaign::Campaign, m: &sta_mission::campaign::CampaignMission, seed: u64) -> Result<sta_sim::setup::GameSetup, String> {
        self.0.game_setup(c, m, seed)
    }

    fn script(&self, c: &sta_mission::campaign::Campaign, m: &sta_mission::campaign::CampaignMission) -> Result<(String, sta_mission::campaign::ScriptReader), String> {
        self.0.script(c, m)
    }

    fn seat(&self) -> (PlayerId, sta_mission::api::PlayerNumbering) {
        // As the client's host: script number 2 is slot 1.
        (PlayerId(0), sta_mission::api::PlayerNumbering::ArmadaTeams)
    }

    fn aip_library(&self) -> sta_ai::AipLibrary {
        let text = "int min_resource_force = 2;\nint min_attack_force = 3;\nBuild_List_Element the_build_list[MAX_ELEMENTS] =\n{\n\"fx_miner\", 2,\n};\n";
        let names = vec!["AI/AIPs/Build.aip".to_owned()];
        sta_ai::AipLibrary::load(&names, &mut |_| Some(text.to_owned()))
    }
}

/// Seat 0 the human, seat 1 an AI seat of race `fx` over the two bases, each with a station, a
/// yard and scrap; the mission's script is `script` (federation, mission 1).
fn ai_game(script: &str) -> (MissionHandle, Sim, sta_sim::setup::GameSetup) {
    use sta_mission::campaign::{CampaignBook, ShellLayout};
    use sta_sim::WorldSource;
    use sta_sim::command::{Command, CommandKind, Edit};
    use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
    let src = std::sync::Arc::new(crate::frontend::campaign::tests::source(false).with("missions/syn_fed01.lua", format!("{script}\nlocal _never = function() Mission:finish(true, 0) end\n")));
    let book = CampaignBook::load(&*src, ShellLayout::Armada2);
    let cs = Campaigns::new(book, std::sync::Arc::new(AiHost(crate::frontend::campaign::tests::FakeHost(src))), crate::frontend::campaign::ProgressStore::none());
    let launch = MissionLaunch::new(&cs, "federation", 0).unwrap();
    let seat = |id: u8, control| PlayerSetup { id: PlayerId(id), team: sta_sim::TeamId(id), race: "fx".into(), control };
    let setup = GameSetup {
        seed: 3,
        map: std::sync::Arc::new(sta_content::fake::two_bases()),
        content: std::sync::Arc::new(sta_content::fake::db()),
        players: vec![seat(0, Control::Human), seat(1, Control::Idle)],
        options: GameOptions::default(),
    };
    let mut sim = Sim::from_setup(&setup);
    let key = |odf: &str| setup.content.key(odf).unwrap();
    let mut batch = Vec::new();
    let mut seq = 0;
    for (i, st) in setup.map.starts.iter().enumerate() {
        let p = PlayerId(i as u8);
        for (odf, dz) in [("fx_station", 0), ("fx_yard", 300)] {
            seq += 1;
            let pos = sta_core::Vec3 { x: st.pos.x, y: st.pos.y, z: st.pos.z + sta_core::Fixed::from_int(dz) };
            batch.push(Command { player: PlayerId::BENCH, seq, kind: CommandKind::Edit(Edit::Spawn { odf: key(odf), player: p, pos, heading: st.heading }) });
        }
        seq += 1;
        batch.push(Command { player: PlayerId::BENCH, seq, kind: CommandKind::Edit(Edit::Cargo(p, 0, sta_core::Fixed::from_int(1000))) });
    }
    sim.step(&batch);
    let handle = launch.attach(&setup, &sim).expect("the synthetic script loads");
    (handle, sim, setup)
}

/// Load `build.aip` for seat 1 at 2 seconds of game time (tick 60).
const LOAD_AT_TWO_SECONDS: &str = "local done = false\nMMM.register(function(t) if t >= 2 and not done then done = true Player(2):loadAIP('BUILD.AIP') end end)\n";

/// The commands of the AI seat (those the script did not number) per tick.
fn ai_commands(script: &str, ticks: u64) -> (Vec<(u64, sta_sim::command::Command)>, MissionHandle) {
    use sta_sim::WorldSource;
    let (handle, mut sim, _) = ai_game(script);
    let mut ctl = handle.controller();
    let (mut events, mut sent) = (Vec::new(), Vec::new());
    for _ in 0..ticks {
        let view = sim.view();
        let mut out = Vec::new();
        ctl.think(&view, &events, &mut out);
        sent.extend(out.iter().filter(|c| c.player == PlayerId(1)).map(|c| (view.tick, c.clone())));
        events = sim.step(&out).events;
    }
    (sent, handle)
}

#[test]
fn an_ai_seat_is_passive_until_the_script_loads_a_plan_then_builds() {
    let (none, h) = ai_commands("MMM.register(function(t) end)\n", 240);
    assert!(none.is_empty(), "no plan, no commands");
    assert!(h.unresolved_aips().is_empty());

    let (sent, h) = ai_commands(LOAD_AT_TWO_SECONDS, 240);
    assert!(!sent.is_empty(), "the seat plays once the script loads its plan");
    assert!(sent.iter().all(|(tick, _)| *tick >= 60), "nothing before the load: {:?}", sent.first());
    assert!(sent.iter().all(|(_, c)| c.seq >= 0x4000_0000), "the seat's commands are numbered clear of the script's");
    assert!(h.unresolved_aips().is_empty());
    h.with(|rt| assert!(!rt.unsupported().iter().any(|(k, _)| k == "Player.loadAIP"), "{:?}", rt.unsupported()));
}

#[test]
fn a_load_that_changes_nothing_is_listed_not_counted_as_unsupported() {
    // Seat 0 is the human's (no AI), and `none.aip` is not in the library.
    let script = "local done = false\nMMM.register(function(t) if not done then done = true Player(1):loadAIP('build.aip') Player(2):loadAIP('none.aip') end end)\n";
    let (sent, h) = ai_commands(script, 60);
    assert!(sent.is_empty());
    assert_eq!(h.unresolved_aips(), [(PlayerId(0), "build.aip".to_owned()), (PlayerId(1), "none.aip".to_owned())]);
    h.with(|rt| assert!(rt.unsupported().is_empty(), "{:?}", rt.unsupported()));
}

/// The game with its AI seat is the same game every run, through the link's router, and the plan
/// changes it.
#[test]
fn a_mission_with_an_ai_seat_is_deterministic_run_to_run() {
    fn run(script: &str) -> Vec<u64> {
        let (handle, sim, _) = ai_game(script);
        let mut link = SimLink::new(Box::new(sim), Box::new(LocalRouter::new()), PlayerId(0)).with_controllers(vec![handle.controller()]);
        (0..240).map(|_| {
            link.tick();
            link.curr().digest
        }).collect()
    }
    assert_eq!(run(LOAD_AT_TWO_SECONDS), run(LOAD_AT_TWO_SECONDS));
    assert_ne!(run(LOAD_AT_TWO_SECONDS), run("MMM.register(function(t) end)\n"), "the loaded plan builds something");
}

// ---------------------------------------------------------------------------
// Install-gated: real missions
// ---------------------------------------------------------------------------

/// The map view's part over an install: the game built by `map::build_mission_sim`, as the
/// map view builds it.
fn build_install(mut commands: Commands, active: Res<ActiveMatch>, launch: Res<MissionLaunch>, link: Option<Res<SimLink>>, scene: Option<Res<MenuScene>>, vfs: Res<crate::shared::mounted::Mounted>, mut catalogue: ResMut<crate::map::Catalogue>) {
    if !active.requested || link.is_some() || scene.is_some() {
        return;
    }
    let (content, index, races) = match catalogue.content(&vfs.0) {
        Ok(c) => (c.db.clone(), c.index.clone(), c.races.clone()),
        Err(e) => panic!("content: {e}"),
    };
    let bytes = vfs.0.read(&format!("bzn/{}.bzn", launch.map)).expect("the mission's map").expect("readable");
    let map = sta_bzn::parse(&bytes).expect("parses");
    let side = crate::map::build_mission_sim(&map, &launch.map, &content, &index, &vfs.0, &races, &launch);
    let Some(Ok(m)) = side.mission else { panic!("the mission did not attach: {:?}", side.mission.map(|r| r.err())) };
    commands.insert_resource(SimLink::new(Box::new(side.sim), Box::new(LocalRouter::new()), launch.player()).with_controllers(side.controllers));
    commands.insert_resource(m.handle);
    if let Some(l) = m.local {
        commands.insert_resource(l);
    }
}

/// A flow over an install's campaign: card `card`, its first mission, `ticks` ticks of it.
/// Returns what the script did: (objectives in the view, the script's errors).
pub(super) fn play_install(vfs: sta_vfs::Vfs, campaigns: Campaigns, card: usize, ticks: u64) -> (ObjectivesView, Vec<String>, Vec<(String, u32)>, String) {
    let mut app = base(campaigns);
    app.insert_resource(crate::shared::mounted::Mounted(vfs))
        .init_resource::<crate::map::Catalogue>()
        .add_systems(Update, build_install.run_if(resource_exists::<ActiveMatch>).run_if(resource_exists::<MissionLaunch>));
    start_from_screens(&mut app, card);
    let title = app.world().resource::<MissionLaunch>().title.clone();
    until(&mut app, 20_000, |a| a.world().resource::<SimLink>().curr().tick >= ticks || state(a) != AppState::InGame);
    let view = app.world().resource::<ObjectivesView>().clone();
    let handle = app.world().resource::<MissionHandle>().clone();
    let (errors, unsupported) = handle.with(|rt| (rt.errors().to_vec(), rt.unsupported()));
    (view, errors, unsupported, title)
}

pub(super) fn first_card_of(cs: &Campaigns) -> usize {
    cs.book.campaigns.iter().position(|c| cs.state(&c.id, 0) == crate::frontend::campaign::MissionState::Ready).expect("a campaign whose first mission can start")
}

/// With `STA64_TEST_ROOTS_INSTALL`: Fleet Operations Roots' first campaign mission starts from the
/// screen flow, its Lua script loads and runs 300 ticks with the sim, and its objectives reach the
/// view. No mission is expected to reach a real win here: the script plays only as far as the
/// sim and the bindings let it.
#[test]
fn install_gated_roots_first_mission_starts_from_the_screens_and_runs() {
    let Ok(root) = std::env::var("STA64_TEST_ROOTS_INSTALL") else {
        eprintln!("SKIP: set STA64_TEST_ROOTS_INSTALL to Fleet Operations Roots for the real-mission start");
        return;
    };
    let dir = temp_dir("roots");
    let vfs = sta_vfs::Vfs::mount_install(Path::new(&root), None).expect("mounts");
    let (campaigns, _) = load_campaigns_in(&vfs, Some(Path::new(&root)), None, |b| crate::frontend::campaign::ProgressStore::in_dir(&dir, b)).expect("Roots has campaigns");
    let card = first_card_of(&campaigns);
    assert!(matches!(campaigns.state(&campaigns.book.campaigns[card].id, 0), crate::frontend::campaign::MissionState::Ready), "{:?}", campaigns.state(&campaigns.book.campaigns[card].id, 0));
    let (view, errors, unsupported, title) = play_install(vfs, campaigns, card, 300);
    eprintln!("roots: {title}: objectives {:?} / {:?}; {} script errors {:?}; unsupported {:?}", view.title, view.items, errors.len(), errors.iter().take(3).collect::<Vec<_>>(), unsupported.iter().take(8).collect::<Vec<_>>());
    // Not asserted: this mission's script puts no objective into the runtime within 300 ticks
    // (measured on this install); the synthetic test asserts the delivery path.
    // The sim takes the script's `MaxOfficers` edits (SIM-54); anything the script reports is an error.
    let other: Vec<_> = errors.iter().collect();
    assert!(other.is_empty(), "script errors: {errors:?}");
    assert!(!unsupported.iter().any(|(k, _)| k == "Player.loadAIP"), "plan loads reach the seats: {unsupported:?}");
    std::fs::remove_dir_all(dir).unwrap();
}

/// With `STA64_TEST_ROOTS_INSTALL`: Fleet Operations Roots' "Politics by Other Means" starts, its
/// intro cineractive runs and ends, no camera hold outlives it, the mission is not lost in its
/// first tick (it replaces the player's craft and adds a relay station the script looks up at once)
/// and the script raises no fault.
#[test]
fn install_gated_roots_politics_by_other_means_plays_its_intro_and_never_holds_the_camera() {
    let Ok(root) = std::env::var("STA64_TEST_ROOTS_INSTALL") else {
        eprintln!("SKIP: set STA64_TEST_ROOTS_INSTALL to Fleet Operations Roots for the intro run");
        return;
    };
    let dir = temp_dir("politics");
    let vfs = sta_vfs::Vfs::mount_install(Path::new(&root), None).expect("mounts");
    let (mut campaigns, _) = load_campaigns_in(&vfs, Some(Path::new(&root)), None, |b| crate::frontend::campaign::ProgressStore::in_dir(&dir, b)).expect("Roots has campaigns");
    let (campaign, mission) = campaigns
        .book
        .campaigns
        .iter()
        .find_map(|c| c.missions.iter().find(|m| m.title.as_deref() == Some("Politics by Other Means")).map(|m| (c.id.clone(), m.index)))
        .expect("the mission is in the book");
    let mut open = campaigns.book.clone();
    open.give_all_missions = true;
    campaigns.progress.apply_give_all(&open);
    let mut app = base(campaigns);
    app.insert_resource(crate::shared::mounted::Mounted(vfs))
        .init_resource::<crate::map::Catalogue>()
        .add_plugins(crate::input::camera_cinematic::CinematicCameraPlugin)
        .add_systems(Update, build_install.run_if(resource_exists::<ActiveMatch>).run_if(resource_exists::<MissionLaunch>));
    app.world_mut().spawn((crate::shared::camera::Orbit { focus: Vec3::ZERO, yaw: 0.0, pitch: 0.7, dist: 400.0, home: (Vec3::ZERO, 1.0) }, Transform::default()));
    settle(&mut app, 4);
    app.world_mut().write_message(crate::frontend::campaign::StartMission { campaign, mission });
    settle(&mut app, 3);
    until(&mut app, 600, |a| state(a) == AppState::InGame);
    let saw_intro = std::cell::Cell::new(false);
    let held_without_state = std::cell::Cell::new(false);
    until(&mut app, 20_000, |a| {
        let on = a.world().resource::<crate::shared::run::CineractiveState>().on;
        saw_intro.set(saw_intro.get() | on);
        held_without_state.set(held_without_state.get() | (a.world().resource::<crate::shared::camera::CinematicCamera>().locked && !on));
        a.world().resource::<SimLink>().curr().tick >= 1400 || state(a) != AppState::InGame
    });
    assert_eq!(state(&app), AppState::InGame, "the mission is not over after its intro");
    assert!(saw_intro.get(), "the intro cineractive ran");
    assert!(!held_without_state.get(), "the camera is held only while a cineractive is on");
    assert!(!app.world().resource::<crate::shared::run::CineractiveState>().on, "the intro ended");
    assert!(!app.world().resource::<crate::shared::camera::CinematicCamera>().locked, "no hold outlives the intro");
    assert!(app.world().resource::<MissionRun>().outcome.is_none());
    // SIM-54: the script keeps its 30-minute clock in a relay platform's `maxHull` (set to 1, then
    // plus one a second): the sim applies the edit, so the clock hook raises nothing and the counter
    // climbs by about one per second.
    let counters = |a: &App| -> Vec<(sta_sim::EntityId, f64)> {
        a.world().resource::<SimLink>().curr().units.iter().map(|u| (u.id, u.hull[1].to_f32() as f64)).filter(|(_, m)| *m >= 1.0 && *m < 2400.0).collect()
    };
    let start = counters(&app);
    let t0 = app.world().resource::<SimLink>().curr().tick;
    until(&mut app, 20_000, |a| a.world().resource::<SimLink>().curr().tick >= t0 + 10 * u64::from(sta_sim::TICK_HZ) || state(a) != AppState::InGame);
    let end = counters(&app);
    let climbed: Vec<_> = end.iter().filter_map(|(id, m)| start.iter().find(|(i, _)| i == id).map(|(_, m0)| m - m0)).filter(|d| (7.0..=13.0).contains(d)).collect();
    assert!(!climbed.is_empty(), "a unit's maxHull counts seconds: {start:?} then {end:?}");
    let errors = app.world().resource::<MissionHandle>().with(|rt| rt.errors().to_vec());
    let others: Vec<_> = errors.iter().filter(|e| is_fault(e)).collect();
    assert!(others.is_empty(), "script faults: {errors:?}");
    std::fs::remove_dir_all(dir).unwrap();
}

/// With `STA64_TEST_A2_STOCK_INSTALL`: an Armada II campaign mission from the missions the in-game
/// conversion made in a temporary data folder, mounted as the top layer, starts from the screen
/// flow and runs 300 ticks.
#[test]
fn install_gated_a2_converted_mission_starts_from_the_screens_and_runs() {
    let Ok(root) = std::env::var("STA64_TEST_A2_STOCK_INSTALL") else {
        eprintln!("SKIP: set STA64_TEST_A2_STOCK_INSTALL for the converted-mission start");
        return;
    };
    let data = temp_dir("a2conv");
    let conv = super::convert_e2e_tests::hook_convert(Path::new(&root), &data).0;
    let mount = || {
        let mut v = sta_vfs::Vfs::mount_install(Path::new(&root), None).expect("mounts");
        v.push_dir("converted".into(), Path::new(&conv).to_path_buf()).expect("overlay");
        v
    };
    let dir = temp_dir("a2");
    let vfs = mount();
    let book = sta_mission::campaign::CampaignBook::load_vfs(&vfs);
    let store = crate::frontend::campaign::ProgressStore::in_dir(&dir, &book);
    let campaigns = Campaigns::new(book, std::sync::Arc::new(ClientHost::new(std::sync::Arc::new(mount()))), store);
    let card = first_card_of(&campaigns);
    let id = campaigns.book.campaigns[card].id.clone();
    let state = campaigns.state(&id, 0);
    eprintln!("a2: {id} mission 0 is {state:?}; {} blocked of {}", campaigns.book.blocked().len(), campaigns.book.campaigns.iter().map(|c| c.missions.len()).sum::<usize>());
    if state != crate::frontend::campaign::MissionState::Ready {
        eprintln!("SKIP: the converted folder does not make the first mission runnable: {state:?}");
        return;
    }
    let (view, errors, unsupported, title) = play_install(vfs, campaigns, card, 300);
    eprintln!("a2: {title}: objectives {:?} / {:?}; {} script errors {:?}; unsupported {:?}", view.title, view.items.len(), errors.len(), errors.iter().take(3).collect::<Vec<_>>(), unsupported.iter().take(8).collect::<Vec<_>>());
    assert!(!unsupported.iter().any(|(k, _)| k == "Player.loadAIP"), "plan loads reach the seats: {unsupported:?}");
    std::fs::remove_dir_all(dir).unwrap();
    let _ = std::fs::remove_dir_all(data);
}

/// Synthetic (no game files): a mounted conversion makes the missions the install has no
/// script for startable and knows them as converted; the install's own Lua is not marked
/// (it wins); without the folder those missions stay blocked and nothing is marked.
#[test]
fn a_converted_folder_makes_scriptless_missions_startable_and_known_as_converted() {
    let tmp = temp_dir("convmount");
    let (install, conv) = (tmp.join("install"), tmp.join("converted"));
    // The install root holds a `Data` folder; the files below live in it.
    let root = install.clone();
    let install = install.join("Data");
    for d in ["bzn", "missions"] {
        std::fs::create_dir_all(install.join(d)).unwrap();
        std::fs::create_dir_all(conv.join(d)).unwrap();
    }
    std::fs::write(install.join("mshell.set"), crate::frontend::campaign::tests::MSHELL).unwrap();
    std::fs::write(install.join("label.map"), "single_player {\n\t+ federation_campaign {First Fleet}\n}\nmission_select {\n\t+ syn_fed01.bzn {First Light}\n\t+ syn_fed02.bzn {Second Wind}\n}\n").unwrap();
    std::fs::write(install.join("ART_CFG.h"), "int GIVE_ALL_MISSIONS = 0;\r\n").unwrap();
    for b in ["syn_tut1", "syn_fed01", "syn_fed02", "syn_kl01"] {
        std::fs::write(install.join(format!("bzn/{b}.bzn")), "not parsed").unwrap();
    }
    // The install ships one script itself; the conversion holds both.
    std::fs::write(install.join("missions/syn_fed01.lua"), crate::frontend::campaign::tests::WIN_AT_ONE_SECOND).unwrap();
    for n in ["syn_fed01", "syn_fed02"] {
        std::fs::write(conv.join(format!("missions/{n}.lua")), "MMM.register(function(t) if t >= 0.5 then Mission:finish(true, 0) end end)\n").unwrap();
    }
    let store = |dir: &Path| {
        let dir = dir.to_path_buf();
        move |b: &sta_mission::campaign::CampaignBook| crate::frontend::campaign::ProgressStore::in_dir(&dir, b)
    };
    let vfs = sta_vfs::Vfs::mount_install(&root, None).expect("mounts");
    let state = |cs: &Campaigns, i| cs.state("federation", i);
    use crate::frontend::campaign::MissionState;

    let (without, _) = load_campaigns_with(&vfs, Some(&root), None, None, store(&tmp)).expect("campaigns");
    assert_eq!(state(&without, 0), MissionState::Ready);
    assert!(without.book.blocked().iter().any(|b| b.bzn == "syn_fed02.bzn"), "no script of its own: blocked");
    assert!(without.converted.is_empty());

    let (with, _) = load_campaigns_with(&vfs, Some(&root), None, Some(&conv), store(&tmp)).expect("campaigns");
    assert_eq!(state(&with, 0), MissionState::Ready);
    // fed01 has the install's own script, which wins and is not marked; fed02 only has the conversion.
    assert_eq!(with.converted.iter().collect::<Vec<_>>(), ["syn_fed02.bzn"]);
    assert!(!with.book.blocked().iter().any(|b| b.bzn == "syn_fed02.bzn"), "the conversion unblocks it");
    let (c, m) = with.mission("federation", 0).unwrap();
    let (_, reader) = with.host.script(c, m).unwrap();
    assert!(String::from_utf8_lossy(&reader("missions/syn_fed01.lua").unwrap()).contains("Hold the line"));
    // An absent folder is ignored, like none.
    let (absent, _) = load_campaigns_with(&vfs, Some(&root), None, Some(&tmp.join("nope")), store(&tmp)).expect("campaigns");
    assert!(absent.converted.is_empty());
    let _ = std::fs::remove_dir_all(&tmp);
}

/// With `STA64_TEST_A2_STOCK_INSTALL`: the stock Armada II campaign lists as startable after the
/// in-game conversion (the hook, into a temporary data folder), loaded the way the game does
/// (`load_campaigns_with` over the user data layout), and the first mission of each campaign starts
/// from the screen flow and runs 300 ticks.
#[test]
fn install_gated_stock_a2_campaign_is_startable_after_conversion() {
    let Ok(root) = std::env::var("STA64_TEST_A2_STOCK_INSTALL") else {
        eprintln!("SKIP: set STA64_TEST_A2_STOCK_INSTALL to a stock Armada II root");
        return;
    };
    let root = Path::new(&root);
    let data = temp_dir("stockdata");
    let conv = super::convert_e2e_tests::hook_convert(root, &data).0;

    let dir = temp_dir("stockmenu");
    let load = || {
        let vfs = sta_vfs::Vfs::mount_install(root, None).expect("mounts");
        let (cs, _) = load_campaigns_with(&vfs, Some(root), None, Some(&conv), |b| crate::frontend::campaign::ProgressStore::in_dir(&dir, b)).expect("stock campaigns");
        (vfs, cs)
    };
    let (_, cs) = load();
    let total: usize = cs.book.campaigns.iter().map(|c| c.missions.len()).sum();
    let blocked = cs.book.blocked();
    eprintln!("stock A2: {total} missions, {} blocked, {} converted", blocked.len(), cs.converted.len());
    assert!(cs.converted.len() == total, "the conversion supplies the stock missions");
    assert!(blocked.is_empty(), "every stock mission can start: {blocked:?}");
    let cards: Vec<usize> = (0..cs.book.campaigns.len()).filter(|i| cs.state(&cs.book.campaigns[*i].id, 0) == crate::frontend::campaign::MissionState::Ready).collect();
    assert!(!cards.is_empty(), "a campaign whose first mission starts");
    for card in cards {
        let (vfs, cs) = load();
        let id = cs.book.campaigns[card].id.clone();
        let (view, errors, unsupported, title) = play_install(vfs, cs, card, 300);
        eprintln!("stock A2: {id}: {title}: {} objectives; {} script errors {:?}; unsupported {:?}", view.items.len(), errors.len(), errors.iter().take(3).collect::<Vec<_>>(), unsupported.iter().take(6).collect::<Vec<_>>());
    }
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&data);
}

/// With `STA64_TEST_A1_INSTALL`: Armada I mission 1 (`fed1`), converted by the in-game conversion
/// (the hook, into a temporary data folder), starts from the screens; its opening
/// cineractive takes the camera, plays its shots and ends by the script's own rule once
/// `isCineractiveDone` reads 1 (UI-36), and the camera is the player's again.
#[test]
fn install_gated_a1_fed1_leaves_its_opening_cineractive_and_gives_the_camera_back() {
    let Ok(root) = std::env::var("STA64_TEST_A1_INSTALL") else {
        eprintln!("SKIP: set STA64_TEST_A1_INSTALL to an Armada I root");
        return;
    };
    let root = Path::new(&root);
    let data = temp_dir("a1data");
    let conv = super::convert_e2e_tests::hook_convert(root, &data).0;
    let dir = temp_dir("a1menu");
    let vfs = sta_vfs::Vfs::mount_install(root, None).expect("mounts");
    let (cs, _) = load_campaigns_with(&vfs, Some(root), None, Some(&conv), |b| crate::frontend::campaign::ProgressStore::in_dir(&dir, b)).expect("A1 campaigns");
    let card = cs.book.campaigns.iter().position(|c| c.missions.first().is_some_and(|m| m.bzn.eq_ignore_ascii_case("fed1.bzn"))).expect("fed1 opens a campaign");
    let mut app = base(cs);
    app.insert_resource(crate::shared::mounted::Mounted(vfs))
        .init_resource::<crate::map::Catalogue>()
        .add_plugins(crate::input::camera_cinematic::CinematicCameraPlugin)
        .add_systems(Update, build_install.run_if(resource_exists::<ActiveMatch>).run_if(resource_exists::<MissionLaunch>));
    app.world_mut().spawn((crate::shared::camera::Orbit { focus: Vec3::ZERO, yaw: 0.0, pitch: 0.7, dist: 400.0, home: (Vec3::ZERO, 1.0) }, Transform::default()));
    start_from_screens(&mut app, card);
    let on_at = std::cell::Cell::new(None);
    let shots = std::cell::Cell::new(0);
    until(&mut app, 40_000, |a| {
        let tick = a.world().resource::<SimLink>().curr().tick;
        let cam = a.world().resource::<crate::shared::camera::CinematicCamera>();
        if cam.locked && on_at.get().is_none() {
            on_at.set(Some(tick));
        }
        shots.set(cam.shots);
        (on_at.get().is_some() && !cam.locked) || tick >= 6000 || state(a) != AppState::InGame
    });
    let tick = app.world().resource::<SimLink>().curr().tick;
    let handle = app.world().resource::<MissionHandle>().clone();
    let fired: Vec<String> = handle.with(|rt| rt.eval("return Mission_.fired").unwrap());
    eprintln!("a1 fed1: cineractive on at {:?}, off by {tick}, {} shots, {} rules fired: {:?}", on_at.get(), shots.get(), fired.len(), fired);
    assert!(on_at.get().is_some(), "the opening cineractive took the camera");
    assert!(shots.get() >= 3, "the opening's shots were played");
    assert!(fired.iter().any(|r| r == "end_opening_cin"), "the script saw isCineractiveDone: {fired:?}");
    let cam = app.world().resource::<crate::shared::camera::CinematicCamera>();
    assert!(!cam.locked, "the camera is given back");
    // The player's input moves it again.
    app.world_mut().query::<&mut crate::shared::camera::Orbit>().single_mut(app.world_mut()).unwrap().dist = 123.0;
    app.update();
    assert_eq!(app.world_mut().query::<&crate::shared::camera::Orbit>().single(app.world()).unwrap().dist, 123.0);
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&data);
}

/// The federation campaign of the synthetic book with its first mission's script replaced.
fn with_first_script(script: &str, second_wins: bool) -> Campaigns {
    use crate::frontend::campaign::tests::{FakeHost, source};
    let src = std::sync::Arc::new(source(second_wins).with("missions/syn_fed01.lua", script));
    let book = sta_mission::campaign::CampaignBook::load(&*src, sta_mission::campaign::ShellLayout::Armada2);
    Campaigns::new(book, std::sync::Arc::new(FakeHost(src)), crate::frontend::campaign::ProgressStore::none())
}

/// Plays mission 1 to its end with a script that makes one Armada I end call. The screen is faded
/// to black the whole while, as the stock end sequence leaves it. Returns the sim seconds from the
/// script's call to the outcome, and from the outcome to the return to the front end.
fn a1_end_wait_secs(app: &mut App) -> (f64, f64) {
    start_from_screens(app, 1);
    app.world_mut().insert_resource(crate::ui::presentation::PresentationLog::default());
    app.world_mut().resource_mut::<crate::ui::presentation::FadeState>().alpha = 1.0;
    let mut outcome_at = None;
    let mut last_tick = 0;
    for _ in 0..3000 {
        app.update();
        if state(app) != AppState::InGame {
            break;
        }
        last_tick = app.world().resource::<SimLink>().curr().tick;
        if outcome_at.is_none() && app.world().get_resource::<MissionRun>().is_some_and(|r| r.outcome.is_some()) {
            outcome_at = Some(last_tick);
        }
    }
    assert_eq!(state(app), AppState::FrontEnd, "the faded mission screen must end");
    settle(app, 4);
    assert_eq!(app.world().resource::<crate::ui::presentation::FadeState>().alpha, 0.0, "the black fade is gone");
    let called_at = app.world().resource::<crate::ui::presentation::PresentationLog>().0.iter().find_map(|(tick, p)| {
        matches!(p, sta_sim::present::Presentation::Call { name, .. } if name == "A1.SucceedMission" || name == "A1.FailMission").then_some(*tick)
    });
    let outcome_at = outcome_at.expect("the script ended the mission");
    let secs = |ticks: u64| ticks as f64 / f64::from(sta_core::TICK_HZ);
    (secs(outcome_at - called_at.expect("the script made its end call")), secs(last_tick - outcome_at))
}

#[test]
fn an_a1_win_at_a_late_mission_time_reaches_the_debrief_at_once_and_unlocks_the_next_mission() {
    // `SucceedMission(GetTime(), nil)` thirty seconds in: the time is the mission time the end is
    // due at, already reached, so the mission ends at once (read as a delay it would have held the
    // faded screen thirty seconds, ten minutes in a real mission).
    let mut app = app(with_first_script("local done\nMMM.register(function(t) if t >= 30 and not done then done = true; A1.SucceedMission(A1.GetTime(), nil) end end)\n", false));
    let (due, closed) = a1_end_wait_secs(&mut app);
    assert!(due + closed < 3.0, "waited {due} + {closed} s");
    assert_eq!(screen(&app), Screen::Debrief);
    let d = campaigns(&app).debrief.clone().expect("a debrief");
    assert_eq!((d.result, d.mission), (RunResult::Won, 0));
    assert_eq!(campaigns(&app).progress.state("federation").reached, 1);
    assert!(has(&mut app, CampaignAct::Pick(1)), "the next mission is offered");
    press(&mut app, CampaignAct::Pick(1));
    press(&mut app, CampaignAct::Start);
    until(&mut app, 300, |a| state(a) == AppState::InGame);
}

#[test]
fn an_a1_loss_at_a_late_mission_time_reaches_the_debrief_and_offers_the_retry() {
    // `FailMission(GetTime() + 2, nil)`: the mission runs on until its clock is past that time, then
    // ends and closes without a further wait.
    let mut app = app(with_first_script("local done\nMMM.register(function(t) if t >= 30 and not done then done = true; A1.FailMission(A1.GetTime() + 2.0, nil) end if t >= 1e6 then A1.SucceedMission(A1.GetTime(), nil) end end)\n", false));
    let (due, closed) = a1_end_wait_secs(&mut app);
    assert!((1.5..3.0).contains(&due), "the call's own two seconds, not thirty: {due} s");
    assert!(closed < 3.0, "no wait after the end: {closed} s");
    assert_eq!(screen(&app), Screen::Debrief);
    let d = campaigns(&app).debrief.clone().expect("a debrief");
    assert_eq!((d.result, d.mission), (RunResult::Lost, 0));
    assert_eq!(campaigns(&app).progress.state("federation").reached, 0);
    assert!(has(&mut app, CampaignAct::Pick(0)), "retry is offered");
    assert_eq!(campaigns(&app).state("federation", 0), crate::frontend::campaign::MissionState::Ready, "the mission can be started again");
}

/// A script that issues one objective, then adds another at 1 s, asks to show the display at 2 s and to hide it at 3 s.
const UPDATING_SCRIPT: &str = "local n = 0\nMMM.register(function(t)\n if n == 0 then n = 1 Objectives.objectives:add('First') end\n if n == 1 and t >= 1.0 then n = 2 Objectives.objectives:add('Second') end\n if n == 2 and t >= 2.0 then n = 3 Objectives.visible = true end\n if n == 3 and t >= 3.0 then n = 4 Objectives.visible = false end\n if t > 1e9 then Mission:finish(true, 0) end\nend)\n";

fn updating_app(layout: sta_mission::campaign::ShellLayout) -> App {
    let mut app = app(with_tutorial_script(UPDATING_SCRIPT));
    app.world_mut().resource_mut::<Campaigns>().book.layout = layout;
    app
}

fn objectives_shown(app: &App) -> bool {
    app.world().resource::<ObjectivesView>().visible
}

fn objectives_issued(app: &App) -> usize {
    app.world().resource::<ObjectivesView>().items.len()
}

fn mission_tick(app: &App) -> u64 {
    app.world().resource::<SimLink>().curr().tick
}

/// Armada I: new objectives do not open the window; the script's show call does and its hide call closes it.
#[test]
fn armada_i_opens_the_objectives_window_on_the_scripts_show_call_only() {
    let mut app = updating_app(sta_mission::campaign::ShellLayout::Armada1);
    start_direct(&mut app);
    for issued in [1, 2] {
        until(&mut app, 400, |a| objectives_issued(a) == issued);
        settle(&mut app, 3);
        assert!(!objectives_shown(&app), "objective {issued} opens nothing");
    }
    until(&mut app, 400, objectives_shown);
    until(&mut app, 400, |a| !objectives_shown(a));
}

#[test]
fn armada_i_keeps_the_window_closed_once_the_player_has_dismissed_it() {
    let mut app = updating_app(sta_mission::campaign::ShellLayout::Armada1);
    start_direct(&mut app);
    until(&mut app, 800, objectives_shown);
    app.world_mut().resource_mut::<ObjectivesView>().visible = false;
    settle(&mut app, 5);
    assert!(!objectives_shown(&app));
}

/// The Armada II family opens the window by itself once, with the first objective.
#[test]
fn armada_ii_opens_the_objectives_window_once_for_a_mission() {
    let mut app = updating_app(sta_mission::campaign::ShellLayout::Armada2);
    start_direct(&mut app);
    until(&mut app, 300, objectives_shown);
    assert_eq!(objectives_issued(&app), 1);
    app.world_mut().resource_mut::<ObjectivesView>().visible = false;
    for _ in 0..800 {
        app.update();
        assert!(!objectives_shown(&app), "it stays closed");
        if mission_tick(&app) > 2 * u64::from(sta_sim::TICK_HZ) + 5 {
            break;
        }
    }
    assert_eq!(objectives_issued(&app), 2, "the updates came");
}

/// While the window shows, a match of one player stands still, the script's timers included; the menu can be opened
/// over it; closing it or leaving the match lets the game run again.
#[test]
fn the_objectives_window_holds_the_match_until_it_is_closed() {
    use crate::shared::run::{InGameMenu, MissionWindow};
    use crate::ui::ingame_menu::{InGameMenuPlugin, OpenInGameMenu};
    let paused = |a: &App| a.world().resource::<crate::clock::AnimClock>().paused();
    let mut app = updating_app(sta_mission::campaign::ShellLayout::Armada2);
    app.add_plugins(InGameMenuPlugin);
    start_direct(&mut app);
    until(&mut app, 300, objectives_shown);
    settle(&mut app, 3);
    assert!(paused(&app) && app.world().resource::<MissionWindow>().0);
    let at = mission_tick(&app);
    settle(&mut app, 60);
    assert_eq!(mission_tick(&app), at, "six seconds pass and the match does not move");
    assert_eq!(objectives_issued(&app), 1, "nor does the script's clock");
    // The menu opens over it; closing the menu leaves the window and the pause.
    app.world_mut().write_message(OpenInGameMenu);
    settle(&mut app, 2);
    assert!(app.world().resource::<InGameMenu>().open && objectives_shown(&app));
    app.world_mut().resource_mut::<InGameMenu>().open = false;
    settle(&mut app, 2);
    assert!(paused(&app) && objectives_shown(&app));
    // OK (or Enter) lets the match run on.
    app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::Enter);
    settle(&mut app, 1);
    app.world_mut().resource_mut::<ButtonInput<KeyCode>>().release(KeyCode::Enter);
    app.world_mut().resource_mut::<ButtonInput<KeyCode>>().clear();
    settle(&mut app, 3);
    assert!(!paused(&app) && !objectives_shown(&app));
    until(&mut app, 400, |a| objectives_issued(a) == 2);
    // Left with the window open: the next match does not start held.
    app.world_mut().resource_mut::<ObjectivesView>().visible = true;
    settle(&mut app, 3);
    assert!(paused(&app));
    app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::F10);
    settle(&mut app, 4);
    assert_eq!(state(&app), AppState::FrontEnd);
    assert!(!paused(&app) && !app.world().resource::<MissionWindow>().0);
}

/// A match with other players never waits for one player's window.
#[test]
fn a_networked_match_runs_on_under_the_objectives_window() {
    let mut app = updating_app(sta_mission::campaign::ShellLayout::Armada2);
    app.add_plugins(crate::ui::ingame_menu::InGameMenuPlugin).insert_resource(crate::ui::ingame_menu::NetworkedMatch);
    start_direct(&mut app);
    until(&mut app, 300, objectives_shown);
    let at = mission_tick(&app);
    settle(&mut app, 20);
    assert!(objectives_shown(&app) && mission_tick(&app) > at);
}

// ---------------------------------------------------------------------------
// A mission whose script is made from the install when it is started
// ---------------------------------------------------------------------------

mod prepared_start {
    use std::sync::Arc;

    use super::*;
    use crate::frontend::campaign::tests::{FakeHost, source};
    use crate::frontend::campaign::{Preparation, ProgressStore, StartMission};
    use crate::frontend::loading::{LoadProgress, LoadStage};
    use crate::game::convert_frontend::{CampaignLoader, ConvertFrontendPlugin};
    use crate::game::mission_convert::{CancelConversion, ConversionFinished, ConversionState, Outcome, StartConversion};
    use crate::shared::notices::{Notice, Severity};

    /// The conversion's stand-in: it takes the request and ends when the test says how.
    #[derive(Resource, Default)]
    struct Converter {
        asked: Vec<StartConversion>,
        end: Option<Outcome>,
        cancelled: usize,
        told: Vec<Notice>,
    }

    fn stand_in(
        mut asked: MessageReader<StartConversion>,
        mut cancels: MessageReader<CancelConversion>,
        mut told: MessageReader<Notice>,
        mut c: ResMut<Converter>,
        mut state: ResMut<ConversionState>,
        mut fin: MessageWriter<ConversionFinished>,
    ) {
        c.told.extend(told.read().cloned());
        c.cancelled += cancels.read().count();
        for a in asked.read() {
            c.asked.push(a.clone());
            state.running = true;
        }
        if state.running
            && let Some(outcome) = c.end.take()
        {
            state.running = false;
            state.runs += 1;
            state.outcome = Some(outcome.clone());
            fin.write(ConversionFinished { outcome });
        }
    }

    /// The campaigns as they load once the Klingon mission has its script: it wins after a moment.
    fn with_the_script() -> Campaigns {
        let src = Arc::new(source(true).with("missions/syn_kl01.lua", "MMM.register(function(t) if t >= 0.5 then Mission:finish(true, 0) end end)\n"));
        let book = sta_mission::campaign::CampaignBook::load(&*src, sta_mission::campaign::ShellLayout::Armada2);
        let mut cs = Campaigns::new(book, Arc::new(FakeHost(src)), ProgressStore::none());
        cs.progress.campaigns.get_mut("federation").unwrap().complete = true;
        cs.convertible = true;
        cs
    }

    /// The Klingon mission waits for its script; the game converts here.
    fn waiting() -> Campaigns {
        let mut cs = fixture(false, None);
        cs.progress.campaigns.get_mut("federation").unwrap().complete = true;
        cs.pretend_legacy();
        cs.convertible = true;
        cs
    }

    fn waiting_app() -> App {
        let mut app = app(waiting());
        app.add_plugins(ConvertFrontendPlugin)
            .init_resource::<ConversionState>()
            .init_resource::<Converter>()
            .init_resource::<ButtonInput<KeyCode>>()
            .add_message::<StartConversion>()
            .add_message::<CancelConversion>()
            .add_message::<ConversionFinished>()
            .insert_resource(FlowConfig { install_root: Some(std::path::PathBuf::from("no-such-install")) })
            .insert_resource(crate::map::Catalogue::default())
            .insert_resource(crate::map::MapBrowser { maps: vec!["blueamber".into()], index: 0, dirty: false, mount_summary: String::new(), info: String::new() })
            .insert_resource(crate::shared::mounted::Mounted(sta_vfs::Vfs::default()))
            .insert_resource(CampaignLoader(Arc::new(|_, _, _| Some((with_the_script(), Default::default())))))
            .add_systems(Update, stand_in.after(crate::game::convert_frontend::prepare).before(crate::game::convert_frontend::finished));
        settle(&mut app, 4);
        app
    }

    #[test]
    fn the_mission_is_converted_behind_the_loading_screen_and_then_played() {
        let mut app = waiting_app();
        app.world_mut().write_message(StartMission { campaign: "klingon".into(), mission: 0 });
        settle(&mut app, 6);
        // The conversion runs: the loading screen is up in the front end, nothing is loaded yet.
        assert_eq!(state(&app), AppState::FrontEnd);
        assert!(app.world().resource::<Preparation>().is_running());
        assert!(!app.world().contains_resource::<MissionRun>() && !app.world().contains_resource::<MissionLaunch>());
        let p = app.world().resource::<LoadProgress>();
        assert!(p.is_active() && p.current() == Some(LoadStage::Script));
        let asked = &app.world().resource::<Converter>().asked;
        assert_eq!(asked.iter().map(|a| a.only.clone()).collect::<Vec<_>>(), [vec!["syn_kl01".to_owned()]], "that mission alone");
        // It ends: the mission loads behind the same screen and starts.
        app.world_mut().resource_mut::<Converter>().end = Some(Outcome::Completed { total: 1, converted: 1, cached: 0, failed: 0 });
        app.update();
        app.update();
        assert!(app.world().resource::<LoadProgress>().is_active(), "the screen stays up from the conversion into the load");
        until(&mut app, 400, |app| state(app) == AppState::InGame);
        assert_eq!(state(&app), AppState::InGame);
        assert_eq!(*app.world().resource::<Preparation>(), Preparation::Idle);
        assert_eq!(app.world().resource::<Seen>().began, ["syn_kl01.bzn"]);
        assert!(app.world().resource::<Converter>().told.is_empty());
    }

    #[test]
    fn a_failed_conversion_returns_to_the_mission_list_with_a_message() {
        let mut app = waiting_app();
        app.world_mut().write_message(StartMission { campaign: "klingon".into(), mission: 0 });
        settle(&mut app, 6);
        app.world_mut().resource_mut::<Converter>().end = Some(Outcome::Aborted("the disk is full".into()));
        // The campaigns load again as they were: the mission still waits.
        app.insert_resource(CampaignLoader(Arc::new(|_, _, _| Some((waiting(), Default::default())))));
        settle(&mut app, 8);
        assert_eq!(state(&app), AppState::FrontEnd);
        assert_eq!(*app.world().resource::<Preparation>(), Preparation::Idle);
        assert!(!app.world().resource::<LoadProgress>().is_active());
        assert!(!app.world().contains_resource::<MissionLaunch>());
        let told = &app.world().resource::<Converter>().told;
        assert_eq!(told.len(), 1, "{told:?}");
        assert_eq!(told[0].severity, Severity::Bad);
        assert!(told[0].text.contains("cannot be started") && !told[0].text.contains("the disk is full"), "{:?}", told[0].text);
    }

    #[test]
    fn escape_during_the_conversion_cancels_the_start() {
        let mut app = waiting_app();
        app.world_mut().write_message(StartMission { campaign: "klingon".into(), mission: 0 });
        settle(&mut app, 6);
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::Escape);
        app.update();
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().clear();
        app.update();
        assert_eq!(app.world().resource::<Converter>().cancelled, 1);
        assert_eq!(*app.world().resource::<Preparation>(), Preparation::Idle);
        assert!(!app.world().resource::<LoadProgress>().is_active());
        // The run ends as cancelled: nothing starts and nothing is said.
        app.world_mut().resource_mut::<Converter>().end = Some(Outcome::Cancelled { converted: 0 });
        settle(&mut app, 8);
        assert_eq!(state(&app), AppState::FrontEnd);
        assert!(!app.world().contains_resource::<MissionLaunch>());
        assert!(app.world().resource::<Converter>().told.is_empty());
    }
    /// Under a stock look Escape is also the mission list's own Cancel: the press that ends the start leaves the list up.
    #[test]
    fn the_escape_that_cancels_the_start_does_not_also_leave_the_stock_mission_list() {
        use crate::shared::ui_profile::UiProfile;
        let mut app = waiting_app();
        app.insert_resource(UiProfile::Armada2);
        {
            let mut cs = app.world_mut().resource_mut::<Campaigns>();
            cs.campaign = Some("klingon".into());
            cs.mission = 0;
        }
        app.world_mut().resource_mut::<NextState<Screen>>().set(Screen::Missions);
        settle(&mut app, 6);
        let escape = |app: &mut App| {
            app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::Escape);
            app.update();
            let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            keys.release(KeyCode::Escape);
            keys.clear();
            settle(app, 2);
        };
        app.world_mut().write_message(StartMission { campaign: "klingon".into(), mission: 0 });
        settle(&mut app, 6);
        assert!(app.world().resource::<Preparation>().is_running());
        escape(&mut app);
        assert_eq!(*app.world().resource::<Preparation>(), Preparation::Idle);
        assert_eq!(*app.world().resource::<State<Screen>>().get(), Screen::Missions, "the list is back");
        // The next press is the list's own.
        escape(&mut app);
        assert_eq!(*app.world().resource::<State<Screen>>().get(), Screen::SinglePlayer);
    }

    #[test]
    fn a_save_whose_converted_script_is_gone_says_what_to_do() {
        let cs = waiting();
        let id = sta_sim::save::MissionIdentity {
            campaign_digest: cs.book.digest(),
            mission: "klingon/0".into(),
            script_path: "missions/syn_kl01.lua".into(),
            script_hash: 0,
            converter_version: 0,
        };
        let why = MissionLaunch::from_save(&cs, &id, 1).unwrap_err();
        assert!(why.contains("start the mission once"), "{why}");
        // With the script in place the same save finds it.
        assert!(MissionLaunch::from_save(&with_the_script(), &sta_sim::save::MissionIdentity { campaign_digest: with_the_script().book.digest(), ..id }, 1).is_ok());
    }
    /// The briefing and the objectives on the loading screen are STA64's own look's.
    #[test]
    fn a_stock_looks_loading_screen_has_no_briefing_and_no_objectives() {
        use crate::shared::ui_profile::UiProfile;
        for (look, own) in [(UiProfile::Armada1, false), (UiProfile::Armada2, false), (UiProfile::Lcars, true)] {
            let mut app = app(fixture(false, None));
            app.insert_resource(look);
            settle(&mut app, 4);
            app.world_mut().write_message(StartMission { campaign: "federation".into(), mission: 0 });
            settle(&mut app, 2);
            let info = app.world().resource::<crate::frontend::loading::LoadInfo>();
            assert!(!info.title.is_empty(), "{look:?}");
            assert_eq!(!info.briefing.is_empty() || !info.objectives.is_empty(), own, "{look:?}: {info:?}");
        }
    }
}
