//! The hover pick follows the original's rule where the content follows it, and the pick by ray elsewhere
//! (#1164). The claim holder's own tests in `hover.rs` build no content: they stay on the pick by ray and are
//! unchanged.

use super::*;
use crate::render::units::SelectRadius;
use crate::sim_link::{Selection, SimEntity};
use sta_content::Profile;
use sta_sim::command::{Command, LocalRouter};
use sta_sim::source::WorldSource;
use sta_sim::view::{UnitFlags, UnitView, WorldView};
use sta_sim::{ContentKey, Fixed, PlayerId, TickOutput, Vec3 as SimVec3};
use std::sync::Arc;

struct Frozen(Arc<WorldView>);

impl WorldSource for Frozen {
    sta_sim::stateless_source!();
    fn step(&mut self, _: &[Command]) -> TickOutput {
        TickOutput { view: self.0.clone(), events: Vec::new() }
    }

    fn view(&self) -> Arc<WorldView> {
        self.0.clone()
    }
}

fn unit(speed: f32) -> UnitView {
    UnitView {
        id: EntityId(1),
        def: ContentKey::NONE,
        owner: PlayerId(0),
        pos: SimVec3::ZERO,
        heading: (Fixed::ZERO, Fixed::ONE),
        speed: Fixed::from_f64(f64::from(speed)),
        hull: [Fixed::ONE; 2],
        shields: [[Fixed::ZERO; 2]; 4],
        crew: None,
        energy: None,
        autonomy: None,
        flags: UnitFlags::SELECTABLE,
        progress: None,
    }
}

fn content(profile: Option<Profile>) -> Option<Arc<sta_content::ContentDb>> {
    profile.map(|p| Arc::new(sta_content::ContentDb::builder().profile(p).build().unwrap()))
}

/// One selectable unit at `(0, 0, -100)` seen by player 0, on content of `profile`.
fn app(profile: Option<Profile>, speed: f32) -> App {
    let view = Arc::new(WorldView { units: vec![unit(speed)], visibility: vec![(PlayerId(0), vec![EntityId(1)])], ..Default::default() });
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .init_resource::<HoveredUnit>()
        .init_resource::<Aim>()
        .init_resource::<HudPointer>()
        .insert_resource(Selection(vec![]))
        .insert_resource(SimLink::new(Box::new(Frozen(view.clone())), Box::new(LocalRouter::new()), PlayerId(0)))
        .insert_resource(HudFeed { view, player: PlayerId(0), selected: vec![], content: content(profile), ..Default::default() })
        .add_systems(Update, track);
    app.world_mut().spawn((SimEntity(EntityId(1)), SelectRadius(1.0), GlobalTransform::from(Transform::from_xyz(0.0, 0.0, -100.0))));
    app
}

/// A right-handed perspective (depth 0..1) for an 800 x 600 view, written out so the tests depend on no library
/// constructor.
fn projection() -> Mat4 {
    let (near, far) = (0.1f32, 1000.0f32);
    let f = 1.0 / 0.5f32.tan();
    Mat4::from_cols(
        Vec4::new(f / (800.0 / 600.0), 0.0, 0.0, 0.0),
        Vec4::new(0.0, f, 0.0, 0.0),
        Vec4::new(0.0, 0.0, far / (near - far), -1.0),
        Vec4::new(0.0, 0.0, near * far / (near - far), 0.0),
    )
}

const CENTRE: Vec2 = Vec2::new(400.0, 300.0);

/// The pointer at `cursor` (window pixels) with the ray through the unit, so the pick by ray would take it.
fn point_at(app: &mut App, cursor: Vec2) {
    app.insert_resource(Aim(Some(AimState {
        cursor,
        ray: Ray3d::new(Vec3::ZERO, Dir3::NEG_Z),
        clip_from_world: projection(),
        size: Vec2::new(800.0, 600.0),
    })));
}

