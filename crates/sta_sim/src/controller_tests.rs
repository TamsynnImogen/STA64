//! #2400: the behaviour controller's idle routine ([`crate::controller`]), on the approach scene's
//! ships and invented classes.

use std::sync::Arc;

use sta_content::{
    A2Effect, A2SpecialDef, A2Target, ContentDb, Controller, DefRef, Hardpoint, MapDef, MoveStats, Profile, UnitDef,
    WeaponDef, WeaponKind,
};
use sta_core::{Fixed, PlayerId, TICK_HZ, TeamId, Vec3};

use crate::controller::{IdleRoutine, idle_routine};
use crate::event::SimEvent;
use crate::movement::approach_tests;
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, WorldSource};

const ARMADA_TWO: [Profile; 4] = [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];

fn v(x: i32, z: i32) -> Vec3 {
    Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::from_int(z) }
}

/// No behaviour controller, as `sta_content` reads an empty or unknown `aiName` in a classic profile.
fn without(u: &mut UnitDef) {
    u.controller = None;
    u.orders_refused = true;
}

fn naming(controller: Controller) -> impl Fn(&mut UnitDef) {
    move |u| {
        u.controller = Some(controller);
        u.orders_refused = false;
    }
}

/// A station of an invented class with the destroyer's gun.
fn station(u: &mut UnitDef) {
    u.class = sta_content::ClassLabel("starbase".into());
    u.movement = MoveStats::default();
}

/// The approach scene plus `st_variant`: its destroyer changed by `edit`.
fn db(profile: Profile, edit: impl Fn(&mut UnitDef)) -> ContentDb {
    let base = approach_tests::db(profile, Some(1100));
    let mut b = ContentDb::builder().profile(base.profile()).features(base.features().clone());
    for w in base.weapons() {
        b = b.weapon(w.clone());
    }
    for u in base.units() {
        b = b.unit(u.clone());
    }
    let mut variant = base.unit(base.key("st_destroy").unwrap()).unwrap().clone();
    variant.odf = "st_variant".into();
    edit(&mut variant);
    b.unit(variant).build().expect("consistent").with_rules(base.rules().clone())
}

/// What an idle `st_variant` (player 1) at the origin does over 20 s with an armed, immobile enemy
/// 300 ahead that shoots at it: `(fired, took an attack, moved)`.
fn idle(profile: Profile, edit: impl Fn(&mut UnitDef)) -> (bool, bool, Fixed) {
    let mut sim = approach_tests::sim(db(profile, edit));
    let db = Arc::clone(sim.content.as_ref().unwrap());
    let ahead = (Fixed::ZERO, Fixed::ONE);
    let me = sim.spawn_def(db.key("st_variant").unwrap(), PlayerId(1), v(0, 0), ahead).unwrap();
    let enemy = sim.spawn_def(db.key("st_destroy").unwrap(), PlayerId(2), v(0, 300), (Fixed::ZERO, -Fixed::ONE)).unwrap();
    let e = sim.units.get_mut(enemy).unwrap();
    e.flags = e.flags.with(crate::view::UnitFlags::ENGINES_OFF, true);
    let (mut fired, mut engaged) = (false, false);
    for _ in 0..20 * TICK_HZ {
        let out = WorldSource::step(&mut sim, &[]);
        fired |= out.events.iter().any(|e| matches!(e, SimEvent::Fired { shooter, .. } if *shooter == me));
        engaged |= sim.weapons.attack_of(me).is_some();
    }
    (fired, engaged, sim.unit(me).unwrap().pos.z.abs())
}

#[test]
fn the_idle_routine_follows_the_controller_in_the_armada_two_family_and_the_class_elsewhere() {
    let def = |class: &str, edit: &dyn Fn(&mut UnitDef)| {
        let mut u = UnitDef::new("st_unit", class);
        edit(&mut u);
        u
    };
    let routine = |profile: Profile, u: &UnitDef| {
        let db = ContentDb::builder().profile(profile).unit(u.clone()).build().unwrap();
        idle_routine(&db, db.unit(db.key("st_unit").unwrap()).unwrap())
    };
    let craft_controller: &dyn Fn(&mut UnitDef) = &naming(Controller::Craft);
    let starbase_controller: &dyn Fn(&mut UnitDef) = &naming(Controller::Starbase);
    let other_controller: &dyn Fn(&mut UnitDef) = &naming(Controller::RepairShip);
    for profile in ARMADA_TWO {
        assert_eq!(routine(profile, &def("craft", &without)), IdleRoutine::Passive, "{profile:?}");
        assert_eq!(routine(profile, &def("starbase", &without)), IdleRoutine::Passive, "{profile:?}");
        assert_eq!(routine(profile, &def("starbase", craft_controller)), IdleRoutine::Craft, "{profile:?}: a station naming the craft controller");
        assert_eq!(routine(profile, &def("craft", starbase_controller)), IdleRoutine::Starbase, "{profile:?}: a craft naming the starbase controller");
        assert_eq!(routine(profile, &def("starbase", starbase_controller)), IdleRoutine::Starbase, "{profile:?}");
        assert_eq!(routine(profile, &def("craft", craft_controller)), IdleRoutine::Craft, "{profile:?}");
        // Controllers whose idle routine is not traced keep the class label's.
        assert_eq!(routine(profile, &def("starbase", other_controller)), IdleRoutine::Starbase, "{profile:?}");
        assert_eq!(routine(profile, &def("craft", other_controller)), IdleRoutine::Craft, "{profile:?}");
    }
    for profile in [Profile::Sta1Classic, Profile::Native] {
        assert_eq!(routine(profile, &def("craft", &without)), IdleRoutine::Craft, "{profile:?}");
        assert_eq!(routine(profile, &def("starbase", &without)), IdleRoutine::Starbase, "{profile:?}");
        assert_eq!(routine(profile, &def("starbase", craft_controller)), IdleRoutine::Starbase, "{profile:?}: by class");
        assert_eq!(routine(profile, &def("craft", starbase_controller)), IdleRoutine::Craft, "{profile:?}: by class");
    }
}

