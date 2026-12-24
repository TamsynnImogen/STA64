//! Pitch and roll in the editor: kept by every way of editing, saved with the map, drawn while editing.

use sta_assets::a2fmt::Matrix34;

use super::inspector::Control;
use super::tests::{app, app_with_content, chord, hotkey, press};
use super::*;

const LEVEL: [f32; 9] = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];

fn close(got: [f32; 3], want: [f32; 3]) -> bool {
    got.into_iter().zip(want).all(|(a, b)| (a - b).abs() < 0.01)
}

/// Yaw, pitch and roll the map record of `id` has.
fn stored(app: &App, id: EntityId) -> [f32; 3] {
    let index = app.world().resource::<AuthoredIds>().0[&id];
    inspector::angles(app.world().resource::<Document>().object(index), (Fixed::ZERO, Fixed::ONE))
}

/// An open map whose objects are the units `ids` names, and an entity drawn for each.
fn open(app: &mut App, ids: &[EntityId]) -> Vec<Entity> {
    app.add_systems(Update, crate::render::units::place.in_set(GameSet::Interpolate));
    let link = app.world().resource::<SimLink>();
    let content = app.world().resource::<ContentRes>();
    let objects = ids.iter().zip(12..).map(|(&id, entity_id)| {
        let unit = link.real_curr().unit(id).unwrap();
        let at = unit.pos.to_f32();
        let mut transform = [0.0; 12];
        transform[..9].copy_from_slice(&LEVEL);
        transform[9..].copy_from_slice(&at);
        sta_bzn::MapObject {
            odf: content.0.name(unit.def).unwrap().into(), entity_id, team: 1, transform, initial_position: Some(at), ..default()
        }
    }).collect();
    let map = sta_bzn::Map { version: 3013, size: [4000.0, 100.0, 4000.0], objects, ..default() };
    let bytes = sta_bzn::write::write(&map).unwrap();
    app.insert_resource(Document::new("bzn/test.bzn".into(), bytes, map).unwrap());
    app.insert_resource(AuthoredIds(ids.iter().copied().zip(0..).collect()));
    hotkey(app);
    ids.iter().map(|&id| app.world_mut().spawn((crate::sim_link::SimEntity(id), Transform::IDENTITY)).id()).collect()
}

/// Open the inspector on `id`, type the values and press OK, as the player does.
fn inspect(app: &mut App, id: EntityId, values: &[(&str, &str)]) {
    app.world_mut().resource_mut::<Editing>().inspected = Some(id);
    app.update();
    let world = app.world_mut();
    let mut fields = world.query::<(&panel::InspectorField, &mut TextField)>();
    for (key, value) in values {
        let (_, mut field) = fields.iter_mut(world).find(|(field, _)| field.0 == *key).expect(key);
        field.text = (*value).into();
    }
    let mut buttons = world.query::<(Entity, &panel::Act)>();
    let ok = buttons.iter(world).find(|(_, act)| matches!(act, panel::Act::ApplyStats)).unwrap().0;
    world.write_message(ButtonClicked(ok));
    app.update();
    app.update();
    let editing = app.world().resource::<Editing>();
    assert!(editing.inspected.is_none(), "{}", editing.inspector_error);
}

fn drawn(app: &App, entity: Entity) -> Quat {
    app.world().get::<Transform>(entity).unwrap().rotation
}

/// The rotation the map loader gives scenery with the same matrix.
fn authored(app: &App, id: EntityId) -> Quat {
    let index = app.world().resource::<AuthoredIds>().0[&id];
    let m = app.world().resource::<Document>().object(index).unwrap().transform;
    crate::render::model_scene::to_bevy(&Matrix34 { m }).rotation
}

fn same(a: Quat, b: Quat) -> bool {
    a.angle_between(b) < 0.01
}

#[test]
fn an_edit_of_pitch_or_roll_alone_is_kept_drawn_and_undone() {
    for (key, want) in [("pitch", [0.0, 30.0, 0.0]), ("roll", [0.0, 0.0, 30.0])] {
        let (mut app, id) = app();
        let entity = open(&mut app, &[id])[0];
        app.update();
        let level = drawn(&app, entity);
        inspect(&mut app, id, &[(key, "30")]);
        assert!(close(stored(&app, id), want), "{key}: {:?}", stored(&app, id));
        assert!(!same(drawn(&app, entity), level), "{key} is drawn");
        assert!(same(drawn(&app, entity), authored(&app, id)), "{key} is drawn as scenery with that matrix is");
        assert_eq!(app.world().resource::<SimLink>().real_curr().unit(id).unwrap().heading, (Fixed::ZERO, Fixed::ONE));

        chord(&mut app, KeyCode::KeyZ);
        app.update();
        assert!(close(stored(&app, id), [0.0; 3]), "{key} undone");
        assert!(same(drawn(&app, entity), level));
        chord(&mut app, KeyCode::KeyY);
        app.update();
        assert!(close(stored(&app, id), want), "{key} redone");
        assert!(same(drawn(&app, entity), authored(&app, id)));
        // A later edit of something else leaves it alone.
        inspect(&mut app, id, &[("x", "45")]);
        assert!(close(stored(&app, id), want), "{key} after a move");
    }
}

