//! Roots' ordnance defence against artillery rounds (`pd::fleet_ops_scan`, `specials::a2::State::artillery`): read from
//! the hooks and the executable, static. Invented names and values.

use std::sync::Arc;

use sta_content::def::GroundOrdnance;
use sta_content::{ContentDb, DefRef, Hardpoint, Lookup, MapDef, MoveStats, Profile, SelfDestructBlast, UnitDef, WeaponDef, WeaponKind};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};

use crate::command::{Command, CommandKind, Order, Target};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::view::Relation;
use crate::{Sim, SimEvent, TickOutput, WorldSource};

const FULL: i32 = 100_000;
/// Where the shells are aimed, along z; the gunship stands at the origin.
const AIM: i32 = 600;

fn n(v: i32) -> Fixed {
    Fixed::from_int(v)
}

fn at(x: i32, z: i32) -> Vec3 {
    Vec3 { x: n(x), y: Fixed::ZERO, z: n(z) }
}

fn only(name: &str) -> Lookup {
    Lookup { base: Fixed::ZERO, rows: vec![(Arc::from(name), Fixed::ONE)].into() }
}

struct Scene {
    sim: Sim,
    db: Arc<ContentDb>,
    gun: EntityId,
    screen: EntityId,
    victim: EntityId,
}

/// Seat 0's gunship (artillery, and a torpedo launcher) aims at a craft of seat 1; seat 2's screen, an ally of seat 1,
/// stands at `screen` with an ordnance defence that has `table` and waits `reload` ticks between shots.
fn scene(profile: Profile, table: Option<Lookup>, reload: u64, screen: Vec3) -> Scene {
    let mut shell = WeaponDef::new("fx_shell", "artillery", WeaponKind::Projectile);
    shell.base.targets.location = Some(true);
    shell.ordnance_name = Some("fx_round".into());
    (shell.range, shell.shot_speed, shell.refire) = (n(800), n(300), 20);
    shell.ground_ordnance = Some(GroundOrdnance {
        explosion: "blast".into(), radius: n(80), life: 180,
        blast: Some(SelfDestructBlast { damage: n(120), radius_factor: Fixed::ONE, rate: n(120), variance: Fixed::ZERO, crew_loss: Default::default(), rows: None }),
    });
    let mut torpedo = WeaponDef::new("fx_tube", "torpedo", WeaponKind::Projectile);
    torpedo.ordnance_name = Some("fx_torpedo".into());
    (torpedo.range, torpedo.shot_speed, torpedo.refire, torpedo.damage) = (n(800), n(300), 20, n(5));
    let mut net = WeaponDef::new("fx_net", "ordnancedefenseweapon", WeaponKind::PointDefence);
    net.ordnance_defence = true;
    net.valid_targets = table;
    (net.range, net.refire, net.energy_cost) = (n(150), reload, Fixed::ONE);
    let craft = |name: &str, mounts: &[&str]| {
        let mut u = UnitDef::new(name, "craft");
        u.hardpoints = mounts.iter().map(|&m| Hardpoint { weapon: DefRef::new(m), node: "hp01".into(), arc: None }).collect();
        u.movement = MoveStats::from_f32(100.0, 1.0, 1.0, 1.0, 0.2);
        (u.hull, u.sensor, u.special_energy_max) = (n(FULL), n(3000), n(5000));
        u
    };
    let db = Arc::new(ContentDb::builder().profile(profile).features(profile.features())
        .weapon(shell).weapon(torpedo).weapon(net)
        .unit(craft("fx_gunship", &["fx_shell"])).unit(craft("fx_boat", &["fx_tube"]))
        .unit(craft("fx_screen", &["fx_net"])).unit(craft("fx_dummy", &[])).build().unwrap());
    let seat = |id, team| PlayerSetup { id: PlayerId(id), team: TeamId(team), race: "fx".into(), control: Control::Human };
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 5, map: Arc::new(MapDef::empty()), content: db.clone(),
        players: vec![seat(0, 0), seat(1, 1), seat(2, 1)], options: GameOptions::default(),
    });
    let mut spawn = |name: &str, owner, pos| sim.spawn_def(db.key(name).unwrap(), PlayerId(owner), pos, (Fixed::ZERO, Fixed::ONE)).unwrap();
    let (gun, victim, screen) = (spawn("fx_gunship", 0, at(0, 0)), spawn("fx_dummy", 1, at(0, AIM)), spawn("fx_screen", 2, screen));
    Scene { sim, db, gun, screen, victim }
}

