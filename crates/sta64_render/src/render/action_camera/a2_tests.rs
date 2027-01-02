//! What feeds the shot director, and the pose it gives.

use bevy::ecs::system::RunSystemOnce;
use sta_content::{ChunkCfg, ContentBuilder, ExplosionDef, ExplosionTable, Profile, ShockwaveDef, WeaponKind};
use sta_sim::command::LocalRouter;
use sta_sim::view::ProducerRow;
use sta_sim::{Fixed, MoveStats, Sim, Vec3 as SimVec3};
use std::sync::Arc;

use super::*;
use crate::render::shot_director::ShotSize;

fn seen(x: f32, z: f32, seat: u8, craft: bool) -> Seen {
    Seen { def: ContentKey::NONE, pos: Vec3::new(x, 0.0, z), radius: 30.0, bounding: 30.0, owner: PlayerId(seat), craft, station: !craft, alive: true, frame: 1 }
}

fn content(profile: Profile) -> ContentRes {
    ContentRes(Arc::new(ContentBuilder::default().profile(profile).build().unwrap()))
}

fn world() -> World {
    let mut w = World::new();
    w.insert_resource(AnimClock::default());
    w.insert_resource(ActionSubject::default());
    w.insert_resource(content(Profile::Sta2Classic));
    w.insert_resource(A2State { frame: 1, ..Default::default() });
    w
}

const A: EntityId = EntityId(1);
const B: EntityId = EntityId(2);

/// A world with a match in it: craft 1 of seat 0 at the origin and craft 2 of seat 1, 400 units along x. Neither is on
/// record yet.
fn in_match() -> World {
    let mut sim = Sim::new(1);
    let ahead = (Fixed::ZERO, Fixed::ONE);
    let stats = || MoveStats::from_f32(140.0, 100.0, 1.0, 1.0, 1.0);
    assert_eq!(sim.spawn(0, SimVec3::ZERO, ahead, stats()), A);
    assert_eq!(sim.spawn(1, SimVec3::from_f32([400.0, 0.0, 0.0]), ahead, stats()), B);
    let mut w = world();
    w.insert_resource(SimLink::new(Box::new(sim), Box::new(LocalRouter::new()), PlayerId(0)));
    w.init_resource::<Messages<SimMsg>>();
    w
}

fn see(w: &mut World, id: EntityId, s: Seen) {
    w.resource_mut::<A2State>().seen.insert(id, s);
}

/// Change the view the match shows.
fn change(w: &mut World, edit: impl FnOnce(&mut WorldView)) {
    let mut link = w.resource_mut::<SimLink>();
    let mut view = WorldView::clone(link.curr());
    edit(&mut view);
    link.feed(Arc::new(view));
}

/// The shots one look at `events` adds.
fn made(w: &mut World, events: Vec<SimEvent>) -> Vec<Shot> {
    w.resource_mut::<A2State>().director.clear();
    w.insert_resource(Messages::<SimMsg>::default());
    for event in events {
        w.write_message(SimMsg(event));
    }
    w.run_system_once(shots).unwrap();
    w.resource::<A2State>().director.waiting()
}

fn kinds(shots: &[Shot]) -> Vec<(ShotKind, Vec<EntityId>)> {
    shots.iter().map(|s| (s.kind, s.entities.clone())).collect()
}

/// Let `ticks` of game time pass and choose again.
fn later(w: &mut World, ticks: u32) {
    for _ in 0..ticks {
        w.resource_mut::<AnimClock>().ticked();
    }
    w.run_system_once(choose).unwrap();
}

fn pose(w: &World) -> Transform {
    w.resource::<A2State>().pose.unwrap()
}