/// Changing any one row the inspector lets the player edit is a change, and changing none is not.
#[test]
fn every_editable_row_counts_as_a_change() {
    let mut ship = sta_content::UnitDef::new("fx_cruiser", "freighter");
    ship.race = "red".into();
    ship.hull = Fixed::from_int(100);
    ship.shields.max = Fixed::from_int(50);
    ship.crew = Fixed::from_int(40);
    ship.system_hit_points = [Fixed::from_int(40); 5];
    let content = sta_content::ContentDb::builder().unit(ship).build().unwrap();
    let (mut app, id) = app_with_content(content);
    open(&mut app, &[id]);
    let world = app.world();
    let (link, content) = (world.resource::<SimLink>(), world.resource::<ContentRes>());
    let object = world.resource::<Document>().object(0);
    let strings = default();
    let rows = inspector::rows(id, link, Some(content), object, None, true, true, &strings);
    let shown: BTreeMap<_, _> = rows.iter().filter_map(|row| Some((row.key?, row.value.as_str()))).collect();
    let changed = |inputs: &BTreeMap<&str, &str>| {
        inspector::plan(id, link, content, object, None, None, true, inputs, false, &strings).map(|plan| plan.changed)
    };
    assert_eq!(changed(&shown), Ok(false));
    for key in ["pitch", "roll", "yaw", "x", "label", "hull", "shields", "race", "captain", "engines_on"] {
        assert!(shown.contains_key(key), "{key} is a row");
    }
    for row in &rows {
        let Some(key) = row.key else { continue };
        let value = match row.control {
            Control::Check => if row.value == "1" { "0".into() } else { "1".into() },
            Control::Team => ((row.value.parse::<u8>().unwrap() + 1) % 9).to_string(),
            Control::Race(_) => String::new(),
            Control::Text => match (key, row.value.parse::<f64>()) {
                ("label" | "name" | "captain" | "registry", _) | (_, Err(_)) => "changed".into(),
                // A current value stays below its maximum.
                (_, Ok(n)) if n > 0.0 && !key.starts_with("max") => (n * 0.5).to_string(),
                (_, Ok(n)) => (n + 10.0).to_string(),
            },
        };
        let mut inputs = shown.clone();
        inputs.insert(key, &value);
        assert_eq!(changed(&inputs), Ok(true), "{key}: {:?} -> {value:?}", row.value);
    }
}

#[test]
fn ships_stations_moons_and_wormholes_are_drawn_tilted_while_editing_only() {
    let fake = sta_content::fake::db();
    let mut content = sta_content::ContentDb::builder().profile(fake.profile()).features(fake.features().clone());
    for weapon in fake.weapons() {
        content = content.weapon(weapon.clone());
    }
    for unit in fake.units() {
        content = content.unit(unit.clone());
    }
    let content = content.unit(sta_content::UnitDef::new("fx_gate", "wormhole_obj")).build().unwrap();
    let keys = ["fx_station", "fx_moon", "fx_gate"].map(|odf| content.key(odf).unwrap());
    let (mut app, ship) = app_with_content(content);
    let mut ids = vec![ship];
    for (def, x) in keys.into_iter().zip([300.0, 600.0, 900.0]) {
        let at = SimVec3::from_f32([x, 0.0, 0.0]);
        let edit = PlacementEdit::Place { def, owner: sta_sim::world::NEUTRAL, at };
        ids.push(app.world_mut().resource_mut::<SimLink>().edit_placement(edit).expect("placed"));
    }
    let entities = open(&mut app, &ids);
    app.update();
    let level: Vec<_> = entities.iter().map(|&e| drawn(&app, e)).collect();
    for &id in &ids {
        inspect(&mut app, id, &[("pitch", "20"), ("roll", "-35")]);
    }
    for ((&id, &entity), &level) in ids.iter().zip(&entities).zip(&level) {
        assert!(!same(drawn(&app, entity), level), "{id:?}");
        assert!(same(drawn(&app, entity), authored(&app, id)), "{id:?}");
    }
    // Play draws what the simulation has: a heading.
    hotkey(&mut app);
    app.update();
    for (&entity, &level) in entities.iter().zip(&level) {
        assert!(same(drawn(&app, entity), level));
    }
}