impl Scene {
    fn order(player: u8, order: Order) -> Command {
        Command { player: PlayerId(player), seq: 0, kind: CommandKind::Order(order) }
    }

    /// The first tick: the shells start and the ordnance defence goes on.
    fn start(&mut self) {
        let fire = Self::order(0, Order::AttackPoint { units: vec![self.gun], at: at(0, AIM) });
        let on = Self::order(2, Order::Special { units: vec![self.screen], slot: 0, target: Target::None });
        self.sim.step(&[fire, on]);
        assert!(self.sim.weapons.pd_on(self.screen, 0), "the ordnance defence is on");
    }

    /// Ticks of the defence's shots with the place each went to, and the shells that landed, over `ticks` ticks.
    fn run(&mut self, ticks: usize) -> (Vec<(usize, Vec3)>, usize) {
        let (mut taken, mut landed) = (Vec::new(), 0);
        for t in 0..ticks {
            let out = self.sim.step(&[]);
            taken.extend(self.taken(&out).map(|pos| (t, pos)));
            landed += out.events.iter().filter(|e| matches!(e, SimEvent::GroundImpact { .. })).count();
        }
        (taken, landed)
    }

    fn taken<'a>(&'a self, out: &'a TickOutput) -> impl Iterator<Item = Vec3> + 'a {
        out.events.iter().filter_map(|e| match e {
            SimEvent::Fired { shooter, target: Target::Point(pos), .. } if *shooter == self.screen => Some(*pos),
            _ => None,
        })
    }

    fn unhurt(&self) -> bool {
        self.sim.unit(self.victim).unwrap().hull[0] == n(FULL)
    }
}

/// A hostile round in reach is shot down where it flies, before it reaches the place it is aimed at, and neither lands nor
/// hurts anyone. Out of reach of its way it lands.
#[test]
fn roots_ordnance_defence_shoots_a_hostile_artillery_round_down_in_flight() {
    let mut s = scene(Profile::Fo4, Some(only("fx_round.odf")), 1, at(100, 300));
    s.start();
    let (taken, landed) = s.run(300);
    assert!(!taken.is_empty() && landed == 0 && s.unhurt(), "{taken:?} {landed}");
    for (_, pos) in taken {
        assert!(pos.x.abs() < n(1) && pos.z >= n(150) && pos.z <= n(175), "taken as it comes into reach: {pos:?}");
    }
    let mut s = scene(Profile::Fo4, Some(only("fx_round.odf")), 1, at(300, 300));
    s.start();
    let (taken, landed) = s.run(300);
    assert!(taken.is_empty() && landed > 0 && !s.unhurt(), "out of reach: {taken:?} {landed}");
}

/// The owner's own word on the firer decides: a round of someone it calls an ally is left alone, whatever the other
/// side says of it.
#[test]
fn an_artillery_round_of_an_ally_is_left_alone() {
    for (own, theirs, shoots) in [(Relation::Ally, Relation::Enemy, false), (Relation::Enemy, Relation::Ally, true)] {
        let mut s = scene(Profile::Fo4, None, 1, at(100, 300));
        s.sim.set_relation(PlayerId(2), PlayerId(0), own);
        s.sim.set_relation(PlayerId(0), PlayerId(2), theirs);
        s.start();
        let (taken, landed) = s.run(300);
        assert_eq!((taken.is_empty(), landed == 0), (!shoots, shoots), "{own:?} {theirs:?}");
    }
}

