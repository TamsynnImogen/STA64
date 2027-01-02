//! Each row of the originals' movement table, per game, on an invented model with a repeating and an open-ended track.

use std::sync::Arc;

use sta_content::Profile::{self, *};
use sta_content::{ContentKey, UnitDef};
use sta_sim::EntityId;

use super::motion::{Doing, UnitMotion};
use super::rules::Cue;
use super::*;
use crate::render::fx::specials::ConstructionBays;
use crate::sim_link::SimLink;

const ARMADA_TWO: [Profile; 4] = [Sta2Classic, Fo3, FleetOps4, Fo4];
const ORIGINALS: [Profile; 5] = [Sta1Classic, Sta2Classic, Fo3, FleetOps4, Fo4];
/// Long after the start of the match.
const LATER: f64 = 100.25;

fn odf(text: &str) -> Arc<sta_odf::Odf> {
    let text = text.to_owned();
    Arc::new(sta_odf::resolve("u", &mut |_| Some(text.clone())).unwrap())
}

fn class(class: &str, keys: &str) -> UnitDef {
    let mut def = UnitDef::new("fx_object", class);
    def.raw = odf(&format!("classLabel = \"{class}\"\n{keys}\n"));
    def
}

fn made(profile: Profile, def: &UnitDef, now: f64) -> UnitMotion {
    UnitMotion::new(profile, ContentKey(0), def, false, now).unwrap()
}

/// A door that slides from 0 to 9 and stops there, over two seconds.
fn door() -> NodeAnim {
    let keys = AnimKeys::Matrix((0..10).map(|i| Transform::from_xyz(i as f32, 0.0, 0.0)).collect());
    NodeAnim { period: 2.0, base: Transform::IDENTITY, keys }
}

/// A light that swells from 1 to 3 and back to 2, over one second.
fn light() -> NodeAnim {
    NodeAnim { period: 1.0, base: Transform::IDENTITY, keys: AnimKeys::Scale(vec![1.0, 2.0, 3.0, 2.0]) }
}

/// The key each of the two tracks shows, in a match that began at `match_start`.
fn shown_in(unit: &UnitMotion, now: f64, match_start: f64) -> (f32, f32) {
    (unit.motion().pose(&door(), now, match_start).translation.x, unit.motion().pose(&light(), now, match_start).scale.x)
}

fn shown(unit: &UnitMotion, now: f64) -> (f32, f32) {
    shown_in(unit, now, 0.0)
}

const FIRST: (f32, f32) = (0.0, 1.0);
const LAST: (f32, f32) = (9.0, 2.0);

#[test]
fn an_object_moves_from_its_creation_by_its_key() {
    for profile in ORIGINALS {
        for keys in ["", "animation = 0", "animation = 3"] {
            let unit = made(profile, &class("research", keys), LATER);
            assert_eq!([shown(&unit, LATER), shown(&unit, LATER + 0.6)], [FIRST, FIRST], "{profile:?} {keys}");
        }
    }
    let once = |profile| {
        let unit = made(profile, &class("research", "animation = 1"), LATER);
        [shown(&unit, LATER), shown(&unit, LATER + 2.0), shown(&unit, LATER + 50.0)]
    };
    assert_eq!(once(Sta1Classic), [FIRST, LAST, LAST], "Armada I plays it from the creation");
    for profile in ARMADA_TWO {
        assert_eq!(once(profile), [LAST; 3], "{profile:?}: the match's clock had run past it");
        let unit = made(profile, &class("research", "animation = 1"), 0.0);
        assert_eq!([shown(&unit, 0.0), shown(&unit, 2.0)], [FIRST, LAST], "{profile:?}: with the match");
    }
    // Two loops, and so does a value the engine does not know.
    for keys in ["animation = 2", "animation = 7", "animation = -1"] {
        let unit = made(Sta1Classic, &class("research", keys), LATER);
        assert_eq!([shown(&unit, LATER), shown(&unit, LATER + 2.5)], [FIRST, (2.0, 3.0)], "{keys}: from the creation");
        for profile in ARMADA_TWO {
            let unit = made(profile, &class("research", keys), LATER);
            assert_eq!([shown(&unit, LATER), shown(&unit, 102.5)], [(1.0, 2.0), (2.0, 3.0)], "{profile:?} {keys}: on the match's clock");
        }
    }
}

