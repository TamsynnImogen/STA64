use std::sync::Arc;

use bevy::state::app::StatesPlugin;
use sta_core::{EntityId, Fixed, TeamId, Vec3};
use sta_sim::command::LocalRouter;
use sta_sim::event::Removal;
use sta_sim::replay::Replay;
use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use sta_sim::view::{PlayerView, RefitRecord, UnitFlags, UnitView};
use sta_sim::{Sim, WorldSource};

use std::collections::BTreeMap;

use sta_assets::cfg_h::CfgH;
use sta_content::def::LogOrigin;
use sta_content::{ContentDb, Profile};

use sta_content::admirals_log::individual::BuildSort;
use sta_sim::view::Relation;

use super::*;
use report::{SecondLine, ShipEnd};

/// Sorted by `key`, the most first.
fn most(key: SortKey) -> BuildSort {
    BuildSort { key, ascending: false }
}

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
        hit(2, 1),
        SimEvent::Destroyed { id: EntityId(2), by: Some(EntityId(1)), cause: Removal::Exploded },
        SimEvent::Destroyed { id: EntityId(3), by: None, cause: Removal::Removed },
        SimEvent::Delivered { player: PlayerId(0), resource: 0, amount: Fixed::from_int(45) },
    ], &db);
    report.refresh(&after, &db, true);

    report.build(&mut BTreeMap::new());
    // The two ships at the start count as built. Ships built and killed weigh 9 and 10; 45 delivered dilithium weighs the engine's own value.
    let score = &report.rows(Tab::Score, PlayerId(0))[0].1;
    assert!(score.contains("37 military"), "{score}");
    assert!(score.contains("450 economy"), "{score}");
    assert!(score.contains("487 total"), "{score}");
    assert_eq!(report.rows(Tab::Battles, PlayerId(0)).len(), 1);
    assert_eq!(report.rows(Tab::Battles, PlayerId(1)).len(), 1);
    assert_eq!(report.rows(Tab::Build, PlayerId(0)).len(), 1);
    assert_eq!(report.rows(Tab::Timeline, PlayerId(0)).len(), 2);
    let text = report.text();
    assert!(text.contains("45 gathered"));
    assert!(text.contains("Test sector"));
    assert!(text.contains("2 active  -  3 built  -  0 lost"));
    for tab in Tab::ALL { assert!(text.contains(tab.title())); }
    assert!(!text.contains('·'), "a picture in some sprite fonts: {text}");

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
    app_with(profile, |_| {})
}

fn app_with(profile: Profile, prepare: impl FnOnce(&mut App)) -> App {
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
    prepare(&mut app);
    app.world_mut().resource_mut::<NextState<AppState>>().set(AppState::InGame);
    app.update();
    app
}

/// A source whose tick `n` delivers `n` to the local seat: a lost tick, or one counted twice, changes the sum.
struct Deliveries(Arc<WorldView>);

impl WorldSource for Deliveries {
    sta_sim::stateless_source!();
    fn step(&mut self, _: &[sta_sim::command::Command]) -> sta_sim::TickOutput {
        let mut view = WorldView::clone(&self.0);
        view.tick += 1;
        self.0 = Arc::new(view);
        let amount = Fixed::from_int(self.0.tick as i32);
        sta_sim::TickOutput { view: self.0.clone(), events: vec![SimEvent::Delivered { player: PlayerId(0), resource: 0, amount }] }
    }

    fn view(&self) -> Arc<WorldView> {
        self.0.clone()
    }
}

/// The log follows every tick of a frame that runs several, each once and in order.
#[test]
fn the_log_counts_every_tick_of_a_frame_once() {
    let mut app = app_with(Profile::Sta2Classic, |app| {
        let view = app.world().resource::<SimLink>().real_curr().clone();
        app.add_plugins(crate::sim_link::SimLinkPlugin)
            .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(std::time::Duration::from_secs_f64(4.0 / f64::from(sta_sim::TICK_HZ))))
            .insert_resource(SimLink::new(Box::new(Deliveries(view)), Box::new(LocalRouter::new()), PlayerId(0)));
    });
    let mut most = 0;
    for _ in 0..5 {
        let before = app.world().resource::<SimLink>().real_curr().tick;
        app.update();
        let tick = app.world().resource::<SimLink>().real_curr().tick;
        most = most.max(tick - before);
        let report = app.world().resource::<AdmiralsLog>().current.as_ref().unwrap();
        assert_eq!(report.tick, tick);
        let sum = tick * (tick + 1) / 2;
        assert!(report.text().contains(&format!("{sum} gathered")), "tick {tick}: {}", report.text());
    }
    assert!(most > 1, "no frame ran several ticks");
}

#[test]
fn local_log_and_text_export_keep_the_replay_map_name() {
    let app = app_with(Profile::Sta2Classic, |_| {});
    let log = app.world().resource::<AdmiralsLog>();
    let report = log.current.as_ref().unwrap();
    assert_eq!(report.title, sta_content::fake::two_bases().name);
    assert_eq!(report.text().lines().nth(1), Some(report.title.as_str()));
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
    assert!(app.world().resource::<crate::shared::run::InGameMenu>().open);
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

fn mission_run(campaign: &str) -> crate::shared::mission_run::MissionRun {
    crate::shared::mission_run::MissionRun {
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
    app.world_mut().insert_resource(crate::shared::run::EditorOpen);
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
    assert!(report.is_winner(PlayerId(0)) && !report.is_winner(PlayerId(1)) && !report.is_winner(PlayerId(2)));
    report.mark_winners(Some(false));
    assert!(!report.is_winner(PlayerId(0)) && !report.is_winner(PlayerId(1)) && report.is_winner(PlayerId(2)));
    report.mark_winners(None);
    assert!(!report.is_winner(PlayerId(0)) && !report.is_winner(PlayerId(2)));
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

/// An effect object is no ship of the lists and mostly gone when its victim's end is told: the kill is its team's.
#[test]
fn a_gone_effect_objects_kill_counts_for_its_team_and_no_class() {
    let db = fixture();
    let ship = |id, owner| UnitView {
        id: EntityId(id), def: db.key("fx_cruiser").unwrap(), owner: PlayerId(owner), pos: Vec3::ZERO,
        heading: (Fixed::ZERO, Fixed::ONE), speed: Fixed::ZERO, hull: [Fixed::from_int(100); 2], shields: [[Fixed::ZERO; 2]; 4],
        flags: UnitFlags::SELECTABLE, progress: None, crew: None, energy: None, autonomy: None,
    };
    let before = WorldView { players: vec![seat(0, false), seat(1, false)], units: vec![ship(1, 0), ship(2, 1)],
        gone_objects: vec![(EntityId(9), PlayerId(0))], ..default() };
    let mut report = Report::new(&before, &db, "t".into(), PlayerId(0), None, None);
    let after = WorldView { tick: 1, units: vec![ship(1, 0)], gone_objects: Vec::new(), ..before.clone() };
    report.observe(&before, &after, &[SimEvent::Destroyed { id: EntityId(2), by: Some(EntityId(9)), cause: Removal::Exploded }], &db);
    assert!(report.rows(Tab::Military, PlayerId(0))[0].1.contains("1 killed"));
    assert!(report.tally_rows(PlayerId(0)).iter().all(|row| row.kills == 0));
}

/// A mission script takes a ship out of the log and puts it back: the entry and its count as built go and come with the calls,
/// and a save keeps which ships are out.
#[test]
fn a_script_takes_a_ship_out_of_the_log_and_puts_it_back() {
    use sta_sim::present::{Arg, Presentation};
    let db = fixture();
    let ship = |id, owner| UnitView {
        id: EntityId(id), def: db.key("fx_cruiser").unwrap(), owner: PlayerId(owner), pos: Vec3::ZERO,
        heading: (Fixed::ZERO, Fixed::ONE), speed: Fixed::ZERO, hull: [Fixed::from_int(100); 2], shields: [[Fixed::ZERO; 2]; 4],
        flags: UnitFlags::SELECTABLE, progress: None, crew: None, energy: None, autonomy: None,
    };
    let call = |name: &str, arg| SimEvent::Present(Presentation::Call { name: name.into(), args: vec![arg] });
    let built = |report: &Report| report.build_rows(PlayerId(0), most(SortKey::Built)).iter().map(|r| r.built).sum::<u32>();
    let world = |tick| WorldView { tick, players: vec![seat(0, false), seat(1, false)], units: vec![ship(1, 0), ship(2, 0), ship(3, 1)], ..default() };
    let mut report = Report::new(&world(0), &db, "t".into(), PlayerId(0), None, None);
    assert_eq!((report.ships(PlayerId(0), 0).len(), built(&report)), (2, 2));

    report.observe(&world(0), &world(1), &[call("A2.RemoveFromAdLog", Arg::Int(1))], &db);
    report.refresh(&world(1), &db, false);
    assert_eq!((report.ships(PlayerId(0), 0).len(), built(&report)), (1, 1), "the live ship gets no new entry");
    assert_eq!(report.ships(PlayerId(1), 0).len(), 1);

    // A loaded log still leaves the ship out.
    let mut loaded = Report::new(&world(1), &db, "t".into(), PlayerId(0), None, None);
    loaded.restore(&report.save(), &db);
    loaded.refresh(&world(1), &db, false);
    assert_eq!(loaded.ships(PlayerId(0), 0).len(), 1);

    // Putting back a ship that is in the log changes nothing; the one taken out comes back once.
    let back = [call("A2.AddToAdLog", Arg::Entity(EntityId(2))), call("A2.AddToAdLog", Arg::Entity(EntityId(1)))];
    loaded.observe(&world(1), &world(2), &back, &db);
    assert_eq!((loaded.ships(PlayerId(0), 0).len(), built(&loaded)), (2, 2));

    // A ship that is gone already is taken out all the same.
    let gone = WorldView { tick: 3, units: vec![ship(1, 0), ship(3, 1)], ..world(3) };
    loaded.observe(&world(2), &gone, &[SimEvent::Destroyed { id: EntityId(2), by: None, cause: Removal::Exploded }], &db);
    assert_eq!(loaded.ships(PlayerId(0), 0).len(), 2);
    let later = WorldView { tick: 4, ..gone.clone() };
    loaded.observe(&gone, &later, &[call("A2.RemoveFromAdLog", Arg::Int(2))], &db);
    assert_eq!(loaded.ships(PlayerId(0), 0).len(), 1);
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

// Classic looks (LOG-A). Every number and name below is invented.

const LAYOUT: &str = "tabRect1 = 100 10 40 20\nbetweenTabSpace = 5\nplayerButtonRect1 = 10 50 80 30\n\
interPlayerHeight = 4\ndialogWinRect = 100 40 300 200\nbetweenPlayerSpace = 3\n\
gamePtsHeaderRect = 0 0 50 10\nsaveButtonRect = 200 260 40 10\ndoneButtonRect = 250 260 40 10\n";

/// A mount whose only file is the invented layout, under a folder name of its own.
fn layout_mount() -> crate::shared::mounted::Mounted {
    layout_mount_with(LAYOUT)
}

fn layout_mount_with(layout: &str) -> crate::shared::mounted::Mounted {
    layout_mount_with_pictures(layout, &[])
}

/// The same with blank pictures of the given sizes, at paths under the data folder.
fn layout_mount_with_pictures(layout: &str, pictures: &[(&str, UVec2)]) -> crate::shared::mounted::Mounted {
    let dir = std::env::temp_dir().join(format!("sta64_adlog_{}_{:?}", std::process::id(), std::thread::current().id()));
    let _ = std::fs::remove_dir_all(&dir);
    let file = dir.join("Data/odf/made_up/AdmiralsLog.odf");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, layout).unwrap();
    for (path, size) in pictures {
        let file = dir.join("Data").join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        image::RgbaImage::new(size.x, size.y).save(&file).unwrap();
    }
    crate::shared::mounted::Mounted(sta_vfs::Vfs::mount_install(&dir, None).unwrap())
}

fn open_with_look(profile: Profile, look: UiProfile) -> App {
    let mut app = app_with(profile, |app| {
        app.insert_resource(layout_mount()).insert_resource(look);
    });
    app.world_mut().resource_mut::<AdmiralsLog>().open(OpenLog::Current);
    app.update();
    app
}

fn node_of(app: &mut App, want: impl Fn(&Action) -> bool) -> Node {
    let mut q = app.world_mut().query::<(&Action, &Node)>();
    q.iter(app.world()).find(|(a, _)| want(a)).map(|(_, n)| n.clone()).expect("button drawn")
}

#[test]
fn the_classic_looks_place_tabs_and_player_buttons_from_the_layout() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let mut app = open_with_look(profile, crate::shared::ui_profile::UiProfile::Armada2);
        // No window: one canvas pixel per logical pixel.
        let tab = node_of(&mut app, |a| matches!(a, Action::Tab(Tab::Economy)));
        assert_eq!((tab.position_type, tab.left, tab.top, tab.width), (PositionType::Absolute, px(100 + 2 * 45), px(10), px(40)), "{profile:?}");
        let second = node_of(&mut app, |a| matches!(a, Action::Seat(PlayerId(1))));
        assert_eq!((second.left, second.top, second.height), (px(10), px(50 + 34), px(30)), "{profile:?}");
        let done = node_of(&mut app, |a| matches!(a, Action::Done));
        assert_eq!((done.left, done.top), (px(250), px(260)), "{profile:?}");
    }
}

#[test]
fn native_and_the_remaster_look_keep_the_themed_dialog() {
    let mut app = open_with_look(Profile::Sta2Classic, crate::shared::ui_profile::UiProfile::Lcars);
    let texts: Vec<String> = app.world_mut().query::<&crate::render::sprite_font::SpriteText>().iter(app.world()).map(|t| t.text.clone()).collect();
    assert!(texts.iter().any(|t| t.contains(crate::ui::SEPARATOR)), "{texts:?}");
    assert!(!texts.iter().any(|t| t.contains('·')), "a picture in some sprite fonts: {texts:?}");
    let tab = node_of(&mut app, |a| matches!(a, Action::Tab(Tab::Economy)));
    assert_ne!(tab.position_type, PositionType::Absolute);
    // A profile without a log reads no layout at all.
    let app = app_with(Profile::Native, |app| { app.insert_resource(layout_mount()); });
    assert!(app.world().resource::<AdmiralsLog>().classic.is_none());
}

#[test]
fn the_selected_player_is_highlighted_only_on_the_individual_screens() {
    let lit: Vec<_> = Tab::ALL.into_iter().filter(|&t| stock::highlights_player(t)).collect();
    assert_eq!(lit, [Tab::Battles, Tab::Ships, Tab::Build, Tab::Tally]);
}

#[test]
fn a_player_button_cuts_the_name_and_gives_the_winner_label_its_own_line() {
    assert_eq!(stock::player_lines("Commodore Quillon-Vex", "Side 2".into(), None), ["Commodore Quill", "Side 2"]);
    assert_eq!(stock::player_lines("Ada", "Side 1".into(), Some("CHAMPION".into())), ["Ada", "Side 1", "CHAMPION"]);
}

#[test]
fn a_player_buttons_text_ends_before_the_race_icon_and_at_the_button() {
    let button = sta_content::admirals_log::Rect { x: 7, y: 9, w: 200, h: 60 };
    for profile in [Profile::Sta2Classic, Profile::Fo4] {
        let m = stock::Metrics::of(profile);
        let with_icon = stock::text_box(m, button, true, 2);
        assert_eq!((with_icon.x + with_icon.w, with_icon.y + with_icon.h), (m.icon[0] as i32, 60), "{profile:?}");
        let without = stock::text_box(m, button, false, 2);
        assert_eq!((without.x + without.w, without.y + without.h), (200, 60), "{profile:?}");
        let three = stock::text_box(m, button, true, 3);
        assert!(three.y < with_icon.y && three.y + three.h == 60, "{profile:?}: three lines start higher");
        let small = stock::text_box(m, sta_content::admirals_log::Rect { x: 0, y: 0, w: 1, h: 1 }, true, 2);
        assert_eq!((small.w, small.h), (0, 0), "{profile:?}: a button smaller than its insets");
        assert_eq!(stock::winner_line(m, without, 1), m.font_height, "{profile:?}: room enough");
        assert!(stock::winner_line(m, small, 3) > 0.0, "{profile:?}: text that would be too small is cut instead");
    }
}

/// The lines of a winner's button, with a race icon beside it, stand inside the button, in the same letters as on the
/// button beside it.
#[test]
fn all_lines_of_a_winners_button_fit_its_height_in_every_window() {
    use crate::render::sprite_font::{SpriteText, SpriteTextStyle};
    let layout = LAYOUT.replace("playerButtonRect1 = 10 50 80 30", "playerButtonRect1 = 10 50 140 46") + "fxRaceIcon = bitmaps/made_up/icon.png\n";
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        for (width, height) in [(1024, 768), (1280, 720), (1600, 900), (1920, 1080), (2560, 1440)] {
            let case = format!("{profile:?}, {width}x{height}");
            let ui_scale = height as f32 / 1080.0;
            let mut app = app_with(profile, |app| {
                app.insert_resource(layout_mount_with_pictures(&layout, &[("bitmaps/made_up/icon.png", UVec2::splat(8))]))
                    .insert_resource(UiProfile::Armada2)
                    .insert_resource(UiScale(ui_scale))
                    .init_resource::<Assets<Image>>();
                app.world_mut().spawn((Window { resolution: bevy::window::WindowResolution::new(width, height), ..default() }, bevy::window::PrimaryWindow));
            });
            {
                let mut log = app.world_mut().resource_mut::<AdmiralsLog>();
                let report = log.current.as_mut().expect("a running match has a log");
                report.set_races(&[(PlayerId(0), "fx".into()), (PlayerId(1), "fx".into())]);
                report.mark_winners(Some(true));
                log.open(OpenLog::Current);
            }
            app.update();
            let world = app.world_mut();
            let button = world.query::<(Entity, &Action)>().iter(world).find(|(_, a)| matches!(a, Action::Seat(PlayerId(0)))).map(|(e, _)| e).expect("the winner's button");
            let parts = world.get::<Children>(button).unwrap().to_vec();
            let (area, icon) = (world.get::<Node>(parts[0]).unwrap().clone(), world.get::<Node>(parts[1]).expect("the race icon").clone());
            assert_eq!(area.overflow, Overflow::clip(), "{case}");
            assert!(px_of(area.left) + px_of(area.width) <= px_of(icon.left) + 0.01, "{case}: the text ends before the icon");
            assert!(px_of(area.top) + px_of(area.height) <= px_of(world.get::<Node>(button).unwrap().height) + 0.01, "{case}");
            let other = world.query::<(Entity, &Action)>().iter(world).find(|(_, a)| matches!(a, Action::Seat(PlayerId(1)))).map(|(e, _)| e).expect("the other button");
            let other = world.get::<Children>(world.get::<Children>(other).unwrap()[0]).unwrap()[0];
            let plain = (world.get::<SpriteText>(other).unwrap().size, world.get::<SpriteTextStyle>(other).unwrap().clone());
            let rows = world.get::<Children>(parts[0]).unwrap().to_vec();
            assert_eq!(rows.len(), 3, "{case}: name, second line, winner");
            let mut used = 0.0;
            for row in rows {
                let line = px_of(world.get::<Node>(row).unwrap().height);
                used += line;
                let text = world.get::<Children>(row).unwrap()[0];
                assert_eq!((world.get::<SpriteText>(text).unwrap().size, world.get::<SpriteTextStyle>(text).unwrap().clone()), plain, "{case}");
            }
            assert!(used <= px_of(area.height) + 0.01, "{case}: {used} in {}", px_of(area.height));
        }
    }
}

