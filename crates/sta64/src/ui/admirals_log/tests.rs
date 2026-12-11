use std::sync::Arc;

use bevy::state::app::StatesPlugin;
use sta_core::{EntityId, Fixed, TeamId, Vec3};
use sta_sim::command::LocalRouter;
use sta_sim::event::Removal;
use sta_sim::replay::Replay;
use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use sta_sim::view::{PlayerView, UnitFlags, UnitView};
use sta_sim::{Sim, WorldSource};

use std::collections::BTreeMap;

use sta_assets::cfg_h::CfgH;
use sta_content::{ContentDb, Profile};

use super::*;

fn fixture() -> Arc<ContentDb> {
    fixture_for(Profile::Sta2Classic)
}

fn fixture_for(profile: Profile) -> Arc<ContentDb> {
    let fake = sta_content::fake::db();
    let mut builder = ContentDb::builder().profile(profile).features(profile.features());
    for unit in fake.units() { builder = builder.unit(unit.clone()); }
    for weapon in fake.weapons() { builder = builder.weapon(weapon.clone()); }
    Arc::new(builder.build().unwrap())
}

fn seat(id: u8, eliminated: bool) -> PlayerView {
    PlayerView { id: PlayerId(id), team: TeamId(id), resources: Vec::new(),
        officers: [Fixed::ZERO; 2], eliminated, relations: Vec::new(), crew: None }
}

#[test]
fn report_counts_combat_and_production_and_exports_real_results() {
    let db = fixture();
    let def = db.key("fx_cruiser").unwrap();
    let ship = |id, owner| UnitView {
        id: EntityId(id), def, owner: PlayerId(owner), pos: Vec3::ZERO, heading: (Fixed::ONE, Fixed::ZERO),
        speed: Fixed::ZERO, hull: [Fixed::ONE; 2], shields: [[Fixed::ZERO; 2]; 4],
        flags: UnitFlags::SELECTABLE, progress: None, crew: None, energy: None, autonomy: None,
    };
    let before = WorldView { players: vec![seat(0, false), seat(1, false)], units: vec![ship(1, 0), ship(2, 1), ship(3, 0)], ..default() };
    let cfg = CfgH::parse("float cfgShipsBuilt = 9;\nfloat cfgShipsKilled = 10;");
    let mut report = Report::new(&before, &db, "Test sector".into(), PlayerId(0), None, Some(&cfg));
    let after = WorldView { tick: 1, players: before.players.clone(), units: vec![ship(1, 0), ship(4, 0)], ..default() };
    report.observe(&before, &after, &[
        SimEvent::Built { builder: EntityId(1), id: EntityId(4) },
        SimEvent::Destroyed { id: EntityId(2), by: Some(EntityId(1)), cause: Removal::Exploded },
        SimEvent::Destroyed { id: EntityId(3), by: None, cause: Removal::Removed },
        SimEvent::Delivered { player: PlayerId(0), resource: 0, amount: Fixed::from_int(45) },
    ], &db);
    report.refresh(&after, &db, true);

    report.build(&mut BTreeMap::new());
    // Ships built and killed weigh 9 and 10; 45 delivered dilithium weighs the engine's own value.
    let score = &report.rows(Tab::Score, PlayerId(0))[0].1;
    assert!(score.contains("19 military"), "{score}");
    assert!(score.contains("450 economy"), "{score}");
    assert!(score.contains("469 total"), "{score}");
    assert_eq!(report.rows(Tab::Battles, PlayerId(0)).len(), 1);
    assert_eq!(report.rows(Tab::Battles, PlayerId(1)).len(), 1);
    assert_eq!(report.rows(Tab::Build, PlayerId(0)).len(), 1);
    assert_eq!(report.rows(Tab::Timeline, PlayerId(0)).len(), 2);
    let text = report.text();
    assert!(text.contains("45 gathered"));
    assert!(text.contains("Test sector"));
    assert!(text.contains("2 active · 1 built · 0 lost"));
    for tab in Tab::ALL { assert!(text.contains(tab.title())); }

    let before_load = WorldView { tick: 300, players: before.players.clone(), ..default() };
    let after_load = WorldView { tick: 301, players: before.players.clone(), ..default() };
    report.observe(&before_load, &after_load, &[], &db);
    assert!(report.rows(Tab::Battles, PlayerId(0)).is_empty());
    assert_eq!(report.duration(), "0:10 – 0:10");
}

fn app() -> App {
    app_for(Profile::Sta2Classic)
}