#[test]
fn a_shot_plays_every_track_and_holds_and_the_next_starts_anew() {
    for profile in ARMADA_TWO {
        let mut station = made(profile, &class("research", ""), 0.0);
        station.cue(Cue::OwnWeaponFires, 10.0);
        assert_eq!([shown(&station, 10.0), shown(&station, 10.5), shown(&station, 12.0), shown(&station, 60.0)], [FIRST, (2.0, 3.0), LAST, LAST], "{profile:?}");
        station.cue(Cue::OwnWeaponFires, 70.5);
        station.cue(Cue::OwnWeaponFires, 71.0);
        assert_eq!([shown(&station, 71.0), shown(&station, 73.0)], [FIRST, LAST], "{profile:?}: in the middle of a play");
    }
    let mut station = made(Sta1Classic, &class("research", ""), 0.0);
    station.cue(Cue::OwnWeaponFires, 10.0);
    assert_eq!(shown(&station, 11.0), FIRST, "Armada I has no such key");
}

#[test]
fn a_construction_ship_opens_for_its_workers_and_shuts_after_the_last() {
    for profile in ORIGINALS {
        let mut rig = made(profile, &class("constructionrig", ""), 0.0);
        let work = |at_work| Doing { at_work, ..default() };
        rig.follow(work(false), |_| false, 1.0);
        assert_eq!(shown(&rig, 5.0), FIRST);
        rig.follow(work(true), |_| false, 5.0);
        rig.follow(work(true), |_| false, 6.0);
        assert_eq!([shown(&rig, 5.5), shown(&rig, 9.0)], [(2.0, 3.0), LAST], "{profile:?}");
        rig.follow(work(false), |_| false, 20.0);
        assert_eq!([shown(&rig, 20.0), shown(&rig, 30.0)], [LAST, FIRST], "{profile:?}");
    }
}

#[test]
fn a_yard_with_the_key_moves_by_its_building_in_each_games_way() {
    let build = |building, launching| Doing { building, launching, ..default() };
    for of in ["shipyard", "starbase"] {
        for profile in ARMADA_TWO {
            let mut yard = made(profile, &class(of, "buildAnimation = 1"), 0.0);
            yard.follow(build(false, true), |_| false, 0.0);
            assert_eq!(shown(&yard, 1.0), FIRST, "{profile:?} {of}: nothing asked yet");
            yard.follow(build(false, false), |_| false, 1.0);
            assert_eq!([shown(&yard, 1.0), shown(&yard, 3.0)], [FIRST, LAST], "{profile:?} {of}: idle, it stands open");
            yard.follow(build(true, false), |_| false, 10.0);
            assert_eq!([shown(&yard, 10.0), shown(&yard, 12.0)], [LAST, FIRST], "{profile:?} {of}");
            yard.follow(build(false, true), |_| false, 20.0);
            assert_eq!(shown(&yard, 25.0), FIRST, "{profile:?} {of}: shut while the craft is on its way out");
            yard.follow(build(false, false), |_| false, 30.0);
            assert_eq!(shown(&yard, 32.0), LAST, "{profile:?} {of}");
            // Turned round half way, it starts from the end.
            yard.follow(build(true, false), |_| false, 40.0);
            yard.follow(build(false, false), |_| false, 41.0);
            assert_eq!(shown(&yard, 41.0), FIRST, "{profile:?} {of}");
        }
        let mut yard = made(Sta1Classic, &class(of, "buildAnimation = 1"), 0.0);
        yard.follow(build(false, false), |_| false, 1.0);
        assert_eq!(shown(&yard, 9.0), FIRST, "{of}: shut until its first build ends");
        yard.build_started(10.0);
        yard.follow(build(true, false), |_| false, 10.5);
        assert_eq!([shown(&yard, 10.0), shown(&yard, 12.0)], [LAST, FIRST], "{of}");
        yard.follow(build(false, true), |_| false, 20.0);
        assert_eq!(shown(&yard, 22.0), LAST, "{of}: open though the craft is on its way out");
        // The next build in the list starts as the one before ends.
        yard.build_started(30.0);
        yard.build_started(40.0);
        assert_eq!([shown(&yard, 40.0), shown(&yard, 42.0)], [LAST, FIRST], "{of}");
    }
    for profile in ORIGINALS {
        let mut yard = made(profile, &class("shipyard", ""), 0.0);
        yard.build_started(5.0);
        yard.follow(build(true, false), |_| false, 5.0);
        yard.follow(build(false, false), |_| false, 15.0);
        assert_eq!(shown(&yard, 16.0), FIRST, "{profile:?}: without the key it never moves with its building");
    }
}

