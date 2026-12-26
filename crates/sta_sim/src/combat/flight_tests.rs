//! `ordnance_flight` (issue #1068): a torpedo's life, its capped turn while it seeks, its straight
//! flight when its target is lost, and what it keeps. Through the whole sim, on the fake content with
//! an authored torpedo (every value invented for these tests).

use std::sync::Arc;

use sta_content::{ContentDb, DefRef, Hardpoint, WeaponDef, WeaponKind};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};

use super::flight::{DEFAULT_OMEGA_TURN, SEEK_RANGE_FACTOR};
use crate::command::{Command, CommandKind, Order};
use crate::event::SimEvent;
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::view::UnitFlags;
use crate::{Sim, WorldSource};

/// The authored torpedo: speed (units per second), range, the life, and a reload longer than any
/// test runs, so exactly one torpedo is fired.
pub(crate) const SPEED: i32 = 300;
pub(crate) const RANGE: i32 = 900;
pub(crate) const LIFE_SECONDS: i32 = 4;
pub(crate) const LIFE: u64 = 4 * 30;
const RELOAD: u64 = 100_000;

pub(crate) fn v(x: i32, z: i32) -> Vec3 {
    Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::from_int(z) }
}

/// What a test sets on the authored torpedo besides the switch.
#[derive(Clone, Copy)]
pub(crate) struct Keys {
    pub life: Option<i32>,
    pub seek: Option<f64>,
    pub omega: Option<f64>,
    pub range: i32,
}

impl Default for Keys {
    fn default() -> Keys {
        Keys { life: Some(LIFE_SECONDS), seek: None, omega: None, range: RANGE }
    }
}

/// `fake::db()` with the switch as given, the authored torpedo, a shooter (`fx_torper`) that
/// carries nothing else, a target with an ordinary instant cloak (`fx_cloak_target`) and one with a
/// phase cloak (`fx_phaser`).
pub(crate) fn db(switch: bool, keys: Keys) -> Arc<ContentDb> {
    let fake = sta_content::fake::db();
    let mut features = fake.features().clone();
    features.ordnance_flight = switch;
    let mut b = ContentDb::builder().profile(fake.profile()).features(features);
    for w in fake.weapons() {
        let mut w = w.clone();
        if w.odf == "fx_torpedo" {
            w.shot_speed = Fixed::from_int(SPEED);
            w.range = Fixed::from_int(keys.range);
            w.refire = RELOAD;
            w.base.life_span = keys.life.map(Fixed::from_int);
            w.base.seek_time = keys.seek.map(Fixed::from_f64);
            w.base.omega_turn = keys.omega.map(Fixed::from_f64);
        }
        b = b.weapon(w);
    }
    for u in fake.units() {
        b = b.unit(u.clone());
    }
    let mut torper = fake.units().find(|u| u.odf == "fx_cruiser").unwrap().clone();
    torper.odf = "fx_torper".into();
    torper.hardpoints.retain(|h| h.weapon.odf == "fx_torpedo");
    assert_eq!(torper.hardpoints.len(), 1);
    let mut phaser = fake.units().find(|u| u.odf == "fx_frigate").unwrap().clone();
    phaser.odf = "fx_phaser".into();
    phaser.hardpoints = vec![Hardpoint { weapon: DefRef::new("fx_phase_cloak"), node: "hp01".into(), arc: None }];
    let phase = WeaponDef::new("fx_phase_cloak", "phasecloakdevice", WeaponKind::Beam);
    let mut cloak_target = phaser.clone();
    cloak_target.odf = "fx_cloak_target".into();
    cloak_target.hardpoints = vec![Hardpoint { weapon: DefRef::new("fx_instant_cloak"), node: "hp01".into(), arc: None }];
    let instant = WeaponDef::new("fx_instant_cloak", "cloakingdeviceimp", WeaponKind::Beam);
    Arc::new(b.weapon(phase).weapon(instant).unit(torper).unit(phaser).unit(cloak_target).build().unwrap())
}

pub(crate) struct Game {
    pub sim: Sim,
    pub db: Arc<ContentDb>,
    pub shooter: EntityId,
    pub target: EntityId,
    /// Ticks stepped so far.
    pub ticks: u64,
    /// The tick index of every `Fired` of the shooter, and of every `Hit` with its damage.
    pub fired: Vec<u64>,
    pub hits: Vec<(u64, Fixed)>,
}

/// The shooter at (2000, 2000) facing +z and `target_def` at `at`, both at rest, the attack ordered.
pub(crate) fn game_at(db: Arc<ContentDb>, target_def: &str, at: Vec3) -> Game {
    let seat = |id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control: Control::Idle };
    let setup = GameSetup { seed: 7, map: Arc::new(sta_content::MapDef::empty()), content: db.clone(), players: vec![seat(1), seat(2)], options: GameOptions::default() };
    let mut sim = Sim::from_setup(&setup);
    let shooter = sim.spawn_def(db.key("fx_torper").unwrap(), PlayerId(1), v(2000, 2000), (Fixed::ZERO, Fixed::ONE)).unwrap();
    let target = sim.spawn_def(db.key(target_def).unwrap(), PlayerId(2), at, (Fixed::ZERO, Fixed::ONE)).unwrap();
    let mut g = Game { sim, db, shooter, target, ticks: 0, fired: Vec::new(), hits: Vec::new() };
    let order = Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(Order::Attack { units: vec![shooter], target }) };
    g.step_with(&[order]);
    g
}

