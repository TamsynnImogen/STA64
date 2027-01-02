//! The tactical camera (`input::camera_tactical`) together with the overview camera it takes the view from.

use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll};
use bevy::prelude::*;
use sta_sim::view::UnitFlags;
use sta_sim::{EntityId, PlayerId, SimEvent, UnitView, WorldView};
use sta_sim::command::LocalRouter;
use sta_sim::{ContentKey, Fixed, Sim};

use crate::input::camera_tactical::{TacticalConfig, update};
use crate::input::select::CameraFocus;
use crate::shared::local_player::LocalPlayer;
use crate::shared::camera::{FocusBounds, Orbit, TacticalView, overview_active};
use crate::sim_link::{ContentRes, SimLink, SimMsg};

fn unit(id: u32, def: ContentKey, x: i32) -> UnitView {
    UnitView {
        id: EntityId(id),
        def,
        owner: PlayerId(0),
        pos: sta_sim::Vec3::from_f32([x as f32, 20.0, 0.0]),
        heading: (Fixed::ZERO, Fixed::ONE),
        speed: Fixed::ZERO,
        hull: [Fixed::ONE; 2],
        shields: [[Fixed::ZERO; 2]; 4],
        crew: None,
        energy: None,
        autonomy: None,
        flags: UnitFlags::SELECTABLE,
        progress: None,
    }
}

/// An app with the tactical camera over `view`, and its camera.
fn app_over(db: sta_content::ContentDb, view: &WorldView) -> (App, Entity) {
    let mut link = SimLink::new(
        Box::new(Sim::new(1)),
        Box::new(LocalRouter::new()),
        PlayerId(0),
    );
    link.feed(std::sync::Arc::new(view.clone()));

    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .insert_resource(link)
        .insert_resource(ContentRes(std::sync::Arc::new(db)))
        .insert_resource(LocalPlayer(Some(PlayerId(0))))
        .insert_resource(crate::map::CameraLimits::from_cfg(None))
        .init_resource::<TacticalConfig>()
        .init_resource::<FocusBounds>()
        .init_resource::<TacticalView>()
        .init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<ButtonInput<MouseButton>>()
        .init_resource::<AccumulatedMouseMotion>()
        .init_resource::<AccumulatedMouseScroll>()
        .add_message::<CameraFocus>()
        .add_message::<crate::ui::radar::RadarClick>()
        .add_message::<SimMsg>()
        .add_systems(
            Update,
            (update, super::orbit_camera.run_if(overview_active)).chain(),
        );
    let cam = app
        .world_mut()
        .spawn((
            Camera3d::default(),
            Orbit {
                focus: Vec3::ZERO,
                yaw: 0.5,
                pitch: 1.0,
                dist: 2400.0,
                home: (Vec3::ZERO, 2400.0),
            },
        ))
        .id();
    (app, cam)
}

/// The camera goes on with the ship that takes its subject's place and name, and with no other.
#[test]
fn tactical_view_goes_on_with_the_ship_that_takes_the_name() {
    for named in [false, true] {
        let db = sta_content::fake::db();
        let def = db.key("fx_cruiser").unwrap();
        let sight = |id| vec![(PlayerId(0), vec![EntityId(id)])];
        let before = WorldView { units: vec![unit(2, def, 180)], visibility: sight(2), ..default() };
        let (mut app, _) = app_over(db, &before);
        app.world_mut().resource_mut::<TacticalView>().request_toggle();
        app.update();
        let subject = |app: &App| app.world().resource::<TacticalView>().shot.as_ref().unwrap().subject;
        assert_eq!(subject(&app), Some(EntityId(2)));
        let after = WorldView { units: vec![unit(9, def, 200)], visibility: sight(9), ..default() };
        app.world_mut().resource_mut::<SimLink>().feed(std::sync::Arc::new(after));
        let (old, new) = (EntityId(2), EntityId(9));
        app.world_mut().write_message(SimMsg(SimEvent::Replaced { old, new, select: false }));
        if named {
            app.world_mut().write_message(SimMsg(SimEvent::NameHandedOn { old, new }));
        }
        app.update();
        assert_eq!(subject(&app), named.then_some(new));
    }
}

