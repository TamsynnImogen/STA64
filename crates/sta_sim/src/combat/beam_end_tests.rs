//! `beam_damage_at_end` (issue #1068): a beam's hit lands on the tick its life ends and is
//! lost in the cases the rule names. Through the whole sim, on the fake content with an
//! authored beam (life, range and reload invented for these tests).

use std::sync::Arc;

use sta_content::{ClassLabel, ContentDb, DefRef, Hardpoint, Lookup, Profile, WeaponDef, WeaponKind};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};

use super::weapons::{lands_at_end, Beam, Weapons, BEAM_BREAK_RANGE_FACTOR, REGULAR_BEAM_CLASS};
use crate::command::{Command, CommandKind, Order};
use crate::event::SimEvent;
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, WorldSource};

/// The authored beam: its life in ticks, its range, and a reload longer than any test runs,
/// so exactly one beam is fired.
const LIFE: u64 = 20;
const RANGE: i32 = 400;
const RELOAD: u64 = 100_000;

fn v(x: i32, z: i32) -> Vec3 {
    Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::from_int(z) }
}

/// `fake::db()` with the switch as given, the authored beam, a shooter (`fx_beamer`) that
/// carries nothing else, and a frigate with an instant, free phase cloak (`fx_phaser`).
/// `patch` is applied to the beam last.
fn db(switch: bool, patch: impl Fn(&mut sta_content::Features, &mut WeaponDef)) -> Arc<ContentDb> {
    let fake = sta_content::fake::db();
    let mut features = fake.features().clone();
    features.beam_damage_at_end = switch;
    let mut beam = None;
    for w in fake.weapons() {
        let mut w = w.clone();
        if w.odf == "fx_beam" {
            assert_eq!(w.kind, WeaponKind::Beam);
            w.duration = LIFE;
            w.range = Fixed::from_int(RANGE);
            w.refire = RELOAD;
            patch(&mut features, &mut w);
        }
        beam.get_or_insert_with(Vec::new).push(w);
    }
    let mut b = ContentDb::builder().profile(fake.profile()).features(features);
    for w in beam.unwrap() {
        b = b.weapon(w);
    }
    for u in fake.units() {
        b = b.unit(u.clone());
    }
    let mut beamer = fake.units().find(|u| u.odf == "fx_cruiser").unwrap().clone();
    beamer.odf = "fx_beamer".into();
    beamer.hardpoints.retain(|h| h.weapon.odf == "fx_beam");
    assert_eq!(beamer.hardpoints.len(), 1);
    let mut phaser = fake.units().find(|u| u.odf == "fx_frigate").unwrap().clone();
    phaser.odf = "fx_phaser".into();
    phaser.hardpoints = vec![Hardpoint { weapon: DefRef::new("fx_phase_cloak"), node: "hp01".into(), arc: None }];
    let cloak = WeaponDef::new("fx_phase_cloak", "phasecloakdevice", WeaponKind::Beam);
    // An ordinary cloak that takes longer to engage than the beam lives, for the shooter
    // (`fx_cloak_beamer`) and for a target (`fx_cloak_target`).
    let mut slow_cloak = WeaponDef::new("fx_slow_cloak", "cloakingdeviceimp", WeaponKind::Beam);
    slow_cloak.effect_ticks = 3 * LIFE;
    let cloak_slot = Hardpoint { weapon: DefRef::new("fx_slow_cloak"), node: "hp02".into(), arc: None };
    let mut cloak_beamer = beamer.clone();
    cloak_beamer.odf = "fx_cloak_beamer".into();
    cloak_beamer.hardpoints.push(cloak_slot.clone());
    // An ordinary cloak that is complete at once and costs nothing, for a target.
    let instant_cloak = WeaponDef::new("fx_instant_cloak", "cloakingdeviceimp", WeaponKind::Beam);
    let mut cloak_target = phaser.clone();
    cloak_target.odf = "fx_cloak_target".into();
    cloak_target.hardpoints = vec![Hardpoint { weapon: DefRef::new("fx_instant_cloak"), node: "hp01".into(), arc: None }];
    Arc::new(b.weapon(cloak).weapon(slow_cloak).weapon(instant_cloak).unit(beamer).unit(phaser).unit(cloak_beamer).unit(cloak_target).build().unwrap())
}

struct Game {
    sim: Sim,
    db: Arc<ContentDb>,
    shooter: EntityId,
    target: EntityId,
    /// Ticks stepped so far.
    ticks: u64,
    /// The tick index of every `Fired` and every `Hit` of the shooter so far.
    fired: Vec<u64>,
    hits: Vec<(u64, Fixed)>,
}

