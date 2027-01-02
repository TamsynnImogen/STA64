//! SIM-34 (point-defence energy and rate) and SIM-35 (initial reload, shot
//! jitter, special orders while reloading). Implements D5, D9.
//!
//! Evidence grades: PD energy drain and switch-off, the stock "no rate limit"
//! and the Roots debt timer are measured; Roots switch-on needs energy >=
//! cost and the FO `ordnancedefenseweapon` timer are read from the engine's
//! code only (not measured); the initial-reload rule is measured on a special
//! launcher only. TOOL-16 parity scenes are not covered (TOOL-16 is not
//! merged).
use std::sync::Arc;

use sta_content::{ContentDb, Features, UnitDef, WeaponDef};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};

use crate::command::{Command, CommandKind, Edit, Order};
use crate::event::{SimEvent, Target};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, WorldSource};

fn v(x: i32, z: i32) -> Vec3 {
    Vec3 {
        x: Fixed::from_int(x),
        y: Fixed::ZERO,
        z: Fixed::from_int(z),
    }
}

const AHEAD: (Fixed, Fixed) = (Fixed::ZERO, Fixed::ONE);

/// The fake content with `features`, `units` and `weapons` edited by `edit`.
fn content(
    features: impl FnOnce(&mut Features),
    edit: impl FnOnce(&mut Vec<UnitDef>, &mut Vec<WeaponDef>),
) -> ContentDb {
    let fake = sta_content::fake::db();
    let mut f = fake.features().clone();
    features(&mut f);
    let mut units: Vec<UnitDef> = fake.units().cloned().collect();
    let mut weapons: Vec<WeaponDef> = fake.weapons().cloned().collect();
    edit(&mut units, &mut weapons);
    let mut b = ContentDb::builder().profile(fake.profile()).features(f);
    for w in weapons {
        b = b.weapon(w);
    }
    for u in units {
        b = b.unit(u);
    }
    b.build().unwrap()
}

fn seat(id: u8) -> PlayerSetup {
    PlayerSetup {
        id: PlayerId(id),
        team: TeamId(id),
        race: "fx".into(),
        control: Control::Idle,
    }
}

fn cmd(player: PlayerId, kind: CommandKind) -> Command {
    Command {
        player,
        seq: 0,
        kind,
    }
}

#[test]
fn a2fo_ordinary_weapons_check_the_current_owner_for_each_trigger() {
    use sta_content::{DefRef, Hardpoint, Profile, Rules, TechTree, WeaponKind};

    let (tech, warnings) = TechTree::parse("tech1.tt", "locked.odf 1 research.odf\nwithheld.odf -1\nresearch.odf 0\n");
    assert!(warnings.is_empty(), "{warnings:?}");
    let mut gunboat = UnitDef::new("gunboat", "craft");
    gunboat.hardpoints = ["free", "locked", "withheld"].into_iter().map(|weapon| Hardpoint {
        weapon: DefRef::new(weapon), node: "hp01".into(), arc: None,
    }).collect();
    gunboat.hull = Fixed::from_int(1000);
    gunboat.sensor = Fixed::from_int(500);
    let mut target = UnitDef::new("target", "craft");
    target.hull = Fixed::from_int(1000);
    let mut research = UnitDef::new("research", "research");
    research.hull = Fixed::from_int(1000);
    let mut builder = ContentDb::builder().profile(Profile::Fo4).features(Features::default());
    for name in ["free", "locked", "withheld"] {
        let mut weapon = WeaponDef::new(name, "cannon", WeaponKind::Beam);
        weapon.range = Fixed::from_int(400);
        weapon.damage = Fixed::ONE;
        weapon.refire = 2;
        builder = builder.weapon(weapon);
    }
    let base = builder.unit(gunboat).unit(target).unit(research).build().unwrap().with_tech_tree(tech);
    let legacy = Arc::new(base.clone());
    let content = Arc::new(base.with_rules(Rules::default().with_normal_weapon_tech(true)));
    let setup = GameSetup {
        seed: 8,
        map: Arc::new(sta_content::MapDef::empty()),
        content: content.clone(),
        players: vec![seat(1), seat(2)],
        options: GameOptions::default(),
    };
    let mut sim = Sim::from_setup(&setup);
    let add = |sim: &mut Sim, unit, player, at| sim.spawn_def(content.key(unit).unwrap(), PlayerId(player), at, AHEAD).unwrap();
    let ship = add(&mut sim, "gunboat", 1, v(0, 0));
    add(&mut sim, "target", 2, v(0, 120));
    add(&mut sim, "target", 1, v(0, 220));
    let shots = |sim: &mut Sim| {
        (0..8).flat_map(|_| sim.step(&[]).events).filter_map(|e| match e {
            SimEvent::Fired { shooter, weapon, .. } if shooter == ship => content.name(weapon),
            _ => None,
        }).collect::<std::collections::BTreeSet<_>>()
    };
    assert_eq!(shots(&mut sim), ["free"].into_iter().collect());
    let mut old_game = Sim::from_setup(&GameSetup { content: legacy, ..setup.clone() });
    add(&mut old_game, "gunboat", 1, v(0, 0));
    add(&mut old_game, "target", 2, v(0, 120));
    let mut old_game = Sim::from_snapshot(&old_game.snapshot(), Some(content.clone())).unwrap();
    assert_eq!(shots(&mut old_game), ["free", "locked", "withheld"].into_iter().collect());
    add(&mut sim, "research", 1, v(1000, 1000));
    assert_eq!(shots(&mut sim), ["free", "locked"].into_iter().collect());
    assert!(sim.transfer_owner(PlayerId::SCRIPT, ship, PlayerId(2)));
    assert_eq!(shots(&mut sim), ["free"].into_iter().collect());
}