/// The owner of a wormhole generator: its model loops while the wormholes are open and plays once when they close.
#[test]
fn a_generator_moves_its_owner_while_its_wormholes_are_open() {
    for profile in ORIGINALS {
        let mut unit = made(profile, &class("sensor", ""), 0.0);
        let open = |wormholes| Doing { wormholes, ..default() };
        unit.follow(open(false), |_| false, LATER);
        assert_eq!(shown(&unit, LATER + 9.0), FIRST, "{profile:?}");
        unit.follow(open(true), |_| false, LATER);
        unit.follow(open(true), |_| false, LATER + 1.0);
        assert_eq!(shown(&unit, LATER + 4.5), (2.0, 3.0), "{profile:?}: it loops from the opening on");
        unit.follow(open(false), |_| false, LATER + 5.0);
        assert_eq!([shown(&unit, LATER + 5.0), shown(&unit, LATER + 9.0)], [FIRST, LAST], "{profile:?}");
    }
}

const CRAFT: EntityId = EntityId(50);

fn in_repair(on: bool) -> Doing {
    Doing { in_repair: on.then_some(CRAFT), ..default() }
}

fn freighter(on: bool) -> Doing {
    Doing { freighter: on.then_some(CRAFT), ..default() }
}

#[test]
fn a_craft_docking_opens_the_yard_and_its_leaving_shuts_it() {
    let moves = |profile, keys: &str| {
        let mut yard = made(profile, &class("shipyard", keys), 0.0);
        yard.follow(in_repair(true), |_| false, 10.0);
        let open = [shown(&yard, 10.0), shown(&yard, 15.0)];
        yard.follow(in_repair(false), |_| false, 20.0);
        (open, [shown(&yard, 20.0), shown(&yard, 25.0)])
    };
    for profile in ORIGINALS {
        assert_eq!(moves(profile, "repairAnimation = 1"), ([FIRST, LAST], [LAST, FIRST]), "{profile:?}");
    }
    assert_eq!(moves(Sta1Classic, "repairAnimation = 0"), ([FIRST, LAST], [LAST, FIRST]), "Armada I has no such key");
    for profile in ARMADA_TWO {
        assert_eq!(moves(profile, "repairAnimation = 0"), ([FIRST; 2], [FIRST; 2]), "{profile:?}");
    }
}

/// In the Armada II family a yard with both keys opens again after a craft left it, as it is asked at every update.
#[test]
fn an_idle_build_animation_yard_opens_again_after_a_dock() {
    for profile in ARMADA_TWO {
        let mut yard = made(profile, &class("shipyard", "buildAnimation = 1\nrepairAnimation = 1"), 0.0);
        yard.follow(in_repair(false), |_| false, 0.0);
        yard.follow(in_repair(true), |_| false, 10.0);
        yard.follow(in_repair(false), |_| false, 20.0);
        assert_eq!([shown(&yard, 20.0), shown(&yard, 22.0)], [FIRST, LAST], "{profile:?}");
    }
}

#[test]
fn a_freighter_docking_loops_the_station_and_its_leaving_ends_it_in_each_games_way() {
    let leaves = |profile, of: &str| {
        let mut station = made(profile, &class(of, ""), 0.0);
        station.follow(freighter(true), |_| false, 10.0);
        assert_eq!([shown(&station, 10.0), shown(&station, 14.5)], [FIRST, (2.0, 3.0)], "{profile:?} {of}: round and round");
        station.follow(freighter(false), |_| false, 20.5);
        [shown(&station, 20.5), shown(&station, 30.0)]
    };
    assert_eq!(leaves(Sta1Classic, "mining"), [FIRST, LAST], "Armada I plays it to the end and holds");
    for profile in ARMADA_TWO {
        for of in ["mining", "starbase", "trading_station"] {
            assert_eq!(leaves(profile, of), [FIRST, FIRST], "{profile:?} {of}");
        }
    }
}

