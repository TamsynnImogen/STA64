use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use std::time::Duration;

use bevy::state::app::StatesPlugin;
use bevy::time::TimeUpdateStrategy;
use sta_content::{RaceDef, StartingResources, UnitDef};
use sta_sim::command::LocalRouter;
use sta_sim::setup::{Control, Controller, GameOptions, PlayerSetup};
use sta_sim::{Sim, TeamId, WorldSource, WorldView};

use super::*;
use crate::app::configure_sets;
use crate::frontend::loading::LoadingPlugin;
use crate::frontend::screens::{ScreensConfig, ScreensPlugin, StartGame};
use crate::game::flow::FlowPlugin;
use crate::sim_link::SimLinkPlugin;

#[derive(Resource)]
struct Thinks(Arc<AtomicUsize>);

struct Counter(Arc<AtomicUsize>);

impl Controller for Counter {
    fn think(
        &mut self,
        _: &WorldView,
        _: &[sta_sim::SimEvent],
        _: &mut Vec<sta_sim::command::Command>,
    ) {
        self.0.fetch_add(1, Ordering::Relaxed);
    }
}

fn setup(profile: Profile, models: bool, only_static: bool) -> (GameSetup, Arc<Races>) {
    let mut ship = UnitDef::new("excursion", "craft");
    ship.race = "visitors".into();
    ship.model = if models {
        "excursion".into()
    } else {
        String::new()
    };
    ship.movement.max_speed = Fixed::from_int(85);
    ship.movement.warp_speed = Fixed::from_int(600);
    let mut shuttle = ship.clone();
    shuttle.odf = "shuttle".into();
    shuttle.movement.warp_speed = Fixed::ZERO;
    let mut station = UnitDef::new("assembly", "starbase");
    station.race = ship.race.clone();
    station.model = "assembly".into();
    let mut hidden = ship.clone();
    hidden.odf = "hidden".into();
    hidden.hidden = true;
    let content = Arc::new(
        ContentDb::builder()
            .profile(profile)
            .unit(ship)
            .unit(shuttle)
            .unit(station)
            .unit(hidden)
            .build()
            .unwrap(),
    );
    let local = PlayerSetup {
        id: PlayerId(0),
        team: TeamId(0),
        race: "visitors".into(),
        control: Control::Human,
    };
    let rival = PlayerSetup {
        id: PlayerId(1),
        team: TeamId(1),
        race: "visitors".into(),
        control: Control::Idle,
    };
    let mut map = sta_content::fake::two_bases();
    map.objects.clear();
    let setup = GameSetup {
        seed: 62,
        map: Arc::new(map),
        content,
        players: vec![local, rival],
        options: GameOptions::default(),
    };
    let units = if only_static {
        &["assembly"][..]
    } else {
        &["assembly", "excursion", "shuttle", "hidden", "unknown"][..]
    };
    let races = Races::from_defs(vec![RaceDef {
        stem: "visitors".into(),
        name: "visitors".into(),
        display_key: Some("Visitors".into()),
        slot: Some(0),
        interface: None,
        interface_sprites: None, interface_sprites_override_global: false,
        single_player_music: None,
        multiplayer_music: None,
        music_tracks: vec![],
        standard_units: units.iter().map(|name| (*name).to_owned()).collect(),
        minimal_units: vec!["assembly".into()], super_units: Vec::new(),
        stock: [10; sta_content::race::RESOURCES],
        lots_stock: [25; sta_content::race::RESOURCES],
        normal_crew: None,
        lots_crew: None,
    }]);
    (setup, Arc::new(races))
}

fn build_match(
    mut commands: Commands,
    active: Res<ActiveMatch>,
    data: Res<ScreenData>,
    link: Option<Res<SimLink>>,
    counters: Res<Thinks>,
) {
    if active.requested && link.is_none() {
        let (sim, _) = Sim::from_setup_with_starts(&active.setup, &data.races);
        let link = SimLink::new(Box::new(sim), Box::new(LocalRouter::new()), PlayerId(0))
            .with_controllers(vec![Box::new(Counter(counters.0.clone()))]);
        commands.insert_resource(link);
    }
}

fn app(setup: &GameSetup, races: Arc<Races>, options: Options, interactive: bool) -> App {
    let mut app = App::new();
    app.set_error_handler(bevy::ecs::error::panic)
        .add_plugins((MinimalPlugins, StatesPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
            100,
        )))
        .insert_resource(Thinks(Arc::default()))
        .init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<ButtonInput<MouseButton>>();
    configure_sets(&mut app);
    let mut data = ScreenData::fake();
    data.content = setup.content.clone();
    data.races = races;
    app.insert_resource(data)
        .insert_resource(Settings {
            deployment: options,
            ..default()
        })
        .insert_resource(ScreensConfig {
            own_camera: false,
            ..default()
        })
        .add_plugins((FlowPlugin, SimLinkPlugin, ScreensPlugin, LoadingPlugin))
        .add_systems(Update, build_match.run_if(resource_exists::<ActiveMatch>));
    if interactive {
        app.add_plugins(DeploymentPlugin);
    }
    app.update();
    app.world_mut().write_message(StartGame(
        setup.clone(),
        Default::default(),
        None,
        Default::default(),
        None,
    ));
    app
}