/// [`game_at`] with a frigate 300 units ahead.
pub(crate) fn game(db: Arc<ContentDb>) -> Game {
    game_at(db, "fx_frigate", v(2000, 2300))
}

impl Game {
    pub(crate) fn step_with(&mut self, cmds: &[Command]) {
        for e in self.sim.step(cmds).events {
            match e {
                SimEvent::Fired { shooter, .. } if shooter == self.shooter => self.fired.push(self.ticks),
                SimEvent::Hit { by, shield, hull, .. } if by == self.shooter => self.hits.push((self.ticks, shield + hull)),
                _ => {}
            }
        }
        self.ticks += 1;
    }

    pub(crate) fn run(&mut self, ticks: u64) {
        for _ in 0..ticks {
            self.step_with(&[]);
        }
    }

    /// Steps until the torpedo has fired; the tick it fired on.
    pub(crate) fn until_fired(&mut self) -> u64 {
        for _ in 0..200 {
            if let Some(t) = self.fired.first() {
                return *t;
            }
            self.step_with(&[]);
        }
        panic!("the torpedo never fired");
    }

    pub(crate) fn shots(&self) -> usize {
        self.sim.weapons.shots_in_flight()
    }

    /// The heading of the one torpedo in flight.
    pub(crate) fn heading(&self) -> (Fixed, Fixed) {
        let rows = self.sim.weapons.flights_rec();
        assert_eq!(rows.len(), 1, "one flown torpedo");
        rows[0].1.heading
    }

    /// Runs until the first hit; its tick.
    fn until_hit(&mut self) -> u64 {
        for _ in 0..400 {
            if let Some(h) = self.hits.first() {
                return h.0;
            }
            self.step_with(&[]);
        }
        panic!("no hit");
    }
}

/// The angle between two unit vectors, radians.
fn angle(a: (Fixed, Fixed), b: (Fixed, Fixed)) -> f64 {
    crate::kinematics::atan2(a.0 * b.1 - a.1 * b.0, a.0 * b.0 + a.1 * b.1).to_f32() as f64
}

const FORWARD: (Fixed, Fixed) = (Fixed::ZERO, Fixed::ONE);

#[test]
fn a_torpedo_whose_life_runs_out_before_it_arrives_vanishes_with_no_hit() {
    let mut g = game(db(true, Keys { life: Some(1), ..Keys::default() }));
    let fired = g.until_fired();
    // 1 s life: 30 ticks, 300 units a second: the target is 300 away and is reached only after the life ends
    let life = 30;
    g.run(life - 1);
    assert_eq!(g.shots(), 1, "in flight until the tick before its life ends");
    g.run(1);
    assert_eq!(g.shots(), 0, "gone on the tick the life has run out");
    g.run(2 * LIFE);
    assert!(g.hits.is_empty(), "no hit event: {:?}", g.hits);
    assert_eq!(g.fired, [fired], "one torpedo");
}

#[test]
fn with_no_launch_phase_it_homes_from_the_start_and_arrives_when_the_old_flight_would() {
    let mut on = game(db(true, Keys::default()));
    let mut off = game(db(false, Keys::default()));
    on.until_fired();
    off.until_fired();
    assert_eq!(on.until_hit(), off.until_hit(), "no seekTime: perfect homing, as before");
    assert_eq!((on.shots(), off.shots()), (0, 0));
    assert_eq!(on.hits[0].1, off.hits[0].1);
    assert!(off.sim.weapons.flights_rec().is_empty(), "the switch off keeps no flight");
}

#[test]
fn while_it_seeks_the_turn_is_capped_and_afterwards_it_points_at_the_target() {
    // the target is 300 to the side of a shooter facing +z
    let keys = Keys { seek: Some(2.0), omega: Some(0.5), ..Keys::default() };
    let mut straight = game_at(db(false, Keys::default()), "fx_frigate", v(2300, 2000));
    let mut g = game_at(db(true, keys), "fx_frigate", v(2300, 2000));
    straight.until_fired();
    g.until_fired();
    let per_tick = 0.5 / 30.0;
    let mut last = g.heading();
    assert!(angle(FORWARD, last).abs() < 0.01, "launched along the shooter's heading (INTERIM)");
    for k in 1..=60 {
        g.run(1);
        let now = g.heading();
        let turned = angle(last, now);
        assert!((turned.abs() - per_tick).abs() < 0.002, "tick {k}: turned {turned}");
        last = now;
    }
    // the seek time is over: the next tick points straight at the target
    g.run(1);
    let at = g.sim.unit(g.target).unwrap().pos;
    let shot_at_target = g.heading();
    assert!(shot_at_target.0 > Fixed::ZERO, "pointing toward the target's side: {shot_at_target:?} {at:?}");
    assert!(angle(last, shot_at_target).abs() > per_tick * 1.5, "it snaps to the target: no turn limit after the seek time");
    let (a, b) = (g.until_hit(), straight.until_hit());
    assert!(a > b + 20, "the seeking launch takes longer than homing from the start: {a} {b}");
    assert!(a < g.fired[0] + LIFE, "and arrives within its life");
}