// ---------------------------------------------------------------- SIM-34

/// `pd_energy` (and the Roots debt timer, and the FO class) on; the station's
/// PD costs 40/s from a pool of 500 refilling 10/s.
fn pd_db(debt: bool, fo_class: bool) -> ContentDb {
    content(
        |f| {
            f.pd_energy = true;
            f.pd_debt_timer = debt;
        },
        |units, weapons| {
            for w in weapons.iter_mut().filter(|w| w.odf == "fx_pd") {
                w.energy_cost = Fixed::from_int(40);
                w.ordnance_defence = fo_class;
            }
            for u in units.iter_mut().filter(|u| u.odf == "fx_station") {
                // `maxSpecialEnergy = 500`, `specialEnergyRate = 10`, as the loader types them.
                u.special_energy_max = Fixed::from_int(500);
                u.special_energy_rate = Fixed::from_int(10);
            }
        },
    )
}

/// `boats` torpedo cruisers of player 1 and the PD station of player 2
/// 800 away, as in `pd_tests`.
fn pd_scene(db: ContentDb, boats: usize) -> (Sim, Vec<EntityId>, EntityId) {
    let (cruiser, station) = (db.key("fx_cruiser").unwrap(), db.key("fx_station").unwrap());
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 7,
        map: Arc::new(sta_content::MapDef::empty()),
        content: Arc::new(db),
        players: vec![seat(1), seat(2)],
        options: GameOptions::default(),
    });
    let ids = (0..boats)
        .map(|_| sim.spawn_def(cruiser, PlayerId(1), v(2000, 2000), AHEAD).unwrap())
        .collect();
    let st = sim.spawn_def(station, PlayerId(2), v(2000, 2800), AHEAD).unwrap();
    (sim, ids, st)
}

fn toggle_pd(st: EntityId) -> Command {
    cmd(
        PlayerId(2),
        CommandKind::Order(Order::Special {
            units: vec![st],
            slot: 0,
            target: Target::Point(v(0, 0)),
        }),
    )
}

#[test]
fn fleet_ops_intercepts_only_listed_ordnance_and_scans_past_the_first_hit() {
    use sta_content::{Lookup, Profile};

    let fixture = pd_db(false, true);
    let profile = Profile::FleetOps4;
    let mut builder = ContentDb::builder().profile(profile).features(profile.features());
    for unit in fixture.units() {
        builder = builder.unit(unit.clone());
    }
    for mut weapon in fixture.weapons().cloned() {
        if weapon.kind == sta_content::WeaponKind::Projectile {
            weapon.ordnance_name = Some("fixture_torpedo".into());
        }
        if weapon.ordnance_defence {
            weapon.valid_targets = Some(Lookup {
                base: Fixed::ZERO,
                rows: vec![(Arc::from("fixture_torpedo.odf"), Fixed::ONE)].into(),
            });
        }
        builder = builder.weapon(weapon);
    }
    let (mut sim, boats, station) = pd_scene(builder.build().unwrap(), 2);
    let (intercepts, _) = run(&mut sim, boats, station, 0, 200);
    assert!(intercepts.windows(2).any(|ticks| ticks[0] == ticks[1]), "{intercepts:?}");
}