/// The cut opens with everything in the new scene from far away; the scene's best shot follows it.
#[test]
fn the_armada_two_window_opens_the_best_scene_wide_and_then_shows_its_best_shot() {
    use Movement::First;
    let mut w = world();
    see(&mut w, EntityId(1), seen(0.0, 0.0, 1, true));
    see(&mut w, EntityId(2), seen(100.0, 0.0, 2, true));
    see(&mut w, EntityId(3), seen(5000.0, 0.0, 1, true));
    see(&mut w, EntityId(4), seen(5200.0, 0.0, 1, true));
    {
        // A weak shot near the first two, strong ones far away.
        let mut s = w.resource_mut::<A2State>();
        let far = Vec3::new(5000.0, 0.0, 0.0);
        s.add_at(Shot::new(ShotKind::new(4.0, 5.0, ShotSize::Cu, First, First), 0.0, vec![EntityId(1), EntityId(2)], Vec3::ZERO));
        s.add_at(Shot::new(ShotKind::new(14.0, 5.0, ShotSize::Ms, First, First), 0.0, vec![EntityId(3)], far));
        s.add_at(Shot::new(ShotKind::new(6.0, 5.0, ShotSize::Ms, First, First), 0.0, vec![EntityId(4)], far));
    }
    later(&mut w, 0);
    let middle = Vec3::new(5100.0, 0.0, 0.0);
    let wide = middle + 2.0 * 30.0 * ShotSize::Els.scale() * director::direction(director::DEFAULT_LINE, director::Angle::Above, Vec3::ZERO);
    assert!(pose(&w).translation.distance(wide) < 1e-2, "{:?} vs {wide:?}", pose(&w).translation);
    assert!(pose(&w).forward().as_vec3().dot((middle - wide).normalize()) > 0.999, "it looks at the middle of the scene");
    later(&mut w, TICK_HZ - 1);
    assert_eq!(w.resource::<A2State>().shown.as_ref().unwrap().shot.kind.size, ShotSize::Els, "held for a second");
    later(&mut w, 2);
    assert_eq!(w.resource::<ActionSubject>().0, Some(EntityId(3)), "then the strong shot");
    let near = Vec3::new(5000.0, 0.0, 0.0);
    let want = near + 2.0 * 30.0 * ShotSize::Ms.scale() * director::direction(director::DEFAULT_LINE, director::Angle::Above, Vec3::ZERO);
    assert!(pose(&w).translation.distance(want) < 1e-2, "{:?} vs {want:?}", pose(&w).translation);
}

/// Class radius over drawn size, times the class key; a craft that turns into its station takes no scale.
#[test]
fn a_unit_is_framed_by_its_class_radius() {
    let fixed = Fixed::from_int;
    let unit = |class: &str| {
        let mut d = UnitDef::new("unit", class);
        (d.radius, d.build_radius) = (fixed(40), fixed(30));
        d.raw = Arc::new(sta_odf::resolve("unit", &mut |_| Some("directorRadiusScale = 2\n".to_owned())).unwrap());
        d
    };
    let (ship, evolver) = (unit("craft"), unit("evolver"));
    assert_eq!(bounding_radius(Some(&ship), Some(44.0)), 30.0);
    assert_eq!(director_radius(Some(&ship), 30.0), 60.0);
    assert_eq!(director_radius(Some(&evolver), 30.0), 30.0);
    let sizeless = UnitDef::new("gas", "nebula");
    assert_eq!(bounding_radius(Some(&sizeless), Some(44.0)), 44.0);
    assert_eq!(bounding_radius(None, None), 20.0);
}

#[test]
fn with_no_event_a_visible_craft_is_shown_and_with_nothing_in_sight_nothing() {
    let mut w = world();
    see(&mut w, EntityId(5), seen(10.0, 10.0, 1, true));
    see(&mut w, EntityId(6), seen(10.0, 10.0, 1, false));
    later(&mut w, 0);
    assert_eq!(w.resource::<ActionSubject>().0, Some(EntityId(5)), "the fallback is a craft, not a station");
    let mut w = world();
    later(&mut w, 0);
    assert_eq!(w.resource::<ActionSubject>().0, None);
    assert!(w.resource::<A2State>().pose.is_none(), "no subject: the camera keeps its last pose");
}

#[test]
fn a_match_that_ends_leaves_nothing_behind() {
    let mut w = in_match();
    w.insert_resource(SimEntities::default());
    see(&mut w, A, seen(0.0, 0.0, 0, true));
    made(&mut w, vec![SimEvent::BuildCancelled { builder: A, what: ContentKey::NONE }]);
    later(&mut w, 0);
    assert!(w.resource::<ActionSubject>().0.is_some());
    w.run_system_once(forget).unwrap();
    let state = w.resource::<A2State>();
    assert!(w.resource::<ActionSubject>().0.is_none() && state.seen.is_empty() && state.pose.is_none() && state.docks.is_none());
    assert!(state.director.waiting().is_empty() && state.shown.is_none());
}

fn fire(weapon: ContentKey, target: Target) -> SimEvent {
    SimEvent::Fired { shooter: A, weapon, hardpoint: 0, target }
}

