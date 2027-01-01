use std::sync::Arc;

use sta_content::{ContentDb, Profile, UnitDef};
use sta_core::{ContentKey, Fixed, PlayerId};
use sta_sim::command::{Command, LocalRouter};
use sta_sim::view::UnitFlags;
use sta_sim::{TickOutput, UnitView, WorldSource, WorldView};

use super::*;

const RED: Color = Color::srgb(1.0, 0.0, 0.0);
const BLUE: Color = Color::srgb(0.0, 0.0, 1.0);
const GOLD: Color = Color::srgb(1.0, 0.8, 0.0);

struct Still(Arc<WorldView>);
impl WorldSource for Still {
    sta_sim::stateless_source!();
    fn step(&mut self, _: &[Command]) -> TickOutput {
        TickOutput { view: self.0.clone(), events: Vec::new() }
    }
    fn view(&self) -> Arc<WorldView> {
        self.0.clone()
    }
}

fn unit(id: u32, def: ContentKey, owner: u8) -> UnitView {
    UnitView {
        id: EntityId(id), def, owner: PlayerId(owner), pos: sta_core::Vec3::ZERO, heading: (Fixed::ZERO, Fixed::ONE), speed: Fixed::ZERO,
        hull: [Fixed::from_int(100); 2], shields: [[Fixed::ZERO; 2]; 4], flags: UnitFlags::default(), progress: None, crew: None,
        energy: None, autonomy: None,
    }
}

/// Invented content: a hull class and a backdrop class.
fn content(profile: Profile) -> (ContentRes, ContentKey, ContentKey) {
    let db = ContentDb::builder()
        .profile(profile)
        .unit(UnitDef::new("tx_hull", "cruiser"))
        .unit(UnitDef::new("tx_backdrop", "background_obj"))
        .build()
        .expect("invented content");
    let (hull, backdrop) = (db.key("tx_hull").unwrap(), db.key("tx_backdrop").unwrap());
    (ContentRes(Arc::new(db)), hull, backdrop)
}

#[test]
fn the_pass_ends_with_the_oldest_writer_and_a_projection_takes_the_one_drawn_before_it() {
    let writers = [(EntityId(7), RED), (EntityId(3), BLUE), (EntityId(12), GOLD)];
    assert_eq!(last_object_colour(&writers), Some(BLUE), "the lowest id is drawn last");
    assert_eq!(last_object_colour(&[]), None, "nothing written: the colour stands");
    assert_eq!(projection_colour(&writers, EntityId(5), GOLD), RED, "the nearest newer object is drawn just before it");
    assert_eq!(projection_colour(&writers, EntityId(8), BLUE), GOLD);
    assert_eq!(projection_colour(&writers, EntityId(20), GOLD), GOLD, "the newest: the colour the frame started with");
    assert_eq!(projection_colour(&writers, EntityId(20), RED), RED);
    assert_eq!(SharedTeamColour::default().0, Color::srgb(0.0, 1.0, 0.0), "the engine starts pure green");
    assert!(shares_team_colour(Profile::Fo4) && shares_team_colour(Profile::Sta2Classic) && !shares_team_colour(Profile::Sta1Classic));
}

fn view_app(profile: Profile, units: Vec<UnitView>) -> App {
    let mut app = App::new();
    app.add_systems(Update, update);
    app.insert_resource(content(profile).0);
    app.init_resource::<SharedTeamColour>();
    app.insert_resource(SimLink::new(Box::new(Still(Arc::new(WorldView { units, ..Default::default() }))), Box::new(LocalRouter::new()), PlayerId(0)));
    app.insert_resource(TeamColours(vec![("neutral".into(), Color::WHITE), ("first".into(), RED), ("second".into(), GOLD)]));
    app
}

fn link(app: &mut App, id: u32, e: Entity) {
    if !app.world().contains_resource::<SimEntities>() {
        app.init_resource::<SimEntities>();
    }
    app.world_mut().resource_mut::<SimEntities>().0.insert(EntityId(id), e);
}

