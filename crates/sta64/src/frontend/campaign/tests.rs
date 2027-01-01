//! Windowless tests of the campaign screens (UI-25): the layout in every window shape and UI
//! scale, the card, list, briefing and debrief behaviour on a synthetic install, and progress
//! that survives a restart. The synthetic install ([`fixture`]) is shared with the mission
//! host's tests (`game::mission_tests`).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use bevy::state::app::StatesPlugin;
use bevy::window::{PrimaryWindow, WindowResolution};
use sta_mission::campaign::{Campaign, CampaignBook, CampaignMission, MemSource, MissionHost, ScriptReader, ShellLayout, Transition, resolved_script};
use sta_sim::setup::GameSetup;

use super::layout::{self, CSlot, region};
use super::*;
use crate::app::{AppState, configure_sets};
use crate::frontend::screens::stock::layout::{fit_box, region as stock_region, Slot};
use crate::frontend::screens::{ScreenData, ScreensConfig, ScreensPlugin};
use crate::ui::theme::click;

pub(crate) const MSHELL: &str = "syn_tut1.bzn\r\n-\r\nsyn_fed01.bzn\r\nsyn_fed02.bzn\r\n-\r\nsyn_kl01.bzn\r\n-\r\n-\r\n";

const LABELS: &str = "single_player {\n\t+ federation_incomplete\t{Finish the first fleet}\n\t+ klingon_incomplete {Finish the first fleet}\n\t+ tutorials {Drills}\n\t+ federation_campaign {First Fleet}\n\t+ klingon_campaign {Second Fleet}\n}\nmission_select {\n\t+ syn_tut1.bzn\t{Warm Up}\n\t+ syn_fed01.bzn\t{First Light}\n\t+ syn_fed02.bzn\t{Second Wind}\n\t+ syn_kl01.bzn\t{Unfinished}\n}\n";

const OBJECTIVES: &str = "First Light\r\nThe synthetic fleet gathers.\r\n*  Survive one second\r\n*  Win\r\n";

/// A script that wins after a second of game time, with one objective it completes.
pub(crate) const WIN_AT_ONE_SECOND: &str = r#"
Objectives:load("SynF1_Objectives.txt")
Objectives.objectives:add('Hold the line')
MMM.register(function(t)
  if t >= 4 then
    Objectives.objectives[1].state = true
    Mission:finish(true, 0)
  end
end)
"#;

pub(crate) const LOSE_AT_HALF_SECOND: &str = "MMM.register(function(t) if t >= 0.5 then Mission:finish(false, 0) end end)\n";

/// Files of a synthetic install: tutorials (1 mission), federation (2), klingon (1 that has
/// no win event, so it is blocked) and an empty borg slot. `second_wins`: whether the second
/// federation mission wins.
pub(crate) fn source(second_wins: bool) -> MemSource {
    MemSource::new()
        .with("mshell.set", MSHELL)
        .with("label.map", LABELS)
        .with("ART_CFG.h", "int GIVE_ALL_MISSIONS = 0;\r\n")
        .with("bzn/syn_tut1.bzn", "not parsed")
        .with("bzn/syn_fed01.bzn", "not parsed")
        .with("bzn/syn_fed02.bzn", "not parsed")
        .with("bzn/syn_kl01.bzn", "not parsed")
        .with("missions/syn_tut1.lua", "MMM.register(function(t) if t >= 0.2 then Mission:finish(true, 0) end end)\n")
        .with("missions/syn_fed01.lua", WIN_AT_ONE_SECOND)
        .with("missions/syn_fed02.lua", if second_wins { "MMM.register(function(t) if t >= 0.5 then Mission:finish(true, 0) end end)\n" } else { LOSE_AT_HALF_SECOND })
        .with("missions/syn_kl01.lua", "-- nothing ends this mission\n")
        .with("objectives/SynF1_Objectives.txt", OBJECTIVES)
}

/// Scripts from a [`MemSource`]; the game is built by whoever hosts the test.
pub(crate) struct FakeHost(pub Arc<MemSource>);

impl MissionHost for FakeHost {
    fn game_setup(&self, _: &Campaign, _: &CampaignMission, _: u64) -> Result<GameSetup, String> {
        Err("the test's map builder makes the game".into())
    }

    fn script(&self, _: &Campaign, m: &CampaignMission) -> Result<(String, ScriptReader), String> {
        use sta_mission::campaign::CampaignSource;
        let src = self.0.clone();
        resolved_script(m, Arc::new(move |p| src.read(p)))
    }
}

/// The synthetic install's campaigns, with progress kept in `dir` (`None`: not saved).
pub(crate) fn fixture(second_wins: bool, dir: Option<&Path>) -> Campaigns {
    let src = Arc::new(source(second_wins));
    let book = CampaignBook::load(&*src, ShellLayout::Armada2);
    assert!(book.warnings.is_empty(), "{:?}", book.warnings);
    let store = dir.map_or_else(ProgressStore::none, |d| ProgressStore::in_dir(d, &book));
    Campaigns::new(book, Arc::new(FakeHost(src)), store)
}

/// A fresh directory under the system temp dir (removed by the caller).
pub(crate) fn temp_dir(tag: &str) -> PathBuf {
    let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let dir = std::env::temp_dir().join(format!("sta64-campaign-{tag}-{}-{nonce}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

// ---------------------------------------------------------------------------
// The model
// ---------------------------------------------------------------------------

#[test]
fn locked_unlocked_and_blocked_follow_the_book_and_the_progress() {
    let cs = fixture(false, None);
    // Federation: the first mission is open, the second not reached; Klingon is locked.
    assert_eq!(cs.state("federation", 0), MissionState::Ready);
    assert_eq!(cs.state("federation", 1), MissionState::Locked);
    assert_eq!(cs.state("klingon", 0), MissionState::Locked);
    assert!(cs.is_open("federation") && !cs.is_open("klingon") && !cs.is_open("borg"));
    // The Klingon mission has no win event: once reached it is blocked, with the reason.
    let mut cs = fixture(false, None);
    cs.progress.campaigns.get_mut("federation").unwrap().complete = true;
    match cs.state("klingon", 0) {
        MissionState::Blocked(why) => assert!(why.contains("no win event") || why.contains("Mission"), "{why}"),
        other => panic!("{other:?}"),
    }
    // Cards: the slot order of the shell, the locked text while locked.
    let fresh = fixture(false, None);
    assert_eq!(fresh.card_text(fresh.card(1).unwrap()), "First Fleet");
    assert_eq!(fresh.card_text(fresh.card(2).unwrap()), "Finish the first fleet");
}

#[test]
fn a_win_unlocks_the_next_mission_a_loss_does_not() {
    let mut cs = fixture(false, None);
    let d = cs.finish("federation", 0, RunResult::Won).unwrap().clone();
    assert_eq!(d.transition, Transition::Next { campaign: "federation".into(), mission: 1 });
    assert_eq!(cs.state("federation", 1), MissionState::Ready);
    assert_eq!(cs.mission, 1, "the list opens on the next mission");
    let before = cs.progress.clone();
    for r in [RunResult::Lost, RunResult::Abandoned] {
        let d = cs.finish("federation", 1, r).unwrap().clone();
        assert!(matches!(d.transition, Transition::Lost { .. }));
        assert_eq!(cs.progress, before, "a loss changes nothing");
    }
    assert!(!cs.is_open("klingon"));
    let d = cs.finish("federation", 1, RunResult::Won).unwrap().clone();
    assert_eq!(d.transition, Transition::CampaignComplete { campaign: "federation".into(), unlocked: vec!["klingon".into()] });
    assert!(cs.is_open("klingon"));
}

#[test]
fn progress_is_saved_after_a_result_and_read_back_by_a_new_state() {
    let dir = temp_dir("restart");
    let mut cs = fixture(true, Some(&dir));
    assert_eq!(cs.progress.state("federation").reached, 0);
    cs.finish("federation", 0, RunResult::Won);
    let path = cs.store.path().unwrap().to_owned();
    assert!(path.is_file(), "{path:?}");
    assert!(std::fs::read_to_string(&path).unwrap().starts_with("sta64-campaign-progress 1\n"));
    // A restart: the state is built again from the same store.
    let again = fixture(true, Some(&dir));
    assert_eq!(again.progress, cs.progress);
    assert_eq!(again.state("federation", 1), MissionState::Ready);
    assert!(again.load_warning.is_none());
    // Saved progress for another book is refused, not applied.
    std::fs::write(&path, "sta64-campaign-progress 1\nbook 0000000000000001\nend\n").unwrap();
    let refused = fixture(true, Some(&dir));
    assert!(refused.load_warning.is_some());
    assert_eq!(refused.progress.state("federation").reached, 0);
    // A file that cannot be written is reported on the debrief.
    let mut cs = fixture(true, Some(&dir.join("blocked/deeper")));
    std::fs::write(dir.join("blocked"), "a file where the directory should be").unwrap();
    let d = cs.finish("federation", 0, RunResult::Won).unwrap();
    assert!(d.save_error.is_some());
    std::fs::remove_dir_all(dir).unwrap();
}

// ---------------------------------------------------------------------------
// The screens
// ---------------------------------------------------------------------------

fn app_with(campaigns: Campaigns, window: Option<(u32, u32)>, scale: f32) -> App {
    app_prepared(campaigns, window, scale, |_| {})
}

/// [`app_with`], with `prep` run on the app before the screens are added (a mount, say).
fn app_prepared(campaigns: Campaigns, window: Option<(u32, u32)>, scale: f32, prep: impl FnOnce(&mut App)) -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, StatesPlugin));
    configure_sets(&mut app);
    app.add_plugins(crate::ui::profile::UiProfilePlugin);
    prep(&mut app);
    app.insert_resource(ScreenData::fake())
        .insert_resource(UiScale(scale))
        .insert_resource(ScreensConfig { own_camera: false, fit_scale: false, start: Screen::Main, ..default() })
        .insert_resource(campaigns)
        .init_resource::<crate::media::campaign::MissionMovieLog>()
        .add_plugins(ScreensPlugin);
    if let Some((w, h)) = window {
        app.world_mut().spawn((Window { resolution: WindowResolution::new(w, h), ..default() }, PrimaryWindow));
    }
    app.world_mut().resource_mut::<NextState<AppState>>().set(AppState::FrontEnd);
    settle(&mut app);
    app
}

fn settle(app: &mut App) {
    for _ in 0..4 {
        app.update();
    }
}

fn go(app: &mut App, s: Screen) {
    app.world_mut().resource_mut::<NextState<Screen>>().set(s);
    settle(app);
}