fn run(app: &mut App, frames: usize) {
    for _ in 0..frames {
        app.update();
    }
}

fn view(app: &App) -> &WorldView {
    app.world().resource::<SimLink>().real_curr()
}

fn click(app: &mut App, button: Act) {
    let entity = app
        .world_mut()
        .query::<(Entity, &Act)>()
        .iter(app.world())
        .find(|(_, act)| std::mem::discriminant(*act) == std::mem::discriminant(&button))
        .unwrap_or_else(|| panic!("briefing button missing: {button:?}"))
        .0;
    app.world_mut().write_message(ButtonClicked(entity));
}

#[test]
fn fleet_uses_authoritative_loadout_and_arrival_targets_existing_mobile_units() {
    let (mut setup, races) = setup(Profile::Sta2Classic, true, false);
    let local = PlayerId(0);
    let resolved = fleet(&setup, &races, local);
    assert_eq!(resolved.len(), 2);
    assert!(resolved[0].warp);
    assert!(!resolved[1].warp);

    // An authored ship at exactly the same position must not take the loadout's arrival.
    Arc::make_mut(&mut setup.map)
        .objects
        .push(sta_content::MapObject {
            odf: "excursion".into(),
            owner: Some(0),
            pos: resolved[0].at,
            heading: (Fixed::ZERO, Fixed::ONE),
            label: Some("scenario ship".into()),
            initial: None,
        });
    let (sim, _) = Sim::from_setup_with_starts(&setup, &races);
    let units = &sim.view().units;
    let targets = arrival_units(&resolved, units, local, Effect::Warp);
    assert_eq!(targets.len(), 1);
    let leading_id = units
        .iter()
        .find(|u| u.pos == resolved[0].at && u.def == resolved[0].key)
        .unwrap()
        .id;
    assert!(targets[0] > leading_id);
    assert_eq!(
        arrival_units(&resolved, units, local, Effect::Conventional).len(),
        2
    );
    setup.options.allow_warp = false;
    assert!(fleet(&setup, &races, local).iter().all(|ship| !ship.warp));
    setup.options.starting_resources = StartingResources::Lots;
    assert_eq!(
        fleet(&setup, &races, local).len(),
        races
            .loadout_with_mode(&setup.content, "visitors", StartingResources::Lots)
            .units
            .iter()
            .filter(|key| setup.content.unit(**key).is_some_and(mobile))
            .count()
    );
}

#[test]
fn placeholders_station_only_and_undefined_models_use_the_briefing() {
    for (profile, models, only_static) in [
        (Profile::Fo3, true, false),
        (Profile::FleetOps4, true, false),
        (Profile::Fo4, true, false),
        (Profile::Native, true, true),
        (Profile::Native, false, false),
    ] {
        let (setup, races) = setup(profile, models, only_static);
        assert!(fleet(&setup, &races, PlayerId(0)).is_empty());
        let mut app = app(&setup, races, Options::default(), true);
        run(&mut app, 8);
        assert_eq!(app.world().resource::<Deployment>().phase, Phase::Ready);
        assert_eq!(view(&app).tick, 0);
    }
}

/// The card is drawn in the mod's sprite font, where a code past ASCII can be a picture.
#[test]
fn the_match_settings_on_the_card_are_separated_in_ascii() {
    let (mut setup, races) = setup(Profile::Fo4, true, false);
    setup.options.allow_warp = false;
    let mut app = app(&setup, races, Options::default(), true);
    run(&mut app, 8);
    let words = &app.world().resource::<Deployment>().configuration;
    assert!(words.is_ascii(), "{words}");
    assert!(words.split(SEPARATOR).count() >= 4, "{words}");
}