fn hovered(app: &mut App) -> Option<EntityId> {
    app.update();
    app.world().resource::<HoveredUnit>().0
}

/// The profiles that follow the rule: the Armada II family. Armada I, STA64's own content and no content keep the pick by
/// ray; the same pointer, far from the unit on screen but with the ray through it, tells them apart.
#[test]
fn only_the_armada_ii_line_follows_the_rule_and_the_other_profiles_keep_the_ray_pick() {
    let far = Vec2::new(700.0, 60.0);
    for profile in Profile::ALL.map(Some).into_iter().chain([None]) {
        let follows = profile.is_some_and(Profile::is_armada2);
        let mut app = app(profile, 0.0);
        point_at(&mut app, far);
        assert_eq!(hovered(&mut app), (!follows).then_some(EntityId(1)), "{profile:?}: pointer far from the unit, ray through it");
        // Near the unit on screen: hovered under the rule; the ray pick also takes it.
        point_at(&mut app, CENTRE);
        assert_eq!(hovered(&mut app), Some(EntityId(1)), "{profile:?}");
    }
}

/// The pointer at `cursor` for a window of `size` (logical pixels), with the ray through the unit.
fn point_in(app: &mut App, cursor: Vec2, size: Vec2) {
    app.insert_resource(Aim(Some(AimState { cursor, ray: Ray3d::new(Vec3::ZERO, Dir3::NEG_Z), clip_from_world: projection(), size })));
}

/// The fixed radius is in canvas units and follows the window through the real derivation, at two window sizes
/// and in either HUD mode: a pointer within 0.8 radii of a small unit's centre hovers it, one 1.5 radii away does
/// not, on a small window and on a large one. (The window's size is what `track` reads; no resource carries the
/// scale, so a switch of HUD mode cannot leave a stale one.)
#[test]
fn the_fixed_radius_follows_the_window_through_the_real_derivation() {
    for size in [Vec2::new(800.0, 600.0), Vec2::new(1600.0, 1200.0)] {
        let radius = super::super::hover_pick::MIN_RADIUS_PX * super::super::hover_pick::canvas_unit(size);
        for (factor, expected) in [(0.8, true), (1.5, false)] {
            let mut app = app(Some(Profile::Sta2Classic), 0.0);
            // The unit's centre on this window: the projection fills the window, so it is at the middle.
            point_in(&mut app, size / 2.0 + Vec2::new(factor * radius, 0.0), size);
            assert_eq!(hovered(&mut app).is_some(), expected, "window {size:?}, {factor} radii away");
        }
    }
}

/// An object is picked by its class radius, not by the size it is drawn at; one without a class radius keeps the latter.
#[test]
fn an_object_is_picked_by_its_class_radius() {
    for (class_radius, expected) in [(10, false), (25, true), (0, true)] {
        let mut def = sta_content::UnitDef::new("ship", "craft");
        def.build_radius = Fixed::from_int(class_radius);
        let db = Arc::new(sta_content::ContentDb::builder().profile(Profile::Sta2Classic).unit(def).build().unwrap());
        let mut app = app(Some(Profile::Sta2Classic), 0.0);
        let view = Arc::new(WorldView {
            units: vec![UnitView { def: db.key("ship").unwrap(), ..unit(0.0) }],
            visibility: vec![(PlayerId(0), vec![EntityId(1)])],
            ..Default::default()
        });
        app.insert_resource(SimLink::new(Box::new(Frozen(view.clone())), Box::new(LocalRouter::new()), PlayerId(0)))
            .insert_resource(HudFeed { view, player: PlayerId(0), selected: vec![], content: Some(db), ..Default::default() });
        let mut drawn = app.world_mut().query::<&mut SelectRadius>();
        drawn.single_mut(app.world_mut()).unwrap().0 = 30.0;
        // About 18 units beside the centre: inside the drawn size.
        point_at(&mut app, CENTRE + Vec2::new(100.0, 0.0));
        assert_eq!(hovered(&mut app).is_some(), expected, "class radius {class_radius}");
    }
}

