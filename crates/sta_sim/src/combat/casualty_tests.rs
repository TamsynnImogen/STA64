//! SIM-39: the casualty model (`casualty.rs`). The numbers are the bench
//! figures of stock Armada II (a cruiser, a station-class portal, system
//! kills), set as values on typed definitions; no game file is read.

use super::casualty::Ctx;
use crate::event::SimEvent;
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::view::UnitFlags;
use crate::{Sim, WorldSource};
use sta_content::{ContentDb, MapDef, OrdnanceCrewLoss, Profile, Rules, UnitDef, WeaponDef, WeaponKind};
use sta_core::{ContentKey, EntityId, Fixed, PlayerId, TeamId, Vec3};
use std::sync::Arc;

fn fx(v: f64) -> Fixed {
    Fixed::from_f64(v)
}

fn num(v: Fixed) -> f64 {
    v.to_bits() as f64 / 4294967296.0
}

/// Systems in `system_hit_points` order: engines, weapons, shield generator, life support, sensors.
#[derive(Clone)]
struct Cfg {
    profile: Profile,
    ignore_shield: bool,
    on: bool,
    protection: Option<f64>,
    cfg_protection: Option<f64>,
    crew: f64,
    sane: bool,
    hit_percent: [f64; 5],
    crew_hit: f64,
    hull_hit: Option<f64>,
    hp: f64,
    crew_loss: [f64; 5],
    ls_loss: f64,
    loss: Option<OrdnanceCrewLoss>,
    variance: f64,
    invincible: bool,
    /// `damageMode` of the Fleet Operations hooks' own ordnance classes.
    damage_mode: i32,
}

impl Default for Cfg {
    fn default() -> Cfg {
        Cfg {
            profile: Profile::Sta2Classic,
            ignore_shield: false,
            on: true,
            protection: None,
            cfg_protection: Some(0.8),
            crew: 250.0,
            sane: false,
            hit_percent: [0.0; 5],
            crew_hit: 0.0,
            // Authored as zero so a location given the whole roll takes every hit (an absent key
            // is a full share of its own).
            hull_hit: Some(0.0),
            hp: 0.0,
            crew_loss: [0.0; 5],
            ls_loss: 0.0,
            loss: Some(PHASER),
            variance: 0.0,
            invincible: false,
            damage_mode: 0,
        }
    }
}

const PHASER: OrdnanceCrewLoss = OrdnanceCrewLoss { threshold: Fixed::from_int(25), shield: Fixed::from_bits(858_993_459), hull: Fixed::from_bits(429_496_730) };

fn db(c: &Cfg) -> Arc<ContentDb> {
    let mut features = c.profile.features();
    features.crew_loss_on_hit = c.on;
    let mut b = ContentDb::builder().profile(c.profile).features(features);
    let mut u = UnitDef::new("ship", "craft");
    u.hull = Fixed::from_int(100_000);
    if c.profile != Profile::Sta1Classic {
        u.shields.max = Fixed::from_int(100_000);
    }
    u.crew = fx(c.crew);
    u.maximum_crew = Some(fx(c.crew));
    u.sane_crew_loss = c.sane;
    u.system_hit_points = [fx(c.hp); 5];
    u.casualty.shield_protection = c.protection.map(fx);
    u.casualty.system_hit_percent = c.hit_percent.map(fx);
    u.casualty.crew_hit_percent = fx(c.crew_hit);
    u.casualty.hull_hit_percent = c.hull_hit.map(fx);
    u.casualty.system_crew_loss = c.crew_loss.map(fx);
    u.casualty.life_support_loss = fx(c.ls_loss);
    u.fleet_policy.invincible = c.invincible;
    b = b.unit(u);
    let mut w = WeaponDef::new("gun", "phaser", WeaponKind::Beam);
    w.crew_loss = c.loss;
    w.base.ignore_shield = c.ignore_shield.then_some(true);
    w.damage_variance = fx(c.variance);
    if c.damage_mode != 0 {
        w.uni_ordnance = Some(Box::new(sta_content::def::UniOrdnanceDef {
            damage_mode: c.damage_mode, rolls: 0, effects: Default::default(), drain_rates: [Fixed::ZERO; 4], extra_weapon: None,
            extra_timer_reset: true, boarding_rate: Fixed::ZERO, boarding_subtract: false,
        }));
    }
    let mut rules = Rules::default();
    rules.cfg.shield_damage_protection = c.cfg_protection.map(fx);
    Arc::new(b.weapon(w).build().unwrap().with_rules(rules))
}

fn sim(db: &Arc<ContentDb>, seed: u64) -> (Sim, EntityId) {
    let seat = |id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control: Control::Idle };
    let mut sim = Sim::from_setup(&GameSetup { seed, map: Arc::new(MapDef::empty()), content: Arc::clone(db), players: vec![seat(0), seat(1)], options: GameOptions::default() });
    let at = Vec3 { x: Fixed::ZERO, y: Fixed::ZERO, z: Fixed::ZERO };
    let id = sim.spawn_def(db.key("ship").unwrap(), PlayerId(1), at, (Fixed::ZERO, Fixed::ONE)).unwrap();
    (sim, id)
}

fn hit(sim: &mut Sim, db: &ContentDb, target: EntityId, damage: f64) -> SimEvent {
    let mut events = vec![SimEvent::Hit { target, by: EntityId(999), weapon: ContentKey(0), facing: 0, shield: Fixed::ZERO, hull: fx(damage), at: Vec3 { x: Fixed::ZERO, y: Fixed::ZERO, z: Fixed::ZERO } }];
    let mut ctx = Ctx { upgrades: &Default::default(), subsystems: &mut sim.subsystems, rng: &mut sim.rng, switches: &sim.switches, colonies: &mut sim.colonies, holds: None };
    super::damage::apply(&mut sim.units, db, &mut events, 0, &mut ctx, &mut sim.zero_shield_holds, sim.tick, &sim.specials, &[]);
    events.remove(0)
}

fn crew(sim: &Sim, id: EntityId) -> f64 {
    num(sim.units.get(id).unwrap().crew.unwrap()[0])
}

fn set_crew(sim: &mut Sim, id: EntityId, v: f64) {
    sim.units.get_mut(id).unwrap().crew.as_mut().unwrap()[0] = fx(v);
}

fn hull(sim: &Sim, id: EntityId) -> f64 {
    num(sim.units.get(id).unwrap().hull[0])
}

fn near(a: f64, b: f64, tol: f64) {
    assert!((a - b).abs() <= tol, "{a} vs {b} (+-{tol})");
}

#[test]
fn armada_one_applies_the_shield_crew_law_to_its_health_pool() {
    let content = db(&Cfg { profile: Profile::Sta1Classic, cfg_protection: Some(1.0), ..Cfg::default() });
    let (mut sim, id) = sim(&content, 1);
    hit(&mut sim, &content, id, 70.0);
    near(hull(&sim, id), 99_930.0, 0.001);
    near(crew(&sim, id), 226.5, 0.001);
}

#[test]
fn armada_one_shield_bypassing_hits_can_disable_a_subsystem() {
    let content = db(&Cfg {
        profile: Profile::Sta1Classic,
        ignore_shield: true,
        hp: 14.0,
        hit_percent: [100.0, 0.0, 0.0, 0.0, 0.0],
        crew_loss: [10.0, 0.0, 0.0, 0.0, 0.0],
        ..Cfg::default()
    });
    let (mut sim, id) = sim(&content, 1);
    hit(&mut sim, &content, id, 70.0);
    near(hull(&sim, id), 100_000.0, 0.001);
    near(crew(&sim, id), 224.0, 0.001);
    assert!(sim.units.get(id).unwrap().flags.contains(UnitFlags::ENGINES_OFF));
}

#[test]
fn armada_one_critical_hit_kills_after_the_pool_reaches_zero() {
    let content = db(&Cfg { profile: Profile::Sta1Classic, cfg_protection: Some(1.0), loss: None, ..Cfg::default() });
    let (mut sim, id) = sim(&content, 1);
    sim.units.get_mut(id).unwrap().hull[0] = fx(70.0);
    hit(&mut sim, &content, id, 70.0);
    assert_eq!(sim.units.get(id).unwrap().hull[0], super::casualty::A1_HEALTH_ZERO);
    hit(&mut sim, &content, id, 1.0);
    assert_eq!(sim.units.get(id).unwrap().hull[0], Fixed::ZERO);
}