/// A sensor station of Armada I is told to play once after its key was read.
/// A starbase of the Armada II family takes both, and each moves it in its own way. In Armada I only craft in for
/// repairs move it.
#[test]
fn a_starbase_tells_a_freighter_from_a_craft_in_for_repairs() {
    let base = class("starbase", "");
    let base = UnitDef { repair: sta_content::RepairDef { repair_facility: Some(true), ..base.repair.clone() }, ..base };
    for profile in ORIGINALS {
        let mut station = made(profile, &base, 0.0);
        station.follow(in_repair(true), |_| false, 10.0);
        assert_eq!([shown(&station, 10.0), shown(&station, 14.5)], [FIRST, LAST], "{profile:?}: a craft opens it");
        station.follow(in_repair(false), |_| false, 20.0);
        assert_eq!([shown(&station, 20.0), shown(&station, 25.0)], [LAST, FIRST], "{profile:?}");
        station.follow(freighter(true), |_| false, 30.0);
        let expected = if profile == Sta1Classic { [LAST, FIRST] } else { [FIRST, (2.0, 3.0)] };
        assert_eq!([shown(&station, if profile == Sta1Classic { 20.0 } else { 30.0 }), shown(&station, 34.5)], expected, "{profile:?}: a freighter");
    }
}

/// A craft destroyed on the dock does not say that it left; the next one that does ends the movement.
#[test]
fn a_craft_destroyed_on_the_dock_leaves_the_station_moving() {
    for profile in ORIGINALS {
        let mut station = made(profile, &class("mining", ""), 0.0);
        station.follow(freighter(true), |_| false, 10.0);
        station.follow(freighter(false), |craft| craft == CRAFT, 20.0);
        assert_eq!(shown(&station, 24.5), (2.0, 3.0), "{profile:?}: it loops on");
        station.follow(freighter(true), |_| false, 30.0);
        station.follow(freighter(false), |_| false, 40.0);
        assert_ne!(shown(&station, 44.5), (2.0, 3.0), "{profile:?}");
    }
}

/// Armada I: an officer upgrade shuts a starbase with `buildAnimation`, and only the end of a real build or a cancelled
/// upgrade opens it.
#[test]
fn an_officer_upgrade_leaves_an_armada_one_starbase_shut() {
    let upgrade = |on| Doing { building: on, upgrading: on, ..default() };
    let mut base = made(Sta1Classic, &class("starbase", "animation = 1\nbuildAnimation = 1"), 0.0);
    base.build_started(10.0);
    base.follow(upgrade(true), |_| false, 10.0);
    assert_eq!([shown(&base, 10.0), shown(&base, 15.0)], [LAST, FIRST], "its start shuts it");
    base.follow(upgrade(false), |_| false, 20.0);
    assert_eq!(shown(&base, 25.0), FIRST, "its end does not open it");
    base.build_started(30.0);
    base.follow(Doing { building: true, ..default() }, |_| false, 30.0);
    base.follow(Doing::default(), |_| false, 40.0);
    assert_eq!(shown(&base, 45.0), LAST, "the end of a ship's build does");
    base.build_started(50.0);
    base.follow(upgrade(true), |_| false, 50.0);
    base.build_cancelled();
    base.follow(upgrade(false), |_| false, 60.0);
    assert_eq!([shown(&base, 60.0), shown(&base, 65.0)], [FIRST, LAST], "a cancelled one does too");
}

#[test]
fn only_armada_ones_sensor_station_never_loops() {
    for profile in ORIGINALS {
        let unit = made(profile, &class("sensor", "animation = 2"), 0.0);
        let want = if profile == Sta1Classic { LAST } else { (2.0, 3.0) };
        assert_eq!(shown(&unit, 10.5), want, "{profile:?}");
        assert_eq!(shown(&made(profile, &class("sensor", ""), 0.0), 10.5), FIRST, "{profile:?}: without the key it rests");
    }
}