fn shared(app: &App) -> Color {
    app.world().resource::<SharedTeamColour>().0
}

#[test]
fn the_shared_colour_is_the_oldest_drawn_object_s_and_follows_it() {
    let (_, hull, backdrop) = content(Profile::Fo4);
    let units = vec![unit(1, backdrop, 0), unit(2, hull, 1), unit(3, hull, 0), unit(4, hull, 1), unit(6, hull, 0)];
    let mut app = view_app(Profile::Fo4, units);
    // 1: a backdrop (not an object draw); 2: hidden; 3: blue; 4: a map-drawn object with no colour of its own (its
    // owner's, palette entry 2); 6: red.
    let backdrop_e = app.world_mut().spawn((TeamColour(GOLD), Visibility::Inherited)).id();
    let hidden = app.world_mut().spawn((TeamColour(GOLD), Visibility::Hidden)).id();
    let oldest = app.world_mut().spawn((TeamColour(BLUE), Visibility::Inherited)).id();
    let map_drawn = app.world_mut().spawn(Visibility::Inherited).id();
    let newest = app.world_mut().spawn((TeamColour(RED), Visibility::Inherited)).id();
    for (id, e) in [(1, backdrop_e), (2, hidden), (3, oldest), (4, map_drawn), (6, newest)] {
        link(&mut app, id, e);
    }
    app.update();
    assert_eq!(shared(&app), BLUE, "the oldest drawn object; the backdrop and the hidden one write nothing");

    // It goes out of sight (the units view drops it): the next oldest, coloured by its owner.
    app.world_mut().resource_mut::<SimEntities>().0.remove(&EntityId(3));
    app.world_mut().despawn(oldest);
    app.update();
    assert_eq!(shared(&app), GOLD);

    // Nothing writes: the colour stands.
    app.world_mut().resource_mut::<SimEntities>().0.clear();
    app.update();
    assert_eq!(shared(&app), GOLD);
}

#[test]
fn an_object_past_the_culling_distance_writes_nothing_until_the_camera_is_near() {
    let (_, hull, _) = content(Profile::Fo4);
    let mut app = view_app(Profile::Fo4, vec![unit(1, hull, 0), unit(2, hull, 0)]);
    app.insert_resource(CullParams { cull: 50.0, object_culling: true, ..default() });
    app.init_resource::<ScriptView>();
    let camera = app.world_mut().spawn((Camera3d::default(), GlobalTransform::from_xyz(0.0, 0.0, 0.0))).id();
    let far = app.world_mut().spawn((TeamColour(BLUE), Visibility::Inherited, Transform::from_xyz(51.0, 0.0, 0.0))).id();
    // Behind the camera, inside the distance: off screen, but drawn as far as the colour goes.
    let near = app.world_mut().spawn((TeamColour(RED), Visibility::Inherited, Transform::from_xyz(0.0, 0.0, 49.0))).id();
    link(&mut app, 1, far);
    link(&mut app, 2, near);
    app.update();
    assert_eq!(shared(&app), RED, "the older one is too far to be drawn");

    app.world_mut().entity_mut(camera).insert(GlobalTransform::from_xyz(2.0, 0.0, 0.0));
    app.update();
    assert_eq!(shared(&app), BLUE);

    // Height counts for a quarter.
    app.world_mut().entity_mut(camera).insert(GlobalTransform::from_xyz(51.0, 190.0, 0.0));
    app.update();
    assert_eq!(shared(&app), BLUE);
    app.world_mut().entity_mut(camera).insert(GlobalTransform::from_xyz(51.0, 210.0, 0.0));
    app.world_mut().resource_mut::<SharedTeamColour>().0 = GOLD;
    app.update();
    assert_eq!(shared(&app), GOLD, "both too far: the colour stands");

    // A script's distance holds.
    app.world_mut().resource_mut::<ScriptView>().cull = Some(60.0);
    app.update();
    assert_eq!(shared(&app), BLUE);
}

