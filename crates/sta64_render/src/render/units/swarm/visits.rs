//! Exercise the render clock with real parent and animated child transforms.
use super::*;
use crate::clock::ClockMode;

fn rig(kind: usize, count: usize) -> (App, Entity, Entity, Vec<Entity>) {
    let mut app = App::new();
    app.add_plugins(TransformPlugin)
        .insert_resource(AnimClock::new(ClockMode::Bench { step: 0.05 }, 3))
        .add_systems(Update, advance);
    let odf = sta_odf::resolve("test.odf", &mut |_| Some(
        "swarm0 = drone\nswarm0InteractionChance = 1\nswarm0InteractionTime = 0.4\nswarm0InteractionRadius = 0\nswarm0InteractionCapacity = 0".into()
    )).unwrap();
    let mut route = Route::read(&odf, "swarm0", count).unwrap();
    route.count = count;
    let host = app.world_mut().spawn(Transform::from_xyz(1.0, 2.0, 3.0)).id();
    let group = app.world_mut().spawn((Transform::IDENTITY, ChildOf(host))).id();
    let local = Vec3::X * 15.0;
    let point = app.world_mut().spawn((Transform::from_translation(local), ChildOf(host))).id();
    let mut points: [Vec<Point>; 2] = Default::default();
    points[kind].push(Point { entity: point, local: Some(local), reserved: count });
    let ids: Vec<_> = (0..count).map(|_| {
        app.world_mut().spawn((Transform::from_translation(local), ChildOf(group))).id()
    }).collect();
    let members = ids.iter().map(|&entity| Member {
        entity, motion: Motion { position: local, direction: Vec3::X }, speed: 5.0,
        leg: Leg::Approach(Visit { kind, slot: 0, offset: Vec3::ZERO }),
    }).collect();
    app.world_mut().entity_mut(group).insert(Traffic {
        host, route, seed: Seed(7), last: None, bounds: Bounds::new(Vec3::ZERO, 0.0, 0.0, None, 50.0), spacing: 2.0, points, members,
    });
    app.update();
    (app, group, point, ids)
}

fn tick(app: &mut App) {
    app.world_mut().resource_mut::<AnimClock>().ticked();
    app.update();
}

fn position(app: &App, id: Entity) -> Vec3 {
    app.world().get::<Transform>(id).unwrap().translation
}

#[test]
fn shared_visits_move_by_the_points_delta_without_losing_spacing() {
    let (mut app, group, point, ids) = rig(1, 2);
    tick(&mut app);
    let before = [position(&app, ids[0]), position(&app, ids[1])];
    assert!((before[0].distance(before[1]) - 2.0).abs() < 1e-4, "{before:?}");
    let delta = Vec3::new(1.0, 6.0, -8.0);
    app.world_mut().get_mut::<Transform>(point).unwrap().translation += delta;
    app.update(); // propagate the animated point while the game is paused
    assert_eq!(before[0], position(&app, ids[0]));
    tick(&mut app);
    for (i, &id) in ids.iter().enumerate() {
        assert!(position(&app, id).distance(before[i] + delta) < 1e-4);
    }
    let traffic = app.world().get::<Traffic>(group).unwrap();
    assert_eq!(traffic.points[1][0].reserved, 2);
    for _ in 0..30 {
        tick(&mut app);
        let traffic = app.world().get::<Traffic>(group).unwrap();
        if traffic.points[1][0].reserved == 0 {
            assert!(traffic.members.iter().all(|m| matches!(m.leg, Leg::Roam(_))));
            return;
        }
    }
    panic!("members never left the shared point");
}

#[test]
fn a_return_reserves_its_point_through_a_short_dwell_then_roams() {
    let (mut app, group, _, _) = rig(0, 1);
    tick(&mut app);
    let t = app.world().get::<Traffic>(group).unwrap();
    assert_eq!(t.points[0][0].reserved, 1);
    assert!(matches!(t.members[0].leg, Leg::Dwell { remaining, .. } if remaining > 0.0 && remaining <= 1.25));
    for _ in 0..80 {
        tick(&mut app);
        let t = app.world().get::<Traffic>(group).unwrap();
        if t.points[0][0].reserved == 0 {
            assert!(matches!(t.members[0].leg, Leg::Roam(_)));
            return;
        }
    }
    panic!("return slot never released");
}