#[test]
fn fleet_operations_hooks_try_the_png_first() {
    assert_eq!(stock::candidates("art/one.bmp", true), ["art/one.png", "art/one.bmp"]);
    assert_eq!(stock::candidates("art/one.bmp", false), ["art/one.bmp"]);
    assert_eq!(stock::candidates("art/one.png", true), ["art/one.png"]);
}

#[test]
fn the_race_icon_is_masked_by_the_player_colour() {
    let mut icon = sta_assets::Rgba { width: 1, height: 1, pixels: vec![0b1111_0000, 0b1010_1010, 255, 255], has_alpha: false };
    stock::mask(&mut icon, [0b1100_1100, 0, 0b0000_1111]);
    assert_eq!(icon.pixels, [0b1100_0000, 0, 0b0000_1111, 255]);
}

#[test]
fn roots_draws_on_its_larger_canvas_with_its_own_button_constants() {
    assert_eq!(stock::canvas(Profile::Fo4), Vec2::new(1200.0, 900.0));
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4] {
        assert_eq!(stock::canvas(profile), Vec2::new(800.0, 600.0));
        assert_eq!(stock::Metrics::of(profile), stock::Metrics::of(Profile::Sta2Classic));
    }
    let (roots, stock) = (stock::Metrics::of(Profile::Fo4), stock::Metrics::of(Profile::Sta2Classic));
    assert!(roots.icon != stock.icon && roots.tab_text_top != stock.tab_text_top && roots.font_height != stock.font_height);
    // The canvas fits the window without stretching.
    assert_eq!(stock::scale(Vec2::new(1600.0, 900.0), Vec2::new(800.0, 600.0)), 1.5);
}

#[test]
fn the_table_screens_have_the_engine_column_counts() {
    let db = fixture();
    let before = WorldView { players: vec![seat(0, false), seat(1, false)], ..default() };
    let mut report = Report::new(&before, &db, "t".into(), PlayerId(0), None, None);
    report.build(&mut BTreeMap::new());
    let text = |_: &str, fallback: &str| fallback.to_owned();
    for (tab, columns) in [(Tab::Score, 5), (Tab::Military, 4), (Tab::Economy, 6)] {
        let rows = report.table(tab, &text);
        assert_eq!(rows.len(), 2, "one row per seat");
        assert!(rows.iter().all(|(_, cells)| cells.len() == columns), "{}", tab.title());
    }
    assert!(report.table(Tab::Ships, &text).is_empty());
    report.set_races(&[(PlayerId(1), "species8472".into())]);
    let economy = report.table(Tab::Economy, &text);
    assert_eq!(economy[1].1.iter().filter(|c| *c == "-").count(), 4, "the biomatter race's other cells are dashes");
}

// Timeline (LOG-C). Every number and name below is invented.

#[test]
fn the_graph_stacks_every_column_to_the_full_height_in_the_seat_colours() {
    let (red, blue) = ([255, 0, 0], [0, 0, 255]);
    // Four columns over two snapshots (two columns each): even shares, then three to one.
    let pixels = stock::timeline_graph_pixels(4, 4, &[vec![1, 1], vec![3, 1]], &[red, blue]);
    let at = |x: usize, y: usize| pixels[(y * 4 + x) * 4..(y * 4 + x) * 4 + 4].to_vec();
    let (r, b) = (vec![255, 0, 0, 255], vec![0, 0, 255, 255]);
    assert_eq!([at(0, 0), at(0, 1), at(0, 2), at(0, 3)], [r.clone(), r.clone(), b.clone(), b.clone()]);
    assert_eq!([at(3, 0), at(3, 1), at(3, 2), at(3, 3)], [r.clone(), r.clone(), r.clone(), b.clone()]);
    // No snapshot, or no strength at all, draws nothing.
    assert!(stock::timeline_graph_pixels(3, 4, &[], &[red]).iter().all(|&v| v == 0));
    assert!(stock::timeline_graph_pixels(3, 4, &[vec![0, 0]], &[red, blue]).iter().all(|&v| v == 0));
}

fn timeline_of(colonies: &[u64], battles: &[u64]) -> report::Timeline {
    report::Timeline { seats: vec![PlayerId(0)], ticks: vec![1000], snapshots: vec![vec![1]], colonies: vec![colonies.to_vec()], battles: vec![battles.to_vec()] }
}

#[test]
fn without_the_planet_icon_key_there_are_no_planet_icons_but_the_planet_label_stays() {
    let layout = |planet: bool| sta_content::admirals_log::timeline::TimelineLayout {
        area: sta_content::admirals_log::Rect { x: 40, y: 0, w: 100, h: 50 },
        planet_icon: planet.then(|| "art/p.bmp".to_owned()), battles_icon: Some("art/b.bmp".to_owned()), ..default()
    };
    let t = timeline_of(&[5], &[5]);
    let kinds = |planet| stock::timeline_icon_list(&t, &layout(planet)).iter().map(|i| i.battle).collect::<Vec<_>>();
    assert_eq!(kinds(true), [false, true]);
    assert_eq!(kinds(false), [true]);
}

#[test]
fn the_snapshot_interval_is_the_cfg_value_in_seconds_or_the_engine_default() {
    let ticks = |cfg: Option<&str>| {
        let db = fixture();
        let cfg = cfg.map(CfgH::parse);
        let mut report = Report::new(&WorldView { players: vec![seat(0, false)], ..default() }, &db, "t".into(), PlayerId(0), None, cfg.as_ref());
        assert_eq!(report.timeline().snapshots.len(), 1, "the first snapshot is taken at once");
        let mut tick = 0;
        while report.timeline().snapshots.len() < 2 {
            tick += 1;
            let (a, b) = (WorldView { tick: tick - 1, players: vec![seat(0, false)], ..default() }, WorldView { tick, players: vec![seat(0, false)], ..default() });
            report.observe(&a, &b, &[], &db);
        }
        tick
    };
    let second = u64::from(sta_core::TICK_HZ);
    assert_eq!(ticks(None), 2 * second, "the engine's own value");
    assert_eq!(ticks(Some("float cfgTIMELINE_FREQ = 0.5;")), second / 2);
    assert_eq!(ticks(Some("float cfgTIMELINE_FREQ = 4;")), 4 * second);
    assert_eq!(ticks(Some("float cfgTIMELINE_FREQ = 0;")), 2 * second, "STA64's own guard for a value that is no interval");
}

#[test]
fn past_the_snapshot_limit_every_second_snapshot_stays_and_the_interval_doubles() {
    let db = fixture();
    let players = vec![seat(0, false)];
    let mut report = Report::new(&WorldView { players: players.clone(), ..default() }, &db, "t".into(), PlayerId(0), None, None);
    let step = 2 * u64::from(sta_core::TICK_HZ);
    let view = |tick| WorldView { tick, players: players.clone(), ..default() };
    for n in 1..1219u64 { report.observe(&view((n - 1) * step), &view(n * step), &[], &db); }
    let t = report.timeline();
    assert_eq!((t.ticks.len(), t.ticks[0], t.ticks[1218]), (1219, 0, 1218 * step));
    // The next snapshot would pass the limit: 610 are kept (the opening among them), then it is added.
    report.observe(&view(1218 * step), &view(1220 * step), &[], &db);
    let t = report.timeline();
    assert_eq!(t.ticks.len(), 611);
    assert_eq!((t.ticks[0], t.ticks[1], t.ticks[609], t.ticks[610]), (0, 2 * step, 1218 * step, 1220 * step));
    // The interval is twice as long now.
    report.observe(&view(1220 * step), &view(1221 * step), &[], &db);
    assert_eq!(report.timeline().ticks.len(), 611, "no snapshot one old interval later");
    report.observe(&view(1221 * step), &view(1224 * step), &[], &db);
    assert_eq!(report.timeline().ticks.len(), 612);
}

#[test]
fn strength_is_the_summed_raw_build_cost_of_every_craft_not_a_count() {
    let db = fixture();
    let def = db.key("fx_cruiser").unwrap();
    let cost: f32 = db.unit(def).unwrap().build.cost.iter().take(4).map(|c| c.to_f32()).sum();
    assert!(cost > 0.0, "the fixture's cruiser has a build cost");
    let unit = |id, owner, progress| UnitView {
        id: EntityId(id), def, owner: PlayerId(owner), pos: Vec3::ZERO, heading: (Fixed::ONE, Fixed::ZERO),
        speed: Fixed::ZERO, hull: [Fixed::ONE; 2], shields: [[Fixed::ZERO; 2]; 4],
        flags: UnitFlags::SELECTABLE, progress, crew: None, energy: None, autonomy: None,
    };
    let players = vec![seat(0, false), seat(1, false)];
    // Two cruisers of seat 0, one of them going down, one of seat 1 and one of seat 1 still under construction: all count.
    let dying = UnitView { flags: UnitFlags::SELECTABLE | UnitFlags::DYING, ..unit(2, 0, None) };
    let view = WorldView { players, units: vec![unit(1, 0, None), dying, unit(3, 1, None), unit(4, 1, Some(Fixed::ZERO))], ..default() };
    let report = Report::new(&view, &db, "t".into(), PlayerId(0), None, None);
    assert_eq!(report.timeline().snapshots, [vec![2 * (cost as u64), 2 * (cost as u64)]]);
    assert!(report.rows(Tab::Timeline, PlayerId(0))[0].1.contains(&format!("{}", 2 * cost as u64)));
}