#[test]
fn a_target_beyond_the_seek_range_is_not_steered_toward() {
    // short range: the torpedo fires at a target 100 away to the side, which then jumps beyond twice the range
    let keys = Keys { seek: Some(2.0), omega: Some(0.5), range: 150, ..Keys::default() };
    let mut g = game_at(db(true, keys), "fx_frigate", v(2100, 2000));
    g.until_fired();
    g.sim.units.get_mut(g.target).unwrap().pos = v(2000 + 100 * (SEEK_RANGE_FACTOR + 1) + 1000, 2000);
    let before = g.heading();
    g.run(10);
    assert_eq!(g.heading(), before, "flying straight on");
    g.run(LIFE);
    assert!(g.hits.is_empty());
    assert_eq!(g.shots(), 0, "until its life ends");
}

#[test]
fn a_target_that_is_gone_is_lost_and_the_torpedo_flies_straight_on_until_its_life_ends() {
    let keys = Keys { seek: Some(2.0), omega: Some(0.5), ..Keys::default() };
    let mut g = game_at(db(true, keys), "fx_frigate", v(2300, 2000));
    let fired = g.until_fired();
    g.run(10);
    let target = g.target;
    assert!(g.sim.despawn(target, None));
    g.run(1);
    let heading = g.heading();
    g.run(40);
    assert_eq!(g.heading(), heading, "straight on");
    assert_eq!(g.shots(), 1);
    g.run(LIFE - 51 - 1);
    assert_eq!(g.shots(), 1, "still in the air on the tick before its life ends");
    g.run(1);
    assert_eq!(g.shots(), 0);
    assert!(g.hits.is_empty(), "no hit, no event: {:?} (fired {fired})", g.hits);
}

#[test]
fn a_target_that_cloaks_is_kept_and_hit() {
    let mut g = game_at(db(true, Keys::default()), "fx_cloak_target", v(2000, 2300));
    g.until_fired();
    g.run(3);
    let target = g.target;
    g.step_with(&[Command { player: PlayerId(2), seq: 0, kind: CommandKind::Order(Order::Cloak { units: vec![target], on: true }) }]);
    assert_eq!(g.sim.specials.cloak_state(target), Some(crate::specials::CloakState::Cloaked), "fully cloaked at once");
    let target = g.sim.unit(g.target).unwrap().clone();
    assert!(!g.sim.specials.phased(&g.db, &target), "an ordinary cloak does not phase");
    assert!(g.until_hit() > g.fired[0]);
    assert_eq!(g.hits.len(), 1);
}

#[test]
fn a_target_that_starts_to_die_is_still_followed_and_hit() {
    let mut g = game(db(true, Keys::default()));
    g.until_fired();
    g.run(3);
    let dying = g.sim.units.get_mut(g.target).unwrap();
    dying.flags = UnitFlags(dying.flags.0 | UnitFlags::DYING.0);
    dying.hull[0] = Fixed::ZERO;
    g.until_hit();
    assert_eq!(g.hits.len(), 1);
}

#[test]
fn a_phased_target_is_lost() {
    let mut g = game_at(db(true, Keys::default()), "fx_phaser", v(2000, 2300));
    g.until_fired();
    g.run(2);
    let target = g.target;
    g.step_with(&[Command { player: PlayerId(2), seq: 0, kind: CommandKind::Order(Order::Cloak { units: vec![target], on: true }) }]);
    let t = g.sim.unit(g.target).unwrap().clone();
    assert!(g.sim.specials.phased(&g.db, &t));
    g.run(LIFE);
    assert!(g.hits.is_empty(), "{:?}", g.hits);
    assert_eq!(g.shots(), 0);
}

#[test]
fn a_torpedo_with_no_life_flies_as_without_the_switch() {
    let mut g = game(db(true, Keys { life: None, ..Keys::default() }));
    g.until_fired();
    assert_eq!(g.shots(), 1);
    assert!(g.sim.weapons.flights_rec().is_empty(), "no lifeSpan: no flight");
    g.until_hit();
}

fn stock_torpedo(profile: sta_content::Profile, seek: f64, target: Vec3) -> Game {
    stock_torpedo_with(profile, seek, target, None)
}