#[test]
fn losing_an_animated_hardpoint_frees_the_reservation_without_a_teleport() {
    let (mut app, group, point, ids) = rig(INTERACTION, 1);
    tick(&mut app);
    let before = position(&app, ids[0]);
    app.world_mut().despawn(point);
    tick(&mut app);
    let traffic = app.world().get::<Traffic>(group).unwrap();
    assert!(matches!(traffic.members[0].leg, Leg::Roam(_)));
    assert_eq!(traffic.points[INTERACTION][0].reserved, 0);
    assert!(traffic.points[INTERACTION][0].local.is_none());
    assert!(position(&app, ids[0]).distance(before) < 1.0);
}

#[test]
fn the_whole_definition_shares_spacing_even_across_distant_indices() {
    for count in [16, 17, 64, 65, 256] {
        let (mut app, group, _, ids) = rig(INTERACTION, count);
        // Two coincident visits separated by half the array. The others
        // have already stopped at distinct points well outside the pair.
        let mut traffic = app.world_mut().get_mut::<Traffic>(group).unwrap();
        for (i, member) in traffic.members.iter_mut().enumerate() {
            let offset = if i == count / 2 { Vec3::ZERO } else { i as f32 * 4.0 * Vec3::X };
            member.motion.position += offset;
            member.leg = Leg::Dwell {
                visit: Visit { kind: INTERACTION, slot: 0, offset },
                previous: member.motion.position,
                remaining: 2.0,
            };
        }
        tick(&mut app);
        let gap = position(&app, ids[0]).distance(position(&app, ids[count / 2]));
        assert!((gap - 2.0).abs() < 1e-4, "{count} members, gap {gap}");
        assert_eq!(position(&app, ids[1]), Vec3::X * 19.0);
        assert_eq!(app.world().get::<Traffic>(group).unwrap().points[INTERACTION][0].reserved, count);
    }
}

#[test]
fn zero_dwell_releases_on_arrival_and_a_full_slot_forces_roaming() {
    let (mut app, group, _, _) = rig(INTERACTION, 1);
    let mut traffic = app.world_mut().get_mut::<Traffic>(group).unwrap();
    traffic.route.dwell = 0.0;
    traffic.route.returns = false;
    traffic.route.capacity[INTERACTION] = 1;
    assert!(matches!(traffic.after_roaming(), Leg::Roam(_)));
    assert_eq!(traffic.points[INTERACTION][0].reserved, 1);
    traffic.step(0.02);
    assert_eq!(traffic.points[INTERACTION][0].reserved, 0);
    assert!(matches!(traffic.members[0].leg, Leg::Roam(_)));
    assert!(matches!(traffic.after_roaming(), Leg::Approach(_)));
}

#[test]
fn construction_then_host_visibility_gates_the_entire_swarm() {
    use bevy::camera::visibility::VisibilityPlugin;
    use crate::render::construction::{sync_reveal, ConstructionDecor, ConstructionEdges, ConstructionPreview};
    use sta_sim::fake::ScriptedSource;

    let db = sta_content::ContentDb::builder().build().unwrap();
    let source = ScriptedSource::from_json5("{ units: [] }", &db).unwrap();
    let mut app = App::new();
    app.init_resource::<Assets<Mesh>>()
        .init_resource::<Assets<bevy::mesh::skinning::SkinnedMeshInverseBindposes>>()
        .init_resource::<ConstructionEdges>()
        .insert_resource(SimLink::new(
            Box::new(source), Box::new(sta_sim::command::LocalRouter::new()), sta_sim::PlayerId(0),
        ))
        .add_plugins((MinimalPlugins, VisibilityPlugin))
        .add_systems(Update, sync_reveal);
    let root = app.world_mut().spawn((Visibility::Visible, ConstructionPreview(0.25))).id();
    let group = spawn_group(&mut app.world_mut().commands(), root, true);
    app.world_mut().flush();
    let member = app.world_mut().spawn((Visibility::Inherited, ChildOf(group))).id();
    let visible = |app: &App| app.world().get::<InheritedVisibility>(member).unwrap().get();
    app.update();
    assert!(!visible(&app), "traffic leaked from an unfinished host");
    app.world_mut().entity_mut(root).insert(ConstructionPreview(1.0));
    app.update();
    assert!(visible(&app));
    assert!(app.world().get::<ConstructionDecor>(group).is_none());
    app.world_mut().entity_mut(root).insert(Visibility::Hidden);
    app.update();
    assert!(!visible(&app));
    app.world_mut().entity_mut(root).insert(Visibility::Visible);
    app.update();
    assert!(visible(&app));
    app.world_mut().despawn(root);
    assert!(app.world().get_entity(member).is_err());
}