fn screen(app: &App) -> Screen {
    *app.world().resource::<State<Screen>>().get()
}

fn act(app: &mut App, want: CampaignAct) -> Entity {
    app.world_mut().query::<(Entity, &CampaignAct)>().iter(app.world()).find(|(_, a)| **a == want).unwrap_or_else(|| panic!("no {want:?}")).0
}

fn press(app: &mut App, want: CampaignAct) {
    let e = act(app, want);
    click(app.world_mut(), e);
    settle(app);
}

/// The Klingon mission waits for a conversion, as the book records it: a legacy DLL only.
fn legacy_kl01(cs: &mut Campaigns) {
    cs.pretend_legacy();
    for c in &mut cs.book.campaigns {
        for m in &mut c.missions {
            if m.bzn == "syn_kl01.bzn" {
                m.script = MissionScript::LegacyDll { files: vec!["syn_kl01R.drl".into()] };
            }
        }
    }
}

/// Every text the screen shows.
fn screen_texts(app: &mut App) -> Vec<String> {
    app.world_mut().query::<&crate::render::sprite_font::SpriteText>().iter(app.world()).map(|t| t.text.clone()).collect()
}

fn has(app: &mut App, want: CampaignAct) -> bool {
    app.world_mut().query::<&CampaignAct>().iter(app.world()).any(|a| *a == want)
}

fn node_rect(app: &App, e: Entity) -> Rect {
    let n = app.world().get::<Node>(e).unwrap();
    let px = |v: Val| match v {
        Val::Px(p) => p,
        other => panic!("not px: {other:?}"),
    };
    Rect::new(px(n.left), px(n.top), px(n.left) + px(n.width), px(n.top) + px(n.height))
}

fn overlap(a: Rect, b: Rect) -> bool {
    a.min.x < b.max.x - 0.01 && b.min.x < a.max.x - 0.01 && a.min.y < b.max.y - 0.01 && b.min.y < a.max.y - 0.01
}

/// A debrief as a won, non-final mission leaves it (all six controls).
fn won_first(cs: &mut Campaigns) {
    cs.finish("federation", 0, RunResult::Won);
}

/// Windows: 21:9 (3440x1440), 16:9, 16:10 and 4:3, at the UI scales in use.
const WINDOWS: [(&str, u32, u32); 4] = [("21:9", 3440, 1440), ("16:9", 1920, 1080), ("16:10", 1920, 1200), ("4:3", 1600, 1200)];
const SCALES: [f32; 3] = [1.0, 1.25, 1.333];

fn check_layout(screen: Screen) {
    check_layout_with(screen, &[], &|_| {}, &|_| {});
}

/// [`check_layout`] for a screen that also carries `extra` slots: `prep_cs` and `prep_app` set the
/// campaigns and the app up (the conversion's state, say) before the screen is shown.
fn check_layout_with(screen: Screen, extra: &[CSlot], prep_cs: &dyn Fn(&mut Campaigns), prep_app: &dyn Fn(&mut App)) {
    let slots: Vec<CSlot> = layout::slots_of(screen).iter().chain(extra).copied().collect();
    for (name, w, h) in WINDOWS {
        for scale in SCALES {
            let mut cs = fixture(true, None);
            won_first(&mut cs);
            cs.campaign = Some("federation".into());
            cs.mission = 1;
            prep_cs(&mut cs);
            let mut app = app_with(cs, Some((w, h)), scale);
            prep_app(&mut app);
            go(&mut app, screen);
            let ctx = format!("{screen:?} {name} x{scale}");
            let avail = Vec2::new(w as f32 / scale, h as f32 / scale);
            let b = fit_box(avail);
            assert_eq!(app.world().resource::<crate::ui::shell_layout::StockBox>().0, b, "{ctx}");
            let all: Vec<(CSlot, Entity)> = app.world_mut().query::<(Entity, &CPlaced)>().iter(app.world()).map(|(e, p)| (p.0, e)).collect();
            for slot in &slots {
                assert!(all.iter().any(|(s, _)| s == slot), "{ctx}: no {slot:?}");
            }
            assert_eq!(all.len(), slots.len(), "{ctx}: controls outside the layout");
            let mut rects = Vec::new();
            for (slot, e) in &all {
                let r = node_rect(&app, *e);
                let want = region(*slot).px(b);
                for (got, exp) in [(r.min.x, want.min.x), (r.min.y, want.min.y), (r.max.x, want.max.x), (r.max.y, want.max.y)] {
                    assert!((got - exp).abs() < 0.01, "{ctx}: {slot:?} {r:?} is not its region {want:?}");
                }
                assert!(r.min.x >= 0.0 && r.min.y >= 0.0 && r.max.x <= b.x + 0.01 && r.max.y <= b.y + 0.01, "{ctx}: {slot:?} leaves the box");
                if let Some(kid) = app.world().get::<Children>(*e).and_then(|k| k.first().copied())
                    && let Some(n) = app.world().get::<Node>(kid)
                {
                    if let Val::Px(kh) = n.height {
                        assert!(kh <= r.height() + 0.5, "{ctx}: {slot:?} widget {kh}px high in a {}px region", r.height());
                    }
                    if let Val::Px(kw) = n.width {
                        assert!(kw <= r.width() + 0.5, "{ctx}: {slot:?} widget {kw}px wide in a {}px region", r.width());
                    }
                }
                rects.push((*slot, r));
            }
            for (i, (sa, ra)) in rects.iter().enumerate() {
                for (sb, rb) in &rects[i + 1..] {
                    assert!(!overlap(*ra, *rb), "{ctx}: {sa:?} overlaps {sb:?}");
                }
            }
        }
    }
}

#[test]
fn mission_list_layout_in_every_window_and_scale() {
    check_layout(Screen::Missions);
}

#[test]
fn briefing_layout_in_every_window_and_scale() {
    check_layout(Screen::Briefing);
}

#[test]
fn debrief_layout_in_every_window_and_scale() {
    check_layout(Screen::Debrief);
}

#[test]
fn single_player_cards_keep_their_regions_with_campaigns_installed() {
    for (name, w, h) in WINDOWS {
        for scale in SCALES {
            let mut app = app_with(fixture(false, None), Some((w, h)), scale);
            go(&mut app, Screen::SinglePlayer);
            let b = fit_box(Vec2::new(w as f32 / scale, h as f32 / scale));
            for i in 0..4 {
                let e = app.world_mut().query::<(Entity, &crate::frontend::screens::stock::Placed)>().iter(app.world()).find(|(_, p)| p.0 == Slot::Card(i)).map(|(e, _)| e).unwrap_or_else(|| panic!("{name} x{scale}: no card {i}"));
                let want = stock_region(Slot::Card(i)).px(b);
                let got = node_rect(&app, e);
                assert!((got.min - want.min).length() < 0.01 && (got.max - want.max).length() < 0.01, "{name} x{scale}: card {i}");
            }
        }
    }
}

#[test]
fn a_five_campaign_shell_stacks_its_cards_inside_the_box() {
    for i in 0..5 {
        let r = layout::card_region(i, 5).rect();
        assert!(r.min.y >= 0.0 && r.max.y <= 560.0 && r.min.x >= 0.0 && r.max.x <= 800.0);
        if i > 0 {
            assert!(!overlap(r, layout::card_region(i - 1, 5).rect()));
        }
    }
    // Armada II's four are the single player screen's own.
    for i in 0..4 {
        assert_eq!(layout::card_region(i, 4), stock_region(Slot::Card(i)));
    }
}

#[test]
fn campaign_regions_are_graded_and_only_the_cards_are_measured() {
    use crate::frontend::screens::stock::layout::Grade;
    for slot in [CSlot::ListRows, CSlot::ListDetails, CSlot::BriefText, CSlot::DebText, CSlot::ListPlay, CSlot::DebRetry] {
        assert_eq!(region(slot).grade, Grade::Arranged, "{slot:?}");
    }
    assert_eq!(layout::card_region(0, 4).grade, Grade::Measured);
}

/// What the screens sent.
#[derive(Resource, Default)]
struct Seen(Vec<StartMission>);

fn record(mut seen: ResMut<Seen>, mut a: MessageReader<StartMission>) {
    seen.0.extend(a.read().cloned());
}

fn pick_row(app: &mut App, i: usize) {
    let row = app.world_mut().query::<(Entity, &crate::ui::theme::ListItem)>().iter(app.world()).find(|(_, r)| r.0 == i).map(|(e, _)| e).unwrap_or_else(|| panic!("no row {i}"));
    click(app.world_mut(), row);
    settle(app);
}

#[test]
fn the_flow_from_the_card_to_the_start_request() {
    let mut app = app_with(fixture(false, None), None, 1.0);
    app.init_resource::<Seen>().add_systems(Last, record);
    go(&mut app, Screen::SinglePlayer);
    // Tutorials and Federation are open; Klingon and Borg are not (their cards are off).
    assert!(has(&mut app, CampaignAct::Card(0)) && has(&mut app, CampaignAct::Card(1)));
    assert!(!has(&mut app, CampaignAct::Card(2)) && !has(&mut app, CampaignAct::Card(3)));
    press(&mut app, CampaignAct::Card(1));
    assert_eq!(screen(&app), Screen::Missions);
    assert_eq!(app.world().resource::<Campaigns>().campaign.as_deref(), Some("federation"));
    // The second mission is not reached: it can be looked at, not opened.
    pick_row(&mut app, 1);
    assert_eq!(app.world().resource::<Campaigns>().mission, 1);
    assert!(!has(&mut app, CampaignAct::ToBriefing));
    pick_row(&mut app, 0);
    press(&mut app, CampaignAct::ToBriefing);
    assert_eq!(screen(&app), Screen::Briefing);
    // A bridge scene is playing: Start waits for it.
    let busy = crate::media::campaign::MissionMovieLog {
        mission: Some("syn_fed01".into()),
        movies: vec![crate::media::campaign::LoggedMovie { id: crate::shared::movies::MovieId(1), name: "intro.bik".into(), listed: false, outcome: None }],
    };
    *app.world_mut().resource_mut::<crate::media::campaign::MissionMovieLog>() = busy;
    settle(&mut app);
    assert!(!has(&mut app, CampaignAct::Start), "Start waits for the bridge scene");
    *app.world_mut().resource_mut::<crate::media::campaign::MissionMovieLog>() = default();
    settle(&mut app);
    press(&mut app, CampaignAct::Start);
    assert_eq!(app.world().resource::<Seen>().0, vec![StartMission { campaign: "federation".into(), mission: 0 }]);
    // Back to the list, back to Single Player.
    press(&mut app, CampaignAct::ToMissions);
    assert_eq!(screen(&app), Screen::Missions);
    press(&mut app, CampaignAct::ToSinglePlayer);
    assert_eq!(screen(&app), Screen::SinglePlayer);
}