#[test]
fn armada_one_hull_location_keeps_a_crewed_craft_alive_at_empty_health() {
    let content = db(&Cfg { profile: Profile::Sta1Classic, cfg_protection: Some(1.0), hull_hit: Some(100.0), loss: None, ..Cfg::default() });
    let (mut battle, id) = sim(&content, 1);
    battle.units.get_mut(id).unwrap().hull[0] = fx(20.0);
    hit(&mut battle, &content, id, 70.0);
    assert_eq!(battle.units.get(id).unwrap().hull[0], super::casualty::A1_HEALTH_ZERO);
    near(crew(&battle, id), 249.0, 0.001);
    hit(&mut battle, &content, id, 40.0);
    assert_eq!(battle.units.get(id).unwrap().hull[0], super::casualty::A1_HEALTH_ZERO);
    near(crew(&battle, id), 248.0, 0.001);
}

#[test]
fn armada_one_saves_fractional_critical_damage() {
    let content = db(&Cfg { profile: Profile::Sta1Classic, ignore_shield: true, loss: None, ..Cfg::default() });
    let (mut battle, id) = sim(&content, 2);
    hit(&mut battle, &content, id, 0.625);
    assert_eq!(hull(&battle, id), 100_000.0);
    let snapshot = battle.snapshot();
    let mut restored = Sim::from_snapshot(&snapshot, Some(content.clone())).unwrap();
    let legacy = crate::snapshot::chain::legacy(&snapshot, crate::snapshot::chain::A1_DAMAGE_REMAINDERS, 92);
    let mut older = Sim::from_snapshot(&legacy, Some(content.clone())).unwrap();
    for saved in [&mut battle, &mut restored] {
        hit(saved, &content, id, 0.5);
        assert_eq!(hull(saved, id), 0.0);
    }
    hit(&mut older, &content, id, 0.5);
    assert_eq!(hull(&older, id), 100_000.0);
}

#[test]
fn a_non_sane_cruiser_loses_crew_by_current_crew_per_shield_hit() {
    // Phaser 70, protection 0.8 (cfg): shield part 56, over the threshold 31.
    // Bench (M): -16.5 at 250 crew, then -12.4 at 190.9, within 0.5.
    let d = db(&Cfg::default());
    let (mut s, id) = sim(&d, 1);
    hit(&mut s, &d, id, 70.0);
    near(250.0 - crew(&s, id), 16.5, 0.5);
    set_crew(&mut s, id, 190.9);
    hit(&mut s, &d, id, 70.0);
    near(190.9 - crew(&s, id), 12.4, 0.5);
    // The bleed-through (20 percent, 14) goes to the only location, the hull.
    near(100_000.0 - hull(&s, id), 28.0, 0.001);
}

#[test]
fn the_sane_method_counts_points_above_100_crew_and_the_cap_is_the_excess() {
    let d = db(&Cfg { sane: true, ..Cfg::default() });
    let (mut s, id) = sim(&d, 1);
    hit(&mut s, &d, id, 70.0); // 0.2 x 31 + 1
    near(250.0 - crew(&s, id), 7.2, 0.01);
    set_crew(&mut s, id, 100.0); // at 100 or less the percent branch
    hit(&mut s, &d, id, 70.0); // 0.2 x 100 x 31 / 100 + 1
    near(100.0 - crew(&s, id), 7.2, 0.01);
    // S = 25.5: excess 0.5, law 0.2 x 250 x 0.5 / 100 + 0.5 = 0.75, capped at 0.5.
    let d = db(&Cfg::default());
    let (mut s, id) = sim(&d, 1);
    hit(&mut s, &d, id, 25.5 / 0.8);
    near(250.0 - crew(&s, id), 0.5, 0.001);
}

#[test]
fn a_crew_location_hit_kills_by_hull_modifier_and_current_crew_without_hull_damage() {
    // Portal-class: protection 1.0, only the crew location, hull modifier 0.1.
    // Bench (M): -101.8 at 1000 crew, -25.4 at 246.7, `0.1 x crew x 100 / 100 + 1`.
    let c = Cfg { protection: Some(1.0), crew: 1000.0, crew_hit: 100.0, ..Cfg::default() };
    let d = db(&c);
    let (mut s2, id2) = sim(&d, 1);
    s2.units.get_mut(id2).unwrap().shields.now = [Fixed::ZERO; 4];
    hit(&mut s2, &d, id2, 100.0);
    near(1000.0 - crew(&s2, id2), 101.0, 1.0);
    assert_eq!(hull(&s2, id2), 100_000.0, "a crew hit does not touch the hull");
    set_crew(&mut s2, id2, 246.7);
    hit(&mut s2, &d, id2, 100.0);
    near(246.7 - crew(&s2, id2), 25.7, 0.5);
}

#[test]
fn full_protection_has_no_shield_law_and_no_bleed() {
    // A station (protection 1.0): shield hits cost no crew and no hull.
    let d = db(&Cfg { protection: Some(1.0), ..Cfg::default() });
    let (mut s, id) = sim(&d, 1);
    for _ in 0..50 {
        hit(&mut s, &d, id, 70.0);
    }
    assert_eq!(crew(&s, id), 250.0);
    assert_eq!(hull(&s, id), 100_000.0);
    // With no protection key anywhere the shield takes it all.
    let d = db(&Cfg { cfg_protection: None, ..Cfg::default() });
    let (mut s, id) = sim(&d, 1);
    hit(&mut s, &d, id, 70.0);
    assert_eq!(crew(&s, id), 250.0);
}

#[test]
fn a_shield_breaking_hit_applies_the_law_to_the_full_shield_part_and_adds_the_overflow() {
    // Bench (M): 35.7 shield left, S = 56: crew -12.1 (the law on 56), hull = bleed 14 + overflow 20.3.
    let d = db(&Cfg::default());
    let (mut s, id) = sim(&d, 1);
    s.units.get_mut(id).unwrap().shields.now[0] = fx(35.7);
    set_crew(&mut s, id, 190.9);
    hit(&mut s, &d, id, 70.0);
    near(190.9 - crew(&s, id), 12.4, 0.5);
    near(100_000.0 - hull(&s, id), 14.0 + 20.3, 0.001);
    assert_eq!(s.units.get(id).unwrap().shields.now[0], Fixed::ZERO);
    // Shields at 0: no shield law (the regenerated fraction would apply it).
    let before = crew(&s, id);
    hit(&mut s, &d, id, 70.0);
    assert_eq!(crew(&s, id), before);
    near(100_000.0 - hull(&s, id), 14.0 + 20.3 + 70.0, 0.001);
}

#[test]
fn a_system_death_costs_its_percent_of_crew_plus_one_and_overflows_to_the_hull() {
    // Bench (M): life support 3 percent + 1, weapons and sensors 2 + 1, a station's 5 + 1;
    // hull = hit - remaining system hit points (-9.6 of a 69.6 hit on 60).
    for (n, percent) in [(3usize, 3.0), (1, 2.0), (4, 2.0), (0, 5.0)] {
        let mut c = Cfg { protection: Some(1.0), crew: 115.0, hp: 60.0, loss: None, ..Cfg::default() };
        c.hit_percent[n] = 100.0;
        c.crew_loss[n] = percent;
        let d = db(&c);
        let (mut s, id) = sim(&d, 1);
        s.units.get_mut(id).unwrap().shields.now = [Fixed::ZERO; 4];
        hit(&mut s, &d, id, 69.6);
        near(115.0 - crew(&s, id), 115.0 * percent / 100.0 + 1.0, 0.01);
        near(100_000.0 - hull(&s, id), 9.6, 0.001);
        // Dead: it weighs 0 afterwards, so the next hit goes to the hull.
        hit(&mut s, &d, id, 10.0);
        near(100_000.0 - hull(&s, id), 19.6, 0.001);
    }
}

/// A hit that destroys a system latches it as destroyed in the Armada II family, so its repair
/// switches it back on only once whole; Native keeps no latch.
#[test]
fn an_armada_two_system_death_latches_the_system_as_destroyed() {
    for (profile, latched) in [(Profile::Sta2Classic, true), (Profile::Fo4, true), (Profile::Native, false)] {
        let mut c = Cfg { profile, protection: Some(1.0), hp: 30.0, loss: None, ..Cfg::default() };
        c.hit_percent[1] = 100.0;
        let d = db(&c);
        let (mut s, id) = sim(&d, 1);
        s.units.get_mut(id).unwrap().shields.now = [Fixed::ZERO; 4];
        hit(&mut s, &d, id, 40.0);
        assert_eq!(s.subsystems.get(id).unwrap_or_default().destroyed(1), latched, "{profile:?}");
    }
}

