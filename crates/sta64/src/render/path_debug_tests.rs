//! The path debug overlay's geometry, its picture and its keys (`render::path_debug`).

use super::*;
use sta_sim::command::{CommandKind, LocalRouter, Order};
use sta_sim::path_debug::{FieldNote, MovingNote, UnitPath, WatchNote};
use sta_sim::{Fixed, MoveStats, PlayerId, Sim};

fn near(a: [f32; 3], b: [f32; 3]) -> bool {
    (0..3).all(|i| (a[i] - b[i]).abs() < 1e-3)
}

#[test]
fn circle_points_lie_on_the_circle() {
    let pts = circle_points([10.0, 5.0, -20.0], 50.0, 16);
    assert_eq!(pts.len(), 16);
    assert!(near(pts[0], [60.0, 5.0, -20.0]));
    assert!(near(pts[4], [10.0, 5.0, 30.0]));
    for p in pts {
        assert!((((p[0] - 10.0).powi(2) + (p[2] + 20.0).powi(2)).sqrt() - 50.0).abs() < 1e-3);
    }
}

#[test]
fn ellipse_points_follow_the_sims_own_axes() {
    let fx = |v: f32| Fixed::from_f64(v as f64);
    let at = |x, z| SimVec3 { x: fx(x), y: Fixed::ZERO, z: fx(z) };
    // Heading (0, 1): its own x and z are the world's.
    let e = Ellipse { centre: at(100.0, 200.0), radii: (fx(40.0), fx(10.0)), heading: (Fixed::ZERO, Fixed::ONE) };
    let pts = ellipse_points(&e, 4);
    assert!(near(pts[0], [140.0, 0.0, 200.0]));
    assert!(near(pts[1], [100.0, 0.0, 210.0]));
    // Turned: every point is where `Ellipse::world` puts its own offset.
    let r = Ellipse { heading: (fx(0.6), fx(0.8)), ..e };
    let pts = ellipse_points(&r, 8);
    for (i, p) in pts.iter().enumerate() {
        let a = i as f32 / 8.0 * std::f32::consts::TAU;
        let (wx, wz) = r.world((fx(40.0 * a.cos()), fx(10.0 * a.sin()))).unwrap();
        assert!(near(*p, [100.0 + wx.to_f32(), 0.0, 200.0 + wz.to_f32()]), "{i}: {p:?}");
    }
}

#[test]
fn arrows_point_along_the_velocity_and_mirror_z_for_render() {
    let a = arrow([0.0, 0.0, 0.0], [0.0, 100.0], Color::WHITE);
    assert_eq!(a.len(), 3, "a shaft and two barbs");
    assert_eq!(a[0].b, Vec3::new(0.0, 0.0, -100.0));
    // The barbs lean back from the tip.
    assert!(a[1..].iter().all(|s| s.a == a[0].b && s.b.z > s.a.z));
    assert_eq!(arrow([1.0, 2.0, 3.0], [0.0, 0.0], Color::WHITE).len(), 1);
}

#[test]
fn the_side_arc_turns_the_way_the_judge_goes_round() {
    // Anticlockwise in map space (+1) starts at +X and turns towards +Z.
    let arc = side_arc([0.0, 0.0, 0.0], 10.0, 1, Color::WHITE);
    assert!(arc[0].b.z < 0.0, "map +Z is render -Z");
    let back = side_arc([0.0, 0.0, 0.0], 10.0, -1, Color::WHITE);
    assert!(back[0].b.z > 0.0);
}

fn v(x: i32, z: i32) -> SimVec3 {
    SimVec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::from_int(z) }
}

#[test]
fn segments_draw_every_part_of_the_picture() {
    let field = FieldNote { centre: v(0, 500), radius: Fixed::from_int(100), ring: Fixed::from_int(180), velocity: (Fixed::from_int(50), Fixed::ZERO), met: Some(Fixed::from_int(3)), at: Fixed::from_int(3), ghost: v(150, 500), tangents: vec![v(-170, 480), v(170, 480)] };
    let unit = UnitPath {
        id: EntityId(1),
        pos: v(0, 0),
        order: Some(v(0, 1000)),
        queued: vec![v(500, 1000)],
        route: vec![v(-200, 400), v(0, 1000)],
        planner_aim: Some(v(-200, 400)),
        steering_aim: Some(v(-180, 300)),
        moving: Some(MovingNote { decision: MovingDecision::Pass, side: 1, pass: Some(v(-180, 300)), may_wait: false, fields: vec![field] }),
        watch: Some(WatchNote { stalled: Fixed::from_int(3), replan_after: Fixed::from_int(20), give_up_after: Fixed::from_int(60), replanned: true, keep_out: Some((v(0, 200), Fixed::from_int(400))) }),
        leader: None,
    };
    let bare = UnitPath { id: EntityId(1), pos: v(0, 0), ..UnitPath::default() };
    let full = segments(&PathDebug { units: vec![unit.clone()], map: None });
    let none = segments(&PathDebug { units: vec![bare], map: None });
    assert!(none.is_empty(), "a craft with no order draws nothing");
    // The route's legs are drawn from the craft through its turn points, mirrored into render space.
    assert!(full.iter().any(|s| s.a == Vec3::ZERO && s.b == Vec3::new(-200.0, 0.0, -400.0)));
    // Three circles of ROUND segments at least: the decision ring, the field, its ghost, the keep-out.
    assert!(full.len() > 4 * ROUND, "{}", full.len());
    let text = panel_text(&PathDebug { units: vec![unit], map: None });
    assert_eq!(text, "#1 route 2 pts | fields PASS ccw 1 weighed 1 met | watch 3.0/60s replanned keep-out");
}