#[test]
fn the_report_records_each_seats_colonisation_and_battle_points() {
    let db = fixture();
    let def = db.key("fx_cruiser").unwrap();
    let unit = |id, owner| UnitView {
        id: EntityId(id), def, owner: PlayerId(owner), pos: Vec3::ZERO, heading: (Fixed::ONE, Fixed::ZERO),
        speed: Fixed::ZERO, hull: [Fixed::ONE; 2], shields: [[Fixed::ZERO; 2]; 4],
        flags: UnitFlags::SELECTABLE, progress: None, crew: None, energy: None, autonomy: None,
    };
    let players = vec![seat(0, false), seat(1, false), seat(2, false)];
    let before = WorldView { players: players.clone(), units: vec![unit(1, 0), unit(2, 1), unit(3, 1), unit(9, 255)], ..default() };
    let mut report = Report::new(&before, &db, "t".into(), PlayerId(0), None, None);
    let colony = sta_sim::colony::ColonyView { id: EntityId(9), population: Fixed::ONE, max_population: Fixed::ONE, colonizer: None };
    let after = WorldView { tick: 40, players, units: vec![unit(1, 0), unit(3, 1), unit(9, 0)], colonies: vec![colony], ..default() };
    report.observe(&before, &after, &[hit(2, 1), killed(2, 1)], &db);
    let t = report.timeline();
    assert_eq!(t.seats, [PlayerId(0), PlayerId(1), PlayerId(2)]);
    assert_eq!((t.colonies, t.battles), (vec![vec![40], vec![], vec![]], vec![vec![40], vec![40], vec![]]), "the battle belongs to both sides");
}

#[test]
fn the_timeline_screen_draws_the_graph_and_the_legend_icons_from_the_layout() {
    let layout = format!("{LAYOUT}timeLineArea = 20 30 200 80\ntimeLineTextArea = 0 0 100 14\ntimelinePlanetIcon = \"art/p.bmp\"\n");
    let mut app = app_with(Profile::Sta2Classic, |app| { app.init_resource::<Assets<Image>>().insert_resource(layout_mount_with(&layout)).insert_resource(crate::shared::ui_profile::UiProfile::Armada2); });
    app.world_mut().resource_mut::<AdmiralsLog>().open(OpenLog::Current);
    app.world_mut().resource_mut::<AdmiralsLog>().dialog.as_mut().unwrap().tab = Tab::Timeline;
    app.update();
    let mut q = app.world_mut().query::<(&Node, &ImageNode)>();
    let graph = q.iter(app.world()).find(|(n, _)| n.width == px(200) && n.height == px(80));
    assert!(graph.is_some_and(|(n, _)| n.left == px(20) && n.top == px(30)), "the graph fills timeLineArea");
}

/// A layout made for a canvas larger than the 800x600 one, with a window background of that size
/// (invented numbers and names).
const LARGE_LAYOUT: &str = "adLogBG = \"bitmaps\\\\made_up\\\\wide.png\"\ntabRect1 = 150 20 60 30\nbetweenTabSpace = 2\n\
playerButtonRect1 = 20 90 110 50\ninterPlayerHeight = 6\ndialogWinRect = 150 60 790 600\n\
saveButtonRect = 30 680 100 24\ndoneButtonRect = 30 712 100 24\n";
const LARGE_PICTURE: UVec2 = UVec2::new(1000, 750);

fn parsed(layout: &str) -> sta_content::admirals_log::LogLayout {
    sta_content::admirals_log::LogLayout::parse(&sta_odf::resolve("log.odf", &mut |_| Some(layout.to_owned())).unwrap())
}

#[test]
fn a_layout_on_its_games_canvas_keeps_it_and_one_beyond_it_enlarges_it() {
    let shell = Vec2::new(800.0, 600.0);
    // Every rectangle on the canvas: the canvas stays.
    assert_eq!(stock::window_canvas(shell, &parsed(LAYOUT), 8), shell);
    assert_eq!(stock::window_canvas(shell, &parsed(""), 8), shell);
    // Buttons below it: the canvas holds them and the screen rectangle, and no more.
    let large = parsed(LARGE_LAYOUT);
    assert_eq!(stock::window_canvas(shell, &large, 2), Vec2::new(940.0, 736.0));
    assert_eq!(stock::window_canvas(shell, &parsed("dialogWinRect = 100 50 704 500\n"), 2), Vec2::new(804.0, 600.0));
    // The same layout on a canvas that holds it changes nothing there.
    assert_eq!(stock::window_canvas(Vec2::new(1200.0, 900.0), &large, 2), Vec2::new(1200.0, 900.0));
    // Player buttons count as far as there are seats.
    let seats = parsed("playerButtonRect1 = 10 50 80 200\ninterPlayerHeight = 10\n");
    assert_eq!(stock::window_canvas(shell, &seats, 2), shell);
    assert_eq!(stock::window_canvas(shell, &seats, 3), Vec2::new(800.0, 670.0));
}

/// A rectangle far off the screen stays there and shrinks nothing: the log keeps its usual size and
/// its done button stays on it.
#[test]
fn a_rectangle_far_off_the_screen_does_not_shrink_the_log() {
    let usual = "tabRect1 = 150 20 60 30\nbetweenTabSpace = 2\nplayerButtonRect1 = 20 90 110 50\ninterPlayerHeight = 6\n\
dialogWinRect = 150 60 600 500\nsaveButtonRect = 30 480 100 24\ndoneButtonRect = 30 512 100 24\n";
    let far_off = [
        ("saveButtonRect = 30 480 100 24", "saveButtonRect = 10000 10000 80 20"),
        ("saveButtonRect = 30 480 100 24", "saveButtonRect = 2147483600 2147483600 80 20"),
        ("dialogWinRect = 150 60 600 500", "dialogWinRect = 150 60 2147483647 2147483647"),
        ("betweenTabSpace = 2", "betweenTabSpace = 20000"),
        ("betweenTabSpace = 2", "betweenTabSpace = 2147483647"),
        ("interPlayerHeight = 6", "interPlayerHeight = 60000"),
    ];
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        for (good, bad) in far_off {
            let layout = usual.replace(good, bad);
            assert_ne!(layout, usual, "{bad} replaces a line");
            let mut app = app_with(profile, |app| {
                app.insert_resource(layout_mount_with(&layout))
                    .insert_resource(crate::shared::ui_profile::UiProfile::Armada2)
                    .insert_resource(UiScale(1.0));
                app.world_mut().spawn((Window { resolution: bevy::window::WindowResolution::new(1920, 1080), ..default() }, bevy::window::PrimaryWindow));
            });
            app.world_mut().resource_mut::<AdmiralsLog>().open(OpenLog::Current);
            // The line about a saved log stands below the screen rectangle, wherever that ends.
            app.world_mut().resource_mut::<AdmiralsLog>().dialog.as_mut().unwrap().status = Some("Saved".into());
            app.update();
            let mut roots = app.world_mut().query_filtered::<&Children, With<LogRoot>>();
            let window = roots.single(app.world()).expect("one log").first().copied().expect("the log window");
            let window = app.world().get::<Node>(window).unwrap();
            let (width, height) = (px_of(window.width), px_of(window.height));
            assert!((width - 1440.0).abs() < 0.01 && (height - 1080.0).abs() < 0.01, "{profile:?}, {bad}: the window is {width} x {height}");
            let mut buttons = app.world_mut().query::<(&Action, &Node)>();
            let done = buttons.iter(app.world()).find(|(a, _)| matches!(a, Action::Done)).expect("a done button").1;
            assert!(px_of(done.left) >= 0.0 && px_of(done.left) + px_of(done.width) <= width
                && px_of(done.top) >= 0.0 && px_of(done.top) + px_of(done.height) <= height, "{profile:?}, {bad}: done is on the log");
        }
    }
}

fn px_of(v: Val) -> f32 {
    match v { Val::Px(p) => p, other => panic!("not a pixel length: {other:?}") }
}

/// Every tab, player button and the save and done buttons lie inside the game window: at every
/// window shape and size, at every UI scale, under every game's rules, also for a layout and a
/// picture made for a larger canvas than that game has.
#[test]
fn the_whole_log_window_and_its_buttons_are_inside_the_game_window() {
    let windows = [(800, 600), (1024, 768), (1600, 1200), (1280, 720), (1920, 1080), (1280, 800), (1920, 1200), (2560, 1080), (3440, 1440)];
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        for (layout, what) in [(LAYOUT, "small"), (LARGE_LAYOUT, "large")] {
            for (width, height) in windows {
                for ui_scale in [height as f32 / 1080.0, 0.75, 1.0, 1.5, 2.0] {
                    let mut app = app_with(profile, |app| {
                        app.insert_resource(layout_mount_with_pictures(layout, &[("bitmaps/made_up/wide.png", LARGE_PICTURE)]))
                            .insert_resource(crate::shared::ui_profile::UiProfile::Armada2)
                            .insert_resource(UiScale(ui_scale))
                            .init_resource::<Assets<Image>>();
                        app.world_mut().spawn((Window { resolution: bevy::window::WindowResolution::new(width, height), ..default() }, bevy::window::PrimaryWindow));
                    });
                    app.world_mut().resource_mut::<AdmiralsLog>().open(OpenLog::Current);
                    app.update();
                    let case = format!("{profile:?}, {what} layout, {width}x{height}, UI scale {ui_scale}");
                    let mut roots = app.world_mut().query_filtered::<&Children, With<LogRoot>>();
                    let window = roots.single(app.world()).expect("one log").first().copied().expect("the log window");
                    let window = app.world().get::<Node>(window).unwrap();
                    // Lengths of the UI are multiplied by the UI scale on the way to the game window.
                    let size = Vec2::new(px_of(window.width), px_of(window.height));
                    assert!(size.x * ui_scale <= width as f32 + 0.01 && size.y * ui_scale <= height as f32 + 0.01, "{case}: the window is {size}");
                    let mut buttons = app.world_mut().query::<(&Action, &Node)>();
                    let mut seen = 0;
                    for (action, node) in buttons.iter(app.world()) {
                        if !matches!(action, Action::Tab(_) | Action::Seat(_) | Action::Export | Action::Done) { continue; }
                        seen += 1;
                        let (left, top) = (px_of(node.left), px_of(node.top));
                        let (right, bottom) = (left + px_of(node.width), top + px_of(node.height));
                        assert!(left >= 0.0 && top >= 0.0 && right <= size.x + 0.01 && bottom <= size.y + 0.01 && right > left && bottom > top,
                            "{case}: button {seen} at {left} {top} to {right} {bottom} in a window of {size}");
                    }
                    assert_eq!(seen, Tab::ALL.len() + 2 + 2, "{case}: tabs, two seats, save and done");
                }
            }
        }
    }
}

#[derive(Resource)]
struct CaptureCamera(Entity);

fn aim_log(mut commands: Commands, camera: Res<CaptureCamera>, roots: Query<Entity, (With<LogRoot>, Without<bevy::ui::UiTargetCamera>)>) {
    for root in &roots { commands.entity(root).insert(bevy::ui::UiTargetCamera(camera.0)); }
}