/// [`stock_torpedo`] with an authored `lifeSpan` in seconds.
fn stock_torpedo_with(profile: sta_content::Profile, seek: f64, target: Vec3, life: Option<f64>) -> Game {
    let mut torpedo = WeaponDef::new("test_torpedo", "photontorpedo", WeaponKind::Projectile);
    torpedo.shot_speed = Fixed::from_int(300);
    torpedo.range = Fixed::from_int(900);
    torpedo.damage = Fixed::from_int(50);
    torpedo.refire = RELOAD;
    torpedo.base.seek_time = Some(Fixed::from_f64(seek));
    torpedo.base.life_span = life.map(Fixed::from_f64);
    let mut ship = sta_content::UnitDef::new("fx_torper", "craft");
    ship.hull = Fixed::from_int(500);
    ship.sensor = Fixed::from_int(1500);
    let mut defender = ship.clone();
    defender.odf = "test_target".into();
    ship.hardpoints.push(Hardpoint { weapon: DefRef::new("test_torpedo"), node: "root".into(), arc: None });
    let mut features = profile.features();
    features.weapon_shot_timing = false;
    features.start_fire_hold = false;
    let db = ContentDb::builder().profile(profile).features(features)
        .weapon(torpedo).unit(ship).unit(defender).build().unwrap();
    game_at(Arc::new(db), "test_target", target)
}

#[test]
fn stock_torpedoes_bank_and_keep_the_seek_window_when_life_is_omitted() {
    use sta_content::Profile;
    // The FO engines keep the stock missile routine, so they bank and take the default life too.
    for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let target = Vec3::from_f32([2000.0, 20.0, 2030.0]);
        let mut g = stock_torpedo(profile, 0.3, target);
        g.until_fired();
        g.run(5);
        let first = g.sim.view().shot_rows[0];
        assert!(first.pos.y > Fixed::ZERO && first.heading_y > Fixed::ZERO, "{profile:?} {first:?}");
        assert!(g.hits.is_empty(), "{profile:?} still seeking");
        let mut restored = Sim::from_snapshot(&g.sim.snapshot(), Some(g.db.clone())).unwrap();
        assert_eq!(restored.view().shot_rows[0], first);
        g.run(20);
        for _ in 0..20 {
            restored.step(&[]);
        }
        assert_eq!(g.sim.digest(), restored.digest());
        assert_eq!(g.hits.len(), 1, "{profile:?} {:?}", g.hits);
    }
}

#[test]
fn stock_torpedo_drops_hidden_nebula_target_without_reacquiring_it() {
    use crate::command::Edit;
    use sta_content::Profile;
    for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let mut g = stock_torpedo(profile, 0.0, v(2000, 2400));
        g.until_fired();
        let hide = Command { player: PlayerId::SCRIPT, seq: 1, kind: CommandKind::Edit(Edit::Hidden(g.target, true)) };
        g.step_with(&[hide]);
        assert_eq!(g.sim.view().shot_rows[0].target, g.target, "drawing visibility preserves the lock");
        let mut weapons = g.sim.weapons.clone();
        weapons.set_hidden(vec![g.target]);
        let mut events = Vec::new();
        weapons.step(g.sim.clock, &g.sim.units, &g.db, &[(PlayerId(1), TeamId(1)), (PlayerId(2), TeamId(2))], &mut events);
        assert_eq!(weapons.shot_rows()[0].target, EntityId::NONE);
        weapons.set_hidden(Vec::new());
        weapons.step(g.sim.clock + 1, &g.sim.units, &g.db, &[(PlayerId(1), TeamId(1)), (PlayerId(2), TeamId(2))], &mut events);
        assert_eq!(weapons.shot_rows()[0].target, EntityId::NONE);
    }
}