/// `validTargets` goes by the class of the ordnance for either kind.
#[test]
fn the_table_tells_torpedoes_from_artillery_rounds() {
    for (row, shells, torpedoes) in [("fx_round", true, false), ("fx_torpedo", false, true)] {
        let mut s = scene(Profile::Fo4, Some(only(row)), 1, at(100, 300));
        let boat = s.sim.spawn_def(s.db.key("fx_boat").unwrap(), PlayerId(0), at(60, 0), (Fixed::ZERO, Fixed::ONE)).unwrap();
        s.start();
        let mut hits = 0;
        let mut landed = 0;
        let mut taken = 0;
        let attack = Scene::order(0, Order::Attack { units: vec![boat], target: s.victim });
        let tube = s.db.key("fx_tube").unwrap();
        for t in 0..300 {
            let out = s.sim.step(if t == 0 { std::slice::from_ref(&attack) } else { &[] });
            taken += s.taken(&out).count();
            hits += out.events.iter().filter(|e| matches!(e, SimEvent::Hit { weapon, .. } if *weapon == tube)).count();
            landed += out.events.iter().filter(|e| matches!(e, SimEvent::GroundImpact { .. })).count();
        }
        assert!(taken > 0);
        assert_eq!((landed == 0, hits == 0), (shells, torpedoes), "{row}: {landed} landed, {hits} hit");
    }
}

/// After a shot the next round waits for the reload, so a slow defence lets some through.
#[test]
fn the_reload_lets_rounds_through() {
    let mut s = scene(Profile::Fo4, None, 100, at(100, 300));
    s.start();
    let (taken, landed) = s.run(400);
    assert!(taken.len() > 1 && landed > 0, "{taken:?} {landed}");
    assert!(taken.windows(2).all(|pair| pair[1].0 - pair[0].0 >= 100), "{taken:?}");
}

/// Of two rounds in reach at once the defence takes the one in the earlier cell of the search grid, the older one within a
/// cell.
#[test]
fn the_scan_goes_by_cells_and_then_by_age() {
    for (older, younger, first) in [(180, 20, 180), (250, 50, 50)] {
        let mut s = scene(Profile::Fo4, None, 100, at(150, 300));
        let mut guns = Vec::new();
        for x in [older, younger] {
            guns.push(s.sim.spawn_def(s.db.key("fx_gunship").unwrap(), PlayerId(0), at(x, 0), (Fixed::ZERO, Fixed::ONE)).unwrap());
        }
        let mut orders: Vec<Command> = guns.iter().zip([older, younger])
            .map(|(&gun, x)| Scene::order(0, Order::AttackPoint { units: vec![gun], at: at(x, AIM) })).collect();
        orders.push(Scene::order(2, Order::Special { units: vec![s.screen], slot: 0, target: Target::None }));
        s.sim.step(&orders);
        let taken = s.run(200).0;
        assert!((taken[0].1.x - n(first)).abs() < n(1), "{older} {younger}: {taken:?}");
    }
}

/// The round's way survives a save although its craft has moved on, and a load goes on as the game did.
#[test]
fn a_save_keeps_the_way_of_a_round_in_flight() {
    let mut s = scene(Profile::Fo4, Some(only("fx_round")), 1, at(100, 300));
    s.start();
    while s.sim.view().shot_rows.is_empty() {
        s.sim.step(&[]);
    }
    let away = Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(crate::command::Edit::Position(s.gun, at(-900, 0))) };
    s.sim.step(&[away]);
    s.sim.step(&[]);
    let mut loaded = Sim::from_snapshot(&s.sim.snapshot(), Some(s.db.clone())).unwrap();
    assert_eq!(loaded.view().shot_rows, s.sim.view().shot_rows);
    assert_eq!(loaded.digest(), s.sim.digest());
    let mut taken = Vec::new();
    for _ in 0..60 {
        let out = s.sim.step(&[]);
        assert_eq!(out.view.digest, loaded.step(&[]).view.digest);
        taken.extend(s.taken(&out).collect::<Vec<_>>());
    }
    assert!(taken.iter().any(|pos| pos.x.abs() < n(1)), "taken on its first line: {taken:?}");
}