#[test]
fn big_craft_and_flagged_classes_are_drawn_from_farther_away() {
    let limits = CullParams { cull: 50.0, object_culling: true, ..default() };
    let mut big = UnitDef::new("tx_big", "starbase");
    big.radius = Fixed::from_int(200);
    assert!(within_draw_distance(&limits, 100.0, Profile::Fo4, Some(&big)));
    assert!(!within_draw_distance(&limits, 101.0, Profile::Fo4, Some(&big)));
    big.class = sta_content::ClassLabel::new("nebula_obj");
    assert!(!within_draw_distance(&limits, 51.0, Profile::Fo4, Some(&big)), "a nebula keeps the plain distance");
    big.raw = Arc::new(sta_odf::resolve("tx_big", &mut |_| Some("renderIgnoreCameraDistance = 1\n".to_owned())).unwrap());
    assert!(within_draw_distance(&limits, 5000.0, Profile::Fo4, Some(&big)));
    assert!(within_draw_distance(&limits, 5000.0, Profile::FleetOps4, Some(&big)));
    assert!(!within_draw_distance(&limits, 5000.0, Profile::Sta2Classic, Some(&big)), "a hook key");
    assert!(within_draw_distance(&CullParams { object_culling: false, ..limits }, 5000.0, Profile::Sta2Classic, None), "no culling key: nothing is too far");
}

#[test]
fn a_projection_takes_the_colour_drawn_before_it_and_writes_none() {
    let (_, hull, _) = content(Profile::Fo4);
    let units = vec![unit(2, hull, 0), unit(5, hull, 0), unit(8, hull, 0), unit(9, hull, 0)];
    let mut app = view_app(Profile::Fo4, units);
    let older = app.world_mut().spawn((TeamColour(BLUE), Visibility::Inherited)).id();
    let newer = app.world_mut().spawn((TeamColour(GOLD), Visibility::Inherited)).id();
    let projected_child = app.world_mut().spawn((TeamColour(RED), ProjectedModel)).id();
    let projector = app
        .world_mut()
        .spawn((TeamColour(RED), Visibility::Inherited, ProjectionVisual { child: projected_child, model: hull, owner: PlayerId(1) }))
        .id();
    let newest_child = app.world_mut().spawn((TeamColour(RED), ProjectedModel)).id();
    let newest = app
        .world_mut()
        .spawn((TeamColour(RED), Visibility::Inherited, ProjectionVisual { child: newest_child, model: hull, owner: PlayerId(1) }))
        .id();
    for (id, e) in [(2, older), (5, projector), (8, newer), (9, newest)] {
        link(&mut app, id, e);
    }
    app.update();
    assert_eq!(shared(&app), BLUE, "a projected object writes no colour; the oldest writer is drawn last");
    let team = |app: &App, e: Entity| app.world().get::<TeamColour>(e).unwrap().0;
    assert_eq!(team(&app, projected_child), GOLD, "the object drawn just before it");
    assert_eq!(team(&app, newest_child), Color::srgb(0.0, 1.0, 0.0), "the newest: what the frame began with (the start colour)");
    app.update();
    assert_eq!(team(&app, newest_child), BLUE, "next frame: what the last pass ended with");
}

#[test]
fn armada_one_leaves_the_shared_colour_alone() {
    let (_, hull, _) = content(Profile::Sta1Classic);
    let mut app = view_app(Profile::Sta1Classic, vec![unit(1, hull, 0)]);
    let e = app.world_mut().spawn((TeamColour(BLUE), Visibility::Inherited)).id();
    link(&mut app, 1, e);
    app.update();
    assert_eq!(shared(&app), SharedTeamColour::default().0);
}

struct Model {
    root: Entity,
    team: Entity,
    plain: Entity,
}