/// Install-gated, windowless GPU frame of the classic log window: `STA64_GPU_TESTS=1` and
/// `STA64_TEST_A2_STOCK_INSTALL=<install>` (read at run time); `STA64_LOG_CAPTURE_DIR` keeps the
/// frame locally (install art: never commit it). Optional: `STA64_LOG_CAPTURE_MOD=<mod folder>`
/// mounts that mod of the install, `STA64_LOG_CAPTURE_SIZE=<width>x<height>` draws the log as in a
/// game window of that size instead of one canvas pixel per pixel, and `STA64_LOG_CAPTURE_RULES=<profile
/// name>` draws the mount's layout under another game's rules.
#[test]
fn installed_log_window_renders_on_gpu() {
    use bevy::asset::RenderAssetUsages;
    use bevy::camera::RenderTarget;
    use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
    use std::sync::Mutex;
    if std::env::var("STA64_GPU_TESTS").as_deref() != Ok("1") {
        eprintln!("SKIP: set STA64_GPU_TESTS=1 STA64_TEST_A2_STOCK_INSTALL=<install>");
        return;
    }
    let Some(root) = std::env::var_os("STA64_TEST_A2_STOCK_INSTALL") else {
        eprintln!("SKIP: set STA64_TEST_A2_STOCK_INSTALL=<install>");
        return;
    };
    let active_mod = std::env::var("STA64_LOG_CAPTURE_MOD").ok();
    let vfs = sta_vfs::Vfs::mount_install(std::path::Path::new(&root), active_mod.as_deref()).expect("install mounts");
    let profile = match std::env::var("STA64_LOG_CAPTURE_RULES") {
        Ok(name) => Profile::from_name(&name).expect("a profile name"),
        Err(_) => Profile::detect(&vfs),
    };
    let window = std::env::var("STA64_LOG_CAPTURE_SIZE").ok().map(|s| {
        let (w, h) = s.split_once('x').expect("<width>x<height>");
        UVec2::new(w.parse().expect("a width"), h.parse().expect("a height"))
    });
    let layout = sta_content::admirals_log::LogLayout::load(&vfs, profile).expect("the install's log layout");
    let (index, _) = sta_content::OdfIndex::build(&vfs);
    let (races, _) = sta_content::Races::load(&vfs, &index);
    let names: Vec<String> = races.playable().iter().take(2).map(|r| r.name.clone()).collect();
    let db = fixture();
    let before = WorldView { players: vec![seat(0, false), seat(1, false)], ..default() };
    let mut report = Report::new(&before, &db, "Capture".into(), PlayerId(0), None, None);
    report.set_races(&names.iter().enumerate().map(|(i, n)| (PlayerId(i as u8), n.clone())).collect::<Vec<_>>());
    report.mark_winners(Some(true));
    let colours = crate::shared::team_colours::TeamColours::load(&vfs);
    let size = window.unwrap_or_else(|| stock::canvas(profile).as_uvec2());

    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(bevy::window::WindowPlugin { primary_window: None, exit_condition: bevy::window::ExitCondition::DontExit, ..default() })
            .set(bevy::render::RenderPlugin { synchronous_pipeline_compilation: true, ..default() })
            .disable::<bevy::gilrs::GilrsPlugin>()
            .disable::<bevy::winit::WinitPlugin>()
            .disable::<bevy::log::LogPlugin>(),
    );
    crate::app::configure_sets(&mut app);
    app.init_state::<AppState>()
        .insert_resource(crate::shared::ui_profile::UiProfile::Armada2)
        .insert_resource(crate::ui::theme::Theme::from(crate::shared::ui_profile::UiProfile::Armada2))
        .insert_resource(colours)
        .insert_resource(crate::shared::mounted::Mounted(vfs))
        .init_resource::<ButtonInput<KeyCode>>()
        .add_plugins((crate::ui::theme::ThemePlugin, AdmiralsLogPlugin))
        .add_systems(Update, aim_log.before(GameSet::Ui));
    if let Some(window) = window {
        app.insert_resource(UiScale(window.y as f32 / 1080.0));
        app.world_mut().spawn((Window { resolution: bevy::window::WindowResolution::new(window.x, window.y), ..default() }, bevy::window::PrimaryWindow));
    }
    let mut image = Image::new_target_texture(size.x, size.y, bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb, None);
    image.asset_usage = RenderAssetUsages::RENDER_WORLD;
    let target = app.world_mut().resource_mut::<Assets<Image>>().add(image);
    let camera = app.world_mut().spawn((Camera2d, Camera { order: 1, clear_color: ClearColorConfig::Custom(Color::BLACK), ..default() },
        RenderTarget::from(target.clone()), Msaa::Off)).id();
    app.insert_resource(CaptureCamera(camera));
    app.world_mut().resource_mut::<NextState<AppState>>().set(AppState::FrontEnd);
    app.finish();
    app.cleanup();
    app.update();
    {
        let mut log = app.world_mut().resource_mut::<AdmiralsLog>();
        log.current = Some(report);
        log.classic = Some(stock::Classic { layout: Arc::new(layout.clone()), profile });
        log.open(OpenLog::Current);
    }
    for _ in 0..16 { app.update(); }
    let frames = Arc::new(Mutex::new(Vec::<Image>::new()));
    let output = Arc::clone(&frames);
    app.world_mut().spawn(Screenshot::image(target)).observe(move |shot: On<ScreenshotCaptured>| {
        output.lock().unwrap().push(shot.image.clone());
    });
    for _ in 0..60 {
        app.update();
        if !frames.lock().unwrap().is_empty() { break; }
    }
    let shot = frames.lock().unwrap().first().cloned().expect("a GPU frame");
    let rgba = shot.try_into_dynamic().expect("GPU image").to_rgba8();
    // The first player button shows its art: not black where the layout puts it (anywhere in the
    // frame when the log is fitted into a game window).
    let r = if window.is_some() { sta_content::admirals_log::Rect { x: 0, y: 0, w: size.x as i32, h: size.y as i32 } } else { layout.player_button(0) };
    let lit = (r.y.max(0)..(r.y + r.h).min(size.y as i32)).flat_map(|y| (r.x.max(0)..(r.x + r.w).min(size.x as i32)).map(move |x| (x, y)))
        .filter(|&(x, y)| rgba.get_pixel(x as u32, y as u32).0[..3].iter().any(|&c| c > 24)).count();
    eprintln!("{profile:?}: lit pixels in the first player button: {lit}");
    assert!(lit > 0, "the player button art is drawn");
    if let Ok(dir) = std::env::var("STA64_LOG_CAPTURE_DIR") {
        std::fs::create_dir_all(&dir).unwrap();
        let fitted = window.map_or_else(String::new, |w| format!("-{}x{}", w.x, w.y));
        rgba.save(std::path::Path::new(&dir).join(format!("admirals-log-{profile:?}{fitted}.png"))).unwrap();
    }
}

#[test]
fn classic_player_buttons_show_the_plain_name_and_the_themed_dialog_adds_the_race() {
    // The engine's player button shows the player name only; STA64's themed dialog and the text
    // export name the race as well.
    let db = fixture();
    let before = WorldView { players: vec![seat(0, false)], ..default() };
    let mut report = Report::new(&before, &db, "t".into(), PlayerId(0), None, None);
    report.set_races(&[(PlayerId(0), "tholians".into())]);
    let (_, name) = report.seats().next().unwrap();
    assert!(!name.contains("tholians"), "{name}");
    let (_, label) = report.labelled_seats().next().unwrap();
    assert!(label.starts_with(name) && label.ends_with("tholians"), "{label}");
    assert!(report.text().contains(&label));
}

// The individual screens (LOG-B). Every number and name is invented.

const SCREEN_LAYOUT: &str = "dialogWinRect = 100 40 300 200\nshipFilterButtonRect = 20 8 60 14\nfilterButtonSpace = 3\n\
shipsArrowUpRect = 280 40 16 16\nshipsArrowDownRect = 280 150 16 16\nshipsScrollAreaRect = 280 56 16 94\n\
classHeaderRect = 10 20 90 12\nclassHeaderX = 4\nstardateHeaderX = 104\nbuiltHeaderX = 154\nlostHeaderX = 204\n\
sortButtonRect = 999 999 30 11\ntally1Data = 3 70 4 21\nbottomY = 190\n";

fn open_screen(profile: Profile, tab: Tab) -> App {
    let mut app = app_with(profile, |app| {
        app.insert_resource(layout_mount_with(SCREEN_LAYOUT)).insert_resource(crate::shared::ui_profile::UiProfile::Armada2);
    });
    app.world_mut().resource_mut::<AdmiralsLog>().open(OpenLog::Current);
    app.world_mut().resource_mut::<AdmiralsLog>().dialog.as_mut().unwrap().tab = tab;
    app.update();
    app
}

fn actions(app: &mut App) -> Vec<Action> {
    app.world_mut().query::<&Action>().iter(app.world()).copied().collect()
}

#[test]
fn the_individual_screens_draw_their_buttons_from_their_own_keys_in_every_classic_profile() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let mut app = open_screen(profile, Tab::Ships);
        let filter = node_of(&mut app, |a| matches!(a, Action::Filter(3)));
        assert_eq!((filter.left, filter.top, filter.width), (px(20 + 3 * 63), px(8), px(60)), "{profile:?}");
        let up = node_of(&mut app, |a| matches!(a, Action::Scroll(Step::Line(-1))));
        assert_eq!((up.left, up.top), (px(280), px(40)), "{profile:?}");
        let n = actions(&mut app).iter().filter(|a| matches!(a, Action::Filter(_))).count();
        assert_eq!(n, 6, "{profile:?}");

        let mut app = open_screen(profile, Tab::Build);
        let sort = node_of(&mut app, |a| matches!(a, Action::Sort(SortKey::Built)));
        assert_eq!((sort.left, sort.top, sort.width, sort.height), (px(154), px(20), px(30), px(11)), "{profile:?}");
        assert!(actions(&mut app).iter().all(|a| !matches!(a, Action::Filter(_))));
    }
}

#[test]
fn tally_has_no_scroll_bar_and_the_themed_dialog_keeps_its_own_lists() {
    let mut app = open_screen(Profile::Sta2Classic, Tab::Tally);
    assert!(actions(&mut app).iter().all(|a| !matches!(a, Action::Scroll(_) | Action::Filter(_) | Action::Sort(_))));
    let mut app = app_with(Profile::Sta2Classic, |app| { app.insert_resource(layout_mount_with(SCREEN_LAYOUT)).insert_resource(crate::shared::ui_profile::UiProfile::Lcars); });
    app.world_mut().resource_mut::<AdmiralsLog>().open(OpenLog::Current);
    app.world_mut().resource_mut::<AdmiralsLog>().dialog.as_mut().unwrap().tab = Tab::Ships;
    app.update();
    assert!(actions(&mut app).iter().all(|a| !matches!(a, Action::Filter(_) | Action::Scroll(_))));
}

#[test]
fn a_filter_press_selects_the_filter_and_resets_the_scroll() {
    let mut app = open_screen(Profile::Sta2Classic, Tab::Ships);
    app.world_mut().resource_mut::<AdmiralsLog>().dialog.as_mut().unwrap().scroll = 0;
    let button = {
        let mut q = app.world_mut().query::<(Entity, &Action)>();
        q.iter(app.world()).find(|(_, a)| matches!(a, Action::Filter(2))).map(|(e, _)| e).unwrap()
    };
    click(&mut app, button);
    let dialog = app.world().resource::<AdmiralsLog>().dialog.as_ref().unwrap().filter;
    assert_eq!(dialog, 2);
}

/// Two seats and a report that watched them: three cruisers of the first, one of the second.
fn records() -> (Arc<ContentDb>, Report, WorldView, impl Fn(u64, Vec<UnitView>) -> WorldView) {
    records_for(Profile::Sta2Classic)
}

fn records_for(profile: Profile) -> (Arc<ContentDb>, Report, WorldView, impl Fn(u64, Vec<UnitView>) -> WorldView) {
    let db = fixture_for(profile);
    let world = |tick, units: Vec<UnitView>| WorldView { tick, players: vec![seat(0, false), seat(1, false)], units, ..default() };
    let before = world(0, vec![ship_view(&db, 1, 0), ship_view(&db, 2, 1), ship_view(&db, 3, 0), ship_view(&db, 4, 0)]);
    let report = Report::new(&before, &db, "Test".into(), PlayerId(0), None, None);
    (db, report, before, world)
}

fn ship_view(db: &ContentDb, id: u32, owner: u8) -> UnitView {
    UnitView {
        id: EntityId(id), def: db.key("fx_cruiser").unwrap(), owner: PlayerId(owner), pos: Vec3::ZERO, heading: (Fixed::ONE, Fixed::ZERO),
        speed: Fixed::ZERO, hull: [Fixed::ONE; 2], shields: [[Fixed::ZERO; 2]; 4],
        flags: UnitFlags::SELECTABLE, progress: None, crew: None, energy: None, autonomy: None,
    }
}

#[test]
fn ships_record_how_they_came_and_ended_and_the_filter_uses_the_class_word() {
    let (db, mut report, before, world) = records_for(Profile::Fo4);
    let hz = u64::from(sta_core::TICK_HZ);
    let tick = hz * 10;
    let after = world(tick, vec![ship_view(&db, 1, 0), ship_view(&db, 4, 0), ship_view(&db, 5, 0)]);
    report.observe(&before, &after, &[
        SimEvent::Built { builder: EntityId(1), id: EntityId(5) },
        SimEvent::Destroyed { id: EntityId(3), by: Some(EntityId(2)), cause: Removal::Exploded },
        SimEvent::Destroyed { id: EntityId(4), by: None, cause: Removal::Decommissioned },
    ], &db);
    let ships = report.ships(PlayerId(0), 0);
    assert_eq!(ships.len(), 4, "the ships of the other seat are not listed");
    let by_born: Vec<_> = ships.iter().map(|s| (s.built, s.end.is_some())).collect();
    assert_eq!(by_born.iter().filter(|(built, _)| *built).count(), 1);
    let lost = ships.iter().find(|s| matches!(s.end, Some((_, ShipEnd::Destroyed(_))))).expect("the lost ship");
    // Before: the entry named the side alone.
    assert!(matches!(&lost.end, Some((_, ShipEnd::Destroyed(Some(by)))) if by.side == "Player 2" && by.name.is_empty() && by.class == lost.class));
    assert_eq!(lost.line_count(), 4, "its heading, how it came, and two lines for its end");
    assert!(ships.iter().any(|s| matches!(s.end, Some((_, ShipEnd::Recycled)))));
    assert_eq!(ships[0].creation_key, report::DEFAULT_CREATION_LABEL, "the engine's default key when the race names none");
    assert_eq!(ships[0].base, "fx_cruiser");
    // The fixture's cruiser names no class word: the smallest-craft word, which the last button takes.
    assert_eq!(report.ships(PlayerId(0), 5).len(), 4);
    assert!(report.ships(PlayerId(0), 1).is_empty());
}

/// A Roots match's world of ships and replacement rows.
fn swap_world(tick: u64, units: Vec<UnitView>, rows: &[RefitRecord]) -> WorldView {
    WorldView { tick, players: vec![seat(0, false), seat(1, false)], units, refit_log: rows.to_vec(), ..default() }
}

/// Seat 0's cruiser 1 and seat 1's cruiser 2 in a Roots match.
fn swap_records() -> (Arc<ContentDb>, Report, WorldView) {
    let db = fixture_for(Profile::Fo4);
    let before = swap_world(0, vec![ship_view(&db, 1, 0), ship_view(&db, 2, 1)], &[]);
    let report = Report::new(&before, &db, "Test".into(), PlayerId(0), None, None);
    (db, report, before)
}

fn scout(db: &ContentDb, id: u32, owner: u8) -> UnitView {
    UnitView { def: db.key(OTHER).unwrap(), ..ship_view(db, id, owner) }
}

/// What the cruisers here turn into.
const OTHER: &str = "fx_frigate";

/// The row of `vessel`, which took the place of `source`: under the entry of cruiser `log`, or one of
/// its own.
fn row(db: &ContentDb, tick: u64, source: u32, vessel: u32, log: u32, origin: LogOrigin) -> RefitRecord {
    let other = db.key(OTHER).unwrap();
    RefitRecord {
        source: EntityId(source), vessel: EntityId(vessel), log_id: EntityId(log),
        entry: if log == vessel { other } else { db.key("fx_cruiser").unwrap() },
        owner: PlayerId(0), definition: other, clock: tick, origin,
    }
}

fn replaced(old: u32, new: u32) -> SimEvent {
    SimEvent::Replaced { old: EntityId(old), new: EntityId(new), select: false }
}

fn hit(target: u32, by: u32) -> SimEvent {
    SimEvent::Hit { target: EntityId(target), by: EntityId(by), weapon: sta_core::ContentKey(0), facing: 0, shield: Fixed::ZERO, hull: Fixed::ONE, at: Vec3::ZERO }
}