/// A saved round must belong to a shell in flight.
#[test]
fn bad_artillery_rounds_are_refused() {
    let mut s = scene(Profile::Fo4, None, 1, at(100, 300));
    s.start();
    while s.sim.view().shot_rows.is_empty() {
        s.sim.step(&[]);
    }
    let sim = &mut s.sim;
    let good = sim.specials.a2.rounds().to_vec();
    let (last, now) = (sim.weapons.last_shot(), sim.clock);
    let mut check = |rounds: Vec<crate::specials::ArtilleryRound>| sim.specials.a2.restore_rounds(rounds, Some(&s.db), now, last, |_| false).is_some();
    assert!(check(good.clone()));
    let with = |edit: &dyn Fn(&mut crate::specials::ArtilleryRound)| {
        let mut rounds = good.clone();
        edit(&mut rounds[0]);
        rounds
    };
    assert!(!check(Vec::new()), "one missing");
    assert!(!check(with(&|r| r.id = 0)) && !check(with(&|r| r.id = last + 1)), "a number never given");
    assert!(!check(with(&|r| r.launched = now + 1)), "from the future");
}

/// Evolution's and the 3.x hook's ordnance defence take no artillery rounds, and their sims keep no record of them.
#[test]
fn the_other_hooks_leave_artillery_rounds_alone() {
    for profile in [Profile::FleetOps4, Profile::Fo3] {
        let mut s = scene(profile, None, 1, at(100, 300));
        s.sim.step(&[Scene::order(0, Order::AttackPoint { units: vec![s.gun], at: at(0, AIM) }),
            Scene::order(2, Order::Special { units: vec![s.screen], slot: 0, target: Target::None })]);
        let (taken, landed) = s.run(300);
        assert!(taken.is_empty() && landed > 0, "{profile:?}: {taken:?} {landed}");
        assert!(s.sim.specials.a2.rounds().is_empty() && s.sim.view().shot_rows.is_empty(), "{profile:?}");
    }
}

/// An artillery weapon asks `validTargets` for the craft it shoots at, not for an ordered place.
#[test]
fn artillery_asks_its_own_table_for_a_craft_but_not_for_a_place() {
    for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        for (class, fires) in [("fx_dummy", true), ("fx_other", false)] {
            for place in [false, true] {
                let base = scene(profile, None, 1, at(2000, 2000));
                let mut builder = ContentDb::builder().profile(profile).features(profile.features());
                for unit in base.db.units() {
                    builder = builder.unit(unit.clone());
                }
                for mut weapon in base.db.weapons().cloned() {
                    if weapon.odf == "fx_shell" {
                        weapon.valid_targets = Some(only(class));
                    }
                    builder = builder.weapon(weapon);
                }
                let db = Arc::new(builder.build().unwrap());
                let seat = |id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control: Control::Human };
                let mut sim = Sim::from_setup(&GameSetup {
                    seed: 5, map: Arc::new(MapDef::empty()), content: db.clone(), players: vec![seat(0), seat(1)], options: GameOptions::default(),
                });
                let gun = sim.spawn_def(db.key("fx_gunship").unwrap(), PlayerId(0), at(0, 0), (Fixed::ZERO, Fixed::ONE)).unwrap();
                let foe = sim.spawn_def(db.key("fx_dummy").unwrap(), PlayerId(1), at(0, 300), (Fixed::ZERO, Fixed::ONE)).unwrap();
                let order = if place { Order::AttackPoint { units: vec![gun], at: at(0, 300) } } else { Order::Attack { units: vec![gun], target: foe } };
                let command = Scene::order(0, order);
                let shots = (0..100).flat_map(|t| sim.step(if t == 0 { std::slice::from_ref(&command) } else { &[] }).events.clone())
                    .filter(|e| matches!(e, SimEvent::Fired { shooter, .. } if *shooter == gun)).count();
                assert_eq!(shots > 0, fires || place, "{profile:?} {class} place {place}");
            }
        }
    }
}
