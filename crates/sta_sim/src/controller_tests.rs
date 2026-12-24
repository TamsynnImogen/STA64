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
        // The other controllers run their own routine whatever the class label.
        assert_eq!(routine(profile, &def("starbase", other_controller)), IdleRoutine::Repair, "{profile:?}");
        assert_eq!(routine(profile, &def("craft", other_controller)), IdleRoutine::Repair, "{profile:?}");
        for controller in [Controller::ColonyShip, Controller::CargoShip, Controller::Missile, Controller::Salvage] {
            assert_eq!(routine(profile, &def("starbase", &naming(controller))), IdleRoutine::Craft, "{profile:?} {controller:?} on a station");
        }
        assert_eq!(routine(profile, &def("craft", &naming(Controller::Trader))), IdleRoutine::Trader, "{profile:?}");
        assert_eq!(routine(profile, &def("craft", &naming(Controller::Mine))), IdleRoutine::Mine, "{profile:?}");
    }
    for profile in [Profile::Sta1Classic, Profile::Native] {
        assert_eq!(routine(profile, &def("craft", &without)), IdleRoutine::Craft, "{profile:?}");
        assert_eq!(routine(profile, &def("starbase", &without)), IdleRoutine::Starbase, "{profile:?}");
        assert_eq!(routine(profile, &def("starbase", craft_controller)), IdleRoutine::Starbase, "{profile:?}: by class");
        assert_eq!(routine(profile, &def("craft", starbase_controller)), IdleRoutine::Craft, "{profile:?}: by class");
        assert_eq!(routine(profile, &def("craft", &naming(Controller::Trader))), IdleRoutine::Craft, "{profile:?}: by class");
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
    casts_for(profile, Control::Ai("skirmish".into()), edit)
}

/// [`casts_on_its_own`] for a caster owned by `control`, at high special-weapon autonomy.
fn casts_for(profile: Profile, control: Control, edit: impl Fn(&mut UnitDef)) -> bool {
    casts_with(profile, control, true, edit)
}

/// [`casts_for`]; `raise` sets high special-weapon autonomy, else the caster keeps the levels
/// its creation gave it.
fn casts_with(profile: Profile, control: Control, raise: bool, edit: impl Fn(&mut UnitDef)) -> bool {
    let mut weapon = WeaponDef::new("st_launcher", "launcher", WeaponKind::Projectile);
    weapon.initial_shot_delay_modifier = Some(Fixed::ZERO); // ready at once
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
            PlayerSetup { id: PlayerId(0), team: TeamId(0), control, race: "test".into() },
            PlayerSetup { id: PlayerId(1), team: TeamId(1), control: Control::Idle, race: "test".into() },
        ],
    });
    let ahead = (Fixed::ZERO, Fixed::ONE);
    let me = sim.spawn_def(db.key("st_caster").unwrap(), PlayerId(0), v(0, 0), ahead).unwrap();
    if raise {
        sim.autonomy.set_for_test(me, [1, 2]);
    }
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

/// #2400: the trader controller never fights: an armed unit naming it fires nothing and casts no
/// special on its own, also at red alert; the mine controller fires nothing through the craft's
/// routine either. The colony ship, cargo ship, missile and salvage controllers fight as a craft.
#[test]
fn the_trader_and_mine_controllers_never_fight_and_the_others_idle_like_a_craft() {
    for profile in ARMADA_TWO {
        for controller in [Controller::Trader, Controller::Mine] {
            let (fired, engaged, _) = idle(profile, naming(controller));
            assert!(!fired && !engaged, "{profile:?} {controller:?}: {fired} {engaged}");
            assert!(!casts_on_its_own(profile, naming(controller)), "{profile:?} {controller:?}");
        }
        let craft = idle(profile, naming(Controller::Craft));
        assert!(craft.0, "{profile:?}: the craft controller fires");
        for controller in [Controller::ColonyShip, Controller::CargoShip, Controller::Missile, Controller::Salvage, Controller::RepairShip] {
            assert_eq!(idle(profile, naming(controller)), craft, "{profile:?} {controller:?}");
        }
    }
}

/// #2400: a station naming the colony ship controller runs the craft's idle routine (it assists
/// where the craft's routine does), not the starbase's.
#[test]
fn a_colony_controller_on_a_station_class_uses_the_craft_idle_routine() {
    for profile in ARMADA_TWO {
        let on_station = |controller| move |u: &mut UnitDef| {
            station(u);
            naming(controller)(u);
        };
        let colony = idle(profile, on_station(Controller::ColonyShip));
        assert_eq!(colony, idle(profile, on_station(Controller::Craft)), "{profile:?}");
        if !matches!(profile, Profile::Fo4) {
            assert!(colony.1, "{profile:?}: it assists, which the starbase routine does not");
        }
    }
}