#[test]
fn a_blocked_mission_shows_its_reason_and_cannot_be_started() {
    let mut cs = fixture(false, None);
    cs.progress.campaigns.get_mut("federation").unwrap().complete = true;
    let mut app = app_with(cs, None, 1.0);
    app.init_resource::<Seen>().add_systems(Last, record);
    go(&mut app, Screen::SinglePlayer);
    press(&mut app, CampaignAct::Card(2));
    assert_eq!(screen(&app), Screen::Missions);
    let reason = match app.world().resource::<Campaigns>().state("klingon", 0) {
        MissionState::Blocked(r) => r,
        other => panic!("{other:?}"),
    };
    // The reason is what the details block shows.
    let texts: Vec<String> = app.world_mut().query::<&crate::render::sprite_font::SpriteText>().iter(app.world()).map(|t| t.text.clone()).collect();
    assert!(texts.contains(&reason), "{reason:?} in {texts:?}");
    press(&mut app, CampaignAct::ToBriefing);
    assert_eq!(screen(&app), Screen::Briefing);
    assert!(!has(&mut app, CampaignAct::Start), "no Start for a blocked mission");
    // Even a request that gets past the screen is refused by the host's check.
    assert!(app.world().resource::<Seen>().0.is_empty());
}

#[test]
fn a_mission_waiting_for_a_conversion_offers_prepare_missions_and_a_converted_one_is_marked() {
    let mut cs = fixture(false, None);
    cs.progress.campaigns.get_mut("federation").unwrap().complete = true;
    for b in cs.blocked.iter_mut() {
        b.reason = "legacy DLL only (syn_kl01R.drl): needs a Lua conversion on LUA-05".into();
    }
    assert!(cs.awaits_conversion());
    // the base game of an install: the mission says what the button does, and there is a button;
    // no command to run by hand any more
    legacy_kl01(&mut cs);
    cs.convertible = true;
    let mut app = app_with(cs, None, 1.0);
    go(&mut app, Screen::SinglePlayer);
    press(&mut app, CampaignAct::Card(2));
    let shown = screen_texts(&mut app);
    assert!(shown.iter().any(|t| t == "Prepare missions converts it from your own game files."), "{shown:?}");
    assert!(!shown.iter().any(|t| t.contains("python3")), "{shown:?}");
    assert!(has(&mut app, CampaignAct::Convert(ConvertMode::Prepare)) && !has(&mut app, CampaignAct::Convert(ConvertMode::Again)) && !has(&mut app, CampaignAct::CancelConvert));
    // a mod is active (not convertible): neither the sentence nor the button
    let mut cs = fixture(false, None);
    cs.progress.campaigns.get_mut("federation").unwrap().complete = true;
    cs.pretend_legacy();
    let mut app = app_with(cs, None, 1.0);
    go(&mut app, Screen::SinglePlayer);
    press(&mut app, CampaignAct::Card(2));
    assert!(!screen_texts(&mut app).iter().any(|t| t.starts_with("Prepare missions")));
    assert!(!has(&mut app, CampaignAct::Convert(ConvertMode::Prepare)) && !has(&mut app, CampaignAct::Convert(ConvertMode::Again)));

    // A mounted conversion marks the missions whose script it holds, in the list and the details.
    let dir = temp_dir("converted");
    std::fs::create_dir_all(dir.join("missions")).unwrap();
    std::fs::write(dir.join("missions/syn_fed01.lua"), "-- converted\n").unwrap();
    let mut cs = fixture(true, None);
    cs.mark_converted(&dir, &Default::default());
    assert_eq!(cs.experimental.iter().collect::<Vec<_>>(), ["syn_fed01.bzn"]);
    let mut app = app_with(cs, None, 1.0);
    go(&mut app, Screen::SinglePlayer);
    press(&mut app, CampaignAct::Card(1));
    let texts: Vec<String> = app.world_mut().query::<&crate::render::sprite_font::SpriteText>().iter(app.world()).map(|t| t.text.clone()).collect();
    assert!(texts.iter().any(|t| t.contains("(experimental)")), "{texts:?}");
    assert!(texts.iter().any(|t| t.starts_with("Experimental: converted")), "{texts:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_debrief_offers_the_next_mission_or_a_retry() {
    let mut cs = fixture(true, None);
    cs.finish("federation", 0, RunResult::Won);
    let mut app = app_with(cs, None, 1.0);
    go(&mut app, Screen::Debrief);
    assert!(has(&mut app, CampaignAct::Pick(1)), "next mission");
    assert!(has(&mut app, CampaignAct::Pick(0)), "play again");
    press(&mut app, CampaignAct::Pick(1));
    assert_eq!(screen(&app), Screen::Briefing);
    assert_eq!(app.world().resource::<Campaigns>().mission, 1);

    let mut cs = fixture(true, None);
    cs.finish("federation", 0, RunResult::Won);
    cs.finish("federation", 1, RunResult::Lost);
    let mut app = app_with(cs, None, 1.0);
    go(&mut app, Screen::Debrief);
    assert!(has(&mut app, CampaignAct::Pick(1)), "retry the mission that was lost");
    assert!(!has(&mut app, CampaignAct::Pick(0)));

    let mut cs = fixture(true, None);
    cs.finish("federation", 0, RunResult::Won);
    cs.finish("federation", 1, RunResult::Won);
    let mut app = app_with(cs, None, 1.0);
    go(&mut app, Screen::Debrief);
    press(&mut app, CampaignAct::ToSinglePlayer);
    assert_eq!(screen(&app), Screen::SinglePlayer);
    assert!(has(&mut app, CampaignAct::Card(2)), "the Klingon card is open now");
}

#[test]
fn the_debrief_shows_why_a_mission_was_blocked() {
    let mut cs = fixture(true, None);
    cs.finish_blocked("federation", 1, RunResult::Abandoned, Some("NoSuchBinding".into()));
    let mut app = app_with(cs, None, 1.0);
    go(&mut app, Screen::Debrief);
    let texts: Vec<String> = app.world_mut().query::<&crate::render::sprite_font::SpriteText>().iter(app.world()).map(|t| t.text.clone()).collect();
    assert!(texts.iter().any(|t| t.contains("cannot be finished yet") && t.contains("NoSuchBinding")), "{texts:?}");
}

#[test]
fn the_briefing_shows_the_book_text() {
    let mut cs = fixture(false, None);
    cs.campaign = Some("federation".into());
    cs.mission = 0;
    let mut app = app_with(cs, None, 1.0);
    go(&mut app, Screen::Briefing);
    let texts: Vec<String> = app.world_mut().query::<&crate::render::sprite_font::SpriteText>().iter(app.world()).map(|t| t.text.clone()).collect();
    for want in ["First Light", "The synthetic fleet gathers.", "* Survive one second", "* Win"] {
        assert!(texts.iter().any(|t| t.to_lowercase().contains(&want.to_lowercase())), "{want:?} in {texts:?}");
    }
}

// ---------------------------------------------------------------------------
// The conversion on the mission list (LUA-15k)
// ---------------------------------------------------------------------------

use crate::game::mission_convert::{CancelConversion, ConversionState, Outcome, Refusal};

/// What the mission list's conversion controls sent.
#[derive(Resource, Default)]
struct Asked {
    convert: Vec<RequestConversion>,
    cancel: usize,
}

fn record_asks(mut asked: ResMut<Asked>, mut c: MessageReader<RequestConversion>, mut x: MessageReader<CancelConversion>) {
    asked.convert.extend(c.read().copied());
    asked.cancel += x.read().count();
}

/// The Klingon list (its one mission waits for a conversion), the way the base game shows it.
fn waiting_list() -> App {
    let mut cs = fixture(false, None);
    cs.progress.campaigns.get_mut("federation").unwrap().complete = true;
    legacy_kl01(&mut cs);
    cs.convertible = true;
    let mut app = app_with(cs, None, 1.0);
    app.init_resource::<Asked>().add_systems(Last, record_asks);
    go(&mut app, Screen::SinglePlayer);
    press(&mut app, CampaignAct::Card(2));
    app
}

#[test]
fn the_list_shows_the_progress_and_cancel_while_it_runs_and_the_buttons_send_their_requests() {
    let mut app = waiting_list();
    // nothing has run: Prepare missions; it asks for a run that may use the cache and the stamp
    assert!(has(&mut app, CampaignAct::Convert(ConvertMode::Prepare)) && !has(&mut app, CampaignAct::CancelConvert));
    press(&mut app, CampaignAct::Convert(ConvertMode::Prepare));
    assert_eq!(app.world().resource::<Asked>().convert, vec![RequestConversion { mode: ConvertMode::Prepare }]);
    // running: the progress counts the mission being converted, Cancel replaces the button
    app.insert_resource(ConversionState { running: true, total: 20, done: 6, runs: 1, ..default() });
    settle(&mut app);
    let shown = screen_texts(&mut app);
    assert!(shown.iter().any(|t| t == "Preparing missions 7 of 20"), "{shown:?}");
    assert!(has(&mut app, CampaignAct::CancelConvert) && !has(&mut app, CampaignAct::Convert(ConvertMode::Prepare)) && !has(&mut app, CampaignAct::Convert(ConvertMode::Again)));
    press(&mut app, CampaignAct::CancelConvert);
    assert_eq!(app.world().resource::<Asked>().cancel, 1);
    // cancelled with nothing converted: it says so, and the plain Prepare missions is still the offer
    // (a cancelled automatic run must not leave the forced one as the only button)
    *app.world_mut().resource_mut::<ConversionState>() = ConversionState { outcome: Some(Outcome::Cancelled { converted: 0 }), runs: 1, ..default() };
    settle(&mut app);
    assert!(screen_texts(&mut app).iter().any(|t| t == "Preparing the missions was cancelled."));
    assert!(has(&mut app, CampaignAct::Convert(ConvertMode::Prepare)) && !has(&mut app, CampaignAct::Convert(ConvertMode::Again)) && !has(&mut app, CampaignAct::CancelConvert));
    // a normal run that ended without more (or was skipped): Convert again, which only forces
    *app.world_mut().resource_mut::<ConversionState>() = ConversionState { outcome: Some(Outcome::Skipped), runs: 1, ..default() };
    settle(&mut app);
    assert!(has(&mut app, CampaignAct::Convert(ConvertMode::Again)) && !has(&mut app, CampaignAct::Convert(ConvertMode::Prepare)));
    assert!(!has(&mut app, CampaignAct::Convert(ConvertMode::ReplaceEdited)), "nothing is edited: nothing to replace");
    press(&mut app, CampaignAct::Convert(ConvertMode::Again));
    assert_eq!(app.world().resource::<Asked>().convert.last(), Some(&RequestConversion { mode: ConvertMode::Again }));
}

#[test]
fn replacing_what_the_player_edited_is_a_button_of_its_own() {
    use sta_mission_convert::output::OutDir;
    // the resolved folder: `OutDir` refuses a write when its folder no longer resolves to itself
    let dir = sta_mission_convert::paths::resolve(&temp_dir("replace-button")).unwrap();
    let mut out = OutDir::inspect(&dir, dir.clone(), false).unwrap();
    out.write("syn_fed01.lua", b"-- converted one\n").unwrap();
    out.write("syn_fed02.lua", b"-- converted two\n").unwrap();
    out.finish().unwrap();
    std::fs::write(dir.join("missions/syn_fed01.lua"), b"-- the player's own\n").unwrap();
    let mut cs = fixture(true, None);
    cs.mark_converted(&dir, &Default::default());
    cs.convertible = true;
    let mut app = app_with(cs, None, 1.0);
    app.init_resource::<Asked>().add_systems(Last, record_asks);
    go(&mut app, Screen::SinglePlayer);
    press(&mut app, CampaignAct::Card(1));
    // something is converted: Convert again (which keeps the edit), and the replacement beside it, named
    assert!(has(&mut app, CampaignAct::Convert(ConvertMode::Again)) && has(&mut app, CampaignAct::Convert(ConvertMode::ReplaceEdited)));
    assert!(screen_texts(&mut app).iter().any(|t| t.eq_ignore_ascii_case("Replace 1 edited script")));
    press(&mut app, CampaignAct::Convert(ConvertMode::Again));
    assert_eq!(app.world().resource::<Asked>().convert, vec![RequestConversion { mode: ConvertMode::Again }], "one click on Convert again asks to keep the edit");
    press(&mut app, CampaignAct::Convert(ConvertMode::ReplaceEdited));
    assert_eq!(app.world().resource::<Asked>().convert.last(), Some(&RequestConversion { mode: ConvertMode::ReplaceEdited }));
    // no replacement while the run goes
    app.insert_resource(ConversionState { running: true, total: 2, runs: 1, ..default() });
    settle(&mut app);
    assert!(!has(&mut app, CampaignAct::Convert(ConvertMode::ReplaceEdited)) && has(&mut app, CampaignAct::CancelConvert));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_button_and_the_sentence_of_a_waiting_mission_agree_with_a_converted_set_mounted() {
    // after a restart: part of the missions are converted, one still waits
    let mut cs = fixture(false, None);
    cs.progress.campaigns.get_mut("federation").unwrap().complete = true;
    cs.pretend_legacy();
    cs.convertible = true;
    cs.experimental.insert("syn_fed01.bzn".into());
    let mut app = app_with(cs, None, 1.0);
    for c in &mut app.world_mut().resource_mut::<Campaigns>().book.campaigns {
        for m in &mut c.missions {
            if m.bzn == "syn_kl01.bzn" {
                m.script = MissionScript::LegacyDll { files: vec!["syn_kl01R.drl".into()] };
            }
        }
    }
    go(&mut app, Screen::SinglePlayer);
    press(&mut app, CampaignAct::Card(2));
    assert!(has(&mut app, CampaignAct::Convert(ConvertMode::Again)) && !has(&mut app, CampaignAct::Convert(ConvertMode::Prepare)));
    let shown = screen_texts(&mut app);
    assert!(shown.iter().any(|t| t == "Convert again tries it once more from your own game files."), "{shown:?}");
    assert!(!shown.iter().any(|t| t.starts_with("Prepare missions converts")), "{shown:?}");
}

#[test]
fn how_a_run_ended_is_said_under_the_list_and_a_refusal_leaves_no_button() {
    let mut app = waiting_list();
    let end = |app: &mut App, outcome: Outcome| {
        *app.world_mut().resource_mut::<ConversionState>() = ConversionState { outcome: Some(outcome), runs: 1, ..default() };
        settle(app);
        screen_texts(app)
    };
    app.init_resource::<ConversionState>();
    let shown = end(&mut app, Outcome::Completed { total: 5, converted: 4, cached: 0, failed: 1 });
    assert!(shown.iter().any(|t| t == "4 missions ready (experimental); 1 could not be converted."), "{shown:?}");
    let shown = end(&mut app, Outcome::Aborted("no write permission".into()));
    assert!(shown.iter().any(|t| t == "Preparing the missions stopped: no write permission"), "{shown:?}");
    let shown = end(&mut app, Outcome::Busy);
    assert!(shown.iter().any(|t| t == "Another STA64 is preparing these missions."), "{shown:?}");
    // nothing to say for a skipped run
    let shown = end(&mut app, Outcome::Skipped);
    assert!(!shown.iter().any(|t| t.starts_with("Preparing the missions") || t.contains("missions ready")), "{shown:?}");
    assert!(has(&mut app, CampaignAct::Convert(ConvertMode::Again)));
    // a refusal the player cannot act on: the text and no button
    let shown = end(&mut app, Outcome::Refused(Refusal::Output("output folder x is inside the install".into())));
    assert!(shown.iter().any(|t| t.starts_with("The missions cannot be prepared: output folder x")), "{shown:?}");
    assert!(!has(&mut app, CampaignAct::Convert(ConvertMode::Again)) && !has(&mut app, CampaignAct::Convert(ConvertMode::Prepare)));
}

#[test]
fn a_failed_mission_shows_its_own_failure_where_the_blocked_reason_is() {
    let mut app = waiting_list();
    // the converter names the mission by its DLL: the book records the DLLs of the mission as data (the
    // blocked reason's wording is not read: it is set to something else here)
    for b in app.world_mut().resource_mut::<Campaigns>().blocked.iter_mut() {
        b.reason = "legacy DLL only: needs a Lua conversion".into();
    }
    for c in &mut app.world_mut().resource_mut::<Campaigns>().book.campaigns {
        for m in &mut c.missions {
            if m.bzn == "syn_kl01.bzn" {
                m.script = MissionScript::LegacyDll { files: vec!["odd_nameR.drl".into(), "odd_nameS.dsl".into()] };
            }
        }
    }
    app.insert_resource(ConversionState {
        failures: vec![("other".into(), "DecodeError: other".into()), ("odd_name".into(), "DecodeError: not a mission".into())],
        outcome: Some(Outcome::Completed { total: 2, converted: 0, cached: 0, failed: 2 }),
        runs: 1,
        ..default()
    });
    settle(&mut app);
    let shown = screen_texts(&mut app);
    assert!(shown.iter().any(|t| t == "The conversion of this mission failed: DecodeError: not a mission"), "{shown:?}");
    assert!(!shown.iter().any(|t| t.contains("DecodeError: other")), "another mission's failure is not shown here: {shown:?}");
    assert!(!shown.iter().any(|t| t.starts_with("Prepare missions converts")), "the failure replaces the offer: {shown:?}");
    // keyed by the map's name too
    app.world_mut().resource_mut::<ConversionState>().failures = vec![("syn_kl01".into(), "DecodeError: by the map".into())];
    settle(&mut app);
    assert!(screen_texts(&mut app).iter().any(|t| t == "The conversion of this mission failed: DecodeError: by the map"));
}

#[test]
fn a_script_the_player_edited_is_marked_and_kept_apart_from_the_others() {
    use sta_mission_convert::output::OutDir;
    // the resolved folder: `OutDir` refuses a write when its folder no longer resolves to itself
    let dir = sta_mission_convert::paths::resolve(&temp_dir("edited-marks")).unwrap();
    let mut out = OutDir::inspect(&dir, dir.clone(), false).unwrap();
    out.write("syn_fed01.lua", b"-- converted one\n").unwrap();
    out.write("syn_fed02.lua", b"-- converted two\n").unwrap();
    out.finish().unwrap();
    std::fs::write(dir.join("missions/syn_fed01.lua"), b"-- the player's own\n").unwrap();
    let mut cs = fixture(true, None);
    cs.mark_converted(&dir, &Default::default());
    assert_eq!(cs.experimental.iter().collect::<Vec<_>>(), ["syn_fed01.bzn", "syn_fed02.bzn"]);
    assert_eq!(cs.edited.iter().collect::<Vec<_>>(), ["syn_fed01.bzn"], "only the changed file is the player's");
    cs.convertible = true;
    let mut app = app_with(cs, None, 1.0);
    go(&mut app, Screen::SinglePlayer);
    press(&mut app, CampaignAct::Card(1));
    let shown = screen_texts(&mut app);
    assert!(shown.iter().any(|t| t.ends_with("First Light (edited)")), "{shown:?}");
    assert!(!shown.iter().any(|t| t.ends_with("Second Wind (edited)")), "{shown:?}");
    assert!(shown.iter().any(|t| t.starts_with("You edited this converted script")), "{shown:?}");
    assert!(!shown.iter().any(|t| t.starts_with("Experimental: converted")), "an edited script is not called a plain conversion: {shown:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_conversion_controls_keep_their_regions_in_every_window_and_scale() {
    // the status line, Cancel and the other controls: exact regions, none over another, all inside
    check_layout_with(
        Screen::Missions,
        &[CSlot::ListStatus, CSlot::ListConvert],
        &|cs| cs.convertible = true,
        &|app| {
            app.insert_resource(ConversionState { running: true, total: 20, done: 6, runs: 1, ..default() });
        },
    );
    // the replacement button beside Convert again
    check_layout_with(
        Screen::Missions,
        &[CSlot::ListConvert, CSlot::ListReplace],
        &|cs| {
            cs.convertible = true;
            cs.edited.insert("syn_fed01.bzn".into());
        },
        &|app| {
            app.insert_resource(ConversionState { outcome: Some(Outcome::Skipped), runs: 1, ..default() });
        },
    );
    // and a result with a long text stays in its region
    check_layout_with(
        Screen::Missions,
        &[CSlot::ListStatus, CSlot::ListConvert],
        &|cs| cs.convertible = true,
        &|app| {
            let why = "x".repeat(300);
            app.insert_resource(ConversionState { outcome: Some(Outcome::Aborted(why)), runs: 1, ..default() });
        },
    );
}

// ---------------------------------------------------------------------------
// Shell art (#931): authored pictures, generated here
// ---------------------------------------------------------------------------

use crate::frontend::shell_art::ShellBackdrop;
use crate::frontend::screens::stock::StockBoxNode;

/// The single-player picture's colour and the mission list's: authored, distinct from each other.
const SINGLE_RGB: [u8; 3] = [200, 30, 40];
const LIST_RGB: [u8; 3] = [20, 60, 210];

/// A 24-bit BMP of one colour (bottom-up rows, padded to four bytes), written here.
fn bmp_of(w: u32, h: u32, rgb: [u8; 3]) -> Vec<u8> {
    let row = (w * 3).div_ceil(4) * 4;
    let size = 54 + row * h;
    let mut out = Vec::new();
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&size.to_le_bytes());
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(&54u32.to_le_bytes());
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(w as i32).to_le_bytes());
    out.extend_from_slice(&(h as i32).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&24u16.to_le_bytes());
    out.extend_from_slice(&[0; 24]);
    for _ in 0..h {
        let mut line = Vec::new();
        for _ in 0..w {
            line.extend_from_slice(&[rgb[2], rgb[1], rgb[0]]);
        }
        line.resize(row as usize, 0);
        out.extend_from_slice(&line);
    }
    out
}

/// A folder with the shell pictures (the single-player one a PNG, the mission list's a BMP) and a
/// stock profile choice; `art`: whether it carries the pictures at all.
fn authored_mount(tag: &str, art: bool) -> PathBuf {
    authored_mount_for(tag, art, "armada2")
}

/// [`authored_mount`] with the profile the mount asks for.
fn authored_mount_for(tag: &str, art: bool, ui_profile: &str) -> PathBuf {
    let dir = temp_dir(tag);
    std::fs::write(dir.join("info.ini"), format!("[Mod]\nUiProfile={ui_profile}\n")).unwrap();
    if art {
        // The paths are the code's own constants, so the test cannot drift from them.
        let single = dir.join(format!("{}.png", crate::frontend::shell_art::STOCK_A2_SINGLE_PLAYER_PICTURE));
        let list = dir.join(format!("{}.bmp", crate::frontend::shell_art::STOCK_A2_MISSION_LIST_PICTURE));
        std::fs::create_dir_all(single.parent().unwrap()).unwrap();
        std::fs::create_dir_all(list.parent().unwrap()).unwrap();
        image::RgbaImage::from_pixel(8, 6, image::Rgba([SINGLE_RGB[0], SINGLE_RGB[1], SINGLE_RGB[2], 255])).save(single).unwrap();
        std::fs::write(list, bmp_of(8, 6, LIST_RGB)).unwrap();
    }
    dir
}

/// The app on a mount of `dir`; `lcars` asks for the widget theme whatever the mount says.
fn art_app(dir: &Path, lcars: bool, cs: Campaigns, window: (u32, u32)) -> App {
    let mut vfs = sta_vfs::Vfs::default();
    vfs.push_dir("authored".into(), dir.to_owned()).unwrap();
    let mut app = app_prepared(cs, Some(window), 1.0, |app| {
        app.add_plugins(bevy::asset::AssetPlugin::default()).init_asset::<Image>();
        app.insert_resource(crate::shared::mounted::Mounted(vfs)).insert_resource(crate::ui::profile::UiPreference { lcars });
    });
    settle(&mut app);
    app
}

fn backdrops(app: &mut App) -> Vec<(Screen, [u8; 3])> {
    let found: Vec<(Entity, Screen, Handle<Image>)> = app.world_mut().query::<(Entity, &ShellBackdrop, &ImageNode)>().iter(app.world()).map(|(e, b, n)| (e, b.0, n.image.clone())).collect();
    found
        .into_iter()
        .map(|(_, screen, h)| {
            let img = app.world().resource::<Assets<Image>>().get(&h).expect("the picture is loaded");
            let px = img.data.as_ref().expect("pixels")[..3].try_into().unwrap();
            (screen, px)
        })
        .collect()
}

#[test]
fn campaign_select_and_the_mission_list_draw_the_shell_picture_under_a_stock_profile_and_the_widget_theme_under_the_other_and_the_briefing_never() {
    let dir = authored_mount("shell-art", true);
    for (name, w, h) in [("4:3", 1600, 1200), ("16:9", 1920, 1080), ("21:9", 3440, 1440)] {
        for (screen, want) in [(Screen::SinglePlayer, SINGLE_RGB), (Screen::Missions, SINGLE_RGB)] {
            let mut cs = fixture(true, None);
            cs.campaign = Some("federation".into());
            let mut app = art_app(&dir, false, cs, (w, h));
            go(&mut app, screen);
            assert_eq!(backdrops(&mut app), vec![(screen, want)], "{name} {screen:?}: the shell picture, once");
            // It is the first child of the screen's box, fills it, and takes no click.
            let (b, kids) = {
                let mut q = app.world_mut().query_filtered::<(Entity, &Children), With<StockBoxNode>>();
                let (b, kids) = q.single(app.world()).unwrap();
                (b, kids.to_vec())
            };
            let first = kids[0];
            assert!(app.world().get::<ShellBackdrop>(first).is_some(), "{name} {screen:?}: under every control of the box ({b:?})");
            let node = app.world().get::<Node>(first).unwrap();
            let alpha = app.world().get::<ImageNode>(first).unwrap().color.alpha();
            // Both SinglePlayer and Missions draw the full-screen 4:3 Single Player backdrop
            // opaque behind the screen; Missions layers its opaque modal frame above it.
            assert_eq!(alpha, 1.0, "{name} {screen:?}");
            let b = app.world().get::<Node>(b).unwrap();
            let (Val::Px(bw), Val::Px(bh)) = (b.width, b.height) else { panic!("box size") };
            let (Val::Percent(pw), Val::Percent(ph)) = (node.width, node.height) else { panic!("fitted size") };
            let _ = (bw, bh, pw, ph);
            if screen == Screen::Missions {
                let mut mq = app.world_mut().query_filtered::<&ImageNode, With<crate::frontend::shell_art::MissionSelectBackdrop>>();
                let modal_img = mq.single(app.world()).expect("opaque MissionSelectBackdrop");
                let px: [u8; 3] = app.world().resource::<Assets<Image>>().get(&modal_img.image).unwrap().data.as_ref().unwrap()[..3].try_into().unwrap();
                assert_eq!(px, LIST_RGB, "{name} {screen:?}: modal panel carries MissionSelectBG");
                assert_eq!(modal_img.color.alpha(), 1.0, "{name} {screen:?}: modal panel is opaque");
            } else {
                let (w, h) = (pw, ph);
                assert!((w * bw / (h * bh) - 4.0 / 3.0).abs() < 0.01, "{name} {screen:?}: {w}% x {h}% of {bw}x{bh}");
                assert!(w <= 100.0 && h <= 100.0 && (w - 100.0).abs() < 0.01 || (h - 100.0).abs() < 0.01, "{name} {screen:?}: touches two sides");
                let bars = app.world_mut().query_filtered::<&BackgroundColor, With<crate::frontend::shell_art::ShellBackdropBars>>().iter(app.world()).map(|c| c.0).collect::<Vec<_>>();
                assert_eq!(bars, vec![Color::BLACK], "{name} {screen:?}");
            }
            assert!(app.world().get::<Pickable>(first).is_some_and(|p| !p.should_block_lower && !p.is_hoverable), "{name} {screen:?}: a click goes through");
            // The widget theme under the other profile: no picture.
            let mut cs = fixture(true, None);
            cs.campaign = Some("federation".into());
            let mut lcars = art_app(&dir, true, cs, (w, h));
            go(&mut lcars, screen);
            assert!(backdrops(&mut lcars).is_empty(), "{name} {screen:?}: the widget theme keeps its look");
        }
        // The other screens keep their recorded choice; the briefing is STA64's own screen and keeps it too.
        for other in [Screen::Main, Screen::Briefing, Screen::Debrief] {
            let mut cs = fixture(true, None);
            won_first(&mut cs);
            cs.campaign = Some("federation".into());
            let mut app = art_app(&dir, false, cs, (w, h));
            go(&mut app, other);
            assert!(backdrops(&mut app).is_empty(), "{name} {other:?}");
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn shell_art_keeps_authored_alpha_and_uses_the_buttons_for_the_current_screen() {
    use crate::frontend::screens::stock::{Placed, Slot};
    use crate::frontend::shell_art::{MAIN_PICTURE, SETUP_PICTURE};

    let dir = authored_mount("shell-hybrid", false);
    let put = |stem: &str, pixels: [[u8; 4]; 2]| {
        let path = dir.join(format!("{stem}.png"));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        image::RgbaImage::from_raw(2, 1, pixels.into_iter().flatten().collect()).unwrap().save(path).unwrap();
    };
    put(MAIN_PICTURE, [[30, 80, 180, 0], [30, 80, 180, 128]]);
    put(SETUP_PICTURE, [[70, 90, 140, 255]; 2]);
    put("bitmaps/sharedbuttons/button1", [[255, 0, 255, 255], [19, 24, 35, 255]]);
    put("bitmaps/sharedbuttons/button1_hoover", [[255, 0, 255, 255], [180, 80, 39, 255]]);
    put("bitmaps/sharedbuttons/largeright", [[255, 0, 255, 255], [45, 160, 77, 255]]);

    let mut app = art_app(&dir, false, fixture(true, None), (1920, 1080));
    let backdrop = {
        let mut q = app.world_mut().query_filtered::<&ImageNode, With<ShellBackdrop>>();
        q.single(app.world()).unwrap().clone()
    };
    let data = |app: &App, handle: &Handle<Image>| {
        app.world().resource::<Assets<Image>>().get(handle).unwrap().data.clone().unwrap()
    };
    assert_eq!(backdrop.color.alpha(), 1.0);
    assert_eq!(data(&app, &backdrop.image), [30, 80, 180, 0, 30, 80, 180, 128]);

    let main = {
        let mut q = app.world_mut().query::<(Entity, &Placed)>();
        q.iter(app.world()).find(|(_, p)| p.0 == Slot::MainInstantAction).unwrap().0
    };
    let handle = app.world().get::<ImageNode>(main).unwrap().image.clone();
    assert_eq!(data(&app, &handle), [0, 0, 0, 0, 19, 24, 35, 255]);
    app.world_mut().entity_mut(main).insert(crate::shared::widgets::WidgetState::Hovered);
    use bevy::ecs::system::RunSystemOnce;
    app.world_mut().run_system_once(crate::frontend::shell_art::paint_buttons).unwrap();
    let hovered = app.world().get::<ImageNode>(main).unwrap().image.clone();
    assert_eq!(data(&app, &hovered), [0, 0, 0, 0, 180, 80, 39, 255]);

    go(&mut app, Screen::Setup);
    assert_eq!(backdrops(&mut app), vec![(Screen::Setup, [70, 90, 140])]);
    let handle = {
        let mut q = app.world_mut().query::<(&Placed, &Children)>();
        let (_, children) = q.iter(app.world()).find(|(p, _)| p.0 == Slot::Launch).unwrap();
        app.world().get::<ImageNode>(children[0]).unwrap().image.clone()
    };
    assert_eq!(data(&app, &handle), [0, 0, 0, 0, 45, 160, 77, 255]);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn setup_and_options_layer_mounted_art_and_restore_the_fallback_when_it_is_missing() {
    use crate::frontend::screens::{Act, stock::Placed};
    use crate::ui::options::OptionsPage;
    use crate::frontend::shell_art::{ADVANCED_PICTURE, AdvancedBackdrop, SETUP_PICTURE};
    use crate::ui::shell_art::OPTIONS_PICTURE;
    use crate::ui::theme::{Dropdown, DropdownOption, DropdownPopup, kit_click};

    let dir = authored_mount("setup-options-art", false);
    let put_bmp = |stem: &str, pixels| {
        let path = dir.join(format!("{stem}.bmp"));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, pixels).unwrap();
    };
    // The magenta pixel is a cutout and the black panel pixel keeps its color.
    let mut setup = bmp_of(3, 1, [100, 80, 50]);
    setup[54..60].copy_from_slice(&[255, 0, 255, 0, 0, 0]);
    put_bmp(SETUP_PICTURE, setup);
    put_bmp(ADVANCED_PICTURE, bmp_of(2, 1, [55, 95, 150]));
    put_bmp(OPTIONS_PICTURE, bmp_of(2, 1, [70, 110, 90]));
    put_bmp("bitmaps/multisetup/buttons/footerbutts/launchnorm", bmp_of(2, 1, [120, 130, 140]));
    put_bmp("bitmaps/sharedbuttons/middlemedium", bmp_of(2, 1, [30, 40, 50]));
    put_bmp("bitmaps/sharedbuttons/middlemedium_high", bmp_of(2, 1, [70, 80, 90]));
    let field_stem = |name| format!("bitmaps/multisetup/buttons/opponentbutts/{name}");
    for (name, rgb) in [
        ("racebuttnorm", [50, 60, 70]),
        ("racebutthilit", [70, 80, 90]),
        ("raceback", [105, 115, 125]),
        ("raceglow", [150, 175, 200]),
    ] {
        put_bmp(&field_stem(name), bmp_of(2, 1, rgb));
    }

    let mut app = art_app(&dir, false, fixture(true, None), (1920, 1080));
    let pixels = |app: &App, e: Entity| {
        let image = app.world().get::<ImageNode>(e).unwrap();
        app.world().resource::<Assets<Image>>().get(&image.image).unwrap().data.clone().unwrap()
    };
    let backdrop = |app: &mut App| {
        app.world_mut().query_filtered::<Entity, With<ShellBackdrop>>().single(app.world()).unwrap()
    };
    let advanced_panel = |app: &mut App| {
        app.world_mut().query_filtered::<Entity, With<AdvancedBackdrop>>().single(app.world()).unwrap()
    };
    let placed = |app: &mut App, slot| {
        app.world_mut().query::<(Entity, &Placed)>().iter(app.world())
            .find(|(_, p)| p.0 == slot).unwrap().0
    };
    go(&mut app, Screen::Setup);
    let base = backdrop(&mut app);
    assert_eq!(pixels(&app, base), [0, 0, 0, 0, 0, 0, 0, 255, 100, 80, 50, 255]);
    assert!(app.world().get::<ImageNode>(base).unwrap().color.alpha() == 1.0);
    let launch = placed(&mut app, Slot::Launch);
    let button = app.world().get::<Children>(launch).unwrap()[0];
    assert_eq!(pixels(&app, button)[..3], [120, 130, 140]);
    let side = placed(&mut app, Slot::SeatSide(0));
    let field = app.world().get::<Children>(side).unwrap()[0];
    assert_eq!(pixels(&app, field)[..3], [50, 60, 70]);
    kit_click(app.world_mut(), field);
    settle(&mut app);
    assert_eq!(pixels(&app, field)[..3], [70, 80, 90]);
    let (popup, count) = app.world_mut().query::<(Entity, &DropdownPopup)>().single(app.world()).map(|(e, list)| (e, list.count)).unwrap();
    // A fresh seat has the random side, the last of the list.
    assert_eq!(app.world().get::<Dropdown>(field).unwrap().selected, count - 1);
    for row in app.world().get::<Children>(popup).unwrap().iter() {
        let index = app.world().get::<DropdownOption>(row).unwrap().0;
        assert_eq!(pixels(&app, row)[..3], if index == count - 1 { [150, 175, 200] } else { [105, 115, 125] });
    }

    go(&mut app, Screen::Advanced);
    let base = backdrop(&mut app);
    let panel = advanced_panel(&mut app);
    let parent = app.world().get::<ChildOf>(panel).unwrap().parent();
    let title = placed(&mut app, Slot::AdvancedTitle);
    let order = app.world().get::<Children>(parent).unwrap();
    let index = |e| order.iter().position(|child| child == e).unwrap();
    assert!(index(base) < index(panel) && index(panel) < index(title));
    assert_eq!(pixels(&app, panel)[..3], [55, 95, 150]);
    assert_eq!(app.world().get::<BackgroundColor>(panel).unwrap().0, Color::NONE);
    assert!(app.world().get::<Pickable>(panel).is_some_and(|p| !p.should_block_lower && !p.is_hoverable));

    go(&mut app, Screen::Settings);
    assert_eq!(backdrops(&mut app), vec![(Screen::Settings, [70, 110, 90])]);
    let route = Act::Goto(Screen::SettingsPage(OptionsPage::Graphics));
    let graphics = app.world_mut().query::<(Entity, &Act)>().iter(app.world())
        .find_map(|(e, act)| (*act == route).then_some(e)).unwrap();
    assert_eq!(pixels(&app, graphics)[..3], [30, 40, 50]);
    click(app.world_mut(), graphics);
    settle(&mut app);
    assert_eq!(backdrops(&mut app), vec![(Screen::SettingsPage(OptionsPage::Graphics), [70, 110, 90])]);

    go(&mut app, Screen::Advanced);
    app.world_mut().resource_mut::<crate::shared::mounted::Mounted>().0 = sta_vfs::Vfs::default();
    settle(&mut app);
    let panel = advanced_panel(&mut app);
    assert!(app.world().get::<ImageNode>(panel).is_none());
    assert_eq!(app.world().get::<BackgroundColor>(panel).unwrap().0, app.world().get::<AdvancedBackdrop>(panel).unwrap().0);
    assert!(backdrops(&mut app).is_empty());
    std::fs::remove_dir_all(dir).unwrap();
}

/// The mod family mounts PNG pictures without alpha: every backdrop, Options and its pages included, is opaque.
#[test]
fn the_mod_family_options_menu_and_main_menu_draw_an_opaque_picture() {
    use crate::ui::options::OptionsPage;
    use crate::frontend::shell_art::MAIN_PICTURE;
    use crate::ui::shell_art::OPTIONS_PICTURE;

    let dir = authored_mount_for("shell-fo-options", false, "fleetops");
    for (stem, rgb) in [(MAIN_PICTURE, [20u8, 40, 60]), (OPTIONS_PICTURE, [60, 40, 20])] {
        let path = dir.join(format!("{stem}.png"));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        image::RgbImage::from_pixel(8, 6, image::Rgb(rgb)).save(path).unwrap();
    }
    let mut app = art_app(&dir, false, fixture(true, None), (1920, 1080));
    for (screen, rgb) in [
        (Screen::Main, [20, 40, 60]),
        (Screen::Settings, [60, 40, 20]),
        (Screen::SettingsPage(OptionsPage::Graphics), [60, 40, 20]),
    ] {
        go(&mut app, screen);
        assert_eq!(backdrops(&mut app), vec![(screen, rgb)], "{screen:?}");
        let alpha = app.world_mut().query_filtered::<&ImageNode, With<ShellBackdrop>>().single(app.world()).unwrap().color.alpha();
        assert_eq!(alpha, 1.0, "{screen:?}: no scene shows through");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn separate_shell_art_mount_only_overrides_the_requested_menus() {
    use crate::frontend::shell_art::{SETUP_PICTURE, ShellArtSource};
    use crate::ui::shell_art::OPTIONS_PICTURE;

    let game = authored_mount("shell-game-mount", true);
    let art = authored_mount("shell-art-mount", true);
    let put = |dir: &Path, stem, rgb| {
        let path = dir.join(format!("{stem}.bmp"));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bmp_of(2, 1, rgb)).unwrap();
    };
    put(&game, SETUP_PICTURE, [10, 20, 30]);
    put(&game, OPTIONS_PICTURE, [40, 50, 60]);
    put(&art, SETUP_PICTURE, [150, 175, 200]);
    image::RgbaImage::from_pixel(8, 6, image::Rgba([20, 40, 90, 255]))
        .save(art.join(format!("{}.png", crate::frontend::shell_art::STOCK_A2_SINGLE_PLAYER_PICTURE)))
        .unwrap();
    let mut vfs = sta_vfs::Vfs::default();
    vfs.push_dir("shell".into(), art.clone()).unwrap();
    let mut app = art_app(&game, false, fixture(true, None), (1600, 1200));
    app.insert_resource(ShellArtSource(vfs));

    for (screen, rgb) in [
        (Screen::Setup, [150, 175, 200]),
        (Screen::Advanced, [150, 175, 200]),
        (Screen::Settings, [40, 50, 60]),
        (Screen::SinglePlayer, SINGLE_RGB),
        (Screen::Setup, [150, 175, 200]),
    ] {
        go(&mut app, screen);
        assert_eq!(backdrops(&mut app), vec![(screen, rgb)]);
    }
    std::fs::remove_dir_all(game).unwrap();
    std::fs::remove_dir_all(art).unwrap();
}

/// The gate, per profile: the profile the pictures were read for draws them; the mod family draws them as an interim
/// (not read for that profile: it follows the stock reading; a later reading changes this on purpose); the first game's
/// stock profile and STA64's own look do not.
#[test]
fn the_shell_pictures_are_drawn_under_the_read_profile_and_as_an_interim_the_mod_family_and_not_under_the_first_game_or_the_own_look() {
    use crate::shared::ui_profile::UiProfile;
    assert!(crate::frontend::shell_art::drawn_under(Some(&UiProfile::Armada2)));
    assert!(crate::frontend::shell_art::drawn_under(Some(&UiProfile::FleetOps)), "the mod family: INTERIM");
    assert!(crate::frontend::shell_art::drawn_under(Some(&UiProfile::Armada1)));
    assert!(!crate::frontend::shell_art::drawn_under(Some(&UiProfile::Lcars)));
    assert!(!crate::frontend::shell_art::drawn_under(None));
    for (tag, profile, drawn) in [("shell-gate-a2", "armada2", true), ("shell-gate-fo", "fleetops", true), ("shell-gate-a1", "armada1", false)] {
        let dir = authored_mount_for(tag, true, profile);
        for (screen, want) in [(Screen::SinglePlayer, SINGLE_RGB), (Screen::Missions, SINGLE_RGB)] {
            let mut cs = fixture(true, None);
            cs.campaign = Some("federation".into());
            let mut app = art_app(&dir, false, cs, (1920, 1080));
            go(&mut app, screen);
            let got = backdrops(&mut app);
            if drawn {
                assert_eq!(got, vec![(screen, want)], "{profile} {screen:?}");
            } else {
                assert!(got.is_empty(), "{profile} {screen:?}: keeps what it had");
            }
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
fn a_mount_without_the_pictures_keeps_the_widget_theme_and_a_screen_change_swaps_the_picture() {
    let bare = authored_mount("shell-bare", false);
    let mut app = art_app(&bare, false, fixture(true, None), (1920, 1080));
    go(&mut app, Screen::SinglePlayer);
    assert!(backdrops(&mut app).is_empty());
    std::fs::remove_dir_all(bare).unwrap();
    let dir = authored_mount("shell-swap", true);
    let mut cs = fixture(true, None);
    cs.campaign = Some("federation".into());
    let mut app = art_app(&dir, false, cs, (1920, 1080));
    go(&mut app, Screen::SinglePlayer);
    assert_eq!(backdrops(&mut app), vec![(Screen::SinglePlayer, SINGLE_RGB)]);
    go(&mut app, Screen::Missions);
    assert_eq!(backdrops(&mut app), vec![(Screen::Missions, SINGLE_RGB)], "one picture, the new screen's");
    go(&mut app, Screen::Main);
    assert!(backdrops(&mut app).is_empty());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn the_conversion_line_and_buttons_stay_visible_and_usable_on_the_picture() {
    let dir = authored_mount("shell-convert", true);
    for (_, w, h) in [("4:3", 1600, 1200), ("16:9", 1920, 1080), ("21:9", 3440, 1440)] {
        let mut cs = fixture(false, None);
        cs.progress.campaigns.get_mut("federation").unwrap().complete = true;
        legacy_kl01(&mut cs);
        cs.convertible = true;
        let mut app = art_app(&dir, false, cs, (w, h));
        app.init_resource::<Asked>().add_systems(Last, record_asks);
        go(&mut app, Screen::SinglePlayer);
        press(&mut app, CampaignAct::Card(2));
        assert_eq!(screen(&app), Screen::Missions);
        assert_eq!(backdrops(&mut app).len(), 1);
        // Prepare missions is there, inside its region and above the picture, and a click reaches it.
        let b = app.world().resource::<crate::ui::shell_layout::StockBox>().0;
        let region_of = |app: &mut App, slot: CSlot| {
            let (_, e) = app.world_mut().query::<(Entity, &CPlaced)>().iter(app.world()).map(|(e, p)| (p.0, e)).find(|(s, _)| *s == slot).unwrap();
            node_rect(app, e)
        };
        let r = region_of(&mut app, CSlot::ListConvert);
        // The same arrangement the screen was built with: the stock modal under a stock profile.
        let modal = {
            let w = app.world();
            w.get_resource::<crate::frontend::screens::ScreensConfig>().is_some_and(|c| stock_modal(w.get_resource::<crate::shared::ui_profile::UiProfile>(), c.layout))
        };
        let want_box = if modal { crate::frontend::screens::stock::layout::art_box(b) } else { b };
        // Stock Armada II's list window has its own place and size; the mod family keeps its own.
        let armada2 = crate::frontend::screens::stock::campaign_art::CardGame::of(app.world().resource::<ScreenData>().content.profile(), modal).is_some();
        let want_reg = match (modal, armada2) {
            (true, true) => layout::a2_modal_region(CSlot::ListConvert).unwrap(),
            (true, false) => layout::fo_modal_region(CSlot::ListConvert).unwrap(),
            (false, _) => layout::slot_region(false, CSlot::ListConvert),
        };
        let want = want_reg.px(want_box);
        assert!((r.min - want.min).length() < 0.01 && (r.max - want.max).length() < 0.01);
        press(&mut app, CampaignAct::Convert(ConvertMode::Prepare));
        assert_eq!(app.world().resource::<Asked>().convert, vec![RequestConversion { mode: ConvertMode::Prepare }]);
        // The progress line and Cancel while it runs.
        app.insert_resource(ConversionState { running: true, total: 20, done: 6, runs: 1, ..default() });
        settle(&mut app);
        assert!(screen_texts(&mut app).iter().any(|t| t == "Preparing missions 7 of 20"));
        assert!(!region_of(&mut app, CSlot::ListStatus).size().min_element().is_nan());
        press(&mut app, CampaignAct::CancelConvert);
        assert_eq!(app.world().resource::<Asked>().cancel, 1);
        // Convert again, and the replacement of an edited script.
        app.world_mut().resource_mut::<Campaigns>().edited.insert("syn_fed01.bzn".into());
        *app.world_mut().resource_mut::<ConversionState>() = ConversionState { outcome: Some(Outcome::Skipped), runs: 1, ..default() };
        settle(&mut app);
        assert!(has(&mut app, CampaignAct::Convert(ConvertMode::Again)) && has(&mut app, CampaignAct::Convert(ConvertMode::ReplaceEdited)));
        assert_eq!(backdrops(&mut app).len(), 1, "the screen was rebuilt around the same single picture");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn only_a_stock_drawn_profile_under_the_stock_layout_gets_the_modal_list() {
    use crate::frontend::screens::stock::ScreenLayout;
    use crate::shared::ui_profile::UiProfile;
    assert!(stock_modal(Some(&UiProfile::Armada2), ScreenLayout::Stock));
    assert!(stock_modal(Some(&UiProfile::FleetOps), ScreenLayout::Stock));
    assert!(!stock_modal(Some(&UiProfile::Lcars), ScreenLayout::Stock));
    assert!(stock_modal(Some(&UiProfile::Armada1), ScreenLayout::Stock));
    assert!(!stock_modal(None, ScreenLayout::Stock));
    assert!(!stock_modal(Some(&UiProfile::Armada2), ScreenLayout::Plain));
}

/// The Single Player cards of a Roots look: (slot, rect, text, colour of the label, clickable,
/// background) of every `Placed(Card)` node.
fn card_nodes(app: &mut App) -> Vec<(Slot, Rect, String, bool, Color, bool)> {
    use crate::frontend::screens::stock::MainMenuLabel;
    let cards: Vec<(Entity, Slot)> = app.world_mut().query::<(Entity, &crate::frontend::screens::stock::Placed)>().iter(app.world()).filter(|(_, p)| matches!(p.0, Slot::Card(_))).map(|(e, p)| (e, p.0)).collect();
    cards
        .into_iter()
        .map(|(e, slot)| {
            let text = app.world().get::<Children>(e)
                .and_then(|kids| kids.iter().find(|c| app.world().get::<MainMenuLabel>(*c).is_some()))
                .and_then(|label| app.world().get::<crate::render::sprite_font::SpriteText>(label))
                .map(|t| t.text.clone())
                .unwrap_or_default();
            let kit = app.world().get::<crate::shared::widgets::UiButton>(e).is_some();
            let clear = app.world().get::<BackgroundColor>(e).map(|b| b.0).unwrap_or(Color::NONE);
            let n = app.world().get::<Node>(e).unwrap();
            let centred = n.align_items == AlignItems::Center && n.justify_content == JustifyContent::Center;
            (slot, node_rect(app, e), text, kit && app.world().get::<CampaignAct>(e).is_some(), clear, centred)
        })
        .collect()
}

/// A Fleet Operations mount, with or without its own main-menu picture.
fn main_picture_mount(tag: &str, picture: bool) -> PathBuf {
    let dir = authored_mount_for(tag, false, "fleetops");
    if picture {
        // The path is the code's own constant, so the test cannot drift from it.
        let main = dir.join(format!("{}.png", crate::frontend::shell_art::MAIN_PICTURE));
        std::fs::create_dir_all(main.parent().unwrap()).unwrap();
        image::RgbaImage::from_pixel(8, 6, image::Rgba([SINGLE_RGB[0], SINGLE_RGB[1], SINGLE_RGB[2], 255])).save(main).unwrap();
    }
    dir
}

#[test]
fn every_fleet_ops_main_menu_lays_its_buttons_on_its_games_form_and_draws_no_title_over_the_picture() {
    use crate::frontend::screens::stock::Placed;
    use crate::frontend::screens::stock::layout::contain_fit;
    use crate::frontend::shell_art::ShellFallbackFrame;
    use crate::ui::shell_art::ShellButton;

    for picture in [true, false] {
        let dir = main_picture_mount(if picture { "fo-main-picture" } else { "fo-main-bare" }, picture);
        for (profile, art) in [
            (sta_content::Profile::Fo3, ShellButton::MainNarrow),
            (sta_content::Profile::FleetOps4, ShellButton::MainNarrow),
            (sta_content::Profile::Fo4, ShellButton::Main),
        ] {
            let ctx = format!("{profile:?}, picture {picture}");
            let mut app = art_app(&dir, false, fixture(false, None), (1920, 1080));
            app.world_mut().resource_mut::<ScreenData>().content = Arc::new(sta_content::ContentDb::builder().profile(profile).build().unwrap());
            go(&mut app, Screen::Settings);
            go(&mut app, Screen::Main);
            // The title is STA64's stand-in for a missing picture: drawn without one, hidden over one.
            let fallback: Vec<Visibility> = app.world_mut().query_filtered::<&Visibility, With<ShellFallbackFrame>>().iter(app.world()).copied().collect();
            assert_eq!(fallback.len(), 2, "{ctx}: the title and its divider stand by");
            let want = if picture { Visibility::Hidden } else { Visibility::Inherited };
            assert!(fallback.iter().all(|v| *v == want), "{ctx}: {fallback:?}");
            // The buttons sit on the game's form: one column centred on the 4:3 picture, Map Editor
            // above Options, in the pill art that game's form uses.
            let b = fit_box(Vec2::new(1920.0, 1080.0));
            let [l, t, pw, ph] = contain_fit(b, 4.0 / 3.0);
            let pic = Rect::new(l * b.x, t * b.y, (l + pw) * b.x, (t + ph) * b.y);
            let buttons: Vec<(Slot, Rect, Option<ShellButton>)> = {
                let mut q = app.world_mut().query::<(Entity, &Placed, Option<&ShellButton>)>();
                let found: Vec<(Entity, Slot, Option<ShellButton>)> = q.iter(app.world()).map(|(e, p, k)| (e, p.0, k.copied())).collect();
                found.into_iter().filter(|(_, slot, _)| !matches!(slot, Slot::MainTitle | Slot::MainDivider)).map(|(e, slot, k)| (slot, node_rect(&app, e), k)).collect()
            };
            assert_eq!(buttons.len(), 7, "{ctx}: {buttons:?}");
            for (slot, r, kind) in &buttons {
                assert_eq!(*kind, Some(art), "{ctx}: {slot:?}");
                assert!((r.center().x - pic.center().x).abs() < 0.01 * pic.width(), "{ctx}: {slot:?} {r:?} off the picture's column");
                assert!(r.min.y >= pic.min.y && r.max.y <= pic.max.y, "{ctx}: {slot:?}");
            }
            let top = |want: Slot| buttons.iter().find(|(s, ..)| *s == want).unwrap().1.min.y;
            assert!(top(Slot::MainMapEditor) < top(Slot::MainOptions), "{ctx}: Map Editor above Options");
            assert!(top(Slot::MainSinglePlayer) < top(Slot::MainInstantAction) && top(Slot::MainCredits) < top(Slot::MainExit), "{ctx}");
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
fn roots_campaign_cards_are_clear_whole_picture_click_areas_with_the_name_centred_and_locked_ones_stay_off() {
    use crate::frontend::screens::stock::{PictureCard, PictureCardHoverLabel, Placed, layout::contain_fit};
    use crate::render::sprite_font::SpriteText;

    let dir = authored_mount_for("roots-cards", true, "fleetops");
    for (name, w, h) in [("4:3", 1600u32, 1200u32), ("16:9", 1920, 1080), ("21:9", 3440, 1440)] {
        let mut app = art_app(&dir, false, fixture(false, None), (w, h));
        app.world_mut().resource_mut::<ScreenData>().content = Arc::new(sta_content::ContentDb::builder().profile(sta_content::Profile::Fo4).build().unwrap());
        go(&mut app, Screen::SinglePlayer);
        let b = fit_box(Vec2::new(w as f32, h as f32));
        let [l, t, pw, ph] = contain_fit(b, 4.0 / 3.0);
        let pic = Rect::new(l * b.x, t * b.y, (l + pw) * b.x, (t + ph) * b.y);
        let cards = card_nodes(&mut app);
        assert_eq!(cards.len(), 4, "{name}");
        for (slot, rect, text, clickable, background, _centred) in cards {
            let Slot::Card(i) = slot else { unreachable!() };
            let local = stock_region(slot).px(pic.size());
            let want = Rect::from_corners(pic.min + local.min, pic.min + local.max);
            assert!((rect.min - want.min).length() < 0.01 && (rect.max - want.max).length() < 0.01, "{name}: card {i} covers its 4:3 tile");
            assert_eq!(background, Color::NONE, "{name}: card {i} draws no button");
            assert!(text.is_empty(), "{name}: card {i} draws no text over its tile artwork");
            assert_eq!(clickable, i < 2, "{name}: card {i}: open cards click, locked ones stay off");
        }
        // Hovering a card displays its campaign name in the centred hover label.
        let hover_text = |app: &mut App| {
            app.world_mut().query_filtered::<&SpriteText, With<PictureCardHoverLabel>>().single(app.world()).unwrap().text.clone()
        };
        assert!(hover_text(&mut app).is_empty(), "{name}: no hover caption initially");
        let card0 = app.world_mut().query_filtered::<(Entity, &Placed), With<PictureCard>>().iter(app.world()).find(|(_, p)| p.0 == Slot::Card(0)).unwrap().0;
        *app.world_mut().get_mut::<crate::shared::widgets::WidgetState>(card0).unwrap() = crate::shared::widgets::WidgetState::Hovered;
        settle(&mut app);
        assert!(!hover_text(&mut app).is_empty(), "{name}: hovering card 0 shows its name in the centre");
        // Previous Menu and Load Game stay inside the 4:3 picture frame at every aspect ratio.
        for slot in [Slot::SpBack, Slot::SpLoad] {
            let e = app.world_mut().query::<(Entity, &Placed)>().iter(app.world()).find(|(_, p)| p.0 == slot).unwrap().0;
            let r = node_rect(&app, e);
            assert!(
                r.min.x >= pic.min.x - 0.5 && r.max.x <= pic.max.x + 0.5 && r.min.y >= pic.min.y - 0.5 && r.max.y <= pic.max.y + 0.5,
                "{name}: {slot:?} {r:?} leaves 4:3 picture {pic:?}"
            );
        }
        // The open card still opens its mission list.
        press(&mut app, CampaignAct::Card(1));
        assert_eq!(screen(&app), Screen::Missions, "{name}");
    }
    // The same data under the other theme keeps the kit buttons.
    let mut app = art_app(&dir, true, fixture(false, None), (1920, 1080));
    app.world_mut().resource_mut::<ScreenData>().content = Arc::new(sta_content::ContentDb::builder().profile(sta_content::Profile::Fo4).build().unwrap());
    go(&mut app, Screen::SinglePlayer);
    assert!(app.world_mut().query::<&PictureCard>().iter(app.world()).next().is_none());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn the_stock_armada_ii_mission_list_keeps_every_campaign_card_behind_it_and_stands_where_the_original_puts_it() {
    use crate::frontend::screens::stock::campaign_art::{CampaignCardArt, CardGame};
    use crate::frontend::shell_art::{A2SingleOverlay, MissionSelectBackdrop, ShellIdleBik};
    let dir = authored_mount("cards-behind-list", true);
    let mut cs = fixture(true, None);
    cs.campaign = Some("federation".into());
    let mut other = fixture(true, None);
    other.campaign = Some("federation".into());
    let mut app = art_app(&dir, false, other, (1600, 1200));
    // Another game's content under the Armada II look (a mod's choice) keeps its own list:
    // no cards, the window where it was.
    let of = |profile| {
        let mut d = ScreenData::fake();
        d.content = Arc::new(sta_content::ContentDb::builder().profile(profile).build().unwrap());
        d
    };
    app.insert_resource(of(sta_content::Profile::Fo4));
    go(&mut app, Screen::Missions);
    assert_eq!(app.world_mut().query::<&CampaignCardArt>().iter(app.world()).count(), 0, "a Fleet Operations game draws no stock cards");
    let fo = layout::FO_MISSION_PANEL.px(crate::frontend::screens::stock::layout::art_box(fit_box(Vec2::new(1600.0, 1200.0))));
    let node = app.world_mut().query_filtered::<&Node, With<MissionSelectBackdrop>>().single(app.world()).unwrap().clone();
    assert_eq!((node.left, node.top), (Val::Px(fo.min.x), Val::Px(fo.min.y)));
    // Stock Armada II itself.
    let mut app = art_app(&dir, false, cs, (1600, 1200));
    app.insert_resource(of(sta_content::Profile::Sta2Classic));
    go(&mut app, Screen::Missions);
    let mut cards: Vec<(usize, &'static str)> = app.world_mut().query::<(&CampaignCardArt, &A2SingleOverlay)>().iter(app.world()).map(|(c, o)| (c.0, o.0)).collect();
    cards.sort_unstable();
    let game = CardGame::Armada2;
    assert_eq!(cards, [
        (0, crate::frontend::shell_art::A2_SP_CARD0_OPEN),
        (1, game.hover(1)),
        (2, crate::frontend::shell_art::A2_SP_CARD2_LOCKED),
        (3, crate::frontend::shell_art::A2_SP_CARD3_LOCKED),
    ], "open card, the chosen campaign's hover picture, and the two locked ones in gray");
    assert_eq!(app.world_mut().query::<&ShellIdleBik>().iter(app.world()).count(), 0, "the screen behind the list stands still");
    // The list window: the picture's own size at the original's fixed place, not centred.
    let b = crate::frontend::screens::stock::layout::art_box(fit_box(Vec2::new(1600.0, 1200.0)));
    let want = layout::A2_MISSION_PANEL.px(b);
    let node = app.world_mut().query_filtered::<&Node, With<MissionSelectBackdrop>>().single(app.world()).unwrap().clone();
    assert_eq!((node.left, node.top, node.width, node.height), (Val::Px(want.min.x), Val::Px(want.min.y), Val::Px(want.width()), Val::Px(want.height())));
    assert!(want.center().x < b.x / 2.0, "left of the centre");
    assert_eq!(want.width() / want.height(), 230.0 / 445.0);
    // Every part of the list is inside the window.
    for slot in [CSlot::ListTitle, CSlot::ListRows, CSlot::ListDetails, CSlot::ListStatus, CSlot::ListConvert, CSlot::ListReplace, CSlot::ListPlay, CSlot::ListBack] {
        let (r, p) = (layout::a2_modal_region(slot).unwrap(), layout::A2_MISSION_PANEL);
        assert!(r.x >= p.x && r.y >= p.y && r.x + r.w <= p.x + p.w && r.y + r.h <= p.y + p.h, "{slot:?}: {r:?}");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn the_armada_i_list_window_stands_at_the_originals_place_with_its_parts_inside() {
    let p = layout::A1_MISSION_PANEL;
    assert_eq!((p.x, p.w), (280.0, 240.0), "centred across");
    assert!(p.y > (600.0 - p.h) / 2.0, "lower than centred");
    for slot in [CSlot::ListTitle, CSlot::ListRows, CSlot::ListDetails, CSlot::ListStatus, CSlot::ListConvert, CSlot::ListReplace, CSlot::ListPlay, CSlot::ListBack] {
        let r = layout::a1_modal_region(slot).unwrap();
        assert!(r.x >= p.x && r.y >= p.y && r.x + r.w <= p.x + p.w && r.y + r.h <= p.y + p.h, "{slot:?}: {r:?}");
    }
}