/// The weapon-fire shot is made when the shooter or its target is in the viewer's sight (read from the
/// executable, static); with neither in sight there is none.
#[test]
fn a_weapon_fire_shot_is_made_when_the_shooter_or_the_target_is_in_sight() {
    let run = |ids: &[EntityId], target: Target| {
        let mut w = in_match();
        for id in ids {
            see(&mut w, *id, seen(0.0, 0.0, 1, true));
        }
        made(&mut w, vec![fire(ContentKey::NONE, target)]).into_iter().map(|s| s.entities).collect::<Vec<_>>()
    };
    let at = Target::Entity(B);
    assert_eq!(run(&[A], at), vec![vec![A, B]], "the shooter in sight");
    assert_eq!(run(&[B], at), vec![vec![A, B]], "only the target in sight");
    assert!(run(&[], at).is_empty(), "neither in sight: no shot");
    assert_eq!(run(&[A], Target::Point(SimVec3::ZERO)), vec![vec![A]]);
    assert!(run(&[B], Target::Point(SimVec3::ZERO)).is_empty(), "at a point: only the shooter counts");
    // A shooter that is dying makes none.
    let mut w = in_match();
    see(&mut w, A, seen(0.0, 0.0, 0, true));
    change(&mut w, |v| v.units[0].flags = v.units[0].flags.with(UnitFlags::DYING, true));
    assert!(made(&mut w, vec![fire(ContentKey::NONE, at)]).is_empty());
}

/// A beam's shot lasts its `lifeSpan` and shows both ends; the special flag, a point and no target change the shot.
#[test]
fn a_weapons_shot_follows_its_ordnance_and_its_keys() {
    let weapon = |odf: &str, class: &str, special: bool| {
        let mut d = WeaponDef::new(odf, class, WeaponKind::Beam);
        d.look.life_span = Some(1.5);
        d.duration = 90;
        d.base.special = special.then_some(true);
        d
    };
    let db = ContentBuilder::default()
        .profile(Profile::Sta2Classic)
        .weapon(weapon("w_beam", "phaser", false))
        .weapon(weapon("w_special", "phaser", true))
        .weapon(weapon("w_torpedo", "photontorpedo", false))
        .build()
        .unwrap();
    let key = |odf: &str| db.key(odf).unwrap();
    let (beam, special, torpedo) = (key("w_beam"), key("w_special"), key("w_torpedo"));
    let mut w = in_match();
    w.insert_resource(ContentRes(Arc::new(db)));
    see(&mut w, A, seen(0.0, 0.0, 0, true));
    see(&mut w, B, seen(400.0, 0.0, 1, true));
    let mut one = |weapon, target| made(&mut w, vec![fire(weapon, target)]).pop().unwrap();

    let shot = one(beam, Target::Entity(B));
    assert_eq!((shot.kind, shot.at), (ShotKind::new(8.0, 1.5, ShotSize::Els, Movement::Frame, Movement::Frame), Vec3::new(200.0, 0.0, 0.0)));
    assert_eq!(one(special, Target::Entity(B)).kind.priority, 20.0);
    let point = one(beam, Target::Point(SimVec3::from_f32([0.0, 0.0, 90.0])));
    assert_eq!((point.kind.size, point.kind.look, point.at), (ShotSize::Ms, Movement::Fixed, Vec3::new(0.0, 0.0, -90.0)), "at the point it fires at");
    assert_eq!(one(beam, Target::None).kind, director::FREE_FIRE);
    let missile = one(torpedo, Target::Entity(B));
    assert_eq!((missile.kind.size, missile.entities, missile.effect), (ShotSize::Ecu, vec![B], true), "with the target it flies to");
    // On screen the beam's shot looks at the middle of both ends.
    made(&mut w, vec![fire(beam, Target::Entity(B))]);
    later(&mut w, 0);
    later(&mut w, TICK_HZ + 1);
    let shown = w.resource::<A2State>().shown.clone().unwrap();
    assert_eq!(shown.shot.kind.duration, 1.5);
    let (eye, middle) = (pose(&w).translation, Vec3::new(200.0, 0.0, 0.0));
    assert!(pose(&w).forward().as_vec3().dot((middle - eye).normalize()) > 0.999, "{eye:?}");
}