#[test]
fn tactical_view_snaps_follows_and_returns_interest_without_changing_overview_zoom() {
    let db = sta_content::fake::db();
    let def = db.key("fx_cruiser").unwrap();
    let view = WorldView {
        units: vec![unit(1, def, 20), unit(2, def, 180), unit(3, def, 350)],
        visibility: vec![(PlayerId(0), vec![EntityId(2), EntityId(3)])],
        ..default()
    };
    let (mut app, cam) = app_over(db, &view);

    let toggle = |app: &mut App| {
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.reset(KeyCode::CapsLock);
        keys.press(KeyCode::CapsLock);
        app.update();
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .reset(KeyCode::CapsLock);
    };
    toggle(&mut app);
    let shot = app
        .world()
        .resource::<TacticalView>()
        .shot
        .as_ref()
        .unwrap();
    assert_eq!(
        shot.subject,
        Some(EntityId(2)),
        "the closer unit is outside sensor sight"
    );
    assert_eq!(shot.focus, Vec3::new(180.0, 20.0, 0.0));
    assert_eq!(shot.pose().dist, 1000.0);
    assert_eq!(app.world().get::<Orbit>(cam).unwrap().dist, 2400.0);

    let mut moved = view;
    moved.units[1].pos.x = Fixed::from_int(480);
    app.world_mut()
        .resource_mut::<SimLink>()
        .feed(std::sync::Arc::new(moved.clone()));
    app.update();
    let shot = app
        .world()
        .resource::<TacticalView>()
        .shot
        .as_ref()
        .unwrap();
    assert_eq!(shot.focus.x, 480.0);
    assert!((app.world().get::<Transform>(cam).unwrap().translation.x - 480.0).abs() < 0.01);
    moved.visibility[0].1 = vec![EntityId(3)];
    moved.units[1].pos.x = Fixed::from_int(850);
    app.world_mut()
        .resource_mut::<SimLink>()
        .feed(std::sync::Arc::new(moved));
    app.update();
    let shot = app
        .world()
        .resource::<TacticalView>()
        .shot
        .as_ref()
        .unwrap();
    assert_eq!(shot.subject, None);
    assert_eq!(
        shot.focus.x, 480.0,
        "keep the last seen interest when a subject leaves sight"
    );

    toggle(&mut app);
    assert!(!app.world().resource::<TacticalView>().is_active());
    let orbit = app.world().get::<Orbit>(cam).unwrap();
    assert_eq!(
        (orbit.focus, orbit.yaw, orbit.pitch, orbit.dist),
        (Vec3::new(480.0, 0.0, 0.0), 0.5, 1.0, 2400.0)
    );

    app.insert_resource(crate::shared::camera::CinematicCamera { locked: true, ..default() });
    app.world_mut()
        .resource_mut::<TacticalView>()
        .request_toggle();
    app.update();
    assert!(
        !app.world().resource::<TacticalView>().is_active(),
        "mission camera has priority"
    );

    app.world_mut()
        .remove_resource::<crate::shared::camera::CinematicCamera>();
    app.world_mut()
        .resource_mut::<TacticalView>()
        .request_toggle();
    app.update();
    assert!(
        app.world().resource::<TacticalView>().is_active(),
        "HUD requests use the same camera"
    );
}