#[test]
fn turning_one_or_several_objects_keeps_their_pitch_and_roll() {
    let (mut app, first) = app();
    let def = app.world().resource::<ContentRes>().0.key("fx_station").unwrap();
    let edit = PlacementEdit::Place { def, owner: PlayerId(0), at: SimVec3::from_f32([300.0, 0.0, 0.0]) };
    let second = app.world_mut().resource_mut::<SimLink>().edit_placement(edit).unwrap();
    let entities = open(&mut app, &[first, second]);
    inspect(&mut app, first, &[("pitch", "20"), ("roll", "10")]);
    inspect(&mut app, second, &[("roll", "-40")]);

    app.world_mut().resource_mut::<Selection>().0 = vec![first];
    press(&mut app, KeyCode::BracketRight);
    app.update();
    assert!(close(stored(&app, first), [90.0, 20.0, 10.0]), "{:?}", stored(&app, first));
    assert!(same(drawn(&app, entities[0]), authored(&app, first)), "map and simulation turned the same way");

    app.world_mut().resource_mut::<Selection>().0 = vec![first, second];
    press(&mut app, KeyCode::BracketLeft);
    app.update();
    assert!(close(stored(&app, first), [0.0, 20.0, 10.0]), "{:?}", stored(&app, first));
    assert!(close(stored(&app, second), [-90.0, 0.0, -40.0]), "{:?}", stored(&app, second));
    for (&id, &entity) in [first, second].iter().zip(&entities) {
        assert!(same(drawn(&app, entity), authored(&app, id)), "{id:?}");
    }
    chord(&mut app, KeyCode::KeyZ);
    assert!(close(stored(&app, first), [90.0, 20.0, 10.0]));
    assert!(close(stored(&app, second), [0.0, 0.0, -40.0]));
}

#[test]
fn a_saved_copy_has_the_tilt_when_it_is_opened_again() {
    let (mut app, id) = app();
    open(&mut app, &[id]);
    inspect(&mut app, id, &[("yaw", "50"), ("pitch", "-25"), ("roll", "15")]);
    let token = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let folder = std::env::temp_dir().join(format!("sta64-map-tilt-{}-{token}", std::process::id()));
    let path = app.world().resource::<Document>().save_copy(&folder).unwrap();
    let bytes = std::fs::read(&path).unwrap();
    std::fs::remove_dir_all(&folder).unwrap();
    let map = sta_bzn::parse(&bytes).unwrap();
    let reopened = Document::new("bzn/copy.bzn".into(), bytes, map).unwrap();
    assert_eq!(reopened.object(0).unwrap().transform, app.world().resource::<Document>().object(0).unwrap().transform);
    let angles = inspector::angles(reopened.object(0), (Fixed::ZERO, Fixed::ONE));
    assert!(close(angles, [50.0, -25.0, 15.0]), "{angles:?}");
}

/// Past the vertical the front points the other way. The simulation's heading must be the one a reload
/// takes from the front, or the object turns round when the saved map is opened.
#[test]
fn a_pitch_past_the_vertical_keeps_heading_and_front_together() {
    let (mut app, id) = app();
    let entity = open(&mut app, &[id])[0];
    inspect(&mut app, id, &[("yaw", "30"), ("pitch", "120")]);
    let front = app.world().resource::<Document>().object(0).unwrap().transform;
    let front = Vec2::new(front[6], front[8]).normalize();
    let heading = app.world().resource::<SimLink>().real_curr().unit(id).unwrap().heading;
    assert!(front.abs_diff_eq(Vec2::new(heading.0.to_f32(), heading.1.to_f32()), 0.001), "{front} {heading:?}");
    assert!(same(drawn(&app, entity), authored(&app, id)));
    inspect(&mut app, id, &[("yaw", "0"), ("pitch", "90"), ("roll", "0")]);
    assert!(same(drawn(&app, entity), authored(&app, id)), "straight up");
    // Straight up there is no horizontal front: the heading is the yaw's, not its opposite.
    let heading = app.world().resource::<SimLink>().real_curr().unit(id).unwrap().heading;
    assert_eq!(heading, (Fixed::ZERO, Fixed::ONE));
}

/// Editing inside a match has no map record to keep a tilt in, so the rows do not take one.
#[test]
fn pitch_and_roll_are_read_only_without_a_map_record() {
    let (mut app, id) = app();
    hotkey(&mut app);
    app.world_mut().resource_mut::<Editing>().inspected = Some(id);
    app.update();
    let world = app.world_mut();
    let mut fields = world.query::<&panel::InspectorField>();
    let keys: Vec<_> = fields.iter(world).map(|field| field.0).collect();
    assert!(keys.contains(&"yaw") && !keys.contains(&"pitch") && !keys.contains(&"roll"), "{keys:?}");
}