#[test]
fn installed_stock_torpedo_leaves_the_authored_muzzle_and_climbs() {
    use sta_content::Profile;
    for (variable, profile) in [("STA64_TEST_A1_INSTALL", Profile::Sta1Classic), ("STA64_TEST_A2_STOCK_INSTALL", Profile::Sta2Classic)] {
        let Ok(root) = std::env::var(variable) else { continue };
        let vfs = sta_vfs::Vfs::mount_install(std::path::Path::new(&root), None).unwrap();
        let (index, _) = sta_content::OdfIndex::build(&vfs);
        let (db, _) = ContentDb::load(&vfs, &index).unwrap();
        assert_eq!(db.profile(), profile);
        let db = Arc::new(db);
        let (ship, weapon, mount, offset) = ["fcruise1", "fbattle", "fcruise2"].into_iter()
            .filter_map(|name| db.key(name).and_then(|id| db.unit(id)))
            .find_map(|d| d.torpedo_origins.iter().find_map(|&(mount, at)| {
                let weapon = db.weapon(d.hardpoints[mount].weapon.key)?;
                (weapon.range >= Fixed::from_int(250) && weapon.shot_speed > Fixed::ZERO).then_some((d, weapon, mount, at))
            })).expect("stock Federation ship with a resolved torpedo muzzle");
        let seat = |id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: ship.race.clone(), control: Control::Idle };
        let mut sim = Sim::from_setup(&GameSetup { seed: 7, map: Arc::new(sta_content::MapDef::empty()),
            content: db.clone(), players: vec![seat(1), seat(2)], options: GameOptions::default() });
        let ahead = (Fixed::ZERO, Fixed::ONE);
        let shooter = sim.spawn_def(ship.key, PlayerId(1), v(2000, 2000), ahead).unwrap();
        let target = sim.spawn_def(ship.key, PlayerId(2), Vec3 {
            y: Fixed::from_int(80), z: Fixed::from_int(2000) + weapon.range / Fixed::from_int(2), ..v(2000, 2000)
        }, ahead).unwrap();
        let order = Command { player: PlayerId(1), seq: 1, kind: CommandKind::Order(Order::Attack { units: vec![shooter], target }) };
        let first = (0..720).find_map(|tick| {
            let out = sim.step(if tick == 0 { std::slice::from_ref(&order) } else { &[] });
            let shot = out.view.shot_rows.iter().find(|s| s.shooter == shooter && s.target == target && s.weapon == weapon.key)?;
            let craft = out.view.unit(shooter).unwrap();
            let muzzle = if profile.is_armada2() {
                // The usable node of the weapon nearest the target's centre (`combat::fire_node`); no planet is in the way.
                let at = out.view.unit(target).unwrap().pos;
                let nodes = ship.hit_hardpoints.firing_nodes(mount, ship.hardpoints.len());
                assert!(nodes.contains(&offset), "the mount's own node, read separately, is one of its firing nodes");
                nodes.iter()
                    .map(|&node| crate::combat::fire_node::on_unit(sim.units.get(shooter).unwrap(), node))
                    .min_by_key(|&node| crate::combat::fire_node::distance_sq(node, at))
                    .expect("the torpedo has a firing node")
            } else {
                let offset_world = crate::group::rotate_offset(offset, craft.heading);
                Vec3 { x: craft.pos.x + offset_world.x, y: craft.pos.y + offset_world.y, z: craft.pos.z + offset_world.z }
            };
            assert_eq!(shot.pos, muzzle, "{profile:?} {}", weapon.odf);
            assert!(shot.heading_y > Fixed::ZERO);
            Some(shot.id)
        }).expect("installed torpedo fired");
        let mut restored = Sim::from_snapshot(&sim.snapshot(), Some(db.clone())).unwrap();
        assert!((0..240).any(|_| {
            let out = sim.step(&[]);
            assert_eq!(out.view.digest, restored.step(&[]).view.digest);
            out.events.iter().any(|e| matches!(e, SimEvent::Hit { target: on, by, weapon: w, .. }
                if *on == target && *by == shooter && *w == weapon.key))
        }), "{profile:?} {} torpedo {first} never hit", weapon.odf);
        eprintln!("{profile:?} {} fired {} from its SOD muzzle", ship.odf, weapon.odf);
    }
}

#[test]
fn the_turn_rate_defaults_to_a_named_constant_and_the_switch_digests_only_the_keys_it_reads() {
    // the keys enter the content hash for a torpedo under the switch only
    let hash = |switch: bool, keys: Keys| db(switch, keys).hash();
    let other = Keys { omega: Some(1.5), ..Keys::default() };
    assert_ne!(hash(true, Keys::default()), hash(true, other));
    assert_eq!(hash(false, Keys::default()), hash(false, other), "off: the keys are not read");
    assert_eq!(DEFAULT_OMEGA_TURN, Fixed::ONE);
}

#[test]
fn a_snapshot_in_flight_loads_to_the_same_game() {
    let keys = Keys { seek: Some(2.0), omega: Some(0.5), ..Keys::default() };
    let mut g = game_at(db(true, keys), "fx_frigate", v(2300, 2000));
    g.until_fired();
    g.run(20);
    let bytes = g.sim.snapshot();
    let mut back = Sim::from_snapshot(&bytes, g.sim.content.clone()).unwrap();
    assert_eq!(back.snapshot(), bytes, "save, load, save");
    assert_eq!(back.digest(), g.sim.digest());
    assert_eq!(back.weapons.flights_rec(), g.sim.weapons.flights_rec());
    for _ in 0..120 {
        back.step(&[]);
        g.sim.step(&[]);
        assert_eq!(back.digest(), g.sim.digest());
    }
}

fn as_previous_format(bytes: &[u8]) -> Vec<u8> {
    use crate::snapshot::{PRE_FLIGHT_FORMAT, chain};
    chain::legacy(bytes, chain::FLIGHTS, PRE_FLIGHT_FORMAT)
}