/// The shooter and a frigate 300 units ahead of it, both at rest, the attack ordered.
fn game(db: Arc<ContentDb>) -> Game {
    game_against(db, "fx_frigate")
}

/// [`game`] with a target of `target_def`.
fn game_against(db: Arc<ContentDb>, target_def: &str) -> Game {
    game_of(db, "fx_beamer", target_def)
}

/// [`game`] with a shooter of `shooter_def` and a target of `target_def`.
fn game_of(db: Arc<ContentDb>, shooter_def: &str, target_def: &str) -> Game {
    let seat = |id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control: Control::Idle };
    let setup = GameSetup { seed: 7, map: Arc::new(sta_content::MapDef::empty()), content: db.clone(), players: vec![seat(1), seat(2)], options: GameOptions::default() };
    let mut sim = Sim::from_setup(&setup);
    let shooter = sim.spawn_def(db.key(shooter_def).unwrap(), PlayerId(1), v(2000, 2000), (Fixed::ZERO, Fixed::ONE)).unwrap();
    let target = sim.spawn_def(db.key(target_def).unwrap(), PlayerId(2), v(2000, 2300), (Fixed::ZERO, Fixed::ONE)).unwrap();
    let mut g = Game { sim, db, shooter, target, ticks: 0, fired: Vec::new(), hits: Vec::new() };
    let order = Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(Order::Attack { units: vec![shooter], target }) };
    g.step_with(&[order]);
    g
}

impl Game {
    fn step_with(&mut self, cmds: &[Command]) {
        for e in self.sim.step(cmds).events {
            match e {
                SimEvent::Fired { shooter, .. } if shooter == self.shooter => self.fired.push(self.ticks),
                SimEvent::Hit { by, shield, hull, .. } if by == self.shooter => self.hits.push((self.ticks, shield + hull)),
                _ => {}
            }
        }
        self.ticks += 1;
    }

    fn run(&mut self, ticks: u64) {
        for _ in 0..ticks {
            self.step_with(&[]);
        }
    }

    /// Steps until the beam has fired; the tick it fired on.
    fn until_fired(&mut self) -> u64 {
        for _ in 0..200 {
            if let Some(t) = self.fired.first() {
                return *t;
            }
            self.step_with(&[]);
        }
        panic!("the beam never fired");
    }

    fn beams(&self) -> usize {
        self.sim.weapons.beams_in_flight()
    }

    /// Puts the target `distance` ahead of the shooter.
    fn target_at(&mut self, distance: i32) {
        self.sim.units.get_mut(self.target).unwrap().pos = v(2000, 2000 + distance);
    }
}

#[test]
fn the_hit_lands_on_the_tick_the_beams_life_ends() {
    let mut g = game(db(true, |_, _| {}));
    let fired = g.until_fired();
    assert_eq!(g.beams(), 1, "the beam is in flight from the tick it fired");
    g.run(LIFE - 1);
    assert!(g.hits.is_empty(), "no hit before the life ends: {:?}", g.hits);
    assert_eq!(g.beams(), 1);
    g.run(1);
    assert_eq!(g.hits.iter().map(|h| h.0).collect::<Vec<_>>(), [fired + LIFE]);
    assert!(g.hits[0].1 > Fixed::ZERO, "the hit carries the damage");
    assert_eq!(g.beams(), 0);
    g.run(2 * LIFE);
    assert_eq!((g.fired.len(), g.hits.len()), (1, 1), "one beam, one hit");
}

#[test]
fn armada_one_phasers_land_at_beam_end_and_drop_when_altitude_breaks_range() {
    let base = db(false, |_, _| {});
    let mut builder = ContentDb::builder().profile(Profile::Sta1Classic).features(Profile::Sta1Classic.features());
    for w in base.weapons() { builder = builder.weapon(w.clone()); }
    for u in base.units() {
        let mut u = u.clone();
        if u.odf == "fx_frigate" { u.hardpoints.clear(); }
        builder = builder.unit(u);
    }
    let db = Arc::new(builder.build().unwrap());

    let mut held = game(db.clone());
    let fired = held.until_fired();
    assert_eq!(held.beams(), 1);
    held.run(LIFE - 1);
    assert!(held.hits.is_empty());
    held.run(1);
    assert_eq!(held.hits.iter().map(|h| h.0).collect::<Vec<_>>(), [fired + LIFE]);

    let mut broken = game(db);
    broken.until_fired();
    broken.sim.units.get_mut(broken.target).unwrap().pos.y = Fixed::from_int(RANGE * BEAM_BREAK_RANGE_FACTOR);
    broken.run(1);
    assert_eq!(broken.beams(), 0);
    broken.run(LIFE);
    assert!(broken.hits.is_empty());
}

