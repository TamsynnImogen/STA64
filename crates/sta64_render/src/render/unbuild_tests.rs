use super::*;
use sta_sim::command::{Command, LocalRouter};
use sta_sim::economy::recycle::RecycleView;
use sta_sim::{PlayerId, TickOutput, WorldSource, WorldView};
use std::sync::Arc;

struct Still {
    view: Arc<WorldView>,
    recycling: Vec<RecycleView>,
}

impl WorldSource for Still {
    sta_sim::stateless_source!(movement_plan path_debug placement_edits production_view cargo_view node_view system_view weapon_waits impulse_caps snapshot);
    fn view(&self) -> Arc<WorldView> {
        self.view.clone()
    }
    fn step(&mut self, _: &[Command]) -> TickOutput {
        TickOutput { view: self.view.clone(), events: Vec::new() }
    }
    fn recycle_view(&self) -> Vec<RecycleView> {
        self.recycling.clone()
    }
}

fn app(profile: Profile, recycling: Vec<RecycleView>) -> (App, Arc<WorldView>) {
    let ship = sta_content::UnitDef::new("t_ship", "craft");
    let db = ContentDb::builder().profile(profile).unit(ship).build().unwrap();
    let view = sta_sim::fake::ScriptedSource::from_json5(
        r#"{units: [
            {id: 1, def: "t_ship", owner: 0, hull: 100, rails: [{at: 0, pos: {x: 0, y: 0, z: 0}}]},
            {id: 2, def: "t_ship", owner: 0, hull: 100, rails: [{at: 0, pos: {x: 300, y: 0, z: 0}}]}
        ]}"#,
        &db,
    ).unwrap().view();
    let mut app = App::new();
    app.init_resource::<Assets<Mesh>>()
        .init_resource::<AnimClock>()
        .init_resource::<SimEntities>()
        .add_message::<SimMsg>()
        .insert_resource(LocalPlayer(Some(PlayerId(0))))
        .insert_resource(ContentRes(Arc::new(db)))
        .insert_resource(SimLink::new(Box::new(Still { view: view.clone(), recycling }), Box::new(LocalRouter::new()), PlayerId(0)))
        .add_systems(Update, (take_away_units, advance).chain());
    (app, view)
}

fn apart(app: &mut App) -> Vec<(Of, f32, bool)> {
    let world = app.world_mut();
    world.query::<(&Unbuild, &ConstructionPreview, Has<BreaksUp>)>().iter(world).map(|(u, p, b)| (u.of, p.0, b)).collect()
}

fn without(view: &WorldView, id: u32) -> Arc<WorldView> {
    let mut view = view.clone();
    view.units.retain(|u| u.id != EntityId(id));
    view.a1_specials.copies.retain(|c| *c != EntityId(id));
    Arc::new(view)
}

/// The share left falls evenly from where the build stood; the whole way takes the whole time.
#[test]
fn a_model_comes_apart_evenly() {
    assert_eq!(share_left(0.5, 10.0, 8.0, 12.0), 0.25);
    assert_eq!(share_left(0.5, 10.0, 8.0, 14.0), 0.0);
    assert_eq!(share_left(1.0, 10.0, 8.0, 10.0), NEARLY_WHOLE, "a whole model would count as finished");
    assert_eq!(share_left(1.0, 0.0, 0.0, 0.0), 0.0);
    assert_eq!((standing(0.5, 7), standing(1.0, 7), standing(0.1, 7)), (3, 7, 0));
}

/// A recycled unit has a model at the sim's share; when it dies the rest of it breaks up, and when it is done it goes.
#[test]
fn a_recycled_unit_comes_apart_with_the_sims_progress() {
    let row = RecycleView { unit: EntityId(1), left: 30, ticks: 120 };
    for (profile, dies, pieces) in [(Profile::Sta2Classic, true, 1), (Profile::Sta2Classic, false, 0), (Profile::Sta1Classic, true, 0)] {
        let (mut app, view) = app(profile, vec![row]);
        app.update();
        assert_eq!(apart(&mut app), vec![(Of::Recycled(EntityId(1)), 0.25, false)]);
        if dies {
            app.world_mut().write_message(SimMsg(SimEvent::Destroyed { id: EntityId(1), by: None, cause: Removal::Decommissioned }));
        }
        app.world_mut().resource_mut::<SimLink>().feed(without(&view, 1));
        app.update();
        assert_eq!(apart(&mut app).iter().filter(|a| a.2).count(), pieces, "{profile:?}");
        assert_eq!(apart(&mut app).len(), pieces);
    }
}

/// A recycled unit that is shot keeps standing half taken apart through its dying phase and breaks up once at the end; one
/// whose recycling an order ends is whole again, without pieces.
#[test]
fn a_recycled_unit_breaks_up_only_after_its_dying_phase() {
    let row = RecycleView { unit: EntityId(1), left: 30, ticks: 120 };
    for dying in [true, false] {
        let (mut app, view) = app(Profile::Sta2Classic, vec![row]);
        app.update();
        let mut next = (*view).clone();
        if dying {
            next.units.iter_mut().find(|u| u.id == EntityId(1)).unwrap().flags = UnitFlags::DYING;
        }
        app.world_mut().resource_mut::<SimLink>().feed(Arc::new(next.clone()));
        app.update();
        let standing = vec![(Of::Recycled(EntityId(1)), 0.25, false)];
        assert_eq!(apart(&mut app), if dying { standing } else { Vec::new() });
        if dying {
            app.world_mut().write_message(SimMsg(SimEvent::Destroyed { id: EntityId(1), by: None, cause: Removal::Exploded }));
            app.world_mut().resource_mut::<SimLink>().feed(without(&next, 1));
            app.update();
            assert_eq!(apart(&mut app), vec![(Of::Recycled(EntityId(1)), 0.25, true)]);
        }
    }
}