#[test]
fn a_snapshot_from_before_the_flights_gives_a_torpedo_in_flight_its_heading_at_the_target_and_a_life_from_the_load() {
    let keys = Keys { seek: Some(2.0), omega: Some(0.5), ..Keys::default() };
    let mut g = game_at(db(true, keys), "fx_frigate", v(2300, 2000));
    g.until_fired();
    g.run(20);
    let rows = g.sim.weapons.flights_rec();
    assert_eq!(rows.len(), 1);
    let old = as_previous_format(&g.sim.snapshot());
    let mut back = Sim::from_snapshot(&old, g.sim.content.clone()).expect("the previous format loads");
    let loaded = back.weapons.flights_rec();
    assert_eq!(loaded.len(), 1, "the torpedo in flight has a flight");
    let (id, f) = loaded[0];
    assert_eq!(id, rows[0].0);
    // the shot has flown on ahead of the shooter and its target is behind it, to the side
    assert!(f.heading.0 > Fixed::ZERO && f.heading.1 < Fixed::ZERO, "toward its target: {:?}", f.heading);
    let len = (f.heading.0 * f.heading.0 + f.heading.1 * f.heading.1).sqrt();
    assert!((len.to_f32() - 1.0).abs() < 0.001, "a direction");
    assert!(f.ends > g.sim.tick, "a life counted from the load");
    assert_eq!(f.ends, back.tick + LIFE, "the full life from the load");
    // and it goes on to hit
    let mut hit = false;
    for _ in 0..LIFE {
        hit |= back.step(&[]).events.iter().any(|e| matches!(e, SimEvent::Hit { by, .. } if *by == g.shooter));
    }
    assert!(hit);
    // a game without the switch has nothing to give
    let mut off = game_at(db(false, keys), "fx_frigate", v(2300, 2000));
    off.until_fired();
    off.run(5);
    assert_eq!(off.shots(), 1);
    let old = as_previous_format(&off.sim.snapshot());
    let back = Sim::from_snapshot(&old, off.sim.content.clone()).unwrap();
    assert!(back.weapons.flights_rec().is_empty());
    assert_eq!(back.digest(), off.sim.digest());
}

#[test]
fn a_malformed_flights_record_is_refused() {
    let keys = Keys { seek: Some(2.0), omega: Some(0.5), ..Keys::default() };
    let mut g = game_at(db(true, keys), "fx_frigate", v(2300, 2000));
    g.until_fired();
    let bytes = g.sim.snapshot();
    let rows = g.sim.weapons.flights_rec();
    let good = rows[0];
    let with = |rows: Vec<(u32, super::flight::Flight)>| {
        use crate::snapshot::chain;
        let forged = chain::with(&bytes, chain::FLIGHTS, postcard::to_allocvec(&(1u8, rows)).unwrap());
        Sim::from_snapshot(&forged, g.sim.content.clone()).map(|_| ())
    };
    assert!(with(vec![good]).is_ok());
    assert!(with(vec![(good.0 + 1, good.1)]).is_err(), "no such shot");
    assert!(with(vec![good, good]).is_err(), "ids must ascend");
    let mut still = good.1;
    still.heading = (Fixed::ZERO, Fixed::ZERO);
    assert!(with(vec![(good.0, still)]).is_err(), "a heading is a direction");
    let mut long = good.1;
    long.heading = (Fixed::from_int(3), Fixed::ZERO);
    assert!(with(vec![(good.0, long)]).is_err(), "a long heading would multiply the step");
    let mut near = good.1;
    near.heading = (Fixed::from_f64(0.9997), Fixed::ZERO);
    assert!(with(vec![(good.0, near)]).is_ok(), "within the tolerance a direction");
    let tick = g.sim.tick;
    let mut late = good.1;
    late.ends = tick + LIFE + 1;
    assert!(with(vec![(good.0, late)]).is_err(), "beyond a life from now: a torpedo that would never die");
    late.ends = u64::MAX;
    assert!(with(vec![(good.0, late)]).is_err());
    let mut early = good.1;
    early.ends = tick - 1;
    assert!(with(vec![(good.0, early)]).is_err(), "its life has run out already");
    // the latest and the earliest that a live game can have made load, and stepping on does not underflow
    for ends in [tick, tick + LIFE] {
        let mut edge = good.1;
        edge.ends = ends;
        assert!(with(vec![(good.0, edge)]).is_ok(), "{ends}");
    }
    assert!(with(Vec::new()).is_ok(), "a shot may have none: it homes as without the switch");
    // a row for a shot whose weapon does not fly this way (the switch is off for it)
    let mut off = game_at(db(false, keys), "fx_frigate", v(2300, 2000));
    off.until_fired();
    let bytes = off.sim.snapshot();
    let record = postcard::to_allocvec(&(1u8, Vec::<(u32, super::flight::Flight)>::new())).unwrap();
    let idle = crate::snapshot::idle_seats_tail(&bytes);
    let mut forged = bytes[..bytes.len() - record.len() - 9 - idle].to_vec();
    forged.extend(postcard::to_allocvec(&(1u8, vec![good])).unwrap());
    forged.extend_from_slice(&[2, 0, 0, 1, 0, 1, 0, 0, 0]);
    forged.extend_from_slice(&bytes[bytes.len() - idle..]);
    assert!(Sim::from_snapshot(&forged, off.sim.content.clone()).is_err());
}

#[test]
fn the_view_lists_a_flown_shot_with_its_place_and_heading_until_it_hits_and_not_without_the_switch() {
    let keys = Keys { seek: Some(2.0), omega: Some(0.5), ..Keys::default() };
    let mut g = game_at(db(true, keys), "fx_frigate", v(2300, 2000));
    g.until_fired();
    g.run(5);
    let view = g.sim.view();
    assert_eq!(view.shot_rows.len(), 1);
    let (row, flight) = (view.shot_rows[0], g.sim.weapons.flights_rec()[0]);
    assert_eq!((row.id, row.shooter, row.target, row.heading), (flight.0, g.shooter, g.target, flight.1.heading));
    assert!(view.shot_row(row.id).is_some() && view.shot_row(row.id + 1).is_none());
    assert!(row.pos.z > Fixed::from_int(2000), "it has flown ahead of its shooter");
    g.until_hit();
    g.run(1);
    assert!(g.sim.view().shot_rows.is_empty(), "no row once it has hit");
    // the switch off: the shot has no flight and no row
    let mut off = game_at(db(false, keys), "fx_frigate", v(2300, 2000));
    off.until_fired();
    off.run(5);
    assert_eq!(off.shots(), 1);
    assert!(off.sim.view().shot_rows.is_empty());
}