#[test]
fn a_hit_that_does_not_kill_the_system_costs_hit_points_not_hull() {
    let mut c = Cfg { protection: Some(1.0), hp: 60.0, loss: None, ..Cfg::default() };
    c.hit_percent[2] = 100.0;
    let d = db(&c);
    let (mut s, id) = sim(&d, 1);
    s.units.get_mut(id).unwrap().shields.now = [Fixed::ZERO; 4];
    hit(&mut s, &d, id, 25.0);
    assert_eq!(hull(&s, id), 100_000.0);
    assert_eq!(crew(&s, id), 250.0);
    assert_eq!(s.subsystem_state(id, crate::command::Subsystem::Shields).unwrap().1, Fixed::from_int(25));
}

#[test]
fn life_support_down_drains_percent_of_crew_plus_one_per_second() {
    // Bench (M): craft 2 percent/s + 1/s (3.3/s at 115 crew), station 5 + 1.
    for (ls, crew0, per_second) in [(2.0, 115.0, 3.3), (5.0, 400.0, 21.0)] {
        let c = Cfg { crew: crew0, ls_loss: ls, hp: 60.0, loss: None, ..Cfg::default() };
        let d = db(&c);
        let (mut s, id) = sim(&d, 1);
        s.edit_subsystem_switch(id, crate::command::Subsystem::LifeSupport, false);
        for _ in 0..30 {
            s.step(&[]);
        }
        near(crew0 - crew(&s, id), per_second, per_second * 0.05);
    }
}

/// Part of #883 (#1765): Armada I drains one crew per second with life support down even when
/// `lifeSupportLoss` is zero; the Armada II family needs a positive rate.
#[test]
fn armada_one_drains_life_support_at_a_zero_rate_and_armada_two_does_not() {
    for (profile, lost) in [(Profile::Sta1Classic, 1.0), (Profile::Sta2Classic, 0.0)] {
        let c = Cfg { profile, crew: 100.0, ls_loss: 0.0, hp: 60.0, loss: None, ..Cfg::default() };
        let d = db(&c);
        let (mut s, id) = sim(&d, 1);
        s.edit_subsystem_switch(id, crate::command::Subsystem::LifeSupport, false);
        for _ in 0..30 {
            s.step(&[]);
        }
        near(100.0 - crew(&s, id), lost, 0.01);
    }
}

#[test]
fn nothing_drains_while_life_support_is_on() {
    let d = db(&Cfg { ls_loss: 2.0, ..Cfg::default() });
    let (mut s, id) = sim(&d, 1);
    for _ in 0..60 {
        s.step(&[]);
    }
    assert_eq!(crew(&s, id), 250.0);
}

#[test]
fn crew_under_one_latches_derelict_and_one_or_more_clears_it() {
    let d = db(&Cfg { protection: Some(1.0), crew: 100.0, crew_hit: 100.0, ..Cfg::default() });
    let (mut s, id) = sim(&d, 1);
    s.units.get_mut(id).unwrap().shields.now = [Fixed::ZERO; 4];
    set_crew(&mut s, id, 1.5);
    hit(&mut s, &d, id, 100.0);
    assert_eq!(crew(&s, id), 0.0);
    let row = s.subsystems.get(id).unwrap();
    assert!(row.derelict && row.off == 0b1_1100);
    let u = s.units.get(id).unwrap();
    assert!(u.flags.contains(UnitFlags::ENGINES_OFF) && u.flags.contains(UnitFlags::WEAPONS_OFF));
    assert_eq!(u.shields.now, [Fixed::ZERO; 4]);
    // No further loss, and the shields stay at 0 through the tick.
    hit(&mut s, &d, id, 100.0);
    assert_eq!(crew(&s, id), 0.0);
    s.step(&[]);
    assert_eq!(s.units.get(id).unwrap().shields.now, [Fixed::ZERO; 4]);
    // Recrewed: the latch clears and the systems are on again.
    set_crew(&mut s, id, 5.0);
    s.step(&[]);
    assert!(s.subsystems.get(id).is_none());
    assert!(!s.units.get(id).unwrap().flags.contains(UnitFlags::ENGINES_OFF));
}

#[test]
fn a_script_immortal_unit_gets_ten_crew_instead_unless_derelictable() {
    let d = db(&Cfg { protection: Some(1.0), crew_hit: 100.0, ..Cfg::default() });
    let (mut s, id) = sim(&d, 1);
    s.units.get_mut(id).unwrap().shields.now = [Fixed::ZERO; 4];
    s.units.get_mut(id).unwrap().flags = s.units.get(id).unwrap().flags.with(UnitFlags::IMMORTAL, true);
    set_crew(&mut s, id, 1.5);
    hit(&mut s, &d, id, 100.0);
    near(crew(&s, id), 10.35, 0.01); // 0.35 left + 10
    assert!(s.subsystems.get(id).is_none());
}

#[test]
fn units_without_crew_capacity_lose_nothing_and_only_roll_the_hull() {
    let mut c = Cfg { protection: Some(1.0), crew: 0.0, crew_hit: 100.0, ..Cfg::default() };
    c.crew_hit = 100.0;
    let d = db(&c);
    let (mut s, id) = sim(&d, 1);
    s.units.get_mut(id).unwrap().shields.now = [Fixed::ZERO; 4];
    hit(&mut s, &d, id, 40.0);
    assert_eq!(hull(&s, id), 100_000.0 - 40.0, "a crew location weighs 0 without crew capacity");
    assert!(s.subsystems.get(id).is_none());
}

#[test]
fn locations_follow_their_weights() {
    let mut c = Cfg { protection: Some(1.0), crew_hit: 30.0, hull_hit: Some(50.0), hp: 1.0e9, loss: None, ..Cfg::default() };
    c.hit_percent[0] = 20.0;
    let d = db(&c);
    let (mut s, id) = sim(&d, 7);
    s.units.get_mut(id).unwrap().shields.now = [Fixed::ZERO; 4];
    let (mut hull_hits, mut crew_hits, mut engine_hits) = (0, 0, 0);
    for _ in 0..2000 {
        let (h, c0, e0) = (hull(&s, id), crew(&s, id), s.subsystems.get(id).map_or(0, |r| r.damage[0]));
        hit(&mut s, &d, id, 1.0);
        if hull(&s, id) < h { hull_hits += 1 }
        if crew(&s, id) < c0 { crew_hits += 1 }
        if s.subsystems.get(id).map_or(0, |r| r.damage[0]) > e0 { engine_hits += 1 }
        set_crew(&mut s, id, 250.0);
    }
    // 20 percent engines, 30 crew, 50 hull.
    for (got, want) in [(engine_hits, 400_i32), (crew_hits, 600), (hull_hits, 1000)] {
        assert!((got - want).abs() < 120, "{got} vs {want}");
    }
}

#[test]
fn damage_variance_is_uniform_around_the_base_and_replays_from_the_seed() {
    let mut c = Cfg { protection: Some(1.0), loss: None, ..Cfg::default() };
    c.variance = 10.0;
    let d = db(&c);
    let run = |seed| {
        let (mut s, id) = sim(&d, seed);
        s.units.get_mut(id).unwrap().shields.now = [Fixed::ZERO; 4];
        let mut taken = Vec::new();
        for _ in 0..400 {
            let before = hull(&s, id);
            hit(&mut s, &d, id, 50.0);
            taken.push(before - hull(&s, id));
        }
        (taken, s.digest())
    };
    let (a, digest_a) = run(3);
    let (b, digest_b) = run(3);
    assert_eq!((a.clone(), digest_a), (b, digest_b), "same seed, same hits");
    assert!(a.iter().all(|t| (40.0..=60.0).contains(t)));
    assert!(a.iter().any(|t| *t < 45.0) && a.iter().any(|t| *t > 55.0));
    near(a.iter().sum::<f64>() / 400.0, 50.0, 2.0);
    assert_ne!(run(4).1, digest_a);
}

#[test]
fn off_without_the_feature_a_hit_is_shields_then_hull() {
    let d = db(&Cfg { on: false, crew_hit: 100.0, ..Cfg::default() });
    let (mut s, id) = sim(&d, 1);
    hit(&mut s, &d, id, 70.0);
    assert_eq!(crew(&s, id), 250.0);
    assert_eq!(hull(&s, id), 100_000.0);
    assert_eq!(s.units.get(id).unwrap().shields.now[0], Fixed::from_int(100_000) - Fixed::from_int(70));
}