/// #2400: a unit naming the mine controller carries out no order (the Armada II family); STA64's
/// own profile has no controllers.
#[test]
fn a_mine_controller_unit_takes_no_move_order() {
    use crate::command::{Command, CommandKind, Order};
    for profile in ARMADA_TWO.into_iter().chain([Profile::Native]) {
        let mut sim = approach_tests::sim(db(profile, naming(Controller::Mine)));
        let db = Arc::clone(sim.content.as_ref().unwrap());
        let me = sim.spawn_def(db.key("st_variant").unwrap(), PlayerId(1), v(0, 0), (Fixed::ZERO, Fixed::ONE)).unwrap();
        let go = Command { player: PlayerId(1), seq: 1, kind: CommandKind::Order(Order::move_to(vec![me], v(0, 500), false)) };
        WorldSource::step(&mut sim, &[go]);
        for _ in 0..5 * TICK_HZ {
            WorldSource::step(&mut sim, &[]);
        }
        let moved = sim.unit(me).unwrap().pos.z > Fixed::from_int(10);
        assert_eq!(moved, profile == Profile::Native, "{profile:?}");
    }
}

/// A hidden, invincible helper pod of the kind the Fleet Operations games place, never picked as
/// a target, naming `controller`.
fn pod(controller: Option<Controller>) -> impl Fn(&mut UnitDef) {
    move |u| {
        u.class = sta_content::ClassLabel::new("pod");
        u.movement.max_speed = Fixed::ZERO;
        u.hidden = true;
        u.invalid_as_target = true;
        u.fleet_policy.invincible = true;
        u.controller = controller;
        u.orders_refused = false;
    }
}

/// #2400: a hidden pod that names a controller runs it. Naming the starbase controller it casts
/// its specials on its own only for a computer player, and only where every station casts (the
/// Fleet Operations hooks and Roots; stock Armada II only from its one casting station class);
/// naming the craft controller it casts as a ship does, for a human player too. Without a
/// controller it never casts.
#[test]
fn a_hidden_pod_runs_the_controller_it_names() {
    let human = || Control::Human;
    let ai = || Control::Ai("skirmish".into());
    for profile in ARMADA_TWO {
        let hook = profile.has_fo_hook();
        assert_eq!(casts_for(profile, ai(), pod(Some(Controller::Starbase))), hook, "{profile:?}: a computer player's starbase pod");
        assert!(!casts_for(profile, human(), pod(Some(Controller::Starbase))), "{profile:?}: a human player's starbase pod");
        assert!(casts_for(profile, ai(), pod(Some(Controller::Craft))), "{profile:?}: a craft pod");
        assert!(casts_for(profile, human(), pod(Some(Controller::Craft))), "{profile:?}: a human player's craft pod");
        assert!(!casts_for(profile, ai(), pod(None)), "{profile:?}: no controller");
    }
}

/// #2400: without a controller (the Armada II family) every alert setter does nothing, so the
/// unit stays at red, the view shows the engine's answers for the autonomies (high movement, the
/// lowest special-weapon level) and the unit has no process mode. With the craft controller the
/// class's green default and a script's level hold.
#[test]
fn a_unit_without_a_controller_stays_at_red_and_shows_the_engine_s_defaults() {
    use crate::command::{AlertState, Command, CommandKind, Edit};
    let green_default = |u: &mut UnitDef| u.stats.default_green_alert = Some(true);
    for profile in ARMADA_TWO {
        for (controlled, edit) in [(false, &without as &dyn Fn(&mut UnitDef)), (true, &naming(Controller::Craft))] {
            let mut sim = approach_tests::sim(db(profile, |u| {
                edit(u);
                green_default(u);
            }));
            let db = Arc::clone(sim.content.as_ref().unwrap());
            let me = sim.spawn_def(db.key("st_variant").unwrap(), PlayerId(1), v(0, 0), (Fixed::ZERO, Fixed::ONE)).unwrap();
            let levels = sim.autonomy.levels(me);
            let expected = if controlled { AlertState::Green } else { AlertState::Red };
            assert_eq!(sim.alert_of(me), expected, "{profile:?} {controlled}: the class default");
            let yellow = Command { player: PlayerId::SCRIPT, seq: 1, kind: CommandKind::Edit(Edit::Alert(me, AlertState::Yellow)) };
            let out = WorldSource::step(&mut sim, &[yellow]);
            let expected = if controlled { AlertState::Yellow } else { AlertState::Red };
            assert_eq!(sim.alert_of(me), expected, "{profile:?} {controlled}: a script's level");
            let view = out.view.units.iter().find(|u| u.id == me).unwrap();
            let expected = if controlled { levels } else { [2, 0] };
            assert_eq!(view.autonomy, Some(expected), "{profile:?} {controlled}");
            assert_eq!(out.view.attrs.a1_order_modes.iter().any(|r| r.0 == me), controlled, "{profile:?} {controlled}: a process mode");
        }
    }
}