/// While its model comes apart a unit's own hull is hidden and its bars are not; afterwards each part shows as before.
#[test]
fn the_hull_of_a_recycled_unit_is_hidden_and_comes_back() {
    let mut app = App::new();
    app.init_resource::<SimEntities>().add_systems(Update, hide_recycled);
    let world = app.world_mut();
    let root = world.spawn(Visibility::Inherited).id();
    let hull = world.spawn((Visibility::Inherited, ChildOf(root))).id();
    let coarse = world.spawn((Visibility::Hidden, ChildOf(root))).id();
    let bar = world.spawn((Visibility::Inherited, ChildOf(root), Overlay { unit: EntityId(1), kind: crate::render::overlays::OverlayKind::HullBar })).id();
    world.resource_mut::<SimEntities>().0.insert(EntityId(1), root);
    let bubble = world.spawn((Visibility::Inherited, ChildOf(root), Bubble { unit: EntityId(1), pass: crate::render::overlays::bubble::Pass::Inner })).id();
    let model = world.spawn((Unbuild { def: ContentKey::NONE, of: Of::Recycled(EntityId(1)) }, Visibility::Inherited)).id();
    let shown = |app: &App| [root, hull, coarse, bar, bubble].map(|e| *app.world().get::<Visibility>(e).unwrap() != Visibility::Hidden);
    for _ in 0..2 {
        app.update();
        assert_eq!(shown(&app), [true, false, false, true, true]);
    }
    // As a map symbol the unit has no model, and neither has what stands in for it.
    *app.world_mut().get_mut::<Visibility>(root).unwrap() = Visibility::Hidden;
    app.update();
    assert_eq!(app.world().get::<Visibility>(model), Some(&Visibility::Hidden));
    *app.world_mut().get_mut::<Visibility>(root).unwrap() = Visibility::Inherited;
    app.world_mut().despawn(model);
    app.update();
    assert_eq!(shown(&app), [true, true, false, true, true]);
}

/// Armada I's gemini copy comes apart where it stood when its time is up, not when it is shot down.
#[test]
fn a_gemini_copy_comes_apart_when_its_time_is_up() {
    for (profile, dies, expected) in [(Profile::Sta1Classic, false, 1), (Profile::Sta1Classic, true, 0), (Profile::Sta2Classic, false, 0)] {
        let (mut app, view) = app(profile, Vec::new());
        let mut with_copy = (*view).clone();
        with_copy.a1_specials.copies = vec![EntityId(2)];
        app.world_mut().resource_mut::<SimLink>().feed(Arc::new(with_copy.clone()));
        let root = app.world_mut().spawn((Transform::from_xyz(300.0, 5.0, 0.0), TeamColour(Color::WHITE))).id();
        app.world_mut().resource_mut::<SimEntities>().0.insert(EntityId(2), root);
        app.update();
        assert!(apart(&mut app).is_empty());
        if dies {
            app.world_mut().write_message(SimMsg(SimEvent::Destroyed { id: EntityId(2), by: None, cause: Removal::Exploded }));
        }
        app.world_mut().resource_mut::<SimLink>().feed(without(&with_copy, 2));
        app.update();
        let world = app.world_mut();
        let at: Vec<Vec3> = world.query_filtered::<&Transform, With<Unbuild>>().iter(world).map(|t| t.translation).collect();
        assert_eq!(at, vec![Vec3::new(300.0, 5.0, 0.0); expected], "{profile:?}");
    }
}

/// A build cancelled at a yard keeps coming apart by the clock, and breaks up when the yard goes.
#[test]
fn a_cancelled_build_breaks_up_with_its_yard() {
    let (mut app, view) = app(Profile::Sta2Classic, Vec::new());
    app.update();
    let of = Of::Timed { yard: Some(EntityId(2)), born: 0.0, seconds: 10.0, from: 0.5 };
    app.world_mut().spawn((Unbuild { def: ContentKey(0), of }, ConstructionPreview(0.5)));
    app.update();
    assert_eq!(apart(&mut app), vec![(of, 0.5, false)]);
    app.world_mut().resource_mut::<SimLink>().feed(without(&view, 2));
    app.update();
    assert!(apart(&mut app)[0].2);
}

/// A rig that dies takes its site with it, and the sim reports the site as removed, not destroyed: the faces revealed
/// so far still fly in the Armada II family. Before: the site just vanished. A rig that a script removes, and Armada I
/// (not read), leave nothing.
#[test]
fn a_site_breaks_up_when_its_rig_dies() {
    let (_, view) = app(Profile::Sta2Classic, Vec::new());
    let (site, rig) = (EntityId(2), EntityId(1));
    let died = |ids: &[EntityId]| Ends { cancelled: Vec::new(), destroyed: ids.iter().copied().collect() };
    let family = Rules::of(Profile::Sta2Classic);
    let gone = without(&view, 1);
    assert!(site_breaks_up(family, site, Some(rig), &died(&[rig]), &gone));
    assert!(site_breaks_up(family, site, None, &died(&[site]), &gone), "destroyed itself");
    assert!(!site_breaks_up(family, site, Some(rig), &died(&[]), &gone), "the rig was removed");
    assert!(!site_breaks_up(family, site, None, &died(&[rig]), &gone), "not its rig");
    assert!(!site_breaks_up(Rules::of(Profile::Sta1Classic), site, Some(rig), &died(&[rig]), &gone));
    // The rig is still in its dying phase when the site goes.
    let mut dying = (*view).clone();
    dying.units[0].flags = dying.units[0].flags.with(UnitFlags::DYING, true);
    assert!(site_breaks_up(family, site, Some(rig), &died(&[]), &dying));
}