#[test]
fn a_unit_without_a_controller_never_fires_or_engages_on_its_own_in_the_armada_two_family() {
    for profile in ARMADA_TWO {
        let (fired, engaged, moved) = idle(profile, without);
        assert!(!fired && !engaged && moved < Fixed::ONE, "{profile:?}: {fired} {engaged} {moved:?}");
        let (fired, _, _) = idle(profile, naming(Controller::Craft));
        assert!(fired, "{profile:?}: with the craft controller it fires");
    }
    // Armada I's idle routine is not traced, and STA64's own profile has no controllers.
    for profile in [Profile::Sta1Classic, Profile::Native] {
        assert!(idle(profile, without).0, "{profile:?}: fires as before");
    }
}

#[test]
fn the_starbase_controller_fires_in_place_and_does_not_join_the_fight() {
    for profile in [Profile::Sta2Classic, Profile::Fo3] {
        let (fired, engaged, moved) = idle(profile, naming(Controller::Starbase));
        assert!(fired && !engaged && moved < Fixed::ONE, "{profile:?}: a craft naming the starbase controller: {fired} {engaged} {moved:?}");
        let (fired, engaged, _) = idle(profile, naming(Controller::Craft));
        assert!(fired && engaged, "{profile:?}: the craft controller assists");
        let both = |u: &mut UnitDef| {
            station(u);
            naming(Controller::Craft)(u);
        };
        let (fired, engaged, moved) = idle(profile, both);
        assert!(fired && engaged && moved < Fixed::ONE, "{profile:?}: a station naming the craft controller assists: {fired} {engaged} {moved:?}");
        let both = |u: &mut UnitDef| {
            station(u);
            naming(Controller::Starbase)(u);
        };
        let (fired, engaged, _) = idle(profile, both);
        assert!(fired && !engaged, "{profile:?}: a station naming the starbase controller fires in place");
    }
}

/// A computer player's caster of an always-used special, 200 from an enemy: whether it casts in
/// its first ticks.
fn casts_on_its_own(profile: Profile, edit: impl Fn(&mut UnitDef)) -> bool {
    let mut weapon = WeaponDef::new("st_launcher", "launcher", WeaponKind::Projectile);
    weapon.range = Fixed::from_int(360);
    weapon.refire = u64::from(TICK_HZ) * 20;
    weapon.a2_special = Some(A2SpecialDef {
        target: A2Target::Entity, effect: A2Effect::Polaron, duration: 1, flight: 1, max_targets: 1, hit_condition: 2, projectile: false,
    });
    let mut caster = UnitDef::new("st_caster", "craft");
    caster.hull = Fixed::from_int(1000);
    caster.sensor = Fixed::from_int(1000);
    caster.special_energy_max = Fixed::from_int(100);
    caster.shields.max = Fixed::from_int(1000);
    caster.stats.always_use_special_weapons = Some(true);
    caster.hardpoints.push(Hardpoint { weapon: DefRef::new("st_launcher"), node: "hp01".into(), arc: None });
    edit(&mut caster);
    let mut enemy = UnitDef::new("st_enemy", "craft");
    enemy.hull = Fixed::from_int(1000);
    enemy.sensor = Fixed::from_int(1000);
    let db = Arc::new(ContentDb::builder().profile(profile).features(profile.features())
        .weapon(weapon).unit(caster).unit(enemy).build().unwrap());
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 905,
        content: db.clone(),
        map: Arc::new(MapDef::empty()),
        options: GameOptions::default(),
        players: vec![
            PlayerSetup { id: PlayerId(0), team: TeamId(0), control: Control::Ai("skirmish".into()), race: "test".into() },
            PlayerSetup { id: PlayerId(1), team: TeamId(1), control: Control::Idle, race: "test".into() },
        ],
    });
    let ahead = (Fixed::ZERO, Fixed::ONE);
    let me = sim.spawn_def(db.key("st_caster").unwrap(), PlayerId(0), v(0, 0), ahead).unwrap();
    sim.spawn_def(db.key("st_enemy").unwrap(), PlayerId(1), v(0, 200), ahead).unwrap();
    (0..TICK_HZ).any(|_| sim.step(&[]).events.iter().any(|e| matches!(e, SimEvent::Fired { shooter, .. } if *shooter == me)))
}

#[test]
fn a_unit_without_a_controller_casts_no_automatic_special_in_the_armada_two_family() {
    for profile in ARMADA_TWO {
        assert!(casts_on_its_own(profile, naming(Controller::Craft)), "{profile:?}: with a controller");
        assert!(!casts_on_its_own(profile, without), "{profile:?}: without one");
    }
}