fn app_for(profile: Profile) -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, StatesPlugin, crate::ui::theme::ThemePlugin));
    app.init_state::<AppState>().init_resource::<ButtonInput<KeyCode>>();
    crate::app::configure_sets(&mut app);

    let db = fixture_for(profile);
    let players = [0, 1].into_iter().map(|id| PlayerSetup {
        id: PlayerId(id), team: TeamId(id), race: "fx".into(),
        control: if id == 0 { Control::Human } else { Control::Idle },
    }).collect();
    let setup = GameSetup { seed: 1, map: Arc::new(sta_content::fake::two_bases()), content: db.clone(), players, options: GameOptions::default() };
    let sim = Sim::from_setup(&setup);
    assert_eq!(sim.view().players.len(), 2);
    app.insert_resource(ContentRes(db))
        .insert_resource(SimLink::new(Box::new(sim), Box::new(LocalRouter::new()), PlayerId(0)).with_replay(Replay::new(&setup)))
        .add_plugins((crate::ui::ingame_menu::InGameMenuPlugin, AdmiralsLogPlugin));
    app.world_mut().resource_mut::<NextState<AppState>>().set(AppState::InGame);
    app.update();
    app
}

fn click(app: &mut App, entity: Entity) {
    crate::ui::theme::click(app.world_mut(), entity);
    app.update();
}

fn press_escape(app: &mut App) {
    app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::Escape);
    app.update();
    app.world_mut().resource_mut::<ButtonInput<KeyCode>>().reset(KeyCode::Escape);
}

#[test]
fn pause_menu_opens_log_and_escape_returns_to_the_still_open_pause_menu() {
    let mut app = app();
    press_escape(&mut app);
    let button = app.world_mut().query::<(Entity, &OpenLog)>().iter(app.world())
        .find(|(_, mode)| matches!(mode, OpenLog::Current)).unwrap().0;
    click(&mut app, button);
    assert!(app.world().resource::<AdmiralsLog>().is_open());
    let timeline = app.world_mut().query::<(Entity, &Action)>().iter(app.world())
        .find(|(_, action)| matches!(action, Action::Tab(Tab::Timeline))).unwrap().0;
    click(&mut app, timeline);
    assert!(matches!(app.world().resource::<AdmiralsLog>().dialog.as_ref().unwrap().tab, Tab::Timeline));

    press_escape(&mut app);
    assert!(!app.world().resource::<AdmiralsLog>().is_open());
    assert!(app.world().resource::<crate::ui::ingame_menu::InGameMenu>().open);
}

#[test]
fn completing_instant_action_opens_the_finished_report_in_frontend() {
    let mut app = app();
    app.world_mut().resource_mut::<SimLink>().feed(Arc::new(WorldView {
        tick: 1500, players: vec![seat(0, false), seat(1, true)], ..default()
    }));
    app.world_mut().resource_mut::<NextState<AppState>>().set(AppState::FrontEnd);
    app.update();
    let log = app.world().resource::<AdmiralsLog>();
    let (report, dialog) = log.report().expect("finished report opens");
    assert!(matches!(dialog.source, OpenLog::Last));
    assert_eq!(report.result, Some("Victory"));
    assert_eq!(report.tick, 1500);
}

fn mission_run(campaign: &str) -> crate::game::mission_host::MissionRun {
    crate::game::mission_host::MissionRun {
        campaign: campaign.into(),
        mission: 0,
        began: true,
        outcome: Some(sta_mission::campaign::MissionOutcome { won: true, delay: 0.0, tick: 0 }),
        close_at: Some(0),
        leaving: true,
        errors_seen: 0,
        blocked: None,
    }
}

fn leave_to_frontend(app: &mut App) {
    app.world_mut().resource_mut::<NextState<AppState>>().set(AppState::FrontEnd);
    app.update();
}

#[test]
fn a_campaign_mission_opens_the_log_when_it_ends_and_uses_the_scripted_result() {
    let mut app = app();
    app.world_mut().insert_resource(mission_run("test"));
    leave_to_frontend(&mut app);
    let log = app.world().resource::<AdmiralsLog>();
    assert!(log.has_campaign());
    let (report, dialog) = log.report().expect("the log opens");
    assert!(matches!(dialog.source, OpenLog::Last));
    assert_eq!(report.result, Some("Victory"));
    // The local seat won, so its score carries the winners' bonus the install defines or the engine's
    // own value of zero.
    assert!(report.rows(Tab::Score, PlayerId(0))[0].1.contains("game points"));
}

#[test]
fn quitting_to_the_main_menu_opens_the_log_as_abandoned() {
    // INTERIM: the original's quit-to-menu path was not traced button by button.
    let mut app = app();
    leave_to_frontend(&mut app);
    let (report, _) = app.world().resource::<AdmiralsLog>().report().expect("the log opens");
    assert_eq!(report.result, Some("Abandoned"));
}

#[test]
fn a_tutorial_opens_no_log() {
    let mut app = app();
    app.world_mut().insert_resource(mission_run(TUTORIAL_CAMPAIGN));
    leave_to_frontend(&mut app);
    let log = app.world().resource::<AdmiralsLog>();
    assert!(!log.is_open() && !log.has_last());
}

#[test]
fn a_game_left_to_load_another_opens_no_log() {
    assert!(skips_log(None, true));
    assert!(skips_log(Some(&mission_run(TUTORIAL_CAMPAIGN)), false));
    assert!(!skips_log(Some(&mission_run("other")), false));
    assert!(!skips_log(None, false));
}

