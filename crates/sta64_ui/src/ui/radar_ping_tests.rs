use super::*;
use std::sync::Arc;

use sta_core::{Fixed, Vec3 as SimVec3};
use sta_sim::command::LocalRouter;
use sta_sim::view::UnitFlags;
use sta_sim::{EntityId, PlayerId, Sim, UnitView, WorldView};

use super::super::radar::RadarMap;
use sta_sim::TICK_HZ;

/// A square one unit per grid unit, like the stock Armada I display, over a map of the same size
/// times ten: map (x, z) lands at (x / 10, 128 - z / 10).
const SIDE: f32 = 128.0;

fn app() -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, RadarPingPlugin))
        .insert_resource(RadarState { map: Some(RadarMap { min: Vec2::ZERO, size: 1280.0 }), ..default() })
        .insert_resource(AnimClock::default())
        .insert_resource(ScenePaths(vec![("p".into(), vec![[0.0, 9.0, 0.0], [640.0, 9.0, 960.0]])]));
    crate::app::configure_sets(&mut app);
    let unit = UnitView {
        id: EntityId(7),
        def: sta_content::fake::db().key("fx_cruiser").unwrap(),
        owner: PlayerId(1),
        pos: SimVec3::from_f32([320.0, 0.0, 640.0]),
        heading: (Fixed::ZERO, Fixed::ONE),
        speed: Fixed::ZERO,
        hull: [Fixed::ONE; 2],
        shields: [[Fixed::ZERO; 2]; 4],
        crew: None,
        energy: None,
        autonomy: None,
        flags: UnitFlags::SELECTABLE,
        progress: None,
    };
    let mut link = SimLink::new(Box::new(Sim::new(1)), Box::new(LocalRouter::new()), PlayerId(0));
    link.feed(Arc::new(WorldView { units: vec![unit], ..default() }));
    app.insert_resource(link);
    app.world_mut().spawn((RadarSquare, Node { width: Val::Px(SIDE), height: Val::Px(SIDE), ..default() }));
    app.update();
    app
}

fn send(app: &mut App, name: &str, args: Vec<Arg>) {
    app.world_mut().write_message(SimMsg(SimEvent::Present(Presentation::Call { name: name.into(), args })));
    app.update();
}

fn object(app: &mut App, id: u32, radius: i64, step: f64) {
    send(app, "A1.MinimapMessage", vec![Arg::Entity(EntityId(id)), Arg::Int(radius), Arg::Num(Fixed::from_f64(step))]);
}

fn run(app: &mut App, seconds: f64) {
    let mut clock = app.world_mut().resource_mut::<AnimClock>();
    for _ in 0..(seconds * TICK_HZ as f64).round() as u32 {
        clock.ticked();
    }
    app.update();
}

/// The drawn pieces' middles.
fn pieces(app: &mut App) -> Vec<Vec2> {
    let px = |v: Val| match v { Val::Px(v) => v, other => panic!("{other:?}") };
    app.world_mut()
        .query_filtered::<&Node, With<RadarPing>>()
        .iter(app.world())
        .map(|n| Vec2::new(px(n.left) + px(n.width) / 2.0, px(n.top) + px(n.height) / 2.0))
        .collect()
}

/// Centre and radius to the corners of a whole outline.
fn circle(app: &mut App) -> (Vec2, f32) {
    let mids = pieces(app);
    assert_eq!(mids.len(), SEGMENTS, "{mids:?}");
    let centre = mids.iter().sum::<Vec2>() / mids.len() as f32;
    let apothem = mids.iter().map(|m| m.distance(centre)).sum::<f32>() / mids.len() as f32;
    (centre, apothem / (std::f32::consts::PI / SEGMENTS as f32).cos())
}

fn near(got: (Vec2, f32), centre: Vec2, radius: f32) {
    assert!(got.0.distance(centre) < 0.01 && (got.1 - radius).abs() < 0.01, "{got:?}, want {centre} {radius}");
}

#[test]
fn a_ping_shrinks_a_unit_per_step_round_the_object_and_ends_after_radius_steps() {
    let mut app = app();
    object(&mut app, 7, 6, 0.5);
    near(circle(&mut app), Vec2::new(32.0, 64.0), 7.0);
    run(&mut app, 0.5);
    near(circle(&mut app), Vec2::new(32.0, 64.0), 6.0);
    run(&mut app, 2.0);
    near(circle(&mut app), Vec2::new(32.0, 64.0), 2.0);
    run(&mut app, 0.5);
    assert_eq!(pieces(&mut app), []);
}

#[test]
fn a_ping_holds_while_animation_time_stands() {
    let mut app = app();
    object(&mut app, 7, 6, 0.5);
    for _ in 0..200 {
        app.update();
    }
    near(circle(&mut app), Vec2::new(32.0, 64.0), 7.0);
}

#[test]
fn the_path_form_pings_the_numbered_point() {
    let mut app = app();
    let args = |path: &str, point| vec![Arg::Text(path.into()), Arg::Int(9), Arg::Num(Fixed::ONE), Arg::Int(point)];
    send(&mut app, "A1.MinimapMessage", args("p", 1));
    near(circle(&mut app), Vec2::new(64.0, 32.0), 10.0);
    run(&mut app, 20.0);
    for bad in [args("p", 2), args("p", -1), args("q", 0)] {
        send(&mut app, "A1.MinimapMessage", bad);
    }
    object(&mut app, 8, 9, 1.0);
    object(&mut app, 7, 0, 1.0);
    object(&mut app, 7, 9, 0.0);
    send(&mut app, "A2.MinimapMessage", vec![Arg::Int(8), Arg::Int(9), Arg::Num(Fixed::ONE)]);
    send(&mut app, "A2.MinimapMessage", vec![Arg::Int(-1), Arg::Int(9), Arg::Num(Fixed::ONE)]);
    assert_eq!(pieces(&mut app), [], "nothing for a missing point, path or object, or an empty ping");
}