/// A model root with one `team*` group and one plain group under a node, as the model code spawns them.
fn model(app: &mut App, root: impl Bundle, team_base: &Handle<StandardMaterial>, plain_base: &Handle<StandardMaterial>) -> Model {
    let root = app.world_mut().spawn(root).id();
    let node = app.world_mut().spawn(ChildOf(root)).id();
    let team = app
        .world_mut()
        .spawn((ModelPart { node: 0, group: 0, base: team_base.clone() }, MeshMaterial3d(team_base.clone()), TeamPart, ChildOf(node)))
        .id();
    let plain = app
        .world_mut()
        .spawn((ModelPart { node: 0, group: 1, base: plain_base.clone() }, MeshMaterial3d(plain_base.clone()), ChildOf(node)))
        .id();
    Model { root, team, plain }
}

fn tint_app(profile: Profile) -> (App, Handle<StandardMaterial>, Handle<StandardMaterial>) {
    let mut app = App::new();
    app.add_systems(Update, tint);
    app.insert_resource(content(profile).0);
    app.insert_resource(SharedTeamColour(BLUE));
    app.init_resource::<Assets<StandardMaterial>>();
    let mut materials = app.world_mut().resource_mut::<Assets<StandardMaterial>>();
    let team = materials.add(StandardMaterial { base_color: Color::WHITE, ..default() });
    let plain = materials.add(StandardMaterial { base_color: Color::WHITE, ..default() });
    (app, team, plain)
}

fn drawn(app: &App, part: Entity) -> Color {
    let handle = &app.world().get::<MeshMaterial3d<StandardMaterial>>(part).unwrap().0;
    app.world().resource::<Assets<StandardMaterial>>().get(handle).unwrap().base_color
}

fn ordnance() -> OrdnanceModel {
    OrdnanceModel { name: "tx_pulse".into(), field: None }
}

#[test]
fn ordnance_models_draw_their_team_groups_in_the_shared_colour() {
    let (mut app, team_base, plain_base) = tint_app(Profile::Fo4);
    let a = model(&mut app, ordnance(), &team_base, &plain_base);
    let b = model(&mut app, ordnance(), &team_base, &plain_base);
    app.update();
    assert_eq!(drawn(&app, a.team), BLUE, "not the shooter's, not white: the shared colour");
    assert_eq!(drawn(&app, a.plain), Color::WHITE, "a plain group keeps its own colour");
    assert_eq!(drawn(&app, b.team), BLUE);
    assert_eq!(
        app.world().get::<MeshMaterial3d<StandardMaterial>>(a.team).unwrap().0,
        app.world().get::<MeshMaterial3d<StandardMaterial>>(b.team).unwrap().0,
        "every model ordnance shares the one recoloured material"
    );
    assert_eq!(app.world().resource::<Assets<StandardMaterial>>().get(&team_base).unwrap().base_color, Color::WHITE, "the shared base stays");

    // The oldest object changes: live shots follow on the next frame.
    app.world_mut().resource_mut::<SharedTeamColour>().0 = GOLD;
    app.update();
    assert_eq!(drawn(&app, a.team), GOLD);
    assert_eq!(drawn(&app, b.team), GOLD);
    assert_eq!(drawn(&app, a.plain), Color::WHITE);
}

#[test]
fn a_projected_model_draws_its_team_groups_in_its_projection_colour() {
    let (mut app, team_base, plain_base) = tint_app(Profile::Sta2Classic);
    let p = model(&mut app, (ProjectedModel, TeamColour(RED)), &team_base, &plain_base);
    // A unit's own model is not touched here (`render::appearance` colours it).
    let own = model(&mut app, TeamColour(GOLD), &team_base, &plain_base);
    app.update();
    assert_eq!(drawn(&app, p.team), RED);
    app.world_mut().get_mut::<TeamColour>(p.root).unwrap().0 = BLUE;
    app.update();
    assert_eq!(drawn(&app, p.team), BLUE);
    assert_eq!(drawn(&app, p.plain), Color::WHITE);
    assert_eq!(drawn(&app, own.team), Color::WHITE);
}