fn killed(id: u32, by: u32) -> SimEvent {
    SimEvent::Destroyed { id: EntityId(id), by: Some(EntityId(by)), cause: Removal::Exploded }
}

/// `world` with cruiser and frigate names as the simulation holds them: drawn rows, then texts.
fn named(world: WorldView, drawn: &[(u32, u16, u32)], given: &[(u32, &str)]) -> WorldView {
    let attrs = sta_sim::attrs::AttrsView { names: given.iter().map(|&(id, name)| (EntityId(id), name.to_owned())).collect(), ..default() };
    let craft_names = drawn.iter().map(|&(id, row, repeat)| (EntityId(id), sta_sim::craft_names::CraftName { row, repeat })).collect();
    WorldView { attrs, craft_names, ..world }
}

/// The fixture in Roots, where cruisers and frigates have name lists.
fn named_fixture() -> Arc<ContentDb> {
    let fake = sta_content::fake::db();
    let mut builder = ContentDb::builder().profile(Profile::Fo4).features(Profile::Fo4.features());
    for unit in fake.units() {
        let mut unit = unit.clone();
        match unit.odf.as_str() {
            "fx_cruiser" => unit.stats.possible_craft_names = vec!["Alder".into(), "Birch".into()],
            OTHER => unit.stats.possible_craft_names = vec!["Cedar".into()],
            _ => {}
        }
        builder = builder.unit(unit);
    }
    for weapon in fake.weapons() { builder = builder.weapon(weapon.clone()); }
    Arc::new(builder.build().unwrap())
}

/// The names of the entries of seat 0.
fn entry_names(report: &Report) -> Vec<String> {
    report.ships(PlayerId(0), 0).into_iter().map(|s| s.name).collect()
}

#[test]
fn an_entry_has_the_ships_own_name_and_follows_a_new_one() {
    let db = named_fixture();
    let units = || vec![ship_view(&db, 1, 0), ship_view(&db, 2, 0), ship_view(&db, 3, 0)];
    let before = named(swap_world(0, units(), &[]), &[(1, 1, 0), (2, 1, 1)], &[]);
    let mut report = Report::new(&before, &db, "Test".into(), PlayerId(0), None, None);
    assert_eq!(entry_names(&report), ["Birch", "Birch-A", ""], "the drawn name with its letter; the third has none");
    // A script renames one; the entry has the new name in the same tick, and keeps it after the loss.
    let renamed = named(swap_world(1, units(), &[]), &[(2, 1, 1)], &[(1, "Juniper")]);
    report.observe(&before, &renamed, &[], &db);
    assert_eq!(entry_names(&report), ["Juniper", "Birch-A", ""]);
    let lost = named(swap_world(2, vec![ship_view(&db, 2, 0), ship_view(&db, 3, 0)], &[]), &[(2, 1, 1)], &[]);
    report.observe(&renamed, &lost, &[killed(1, 2)], &db);
    assert_eq!(entry_names(&report), ["Juniper", "Birch-A", ""]);
}

#[test]
fn a_replacement_shows_whether_it_kept_the_name() {
    for (keeps, name) in [(true, "Birch"), (false, "Cedar")] {
        let db = named_fixture();
        let before = named(swap_world(0, vec![ship_view(&db, 1, 0)], &[]), &[(1, 1, 0)], &[]);
        for own_entry in [false, true] {
            let mut report = Report::new(&before, &db, "Test".into(), PlayerId(0), None, None);
            let rows = [row(&db, 1, 1, 3, if own_entry { 3 } else { 1 }, LogOrigin::Built)];
            let world = swap_world(1, vec![scout(&db, 3, 0)], &rows);
            let after = if keeps { named(world, &[], &[(3, "Birch")]) } else { named(world, &[(3, 0, 0)], &[]) };
            report.observe(&before, &after, &[replaced(1, 3)], &db);
            let expected = if own_entry { vec!["Birch", name] } else { vec![name] };
            assert_eq!(entry_names(&report), expected, "keeps {keeps}, own entry {own_entry}");
        }
    }
}

#[test]
fn an_owner_that_stays_does_not_take_its_shared_entrys_name_back() {
    let db = named_fixture();
    let before = named(swap_world(0, vec![ship_view(&db, 4, 0)], &[]), &[(4, 0, 0)], &[]);
    let mut report = Report::new(&before, &db, "Test".into(), PlayerId(0), None, None);
    let rows = [row(&db, 1, 4, 5, 4, LogOrigin::Built)];
    let both = |tick| named(swap_world(tick, vec![ship_view(&db, 4, 0), scout(&db, 5, 0)], &rows), &[(4, 0, 0), (5, 0, 0)], &[]);
    report.observe(&before, &both(1), &[replaced(4, 5)], &db);
    report.observe(&both(1), &both(2), &[], &db);
    assert_eq!(entry_names(&report), ["Cedar"], "the ship named last counts");
}

#[test]
fn the_ships_screen_heads_an_entry_with_the_name_and_the_class() {
    let db = named_fixture();
    let world = named(swap_world(0, vec![ship_view(&db, 1, 0), ship_view(&db, 2, 0)], &[]), &[(1, 0, 0)], &[]);
    let report = Report::new(&world, &db, "Test".into(), PlayerId(0), None, None);
    let class = report.ships(PlayerId(0), 0)[0].class.clone();
    let mut app = open_screen(Profile::Fo4, Tab::Ships);
    app.world_mut().resource_mut::<AdmiralsLog>().current = Some(report);
    app.update();
    let heads: Vec<_> = app.world_mut().query::<&crate::render::sprite_font::SpriteText>().iter(app.world())
        .filter_map(|t| t.text.lines().next().map(str::to_owned)).filter(|l| l.contains(&class)).collect();
    assert_eq!(heads, [format!("Alder ({class})"), format!(" ({class})")]);
}

/// The class, origin and end of each entry of seat 0.
fn entries(report: &Report) -> Vec<(String, LogOrigin, &'static str)> {
    report.ships(PlayerId(0), 0).into_iter().map(|s| (s.base, s.origin, match s.end {
        None => "open",
        Some((_, ShipEnd::Destroyed(_))) => "destroyed",
        Some((_, ShipEnd::Recycled)) => "recycled",
        Some((_, ShipEnd::Became(_))) => "became",
        Some((_, ShipEnd::Taken(..))) => "taken",
        Some((_, ShipEnd::Salvaged)) => "salvaged",
        Some((_, ShipEnd::Gone)) => "gone",
    })).collect()
}

#[test]
fn an_entry_goes_on_through_two_swaps_and_ends_with_the_last_ship() {
    let (db, mut report, before) = swap_records();
    let rows = [row(&db, 1, 1, 3, 1, LogOrigin::Built), row(&db, 2, 3, 4, 1, LogOrigin::Built)];
    let one = swap_world(1, vec![ship_view(&db, 2, 1), scout(&db, 3, 0)], &rows[..1]);
    report.observe(&before, &one, &[replaced(1, 3)], &db);
    let two = swap_world(2, vec![ship_view(&db, 2, 1), scout(&db, 4, 0)], &rows);
    report.observe(&one, &two, &[replaced(3, 4)], &db);
    report.refresh(&two, &db, false);
    assert_eq!(entries(&report), [("fx_cruiser".into(), LogOrigin::Built, "open")]);
    // The last ship kills and is lost: both count for the class the entry was opened with.
    let three = swap_world(3, vec![], &rows);
    report.observe(&two, &three, &[killed(2, 4), killed(4, 2)], &db);
    report.refresh(&three, &db, false);
    assert_eq!(entries(&report), [("fx_cruiser".into(), LogOrigin::Built, "destroyed")]);
    let tally = report.tally_rows(PlayerId(0));
    assert_eq!(tally.iter().map(|t| (t.built, t.lost, t.kills, t.destroyed)).collect::<Vec<_>>(), [(1, 1, 1, 1)], "one entry, one ship built");
}

#[test]
fn both_swaps_of_one_tick_are_taken_in() {
    let (db, mut report, before) = swap_records();
    let rows = [row(&db, 1, 1, 3, 1, LogOrigin::Built), row(&db, 1, 3, 4, 4, LogOrigin::Fused)];
    let after = swap_world(1, vec![ship_view(&db, 2, 1), scout(&db, 4, 0)], &rows);
    report.observe(&before, &after, &[replaced(1, 3), replaced(3, 4)], &db);
    report.refresh(&after, &db, false);
    assert_eq!(entries(&report), [("fx_cruiser".into(), LogOrigin::Built, "open"), (OTHER.into(), LogOrigin::Fused, "open")]);
}

#[test]
fn a_registered_replacement_opens_a_built_entry_and_leaves_the_old_one_without_an_end() {
    for origin in [LogOrigin::Built, LogOrigin::Evolved, LogOrigin::Fused, LogOrigin::Separated, LogOrigin::Taken, LogOrigin::Assimilated] {
        let (db, mut report, before) = swap_records();
        let rows = [row(&db, 1, 1, 3, 3, origin)];
        let after = swap_world(1, vec![ship_view(&db, 2, 1), scout(&db, 3, 0)], &rows);
        report.observe(&before, &after, &[replaced(1, 3)], &db);
        report.refresh(&after, &db, false);
        assert_eq!(entries(&report), [("fx_cruiser".into(), LogOrigin::Built, "open"), (OTHER.into(), origin, "open")]);
        assert_eq!(report.ships(PlayerId(0), 0)[1].line_count(), if matches!(origin, LogOrigin::Taken | LogOrigin::Assimilated) { 1 } else { 2 });
        let built = report.build_rows(PlayerId(0), most(SortKey::Built));
        assert_eq!(built.iter().map(|r| (r.built, r.lost)).collect::<Vec<_>>(), [(1, 0), (1, 0)], "the engine counts entries");
        // Retired later, the new ship is recycled like any other.
        let gone = swap_world(2, vec![ship_view(&db, 2, 1)], &rows);
        report.observe(&after, &gone, &[], &db);
        report.refresh(&gone, &db, false);
        assert_eq!(entries(&report)[1].2, "recycled");
        assert_eq!(entries(&report)[0].2, "open");
    }
}

#[test]
fn a_replacement_lost_in_the_tick_it_came_ends_the_entry() {
    let (db, mut report, before) = swap_records();
    let after = swap_world(1, vec![ship_view(&db, 2, 1)], &[row(&db, 1, 1, 3, 1, LogOrigin::Built)]);
    report.observe(&before, &after, &[replaced(1, 3), killed(3, 2)], &db);
    report.refresh(&after, &db, false);
    assert_eq!(entries(&report), [("fx_cruiser".into(), LogOrigin::Built, "destroyed")]);
}

#[test]
fn an_owner_that_stays_shares_its_entry_and_the_later_end_counts() {
    let (db, mut report, before) = swap_records();
    let rows = [row(&db, 1, 1, 3, 1, LogOrigin::Built)];
    let both = swap_world(1, vec![ship_view(&db, 1, 0), ship_view(&db, 2, 1), scout(&db, 3, 0)], &rows);
    report.observe(&before, &both, &[replaced(1, 3)], &db);
    let one = swap_world(2, vec![ship_view(&db, 1, 0), ship_view(&db, 2, 1)], &rows);
    report.observe(&both, &one, &[killed(3, 2)], &db);
    report.refresh(&one, &db, false);
    assert_eq!(entries(&report), [("fx_cruiser".into(), LogOrigin::Built, "destroyed")]);
    let none = swap_world(3, vec![ship_view(&db, 2, 1)], &rows);
    report.observe(&one, &none, &[], &db);
    report.refresh(&none, &db, false);
    assert_eq!(entries(&report), [("fx_cruiser".into(), LogOrigin::Built, "recycled")]);
}

#[test]
fn a_replacement_that_was_not_let_in_is_not_recycled() {
    let (db, mut report, before) = swap_records();
    let rows = [row(&db, 1, 1, 3, 3, LogOrigin::Built)];
    // On its way in and out again it belongs to nobody.
    let flying = swap_world(1, vec![ship_view(&db, 1, 0), ship_view(&db, 2, 1), scout(&db, 3, 200)], &rows);
    report.observe(&before, &flying, &[replaced(1, 3)], &db);
    report.refresh(&flying, &db, false);
    let gone = swap_world(2, before.units.clone(), &rows);
    report.observe(&flying, &gone, &[], &db);
    report.refresh(&gone, &db, false);
    assert_eq!(entries(&report)[1], (OTHER.into(), LogOrigin::Built, "open"));
}

#[test]
fn a_refused_replacement_between_two_samples_is_not_recycled() {
    let (db, mut report, before) = swap_records();
    let rows = [row(&db, 1, 1, 3, 3, LogOrigin::Built)];
    let flying = swap_world(1, vec![ship_view(&db, 1, 0), ship_view(&db, 2, 1), scout(&db, 3, 200)], &rows);
    report.observe(&before, &flying, &[replaced(1, 3)], &db);
    let gone = swap_world(2, before.units.clone(), &rows);
    report.observe(&flying, &gone, &[], &db);
    report.refresh(&gone, &db, false);
    assert_eq!(entries(&report)[1], (OTHER.into(), LogOrigin::Built, "open"));
}

#[test]
fn a_ship_replaced_by_something_without_an_entry_is_not_recycled() {
    let (db, mut report, before) = swap_records();
    let moon = UnitView { def: db.key("fx_moon").unwrap(), ..ship_view(&db, 3, 0) };
    let after = swap_world(1, vec![ship_view(&db, 2, 1), moon], &[]);
    report.observe(&before, &after, &[replaced(1, 3)], &db);
    report.refresh(&after, &db, false);
    assert_eq!(entries(&report), [("fx_cruiser".into(), LogOrigin::Built, "open")]);
}

#[test]
fn a_loaded_match_goes_on_under_the_same_entries() {
    let (db, mut report, _) = swap_records();
    let rows = [row(&db, 40, 1, 3, 1, LogOrigin::Built), row(&db, 50, 1, 4, 4, LogOrigin::Separated)];
    let saved = swap_world(300, vec![scout(&db, 3, 0), scout(&db, 4, 0)], &rows);
    let next = WorldView { tick: 301, ..saved.clone() };
    report.observe(&saved, &next, &[], &db);
    assert_eq!(entries(&report), [("fx_cruiser".into(), LogOrigin::Built, "open"), (OTHER.into(), LogOrigin::Separated, "open")]);
}