#[test]
fn ready_briefing_holds_the_tick_stock_controllers_and_starting_ids_until_enter() {
    let (setup, races) = setup(Profile::Sta2Classic, true, false);
    let expected = Sim::from_setup_with_starts(&setup, &races).0.view();
    let mut app = app(&setup, races, Options::default(), true);
    run(&mut app, 2);
    click(&mut app, Act::Enter);
    run(&mut app, 16);
    assert_eq!(app.world().resource::<Deployment>().phase, Phase::Ready);
    assert!(app.world().resource::<LoadProgress>().is_complete());
    click(&mut app, Act::Next);
    run(&mut app, 1);
    assert_eq!(app.world().resource::<Deployment>().tip, 1);
    {
        let world = app.world_mut();
        let mut tips = world.query_filtered::<(&SpriteText, &SpriteTextStyle, &ChildOf), With<TipText>>();
        let (text, style, row) = tips.single(world).unwrap();
        assert_eq!(text.text, TIPS[1]);
        assert_eq!(style.wrap, Some(BRIEFING_TEXT_WIDTH));
        assert!(!style.wrap_parent);
        let panel = world.get::<ChildOf>(row.parent()).unwrap().parent();
        assert_eq!(
            world.get::<BackgroundColor>(panel).unwrap().0,
            world.resource::<Theme>().panel.with_alpha(0.96),
        );
    }
    click(&mut app, Act::Previous);
    run(&mut app, 70);
    assert_eq!(app.world().resource::<Deployment>().tip, 0);
    assert_eq!(view(&app), &*expected);
    assert_eq!(
        app.world().resource::<Thinks>().0.load(Ordering::Relaxed),
        0
    );

    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::Enter);
    run(&mut app, 2);
    assert!(matches!(
        app.world().resource::<Deployment>().phase,
        Phase::Arriving { .. }
    ));
    assert_eq!(view(&app), &*expected);
    run(&mut app, 2);
    assert_eq!(view(&app).tick, 0);
    run(&mut app, 18);
    assert_eq!(
        *app.world().resource::<State<AppState>>().get(),
        AppState::InGame
    );
    assert!(view(&app).tick > 0);
    assert!(app.world().resource::<Thinks>().0.load(Ordering::Relaxed) > 0);
    assert_eq!(
        view(&app).units.iter().map(|u| u.id).collect::<Vec<_>>(),
        expected.units.iter().map(|u| u.id).collect::<Vec<_>>()
    );
}

#[test]
fn skip_does_not_skip_briefing_and_disabling_cinematics_preserves_the_seed() {
    let (setup, races) = setup(Profile::Native, true, false);
    let mut with = app(&setup, races.clone(), Options::default(), true);
    let mut without = app(
        &setup,
        races,
        Options {
            cinematics: false,
            ..default()
        },
        true,
    );
    run(&mut with, 8);
    click(&mut with, Act::Skip);
    run(&mut with, 16);
    run(&mut without, 24);
    assert!(with.world().resource::<Deployment>().skipped);
    assert_eq!(with.world().resource::<Deployment>().phase, Phase::Ready);
    assert_eq!(without.world().resource::<Deployment>().phase, Phase::Ready);
    assert_eq!(view(&with).tick, 0);
    assert_eq!(view(&with), view(&without));
    // After entry, the worker can advance different numbers of ticks between UI frames.
    for app in [&mut with, &mut without] {
        click(app, Act::Enter);
        run(app, 18);
        assert_eq!(*app.world().resource::<State<AppState>>().get(), AppState::InGame);
    }
}

#[test]
fn automatic_entry_and_the_headless_flow_continue_without_ui_input() {
    let (setup, races) = setup(Profile::Native, true, false);
    for interactive in [true, false] {
        let mut app = app(
            &setup,
            races.clone(),
            Options {
                cinematics: false,
                auto_entry: interactive,
                arrival: false,
            },
            interactive,
        );
        run(&mut app, 40);
        assert!(!app.world().contains_resource::<Deployment>());
        assert_eq!(
            *app.world().resource::<State<AppState>>().get(),
            AppState::InGame
        );
        assert!(view(&app).tick > 0);
    }
}