#[test]
fn armada_one_phasers_keep_the_selected_target_node_through_motion_and_restore() {
    use crate::snapshot::{PRE_A1_BEAM_AIM_FORMAT, chain};
    use super::casualty::A1Location;

    let beam = || {
        let mut beam = WeaponDef::new("fx_beam", "phaser", WeaponKind::Beam);
        beam.range = Fixed::from_int(RANGE);
        beam.refire = RELOAD;
        beam.duration = LIFE;
        beam.damage = Fixed::from_int(20);
        beam
    };
    let content = |nodes: bool| {
        let mut shooter = sta_content::UnitDef::new("fx_beamer", "craft");
        shooter.hull = Fixed::from_int(100);
        shooter.crew = Fixed::from_int(20);
        shooter.sensor = Fixed::from_int(RANGE);
        shooter.hardpoints.push(Hardpoint { weapon: DefRef::new("fx_beam"), node: "muzzle".into(), arc: None });
        let mut victim = sta_content::UnitDef::new("fx_frigate", "craft");
        victim.hull = Fixed::from_int(100);
        victim.crew = Fixed::from_int(20);
        victim.casualty.system_hit_percent[0] = Fixed::from_int(100);
        victim.system_hit_points[0] = Fixed::from_int(1000);
        if nodes {
            shooter.hit_hardpoints.origins.push((0, vec![Vec3::from_f32([0.0, 50.0, 30.0])]));
            shooter.hit_hardpoints.resolved = true;
            victim.a1_beam_hardpoints.systems[0] = vec![
                Vec3::from_f32([0.0, 40.0, 20.0]), Vec3::from_f32([0.0, 50.0, -25.0]),
            ];
        }
        Arc::new(ContentDb::builder().profile(Profile::Sta1Classic).features(Profile::Sta1Classic.features())
            .weapon(beam()).unit(shooter).unit(victim).build().unwrap())
    };
    let new = content(true);
    let mut g = game(new.clone());
    let fired = g.until_fired();
    assert_eq!(g.sim.weapons.beam_aims()[0].1.location, Some(A1Location::System(0)));
    g.target_at(810);
    let bytes = g.sim.snapshot();
    let mut restored = Sim::from_snapshot(&bytes, Some(new.clone())).unwrap();
    let expected = Vec3::from_f32([2000.0, 50.0, 2785.0]);
    let mut impact = None;
    for _ in 0..LIFE {
        let a = g.sim.step(&[]);
        let b = restored.step(&[]);
        assert_eq!(a.view.digest, b.view.digest);
        assert_eq!(a.events, b.events);
        if a.events.iter().any(|event| matches!(
            event, SimEvent::Hit { by, at, .. } if *by == g.shooter && *at == expected
        )) {
            impact = Some(a.view.tick - 1);
        }
    }
    assert_eq!(impact, Some(fired + LIFE));

    let old = game(content(false));
    let legacy = chain::legacy(&old.sim.snapshot(), chain::A1_BEAM_AIMS, PRE_A1_BEAM_AIM_FORMAT);
    let restored = Sim::from_snapshot(&legacy, Some(new)).unwrap();
    assert!(restored.weapons.beam_aims().is_empty());
}

#[test]
fn with_the_switch_off_a_beam_hits_on_the_tick_it_fires_and_nothing_is_kept() {
    let mut on = game(db(true, |_, _| {}));
    let mut off = game(db(false, |_, _| {}));
    let fired = off.until_fired();
    assert_eq!(on.until_fired(), fired, "the switch does not move the shot");
    assert_eq!(off.hits.iter().map(|h| h.0).collect::<Vec<_>>(), [fired]);
    assert_eq!(off.beams(), 0);
    on.run(LIFE);
    off.run(LIFE);
    assert_eq!(on.hits[0].1, off.hits[0].1, "the same damage, later");
}

#[test]
fn a_beam_with_no_life_hits_at_once_under_the_switch() {
    let mut g = game(db(true, |_, w| w.duration = 0));
    let fired = g.until_fired();
    assert_eq!(g.hits.iter().map(|h| h.0).collect::<Vec<_>>(), [fired]);
    assert_eq!(g.beams(), 0);
}