/// #2400: a player's cloak order to a unit without a controller is refused like every order; a
/// mission script's cloak writes the object directly and is taken (the Armada II family).
#[test]
fn a_script_cloaks_a_unit_without_a_controller_and_a_player_cannot() {
    use crate::command::{Command, CommandKind, Order};
    let content = |profile: Profile| {
        let fake = sta_content::fake::db();
        let (units, weapons) = crate::specials::fixture::stock_defs();
        let mut b = ContentDb::builder().profile(profile).features(fake.features().clone());
        for w in fake.weapons().cloned().chain(weapons) {
            b = b.weapon(w);
        }
        for mut u in fake.units().cloned().chain(units) {
            if u.odf == "fx_cloaker_plain" {
                without(&mut u);
            }
            b = b.unit(u);
        }
        Arc::new(b.build().unwrap())
    };
    for profile in ARMADA_TWO {
        for by_script in [false, true] {
            let db = content(profile);
            let seat = |id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control: Control::Human };
            let mut sim = Sim::from_setup(&GameSetup { seed: 5, map: Arc::new(MapDef::empty()), content: db.clone(), players: vec![seat(0)], options: GameOptions::default() });
            let me = sim.spawn_def(db.key("fx_cloaker_plain").unwrap(), PlayerId(0), v(0, 0), (Fixed::ZERO, Fixed::ONE)).unwrap();
            let order = Order::Cloak { units: vec![me], on: true };
            let kind = if by_script { CommandKind::ScriptOrder(order) } else { CommandKind::Order(order) };
            let mut started = false;
            for tick in 0..3 * TICK_HZ {
                let commands = if tick == 0 { vec![Command { player: PlayerId(0), seq: 1, kind: kind.clone() }] } else { vec![] };
                let out = WorldSource::step(&mut sim, &commands);
                started |= out.events.iter().any(|e| matches!(e, SimEvent::CloakStarted { id, on: true, .. } if *id == me));
            }
            assert_eq!(started, by_script, "{profile:?} by script {by_script}");
        }
    }
}

/// #2400: a computer player's hidden pod gets a computer craft's autonomies when it is created,
/// so with the starbase controller it casts in the hook games without any autonomy set by hand.
#[test]
fn a_computer_player_s_pod_casts_with_the_autonomy_its_creation_gives() {
    for profile in ARMADA_TWO {
        let casts = casts_with(profile, Control::Ai("skirmish".into()), false, pod(Some(Controller::Starbase)));
        assert_eq!(casts, profile.has_fo_hook(), "{profile:?}");
        assert!(casts_with(profile, Control::Ai("skirmish".into()), false, pod(Some(Controller::Craft))), "{profile:?}: a craft pod");
    }
}

/// #2400: the autonomy row a computer player's pod gets at creation survives a snapshot.
#[test]
fn a_pod_s_autonomy_row_survives_a_snapshot() {
    let mut caster = UnitDef::new("st_pod", "pod");
    caster.hull = Fixed::from_int(100);
    pod(Some(Controller::Starbase))(&mut caster);
    let db = Arc::new(ContentDb::builder().profile(Profile::Fo4).features(Profile::Fo4.features()).unit(caster).build().unwrap());
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 905,
        content: db.clone(),
        map: Arc::new(MapDef::empty()),
        options: GameOptions::default(),
        players: vec![PlayerSetup { id: PlayerId(0), team: TeamId(0), control: Control::Ai("skirmish".into()), race: "test".into() }],
    });
    let me = sim.spawn_def(db.key("st_pod").unwrap(), PlayerId(0), v(0, 0), (Fixed::ZERO, Fixed::ONE)).unwrap();
    assert_eq!(sim.units.get(me).unwrap().kind, crate::world::EntityKind::Prop);
    assert_eq!(sim.autonomy.levels(me)[0], 2, "a computer craft's movement autonomy");
    let copy = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
    assert_eq!(copy.autonomy.levels(me), sim.autonomy.levels(me));
    assert_eq!(copy.digest(), sim.digest());
}