#[test]
fn a_model_under_construction_stands_on_its_last_key_and_the_finished_object_starts_by_its_key() {
    for profile in ORIGINALS {
        let mut site = UnitMotion::new(profile, ContentKey(0), &class("research", ""), true, LATER).unwrap();
        assert_eq!(shown(&site, LATER), LAST, "{profile:?}");
        site.cue(Cue::OwnWeaponFires, LATER);
        assert_eq!(shown(&site, LATER), LAST, "{profile:?}: nothing else moves it");
        site.finished(LATER + 9.0);
        assert_eq!(shown(&site, LATER + 9.0), FIRST, "{profile:?}");
        // In the first moments of a match it runs there.
        let site = UnitMotion::new(profile, ContentKey(0), &class("research", ""), true, 0.5).unwrap();
        assert_eq!(shown(&site, 0.5), (2.0, 3.0), "{profile:?}");
    }
}

#[test]
fn native_units_keep_their_tracks_apart() {
    assert!(UnitMotion::new(Native, ContentKey(0), &class("research", "animation = 2"), false, 0.0).is_none());
}

/// The fake content as `profile` has it, with `more` units.
fn content(profile: Profile, more: Vec<UnitDef>) -> sta_content::ContentDb {
    let fake = sta_content::fake::db();
    let mut builder = sta_content::ContentDb::builder().profile(profile).features(fake.features().clone());
    for u in fake.units().cloned().chain(more) {
        builder = builder.unit(u);
    }
    for w in fake.weapons() {
        builder = builder.weapon(w.clone());
    }
    builder.build().unwrap()
}

/// In a match a shot moves both tracks of the shooter, the repeating and the open-ended one, and they hold; a model that
/// is no unit follows its class, a placement ghost rests whatever its key, a hull in its yard holds its last key, and an
/// effect loops as before.
#[test]
fn in_a_match_the_models_move_as_wholes() {
    let db = content(Sta2Classic, Vec::new());
    let weapon = db.unit(db.key("fx_cruiser").unwrap()).unwrap().hardpoints[0].weapon.key;
    let text = format!(
        "{{ units: [{{ id: 1, def: \"fx_cruiser\", owner: 0, hull: 800, rails: [{{ at: 0, pos: {{ x: 0, y: 0, z: 0 }} }}] }}],
           events: [{{ at: 30, event: {{ Fired: {{ shooter: 1, weapon: {}, hardpoint: 0, target: {{ Entity: 1 }} }} }} }}] }}",
        weapon.0
    );
    let source = sta_sim::fake::ScriptedSource::from_json5(&text, &db).unwrap();
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(std::time::Duration::from_secs_f64(1.0 / 60.0)))
        .configure_sets(Update, (crate::app::GameSet::SimLink, crate::app::GameSet::Interpolate).chain())
        .add_plugins(crate::sim_link::SimLinkPlugin)
        .init_resource::<SimEntities>()
        .insert_resource(crate::sim_link::ContentRes(Arc::new(db)))
        .insert_resource(crate::sim_link::SimLink::new(Box::new(source), Box::new(sta_sim::command::LocalRouter::new()), sta_sim::PlayerId(0)));
    add_systems(&mut app);
    app.add_systems(Update, crate::render::model_scene::animate.after(crate::app::GameSet::Interpolate));
    let node = |root| crate::render::appearance::ModelNode { root, index: 0 };
    let model = |app: &mut App, root: Entity| {
        let world = app.world_mut();
        [
            world.spawn((EventAnim::new(door(), root), node(root), Transform::IDENTITY)).id(),
            world.spawn((light(), node(root), Transform::IDENTITY)).id(),
        ]
    };
    let moving = class("research", "animation = 2");
    let unit = app.world_mut().spawn(crate::sim_link::SimEntity(EntityId(1))).id();
    let pivot = app.world_mut().spawn((SceneryTracks::of(&moving), ChildOf(unit))).id();
    let ghost = app.world_mut().spawn((SceneryTracks::of(&moving), crate::render::ghost::Ghost::new(ContentKey(0), None))).id();
    let hull = app.world_mut().spawn((SceneryTracks::of(&moving), crate::render::construction::ConstructionPreview(0.5))).id();
    let scenery = app.world_mut().spawn(SceneryTracks::of(&class("nebula_obj", ""))).id();
    let effect = app.world_mut().spawn_empty().id();
    let [unit, pivot, ghost, hull, scenery, effect] = [unit, pivot, ghost, hull, scenery, effect].map(|root| model(&mut app, root));
    let shows = |app: &App, [door, light]: [Entity; 2]| {
        let at = |e| *app.world().get::<Transform>(e).unwrap();
        (at(door).translation.x, at(light).scale.x)
    };
    // Sixty frames a second, thirty ticks.
    for _ in 0..40 {
        app.update();
    }
    for resting in [unit, pivot, ghost, scenery] {
        assert_eq!(shows(&app, resting), FIRST);
    }
    let mut looped = Vec::new();
    for _ in 0..360 {
        app.update();
        looped.push(shows(&app, effect));
        assert_eq!(shows(&app, ghost), FIRST);
    }
    assert_eq!(shows(&app, unit), LAST, "both tracks of the shooter hold their last key");
    assert_eq!(shows(&app, pivot), LAST, "a model on a pivot moves with its unit");
    assert_eq!(shows(&app, hull), LAST);
    assert_eq!(shows(&app, scenery), FIRST);
    // Six seconds: three periods of the door, which snaps shut at the end of each, and six of the light.
    assert!(looped.windows(2).filter(|w| w[0].0 == 9.0 && w[1].0 == 0.0).count() >= 2, "an effect's open-ended track loops");
    assert!(looped.windows(2).filter(|w| w[1].1 < w[0].1 && w[1].1 == 1.0).count() >= 4, "its repeating one too");
}