/// PD `Fired` ticks and `Hit` ticks on the station over `ticks` ticks, the
/// PD switched on at tick `on_at` and the boats ordered to attack at 0.
fn run(sim: &mut Sim, boats: Vec<EntityId>, st: EntityId, on_at: u64, ticks: u64) -> (Vec<u64>, Vec<u64>) {
    let (mut pd, mut hits) = (vec![], vec![]);
    for t in 0..ticks {
        let mut cmds = vec![];
        if t == 0 && !boats.is_empty() {
            cmds.push(cmd(
                PlayerId(1),
                CommandKind::Order(Order::Attack {
                    units: boats.clone(),
                    target: st,
                }),
            ));
        }
        if t == on_at {
            cmds.push(toggle_pd(st));
        }
        for e in sim.step(&cmds).events {
            match e {
                SimEvent::Fired { shooter, hardpoint: 1, .. } if shooter == st => pd.push(t),
                SimEvent::Hit { target, .. } if target == st => hits.push(t),
                _ => {}
            }
        }
    }
    (pd, hits)
}

#[test]
fn pd_is_off_until_toggled_and_drains_energy_per_second_then_switches_off() {
    let (mut sim, _, st) = pd_scene(pd_db(false, false), 0);
    sim.step(&[]);
    assert!(!sim.weapons.pd_on(st, 1));
    assert_eq!(sim.specials.energy_of(st), Some(Fixed::from_int(500)));
    // On, with nothing to shoot: -40/s drain, +10/s recharge, so -1 per tick.
    run(&mut sim, vec![], st, 0, 30);
    assert!(sim.weapons.pd_on(st, 1));
    let e = sim.specials.energy_of(st).unwrap().to_f32();
    assert!((469.0..471.0).contains(&e), "{e}");
    run(&mut sim, vec![], st, u64::MAX, 400);
    assert!(sim.weapons.pd_on(st, 1), "still on with energy left");
    run(&mut sim, vec![], st, u64::MAX, 120);
    assert!(!sim.weapons.pd_on(st, 1), "off at 0 energy");
}

#[test]
fn custom_energy_switch_checks_the_debt_timer_rule() {
    for (debt, low, expect) in [(true, 39, false), (true, 40, true), (false, 1, true), (false, 0, false)] {
        let (mut sim, _, st) = pd_scene(pd_db(debt, false), 0);
        sim.step(&[cmd(
            PlayerId::BENCH,
            CommandKind::Edit(Edit::SetEnergy(st, Fixed::from_int(low))),
        )]);
        sim.step(&[toggle_pd(st)]);
        assert_eq!(sim.weapons.pd_on(st, 1), expect, "debt {debt}, energy {low}");
    }
}

#[test]
fn stock_point_defence_waits_for_toggle_and_covers_a_teammate() {
    use sta_content::Profile;

    let fixture = pd_db(false, false);
    let mut builder = ContentDb::builder().profile(Profile::Sta2Classic).features(Profile::Sta2Classic.features());
    for unit in fixture.units() {
        builder = builder.unit(unit.clone());
    }
    for weapon in fixture.weapons() {
        builder = builder.weapon(weapon.clone());
    }
    let db = Arc::new(builder.build().unwrap());
    let station = db.key("fx_station").unwrap();
    let cruiser = db.key("fx_cruiser").unwrap();
    let mut teammate = seat(3);
    teammate.team = TeamId(2);
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 7,
        map: Arc::new(sta_content::MapDef::empty()),
        content: Arc::clone(&db),
        players: vec![seat(1), seat(2), teammate],
        options: GameOptions::default(),
    });
    let foe = sim.spawn_def(cruiser, PlayerId(1), v(2000, 2000), AHEAD).unwrap();
    let defender = sim.spawn_def(station, PlayerId(2), v(2000, 2780), AHEAD).unwrap();
    let ally = sim.spawn_def(cruiser, PlayerId(3), v(2000, 2820), AHEAD).unwrap();
    let weapon = db.weapon(db.key("fx_pd").unwrap()).unwrap();
    assert!(!crate::specials::point_defence_has_energy(&db, weapon, Some(Fixed::from_int(39))));
    assert!(crate::specials::point_defence_has_energy(&db, weapon, Some(Fixed::from_int(40))));
    sim.step(&[]);
    assert!(!sim.weapons.pd_on(defender, 1));
    sim.step(&[toggle_pd(defender)]);
    assert!(sim.weapons.pd_on(defender, 1));

    let orders = [cmd(PlayerId(1), CommandKind::Order(Order::Attack { units: vec![foe], target: ally }))];
    sim.step(&orders);
    let mut intercepted = false;
    for _ in 0..300 {
        for event in sim.step(&[]).events {
            intercepted |= matches!(event, SimEvent::Fired { shooter, hardpoint: 1, .. } if shooter == defender);
        }
    }
    assert!(intercepted, "the defender intercepted a projectile aimed at the other seat");
    assert!(sim.specials.energy_of(defender).unwrap() < Fixed::from_int(500));
}