#[test]
fn the_stock_loading_screen_stays_through_its_hold_and_the_match_then_starts_by_itself() {
    use bevy::camera::ClearColorConfig;
    use crate::shared::camera::LoadingCamera;
    use crate::frontend::loading_stock::tests::{SAMPLE, mount};
    use crate::shared::ui_profile::UiProfile;

    let (setup, races) = setup(Profile::Fo4, true, false);
    let (root, vfs) = mount(&[
        ("info.ini", "[Mod]\nProfile=fo4\n"),
        ("odf/system/loadscreen.odf", SAMPLE),
        ("ART_CFG.h", "float LOAD_DELAY = 1000.0;\r\n"),
    ], &[]);
    let mut app = app(&setup, races, Options::default(), true);
    app.insert_resource(Mounted(vfs)).insert_resource(UiProfile::FleetOps);

    fn stock_camera(app: &mut App) -> Entity {
        let world = app.world_mut();
        let (entity, camera) = world.query_filtered::<(Entity, &Camera), With<LoadingCamera>>().single(world).unwrap();
        assert!(matches!(camera.clear_color, ClearColorConfig::Custom(Color::BLACK)));
        entity
    }

    app.update();
    let camera = stock_camera(&mut app);
    // Exercise a late metadata update deterministically, even on executors
    // that run the start request before the screen's change detection.
    app.world_mut().resource_mut::<LoadInfo>().title = "Late briefing".into();
    app.update();
    assert!(app.world().contains_resource::<Deployment>());
    assert_eq!(stock_camera(&mut app), camera);

    for _ in 0..10 {
        if app.world().resource::<LoadProgress>().is_complete() {
            break;
        }
        app.update();
    }
    assert!(app.world().resource::<LoadProgress>().is_complete());
    for _ in 0..8 {
        app.update();
        assert_eq!(app.world().resource::<LoadProgress>().percent(), 100);
        assert_eq!(stock_camera(&mut app), camera);
        assert_eq!(app.world().resource::<Deployment>().phase, Phase::Loading);
        assert_eq!(view(&app).tick, 0);
    }

    // The hold over, the match is entered by itself: a stock look has no briefing to click through.
    for _ in 0..10 {
        app.update();
        assert_eq!(app.world_mut().query::<&Act>().iter(app.world()).count(), 0, "no deployment panel");
    }
    assert!(app.world().get_entity(camera).is_err());
    assert!(!app.world().contains_resource::<Deployment>());
    assert_eq!(*app.world().resource::<State<AppState>>().get(), AppState::InGame);
    assert!(view(&app).tick > 0);
    std::fs::remove_dir_all(root).ok();
}

/// Every original starts a loaded game by itself (executables, static): under a stock look there
/// is no briefing panel, no cinematic and no arrival, whatever the deployment options say.
#[test]
fn a_stock_look_enters_the_match_as_soon_as_it_is_loaded() {
    use crate::shared::ui_profile::UiProfile;
    let (setup, races) = setup(Profile::Native, true, false);
    for look in [UiProfile::Armada1, UiProfile::Armada2, UiProfile::FleetOps] {
        let mut app = app(&setup, races.clone(), Options::default(), true);
        app.insert_resource(look);
        let mut loading_screen_frames = 0;
        for _ in 0..40 {
            app.update();
            assert_eq!(app.world_mut().query::<&Act>().iter(app.world()).count(), 0, "{look:?}: no deployment panel");
            if app.world().get_resource::<Deployment>().is_some() {
                assert!(app.world().resource::<Deployment>().enters_directly());
                let screens = app.world_mut().query_filtered::<(), With<crate::shared::camera::LoadingCamera>>().iter(app.world()).count();
                assert_eq!(screens, 1, "{look:?}: the loading screen is up until the match starts");
                loading_screen_frames += 1;
            }
        }
        assert!(loading_screen_frames > 0, "{look:?}");
        assert!(!app.world().contains_resource::<Deployment>());
        assert_eq!(*app.world().resource::<State<AppState>>().get(), AppState::InGame, "{look:?}");
        assert!(view(&app).tick > 0, "{look:?}: the match runs without a click or a key");
    }
    // STA64's own look keeps its deployment screen: it waits for the player.
    let mut app = app(&setup, races, Options::default(), true);
    app.insert_resource(UiProfile::Lcars);
    run(&mut app, 40);
    assert_eq!(app.world().resource::<Deployment>().phase, Phase::Ready);
    assert_eq!(*app.world().resource::<State<AppState>>().get(), AppState::Loading);
    assert_eq!(view(&app).tick, 0);
}

#[test]
fn sol_camera_and_absent_mounted_models_are_safe() {
    let (setup, _) = setup(Profile::Native, true, false);
    let scene = MenuMap::deployment(None, &setup.content);
    assert_eq!(scene.view_names(), ["deployment"]);
    assert!(scene.ships.is_empty());
    let mount = sta_vfs::Vfs::default();
    let mut models = crate::render::units::UnitModels::default();
    assert!(models.for_deployment(&mount, "excursion").is_none());
    assert!(models.for_deployment(&mount, "EXCURSION.sod").is_none());
}

#[test]
fn preferences_round_trip_with_the_other_client_settings() {
    let (stored, warnings) = crate::ui::settings::Stored::parse(
        "deployment_cinematics = no\ndeployment_auto_entry = yes\ndeployment_arrival = no\n",
    );
    assert!(warnings.is_empty());
    assert_eq!(
        stored.settings.deployment,
        Options {
            cinematics: false,
            auto_entry: true,
            arrival: false
        }
    );
    assert_eq!(
        crate::ui::settings::Stored::parse(&stored.to_text())
            .0
            .settings
            .deployment,
        stored.settings.deployment
    );
}