#[test]
fn the_keys_reach_the_content_hash_and_the_state_snapshots_and_replays() {
    let c = Cfg { protection: Some(1.0), crew_hit: 100.0, crew: 100.0, ..Cfg::default() };
    assert_ne!(db(&c).hash(), db(&Cfg { crew_hit: 50.0, ..c.clone() }).hash());
    assert_ne!(db(&c).hash(), db(&Cfg { variance: 2.0, ..c.clone() }).hash());
    assert_ne!(db(&c).hash(), db(&Cfg { cfg_protection: Some(0.9), ..c.clone() }).hash());
    let d = db(&c);
    let (mut s, id) = sim(&d, 1);
    s.units.get_mut(id).unwrap().shields.now = [Fixed::ZERO; 4];
    set_crew(&mut s, id, 2.0);
    hit(&mut s, &d, id, 100.0);
    assert!(s.subsystems.get(id).unwrap().derelict);
    let mut copy = Sim::from_snapshot(&s.snapshot(), Some(Arc::clone(&d))).unwrap();
    assert_eq!(copy.digest(), s.digest());
    assert!(copy.subsystems.get(id).unwrap().derelict);
    s.step(&[]);
    copy.step(&[]);
    assert_eq!(copy.digest(), s.digest());
    // The latch is in the digest.
    let (mut other, id2) = sim(&d, 1);
    other.units.get_mut(id2).unwrap().shields.now = [Fixed::ZERO; 4];
    set_crew(&mut other, id2, 0.0);
    assert_ne!(other.digest(), s.digest());
}

#[test]
fn a_crew_edit_to_zero_latches_derelict_like_a_casualty() {
    use crate::command::{Command, CommandKind, Edit};
    let d = db(&Cfg { protection: Some(1.0), crew: 100.0, ..Cfg::default() });
    let (mut s, id) = sim(&d, 1);
    let edit = |s: &mut Sim, v: f64| {
        let out = s.step(&[Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(Edit::UnitCrew(id, fx(v))) }]);
        assert!(!out.events.iter().any(|e| matches!(e, SimEvent::Rejected { .. })));
    };
    edit(&mut s, 5.0);
    assert!(s.subsystems.get(id).is_none_or(|r| !r.derelict), "5 crew is not derelict");
    edit(&mut s, 0.0);
    let row = s.subsystems.get(id).unwrap();
    assert!(row.derelict && row.off == 0b1_1100);
    let u = s.units.get(id).unwrap();
    assert!(u.flags.contains(UnitFlags::ENGINES_OFF) && u.flags.contains(UnitFlags::WEAPONS_OFF));
    assert_eq!(crew(&s, id), 0.0);
    let mut copy = Sim::from_snapshot(&s.snapshot(), Some(Arc::clone(&d))).unwrap();
    assert_eq!(copy.digest(), s.digest());
    assert!(copy.subsystems.get(id).unwrap().derelict);
    s.step(&[]);
    copy.step(&[]);
    assert_eq!(copy.digest(), s.digest());
    // The latch is in the digest: an edit that left the unit crewed differs.
    let (mut other, _) = sim(&d, 1);
    edit_other(&mut other, id);
    assert_ne!(other.digest(), s.digest());
    // A later edit above 0 clears the latch by the next tick.
    edit(&mut s, 5.0);
    s.step(&[]);
    assert!(s.subsystems.get(id).is_none_or(|r| !r.derelict));
    assert!(!s.units.get(id).unwrap().flags.contains(UnitFlags::ENGINES_OFF));
}

#[test]
fn a_crew_edit_to_zero_does_not_latch_without_the_casualty_feature() {
    use crate::command::{Command, CommandKind, Edit};
    let d = db(&Cfg { on: false, protection: Some(1.0), crew: 100.0, ..Cfg::default() });
    let (mut s, id) = sim(&d, 1);
    let out = s.step(&[Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(Edit::UnitCrew(id, fx(0.0))) }]);
    assert!(!out.events.iter().any(|e| matches!(e, SimEvent::Rejected { .. })));
    assert_eq!(crew(&s, id), 0.0);
    assert!(s.subsystems.get(id).is_none_or(|r| !r.derelict));
    assert!(!s.units.get(id).unwrap().flags.contains(UnitFlags::ENGINES_OFF));
}

fn edit_other(s: &mut Sim, id: EntityId) {
    use crate::command::{Command, CommandKind, Edit};
    s.step(&[Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(Edit::UnitCrew(id, fx(5.0))) }]);
}

/// The Armada II family: a craft that cannot die keeps its engines and a tenth of its hull, until it may
/// become derelict (the engines) or for good (the hull).
#[test]
fn the_armada_two_family_protects_the_engines_and_a_tenth_of_the_hull_of_a_craft_that_cannot_die() {
    use crate::command::{Edit, Subsystem};

    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let d = db(&Cfg { profile, hit_percent: [100.0, 0.0, 0.0, 0.0, 0.0], hp: 20.0, ..Cfg::default() });
        let (mut s, id) = sim(&d, 1);
        s.units.get_mut(id).unwrap().shields.now.fill(Fixed::ZERO);
        assert!(s.apply_edit(PlayerId::SCRIPT, &Edit::Immortal(id, true)));
        hit(&mut s, &d, id, 60.0);
        assert!(s.apply_edit(PlayerId::SCRIPT, &Edit::SubsystemDamage(id, Subsystem::Engines, fx(60.0))));
        assert_eq!(s.subsystem_state(id, Subsystem::Engines), Some((true, Fixed::ZERO)), "{profile:?}");
        assert_eq!(hull(&s, id), 100_000.0, "{profile:?}");
        assert_eq!(crew(&s, id), 250.0, "{profile:?}");

        assert!(s.apply_edit(PlayerId::SCRIPT, &Edit::Hull(id, fx(150_000.0))));
        assert_eq!(hull(&s, id), 150_000.0, "{profile:?}: a health write has no upper limit");
        for write in [Edit::Hull(id, Fixed::ZERO), Edit::Damage(id, fx(500_000.0)), Edit::HullValue(id, Fixed::ONE)] {
            s.units.get_mut(id).unwrap().hull[0] = fx(100_000.0);
            assert!(s.apply_edit(PlayerId::SCRIPT, &write));
            assert_eq!(hull(&s, id), 10_000.0, "{profile:?} {write:?}");
        }
        assert!(s.apply_edit(PlayerId::SCRIPT, &Edit::Hull(id, fx(50_000.0))));
        assert!(s.apply_edit(PlayerId::SCRIPT, &Edit::DerelictAllowed(id, true)));
        hit(&mut s, &d, id, 60.0);
        assert!(!s.subsystem_state(id, Subsystem::Engines).unwrap().0, "{profile:?}");
        hit(&mut s, &d, id, 60_000.0);
        assert_eq!(hull(&s, id), 10_000.0, "{profile:?}");
    }
}

/// The Armada II family: a hit on the hull lifts a craft that cannot die and is below a tenth of its hull to that
/// tenth; one its shields take whole leaves the hull alone. Armada I and Native never lift.
#[test]
fn a_hull_hit_lifts_a_craft_that_cannot_die_to_a_tenth_of_its_hull() {
    use crate::command::Edit;

    for profile in Profile::ALL {
        let d = db(&Cfg { profile, hull_hit: Some(100.0), cfg_protection: Some(1.0), loss: None, ..Cfg::default() });
        let (mut s, id) = sim(&d, 1);
        assert!(s.apply_edit(PlayerId::SCRIPT, &Edit::Immortal(id, true)));
        s.units.get_mut(id).unwrap().hull[0] = fx(4_000.0);
        if profile != Profile::Sta1Classic {
            hit(&mut s, &d, id, 60.0);
            assert_eq!(hull(&s, id), 4_000.0, "{profile:?}: the shields took it");
        }
        s.units.get_mut(id).unwrap().shields.now.fill(Fixed::ZERO);
        let event = hit(&mut s, &d, id, 60.0);
        let lifts = profile.is_armada2();
        assert_eq!(hull(&s, id) == 10_000.0, lifts, "{profile:?}");
        if lifts {
            assert!(matches!(event, SimEvent::Hit { hull: Fixed::ZERO, .. }), "{profile:?}: it lost nothing, {event:?}");
        } else {
            assert!(hull(&s, id) < 4_000.0, "{profile:?}");
        }
    }
}