#[test]
fn stock_pd_takes_every_eligible_shot_with_no_rate_limit() {
    let (mut sim, boats, st) = pd_scene(pd_db(false, false), 3);
    let (pd, hits) = run(&mut sim, boats, st, 0, 80);
    assert_eq!(pd.len(), 3, "{pd:?}");
    assert!(pd.iter().all(|t| *t == pd[0]), "all on one tick: {pd:?}");
    assert!(hits.is_empty());
}

/// Content of `profile` whose point defence laser is marked as the special of that kind, as the loader marks
/// the class (in the Armada II family with `special = 1`).
fn marked_laser_db(profile: sta_content::Profile) -> ContentDb {
    use sta_content::{A1SpecialDef, A1SpecialKind};

    let fixture = pd_db(profile.features().pd_debt_timer, false);
    let mut builder = ContentDb::builder().profile(profile).features(fixture.features().clone());
    for unit in fixture.units() {
        builder = builder.unit(unit.clone());
    }
    for mut weapon in fixture.weapons().cloned() {
        if weapon.odf == "fx_pd" {
            weapon.a1_special = Some(A1SpecialDef::new(A1SpecialKind::PointDefense));
        }
        builder = builder.weapon(weapon);
    }
    builder.build().unwrap()
}

/// Switches the marked laser of `station` on. Its button takes no target.
fn marked_laser_on(sim: &mut Sim, station: EntityId) {
    sim.step(&[cmd(PlayerId(2), CommandKind::Order(Order::Special { units: vec![station], slot: 0, target: Target::None }))]);
    assert!(sim.weapons.pd_on(station, 1));
}

#[test]
fn a_marked_laser_does_not_wait_after_a_shot() {
    // All three shots go at once, in Roots too: its timer is far in debt by then.
    for profile in sta_content::Profile::ALL {
        let (mut sim, boats, station) = pd_scene(marked_laser_db(profile), 3);
        marked_laser_on(&mut sim, station);
        let (pd, _) = run(&mut sim, boats, station, u64::MAX, 80);
        assert!(!pd.is_empty(), "{profile:?}");
        assert_eq!(pd.iter().filter(|tick| **tick == pd[0]).count(), 3, "{profile:?}: {pd:?}");
    }
}

/// Without `special` the loader does not mark the laser: the game's own switches make it one that runs on energy.
#[test]
fn an_unmarked_laser_has_its_switch_and_does_not_wait_after_a_shot() {
    use sta_content::Profile;
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4] {
        let (fixture, game) = (pd_db(false, false), profile.features());
        // The game's point defence switches alone: its other rules would spread the fixture's volley.
        let mut features = fixture.features().clone();
        features.point_defense_cycles = game.point_defense_cycles;
        features.pd_energy = game.pd_energy;
        features.pd_debt_timer = game.pd_debt_timer;
        let mut builder = ContentDb::builder().profile(profile).features(features);
        for unit in fixture.units() {
            builder = builder.unit(unit.clone());
        }
        for weapon in fixture.weapons() {
            builder = builder.weapon(weapon.clone());
        }
        let (mut sim, boats, station) = pd_scene(builder.build().unwrap(), 3);
        marked_laser_on(&mut sim, station);
        let (pd, _) = run(&mut sim, boats, station, u64::MAX, 80);
        assert!(!pd.is_empty(), "{profile:?}");
        assert_eq!(pd.iter().filter(|tick| **tick == pd[0]).count(), 3, "{profile:?}: {pd:?}");
    }
}

#[test]
fn a_marked_laser_leaves_shots_at_a_third_side_alone() {
    for profile in sta_content::Profile::ALL {
        let db = Arc::new(marked_laser_db(profile));
        let (cruiser, station) = (db.key("fx_cruiser").unwrap(), db.key("fx_station").unwrap());
        let mut sim = Sim::from_setup(&GameSetup {
            seed: 7,
            map: Arc::new(sta_content::MapDef::empty()),
            content: Arc::clone(&db),
            players: vec![seat(1), seat(2), seat(3)],
            options: GameOptions::default(),
        });
        let foe = sim.spawn_def(cruiser, PlayerId(1), v(2000, 2000), AHEAD).unwrap();
        let defender = sim.spawn_def(station, PlayerId(2), v(2000, 2780), AHEAD).unwrap();
        let other = sim.spawn_def(cruiser, PlayerId(3), v(2000, 2820), AHEAD).unwrap();
        sim.step(&[
            cmd(PlayerId(1), CommandKind::Order(Order::Attack { units: vec![foe], target: other })),
            cmd(PlayerId(2), CommandKind::Order(Order::Special { units: vec![defender], slot: 0, target: Target::None })),
        ]);
        assert!(sim.weapons.pd_on(defender, 1), "{profile:?}");
        // Only while nothing flies at the defender itself: the attacker may turn to it.
        let (mut flew, mut taken) = (false, false);
        for _ in 0..300 {
            let threatened = sim.weapons.flies_at(defender);
            let frame = sim.step(&[]);
            taken |= !threatened && frame.events.iter().any(|event| matches!(event, SimEvent::Fired { shooter, hardpoint: 1, .. } if *shooter == defender));
            flew |= sim.weapons.flies_at(other);
        }
        assert!(flew, "{profile:?}: nothing flew at the third side");
        assert!(!taken, "{profile:?}");
    }
}