#[test]
fn no_hit_when_the_shooter_is_gone_before_the_end() {
    let mut g = game(db(true, |_, _| {}));
    g.until_fired();
    g.run(LIFE / 2);
    assert!(g.sim.despawn(g.shooter, None));
    g.run(1);
    assert_eq!(g.beams(), 0, "the beam is dropped on the next tick");
    g.run(2 * LIFE);
    assert!(g.hits.is_empty(), "{:?}", g.hits);
}

#[test]
fn no_hit_when_the_target_is_gone_before_the_end() {
    let mut g = game(db(true, |_, _| {}));
    g.until_fired();
    g.run(LIFE / 2);
    assert!(g.sim.despawn(g.target, None));
    g.run(2 * LIFE);
    assert!(g.hits.is_empty(), "{:?}", g.hits);
    assert_eq!(g.beams(), 0);
}

#[test]
fn a_target_beyond_the_break_distance_loses_the_beam_for_good() {
    let limit = BEAM_BREAK_RANGE_FACTOR * RANGE;
    // Out of the weapon's range but inside the break distance: the beam holds and lands.
    let mut held = game(db(true, |_, _| {}));
    let fired = held.until_fired();
    held.target_at(limit);
    held.run(LIFE);
    assert_eq!(held.hits.iter().map(|h| h.0).collect::<Vec<_>>(), [fired + LIFE], "exactly at the limit still lands");

    // One unit beyond it for a single tick, then back in range before the life ends.
    let mut lost = game(db(true, |_, _| {}));
    lost.until_fired();
    lost.run(LIFE / 4);
    lost.target_at(limit + 1);
    lost.run(1);
    assert_eq!(lost.beams(), 0, "tested on every tick of the life, not only at its end");
    lost.target_at(300);
    lost.run(2 * LIFE);
    assert!(lost.hits.is_empty(), "a lost beam never lands later: {:?}", lost.hits);
}

#[test]
fn a_missed_roll_keeps_no_beam_and_applies_nothing() {
    // A chance of zero against a craft that can move: every roll misses.
    let miss = |f: &mut sta_content::Features, w: &mut WeaponDef| {
        f.weapon_hit_roll = true;
        w.base.hit_chance = Some(Lookup { base: Fixed::ZERO, rows: std::iter::empty::<(Arc<str>, Fixed)>().collect() });
    };
    let mut g = game(db(true, miss));
    g.until_fired();
    assert_eq!(g.beams(), 0, "a miss is not kept");
    g.run(2 * LIFE);
    assert_eq!(g.fired.len(), 1);
    assert!(g.hits.is_empty(), "{:?}", g.hits);
}

#[test]
fn a_snapshot_taken_mid_beam_reloads_to_the_same_result() {
    let mut live = game(db(true, |_, _| {}));
    let fired = live.until_fired();
    live.run(LIFE / 2);
    let bytes = live.sim.snapshot();
    let sim = Sim::from_snapshot(&bytes, Some(live.db.clone())).unwrap();
    assert_eq!(sim.weapons.beams_in_flight(), 1);
    assert_eq!(sim.snapshot(), bytes, "save, load, save");
    assert_eq!(sim.digest(), live.sim.digest());
    let mut back = Game { sim, db: live.db.clone(), shooter: live.shooter, target: live.target, ticks: live.ticks, fired: Vec::new(), hits: Vec::new() };
    for _ in 0..2 * LIFE {
        live.run(1);
        back.run(1);
        assert_eq!(back.sim.digest(), live.sim.digest(), "tick {}", live.ticks);
    }
    assert_eq!(live.hits.iter().map(|h| h.0).collect::<Vec<_>>(), [fired + LIFE]);
    assert_eq!(back.hits, live.hits, "the reloaded game lands the same hit on the same tick");
}

#[test]
fn a_beam_in_flight_is_in_the_digest_and_an_empty_list_is_not() {
    let mut g = game(db(true, |_, _| {}));
    g.until_fired();
    g.run(LIFE / 2);
    let with_beam = g.sim.digest();
    // The same world without its beam in flight is another state.
    let mut emptied = Sim::from_snapshot(&g.sim.snapshot(), Some(g.db.clone())).unwrap();
    assert_eq!(emptied.digest(), with_beam);
    assert!(emptied.weapons.set_beams(None, Vec::new()));
    assert_ne!(emptied.digest(), with_beam, "the beam in flight is hashed");
    // Once the list is empty the weapons digest has no beams block: a snapshot from the
    // format before the record (the same bytes without it) loads to the same digest.
    g.run(LIFE);
    assert_eq!(g.beams(), 0);
    let bytes = g.sim.snapshot();
    use crate::snapshot::{PRE_BEAMS_FORMAT, chain};
    assert_eq!(chain::split(&bytes)[chain::BEAMS], [1, 0], "version 1, no beam rows");
    let old = chain::legacy(&bytes, chain::BEAMS, PRE_BEAMS_FORMAT);
    let mut previous = Sim::from_snapshot(&old, Some(g.db.clone())).unwrap();
    previous.idle_seats.clone_from(&g.sim.idle_seats);
    assert_eq!(previous.digest(), g.sim.digest());
    assert_eq!(previous.snapshot(), bytes, "and is written back in the current format");
}