/// Elsewhere a craft that cannot die goes down to one point, and Native's engines take the hits.
#[test]
fn outside_the_armada_two_family_a_craft_that_cannot_die_keeps_one_point() {
    use crate::command::Edit;

    for profile in [Profile::Sta1Classic, Profile::Native] {
        let d = db(&Cfg { profile, hit_percent: [100.0, 0.0, 0.0, 0.0, 0.0], hp: 20.0, ..Cfg::default() });
        let (mut s, id) = sim(&d, 1);
        assert!(s.apply_edit(PlayerId::SCRIPT, &Edit::Immortal(id, true)));
        assert!(s.apply_edit(PlayerId::SCRIPT, &Edit::Damage(id, fx(500_000.0))));
        assert_eq!(hull(&s, id), 1.0, "{profile:?}");
    }
}

/// The Armada II family: no timed effect switches off the engines of a craft that cannot die, even one
/// that may become derelict; its other systems go off.
#[test]
fn a_timed_effect_leaves_the_engines_of_a_craft_that_cannot_die_running() {
    use crate::command::{Edit, Subsystem};

    for profile in Profile::ALL {
        for derelict in [false, true] {
            let d = db(&Cfg { profile, hp: 20.0, ..Cfg::default() });
            let (mut s, id) = sim(&d, 1);
            assert!(s.apply_edit(PlayerId::SCRIPT, &Edit::DerelictAllowed(id, derelict)));
            for cannot_die in [false, true] {
                assert!(s.apply_edit(PlayerId::SCRIPT, &Edit::Immortal(id, cannot_die)));
                let until = s.clock + 20;
                s.specials.hold_a2_for_test(id, Subsystem::Engines, until);
                s.specials.hold_a2_for_test(id, Subsystem::Sensors, until);
                s.step(&[]);
                let on = |sub| s.subsystem_state(id, sub).unwrap().0;
                assert_eq!(on(Subsystem::Engines), cannot_die && profile.is_armada2(), "{profile:?} derelict {derelict}, cannot die {cannot_die}");
                assert!(!on(Subsystem::Sensors), "{profile:?}");
            }
        }
    }
}

#[test]
fn armada_one_scripted_hits_bypass_health_and_use_critical_and_system_rules() {
    use crate::command::{Command, CommandKind, Edit, Subsystem};

    let db = db(&Cfg {
        profile: Profile::Sta1Classic,
        hp: 70.0,
        crew_loss: [0.0, 10.0, 0.0, 0.0, 0.0],
        ..Cfg::default()
    });
    let (mut sim, id) = sim(&db, 3);
    let hit = |seq, system| Command {
        player: PlayerId::SCRIPT, seq,
        kind: CommandKind::Edit(Edit::A1Destroy { id, system }),
    };
    let immortal = |seq, on| Command {
        player: PlayerId::SCRIPT, seq, kind: CommandKind::Edit(Edit::Immortal(id, on)),
    };

    sim.step(&[immortal(0, true), hit(1, None), hit(2, Some(Subsystem::Engines))]);
    assert_eq!(sim.subsystem_state(id, Subsystem::Engines), Some((true, Fixed::ZERO)));
    assert!(sim.dying_ends(id).is_none());

    let health = sim.view().unit(id).unwrap().hull;
    sim.step(&[hit(3, Some(Subsystem::Weapons))]);
    // Off, its points gone but the first tick of the passive repair.
    let (on, damage) = sim.subsystem_state(id, Subsystem::Weapons).unwrap();
    assert!(!on && damage > fx(69.9) && damage <= fx(70.0), "{damage:?}");
    assert_eq!(crew(&sim, id), 224.0);
    assert_eq!(sim.view().unit(id).unwrap().hull, health);
    sim.step(&[hit(4, Some(Subsystem::Sensors))]);
    let view = sim.view();
    assert_eq!(view.sensor_range_overrides, [(id, Fixed::ZERO)]);
    let mut restored = Sim::from_snapshot(&sim.snapshot(), Some(db)).unwrap();
    let order = [immortal(5, false), hit(6, None)];
    let live = sim.step(&order);
    let back = restored.step(&order);
    assert_eq!(live.view.digest, back.view.digest);
    assert_eq!(live.events, back.events);
    assert!(live.events.iter().any(|e| matches!(e, SimEvent::Dying { id: victim, .. } | SimEvent::Destroyed { id: victim, .. } if *victim == id)));
}

// Hit locations rolled when the shot is made, and the facing blend
// (`sta_content::target_hardpoints`; read from the executable, static).

use sta_content::target_hardpoints::{AimLocation, HitHardpoints};

/// A hit that carries the location rolled when its shot was made.
fn aimed_hit(sim: &mut Sim, db: &ContentDb, target: EntityId, damage: f64, at: AimLocation) {
    let mut events = vec![SimEvent::Hit { target, by: EntityId(999), weapon: ContentKey(0), facing: 0, shield: Fixed::ZERO, hull: fx(damage), at: Vec3::ZERO }];
    let mut ctx = Ctx { upgrades: &Default::default(), subsystems: &mut sim.subsystems, rng: &mut sim.rng, switches: &sim.switches, colonies: &mut sim.colonies, holds: None };
    let rules = [(0, super::damage::ImpactRule::Aimed(Fixed::ONE, at))];
    super::damage::apply(&mut sim.units, db, &mut events, 0, &mut ctx, &mut sim.zero_shield_holds, sim.tick, &sim.specials, &rules);
}

#[test]
fn a_hit_lands_on_the_location_its_shot_rolled_when_it_was_made() {
    // Every weight on the hull: only the carried location can put the hit on the weapons.
    let c = Cfg { protection: Some(1.0), hp: 60.0, loss: None, hull_hit: Some(100.0), ..Cfg::default() };
    let d = db(&c);
    let (mut s, id) = sim(&d, 1);
    s.units.get_mut(id).unwrap().shields.now = [Fixed::ZERO; 4];
    aimed_hit(&mut s, &d, id, 25.0, AimLocation::System(1));
    assert_eq!(hull(&s, id), 100_000.0);
    assert_eq!(s.subsystem_state(id, crate::command::Subsystem::Weapons).unwrap().1, Fixed::from_int(25));
}

#[test]
fn a_carried_location_whose_system_died_on_the_way_goes_to_the_hull() {
    let mut c = Cfg { protection: Some(1.0), crew: 115.0, hp: 60.0, loss: None, ..Cfg::default() };
    c.hit_percent[1] = 100.0;
    c.crew_loss[1] = 2.0;
    let d = db(&c);
    let (mut s, id) = sim(&d, 1);
    s.units.get_mut(id).unwrap().shields.now = [Fixed::ZERO; 4];
    hit(&mut s, &d, id, 60.0);
    let crew_after_death = crew(&s, id);
    aimed_hit(&mut s, &d, id, 10.0, AimLocation::System(1));
    near(100_000.0 - hull(&s, id), 10.0, 0.001);
    assert_eq!(crew(&s, id), crew_after_death, "the system's death costs crew once");
}

fn v3(x: f64, y: f64, z: f64) -> Vec3 {
    Vec3 { x: fx(x), y: fx(y), z: fx(z) }
}

/// A target at the origin facing +z with an engines node 10 ahead and a weapons node 10 behind.
fn blend_target() -> (crate::world::Entity, UnitDef) {
    let c = Cfg { hp: 60.0, hit_percent: [10.0, 10.0, 0.0, 0.0, 0.0], hull_hit: Some(80.0), ..Cfg::default() };
    let d = db(&c);
    let (s, id) = sim(&d, 1);
    let mut def = d.unit(d.key("ship").unwrap()).unwrap().clone();
    def.hit_hardpoints = HitHardpoints { locations: Default::default(), ..Default::default() };
    def.hit_hardpoints.locations[0] = vec![v3(0.0, 0.0, 10.0)];
    def.hit_hardpoints.locations[1] = vec![v3(0.0, 0.0, -10.0)];
    (s.units.get(id).unwrap().clone(), def)
}