/// A fast mover stays hovered when the pointer leaves it over empty space, for a moment; a still ship does not.
#[test]
fn a_fast_mover_stays_hovered_over_empty_space_and_a_still_ship_does_not() {
    use bevy::time::TimeUpdateStrategy;
    use std::time::Duration;
    for (speed, stays) in [(200.0, true), (0.0, false)] {
        let mut app = app(Some(Profile::Sta2Classic), speed);
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(100)));
        point_at(&mut app, CENTRE);
        assert_eq!(hovered(&mut app), Some(EntityId(1)));
        point_at(&mut app, Vec2::new(700.0, 60.0));
        app.update();
        assert_eq!(hovered(&mut app).is_some(), stays, "speed {speed}");
        if stays {
            for _ in 0..20 {
                app.update();
            }
            assert_eq!(app.world().resource::<HoveredUnit>().0, None, "held for a limited time only");
        }
    }
}

/// The speed-scaled tolerance reaches a fast mover from farther away than a still one.
#[test]
fn a_fast_mover_is_picked_from_farther_away() {
    let probe = |speed: f32, dx: f32| {
        let mut app = app(Some(Profile::Sta2Classic), speed);
        point_at(&mut app, CENTRE + Vec2::new(dx, 0.0));
        hovered(&mut app)
    };
    let edge = (0..300).map(|px| px as f32).find(|px| probe(0.0, *px).is_none()).unwrap();
    assert_eq!(probe(0.0, edge), None);
    assert_eq!(probe(500.0, edge), Some(EntityId(1)));
}

/// What is hovered is what a click takes: where the rule and the ray disagree, each kind of content has one answer for
/// both. An object that is no longer there to pick is not clicked.
#[test]
fn the_click_takes_the_hovered_object() {
    use bevy::ecs::system::RunSystemOnce;
    for profile in Profile::ALL {
        let mut app = app(Some(profile), 0.0);
        for cursor in [CENTRE, Vec2::new(700.0, 60.0)] {
            point_at(&mut app, cursor);
            let ringed = hovered(&mut app);
            let clicked = |app: &mut App, there: bool| {
                app.world_mut().run_system_once(move |pointed: Pointed, aim: Res<Aim>, feed: Res<HudFeed>| {
                    pointed.unit(feed.content.as_deref(), aim.0.unwrap(), |_| there)
                }).unwrap()
            };
            assert_eq!(clicked(&mut app, true), ringed, "{profile:?} at {cursor}");
            assert_eq!(clicked(&mut app, false), None, "{profile:?} at {cursor}");
        }
    }
}

/// A nebula of the map at the unit's place, its model box 20 units each way, under a gate.
fn nebula(app: &mut App, gate: Visibility) -> (Entity, Entity) {
    let gate = app.world_mut().spawn((SightGate { pos: Vec2::ZERO, radius: 20.0, region: None, ghost: 1.0 }, gate)).id();
    let cloud = NebulaPick {
        bounds: crate::render::overlays::ModelBounds::fallback(20.0),
        class_name: "Invented Haze".into(),
        tooltip: None,
        verbose: None,
    };
    let at = GlobalTransform::from(Transform::from_xyz(0.0, 0.0, -100.0));
    (app.world_mut().spawn((cloud, at, ChildOf(gate))).id(), gate)
}

fn pointed(app: &App) -> (Option<EntityId>, Option<Entity>) {
    (app.world().resource::<HoveredUnit>().0, app.world().resource::<HoveredNebula>().0)
}

/// The fixture without its unit, with one nebula.
fn nebula_app(profile: Profile) -> (App, Entity, Entity) {
    let mut app = app(Some(profile), 0.0);
    app.init_resource::<HoveredNebula>();
    let unit = app.world_mut().query_filtered::<Entity, With<SimEntity>>().single(app.world()).unwrap();
    app.world_mut().despawn(unit);
    let (cloud, gate) = nebula(&mut app, Visibility::Inherited);
    (app, cloud, gate)
}