#[test]
fn ships_the_engine_changes_end_and_start_with_the_same_word() {
    let db = fixture();
    let world = |tick, units| WorldView { tick, players: vec![seat(0, false), seat(1, false)], units, ..default() };
    let ids = |ids: &[u32]| ids.iter().map(|&id| EntityId(id)).collect::<Vec<_>>();
    for (how, old, new) in [
        (LogOrigin::Evolved, vec![1], vec![5]),
        (LogOrigin::Fused, vec![1, 3], vec![5]),
        (LogOrigin::Separated, vec![1], vec![5, 6]),
    ] {
        let before = world(0, old.iter().map(|&id| ship_view(&db, id, 0)).collect());
        let mut report = Report::new(&before, &db, "Test".into(), PlayerId(0), None, None);
        let after = world(1, new.iter().map(|&id| scout(&db, id, 0)).collect());
        let mut events = Vec::new();
        // Only an evolver's product is reported as built.
        if how == LogOrigin::Evolved { events.push(SimEvent::Built { builder: EntityId(1), id: EntityId(5) }); }
        events.push(SimEvent::Transformed { old: ids(&old), new: ids(&new), how });
        events.extend(old.iter().map(|&id| replaced(id, 5)));
        report.observe(&before, &after, &events, &db);
        report.refresh(&after, &db, false);
        let (gone, came): (Vec<_>, Vec<_>) = entries(&report).into_iter().partition(|e| e.0 == "fx_cruiser");
        assert_eq!((gone.len(), came.len()), (old.len(), new.len()));
        assert!(gone.iter().all(|e| e.2 == "became") && came.iter().all(|e| e.1 == how && e.2 == "open"), "{how:?}");
        assert_eq!(report.build_rows(PlayerId(0), most(SortKey::Built)).iter().map(|r| r.built).sum::<u32>(), (old.len() + new.len()) as u32);
    }
}

#[test]
fn a_swap_nothing_describes_keeps_the_entry() {
    let (db, mut report, before, world) = records();
    let after = world(1, vec![ship_view(&db, 2, 1), ship_view(&db, 3, 0), ship_view(&db, 4, 0), scout(&db, 7, 0)]);
    report.observe(&before, &after, &[replaced(1, 7)], &db);
    report.refresh(&after, &db, false);
    let ships = report.ships(PlayerId(0), 0);
    assert_eq!(ships.len(), 3);
    assert!(ships.iter().all(|s| s.end.is_none() && s.base == "fx_cruiser"));
}

#[test]
fn a_producer_used_up_by_its_product_is_recycled() {
    let (db, mut report, before) = swap_records();
    let after = swap_world(1, vec![ship_view(&db, 2, 1), scout(&db, 5, 0)], &[]);
    report.observe(&before, &after, &[SimEvent::Built { builder: EntityId(1), id: EntityId(5) }, replaced(1, 5)], &db);
    report.refresh(&after, &db, false);
    assert_eq!(entries(&report), [("fx_cruiser".into(), LogOrigin::Built, "recycled"), (OTHER.into(), LogOrigin::Built, "open")]);
}

#[test]
fn a_race_names_its_own_commissioned_and_recycled_keys_up_to_32_characters() {
    let (db, mut report, before, world) = records();
    let long = "MADE_UP_LABEL_KEY_THAT_RUNS_PAST_THE_LIMIT";
    let db = Arc::new(ContentDb::clone(&db).with_race_log_labels(vec![("fx".into(), sta_content::RaceLogLabels { creation: Some(long.into()), recycled: None })]));
    report.set_races(&[(PlayerId(0), "fx".into())]);
    let after = world(1, before.units.clone());
    report.observe(&before, &after, &[], &db);
    let ship = &report.ships(PlayerId(0), 0)[0];
    assert_eq!(ship.creation_key, long.chars().take(32).collect::<String>());
    assert_eq!(ship.recycled_key, report::DEFAULT_RECYCLED_LABEL);
}

#[test]
fn build_rows_sort_and_a_later_loss_is_another_battle() {
    let (db, mut report, before, world) = records();
    let hz = u64::from(sta_core::TICK_HZ);
    let mut view = before.clone();
    // Own ship 3 and 4 lost to the rival within 5 seconds, ship 1 lost after more than five minutes of quiet.
    for (second, id) in [(10, 3), (15, 4), (316, 1)] {
        let next = world(second * hz, view.units.iter().filter(|u| u.id != EntityId(id)).cloned().collect());
        report.observe(&view, &next, &[hit(id, 2), killed(id, 2)], &db);
        view = next;
    }
    let rows = report.battle_rows(PlayerId(0));
    assert_eq!(rows.iter().map(|r| (r.number, r.own, r.enemy)).collect::<Vec<_>>(), [(2, 1, 0), (1, 2, 0)], "latest first");
    let tally = report.tally_rows(PlayerId(0));
    assert_eq!(tally.iter().map(|r| (r.lost, r.destroyed)).collect::<Vec<_>>(), [(3, 3)]);
    assert_eq!(report.tally_rows(PlayerId(1))[0].kills, 3, "the killer's class gets the kills");
    let e = report.effectiveness(PlayerId(1));
    assert_eq!(e.rating, Some(100));
    assert_eq!(e.versus, [("Player 1".to_owned(), 3, 0)]);
    assert_eq!(report.effectiveness(PlayerId(0)).rating, Some(0));
    assert_eq!(report.build_rows(PlayerId(0), most(SortKey::Lost))[0].lost, 3);
}

/// A mount with the layout and the given pictures (each a plain picture of its size).
fn layout_mount_with_art(layout: &str, art: &[(&str, u32, u32)]) -> crate::shared::mounted::Mounted {
    let dir = std::env::temp_dir().join(format!("sta64_adlog_art_{}_{:?}", std::process::id(), std::thread::current().id()));
    let _ = std::fs::remove_dir_all(&dir);
    let file = dir.join("Data/odf/made_up/AdmiralsLog.odf");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, layout).unwrap();
    for (path, w, h) in art {
        let path = dir.join("Data").join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        image::RgbaImage::from_pixel(*w, *h, image::Rgba([200, 150, 100, 255])).save(&path).unwrap();
    }
    crate::shared::mounted::Mounted(sta_vfs::Vfs::mount_install(&dir, None).unwrap())
}

fn open_screen_with_art(profile: Profile, tab: Tab, layout: &str, art: &[(&str, u32, u32)]) -> App {
    let mounted = layout_mount_with_art(layout, art);
    let mut app = app_with(profile, |app| {
        app.init_resource::<Assets<Image>>().insert_resource(mounted).insert_resource(crate::shared::ui_profile::UiProfile::Armada2);
    });
    app.world_mut().resource_mut::<AdmiralsLog>().open(OpenLog::Current);
    app.world_mut().resource_mut::<AdmiralsLog>().dialog.as_mut().unwrap().tab = tab;
    app.update();
    app
}

const OVERLAY_LAYOUT: &str = "verticalOverlay = \"art/v.png\"\nvertOverlayRect_0 = 10 20 3 1\nvertOverlayRect_1 = 50 60 0 5\n\
generalTextColor = 2.0 -1 0.5\ntallyEffectivenessRect = 5 100 200 40\n";

#[test]
fn overlays_keep_their_own_size_are_cut_to_their_rectangle_and_come_last_in_every_classic_profile() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let mut app = open_screen_with_art(profile, Tab::Tally, &format!("{SCREEN_LAYOUT}{OVERLAY_LAYOUT}"), &[("art/v.png", 4, 2)]);
        let mut cuts = app.world_mut().query_filtered::<(Entity, &Node, &Children, &ChildOf), With<stock::OverlayCut>>();
        let found: Vec<_> = cuts.iter(app.world()).map(|(e, n, c, p)| (e, n.clone(), c[0], p.parent())).collect();
        // Before: the rectangle with no width drew the picture at its own size, and both were stretched.
        assert_eq!(found.len(), 1, "{profile:?}: a rectangle with no width draws nothing");
        let (cut, node, picture, parent) = found[0].clone();
        assert_eq!((node.left, node.top, node.width, node.height), (px(10), px(20), px(3), px(1)), "{profile:?}");
        assert_eq!(node.overflow, Overflow::clip(), "{profile:?}: cut to the rectangle");
        let pic = app.world().get::<Node>(picture).unwrap();
        assert_eq!((pic.left, pic.top, pic.width, pic.height), (px(0), px(0), px(4), px(2)), "{profile:?}: the picture's own size, not stretched");
        assert!(app.world().get::<ImageNode>(picture).is_some());
        let siblings: Vec<Entity> = app.world().get::<Children>(parent).unwrap().iter().collect();
        let mut eff = app.world_mut().query_filtered::<Entity, With<stock::TallyEffectiveness>>();
        let eff = eff.single(app.world()).unwrap();
        let pos = |e: Entity| siblings.iter().position(|&s| s == e).unwrap();
        assert!(pos(cut) > pos(eff), "{profile:?}: drawn over the effectiveness text");
        assert_eq!(pos(cut), siblings.len() - 1, "{profile:?}: drawn last");
    }
}

#[test]
fn the_effectiveness_text_takes_the_general_text_colour_wrapped_as_the_engine_converts_it() {
    let mut app = open_screen_with_art(Profile::Fo4, Tab::Tally, &format!("{SCREEN_LAYOUT}{OVERLAY_LAYOUT}"), &[]);
    let mut q = app.world_mut().query_filtered::<&Children, With<stock::TallyEffectiveness>>();
    let text = q.single(app.world()).unwrap()[0];
    let colour = app.world().get::<crate::render::sprite_font::SpriteText>(text).unwrap().color;
    // Before: the selected player's colour. Each part times 255, truncated, low eight bits.
    assert_eq!(colour, Color::srgb_u8(254, 1, 127));
}

#[test]
fn the_timeline_legend_keeps_the_engines_default_label_colour() {
    let layout = format!("{LAYOUT}generalTextColor = 0 1 0\ntimeLineArea = 20 30 200 80\ntimeLineTextArea = 0 0 100 14\n");
    let mut app = open_screen_with_art(Profile::Fo4, Tab::Timeline, &layout, &[]);
    let colours: Vec<Color> = app.world_mut().query::<&crate::render::sprite_font::SpriteText>().iter(app.world())
        .filter(|t| t.color == stock::LEGEND_COLOUR || t.color == Color::srgb_u8(0, 255, 0)).map(|t| t.color).collect();
    // Before: the legend took the general text colour.
    assert!(!colours.is_empty() && colours.iter().all(|c| *c == stock::LEGEND_COLOUR), "{colours:?}");
}

/// Each place has its own battle, which a hit opens. A target counts once in five minutes, and a battle is over after
/// five minutes without a new fighter or a loss.
#[test]
fn battles_are_kept_by_place_until_it_is_quiet() {
    let fake = fixture();
    let mut world_def = sta_content::UnitDef::new("fx_world", "planet");
    world_def.planet_role = Some(sta_content::PlanetRole::Producer);
    let mut builder = ContentDb::builder().profile(Profile::Sta2Classic).features(Profile::Sta2Classic.features()).unit(world_def);
    for unit in fake.units() { builder = builder.unit(unit.clone()); }
    for weapon in fake.weapons() { builder = builder.weapon(weapon.clone()); }
    let db = Arc::new(builder.build().unwrap());
    let at = |id, owner, x: f32| UnitView { pos: Vec3::from_f32([x, 0.0, 0.0]), ..ship_view(&db, id, owner) };
    let planet = |id, x| UnitView { def: db.key("fx_world").unwrap(), ..at(id, 255, x) };
    let units = |gone: &[u32]| [at(1, 0, 0.0), at(2, 1, 0.0), at(3, 0, 5000.0), at(4, 1, 5000.0), planet(8, 100.0), planet(9, 4000.0)]
        .into_iter().filter(|u| !gone.contains(&u.id.0)).collect::<Vec<_>>();
    let view = |second: u64, gone: &[u32]| WorldView { tick: second * u64::from(sta_core::TICK_HZ), players: vec![seat(0, false), seat(1, false)], units: units(gone), ..default() };
    let rows = |report: &Report| report.battle_rows(PlayerId(0)).iter().map(|r| (r.number, r.own, r.enemy)).collect::<Vec<_>>();

    let views = [view(0, &[]), view(10, &[]), view(20, &[3, 4]), view(309, &[3, 4]), view(311, &[1, 3, 4])];
    let mut report = Report::new(&views[0], &db, "Test".into(), PlayerId(0), None, None);
    report.observe(&views[0], &views[1], &[hit(1, 2), hit(3, 4)], &db);
    assert_eq!(rows(&report), [(2, 0, 0), (1, 0, 0)], "one at each planet, before anybody is lost");
    // A ship nobody destroyed is no loss of the battle.
    report.observe(&views[1], &views[2], &[killed(4, 3), SimEvent::Destroyed { id: EntityId(3), by: None, cause: Removal::Exploded }], &db);
    assert_eq!(rows(&report), [(2, 0, 1), (1, 0, 0)]);
    // The same target within five minutes neither opens a battle nor keeps one going.
    report.observe(&views[2], &views[3], &[hit(1, 2)], &db);
    assert_eq!(rows(&report).len(), 2);
    report.observe(&views[3], &views[4], &[hit(2, 1), killed(1, 2)], &db);
    assert_eq!(rows(&report), [(3, 1, 0), (2, 0, 1), (1, 0, 0)], "the first one was over");
}

