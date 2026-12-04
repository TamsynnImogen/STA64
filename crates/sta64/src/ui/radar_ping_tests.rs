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
    send(&mut app, "A2.MinimapMessage", vec![Arg::Int(7), Arg::Int(9), Arg::Num(Fixed::ONE)]);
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