/// A torpedo from a shooter the viewer never saw: the side the camera stands on tells nothing of where it came from.
#[test]
fn a_torpedo_from_out_of_sight_does_not_set_the_line_of_action() {
    let line = |shooter_seen: bool| {
        let db = ContentBuilder::default().profile(Profile::Sta2Classic).weapon(WeaponDef::new("w_torpedo", "photontorpedo", WeaponKind::Beam)).build().unwrap();
        let torpedo = db.key("w_torpedo").unwrap();
        let mut w = in_match();
        w.insert_resource(ContentRes(Arc::new(db)));
        if shooter_seen {
            see(&mut w, A, seen(0.0, 0.0, 0, true));
        }
        see(&mut w, B, seen(400.0, 0.0, 1, true));
        made(&mut w, vec![fire(torpedo, Target::Entity(B))]);
        later(&mut w, 0);
        w.resource::<A2State>().shown.as_ref().unwrap().line
    };
    assert_eq!(line(true), Vec3::NEG_X, "from the shooter in sight to the target");
    assert_eq!(line(false), director::DEFAULT_LINE);
}

#[test]
fn a_construction_ship_gives_a_shot_as_it_starts_finishes_and_cancels() {
    let site = EntityId(9);
    let mut w = in_match();
    see(&mut w, A, seen(0.0, 0.0, 0, true));
    see(&mut w, site, seen(50.0, 0.0, 0, false));
    change(&mut w, |v| v.producer_rows = vec![ProducerRow { id: A, welding: Some(site), ..Default::default() }]);
    let what = ContentKey::NONE;
    let mut of = |event| kinds(&made(&mut w, vec![event]));
    assert_eq!(of(SimEvent::BuildStarted { builder: A, what }), vec![(director::CONSTRUCTION_START, vec![A, site])]);
    assert_eq!(of(SimEvent::Built { builder: A, id: site }), vec![(director::CONSTRUCTION_FINISH, vec![A, site])]);
    assert_eq!(of(SimEvent::BuildCancelled { builder: A, what }), vec![(director::CONSTRUCTION_CANCELLED, vec![A])]);
    // A yard's start and cancel make none; its finished ship does.
    assert!(of(SimEvent::BuildStarted { builder: site, what }).is_empty());
    assert!(of(SimEvent::BuildCancelled { builder: site, what }).is_empty());
    assert_eq!(of(SimEvent::Built { builder: site, id: A }), vec![(director::SHIP_FINISHED, vec![A, site])]);
    assert!(of(SimEvent::BuildCancelled { builder: B, what }).is_empty(), "out of sight");
}

#[test]
fn a_wormhole_gives_a_shot_as_it_opens_and_closes() {
    let mut w = in_match();
    let gate = EntityId(9);
    let both = || vec![SimEvent::WormholeOpening { gate }, SimEvent::WormholeClosing { gate }];
    assert!(made(&mut w, both()).is_empty(), "out of sight");
    see(&mut w, gate, seen(50.0, 0.0, 253, false));
    assert_eq!(kinds(&made(&mut w, both())), vec![(director::WORMHOLE_OPENS, vec![gate]), (director::WORMHOLE_CLOSES, vec![gate])]);
}

/// A producer's build: at its start, and after every two seconds of it; the next build starts over.
#[test]
fn a_build_in_progress_gives_a_shot_every_two_seconds_of_it() {
    let mut w = in_match();
    see(&mut w, A, seen(70.0, 0.0, 0, false));
    let mut at = |done: u64| {
        change(&mut w, |v| v.producer_rows = vec![ProducerRow { id: A, building: Some([done, 600]), ..Default::default() }]);
        kinds(&made(&mut w, Vec::new()))
    };
    let one = vec![(director::BUILD_GOES_ON, vec![A])];
    let step = 2 * u64::from(TICK_HZ);
    assert!(at(0).is_empty(), "not begun");
    assert_eq!(at(1), one, "the start");
    assert!(at(1).is_empty() && at(step).is_empty());
    assert_eq!(at(step + 1), one);
    assert!(at(2 * step).is_empty());
    assert_eq!(at(1), one, "another build");
    see(&mut w, A, Seen { frame: 0, ..seen(70.0, 0.0, 0, false) });
    change(&mut w, |v| v.producer_rows = vec![ProducerRow { id: A, building: Some([step + 1, 600]), ..Default::default() }]);
    assert!(made(&mut w, Vec::new()).is_empty(), "out of sight");
}

