//! A unit in its dying phase leaves the local selection and the control groups (#1100, client side).

use super::*;
use crate::shared::selection::ControlGroups;
use bevy::ecs::system::RunSystemOnce;
use sta_sim::command::LocalRouter;
use sta_sim::view::UnitFlags;
use sta_sim::{ContentKey, Fixed, TickOutput, UnitView};

struct Frozen(Arc<WorldView>);

impl WorldSource for Frozen {
    sta_sim::stateless_source!();
    fn step(&mut self, _: &[Command]) -> TickOutput {
        TickOutput { view: self.0.clone(), events: vec![] }
    }
    fn view(&self) -> Arc<WorldView> {
        self.0.clone()
    }
}

fn unit(id: u32, flags: UnitFlags) -> UnitView {
    UnitView {
        id: EntityId(id),
        def: ContentKey(1),
        owner: PlayerId(0),
        pos: SimVec3::ZERO,
        heading: (Fixed::ZERO, Fixed::ONE),
        speed: Fixed::ZERO,
        hull: [Fixed::ONE; 2],
        shields: [[Fixed::ONE; 2]; 4],
        crew: None,
        energy: None,
        autonomy: None,
        flags,
        progress: None,
    }
}

fn ids(v: &[u32]) -> Vec<EntityId> {
    v.iter().map(|i| EntityId(*i)).collect()
}

/// A world of units 1 to 3, unit 2 in its dying phase, with the given selection and groups.
fn app_with(selection: &[u32], groups: [&[u32]; 2]) -> App {
    let view = Arc::new(WorldView {
        units: vec![unit(1, UnitFlags::SELECTABLE), unit(2, UnitFlags::DYING), unit(3, UnitFlags::SELECTABLE)],
        ..Default::default()
    });
    let mut app = App::new();
    app.add_message::<SelectionChanged>()
        .insert_resource(SimLink::new(Box::new(Frozen(view)), Box::new(LocalRouter::new()), PlayerId(0)))
        .insert_resource(Selection(ids(selection)));
    let mut g = ControlGroups::default();
    g.groups[0] = ids(groups[0]);
    g.groups[1] = ids(groups[1]);
    app.insert_resource(g);
    app
}

fn changes(app: &mut App) -> usize {
    app.world_mut().resource_mut::<Messages<SelectionChanged>>().drain().count()
}

#[test]
fn a_dying_unit_leaves_the_selection_and_the_groups_without_a_select_voice_trigger() {
    let mut app = app_with(&[1, 2], [&[2, 3], &[1]]);
    app.world_mut().run_system_once(drop_unselectable_from_selection).unwrap();
    assert_eq!(app.world().resource::<Selection>().0, ids(&[1]));
    let groups = app.world().resource::<ControlGroups>();
    assert_eq!((groups.groups[0].clone(), groups.groups[1].clone()), (ids(&[3]), ids(&[1])));
    // The select voice plays on `SelectionChanged`: a death must not send it, whoever stays selected.
    assert_eq!(changes(&mut app), 0);
    // Picked again in a later frame (INTERIM guard), it goes again, still without the message.
    app.world_mut().resource_mut::<Selection>().0 = ids(&[2]);
    app.world_mut().run_system_once(drop_unselectable_from_selection).unwrap();
    assert!(app.world().resource::<Selection>().0.is_empty());
    assert_eq!(changes(&mut app), 0);
}

/// The player's own unit 1 is out of its sight (`clearsFog = 0` with no scanner near), 3 is in sight.
#[test]
fn an_own_unit_alone_in_the_selection_leaves_it_when_the_player_no_longer_sees_it() {
    // With `clearsFog` on a view that does not list the unit takes nothing from the player.
    for (clears, selected, left) in [(false, &[1][..], &[][..]), (false, &[3], &[3]), (false, &[1, 3], &[1, 3]), (true, &[1], &[1])] {
        let mut def = sta_content::UnitDef::new("fx_drone", "craft");
        def.clears_fog = clears;
        let db = ContentDb::builder().profile(sta_content::Profile::Fo4).unit(def).build().unwrap();
        let unit = |id| UnitView { def: db.key("fx_drone").unwrap(), ..unit(id, UnitFlags::SELECTABLE) };
        let mut app = app_with(selected, [&[1], &[3]]);
        let view = Arc::new(WorldView {
            units: vec![unit(1), unit(3)],
            visibility: vec![(PlayerId(0), ids(&[3]))],
            ..Default::default()
        });
        app.insert_resource(SimLink::new(Box::new(Frozen(view)), Box::new(LocalRouter::new()), PlayerId(0)));
        app.insert_resource(ContentRes(Arc::new(db)));
        app.world_mut().run_system_once(drop_unselectable_from_selection).unwrap();
        assert_eq!(app.world().resource::<Selection>().0, ids(left), "{clears} {selected:?}");
        assert_eq!(app.world().resource::<ControlGroups>().groups[0], ids(&[1]), "it stays in its group");
        assert_eq!(changes(&mut app), 0);
    }
}