#[test]
fn a_target_that_phases_during_the_life_loses_the_beam_even_if_it_is_back_before_the_end() {
    let cloak = |g: &mut Game, on: bool| {
        let target = g.target;
        g.step_with(&[Command { player: PlayerId(2), seq: 0, kind: CommandKind::Order(Order::Cloak { units: vec![target], on }) }]);
    };
    let mut g = game_against(db(true, |_, _| {}), "fx_phaser");
    let fired = g.until_fired();
    g.run(LIFE / 4);
    assert_eq!(g.beams(), 1);
    cloak(&mut g, true);
    let target = g.sim.unit(g.target).unwrap().clone();
    assert!(g.sim.specials.phased(&g.db, &target), "the authored cloak phases at once");
    g.run(1);
    assert_eq!(g.beams(), 0, "lost on a phased tick");
    cloak(&mut g, false);
    let target = g.sim.unit(g.target).unwrap().clone();
    assert!(!g.sim.specials.phased(&g.db, &target));
    assert!(g.ticks < fired + LIFE, "back in phase before the beam's life would have ended");
    g.run(2 * LIFE);
    assert!(g.hits.is_empty(), "{:?}", g.hits);

    // The same target, never phased, takes the hit.
    let mut plain = game_against(db(true, |_, _| {}), "fx_phaser");
    let fired = plain.until_fired();
    plain.run(LIFE);
    assert_eq!(plain.hits.iter().map(|h| h.0).collect::<Vec<_>>(), [fired + LIFE]);
}

#[test]
fn another_beam_class_hits_on_the_tick_it_fires_as_before() {
    // The same weapon under another beam class, the switch on.
    let other = "unibeam";
    assert!(sta_content::weapon::BEAM_CLASSES.contains(&other) && other != REGULAR_BEAM_CLASS);
    let mut g = game(db(true, |_, w| w.class = ClassLabel::new(other)));
    let fired = g.until_fired();
    assert_eq!(g.hits.iter().map(|h| h.0).collect::<Vec<_>>(), [fired]);
    assert_eq!(g.beams(), 0);
}

#[test]
fn armada_two_breaks_an_active_beam_on_nebula_cover_or_a_planet() {
    // The FO engines keep Armada II's beam routine.
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let base = db(true, |_, _| {});
        let mut builder = ContentDb::builder().profile(profile).features(base.features().clone());
        for def in base.units() {
            builder = builder.unit(def.clone());
        }
        for def in base.weapons() {
            builder = builder.weapon(def.clone());
        }
        let mut planet = sta_content::UnitDef::new("test_cover", "planet");
        planet.planet_role = Some(sta_content::PlanetRole::Producer);
        planet.radius = Fixed::from_int(45);
        let content = Arc::new(builder.unit(planet).build().unwrap());
        let mut g = game(content);
        g.until_fired();
        assert_eq!(g.beams(), 1);
        let teams = [(PlayerId(1), TeamId(1)), (PlayerId(2), TeamId(2))];
        let mut weapons = g.sim.weapons.clone();
        weapons.set_hidden(vec![g.target]);
        weapons.step(g.sim.clock, &g.sim.units, &g.db, &teams, &mut Vec::new());
        assert_eq!(weapons.beams_in_flight(), 0);

        let mut weapons = g.sim.weapons.clone();
        let mut tilted = g.sim.units.clone();
        tilted.get_mut(g.target).unwrap().pos.y = Fixed::from_int(2 * RANGE);
        weapons.step(g.sim.clock, &tilted, &g.db, &teams, &mut Vec::new());
        assert_eq!(weapons.beams_in_flight(), 0, "altitude takes the shot out of range");

        let key = g.db.key("test_cover").unwrap();
        let p = g.sim.spawn_def(key, crate::world::NEUTRAL,
            Vec3::from_f32([2000.0, 50.0, 2150.0]), (Fixed::ZERO, Fixed::ONE)).unwrap();
        g.run(1);
        assert_eq!(g.beams(), 1, "the beam passes below the planet");
        g.sim.units.get_mut(p).unwrap().pos.y = Fixed::ZERO;
        g.run(1);
        assert_eq!(g.beams(), 0);
        g.run(LIFE);
        assert!(g.hits.is_empty());
    }
}