/// A live sim with one craft ordered across the map, behind a link, with the debug mode on.
fn link() -> (SimLink, EntityId) {
    let mut sim = Sim::new(7);
    let id = sim.spawn(0, SimVec3::ZERO, (Fixed::ZERO, Fixed::ONE), MoveStats::from_f32(140., 100., 1., 1., 1.));
    let mut link = SimLink::new(Box::new(sim), Box::new(LocalRouter::new()), PlayerId(0));
    link.submit(CommandKind::Order(Order::Move { units: vec![id], to: v(0, 2000), queue: false, mode: None }));
    link.tick().unwrap();
    (link, id)
}

fn rig() -> (App, EntityId) {
    let (link, id) = link();
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .insert_resource(link)
        .insert_resource(Selection(vec![id]))
        .insert_resource(DebugOverlay(true))
        .init_resource::<ButtonInput<KeyCode>>()
        .add_plugins(PathDebugPlugin);
    (app, id)
}

fn press(app: &mut App, keys: &[KeyCode]) {
    let mut input = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
    for &k in keys {
        input.press(k);
    }
    app.update();
    let mut input = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
    input.reset_all();
}

fn panel_text_now(app: &mut App) -> Option<String> {
    let mut q = app.world_mut().query_filtered::<(&Text, &Visibility), With<PathDebugPanel>>();
    q.iter(app.world()).next().filter(|(_, v)| **v != Visibility::Hidden).map(|(t, _)| t.0.clone())
}

#[test]
fn the_overlay_follows_the_selection_and_its_layer_keys_and_rests_while_debug_is_off() {
    let (mut app, id) = rig();
    app.update();
    app.update();
    let picture = app.world().resource::<PathDebugPicture>().picture.clone().expect("a picture of the selection");
    assert_eq!(picture.units.len(), 1);
    assert_eq!(picture.units[0].order, Some(v(0, 2000)));
    assert!(picture.map.is_none(), "the map layer starts off");
    assert!(panel_text_now(&mut app).is_some_and(|t| t.starts_with(&format!("#{}", id.0))));
    // Ctrl+F11: the map layer; the debug mode stays.
    press(&mut app, &[KeyCode::ControlLeft, KeyCode::F11]);
    app.update();
    assert!(app.world().resource::<PathDebugPicture>().picture.as_ref().is_some_and(|p| p.map.is_some()));
    // Shift+F11: the craft layer off.
    press(&mut app, &[KeyCode::ShiftLeft, KeyCode::F11]);
    app.update();
    assert!(app.world().resource::<PathDebugPicture>().picture.as_ref().is_some_and(|p| p.units.is_empty()));
    // The debug mode off: nothing is worked out and the panel hides.
    app.world_mut().resource_mut::<DebugOverlay>().0 = false;
    app.update();
    assert!(app.world().resource::<PathDebugPicture>().picture.is_none());
    assert_eq!(panel_text_now(&mut app), None);
}

#[test]
fn a_link_drawn_with_the_overlay_every_tick_keeps_the_digest_of_one_drawn_without() {
    let (mut app, _) = rig();
    let (mut plain, _) = link();
    app.world_mut().resource_mut::<PathDebugLayers>().map = true;
    for _ in 0..120 {
        app.update();
        assert!(app.world().resource::<PathDebugPicture>().picture.is_some());
        app.world_mut().resource_mut::<SimLink>().tick().unwrap();
        plain.tick().unwrap();
        assert_eq!(app.world().resource::<SimLink>().curr().digest, plain.curr().digest);
    }
}

#[test]
fn plain_f11_is_the_debug_modes_key_and_modified_f11_is_not() {
    let mut keys = ButtonInput::<KeyCode>::default();
    keys.press(KeyCode::F11);
    assert!(plain_f11(&keys));
    keys.press(KeyCode::ShiftRight);
    assert!(!plain_f11(&keys));
    keys.release(KeyCode::ShiftRight);
    keys.press(KeyCode::ControlLeft);
    assert!(!plain_f11(&keys));
}