/// Another player's or a neutral unit 1 is out of the player's sight, 3 is in sight.
#[test]
fn a_foreign_unit_alone_in_the_selection_leaves_it_out_of_sight_in_the_armada_ii_family() {
    use crate::shared::local_player::LocalPlayer;
    let me = LocalPlayer(Some(PlayerId(0)));
    for profile in sta_content::Profile::ALL {
        let leaves = match profile {
            Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
            Profile::Sta1Classic | Profile::Native => false,
        };
        let db = Arc::new(ContentDb::builder().profile(profile).unit(sta_content::UnitDef::new("fx_ship", "craft")).build().unwrap());
        let (enemy, neutral) = (PlayerId(1), sta_sim::world::NEUTRAL);
        // Whose it is, selected, who looks, whether the view has fog, whether it goes.
        for (owner, selected, local, fog, goes) in [
            (enemy, &[1][..], me, true, leaves),
            (neutral, &[1], me, true, leaves),
            (enemy, &[3], me, true, false),
            (neutral, &[3], me, true, false),
            (enemy, &[1], LocalPlayer(None), true, false),
            (enemy, &[1], me, false, false),
        ] {
            let unit = |id| UnitView { def: db.key("fx_ship").unwrap(), owner, ..unit(id, UnitFlags::SELECTABLE) };
            let mut app = app_with(selected, [&[], &[]]);
            let view = Arc::new(WorldView {
                units: vec![unit(1), unit(3)],
                visibility: if fog { vec![(PlayerId(0), ids(&[3]))] } else { vec![] },
                ..Default::default()
            });
            app.insert_resource(SimLink::new(Box::new(Frozen(view)), Box::new(LocalRouter::new()), PlayerId(0)));
            app.insert_resource(ContentRes(db.clone()));
            app.insert_resource(local);
            app.world_mut().run_system_once(drop_unselectable_from_selection).unwrap();
            assert_eq!(app.world().resource::<Selection>().0.is_empty(), goes, "{profile:?} {owner:?} {selected:?} {local:?} fog {fog}");
            assert_eq!(changes(&mut app), 0);
        }
    }
}

#[derive(Resource, Default)]
struct Saw(Vec<(&'static str, Vec<EntityId>)>);

fn saw_in_input(s: Res<Selection>, mut saw: ResMut<Saw>) {
    saw.0.push(("input", s.0.clone()));
}
fn saw_in_render(s: Res<Selection>, mut saw: ResMut<Saw>) {
    saw.0.push(("render", s.0.clone()));
}
fn saw_in_ui(s: Res<Selection>, mut saw: ResMut<Saw>) {
    saw.0.push(("ui", s.0.clone()));
}
fn saw_in_audio(s: Res<Selection>, mut saw: ResMut<Saw>) {
    saw.0.push(("audio", s.0.clone()));
}

#[test]
fn the_prune_runs_after_the_input_and_before_the_interface() {
    // Through the real set order and the real plugin: what the input systems hold when the frame starts is the
    // old selection (they may have picked a dying unit), and every reader of render, interface and audio sees it
    // already pruned.
    let mut app = app_with(&[1, 2], [&[], &[]]);
    crate::app::configure_sets(&mut app);
    app.add_plugins(MinimalPlugins)
        .add_plugins(SimLinkPlugin)
        .init_resource::<Saw>()
        .add_systems(Update, saw_in_input.in_set(crate::app::GameSet::Input))
        .add_systems(Update, saw_in_render.in_set(crate::app::GameSet::Render))
        .add_systems(Update, saw_in_ui.in_set(crate::app::GameSet::Ui))
        .add_systems(Update, saw_in_audio.in_set(crate::app::GameSet::Audio));
    app.update();
    let saw = &app.world().resource::<Saw>().0;
    assert_eq!(
        saw.as_slice(),
        [("input", ids(&[1, 2])), ("render", ids(&[1])), ("ui", ids(&[1])), ("audio", ids(&[1]))],
        "the readers' view of the selection, in the order they ran"
    );
    assert_eq!(changes(&mut app), 0, "and no select voice is asked for");
}

#[test]
fn with_nothing_dying_the_selection_is_left_alone_and_quiet() {
    // Every other profile: no unit is ever flagged dying, so nothing is pruned or announced.
    let mut app = app_with(&[1, 3], [&[1, 3], &[]]);
    app.world_mut().run_system_once(drop_unselectable_from_selection).unwrap();
    assert_eq!(app.world().resource::<Selection>().0, ids(&[1, 3]));
    assert_eq!(app.world().resource::<ControlGroups>().groups[0], ids(&[1, 3]));
    assert_eq!(changes(&mut app), 0);
}


#[test]
fn a_craft_held_off_map_leaves_selection_and_snaps_to_its_exit() {
    use sta_sim::view::{TransitPhase, TransitRow};

    let mut app = app_with(&[1, 3], [&[1], &[]]);
    let mut held = unit(1, UnitFlags::default());
    held.pos.x = Fixed::from_int(-10000);
    let mut link = app.world_mut().resource_mut::<SimLink>();
    link.feed(Arc::new(WorldView { units: vec![held, unit(3, UnitFlags::SELECTABLE)], ..Default::default() }));
    app.world_mut().run_system_once(drop_unselectable_from_selection).unwrap();
    assert_eq!(app.world().resource::<Selection>().0, ids(&[3]));
    assert_eq!(app.world().resource::<ControlGroups>().groups[0], ids(&[1]));
    assert_eq!(changes(&mut app), 0);

    let mut ship = unit(1, UnitFlags::SELECTABLE);
    ship.pos.x = Fixed::from_int(1000);
    let mut link = app.world_mut().resource_mut::<SimLink>();
    link.feed(Arc::new(WorldView {
        units: vec![ship],
        transit_rows: vec![TransitRow {
            id: EntityId(1), gate: EntityId(4), phase: TransitPhase::Exiting, stretch: Fixed::ONE, pitch: Fixed::ZERO,
        }],
        ..Default::default()
    }));
    assert_eq!(link.interpolate(EntityId(1), 0.25).unwrap().0, [1000.0, 0.0, 0.0]);
}