#[test]
fn roots_pd_pays_its_idle_debt_in_a_burst_but_a_fresh_switch_on_is_rate_limited() {
    // Active for 43 idle ticks: the timer is about -44, three shots clear it.
    let (mut sim, boats, st) = pd_scene(pd_db(true, false), 3);
    let (pd, hits) = run(&mut sim, boats, st, 0, 80);
    assert_eq!(pd.len(), 3, "{pd:?}");
    assert!(pd.iter().all(|t| *t == pd[0]), "{pd:?}");
    assert!(hits.is_empty());
    // Switched on two ticks before the first torpedo is in range: a small
    // debt, one shot, then one per shotDelay (10 ticks) plus jitter.
    let (mut sim2, boats, st) = pd_scene(pd_db(true, false), 3);
    let (pd, _) = run(&mut sim2, boats, st, 41, 80);
    assert!(pd.len() >= 2, "{pd:?}");
    assert!((7..=8).contains(&(pd[1] - pd[0])), "{pd:?}");
    // Same seed, same run.
    let (mut again, boats, st) = pd_scene(pd_db(true, false), 3);
    run(&mut again, boats, st, 41, 80);
    assert_eq!(again.digest(), sim2.digest());
    let _ = &mut sim;
}

#[test]
fn fo_class_resets_the_timer_to_the_raw_shot_delay_after_each_shot() {
    // NOT MEASURED: read from the engine's code only. No debt carries over.
    let (mut sim, boats, st) = pd_scene(pd_db(true, true), 3);
    let (pd, hits) = run(&mut sim, boats, st, 0, 80);
    assert_eq!(pd, [43, 53], "{pd:?}");
    assert_eq!(hits, [61]);
}

/// Three cruisers against the PD station, PD on, 45 ticks in; for the
/// snapshot test.
pub(crate) fn mid_saturation_energy() -> (Sim, Arc<ContentDb>) {
    let (mut sim, boats, st) = pd_scene(pd_db(true, false), 3);
    run(&mut sim, boats, st, 41, 45);
    let db = Arc::clone(sim.content().unwrap());
    (sim, db)
}

#[test]
fn pd_rows_round_trip_and_legacy_rows_load_unchanged() {
    use super::pd::Pd;
    let (sim, _) = mid_saturation_energy();
    let rec = sim.weapons.pd_rec();
    assert_eq!(rec[0].1[0], u64::MAX, "energy-model row");
    assert_eq!(Pd::from_rec(rec.clone()).unwrap().to_rec(), rec);
    let legacy = vec![(EntityId(3), vec![5, 6])];
    assert_eq!(Pd::from_rec(legacy.clone()).unwrap().to_rec(), legacy);
    assert!(Pd::from_rec(vec![(EntityId(3), vec![u64::MAX, 1])]).is_none());
}

// ---------------------------------------------------------------- SIM-35

const SHOOTERS: i32 = 20;

/// `SHOOTERS` frigates of player 1 side by side, 400 from an enemy station;
/// every one has the same beam (refire 45 ticks) with `modifier` as its
/// `initialShotDelayModifier`. First and later `Fired` ticks per shooter over
/// `ticks` ticks.
fn volleys(timing: bool, modifier: Option<f64>, ignore: bool, ticks: u64) -> Vec<Vec<u64>> {
    let db = content(
        |f| {
            f.weapon_shot_timing = timing;
            f.fire_arcs = false;
        },
        |_, weapons| {
            for w in weapons.iter_mut().filter(|w| w.odf == "fx_beam") {
                w.initial_shot_delay_modifier = modifier.map(Fixed::from_f64);
                w.ignore_shot_delay_effects = ignore;
            }
        },
    );
    let (frigate, station) = (db.key("fx_frigate").unwrap(), db.key("fx_station").unwrap());
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 11,
        map: Arc::new(sta_content::MapDef::empty()),
        content: Arc::new(db),
        players: vec![seat(1), seat(2)],
        options: GameOptions::default(),
    });
    let ids: Vec<EntityId> = (0..SHOOTERS)
        .map(|i| sim.spawn_def(frigate, PlayerId(1), v(2000 + 10 * i, 2000), AHEAD).unwrap())
        .collect();
    sim.spawn_def(station, PlayerId(2), v(2100, 2400), AHEAD).unwrap();
    let mut out = vec![vec![]; ids.len()];
    for t in 0..ticks {
        for e in sim.step(&[]).events {
            if let SimEvent::Fired { shooter, .. } = e
                && let Some(k) = ids.iter().position(|i| *i == shooter)
            {
                out[k].push(t);
            }
        }
    }
    out
}