#[test]
fn armada_one_ordnance_models_stay_white() {
    let (mut app, team_base, plain_base) = tint_app(Profile::Sta1Classic);
    let m = model(&mut app, ordnance(), &team_base, &plain_base);
    app.update();
    assert_eq!(drawn(&app, m.team), Color::WHITE);
}

/// Hull lighting on (the default): `hulls::apply` turns each opaque part's standard material into a hull material
/// after `tint`, as in the game's order.
fn hull_app() -> (App, Handle<StandardMaterial>, Handle<StandardMaterial>) {
    use crate::render::hulls::{HullApply, HullLighting, HullMaterials, HullView};
    let (mut app, team, plain) = tint_app(Profile::Fo4);
    app.init_resource::<Assets<HullMaterial>>()
        .init_resource::<HullMaterials>()
        .init_resource::<HullView>()
        .init_resource::<HullLighting>()
        .add_systems(Update, crate::render::hulls::apply.in_set(HullApply).after(tint));
    assert!(app.world().resource::<HullLighting>().on, "hull lighting is on by default");
    (app, team, plain)
}

/// The colour a part's hull material is drawn in (its tint), `None` while it draws no hull material.
fn hull_drawn(app: &App, part: Entity) -> Option<Color> {
    let handle = &app.world().get::<MeshMaterial3d<HullMaterial>>(part)?.0;
    let t = app.world().resource::<Assets<HullMaterial>>().get(handle)?.params.tint;
    Some(Color::linear_rgb(t.x, t.y, t.z))
}

fn close(a: Option<Color>, b: Color) -> bool {
    a.is_some_and(|a| {
        let (a, b) = (a.to_srgba(), b.to_srgba());
        (a.red - b.red).abs() < 1e-3 && (a.green - b.green).abs() < 1e-3 && (a.blue - b.blue).abs() < 1e-3
    })
}

#[test]
fn with_the_hull_look_on_ordnance_and_projection_team_groups_follow_their_colour() {
    let (mut app, team_base, plain_base) = hull_app();
    let shot = model(&mut app, ordnance(), &team_base, &plain_base);
    let projection = model(&mut app, (ProjectedModel, TeamColour(RED)), &team_base, &plain_base);
    for part in [shot.team, shot.plain, projection.team, projection.plain] {
        app.world_mut().entity_mut(part).insert(crate::render::hulls::HullPart::default());
    }
    app.update();
    app.update();
    assert!(close(hull_drawn(&app, shot.team), BLUE), "{:?}", hull_drawn(&app, shot.team));
    assert!(close(hull_drawn(&app, projection.team), RED));
    assert!(close(hull_drawn(&app, shot.plain), Color::WHITE));

    app.world_mut().resource_mut::<SharedTeamColour>().0 = GOLD;
    app.world_mut().get_mut::<TeamColour>(projection.root).unwrap().0 = BLUE;
    app.update();
    assert!(close(hull_drawn(&app, shot.team), GOLD), "the hull-drawn shot follows the shared colour: {:?}", hull_drawn(&app, shot.team));
    assert!(close(hull_drawn(&app, projection.team), BLUE), "the hull-drawn projection follows its colour");
    assert!(close(hull_drawn(&app, shot.plain), Color::WHITE));
    assert!(app.world().get::<MeshMaterial3d<StandardMaterial>>(shot.team).is_none(), "drawn as a hull again, not as the standard material");
    // Settled: nothing is rebound on a frame where nothing changed.
    let before = app.world().get::<MeshMaterial3d<HullMaterial>>(shot.team).unwrap().0.clone();
    app.update();
    assert_eq!(app.world().get::<MeshMaterial3d<HullMaterial>>(shot.team).unwrap().0, before);
}