/// Stock Armada II lists a ship boarders took as taken, or assimilated, and opens an entry for its new owner. What the
/// Fleet Operations hooks write is not read: the entry goes on.
#[test]
fn a_ship_boarders_took_changes_lists() {
    for (race, how, key) in [("fx", LogOrigin::Taken, "ADM_TAKEN_BY"), ("Borg", LogOrigin::Assimilated, "ADM_ASSIM_BY")] {
        assert_eq!(report::taken_label(how).0, key);
        let (db, mut report, before, world) = records();
        let boarded = |by, race: &str| SimEvent::Boarded { id: EntityId(3), by: PlayerId(by), race: race.to_owned() };
        let units = |owner| vec![ship_view(&db, 1, 0), ship_view(&db, 2, 1), ship_view(&db, 3, owner), ship_view(&db, 4, 0)];
        let theirs = world(1, units(1));
        report.observe(&before, &theirs, &[hit(3, 2), boarded(1, race)], &db);
        report.refresh(&theirs, &db, false);
        let ended: Vec<_> = report.ships(PlayerId(0), 0).into_iter().filter_map(|s| s.end).collect();
        assert!(matches!(&ended[..], [(1, ShipEnd::Taken(by, h))] if by == "Player 2" && *h == how), "{race}");
        let list = report.ships(PlayerId(1), 0);
        assert_eq!(list.iter().map(|s| (s.origin, s.end.is_some())).collect::<Vec<_>>(), [(LogOrigin::Built, false), (how, false)]);
        assert_eq!(report.build_rows(PlayerId(1), most(SortKey::Built))[0].built, 2, "every entry counts as built");
        assert_eq!(report.battle_rows(PlayerId(0)).iter().map(|r| (r.own, r.enemy)).collect::<Vec<_>>(), [(1, 0)], "a loss of the battle");
        // Taken back, and lost for good: each time it is another entry.
        let ours = world(2, units(0));
        report.observe(&theirs, &ours, &[boarded(0, "fx")], &db);
        let gone = world(3, before.units.iter().filter(|u| u.id != EntityId(3)).cloned().collect());
        report.observe(&ours, &gone, &[killed(3, 2)], &db);
        report.refresh(&gone, &db, false);
        assert_eq!(entries(&report).iter().map(|e| e.2).collect::<Vec<_>>(), ["open", "taken", "open", "destroyed"], "{race}");
        assert!(matches!(report.ships(PlayerId(1), 0)[1].end, Some((2, ShipEnd::Taken(..)))));
    }
    for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let (db, mut report, before, world) = records_for(profile);
        let after = world(1, vec![ship_view(&db, 1, 0), ship_view(&db, 2, 1), ship_view(&db, 3, 1), ship_view(&db, 4, 0)]);
        report.observe(&before, &after, &[SimEvent::Boarded { id: EntityId(3), by: PlayerId(1), race: "fx".into() }], &db);
        report.refresh(&after, &db, false);
        assert!(entries(&report).iter().all(|e| e.2 == "open"), "{profile:?}");
        assert_eq!(report.ships(PlayerId(1), 0).len(), 1, "{profile:?}");
    }
}

/// Stock Armada II: a ship destroyed on its way to be taken apart is a loss; only one that got there is recycled.
#[test]
fn a_ship_destroyed_before_its_decommission_is_done_is_a_loss() {
    for (profile, ended) in [(Profile::Sta2Classic, "destroyed"), (Profile::Fo3, "recycled"), (Profile::FleetOps4, "recycled"), (Profile::Fo4, "recycled")] {
        let (db, mut report, before, world) = records_for(profile);
        let after = world(1, before.units.iter().filter(|u| u.id != EntityId(3)).cloned().collect());
        report.observe(&before, &after, &[SimEvent::Destroyed { id: EntityId(3), by: Some(EntityId(2)), cause: Removal::Decommissioned }], &db);
        assert_eq!(entries(&report)[1].2, ended, "{profile:?}");
        let done = world(2, after.units.iter().filter(|u| u.id != EntityId(4)).cloned().collect());
        report.observe(&after, &done, &[], &db);
        report.refresh(&done, &db, false);
        assert_eq!(entries(&report)[2].2, "recycled", "{profile:?}: the order's own end");
    }
}

#[test]
fn a_derelict_brought_home_is_salvaged_and_an_unlinked_script_swap_leaves_no_end() {
    use sta_sim::event::Departure;
    for (how, ended) in [(Departure::Salvaged, "salvaged"), (Departure::Replaced, "open")] {
        let (db, mut report, before, world) = records();
        let after = world(1, before.units.iter().filter(|u| u.id != EntityId(3)).cloned().collect());
        report.observe(&before, &after, &[SimEvent::Departed { id: EntityId(3), how }], &db);
        report.refresh(&after, &db, false);
        assert_eq!(entries(&report)[1].2, ended);
    }
}

/// The log of a save goes on: everything recorded before is there, and the next tick adds to it.
#[test]
fn a_saved_log_goes_on_after_the_load() {
    let (db, mut report, before, world) = records();
    let after = world(1, before.units.iter().filter(|u| u.id != EntityId(3)).cloned().collect());
    report.observe(&before, &after, &[
        hit(3, 2), killed(3, 2), SimEvent::Delivered { player: PlayerId(0), resource: 0, amount: Fixed::from_f64(45.5) },
        SimEvent::Boarded { id: EntityId(4), by: PlayerId(1), race: "fx".into() },
    ], &db);
    report.refresh(&after, &db, true);
    let text = serde_json::to_string(report.save().json()).unwrap();
    let saved = SavedLog::read(&serde_json::from_str(&text).unwrap()).expect("a log");
    let mut loaded = Report::new(&after, &db, "Test".into(), PlayerId(0), None, None);
    assert_ne!(loaded.save(), saved);
    loaded.restore(&saved, &db);
    assert_eq!(loaded.save(), report.save());
    let next = world(2, after.units.iter().filter(|u| u.id != EntityId(2)).cloned().collect());
    for log in [&mut report, &mut loaded] {
        log.observe(&after, &next, &[hit(2, 1), killed(2, 1)], &db);
        log.refresh(&next, &db, true);
    }
    assert_eq!(loaded.text(), report.text());
    assert_eq!(entries(&loaded), entries(&report));
    assert_eq!(loaded.battle_rows(PlayerId(0)).len(), 1, "the same battle");
    // A log of other seats is not this match's.
    let mut other = Report::new(&WorldView { players: vec![seat(0, false)], ..default() }, &db, "Test".into(), PlayerId(0), None, None);
    let fresh = other.save();
    other.restore(&saved, &db);
    assert_eq!(other.save(), fresh);
}

/// The match's log takes in the loaded one before it follows the next tick.
#[test]
fn the_running_log_takes_in_the_loaded_one() {
    let mut app = app_with(Profile::Sta2Classic, |app| {
        let view = app.world().resource::<SimLink>().real_curr().clone();
        app.add_plugins(crate::sim_link::SimLinkPlugin)
            .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(std::time::Duration::from_secs_f64(4.0 / f64::from(sta_sim::TICK_HZ))))
            .insert_resource(SimLink::new(Box::new(Deliveries(view)), Box::new(LocalRouter::new()), PlayerId(0)));
    });
    for _ in 0..3 { app.update(); }
    let view = app.world().resource::<SimLink>().real_curr().clone();
    let db = app.world().resource::<ContentRes>().0.clone();
    let mut log = app.world_mut().resource_mut::<AdmiralsLog>();
    let saved = log.saved().expect("a log runs");
    log.current = Some(Report::new(&view, &db, "Loaded".into(), PlayerId(0), None, None));
    log.load(Some(saved.clone()));
    // A tick of the world the save replaced is not the loaded log's.
    let old = |tick| Arc::new(WorldView { tick, ..WorldView::clone(&view) });
    app.world_mut().resource_mut::<SteppedTicks>().0.push(crate::sim_link::SteppedTick { before: old(900), after: old(901), events: Vec::new() });
    let log = app.world().resource::<AdmiralsLog>();
    assert_eq!(log.saved(), Some(saved), "a save right after the load has it too");
    for _ in 0..3 { app.update(); }
    let tick = app.world().resource::<SimLink>().real_curr().tick;
    assert!(tick > view.tick);
    let text = app.world().resource::<AdmiralsLog>().current.as_ref().unwrap().text();
    assert!(text.contains(&format!("{} gathered", tick * (tick + 1) / 2)), "{text}");
}

/// Taken and destroyed in one tick, a ship is its new owner's loss, like the entry that ends.
#[test]
fn a_ship_taken_and_destroyed_in_one_tick_is_the_new_owners_loss() {
    let (db, mut report, before, world) = records();
    let after = world(1, before.units.iter().filter(|u| u.id != EntityId(3)).cloned().collect());
    report.observe(&before, &after, &[SimEvent::Boarded { id: EntityId(3), by: PlayerId(1), race: "fx".into() }, killed(3, 1)], &db);
    report.refresh(&after, &db, false);
    let lost = |report: &Report, id| report.build_rows(PlayerId(id), most(SortKey::Built)).iter().map(|r| r.lost).sum::<u32>();
    assert_eq!((lost(&report, 0), lost(&report, 1)), (0, 1));
    assert_eq!(entries(&report)[1].2, "taken");
    assert!(matches!(report.ships(PlayerId(1), 0)[1].end, Some((1, ShipEnd::Destroyed(Some(_))))));
}

/// A ship that comes without being built has its entry at once, and one that is lost before the next sample is listed;
/// what is still in the world after its end opens no second entry.
#[test]
fn a_ship_that_was_never_built_is_listed_in_the_tick_it_comes() {
    let (db, mut report, before, world) = records();
    let mut units = before.units.clone();
    units.push(ship_view(&db, 5, 0));
    let came = world(1, units);
    report.observe(&before, &came, &[SimEvent::Spawned { id: EntityId(5) }], &db);
    assert_eq!(report.ships(PlayerId(0), 0).len(), 4);
    let lost = WorldView { tick: 2, ..came.clone() };
    report.observe(&came, &lost, &[killed(5, 2)], &db);
    report.refresh(&lost, &db, false);
    assert_eq!(entries(&report).iter().map(|e| e.2).collect::<Vec<_>>(), ["open", "open", "open", "destroyed"]);
    assert_eq!(report.build_rows(PlayerId(0), most(SortKey::Built))[0].built, 4);
}

/// Boarders take a ship and it becomes another class for its new owner in the same tick: the new entry goes on.
#[test]
fn a_taken_ship_that_changes_class_goes_on_under_its_new_entry() {
    let (db, mut report, before, world) = records();
    let after = world(1, vec![ship_view(&db, 1, 0), ship_view(&db, 2, 1), ship_view(&db, 4, 0), scout(&db, 6, 1)]);
    report.observe(&before, &after, &[
        SimEvent::Boarded { id: EntityId(3), by: PlayerId(1), race: "fx".into() }, SimEvent::Spawned { id: EntityId(6) }, replaced(3, 6),
    ], &db);
    report.refresh(&after, &db, false);
    assert_eq!(entries(&report)[1].2, "taken");
    let list = report.ships(PlayerId(1), 0);
    assert_eq!(list.iter().map(|s| (s.origin, s.end.is_some())).collect::<Vec<_>>(), [(LogOrigin::Built, false), (LogOrigin::Taken, false)]);
}

// How the log looks (fix/admirals-log-look). Every name and number is invented.

fn press(app: &mut App, want: impl Fn(&Action) -> bool) {
    let button = {
        let mut q = app.world_mut().query::<(Entity, &Action)>();
        q.iter(app.world()).find(|(_, a)| want(a)).map(|(e, _)| e).expect("button drawn")
    };
    click(app, button);
}

#[test]
fn a_second_press_on_a_build_column_turns_the_order_round_and_another_column_keeps_the_direction() {
    let mut app = open_screen(Profile::Sta2Classic, Tab::Build);
    let sort = |app: &App| app.world().resource::<AdmiralsLog>().dialog.as_ref().unwrap().sort;
    assert_eq!(sort(&app), BuildSort { key: SortKey::Stardate, ascending: true }, "the screen opens by date, earliest first");
    press(&mut app, |a| matches!(a, Action::Sort(SortKey::Stardate)));
    // Before: a press only chose the column.
    assert_eq!(sort(&app), BuildSort { key: SortKey::Stardate, ascending: false });
    press(&mut app, |a| matches!(a, Action::Sort(SortKey::Lost)));
    assert_eq!(sort(&app), BuildSort { key: SortKey::Lost, ascending: false });
    press(&mut app, |a| matches!(a, Action::Sort(SortKey::Lost)));
    assert_eq!(sort(&app), BuildSort { key: SortKey::Lost, ascending: true });
}

#[test]
fn a_player_buttons_second_line_follows_the_kind_of_match() {
    let db = fixture();
    let player = |id: u8, team: u8, relations: &[(u8, Relation)]| PlayerView {
        team: TeamId(team), relations: relations.iter().map(|&(id, r)| (PlayerId(id), r)).collect(), ..seat(id, false)
    };
    // Seats 0 and 1 share a team, seat 2 stands alone.
    let teams = WorldView { players: vec![
        player(0, 4, &[(1, Relation::Ally), (2, Relation::Enemy)]), player(1, 4, &[]), player(2, 7, &[]),
    ], ..default() };
    let mut report = Report::new(&teams, &db, "t".into(), PlayerId(0), None, None);
    // Before: every match showed the team.
    assert_eq!([0, 1, 2].map(|id| report.second_line(PlayerId(id))), [SecondLine::Team(5), SecondLine::Team(5), SecondLine::Team(8)]);
    report.campaign = true;
    let standing = |r| SecondLine::Standing(Some(r));
    assert_eq!([0, 1, 2].map(|id| report.second_line(PlayerId(id))), [standing(Relation::Ally), standing(Relation::Ally), standing(Relation::Enemy)],
        "a campaign mission says how each side stands to the player");
    // A match without teams does so too, whatever it is.
    let alone = WorldView { players: vec![player(0, 0, &[(1, Relation::Neutral), (2, Relation::Ally)]), player(1, 1, &[]), player(2, 2, &[])], ..default() };
    let report = Report::new(&alone, &db, "t".into(), PlayerId(0), None, None);
    assert_eq!([1, 2].map(|id| report.second_line(PlayerId(id))), [standing(Relation::Neutral), standing(Relation::Ally)]);
    let watcher = Report::new(&alone, &db, "t".into(), PlayerId(9), None, None);
    assert_eq!(watcher.second_line(PlayerId(1)), SecondLine::Standing(None), "the local player has no seat");
}

#[test]
fn the_second_line_has_a_text_of_its_own_for_every_standing() {
    let keys: Vec<_> = [
        SecondLine::Team(3), SecondLine::Standing(Some(Relation::Ally)), SecondLine::Standing(Some(Relation::Neutral)),
        SecondLine::Standing(Some(Relation::Enemy)), SecondLine::Standing(None),
    ].map(stock::second_line_label).to_vec();
    assert_eq!(keys.iter().map(|k| k.2).collect::<Vec<_>>(), [Some(3), None, None, None, None], "only the team line has a number");
    let mut names: Vec<_> = keys.iter().map(|k| k.0).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), 5);
}