fn firsts(v: &[Vec<u64>]) -> Vec<u64> {
    v.iter().map(|s| *s.first().expect("every shooter fired")).collect()
}

fn spread(f: &[u64]) -> u64 {
    f.iter().max().unwrap() - f.iter().min().unwrap()
}

#[test]
fn without_the_feature_weapons_are_ready_at_once() {
    let f = firsts(&volleys(false, None, false, 20));
    assert!(f.iter().all(|t| *t == 0), "{f:?}");
}

#[test]
fn initial_reload_follows_the_modifier() {
    // Key absent (the engine reads -1): U[0, 1) x shotDelay.
    let f = firsts(&volleys(true, None, false, 100));
    assert!(f.iter().all(|t| *t < 45), "{f:?}");
    assert!(spread(&f) > 10, "random, not constant: {f:?}");
    // 0: ready at once (Classic ships 0.0, which is not stock).
    let f = firsts(&volleys(true, Some(0.0), false, 100));
    assert!(f.iter().all(|t| *t == 0), "{f:?}");
    // 1: one whole shotDelay.
    let f = firsts(&volleys(true, Some(1.0), false, 100));
    assert!(f.iter().all(|t| *t == 45), "{f:?}");
    // 0.5: half of it.
    let f = firsts(&volleys(true, Some(0.5), false, 100));
    assert!(f.iter().all(|t| *t == 22), "{f:?}");
    // -0.5: U[0, 0.5) x shotDelay.
    let f = firsts(&volleys(true, Some(-0.5), false, 100));
    assert!(f.iter().all(|t| *t < 23), "{f:?}");
    assert!(spread(&f) > 5, "{f:?}");
    // Deterministic.
    assert_eq!(volleys(true, None, false, 100), volleys(true, None, false, 100));
}

#[test]
fn every_shot_reloads_shot_delay_plus_up_to_five_percent() {
    let shots = volleys(true, Some(0.0), false, 300);
    let gaps: Vec<u64> = shots.iter().flat_map(|s| s.windows(2).map(|w| w[1] - w[0])).collect();
    assert!(gaps.len() > 40);
    assert!(gaps.iter().all(|g| (45..=47).contains(g)), "{gaps:?}");
    assert!(gaps.iter().any(|g| *g > 45), "{gaps:?}");
    // ignoreShotDelayEffects: no jitter.
    let shots = volleys(true, Some(0.0), true, 300);
    assert!(shots.iter().all(|s| s.windows(2).all(|w| w[1] - w[0] == 45)));
}

/// The fixture cloaker with a PD hardpoint ahead of its cloak.
fn pd_then_cloak(pd_energy: bool) -> (Sim, EntityId) {
    let fixture = crate::specials::fixture::db();
    let mut f = fixture.features().clone();
    f.pd_energy = pd_energy;
    let mut b = ContentDb::builder().profile(fixture.profile()).features(f);
    for w in fixture.weapons().cloned() {
        b = b.weapon(w);
    }
    for mut u in fixture.units().cloned() {
        if u.odf == "fx_cloaker" {
            let pd = sta_content::Hardpoint {
                weapon: sta_content::DefRef::new("fx_pd"),
                node: "hp03".into(),
                arc: None,
            };
            u.hardpoints.insert(0, pd);
        }
        b = b.unit(u);
    }
    let db = b.build().unwrap();
    let key = db.key("fx_cloaker").unwrap();
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 3,
        map: Arc::new(sta_content::MapDef::empty()),
        content: Arc::new(db),
        players: vec![seat(1)],
        options: GameOptions::default(),
    });
    let c = sim.spawn_def(key, PlayerId(1), v(0, 0), AHEAD).unwrap();
    (sim, c)
}