#[test]
fn facing_shares_follow_the_distance_from_the_firing_node() {
    let (t, mut def) = blend_target();
    // Distances 10 and 30, falloff 3: weights 1/3 and 1/23, shares 23/26 and 3/26.
    let shares = super::casualty::facing_shares(v3(0.0, 0.0, 20.0), &t, &def.hit_hardpoints, Fixed::from_int(3));
    near(num(shares[0]), 23.0 / 26.0, 1e-6);
    near(num(shares[1]), 3.0 / 26.0, 1e-6);
    // The crew location's list never takes part; the hull location's list does.
    def.hit_hardpoints.locations[5] = vec![v3(0.0, 0.0, 19.0)];
    def.hit_hardpoints.locations[6] = vec![v3(0.0, 0.0, 10.0)];
    let shares = super::casualty::facing_shares(v3(0.0, 0.0, 20.0), &t, &def.hit_hardpoints, Fixed::from_int(3));
    assert_eq!(shares[5], Fixed::ZERO);
    near(num(shares[6]), num(shares[0]), 1e-6);
}

#[test]
fn the_facing_blend_moves_weight_towards_the_systems_near_the_shooter() {
    let (t, def) = blend_target();
    let row = Default::default();
    let shares = super::casualty::facing_shares(v3(0.0, 0.0, 20.0), &t, &def.hit_hardpoints, Fixed::from_int(3));
    let facing = Some(super::casualty::Facing { weight: fx(0.2), shares });
    // Engines 0.8 x 10 + 20 x 23/26 = 25.69, weapons (rolled after the empty life support)
    // 8 + 20 x 3/26 = 10.31; the hull takes the rest.
    let roll = |facing, r: u64| super::casualty::roll_with(&t, &def, &row, facing, r);
    assert_eq!(roll(facing, 25), AimLocation::System(0));
    assert_eq!(roll(facing, 26), AimLocation::System(1));
    assert_eq!(roll(facing, 37), AimLocation::Hull);
    // Without the blend the percentages alone: engines to 10, weapons to 20.
    assert_eq!(roll(None, 25), AimLocation::Hull);
    assert_eq!(roll(None, 15), AimLocation::System(1));
}

#[test]
fn without_aim_nodes_the_facing_part_goes_to_the_hull() {
    let (t, mut def) = blend_target();
    def.hit_hardpoints = HitHardpoints::default();
    let row = Default::default();
    let shares = super::casualty::facing_shares(v3(0.0, 0.0, 20.0), &t, &def.hit_hardpoints, Fixed::from_int(3));
    let facing = Some(super::casualty::Facing { weight: fx(0.2), shares });
    // Engines and weapons 8 each: 0 to 16, the hull from there.
    assert_eq!(super::casualty::roll_with(&t, &def, &row, facing, 17), AimLocation::Hull);
    assert_eq!(super::casualty::roll_with(&t, &def, &row, None, 17), AimLocation::System(1));
}

/// The blend starts from weights that make the whole roll, whatever the class's percentages add up to.
#[test]
fn the_facing_blend_starts_from_the_scaled_weights() {
    let (t, mut def) = blend_target();
    def.hit_hardpoints = HitHardpoints::default();
    def.casualty.system_hit_percent = [fx(50.0), Fixed::ZERO, Fixed::ZERO, Fixed::ZERO, Fixed::ZERO];
    def.casualty.hull_hit_percent = None;
    let shares = super::casualty::facing_shares(v3(0.0, 0.0, 20.0), &t, &def.hit_hardpoints, Fixed::from_int(3));
    let facing = Some(super::casualty::Facing { weight: fx(0.2), shares });
    // Engines 50 against a full hull share are 33.33 of the roll, 26.67 after the blend.
    let row = Default::default();
    assert_eq!(super::casualty::roll_with(&t, &def, &row, facing, 26), AimLocation::System(0));
    assert_eq!(super::casualty::roll_with(&t, &def, &row, facing, 27), AimLocation::Hull);
}

#[test]
fn an_armada_two_shot_rolls_its_hit_location_when_it_fires() {
    use sta_content::def::Hardpoint;
    use sta_content::DefRef;
    let mut features = Profile::Sta2Classic.features();
    features.crew_loss_on_hit = true;
    let mut u = UnitDef::new("ship", "craft");
    u.hull = Fixed::from_int(100_000);
    u.crew = Fixed::from_int(100);
    u.maximum_crew = Some(Fixed::from_int(100));
    u.system_hit_points = [Fixed::from_int(1000); 5];
    u.casualty.system_hit_percent[1] = Fixed::from_int(100);
    u.hardpoints = vec![Hardpoint { weapon: DefRef::new("gun"), node: "root".into(), arc: None }];
    u.sensor = Fixed::from_int(2000);
    u.radius = Fixed::from_int(12);
    let mut w = WeaponDef::new("gun", "phaser", WeaponKind::Beam);
    w.damage = Fixed::from_int(5);
    w.range = Fixed::from_int(1000);
    w.refire = 30;
    let mut rules = Rules::default();
    rules.cfg.shield_damage_protection = Some(Fixed::ONE);
    let d = Arc::new(ContentDb::builder().profile(Profile::Sta2Classic).features(features).unit(u).weapon(w).build().unwrap().with_rules(rules));
    let seat = |id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control: Control::Idle };
    let mut s = Sim::from_setup(&GameSetup { seed: 3, map: Arc::new(MapDef::empty()), content: Arc::clone(&d), players: vec![seat(0), seat(1)], options: GameOptions::default() });
    let ship = d.key("ship").unwrap();
    let a = s.spawn_def(ship, PlayerId(0), Vec3::ZERO, (Fixed::ZERO, Fixed::ONE)).unwrap();
    let b = s.spawn_def(ship, PlayerId(1), v3(0.0, 0.0, 200.0), (Fixed::ZERO, Fixed::ONE)).unwrap();
    let order = crate::command::Command { player: PlayerId(0), seq: 0, kind: crate::command::CommandKind::Order(crate::command::Order::Attack { units: vec![a], target: b }) };
    let mut rolled = None;
    for tick in 0..200 {
        let cmds = if tick == 0 { vec![order.clone()] } else { Vec::new() };
        for e in s.step(&cmds).events {
            if let SimEvent::HitLocationRolled { shooter, target, location, .. } = e && shooter == a && target == b {
                rolled.get_or_insert(location);
            }
        }
        if rolled.is_some() && s.subsystem_state(b, crate::command::Subsystem::Weapons).is_some_and(|(_, d)| d > Fixed::ZERO) {
            break;
        }
    }
    assert_eq!(rolled, Some(AimLocation::System(1).index()), "the shot rolls the weapons, the only system with weight");
    assert!(s.subsystem_state(b, crate::command::Subsystem::Weapons).unwrap().1 > Fixed::ZERO, "and its hit lands there");
}

#[test]
fn an_invincible_class_takes_no_damage_and_ignores_hull_decreases() {
    use crate::command::Edit;

    let cfg = Cfg { profile: Profile::Fo4, crew_hit: 100.0, hit_percent: [100.0; 5], hp: 10.0, ..Cfg::default() };
    let shields = |sim: &Sim, id| sim.units.get(id).unwrap().shields.now;
    // Without the flag the same hits take shields, hull and crew.
    let plain = db(&cfg);
    let (mut game, id) = sim(&plain, 4);
    let before = shields(&game, id);
    hit(&mut game, &plain, id, 150_000.0);
    assert!((hull(&game, id) < 100_000.0 || crew(&game, id) < 250.0) && shields(&game, id) != before);

    let flagged = db(&Cfg { invincible: true, ..cfg });
    let (mut sim, id) = sim(&flagged, 4);
    let before = shields(&sim, id);
    for _ in 0..3 {
        hit(&mut sim, &flagged, id, 150_000.0);
    }
    assert_eq!((hull(&sim, id), crew(&sim, id), shields(&sim, id)), (100_000.0, 250.0, before), "no allocation at all");
    assert!(sim.subsystem_state(id, crate::command::Subsystem::Engines).unwrap().0, "no system damage");
    assert!(sim.apply_edit(PlayerId::SCRIPT, &Edit::Damage(id, fx(500_000.0))));
    assert!(sim.apply_edit(PlayerId::SCRIPT, &Edit::Hull(id, fx(10.0))));
    assert_eq!(hull(&sim, id), 100_000.0, "a decrease is dropped");
    assert!(sim.apply_edit(PlayerId::SCRIPT, &Edit::Hull(id, fx(100_000.0))));
    assert!(sim.units.contains(id), "it stays in play and targetable");
}