/// The Fleet Operations engines keep the stock missile routine: a torpedo with an authored life
/// flies under the stock flight there too.
#[test]
fn the_fleet_operations_profiles_fly_a_torpedo_with_a_life() {
    use sta_content::Profile;
    for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let mut g = stock_torpedo_with(profile, 0.3, v(2000, 2400), Some(4.0));
        g.until_fired();
        assert!(!g.sim.weapons.flights_rec().is_empty(), "{profile:?}: the shot has a flight");
    }
}

/// A shooter with one torpedo of ordnance class `class` (no launch phase, a four-second life) and
/// a shielded target 400 units ahead whose fitted shield ellipsoid sits 10 units forward of its
/// centre with radii of 60 (and `shieldScale` = `scale` in its ODF when given). Every value is
/// invented for these tests.
fn shielded_torpedo(profile: sta_content::Profile, class: &str, scale: Option<f64>) -> Game {
    let mut torpedo = WeaponDef::new("test_torpedo", class, WeaponKind::Projectile);
    torpedo.shot_speed = Fixed::from_int(300);
    torpedo.range = Fixed::from_int(900);
    torpedo.damage = Fixed::from_int(50);
    torpedo.refire = RELOAD;
    torpedo.base.life_span = Some(Fixed::from_int(4));
    let mut ship = sta_content::UnitDef::new("fx_torper", "craft");
    ship.hull = Fixed::from_int(500);
    ship.sensor = Fixed::from_int(1500);
    let mut defender = ship.clone();
    defender.odf = "test_target".into();
    defender.shields.max = Fixed::from_int(400);
    defender.shield_geometry = Some(sta_content::def::ShieldGeometry {
        centre: Vec3 { z: Fixed::from_int(10), ..Vec3::ZERO },
        axes: Vec3 { x: Fixed::from_int(60), y: Fixed::from_int(60), z: Fixed::from_int(60) },
    });
    if let Some(scale) = scale {
        defender.stats.shield_scale = Some(Fixed::from_f64(scale));
    }
    ship.hardpoints.push(Hardpoint { weapon: DefRef::new("test_torpedo"), node: "root".into(), arc: None });
    let mut features = profile.features();
    features.weapon_shot_timing = false;
    features.start_fire_hold = false;
    let db = ContentDb::builder().profile(profile).features(features)
        .weapon(torpedo).unit(ship).unit(defender).build().unwrap();
    game_at(Arc::new(db), "test_target", v(2000, 2400))
}

/// Where the torpedo of `g` strikes, along the line of flight (the shooter faces +z).
fn strike_z(g: &mut Game) -> f64 {
    for _ in 0..200 {
        for e in g.sim.step(&[]).events {
            if let SimEvent::Hit { by, at, .. } = e && by == g.shooter {
                assert_eq!((at.x, at.y), (Fixed::from_int(2000), Fixed::ZERO), "{at:?}");
                return f64::from(at.z.to_f32());
            }
        }
    }
    panic!("no hit");
}

/// The Fleet Operations hooks build their own torpedo class on the engine's missile routine: under
/// the Fleet Operations profiles a `unitorpedo` shot flies the stock flight (its life, the 3D
/// launch); stock Armada II has no such class and Native keeps its own rule.
#[test]
fn fleet_operations_uni_torpedo_flies_the_stock_missile_flight() {
    use sta_content::Profile;
    for (profile, flown) in [
        (Profile::Fo3, true),
        (Profile::FleetOps4, true),
        (Profile::Fo4, true),
        (Profile::Sta2Classic, false),
        (Profile::Native, false),
    ] {
        let mut g = shielded_torpedo(profile, "unitorpedo", None);
        g.until_fired();
        let rows = g.sim.weapons.flights_rec();
        assert_eq!(!rows.is_empty(), flown, "{profile:?}: flown");
        if flown {
            // The life is counted from the launch.
            assert!(rows[0].1.ends > g.sim.clock && rows[0].1.ends <= g.sim.clock + 4 * 30, "{profile:?} {rows:?}");
        }
    }
}

/// The Armada II engine's plain missile class runs its torpedoes' missile routine: in every Armada II
/// game a `missile` shot flies the stock flight and detonates on the fitted shield ellipsoid; Armada I
/// (not established) and Native keep it a plain homing shot.
#[test]
fn armada2_missile_class_flies_the_stock_flight_and_meets_the_shield() {
    use sta_content::Profile;
    for profile in Profile::ALL {
        let flown = profile.is_armada2();
        let mut g = shielded_torpedo(profile, "missile", None);
        g.until_fired();
        let rows = g.sim.weapons.flights_rec();
        assert_eq!(!rows.is_empty(), flown, "{profile:?}: flown");
        if flown {
            assert!(rows[0].1.ends > g.sim.clock && rows[0].1.ends <= g.sim.clock + 4 * 30, "{profile:?} {rows:?}");
            let z = strike_z(&mut g);
            assert!((z - (2400.0 + 10.0 - 60.0)).abs() < 0.01, "{profile:?}: struck at {z}");
        }
    }
}