/// A client that only follows the units of a match.
struct Follower(App);

/// Ids of the units in [`Follower::new`].
const YARD: EntityId = EntityId(1);
const MINING: EntityId = EntityId(2);
const RIG: EntityId = EntityId(3);

impl Follower {
    fn new(profile: Profile) -> Follower {
        let named = |odf: &str, mut def: UnitDef| {
            def.odf = odf.into();
            def
        };
        let units = vec![
            named("fx_moving_yard", class("shipyard", "buildAnimation = 1\nrepairAnimation = 1")),
            named("fx_moving_mining", class("mining", "")),
            named("fx_moving_rig", class("constructionrig", "")),
            named("fx_moving_once", class("research", "animation = 1")),
        ];
        let db = Arc::new(content(profile, units));
        let text = r#"{ units: [
            { id: 1, def: "fx_moving_yard", rails: [{ at: 0, pos: { x: 0, y: 0, z: 0 } }] },
            { id: 2, def: "fx_moving_mining", rails: [{ at: 0, pos: { x: 500, y: 0, z: 0 } }] },
            { id: 3, def: "fx_moving_rig", rails: [{ at: 0, pos: { x: 900, y: 0, z: 0 } }] },
        ] }"#;
        let source = sta_sim::fake::ScriptedSource::from_json5(text, &db).unwrap();
        let mut app = App::new();
        app.insert_resource(crate::sim_link::ContentRes(db))
            .insert_resource(SimLink::new(Box::new(source), Box::new(sta_sim::command::LocalRouter::new()), sta_sim::PlayerId(0)))
            .init_resource::<AnimClock>()
            .init_resource::<ConstructionBays>()
            .init_resource::<ModelMotions>()
            .add_message::<SimMsg>()
            .add_systems(Update, motion::follow_units);
        app.update();
        Follower(app)
    }

    /// Lets `seconds` go by, then gives the view `change` makes of the last one, in which the yard builds or not.
    fn then(&mut self, seconds: f64, building: bool, change: impl FnOnce(&mut sta_sim::WorldView)) {
        self.0.world_mut().resource_mut::<AnimClock>().advance_idle(seconds);
        let job = sta_sim::production::view::ProductionJobView { queue_id: None, def: ContentKey(0), progress: sta_sim::Fixed::ZERO, paid: true, started: true };
        let row = sta_sim::production::view::ProductionView { builder: YARD, jobs: vec![job], site: None, portal: None, research: None, officer_upgrades: None };
        let mut link = self.0.world_mut().resource_mut::<SimLink>();
        let mut view = (**link.curr()).clone();
        view.tick += 1;
        change(&mut view);
        link.feed_with_production(Arc::new(view), if building { vec![row] } else { Vec::new() });
        self.0.update();
    }

    fn dock(&mut self, at: EntityId, docked: bool) {
        let row = sta_sim::view::DockedCraft { station: at, for_repairs: at == YARD, craft: RIG };
        self.then(5.0, false, |view| view.docked_craft = if docked { vec![row] } else { Vec::new() });
    }

    /// What `unit` shows `seconds` from now.
    fn shows(&self, unit: EntityId, seconds: f64) -> Option<(f32, f32)> {
        let motions = self.0.world().resource::<ModelMotions>();
        let now = self.0.world().resource::<AnimClock>().game_time();
        motions.units.get(&unit).map(|u| shown_in(u, now + seconds, motions.match_start))
    }
}

