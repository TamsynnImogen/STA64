use super::*;
use super::tests::{app, chord, hotkey, mouse, point, press};

fn pickable(app: &mut App, id: EntityId) -> Entity {
    app.world_mut().spawn((
        crate::sim_link::SimEntity(id),
        crate::render::units::SelectRadius(20.0),
        Transform::IDENTITY,
        GlobalTransform::IDENTITY,
    )).id()
}

#[test]
fn held_drag_previews_at_pointer_offset_then_commits_one_undoable_move() {
    let (mut app, id) = app();
    app.add_systems(Update, crate::render::units::place.in_set(GameSet::Interpolate));
    let drawn = pickable(&mut app, id);
    hotkey(&mut app);
    let cursor = Vec2::new(500.0, 400.0);
    point(&mut app, cursor, Vec3::new(10.0, 0.0, 0.0));
    mouse(&mut app, true);
    assert_eq!(app.world().resource::<Selection>().0, [id]);
    point(&mut app, cursor + Vec2::X * 4.0, Vec3::new(20.0, 0.0, -5.0));
    mouse(&mut app, true);
    assert!(app.world().resource::<Editing>().preview_position(id).is_none(), "small travel remains a click");
    point(&mut app, cursor + Vec2::X * 35.0, Vec3::new(42.0, 0.0, -5.0));
    mouse(&mut app, true);
    let expected = [32.0, 0.0, 5.0];
    assert_eq!(app.world().resource::<Editing>().preview_position(id).unwrap().to_f32(), expected);
    assert_eq!(app.world().get::<Transform>(drawn).unwrap().translation, Vec3::new(32.0, 0.0, -5.0));
    assert_eq!(app.world().resource::<SimLink>().real_curr().unit(id).unwrap().pos.to_f32(), [0.0; 3],
        "holding must not edit the simulation");
    mouse(&mut app, false);
    assert!(app.world().resource::<Editing>().preview_position(id).is_none());
    assert_eq!(app.world().resource::<SimLink>().real_curr().unit(id).unwrap().pos.to_f32(), expected);
    chord(&mut app, KeyCode::KeyZ);
    assert_eq!(app.world().resource::<SimLink>().real_curr().unit(id).unwrap().pos.to_f32(), [0.0; 3]);
    chord(&mut app, KeyCode::KeyZ);
    assert_eq!(app.world().resource::<Editing>().status, "Nothing to undo");
}

#[test]
fn panel_capture_cancels_held_preview_and_release() {
    let (mut app, id) = app();
    pickable(&mut app, id);
    hotkey(&mut app);
    let cursor = Vec2::new(500.0, 400.0);
    point(&mut app, cursor, Vec3::ZERO);
    mouse(&mut app, true);
    point(&mut app, cursor + Vec2::X * 35.0, Vec3::new(42.0, 0.0, -5.0));
    mouse(&mut app, true);
    assert!(app.world().resource::<Editing>().preview_position(id).is_some());
    let panel = app.world_mut().query_filtered::<Entity, With<panel::Root>>().single(app.world()).unwrap();
    app.world_mut().get_mut::<bevy::ui::RelativeCursorPosition>(panel).unwrap().cursor_over = true;
    app.update();
    assert!(app.world().resource::<Editing>().preview_position(id).is_none());
    mouse(&mut app, false);
    assert_eq!(app.world().resource::<SimLink>().real_curr().unit(id).unwrap().pos.to_f32(), [0.0; 3]);
}