/// The invincible flag is read by the damage routine and the health setter only: a script's
/// explode call still ends an invincible class (read from the executable, static).
#[test]
fn an_invincible_class_still_explodes_on_a_script_explode() {
    use crate::command::Edit;
    let flagged = db(&Cfg { profile: Profile::Fo4, invincible: true, ..Cfg::default() });
    let (mut sim, id) = sim(&flagged, 4);
    assert!(sim.apply_edit(PlayerId::SCRIPT, &Edit::Kill(id)));
    sim.step(&[]);
    assert!(sim.units.get(id).is_none_or(|u| u.flags.contains(crate::view::UnitFlags::DYING)), "it explodes");
}

/// A unit of `c` and its definition, for rolls on a given draw.
fn roll_target(c: &Cfg) -> (crate::world::Entity, UnitDef) {
    let d = db(c);
    let (s, id) = sim(&d, 1);
    (s.units.get(id).unwrap().clone(), d.unit(d.key("ship").unwrap()).unwrap().clone())
}

#[test]
fn an_absent_hull_percent_is_a_full_share_and_the_weights_fill_the_whole_roll() {
    let mut c = Cfg { hp: 60.0, hull_hit: None, ..Cfg::default() };
    c.hit_percent[0] = 50.0;
    let (t, def) = roll_target(&c);
    let row = Default::default();
    // Engines 50 against a full hull share: a third of the roll, not half.
    assert_eq!(super::casualty::roll_with(&t, &def, &row, None, 33), AimLocation::System(0));
    assert_eq!(super::casualty::roll_with(&t, &def, &row, None, 34), AimLocation::Hull);
    // The roll is a whole-number percentile: only the draw's last two digits count.
    assert_eq!(super::casualty::roll_with(&t, &def, &row, None, 4_033), AimLocation::System(0));
}

#[test]
fn the_crew_weight_is_cut_to_a_whole_number_after_scaling() {
    // Crew 3 against hull 37 scales to 7.5, cut to 7: a draw of 7 lands on the hull.
    let c = Cfg { crew_hit: 3.0, hull_hit: Some(37.0), ..Cfg::default() };
    let (t, def) = roll_target(&c);
    let row = Default::default();
    assert_eq!(super::casualty::roll_with(&t, &def, &row, None, 6), AimLocation::Crew);
    assert_eq!(super::casualty::roll_with(&t, &def, &row, None, 7), AimLocation::Hull);
}

#[test]
fn a_derelict_keeps_its_crew_weight_and_a_crew_hit_there_does_nothing() {
    let c = Cfg { protection: Some(1.0), crew: 100.0, crew_hit: 50.0, hull_hit: Some(50.0), ..Cfg::default() };
    let (t, def) = roll_target(&c);
    let row = super::damage::SubsystemRow { derelict: true, ..Default::default() };
    assert_eq!(super::casualty::roll_with(&t, &def, &row, None, 10), AimLocation::Crew);
    // On the derelict, hits that land on the crew change nothing.
    let d = db(&c);
    let (mut s, id) = sim(&d, 3);
    s.units.get_mut(id).unwrap().shields.now = [Fixed::ZERO; 4];
    set_crew(&mut s, id, 0.5);
    for _ in 0..20 {
        if s.subsystems.get(id).is_some_and(|r| r.derelict) {
            break;
        }
        hit(&mut s, &d, id, 10.0);
    }
    assert!(s.subsystems.get(id).unwrap().derelict, "a crew hit latched it");
    let mut crew_hits = 0;
    for _ in 0..40 {
        let before = hull(&s, id);
        hit(&mut s, &d, id, 10.0);
        if hull(&s, id) == before {
            crew_hits += 1;
        }
        assert_eq!(crew(&s, id), 0.0);
    }
    assert!(crew_hits > 0, "some hits rolled the crew and did nothing");
}

#[test]
fn with_the_blend_an_out_of_action_system_hands_its_facing_share_on_in_equal_parts() {
    let (t, def) = blend_target();
    let mut row = super::damage::SubsystemRow::default();
    row.damage[1] = def.system_hit_points[1].to_bits();
    row.set_destroyed(1, true);
    let shares = super::casualty::facing_shares(v3(0.0, 0.0, 20.0), &t, &def.hit_hardpoints, Fixed::from_int(3));
    let facing = Some(super::casualty::Facing { weight: fx(0.2), shares });
    // Without the dead weapons, engines 10 and hull 80 scale to 11.11 and 88.89. The weapons get 20 x 3/26 = 2.31
    // from the blend, which goes in sixths of 0.38 to the hull, the four working systems and the crew: engines
    // 0.8 x 11.11 + 17.69 + 0.38 = 26.97, life support to 27.35, shield generator to 27.74, sensors to 28.12, crew
    // to 28.50.
    let roll = |r: u64| super::casualty::roll_with(&t, &def, &row, facing, r);
    assert_eq!(roll(26), AimLocation::System(0));
    assert_eq!(roll(27), AimLocation::System(3));
    assert_eq!(roll(28), AimLocation::System(4));
    assert_eq!(roll(29), AimLocation::Hull);
    // A unit with no crew now shares in fifths of 0.46: engines to 27.04.
    let mut empty = t.clone();
    empty.crew = Some([Fixed::ZERO, fx(250.0)]);
    assert_eq!(super::casualty::roll_with(&empty, &def, &row, facing, 27), AimLocation::System(0));
}

#[test]
fn a_system_switched_on_at_zero_hit_points_weighs_in_the_armada_two_roll() {
    let (t, def) = blend_target();
    // Weapons at zero hit points, on, with no destroyed latch (a script's raw switch-on).
    let mut row = super::damage::SubsystemRow::default();
    row.damage[1] = Fixed::from_int(60).to_bits();
    // The Armada II family: engines 0 to 10, weapons 10 to 20, the hull the rest.
    assert_eq!(super::casualty::roll_in(&t, &def, &row, None, 0b1_1111, 15), AimLocation::System(1));
    // Elsewhere the system counts as dead: engines 10 and hull 80 scale to the whole roll.
    assert_eq!(super::casualty::roll_in(&t, &def, &row, None, 0, 15), AimLocation::Hull);
}

#[test]
fn a_carried_hit_on_a_system_switched_on_at_zero_takes_it_out_again_with_its_crew_loss() {
    let mut c = Cfg { protection: Some(1.0), crew: 115.0, hp: 60.0, loss: None, ..Cfg::default() };
    c.hit_percent[1] = 100.0;
    c.crew_loss[1] = 2.0;
    let d = db(&c);
    let (mut s, id) = sim(&d, 1);
    s.units.get_mut(id).unwrap().shields.now = [Fixed::ZERO; 4];
    s.subsystems.edit(id, |r| r.damage[1] = Fixed::from_int(60).to_bits());
    let before = crew(&s, id);
    aimed_hit(&mut s, &d, id, 10.0, AimLocation::System(1));
    assert!(!s.subsystem_state(id, crate::command::Subsystem::Weapons).unwrap().0, "switched off again");
    assert!(s.subsystems.get(id).unwrap().destroyed(1), "latched until repair makes it whole");
    assert!(crew(&s, id) < before, "with its crew loss");
    near(100_000.0 - hull(&s, id), 10.0, 0.001);
}

#[test]
fn a_system_on_at_zero_under_a_timed_disable_weighs_nothing() {
    let (t, def) = blend_target();
    let mut row = super::damage::SubsystemRow::default();
    row.damage[1] = Fixed::from_int(60).to_bits();
    // The weapons held by a timed disable: their bit is clear, so they weigh nothing.
    assert_eq!(super::casualty::roll_in(&t, &def, &row, None, 0b1_1101, 15), AimLocation::Hull);
}

#[test]
fn zero_weighs_leaves_out_a_timed_disable_and_every_other_profile() {
    let mut c = Cfg::default();
    let d = db(&c);
    let (mut s, id) = sim(&d, 1);
    assert_eq!(super::casualty::zero_weighs(&d, Some(s.system_holds()), id), 0b1_1111);
    s.specials.hold_a2_for_test(id, crate::command::Subsystem::Weapons, s.clock + 100);
    assert_eq!(super::casualty::zero_weighs(&d, Some(s.system_holds()), id), 0b1_1101);
    c.profile = Profile::Native;
    assert_eq!(super::casualty::zero_weighs(&db(&c), None, id), 0);
}