#[test]
fn a_pd_hardpoint_takes_a_special_slot_only_under_pd_energy() {
    let order = |c| {
        cmd(
            PlayerId(1),
            CommandKind::Order(Order::Special {
                units: vec![c],
                slot: 0,
                target: Target::Point(v(0, 0)),
            }),
        )
    };
    // Without pd_energy the cloak keeps slot 0 (recorded orders stay valid).
    let (mut sim, c) = pd_then_cloak(false);
    sim.step(&[order(c)]);
    assert!(sim.specials.cloak_state(c).is_some());
    // With it the PD comes first and slot 0 toggles it, not the cloak.
    let (mut sim, c) = pd_then_cloak(true);
    sim.step(&[order(c)]);
    assert!(sim.specials.cloak_state(c).is_none());
    assert!(sim.weapons.pd_on(c, 0));
}

#[test]
fn pd_changes_raise_events_and_the_slot_helper_finds_the_weapon() {
    let (mut sim, _, st) = pd_scene(pd_db(false, false), 0);
    let db = Arc::clone(sim.content().unwrap());
    let def = db.unit(sim.unit(st).unwrap().def).unwrap();
    assert_eq!(crate::specials::point_defence_slot(&db, def), Some(0));
    let changes = |sim: &mut Sim, cmds: &[Command]| -> Vec<bool> {
        sim.step(cmds)
            .events
            .iter()
            .filter_map(|e| match e {
                SimEvent::PointDefenceChanged { id, on } if *id == st => Some(*on),
                _ => None,
            })
            .collect()
    };
    sim.step(&[]);
    assert_eq!(changes(&mut sim, &[toggle_pd(st)]), [true]);
    assert_eq!(changes(&mut sim, &[toggle_pd(st)]), [false]);
    // Switched on again, it announces its own auto-off at 0 energy.
    assert_eq!(changes(&mut sim, &[toggle_pd(st)]), [true]);
    let mut off = vec![];
    for _ in 0..700 {
        off.extend(changes(&mut sim, &[]));
    }
    assert_eq!(off, [false]);
    // Without pd_energy the PD weapon is no special and has no slot.
    let plain = sta_content::fake::db();
    let def = plain.unit(plain.key("fx_station").unwrap()).unwrap();
    assert_eq!(crate::specials::point_defence_slot(&plain, def), None);
}

#[test]
fn active_point_defence_view_uses_special_slots_and_survives_restore() {
    let db = content(
        |f| f.pd_energy = true,
        |units, weapons| {
            let pd = weapons.iter_mut().find(|w| w.odf == "fx_pd").unwrap();
            pd.energy_cost = Fixed::from_int(30);
            let station = units.iter_mut().find(|u| u.odf == "fx_station").unwrap();
            station.special_energy_max = Fixed::from_int(4);
            // The station starts with a normal weapon then PD. Copy that PD
            // hardpoint so special slot 1 corresponds to hardpoint index 2.
            station.hardpoints.push(station.hardpoints[1].clone());
        },
    );
    let (mut sim, _, station) = pd_scene(db, 0);
    assert!(!sim.view().point_defence_on(station, 1));
    let order = cmd(PlayerId(2), CommandKind::Order(Order::Special {
        units: vec![station],
        slot: 1,
        target: Target::None,
    }));
    let out = sim.step(&[order]);
    assert!(!out.view.point_defence_on(station, 0));
    assert!(out.view.point_defence_on(station, 1));
    assert!(!out.view.point_defence_on(station, 2));

    let content = Arc::clone(sim.content().unwrap());
    let restored = Sim::from_snapshot(&sim.snapshot(), Some(content)).unwrap();
    assert_eq!(restored.digest(), sim.digest());
    assert!(restored.view().point_defence_on(station, 1));

    let log = crate::fake::ViewLog::record(&mut sim, [vec![], vec![], vec![]]);
    let mut log = crate::fake::ViewLog::from_bytes(&log.to_bytes()).unwrap();
    assert!(log.view().point_defence_on(station, 1));
    assert!(log.step(&[]).view.point_defence_on(station, 1));
    assert!(log.step(&[]).view.point_defence_on(station, 1));
    assert!(!log.step(&[]).view.point_defence_on(station, 1));
}