#[test]
fn a_mods_own_picture_comes_before_the_png_of_the_game_below_it() {
    let files = || stock::candidates("art/one.bmp", true);
    // Mount 0 is the mod, mount 1 the game.
    let mount = |bmp: Option<usize>, png: Option<usize>| move |file: &str| if file.ends_with(".png") { png } else { bmp };
    // Before: the `.png` was looked for in every mount first.
    assert_eq!(stock::by_mount(files(), mount(Some(0), Some(1))), ["art/one.bmp", "art/one.png"]);
    assert_eq!(stock::by_mount(files(), mount(Some(0), Some(0))), ["art/one.png", "art/one.bmp"], "at one place the .png is tried first");
    assert_eq!(stock::by_mount(files(), mount(Some(1), Some(0))), ["art/one.png", "art/one.bmp"]);
    assert_eq!(stock::by_mount(files(), mount(Some(1), None)), ["art/one.bmp"]);
    assert!(stock::by_mount(files(), mount(None, None)).is_empty());
}

#[test]
fn a_lost_ships_entry_names_the_craft_that_destroyed_it() {
    let db = named_fixture();
    let units = || vec![ship_view(&db, 1, 0), ship_view(&db, 2, 1), ship_view(&db, 3, 1)];
    let before = named(swap_world(0, units(), &[]), &[(2, 1, 0)], &[]);
    let mut report = Report::new(&before, &db, "Test".into(), PlayerId(1), None, None);
    let after = named(swap_world(1, vec![ship_view(&db, 1, 0)], &[]), &[], &[]);
    // The first falls to a craft, the second to nothing the log knows.
    report.observe(&before, &after, &[killed(2, 1), SimEvent::Destroyed { id: EntityId(3), by: None, cause: Removal::Exploded }], &db);
    let lost = report.ships(PlayerId(1), 0);
    let class = lost[0].class.clone();
    assert!(matches!(&lost[0].end, Some((1, ShipEnd::Destroyed(Some(by)))) if by.name.is_empty() && by.class == class && by.side == "Player 1"));
    assert!(matches!(&lost[1].end, Some((1, ShipEnd::Destroyed(None)))));
    assert_eq!((lost[0].line_count(), lost[1].line_count()), (4, 3), "the killer's class and side take a line of their own");
    // A killer with a name of its own is named by it, and a save keeps it.
    let named_killer = named(swap_world(0, units(), &[]), &[(1, 0, 0)], &[]);
    let mut report = Report::new(&named_killer, &db, "Test".into(), PlayerId(1), None, None);
    report.observe(&named_killer, &after, &[killed(2, 1)], &db);
    let saved = SavedLog::read(&serde_json::from_str(&serde_json::to_string(report.save().json()).unwrap()).unwrap()).expect("a log");
    let mut loaded = Report::new(&after, &db, "Test".into(), PlayerId(1), None, None);
    loaded.restore(&saved, &db);
    for log in [&report, &loaded] {
        assert!(matches!(&log.ships(PlayerId(1), 0)[0].end, Some((_, ShipEnd::Destroyed(Some(by)))) if by.name == "Alder"));
    }
}

#[test]
fn the_killers_lines_are_its_name_or_class_and_then_class_and_side_set_in() {
    let [first, second] = stock::killer_lines("Sunk by  ", "Quillon", "Sloop", "Ada", "1:05");
    assert_eq!(first, "Sunk by Quillon 1:05");
    assert_eq!(second.trim_start(), "(Sloop, Ada)");
    assert!(second.starts_with(' '), "set in under the line above");
    assert_eq!(stock::killer_lines("Sunk by", "", "Sloop", "Ada", "1:05")[0], "Sunk by Sloop 1:05", "without a name of its own: its class");
}

#[test]
fn the_themed_dialog_and_the_text_export_list_the_ships_by_name() {
    let db = named_fixture();
    let before = named(swap_world(0, vec![ship_view(&db, 1, 0), ship_view(&db, 2, 0), ship_view(&db, 3, 1)], &[]), &[(1, 1, 0)], &[]);
    let mut report = Report::new(&before, &db, "Test".into(), PlayerId(0), None, None);
    let after = named(swap_world(u64::from(sta_core::TICK_HZ) * 65, vec![ship_view(&db, 1, 0), ship_view(&db, 3, 1)], &[]), &[(1, 1, 0)], &[]);
    report.observe(&before, &after, &[killed(2, 3)], &db);
    let class = report.ships(PlayerId(0), 0)[0].class.clone();
    let rows = report.rows(Tab::Ships, PlayerId(0));
    // Before: one row per class with its counts.
    assert_eq!(rows.iter().map(|r| r.0.clone()).collect::<Vec<_>>(), [format!("Birch ({class})"), class.clone()], "a ship without a name goes by its class");
    assert_eq!(rows[0].1, "from 0:00");
    assert!(rows[1].1.contains("destroyed by") && rows[1].1.contains("Player 2") && rows[1].1.ends_with("1:05"), "{}", rows[1].1);
    assert!(report.text().contains(&format!("Birch ({class})")));
    // The Tally rows of this look stay per unit type.
    assert_eq!(report.rows(Tab::Tally, PlayerId(0)).len(), 1);
}

#[test]
fn tally_has_a_row_per_ship_class_named_from_the_string_table_and_draws_them_all() {
    // The first row lies below `bottomY`: the screen has no such limit.
    let layout = SCREEN_LAYOUT.replace("bottomY = 190", "bottomY = 60");
    // In the active language and set once the mount has been read, or the table is loaded from the mount again.
    let strings = Strings::from_game("english", "\"Scout\" \"Runabout\"\n").with_labels("admiral_log {\n+ kills_with {Sunk}\n}\n");
    let mut app = app_with(Profile::Fo4, |app| {
        app.insert_resource(layout_mount_with(&layout)).insert_resource(crate::shared::ui_profile::UiProfile::Armada2);
    });
    app.insert_resource(strings);
    let db = fixture_for(Profile::Fo4);
    // Two unit types of one class word (the fixture's units name none: the smallest-craft word).
    let world = swap_world(0, vec![ship_view(&db, 1, 0), scout(&db, 2, 0), ship_view(&db, 3, 0)], &[]);
    let report = Report::new(&world, &db, "Test".into(), PlayerId(0), None, None);
    let rows = report.tally_rows(PlayerId(0));
    // Before: one row per unit type, under the unit's name.
    assert_eq!(rows.iter().map(|r| (r.class.as_str(), r.built)).collect::<Vec<_>>(), [("Scout", 3)]);
    {
        let mut log = app.world_mut().resource_mut::<AdmiralsLog>();
        log.current = Some(report);
        log.open(OpenLog::Current);
        log.dialog.as_mut().unwrap().tab = Tab::Tally;
    }
    app.update();
    let texts: Vec<String> = app.world_mut().query::<&crate::render::sprite_font::SpriteText>().iter(app.world()).map(|t| t.text.clone()).collect();
    assert!(texts.iter().any(|t| t == "Runabout"), "the class row is drawn, by its text in the string table: {texts:?}");
    assert!(texts.iter().any(|t| t == "Sunk"), "the header from the label file: {texts:?}");
    assert!(texts.iter().any(|t| t == "Class"), "STA64's own word where the label file has none: {texts:?}");
}

#[test]
fn the_ships_filters_and_the_build_list_take_their_texts_from_the_install() {
    for tab in [Tab::Ships, Tab::Build] {
        let db = fixture();
        let world = swap_world(0, vec![ship_view(&db, 1, 0)], &[]);
        let report = Report::new(&world, &db, "Test".into(), PlayerId(0), None, None);
        // The class as its ODF names it is a key of the string table here.
        let class = report.ships(PlayerId(0), 0)[0].class.clone();
        let strings = Strings::from_game("english", &format!("\"ADLOG_FILTER_DESTROYER\" \"Escorts\"\n\"{class}\" \"Longboat\"\n"))
            .with_labels("admiral_log {\n+ num_lost {Gone down}\n}\n");
        let mut app = app_with(Profile::Sta2Classic, |app| {
            app.insert_resource(layout_mount_with(SCREEN_LAYOUT)).insert_resource(crate::shared::ui_profile::UiProfile::Armada2);
        });
        app.insert_resource(strings);
        {
            let mut log = app.world_mut().resource_mut::<AdmiralsLog>();
            log.current = Some(report);
            log.open(OpenLog::Current);
            log.dialog.as_mut().unwrap().tab = tab;
        }
        app.update();
        let texts: Vec<String> = app.world_mut().query::<&crate::render::sprite_font::SpriteText>().iter(app.world()).map(|t| t.text.clone()).collect();
        if tab == Tab::Ships {
            assert!(texts.iter().any(|t| t == "Escorts"), "{texts:?}");
            assert!(texts.iter().any(|t| t == "All"), "the first button keeps STA64's word: {texts:?}");
        } else {
            assert!(texts.iter().any(|t| t == "Gone down"), "a sort button shows its column's header: {texts:?}");
            assert!(texts.iter().any(|t| t == "Longboat"), "before: the class as the ODF writes it: {texts:?}");
        }
    }
}

#[test]
fn the_slider_is_taken_by_a_press_on_it_and_follows_the_pointer_on_the_bar_only() {
    // A bar 100 high with a slider of 20 at its top, over five lines of list.
    let line = sta_content::admirals_log::individual::LINE_HEIGHT;
    let track = ScrollTrack { height: 100, tab_top: 0, tab_height: 20, max: 5 * line };
    let at = |y: f32| Some(Vec2::new(0.0, y / 100.0 - 0.5));
    assert_eq!(drag(None, true, true, at(50.0), &track, 0), (None, None), "a press beside the slider takes nothing");
    assert_eq!(drag(None, true, false, at(10.0), &track, 0), (None, None), "nor does a held button that comes over it");
    let (grab, to) = drag(None, true, true, at(10.0), &track, 0);
    assert!(grab.is_some_and(|g| (g.at - 10.0).abs() < 0.01 && g.scroll == 0) && to.is_none(), "{grab:?} {to:?}");
    // 80 pixels of travel over five lines: 16 pixels a line.
    assert_eq!(drag(grab, true, false, at(25.0), &track, 0), (grab, None), "less than a line");
    assert_eq!(drag(grab, true, false, at(43.0), &track, 0), (grab, Some(2 * line)));
    assert_eq!(drag(grab, true, false, at(43.0), &track, 2 * line), (grab, None), "nothing new to write");
    assert_eq!(drag(grab, true, false, Some(Vec2::new(0.9, 0.3)), &track, 2 * line), (grab, None), "off the bar the list stays");
    assert_eq!(drag(grab, true, false, None, &track, 2 * line), (grab, None), "as while the pointer is not known");
    assert_eq!(drag(grab, true, false, at(99.0), &track, 2 * line), (grab, Some(5 * line)));
    assert_eq!(drag(grab, false, false, at(99.0), &track, 5 * line), (None, None), "let go");
}

#[test]
fn the_scroll_bar_of_a_list_knows_where_its_slider_stands() {
    let mut app = open_screen(Profile::Sta2Classic, Tab::Ships);
    let mut q = app.world_mut().query::<(&ScrollTrack, &Node, &bevy::ui::RelativeCursorPosition)>();
    let (track, node, _) = q.single(app.world()).expect("one scroll area");
    assert_eq!((track.height, track.tab_top), (94, 0));
    assert_eq!((node.left, node.top, node.height), (px(280), px(56), px(94)));
    let mut app = open_screen(Profile::Sta2Classic, Tab::Tally);
    assert_eq!(app.world_mut().query::<&ScrollTrack>().iter(app.world()).count(), 0, "Tally has no scroll bar");
}

/// A log of a save made before the killers were kept has no such field: it loads, and its lost ships say that
/// nothing is known of what destroyed them. A saved killer of a class that no entry, tally or history line of the
/// log has is still named by its class after the load.
#[test]
fn a_log_saved_without_killers_loads_and_a_saved_killer_keeps_its_class() {
    let db = named_fixture();
    let before = named(swap_world(0, vec![ship_view(&db, 1, 0), ship_view(&db, 2, 1)], &[]), &[], &[]);
    let after = named(swap_world(1, vec![ship_view(&db, 1, 0)], &[]), &[], &[]);
    let mut report = Report::new(&before, &db, "Test".into(), PlayerId(1), None, None);
    report.observe(&before, &after, &[killed(2, 1)], &db);
    let mut json: serde_json::Value = serde_json::from_str(&serde_json::to_string(report.save().json()).unwrap()).unwrap();
    // The killer's class becomes one the rest of the log does not hold.
    let frigate = serde_json::to_value(db.key(OTHER).unwrap()).unwrap();
    let frigate_class = Report::new(&swap_world(0, vec![scout(&db, 9, 0)], &[]), &db, "Test".into(), PlayerId(0), None, None)
        .ships(PlayerId(0), 0)[0].class.clone();
    assert_ne!(frigate_class, "Unit");
    for ship in json["ships"].as_array_mut().expect("the ships, as pairs") {
        if let Some(killer) = ship[1].get_mut("killer").filter(|k| !k.is_null()) { killer["def"] = frigate.clone(); }
    }
    let mut loaded = Report::new(&after, &db, "Test".into(), PlayerId(1), None, None);
    loaded.restore(&SavedLog::read(&json).expect("a log"), &db);
    assert!(matches!(&loaded.ships(PlayerId(1), 0)[0].end, Some((1, ShipEnd::Destroyed(Some(by)))) if by.class == frigate_class && by.side == "Player 1"));
    // Without the field, as an older build wrote the log.
    let mut stripped = 0;
    for ship in json["ships"].as_array_mut().expect("the ships, as pairs") {
        stripped += usize::from(ship[1].as_object_mut().expect("a ship").remove("killer").is_some());
    }
    assert_eq!(stripped, 2, "every ship is written with the field");
    let old = SavedLog::read(&json).expect("an older log is still a log");
    let mut loaded = Report::new(&after, &db, "Test".into(), PlayerId(1), None, None);
    loaded.restore(&old, &db);
    let lost = loaded.ships(PlayerId(1), 0);
    assert!(matches!(&lost[0].end, Some((1, ShipEnd::Destroyed(None)))), "the ship is still lost, by nothing the log knows");
    assert_eq!(lost[0].line_count(), 3);
}