/// Aim nodes hang off a pitched target's hull: its nose node rises toward a shooter above, so
/// the facing blend favours it, and a shot aimed at it goes to the tilted point.
#[test]
fn aim_nodes_tilt_with_a_pitched_target() {
    use crate::kinematics::attitude::Attitude;
    let (mut t, def) = blend_target();
    let above = v3(0.0, 20.0, 0.0);
    let level = super::casualty::facing_shares(above, &t, &def.hit_hardpoints, Fixed::from_int(3));
    near(num(level[0]), num(level[1]), 1e-6);
    t.attitude = Some(Attitude { pitch: fx(0.5), ..Attitude::default() });
    let pitched = super::casualty::facing_shares(above, &t, &def.hit_hardpoints, Fixed::from_int(3));
    assert!(pitched[0] > pitched[1], "the raised nose node is nearer the shooter");

    let mut u = UnitDef::new("ship", "craft");
    u.hit_hardpoints.locations[0] = vec![v3(0.0, 0.0, 10.0)];
    let d = ContentDb::builder().profile(Profile::Sta2Classic).unit(u).build().unwrap();
    t.def = d.key("ship").unwrap();
    let at = super::casualty::aim_offset(&d, AimLocation::System(0), Some(0), &t);
    assert!(at.y > fx(4.0), "the aim point rises with the nose: {at:?}");
}

/// Fleet Operations hooks, `damageMode`: 1 sends all damage past the shields, 2 keeps all of it from what is behind
/// them, both the part that bleeds through and what is more than the shields hold. Read from the hooks and the
/// executable, static.
#[test]
fn damage_mode_sends_a_hit_to_the_hull_or_to_the_shields_alone() {
    const FULL: f64 = 100_000.0;
    for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        // The shields before a hit of 70, of which the shields can stop 56; what shields and hull lose.
        for (mode, before, shield_loss, hull_loss) in [
            (0, FULL, 56.0, 14.0), (0, 20.0, 20.0, 50.0), (0, 0.0, 0.0, 70.0),
            (1, FULL, 0.0, 70.0), (1, 20.0, 0.0, 70.0), (1, 0.0, 0.0, 70.0),
            (2, FULL, 56.0, 0.0), (2, 20.0, 20.0, 0.0), (2, 0.0, 0.0, 0.0),
        ] {
            let d = db(&Cfg { profile, damage_mode: mode, hull_hit: Some(100.0), loss: None, ..Cfg::default() });
            let (mut s, id) = sim(&d, 1);
            s.units.get_mut(id).unwrap().shields.now[0] = fx(before);
            hit(&mut s, &d, id, 70.0);
            near(before - num(s.units.get(id).unwrap().shields.now[0]), shield_loss, 0.001);
            near(FULL - hull(&s, id), hull_loss, 0.001);
        }
        // Neither the crew nor a system behind empty shields is hurt either.
        for (mode, hurt) in [(0, true), (2, false)] {
            let base = Cfg { profile, damage_mode: mode, loss: None, hp: 14.0, ..Cfg::default() };
            for c in [Cfg { crew_hit: 100.0, ..base.clone() }, Cfg { hit_percent: [100.0, 0.0, 0.0, 0.0, 0.0], ..base }] {
                let d = db(&c);
                let (mut s, id) = sim(&d, 1);
                s.units.get_mut(id).unwrap().shields.now[0] = Fixed::ZERO;
                hit(&mut s, &d, id, 70.0);
                let system = s.subsystems.get(id).is_some_and(|row| row.damage[0] != 0);
                assert_eq!(crew(&s, id) < 250.0 || system, hurt, "{profile:?}: damageMode {mode}");
            }
        }
    }
}

/// A lethal hit that names a shooter is that shooter's kill, also when the shooter is gone; one by nobody (a storm no
/// weapon made) names no killer, so that the kill falls to the victim's last attacker. Before: the killer was "nobody".
#[test]
fn a_kill_by_a_hit_of_nobody_names_no_killer() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4, Profile::Native] {
        let d = db(&Cfg { profile, on: false, ..Cfg::default() });
        for (by, killer) in [(EntityId::NONE, None), (EntityId(999), Some(EntityId(999)))] {
            let (mut s, id) = sim(&d, 1);
            s.units.get_mut(id).unwrap().shields.now = [Fixed::ZERO; 4];
            let mut events = vec![SimEvent::Hit { target: id, by, weapon: ContentKey::NONE, facing: 0, shield: Fixed::ZERO, hull: fx(500_000.0), at: Vec3::ZERO }];
            let mut ctx = Ctx { upgrades: &Default::default(), subsystems: &mut s.subsystems, rng: &mut s.rng, switches: &s.switches, colonies: &mut s.colonies, holds: None };
            let killed = super::damage::apply(&mut s.units, &d, &mut events, 0, &mut ctx, &mut s.zero_shield_holds, s.tick, &s.specials, &[]);
            assert_eq!(killed, [(id, killer)], "{profile:?}");
        }
    }
}

/// A craft with shield sectors of its own: a hit from no known side takes from the whole charge in the Armada II family,
/// every sector its share, and the shields are down only when all of them are empty. A shot whose shooter is there, and
/// Native, take from the sector it lands on. Before: always that one sector, which reported the shields down.
#[test]
fn a_hit_from_no_known_side_drains_every_shield_sector() {
    use super::damage::ImpactRule;

    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4, Profile::Native] {
        let mut features = profile.features();
        features.directional_shields = true;
        // The simple hit rule, so the shields take all they can.
        features.crew_loss_on_hit = false;
        let mut ship = UnitDef::new("ship", "craft");
        ship.hull = Fixed::from_int(1000);
        ship.shields.max = Fixed::from_int(100);
        ship.shield_facings = Some([40, 20, 20, 20].map(Fixed::from_int));
        let d = Arc::new(ContentDb::builder().profile(profile).features(features).unit(ship)
            .weapon(WeaponDef::new("gun", "phaser", WeaponKind::Beam)).build().unwrap());
        let gun = d.key("gun").unwrap();
        // The sectors after a hit of `damage` on the bow, and whether it reported the shields down.
        let after = |damage: f64, by_shooter: bool, weapon: ContentKey, blast: bool| {
            let (mut s, id) = sim(&d, 1);
            let ship = s.units.get(id).unwrap().def;
            let shooter = s.spawn_def(ship, PlayerId(0), Vec3 { x: Fixed::ZERO, y: Fixed::ZERO, z: Fixed::from_int(200) }, (Fixed::ZERO, Fixed::ONE)).unwrap();
            let by = if by_shooter { shooter } else { EntityId(999) };
            let mut events = vec![SimEvent::Hit { target: id, by, weapon, facing: 0, shield: Fixed::ZERO, hull: fx(damage), at: Vec3::ZERO }];
            let rules: Vec<_> = blast.then_some((0, ImpactRule::Blast(PHASER, None, None))).into_iter().collect();
            let mut ctx = Ctx { upgrades: &Default::default(), subsystems: &mut s.subsystems, rng: &mut s.rng, switches: &s.switches, colonies: &mut s.colonies, holds: None };
            super::damage::apply(&mut s.units, &d, &mut events, 0, &mut ctx, &mut s.zero_shield_holds, s.tick, &s.specials, &rules);
            let down = events.iter().any(|e| matches!(e, SimEvent::ShieldsDown { .. }));
            (s.units.get(id).unwrap().shields.now.map(num), down)
        };
        let family = profile.is_armada2();
        let spread = |damage: f64| if family { ([40.0, 20.0, 20.0, 20.0].map(|now| now * (1.0 - damage / 100.0)), false) } else { ([(40.0 - damage).max(0.0), 20.0, 20.0, 20.0], damage >= 40.0) };
        for damage in [10.0, 50.0] {
            for (by_shooter, weapon, blast) in [(false, gun, false), (true, ContentKey::NONE, false), (true, gun, true)] {
                let (now, down) = after(damage, by_shooter, weapon, blast);
                let (want, want_down) = spread(damage);
                assert!(now.iter().zip(want).all(|(a, b)| (a - b).abs() < 0.001), "{profile:?} {damage} {by_shooter} {blast}: {now:?}");
                assert_eq!(down, want_down, "{profile:?} {damage} {by_shooter} {blast}");
            }
        }
        let (now, down) = after(50.0, true, gun, false);
        assert_eq!((now, down), ([0.0, 20.0, 20.0, 20.0], true), "{profile:?}: a placed shot takes its sector");
        if family {
            assert_eq!(after(150.0, false, gun, false), ([0.0; 4], true), "{profile:?}: all of them empty");
        }
    }
}