#[test]
fn a_match_moves_its_docks_yards_and_construction_ships_and_forgets_a_removed_unit() {
    for (profile, freighter_gone, idle_yard) in [(Sta1Classic, LAST, FIRST), (Sta2Classic, FIRST, LAST), (Fo4, FIRST, LAST)] {
        let mut game = Follower::new(profile);
        assert_eq!([YARD, MINING, RIG].map(|u| game.shows(u, 9.0)), [Some(idle_yard), Some(FIRST), Some(FIRST)], "{profile:?}");

        game.dock(MINING, true);
        assert_eq!(game.shows(MINING, 4.5), Some((2.0, 3.0)), "{profile:?}: it loops");
        game.dock(MINING, false);
        assert_eq!(game.shows(MINING, 9.0), Some(freighter_gone), "{profile:?}");

        game.dock(YARD, true);
        assert_eq!([game.shows(YARD, 0.0), game.shows(YARD, 9.0)], [Some(FIRST), Some(LAST)], "{profile:?}");
        game.dock(YARD, false);
        assert_eq!(game.shows(YARD, 9.0), Some(idle_yard), "{profile:?}: what the yard asks for comes last");

        game.then(5.0, true, |_| {});
        assert_eq!([game.shows(YARD, 0.0), game.shows(YARD, 9.0)], [Some(LAST), Some(FIRST)], "{profile:?}: a build shuts it");
        game.then(5.0, false, |_| {});
        assert_eq!(game.shows(YARD, 9.0), Some(LAST), "{profile:?}: its end opens it");

        game.0.world_mut().resource_mut::<ConstructionBays>().open.insert(RIG);
        game.then(5.0, false, |_| {});
        assert_eq!([game.shows(RIG, 0.0), game.shows(RIG, 9.0)], [Some(FIRST), Some(LAST)], "{profile:?}");
        game.0.world_mut().resource_mut::<ConstructionBays>().open.clear();
        game.then(5.0, false, |_| {});
        assert_eq!([game.shows(RIG, 0.0), game.shows(RIG, 9.0)], [Some(LAST), Some(FIRST)], "{profile:?}");

        let generate = |game: &mut Follower, on: bool| {
            let mut link = game.0.world_mut().resource_mut::<SimLink>();
            let mut view = (**link.curr()).clone();
            view.tick += 1;
            view.a1_specials.transwarp_entries = if on { vec![(MINING, EntityId(77))] } else { Vec::new() };
            link.feed_with_production(Arc::new(view), Vec::new());
            game.0.update();
        };
        generate(&mut game, true);
        assert_eq!(game.shows(MINING, 4.5), Some((2.0, 3.0)), "{profile:?}: the wormholes of its generator are open");
        generate(&mut game, false);
        assert_eq!([game.shows(MINING, 0.0), game.shows(MINING, 9.0)], [Some(FIRST), Some(LAST)], "{profile:?}");

        game.then(5.0, false, |view| view.units.retain(|u| u.id != RIG));
        assert_eq!(game.shows(RIG, 0.0), None, "{profile:?}");
        assert!(game.shows(YARD, 0.0).is_some(), "{profile:?}");
    }
}