#[test]
fn hud_capture_blocks_press_and_cancels_release() {
    let (mut app, id) = app();
    pickable(&mut app, id);
    app.insert_resource(crate::ui::hud::HudPointer(true));
    hotkey(&mut app);
    let cursor = Vec2::new(500.0, 400.0);
    point(&mut app, cursor, Vec3::ZERO);
    mouse(&mut app, true);
    assert!(app.world().resource::<Selection>().0.is_empty());
    mouse(&mut app, false);

    app.world_mut().resource_mut::<crate::ui::hud::HudPointer>().0 = false;
    mouse(&mut app, true);
    assert_eq!(app.world().resource::<Selection>().0, [id]);
    point(&mut app, cursor + Vec2::X * 35.0, Vec3::new(42.0, 0.0, -5.0));
    mouse(&mut app, true);
    assert!(app.world().resource::<Editing>().preview_position(id).is_some());
    app.world_mut().resource_mut::<crate::ui::hud::HudPointer>().0 = true;
    mouse(&mut app, false);
    assert!(app.world().resource::<Editing>().preview_position(id).is_none());
    assert_eq!(app.world().resource::<SimLink>().real_curr().unit(id).unwrap().pos.to_f32(), [0.0; 3]);
}

#[test]
fn escape_cancels_a_held_drag_without_a_move() {
    let (mut app, id) = app();
    pickable(&mut app, id);
    hotkey(&mut app);
    let cursor = Vec2::new(500.0, 400.0);
    point(&mut app, cursor, Vec3::ZERO);
    mouse(&mut app, true);
    point(&mut app, cursor + Vec2::X * 35.0, Vec3::new(42.0, 0.0, -5.0));
    mouse(&mut app, true);
    assert!(app.world().resource::<Editing>().preview_position(id).is_some());
    press(&mut app, KeyCode::Escape);
    assert!(app.world().resource::<Editing>().preview_position(id).is_none());
    mouse(&mut app, false);
    assert_eq!(app.world().resource::<SimLink>().real_curr().unit(id).unwrap().pos.to_f32(), [0.0; 3]);
}

#[test]
fn box_and_shift_selection_edit_only_members_as_one_undo_step() {
    let (mut app, first) = app();
    hotkey(&mut app);
    let def = app.world().resource::<ContentRes>().0.key("fx_cruiser").unwrap();
    let mut add = |x| app.world_mut().resource_mut::<SimLink>().edit_placement(PlacementEdit::Place {
        def, owner: PlayerId(0), at: SimVec3::from_f32([x, 0.0, 0.0]),
    }).unwrap();
    let second = add(80.0);
    let other = add(160.0);
    pickable(&mut app, first);
    for (id, x) in [(second, 0.3), (other, 0.9)] {
        let e = pickable(&mut app, id);
        app.world_mut().entity_mut(e).insert(GlobalTransform::from_xyz(x, 0.0, 0.0));
    }
    point(&mut app, Vec2::new(425.0, 325.0), Vec3::X * 100.0);
    mouse(&mut app, true);
    point(&mut app, Vec2::new(700.0, 500.0), Vec3::X * 120.0);
    mouse(&mut app, false);
    assert_eq!(app.world().resource::<Selection>().0, [first, second]);
    let original = app.world().resource::<SimLink>().real_curr().unit(other).unwrap().clone();
    let world = app.world_mut();
    for (field, mut text) in world.query::<(&panel::InspectorField, &mut TextField)>().iter_mut(world) {
        if field.0 == "team" { text.text = "2".into(); }
        if field.0 == "yaw" { text.text = "45".into(); }
    }
    let button = world.query::<(Entity, &panel::Act)>().iter(world).find(|(_, a)| matches!(a, panel::Act::ApplyGroup)).unwrap().0;
    world.write_message(ButtonClicked(button));
    app.update();
    for owner in [1, 0, 1] {
        let view = app.world().resource::<SimLink>().real_curr();
        for id in [first, second] {
            let u = view.unit(id).unwrap();
            assert_eq!(u.owner, PlayerId(owner));
            if owner == 1 { assert!((u.heading.0.to_f32() - 0.707).abs() < 0.01); }
        }
        assert_eq!(view.unit(other), Some(&original));
        chord(&mut app, if owner == 1 { KeyCode::KeyZ } else { KeyCode::KeyY });
    }
    app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::ShiftLeft);
    point(&mut app, Vec2::new(500.0, 400.0), Vec3::ZERO);
    mouse(&mut app, true);
    assert_eq!(app.world().resource::<Selection>().0.len(), 1);
}