#[test]
fn a_ping_is_cut_at_the_edge_of_the_minimap() {
    let mut app = app();
    send(&mut app, "A1.MinimapMessage", vec![Arg::Text("p".into()), Arg::Int(20), Arg::Num(Fixed::ONE), Arg::Int(0)]);
    let mids = pieces(&mut app);
    // The bottom left corner of the square: a quarter of the outline is inside.
    assert!((5..=7).contains(&mids.len()), "{mids:?}");
    assert!(mids.iter().all(|m| m.x >= 0.0 && m.x <= SIDE && m.y >= 0.0 && m.y <= SIDE), "{mids:?}");
}

#[test]
fn a_rebuilt_square_gets_the_running_ping_again() {
    let mut app = app();
    object(&mut app, 7, 6, 1.0);
    let old = app.world_mut().query_filtered::<Entity, With<RadarSquare>>().single(app.world()).unwrap();
    app.world_mut().despawn(old);
    app.world_mut().spawn((RadarSquare, Node { width: Val::Px(SIDE), height: Val::Px(SIDE), ..default() }));
    app.update();
    assert_eq!(pieces(&mut app).len(), SEGMENTS);
}

/// The drawn pieces' colours.
fn colours(app: &mut App) -> Vec<Color> {
    app.world_mut().query_filtered::<&BackgroundColor, With<RadarPing>>().iter(app.world()).map(|c| c.0).collect()
}

#[test]
fn armada_ii_draws_the_same_white_ring_from_a_handle_or_a_path_point() {
    let mut app = app();
    send(&mut app, "A2.MinimapMessage", vec![Arg::Int(7), Arg::Int(6), Arg::Num(Fixed::from_f64(0.5))]);
    near(circle(&mut app), Vec2::new(32.0, 64.0), 7.0);
    assert!(colours(&mut app).iter().all(|c| *c == Color::WHITE));
    run(&mut app, 3.0);
    assert_eq!(pieces(&mut app), [], "one call shrinks once and is gone");
    let path = vec![Arg::Text("p".into()), Arg::Int(9), Arg::Num(Fixed::ONE), Arg::Int(1)];
    send(&mut app, "A2.MinimapMessage", path.clone());
    near(circle(&mut app), Vec2::new(64.0, 32.0), 10.0);
    run(&mut app, 4.0);
    near(circle(&mut app), Vec2::new(64.0, 32.0), 6.0);
    // The script's next call restarts the ring at its full size.
    send(&mut app, "A2.MinimapMessage", path);
    let radii: Vec<f32> = {
        let mids = pieces(&mut app);
        let centre = Vec2::new(64.0, 32.0);
        mids.iter().map(|m| m.distance(centre) / (std::f32::consts::PI / SEGMENTS as f32).cos()).collect()
    };
    assert!(radii.iter().any(|r| (r - 10.0).abs() < 0.01) && radii.iter().any(|r| (r - 6.0).abs() < 0.01), "{radii:?}");
}

#[test]
fn a_lua_minimap_mark_draws_the_ring_at_its_position_in_its_colour() {
    let mut app = app();
    let n = |v: f64| Arg::Num(Fixed::from_f64(v));
    send(&mut app, "UI.addMinimapMark", vec![n(640.0), n(50.0), n(960.0), Arg::Int(4), n(0.5), n(1.0), n(0.0), n(0.0)]);
    near(circle(&mut app), Vec2::new(64.0, 32.0), 5.0);
    assert!(colours(&mut app).iter().all(|c| *c == Color::srgb(1.0, 0.0, 0.0)), "{:?}", colours(&mut app));
    run(&mut app, 2.0);
    assert_eq!(pieces(&mut app), []);
    send(&mut app, "UI.addMinimapMark", vec![n(640.0), n(50.0), n(960.0), Arg::Int(0), n(0.5), n(1.0), n(0.0), n(0.0)]);
    assert_eq!(pieces(&mut app), [], "an empty mark draws nothing");
}

/// The ring of an event's `Marker` starts again until its time is over; the ring that runs then is finished.
#[test]
fn an_events_mark_starts_again_until_its_time_is_over() {
    use crate::sim_link::{EventMarker, EventShow};
    for (time, rings) in [(0.0, 1), (3.0, 1), (3.5, 2), (7.0, 3)] {
        let mut app = app();
        let marker = Some(EventMarker { radius: 6, shrink: 0.5, time, color: [1.0, 0.0, 1.0] });
        app.world_mut().write_message(EventShown { at: SimVec3::from_f32([640.0, 0.0, 960.0]), show: EventShow { text: None, marker } });
        app.update();
        for ring in 0..rings {
            near(circle(&mut app), Vec2::new(64.0, 32.0), 7.0);
            run(&mut app, 2.5);
            near(circle(&mut app), Vec2::new(64.0, 32.0), 2.0);
            run(&mut app, 0.5);
            assert_eq!(pieces(&mut app).is_empty(), ring + 1 == rings, "time {time}, ring {ring}");
        }
    }
    let mut app = app();
    for (radius, shrink) in [(0, 0.5), (-3, 0.5), (6, 0.0)] {
        let marker = Some(EventMarker { radius, shrink, time: 0.0, color: [1.0; 3] });
        app.world_mut().write_message(EventShown { at: SimVec3::ZERO, show: EventShow { text: None, marker } });
    }
    app.update();
    assert_eq!(pieces(&mut app), []);
}