#[test]
fn the_map_editor_has_no_log() {
    let mut app = app();
    app.world_mut().insert_resource(crate::editor::Editing::default());
    app.world_mut().resource_mut::<NextState<AppState>>().set(AppState::FrontEnd);
    app.update();
    app.world_mut().resource_mut::<NextState<AppState>>().set(AppState::InGame);
    app.update();
    assert!(!app.world().resource::<AdmiralsLog>().has_current());
}

#[test]
fn every_profile_of_the_armada_ii_engine_keeps_a_log_and_the_others_none() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        assert!(app_for(profile).world().resource::<AdmiralsLog>().has_current(), "{profile:?}");
    }
    for profile in [Profile::Native, Profile::Sta1Classic] {
        assert!(!app_for(profile).world().resource::<AdmiralsLog>().has_current(), "{profile:?}");
    }
}

#[test]
fn winners_are_the_local_team_on_a_victory_and_the_standing_rival_on_a_defeat() {
    let db = fixture();
    let before = WorldView { players: vec![seat(0, false), seat(1, true), seat(2, false)], ..default() };
    let mut report = Report::new(&before, &db, "t".into(), PlayerId(0), None, None);
    report.mark_winners(Some(true));
    assert!(report.winner(PlayerId(0)) && !report.winner(PlayerId(1)) && !report.winner(PlayerId(2)));
    report.mark_winners(Some(false));
    assert!(!report.winner(PlayerId(0)) && !report.winner(PlayerId(1)) && report.winner(PlayerId(2)));
    report.mark_winners(None);
    assert!(!report.winner(PlayerId(0)) && !report.winner(PlayerId(2)));
}

#[test]
fn the_biomatter_race_shows_dashes_and_the_biomatter_row() {
    let db = fixture();
    let before = WorldView { players: vec![seat(0, false)], ..default() };
    let replay = {
        let players = vec![PlayerSetup { id: PlayerId(0), team: TeamId(0), race: "species8472".into(), control: Control::Human }];
        let setup = GameSetup { seed: 1, map: Arc::new(sta_content::fake::two_bases()), content: db.clone(), players, options: GameOptions::default() };
        Replay::new(&setup)
    };
    let mut report = Report::new(&before, &db, "t".into(), PlayerId(0), Some(&replay), None);
    report.build(&mut BTreeMap::new());
    let rows = report.rows(Tab::Economy, PlayerId(0));
    assert_eq!(rows.len(), 6);
    assert_eq!((rows[0].1.as_str(), rows[1].1.as_str(), rows[3].1.as_str(), rows[4].1.as_str()), ("-", "-", "-", "-"));
    assert_eq!(rows[2].0, db.resources().name(3));
}

#[test]
fn the_ratio_has_two_decimals_or_zero() {
    let db = fixture();
    let def = db.key("fx_cruiser").unwrap();
    let ship = |id, owner| UnitView {
        id: EntityId(id), def, owner: PlayerId(owner), pos: Vec3::ZERO, heading: (Fixed::ONE, Fixed::ZERO),
        speed: Fixed::ZERO, hull: [Fixed::ONE; 2], shields: [[Fixed::ZERO; 2]; 4],
        flags: UnitFlags::SELECTABLE, progress: None, crew: None, energy: None, autonomy: None,
    };
    let before = WorldView { players: vec![seat(0, false), seat(1, false)], units: vec![ship(1, 0), ship(2, 1), ship(3, 1), ship(4, 0)], ..default() };
    let mut report = Report::new(&before, &db, "t".into(), PlayerId(0), None, None);
    let after = WorldView { tick: 1, ..before.clone() };
    let kill = |victim, by| SimEvent::Destroyed { id: EntityId(victim), by: Some(EntityId(by)), cause: Removal::Exploded };
    report.observe(&before, &after, &[kill(2, 1), kill(3, 1), kill(4, 2)], &db);
    assert!(report.rows(Tab::Military, PlayerId(0))[0].1.contains("ratio 2.00"));
    // Player 1 killed one and lost two: 0.50; a seat that lost nothing shows 0.00.
    assert!(report.rows(Tab::Military, PlayerId(1))[0].1.contains("ratio 0.50"));
    let none = Report::new(&before, &db, "t".into(), PlayerId(0), None, None);
    assert!(none.rows(Tab::Military, PlayerId(0))[0].1.contains("ratio 0.00"));
}

#[test]
fn races_given_without_a_replay_select_the_biomatter_path() {
    // A networked match keeps no replay: its seats' races come from the setup instead.
    let db = fixture();
    let before = WorldView { players: vec![seat(0, false), seat(1, false)], ..default() };
    let mut report = Report::new(&before, &db, "t".into(), PlayerId(0), None, None);
    report.build(&mut BTreeMap::new());
    assert_ne!(report.rows(Tab::Economy, PlayerId(0))[0].1, "-");
    report.set_races(&[(PlayerId(0), "species8472".into()), (PlayerId(1), "fx".into())]);
    report.build(&mut BTreeMap::new());
    assert_eq!(report.rows(Tab::Economy, PlayerId(0))[0].1, "-");
    assert_ne!(report.rows(Tab::Economy, PlayerId(1))[0].1, "-");
}