#[test]
fn a_ship_that_takes_or_leaves_a_dock_gives_a_shot() {
    let station = EntityId(9);
    let mut w = in_match();
    see(&mut w, A, seen(0.0, 0.0, 0, true));
    see(&mut w, B, seen(10.0, 0.0, 0, true));
    see(&mut w, station, seen(50.0, 0.0, 0, false));
    let mut with = |docked: Option<EntityId>, repairing: Option<EntityId>| {
        change(&mut w, |v| v.producer_rows = vec![ProducerRow { id: station, docked, repairing, ..Default::default() }]);
        kinds(&made(&mut w, Vec::new()))
    };
    assert!(with(Some(A), None).is_empty(), "the first look only takes note");
    assert!(with(Some(A), None).is_empty());
    assert_eq!(with(Some(B), None), vec![(director::CARGO_UNDOCKED, vec![A, station]), (director::DOCKED, vec![B, station])]);
    assert_eq!(with(None, Some(A)), vec![(director::CARGO_UNDOCKED, vec![B, station]), (director::DOCKED, vec![A, station])]);
    assert_eq!(with(None, None), vec![(director::REPAIR_UNDOCKED, vec![A, station])]);
}

/// A craft that dies: a shot for as long as its dying phase, then one of its explosion, wider when a shockwave starts.
#[test]
fn a_dying_craft_and_its_explosion_give_a_shot_each() {
    let fx = Fixed::from_int;
    let boom = ExplosionDef {
        name: "boom".into(), class: "fireballexplode".into(), sound: None, model: None, length: None, shockwave: Some("ring".into()),
        shockwave_delay: None, shockwave_minimum: Some(fx(20)), rumble: None,
    };
    let ring = ShockwaveDef { name: "ring".into(), ..Default::default() };
    let mut ship = UnitDef::new("t_ship", "craft");
    ship.fx.explosion = Some("boom".into());
    let db = ContentBuilder::default().profile(Profile::Sta2Classic).unit(ship).build().unwrap()
        .with_explosions(ExplosionTable::from_parts([boom], [ring], ChunkCfg::default()));
    let def = db.key("t_ship").unwrap();
    let mut w = in_match();
    w.insert_resource(ContentRes(Arc::new(db)));
    change(&mut w, |v| v.units[0].def = def);
    see(&mut w, A, Seen { def, ..seen(0.0, 0.0, 0, true) });
    let slow = made(&mut w, vec![SimEvent::Dying { id: A, by: None }]);
    assert_eq!(kinds(&slow), vec![(director::dying_shot(3.0), vec![A])]);
    change(&mut w, |v| v.units[0].speed = fx(50));
    assert_eq!(made(&mut w, vec![SimEvent::Dying { id: A, by: None }])[0].kind.duration, 5.0, "a moving one takes longer");

    let gone = |cause| SimEvent::Destroyed { id: A, by: None, cause };
    let blast = made(&mut w, vec![gone(Removal::Exploded)]).pop().unwrap();
    assert_eq!((blast.kind, blast.effect, blast.radius), (director::explosion_shot(true), true, Some(30.0)));
    see(&mut w, A, Seen { def, bounding: 20.0, ..seen(0.0, 0.0, 0, true) });
    assert_eq!(made(&mut w, vec![gone(Removal::Exploded)])[0].kind, director::explosion_shot(false), "too small for the shockwave");
    assert!(made(&mut w, vec![gone(Removal::Removed), gone(Removal::BlackHole { centre: SimVec3::ZERO })]).is_empty(), "no explosion");
}

#[test]
fn weapon_classes_pick_their_ordnance_branch() {
    for (class, want) in [
        ("pphaser", Ordnance::Bullet),
        ("PhotonTorpedo", Ordnance::Missile),
        ("unitorpedo", Ordnance::Missile),
        ("phaser", Ordnance::Beam),
        ("unibeam", Ordnance::Beam),
        ("tractor_bm", Ordnance::ToggledBeam),
        ("minebm", Ordnance::MiningBeam),
        ("pdlbeam", Ordnance::Other),
    ] {
        assert_eq!(ordnance_of(class), want, "{class}");
    }
}

/// The games on Armada II's engine have the director; Armada I's window and STA64's own content keep the other rules.
/// No picture, no director.
#[test]
fn the_director_runs_for_the_armada_two_familys_picture_only() {
    let mut w = World::new();
    assert!(!w.run_system_once(a2_active).unwrap(), "no picture, no content");
    w.spawn(super::super::ActionPicture);
    for (profile, want) in [(Profile::Sta2Classic, true), (Profile::Sta1Classic, false), (Profile::Fo3, true), (Profile::FleetOps4, true), (Profile::Fo4, true), (Profile::Native, false)] {
        w.insert_resource(content(profile));
        assert_eq!(w.run_system_once(a2_active).unwrap(), want, "{profile:?}");
    }
    let mut none = World::new();
    none.insert_resource(content(Profile::Sta2Classic));
    assert!(!none.run_system_once(a2_active).unwrap(), "Armada II content without a picture (hidden or absent): nothing runs");
}