#[test]
fn a_nebula_is_pointed_at_for_its_tooltip_alone_where_the_game_has_one() {
    for (profile, shown) in [(Profile::Sta2Classic, true), (Profile::Fo3, true), (Profile::FleetOps4, true), (Profile::Fo4, true), (Profile::Native, true), (Profile::Sta1Classic, false)] {
        let (mut app, cloud, _) = nebula_app(profile);
        point_at(&mut app, CENTRE);
        app.update();
        // Never an object: nothing a click, an order or a ring would take.
        assert_eq!(pointed(&app), (None, shown.then_some(cloud)), "{profile:?}");
    }
}

#[test]
fn an_object_under_the_pointer_wins_over_the_nebula_around_it() {
    let mut app = app(Some(Profile::Fo4), 0.0);
    app.init_resource::<HoveredNebula>();
    nebula(&mut app, Visibility::Inherited);
    point_at(&mut app, CENTRE);
    app.update();
    assert_eq!(pointed(&app), (Some(EntityId(1)), None));
}

#[test]
fn a_nebula_is_found_within_the_middle_half_of_its_box_and_only_in_sight() {
    let (mut app, cloud, gate) = nebula_app(Profile::Sta2Classic);
    let pick = |app: &mut App, cursor: Vec2| {
        point_at(app, cursor);
        app.update();
        pointed(app).1
    };
    // The box spans some 130 pixels each way from the centre at the near face; half of it counts.
    assert_eq!(pick(&mut app, CENTRE + Vec2::new(50.0, 0.0)), Some(cloud));
    assert_eq!(pick(&mut app, CENTRE + Vec2::new(100.0, 0.0)), None);
    app.world_mut().resource_mut::<HudPointer>().0 = true;
    assert_eq!(pick(&mut app, CENTRE), None, "over the HUD");
    app.world_mut().resource_mut::<HudPointer>().0 = false;
    assert_eq!(pick(&mut app, CENTRE), Some(cloud));
    app.world_mut().entity_mut(gate).insert(OutOfSight);
    assert_eq!(pick(&mut app, CENTRE), None, "explored, not in sight");
    app.world_mut().entity_mut(gate).remove::<OutOfSight>().insert(Visibility::Hidden);
    assert_eq!(pick(&mut app, CENTRE), None, "never seen");
}

/// A nebula made in the match is a unit of the sim with a body of its own: still no object to click.
#[test]
fn a_nebula_made_in_the_match_is_no_object_either() {
    let mut app = app(Some(Profile::Fo4), 0.0);
    app.init_resource::<HoveredNebula>();
    let mut def = sta_content::UnitDef::new("ix_haze", "nebula_obj");
    def.radius = Fixed::from_int(20);
    let db = Arc::new(sta_content::ContentDb::builder().profile(Profile::Fo4).unit(def).build().unwrap());
    let mut made = unit(0.0);
    made.def = db.key("ix_haze").unwrap();
    let view = Arc::new(WorldView { units: vec![made], visibility: vec![(PlayerId(0), vec![EntityId(1)])], ..Default::default() });
    app.insert_resource(SimLink::new(Box::new(Frozen(view.clone())), Box::new(LocalRouter::new()), PlayerId(0)));
    app.insert_resource(HudFeed { view, player: PlayerId(0), content: Some(db), ..Default::default() });
    let entity = app.world_mut().query_filtered::<Entity, With<SimEntity>>().single(app.world()).unwrap();
    let cloud = NebulaPick { bounds: crate::render::overlays::ModelBounds::fallback(20.0), class_name: "Haze".into(), tooltip: None, verbose: None };
    app.world_mut().entity_mut(entity).insert(cloud);
    point_at(&mut app, CENTRE);
    app.update();
    assert_eq!(pointed(&app), (None, Some(entity)));
}
