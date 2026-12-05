use std::sync::Arc;

use bevy::state::app::StatesPlugin;
use sta_core::{EntityId, Fixed, TeamId, Vec3};
use sta_sim::command::LocalRouter;
use sta_sim::event::Removal;
use sta_sim::replay::Replay;
use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use sta_sim::view::{PlayerView, UnitFlags, UnitView};
use sta_sim::{Sim, WorldSource};

use super::*;

fn fixture() -> Arc<ContentDb> {
    let fake = sta_content::fake::db();
    let mut builder = ContentDb::builder().profile(Profile::Sta2Classic).features(Profile::Sta2Classic.features());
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
    let cfg = "float cfgShipsBuilt = 9;\nfloat cfgShipsKilled = 10;";
    let mut report = Report::new(&before, &db, "Test sector".into(), PlayerId(0), None, Some(cfg));
    let after = WorldView { tick: 1, players: before.players.clone(), units: vec![ship(1, 0), ship(4, 0)], ..default() };
    report.observe(&before, &after, &[
        SimEvent::Built { builder: EntityId(1), id: EntityId(4) },
        SimEvent::Destroyed { id: EntityId(2), by: Some(EntityId(1)), cause: Removal::Exploded },
        SimEvent::Destroyed { id: EntityId(3), by: None, cause: Removal::Removed },
        SimEvent::Delivered { player: PlayerId(0), resource: 0, amount: Fixed::from_int(45) },
    ], &db);
    report.refresh(&after, &db, true);

    assert!(report.rows(Tab::Score, PlayerId(0))[0].1.contains("19 military points"));
    assert_eq!(report.rows(Tab::Battles, PlayerId(0)).len(), 1);
    assert_eq!(report.rows(Tab::Battles, PlayerId(1)).len(), 1);
    assert_eq!(report.rows(Tab::Build, PlayerId(0)).len(), 1);
    assert_eq!(report.rows(Tab::Timeline, PlayerId(0)).len(), 2);
    let text = report.text();
    assert!(text.contains("45 delivered"));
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
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, StatesPlugin, crate::ui::theme::ThemePlugin));
    app.init_state::<AppState>().init_resource::<ButtonInput<KeyCode>>();
    crate::app::configure_sets(&mut app);

    let db = fixture();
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

#[test]
fn campaign_report_waits_for_the_debrief_button_and_uses_the_scripted_result() {
    let mut app = app();
    app.world_mut().insert_resource(crate::game::mission_host::MissionRun {
        campaign: "test".into(),
        mission: 0,
        began: true,
        outcome: Some(sta_mission::campaign::MissionOutcome { won: true, delay: 0.0, tick: 0 }),
        close_at: Some(0),
        leaving: true,
        errors_seen: 0,
        blocked: None,
    });
    app.world_mut().resource_mut::<NextState<AppState>>().set(AppState::FrontEnd);
    app.update();
    let log = app.world().resource::<AdmiralsLog>();
    assert!(log.has_campaign());
    assert!(!log.is_open());

    let theme = app.world().resource::<Theme>().clone();
    let button = app.world_mut().spawn((kit_button(&theme, "View Admiral’s Log", 200.), OpenLog::Last)).id();
    click(&mut app, button);
    let (report, _) = app.world().resource::<AdmiralsLog>().report().unwrap();
    assert_eq!(report.result, Some("Victory"));
}