/// The Fleet Operations hooks' own beam class lands at the end of its life in their profiles alone.
#[test]
fn the_hooks_own_beam_lands_at_its_end_under_the_hooks() {
    let mut beam = WeaponDef::new("fx_uni", "unibeam", WeaponKind::Beam);
    for profile in Profile::ALL {
        beam.duration = 5;
        assert_eq!(lands_at_end(profile, &profile.features(), &beam), profile.has_fo_hook(), "{profile:?}");
        beam.duration = 0;
        assert!(!lands_at_end(profile, &profile.features(), &beam), "{profile:?}: no life");
    }
}

#[test]
fn only_a_regular_beam_with_a_life_lands_at_its_end() {
    let mut on = sta_content::Features::default();
    on.beam_damage_at_end = true;
    let mut regular = WeaponDef::new("fx_a", REGULAR_BEAM_CLASS, WeaponKind::Beam);
    regular.duration = LIFE;
    assert!(lands_at_end(Profile::Native, &on, &regular));
    assert!(!lands_at_end(Profile::Native, &sta_content::Features::default(), &regular), "the switch off");
    let with = |edit: &dyn Fn(&mut WeaponDef)| {
        let mut w = regular.clone();
        edit(&mut w);
        lands_at_end(Profile::Native, &on, &w)
    };
    assert!(!with(&|w| w.duration = 0), "no life");
    assert!(!with(&|w| w.kind = WeaponKind::PointDefence), "point defence");
    assert!(!with(&|w| w.kind = WeaponKind::Projectile), "a flown shot");
    for class in ["pdlbeam", "tractor_bm", "holding_bm", "utribeam", sta_content::weapon::MINING_BEAM_CLASS] {
        assert!(!with(&|w| w.class = ClassLabel::new(class)), "{class}");
    }
    // A weapon without ordnance has its own class label, never the regular beam's.
    assert!(!with(&|w| w.class = ClassLabel::new("cannon")));
}

#[test]
fn a_beam_in_flight_follows_a_replaced_target() {
    let mut g = game(db(true, |_, _| {}));
    let fired = g.until_fired();
    let stand_in = g.sim.spawn_def(g.db.key("fx_frigate").unwrap(), PlayerId(2), v(2100, 2300), (Fixed::ZERO, Fixed::ONE)).unwrap();
    g.sim.weapons.retarget_replacement_shots(&g.db, &g.sim.units, g.target, stand_in);
    let mut hit_on = Vec::new();
    for _ in 0..LIFE {
        for e in g.sim.step(&[]).events {
            if let SimEvent::Hit { target, by, .. } = e
                && by == g.shooter
            {
                hit_on.push((g.ticks, target));
            }
        }
        g.ticks += 1;
    }
    assert_eq!(hit_on, [(fired + LIFE, stand_in)]);
}

#[test]
fn a_beam_row_with_an_unknown_weapon_is_corrupt_and_one_with_a_removed_unit_is_not() {
    let mut g = game(db(true, |_, _| {}));
    g.until_fired();
    // The shooter is removed after this tick's weapons step: the snapshot still holds its beam.
    assert!(g.sim.despawn(g.shooter, None));
    assert_eq!(g.beams(), 1);
    let mut back = Sim::from_snapshot(&g.sim.snapshot(), Some(g.db.clone())).expect("a beam of a removed unit loads");
    assert_eq!(back.digest(), g.sim.digest());
    back.step(&[]);
    assert_eq!(back.weapons.beams_in_flight(), 0, "and is dropped on the next step");

    let row = |weapon| Beam { shooter: g.shooter, weapon, target: g.target, ends: 9, damage: Fixed::ONE, range: Fixed::ONE, a1_aim: None, location: None };
    let mut weapons = Weapons::default();
    assert!(weapons.set_beams(Some(&g.db), vec![row(g.db.key("fx_beam").unwrap())]));
    assert!(!weapons.set_beams(Some(&g.db), vec![row(sta_core::ContentKey(60_000))]), "a weapon the content does not have");
    use crate::snapshot::chain;
    let good = g.sim.snapshot();
    let mut forged_rows = g.sim.weapons.beams_rec();
    forged_rows[0].weapon = sta_core::ContentKey(60_000);
    let forged = chain::with(&good, chain::BEAMS, postcard::to_allocvec(&(1u8, forged_rows)).unwrap());
    assert!(matches!(Sim::from_snapshot(&forged, Some(g.db.clone())), Err(crate::snapshot::SnapshotError::Corrupt(_))));
}