/// A click on the minimap looks at the craft nearest to it; with Alt held at the point itself. Other requests for the
/// camera's attention look at the craft, Alt or not.
#[test]
fn a_minimap_click_with_alt_does_not_snap_to_a_craft() {
    use bevy::picking::pointer::PointerButton;
    let db = sta_content::fake::db();
    let def = db.key("fx_cruiser").unwrap();
    let view = WorldView { units: vec![unit(2, def, 180)], visibility: vec![(PlayerId(0), vec![EntityId(2)])], ..default() };
    let (mut app, _) = app_over(db, &view);
    app.world_mut().resource_mut::<TacticalView>().request_toggle();
    app.update();
    for (alt, minimap, subject, x) in [(false, true, Some(EntityId(2)), 180.0), (true, true, None, 300.0), (true, false, Some(EntityId(2)), 180.0)] {
        if alt {
            app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::AltLeft);
        }
        if minimap {
            app.world_mut().write_message(crate::ui::radar::RadarClick { at: Vec2::new(300.0, 0.0), button: PointerButton::Primary, inside_map: true });
        } else {
            app.world_mut().write_message(CameraFocus(Vec3::new(300.0, 0.0, 0.0)));
        }
        app.update();
        let shot = app.world().resource::<TacticalView>().shot.as_ref().unwrap();
        assert_eq!((shot.subject, shot.focus.x), (subject, x), "Alt {alt}, minimap {minimap}");
    }
}

/// A mod's factor acts on the turn and the zoom of both views, and 1 is the speed without any.
#[test]
fn the_mods_factor_turns_and_zooms_both_views_faster() {
    use crate::shared::camera_speed::CameraSpeed;
    let run = |speed: Option<CameraSpeed>, tactical: bool| {
        let db = sta_content::fake::db();
        let def = db.key("fx_cruiser").unwrap();
        let view = WorldView { units: vec![unit(2, def, 180)], visibility: vec![(PlayerId(0), vec![EntityId(2)])], ..default() };
        let (mut app, cam) = app_over(db, &view);
        app.init_resource::<crate::shared::keys::KeyBindings>()
            .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(std::time::Duration::from_millis(50)));
        if let Some(speed) = speed {
            app.insert_resource(speed);
        }
        app.update();
        if tactical {
            app.world_mut().resource_mut::<TacticalView>().request_toggle();
        }
        app.update();
        // Yaw and the logarithm of the distance.
        let pose = |app: &App| match &app.world().resource::<TacticalView>().shot {
            Some(shot) => Vec2::new(shot.framing.yaw, shot.framing.zoom.ln()),
            None => app.world().get::<Orbit>(cam).map(|o| Vec2::new(o.yaw, o.dist.ln())).unwrap(),
        };
        let mut moved = Vec::new();
        let mut step = |app: &mut App| {
            let before = pose(app);
            app.update();
            moved.push(pose(app) - before);
        };
        let keys = |app: &mut App, held: &[KeyCode]| {
            let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            keys.reset_all();
            held.iter().for_each(|&key| keys.press(key));
        };
        keys(&mut app, &[KeyCode::ControlLeft, KeyCode::ArrowRight]);
        step(&mut app);
        keys(&mut app, &[KeyCode::ControlLeft, KeyCode::ArrowDown]);
        step(&mut app);
        keys(&mut app, &[]);
        app.world_mut().resource_mut::<AccumulatedMouseScroll>().delta.y = -1.0;
        step(&mut app);
        moved
    };
    for tactical in [false, true] {
        let own = run(None, tactical);
        assert!(own[0].x < 0.0 && own[1].y > 0.0 && own[2].y > 0.0, "{tactical}: {own:?}");
        assert_eq!(run(Some(CameraSpeed::default()), tactical), own);
        let fast = run(Some(CameraSpeed { turn: 2.0, tactical_turn: 3.0, zoom: 2.0, ..default() }), tactical);
        let turn = if tactical { 3.0 } else { 2.0 };
        assert!((fast[0].x - turn * own[0].x).abs() < 1e-3, "{tactical}: {fast:?} {own:?}");
        for i in [1, 2] {
            assert!((fast[i].y - 2.0 * own[i].y).abs() < 1e-3, "{tactical}: {fast:?} {own:?}");
        }
    }
}