/// Every Armada II game's torpedo strikes the fitted shield ellipsoid on its way in, not the aim
/// point: the Fleet Operations hooks leave the engine's shot-to-shield test alone.
#[test]
fn fo_torpedo_detonates_on_the_shield_ellipsoid() {
    use sta_content::Profile;
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        for class in ["photontorpedo", "unitorpedo"] {
            if class == "unitorpedo" && !profile.has_fo_hook() {
                continue;
            }
            let mut g = shielded_torpedo(profile, class, None);
            g.until_fired();
            let z = strike_z(&mut g);
            // The near pole of the fitted ellipsoid: 10 forward, radius 60.
            assert!((z - (2400.0 + 10.0 - 60.0)).abs() < 0.01, "{profile:?} {class}: struck at {z}");
        }
    }
}

/// Whether the shield ellipsoid stops the torpedo of `g` when `strip` runs on the target before every step.
fn shield_stops(g: &mut Game, strip: impl Fn(&mut crate::world::Entity)) -> bool {
    g.until_fired();
    for _ in 0..200 {
        strip(g.sim.units.get_mut(g.target).unwrap());
        let struck = g.sim.step(&[]).events.iter().find_map(|e| match e {
            SimEvent::Hit { by, at, .. } if *by == g.shooter => Some(f64::from(at.z.to_f32())),
            _ => None,
        });
        if let Some(z) = struck {
            // The near pole of the ellipsoid lies at 2350, the craft's centre at 2400.
            return z < 2360.0;
        }
    }
    panic!("no hit");
}

/// With its shield points gone a craft's shield no longer stops a torpedo. Armada I asks its one health pool
/// instead of them.
#[test]
fn a_torpedo_passes_a_shield_without_points_except_in_armada_one() {
    use sta_content::Profile;
    for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let mut g = shielded_torpedo(profile, "photontorpedo", None);
        let stopped = shield_stops(&mut g, |t| t.shields.now.fill(Fixed::ZERO));
        assert_eq!(stopped, profile == Profile::Sta1Classic, "{profile:?}");
    }
}

/// An Armada I derelict lives on with its health pool at zero, and its shield stops no torpedo.
#[test]
fn a_torpedo_passes_the_shield_of_an_armada_one_derelict() {
    let mut g = shielded_torpedo(sta_content::Profile::Sta1Classic, "photontorpedo", None);
    g.until_fired();
    g.sim.subsystems.edit(g.target, |r| r.derelict = true);
    assert!(!shield_stops(&mut g, crate::combat::casualty::a1_empty_health));
}

/// Roots scales the ellipsoid its shots meet by the craft's `shieldScale`: the test ellipsoid has
/// radii and centre times the key, and the contact is placed at that point of the scaled radii about
/// the fitted centre. No other game reads the key; zero or negative counts as absent.
#[test]
fn roots_shield_scale_widens_the_contact() {
    use sta_content::Profile;
    for class in ["photontorpedo", "unitorpedo"] {
        let mut g = shielded_torpedo(Profile::Fo4, class, Some(1.5));
        g.until_fired();
        let z = strike_z(&mut g);
        assert!((z - (2400.0 + 10.0 - 1.5 * 60.0)).abs() < 0.01, "{class}: struck at {z}");
        for absent in [0.0, -2.0] {
            let mut g = shielded_torpedo(Profile::Fo4, class, Some(absent));
            g.until_fired();
            let z = strike_z(&mut g);
            assert!((z - 2350.0).abs() < 0.01, "{class} shieldScale {absent}: struck at {z}");
        }
    }
}

#[test]
fn fo3_ignores_shield_scale() {
    use sta_content::Profile;
    for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Sta2Classic] {
        let mut g = shielded_torpedo(profile, "photontorpedo", Some(1.5));
        g.until_fired();
        let z = strike_z(&mut g);
        assert!((z - 2350.0).abs() < 0.01, "{profile:?}: struck at {z}");
    }
}

/// The content hash carries `shieldScale` where the contact reads it (Roots) and nowhere else.
#[test]
fn the_content_hash_carries_shield_scale_under_roots_only() {
    use sta_content::Profile;
    let hash = |profile, scale| shielded_torpedo(profile, "photontorpedo", scale).db.hash();
    assert_ne!(hash(Profile::Fo4, Some(1.5)), hash(Profile::Fo4, Some(1.25)));
    assert_eq!(hash(Profile::Fo4, Some(0.0)), hash(Profile::Fo4, None), "zero counts as absent");
    assert_eq!(hash(Profile::Fo3, Some(1.5)), hash(Profile::Fo3, Some(1.25)));
}