/// What happens to the shooter or the target during the beam's life without losing it
/// (measured on the original, once each): the hit still lands on the tick the life ends. Each
/// case checks that its change really took effect while the beam was in flight.
#[test]
fn the_beam_still_lands_after_these_changes_during_its_life() {
    use crate::command::Edit;
    use crate::specials::CloakState;
    use crate::view::UnitFlags;
    type Change = fn(&Game) -> Command;
    type Took = fn(&Game) -> bool;
    let cases: [(&str, &str, &str, Change, Took); 5] = [
        // as the bench did it: a script switches the weapons off
        (
            "a script switches the shooter's weapons off",
            "fx_beamer",
            "fx_frigate",
            |g| Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(Edit::Weapons(g.shooter, false)) },
            |g| g.sim.unit(g.shooter).unwrap().flags.contains(UnitFlags::WEAPONS_OFF),
        ),
        (
            "the shooter is given a move order",
            "fx_beamer",
            "fx_frigate",
            |g| Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(Order::Move { units: vec![g.shooter], to: v(2000, 1000), queue: false, mode: None }) },
            |g| g.sim.unit(g.shooter).unwrap().target == Some(v(2000, 1000)) && g.sim.weapons.attack_of(g.shooter).is_none(),
        ),
        (
            "the shooter starts to cloak",
            "fx_cloak_beamer",
            "fx_frigate",
            |g| Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(Order::Cloak { units: vec![g.shooter], on: true }) },
            |g| matches!(g.sim.specials.cloak_state(g.shooter), Some(CloakState::Engaging(_))),
        ),
        // as the bench did it: the target is fully cloaked at once
        (
            "the target cloaks fully",
            "fx_beamer",
            "fx_cloak_target",
            |g| Command { player: PlayerId(2), seq: 0, kind: CommandKind::Order(Order::Cloak { units: vec![g.target], on: true }) },
            |g| g.sim.specials.cloak_state(g.target) == Some(CloakState::Cloaked),
        ),
        (
            "the target changes side",
            "fx_beamer",
            "fx_frigate",
            |g| Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(Edit::Team(g.target, PlayerId(1))) },
            |g| g.sim.unit(g.target).unwrap().owner == PlayerId(1),
        ),
    ];
    for (what, shooter, target, change, took) in cases {
        let mut g = game_of(db(true, |_, _| {}), shooter, target);
        let fired = g.until_fired();
        g.run(LIFE / 4);
        assert_eq!(g.beams(), 1, "{what}");
        let cmd = change(&g);
        g.step_with(&[cmd]);
        g.run(1);
        assert!(took(&g), "{what}: the change took effect");
        assert!(g.ticks < fired + LIFE && g.beams() == 1, "{what}: while the beam is still in flight");
        g.run(LIFE);
        assert_eq!(g.hits.iter().map(|h| h.0).collect::<Vec<_>>(), [fired + LIFE], "{what}: the hit lands when the life ends");
    }
}

/// #1068, the client's drawing: the view carries the beams the sim holds, so the drawing can end a beam
/// when the sim loses it.
#[test]
fn the_view_shows_the_beams_in_flight_until_they_land_or_are_lost() {
    use crate::view::BeamRow;
    let rows = |g: &Game| g.sim.view().beam_rows.clone();
    // Held for the whole life: from the tick it fired up to the one before the hit.
    let mut g = game(db(true, |_, _| {}));
    g.until_fired();
    let key = g.db.key("fx_beam").unwrap();
    let view = g.sim.view();
    assert_eq!(rows(&g), vec![BeamRow { shooter: g.shooter, weapon: key, target: g.target, ends: view.tick - 1 + LIFE, attachment: None }], "the row carries the tick the hit is applied on (the step that makes the view of the next tick)");
    assert!(g.sim.view().beam_held(g.shooter, key, g.target));
    g.run(LIFE - 1);
    assert!(g.sim.view().beam_held(g.shooter, key, g.target), "still held on the last tick of its life");
    g.run(1);
    assert!(g.hits.len() == 1 && rows(&g).is_empty() && !g.sim.view().beam_held(g.shooter, key, g.target), "gone with its hit");
    // Lost in the middle of its life: the row goes on the tick it is lost, with no hit later.
    let mut lost = game(db(true, |_, _| {}));
    lost.until_fired();
    lost.run(LIFE / 4);
    assert_eq!(rows(&lost).len(), 1);
    lost.target_at(BEAM_BREAK_RANGE_FACTOR * RANGE + 1);
    lost.run(1);
    assert!(rows(&lost).is_empty(), "the beam is lost: it is not in the view");
    lost.run(2 * LIFE);
    assert!(lost.hits.is_empty());
    // Sorted by shooter, weapon, target and end, and none with the switch off.
    let off = {
        let mut g = game(db(false, |_, _| {}));
        g.until_fired();
        g.run(2);
        rows(&g)
    };
    assert!(off.is_empty(), "no beam is held without the switch");
}