#[test]
fn point_defence_without_toggle_stays_on_when_ordered_again() {
    // R6: the order switches a weapon off only when its `toggle` is set (every game; read from the
    // executables, static). Shipped point defence sets it, the Roots base game's does not.
    let db = content(
        |f| f.pd_energy = true,
        |units, weapons| {
            for w in weapons.iter_mut().filter(|w| w.odf == "fx_pd") {
                w.energy_cost = Fixed::from_int(40);
                w.toggle = false;
            }
            for u in units.iter_mut().filter(|u| u.odf == "fx_station") {
                u.special_energy_max = Fixed::from_int(500);
                u.special_energy_rate = Fixed::from_int(10);
            }
        },
    );
    let (mut sim, _, st) = pd_scene(db, 0);
    let changes = |sim: &mut Sim, cmds: &[Command]| -> Vec<bool> {
        sim.step(cmds)
            .events
            .iter()
            .filter_map(|e| match e {
                SimEvent::PointDefenceChanged { id, on } if *id == st => Some(*on),
                _ => None,
            })
            .collect()
    };
    sim.step(&[]);
    assert_eq!(changes(&mut sim, &[toggle_pd(st)]), [true]);
    assert_eq!(changes(&mut sim, &[toggle_pd(st)]), Vec::<bool>::new(), "a repeated order leaves it on");
    assert!(sim.weapons.pd_on(st, 1));
    // It still switches itself off when the pool runs dry.
    let mut off = vec![];
    for _ in 0..700 {
        off.extend(changes(&mut sim, &[]));
    }
    assert_eq!(off, [false]);
}

#[test]
fn numbered_pd_gates_saturation_and_restores_mid_reload_for_both_classes() {
    use sta_content::Profile;
    for (profile, ordnance) in [(Profile::Native, false), (Profile::Fo4, true), (Profile::FleetOps4, true)] {
        let fixture = pd_db(true, ordnance);
        let mut builder = ContentDb::builder().profile(profile).features(fixture.features().clone());
        for unit in fixture.units() {
            builder = builder.unit(unit.clone());
        }
        for mut weapon in fixture.weapons().cloned() {
            if weapon.odf == "fx_pd" {
                weapon.cannon_cycle = Some(sta_content::def::CannonCycleDef {
                    delays: vec![3, 6], repeat_at: 1, ready_idle_reset: 5,
                });
            }
            builder = builder.weapon(weapon);
        }
        let (mut sim, boats, station) = pd_scene(builder.build().unwrap(), 5);
        let (first, _) = run(&mut sim, boats, station, 0, 45);
        assert_eq!(first, [43], "{profile:?}");
        let mut copy = Sim::from_snapshot(&sim.snapshot(), sim.content().cloned()).unwrap();
        let energy = sim.specials.energy_of(station).unwrap();
        let mut later = Vec::new();
        for tick in 45..65 {
            let events = sim.step(&[]).events;
            copy.step(&[]);
            assert_eq!(sim.digest(), copy.digest(), "{profile:?} tick {tick}");
            for event in events {
                if matches!(event, SimEvent::Fired { shooter, hardpoint: 1, .. } if shooter == station) {
                    later.push(tick);
                }
            }
        }
        assert_eq!(later, [46, 52, 58], "{profile:?}");
        assert!(sim.specials.energy_of(station).unwrap() < energy);
    }
}

#[test]
fn scalar_interception_gates_both_classes_under_saturation() {
    use sta_content::{OdfIndex, Profile};
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tools/testbed/fixtures/interception/STA64Testbed_ScalarPD");
    let mut vfs = sta_vfs::Vfs::default();
    vfs.push_dir("patrol".into(), path).unwrap();
    let (index, _) = OdfIndex::build(&vfs);
    for (profile, name) in [
        (Profile::Sta2Classic, "tb_pd_cycle"),
        (Profile::Fo4, "tb_pd_cycle"),
        (Profile::FleetOps4, "tb_pd_screen"),
    ] {
        let (loaded, _) = ContentDb::load_as(&vfs, profile, &index).unwrap();
        let gun = loaded.weapon(loaded.key(name).unwrap()).unwrap();
        assert_eq!(gun.ordnance_defence, name == "tb_pd_screen");
        // Keep the existing scene's range, ammo and energy controls. Use the
        // loose mod's resolved class and reload policy for this mount.
        let fixture = pd_db(profile == Profile::Fo4, gun.ordnance_defence);
        let mut builder = ContentDb::builder().profile(profile).features(fixture.features().clone());
        for unit in fixture.units() {
            builder = builder.unit(unit.clone());
        }
        for mut weapon in fixture.weapons().cloned() {
            if weapon.odf == "fx_pd" {
                weapon.refire = gun.refire;
                weapon.cannon_cycle.clone_from(&gun.cannon_cycle);
            }
            builder = builder.weapon(weapon);
        }
        let (mut sim, boats, station) = pd_scene(builder.build().unwrap(), 5);
        let (fires, _) = run(&mut sim, boats, station, 0, 53);
        assert_eq!(fires, [43, 46, 49, 52], "{profile:?}");
    }
}