/// A load puts the saved match into the link of a freshly built one, and the client's clock stands near 0. Nothing of
/// what moved a model is in a save, in the originals as here: each unit starts as its class and key make it.
#[test]
fn a_loaded_save_starts_its_units_anew_and_forgets_the_match_it_replaces() {
    let mut game = Follower::new(Sta2Classic);
    assert_eq!(game.shows(YARD, 0.0), Some(FIRST), "a new match's idle yard opens");
    let db = game.0.world().resource::<crate::sim_link::ContentRes>().0.clone();
    let setup = sta_sim::setup::GameSetup {
        seed: 1,
        map: Arc::new(sta_content::MapDef::empty()),
        content: db.clone(),
        players: Vec::new(),
        options: Default::default(),
    };
    let mut sim = sta_sim::Sim::from_setup(&setup);
    let [yard, once] = ["fx_moving_yard", "fx_moving_once"].map(|odf| {
        sim.spawn_def(db.key(odf).unwrap(), sta_sim::PlayerId(0), sta_sim::Vec3::ZERO, (sta_sim::Fixed::ZERO, sta_sim::Fixed::ONE)).unwrap()
    });
    assert_eq!([yard, once], [YARD, MINING], "the ids units of the replaced match had");
    assert!(game.shows(RIG, 0.0).is_some());
    for _ in 0..300 {
        sta_sim::WorldSource::step(&mut sim, &[]);
    }
    let restored = crate::sim_link::Restored { sim, replay: sta_sim::replay::Replay::new(&setup), controllers: Vec::new(), in_flight: Vec::new(), next_seq: 0 };
    game.0.world_mut().resource_mut::<SimLink>().restore(restored);
    game.0.update();
    assert!(game.0.world().resource::<AnimClock>().game_time() < 1.0);
    assert_eq!([game.shows(yard, 0.0), game.shows(yard, 9.0)], [Some(FIRST), Some(LAST)], "the idle yard is asked as at the start of a match");
    assert_eq!(game.shows(once, 0.0), Some(LAST), "a single play runs on the match's clock");
    assert_eq!(game.shows(RIG, 0.0), None, "no unit of the save has this id");
    // From here on it moves as in any match.
    game.then(5.0, true, |_| {});
    assert_eq!([game.shows(yard, 0.0), game.shows(yard, 9.0)], [Some(LAST), Some(FIRST)]);
}

/// A unit keeps its motion while nothing draws it, and a last-seen copy the pose it had.
#[test]
fn a_drawing_that_is_no_unit_any_more_keeps_its_pose() {
    let mut app = App::new();
    app.insert_resource(AnimClock::default())
        .insert_resource(crate::sim_link::ContentRes(Arc::new(content(Fo4, Vec::new()))))
        .init_resource::<ModelMotions>()
        .add_systems(Update, (motion::adopt_tracks, motion::pose_models).chain());
    let root = app.world_mut().spawn(crate::sim_link::SimEntity(EntityId(1))).id();
    let held = Transform::from_xyz(5.0, 0.0, 0.0);
    let track = app.world_mut().spawn((EventAnim::new(door(), root), held)).id();
    app.update();
    app.world_mut().entity_mut(root).remove::<crate::sim_link::SimEntity>();
    app.update();
    assert!(app.world().get::<WithModel>(track).is_some() && app.world().get::<EventAnim>(track).is_none());
    assert_eq!(*app.world().get::<Transform>(track).unwrap(), held);
}

/// With an install variable (docs/GATED_TESTS.md): how each unit with an animated model moves from its creation on,
/// listed per way (run with `--nocapture`). Units that rest are the rule in every game.
#[test]
fn install_lists_how_each_animated_unit_starts() {
    let Some(found) = sta_testkit::install_with_mod(sta_testkit::Kind::Any) else { return };
    let vfs = sta_vfs::Vfs::mount_install(std::path::Path::new(&found.root_string()), found.active_mod.as_deref()).unwrap();
    let (index, _) = sta_content::OdfIndex::build(&vfs);
    let (db, _) = sta_content::ContentDb::load(&vfs, &index).expect("content loads");
    let mut ways: std::collections::BTreeMap<String, Vec<&str>> = Default::default();
    for u in db.units() {
        let Some((path, format)) = sta_assets::find_model(&vfs, &u.model) else { continue };
        let Ok(model) = sta_assets::load_model(&vfs, &path, format) else { continue };
        if model.channels.iter().any(|c| c.period > 0.0) {
            let way = rules::at_creation(db.profile(), &u.class.0, u.raw.i64("animation"));
            ways.entry(format!("{way:?}, docks {:?}, builds {}", rules::docks(db.profile(), u), u.animates_builds(db.profile()))).or_default().push(&u.odf);
        }
    }
    for (way, units) in &ways {
        println!("{way}: {} units: {}", units.len(), units.join(" "));
    }
    assert!(ways.keys().any(|way| way.contains("Rest")), "no animated unit rests: the check is vacuous");
}