/// Armada I reads `hullTargetHardpoints` and `criticalTargetHardpoints` but never resolves them
/// (executable, static): a hull or critical hit ends at the model root, while a system hit
/// keeps its system's node.
#[test]
fn armada_one_hull_and_critical_beams_end_at_the_target_root() {
    use super::casualty::A1Location;

    let content = |hull: Option<i32>| {
        let mut beam = WeaponDef::new("fx_beam", "phaser", WeaponKind::Beam);
        beam.range = Fixed::from_int(RANGE);
        beam.refire = RELOAD;
        beam.duration = LIFE;
        beam.damage = Fixed::from_int(20);
        let mut shooter = sta_content::UnitDef::new("fx_beamer", "craft");
        shooter.hull = Fixed::from_int(100);
        shooter.crew = Fixed::from_int(20);
        shooter.sensor = Fixed::from_int(RANGE);
        shooter.hardpoints.push(Hardpoint { weapon: DefRef::new("fx_beam"), node: "muzzle".into(), arc: None });
        shooter.hit_hardpoints.origins.push((0, vec![Vec3::from_f32([0.0, 50.0, 30.0])]));
        shooter.hit_hardpoints.resolved = true;
        let mut victim = sta_content::UnitDef::new("fx_frigate", "craft");
        victim.hull = Fixed::from_int(100);
        victim.crew = Fixed::from_int(20);
        victim.stats.hull_target_hardpoints = vec!["hull_node".into()];
        victim.stats.critical_target_hardpoints = vec!["critical_node".into()];
        victim.a1_beam_hardpoints.systems[0] = vec![Vec3::from_f32([0.0, 40.0, 20.0])];
        match hull {
            Some(share) => victim.casualty.hull_hit_percent = Some(Fixed::from_int(share)),
            None => {
                victim.casualty.system_hit_percent[0] = Fixed::from_int(100);
                victim.system_hit_points[0] = Fixed::from_int(1000);
            }
        }
        Arc::new(ContentDb::builder().profile(Profile::Sta1Classic).features(Profile::Sta1Classic.features())
            .weapon(beam).unit(shooter).unit(victim).build().unwrap())
    };
    for (hull, location, target) in [
        (Some(100), A1Location::Hull, Vec3::ZERO),
        (Some(0), A1Location::Critical, Vec3::ZERO),
        (None, A1Location::System(0), Vec3::from_f32([0.0, 40.0, 20.0])),
    ] {
        let mut g = game(content(hull));
        g.until_fired();
        let aim = g.sim.weapons.beam_aims()[0].1;
        assert_eq!(aim.location, Some(location));
        assert_eq!(aim.attachment.target, target, "{location:?}");
    }
}

/// The Fleet Operations engines keep the stock beam routine: a regular beam lands at the end of
/// its life there too.
#[test]
fn the_fleet_operations_profiles_land_a_regular_beam_at_its_end() {
    let base = db(true, |_, _| {});
    for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        // The FO reload timing and first-shot hold only move when the beam fires.
        let mut features = profile.features();
        features.weapon_shot_timing = false;
        features.start_fire_hold = false;
        let mut b = ContentDb::builder().profile(profile).features(features);
        for w in base.weapons() {
            b = b.weapon(w.clone());
        }
        for u in base.units() {
            b = b.unit(u.clone());
        }
        let mut g = game(Arc::new(b.build().unwrap()));
        let fired = g.until_fired();
        assert!(g.hits.is_empty(), "{profile:?}: no hit on the firing tick");
        g.run(LIFE);
        assert_eq!(g.hits.iter().map(|h| h.0).collect::<Vec<_>>(), [fired + LIFE], "{profile:?}");
    }
}
