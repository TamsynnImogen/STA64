//! Tests for AI-controlled craft retreat-to-repair (`retreatStrength`, `crewRetreatRatio`,
//! `crewRedStatus`) across Armada I, stock Armada II, and the Fleet Operations hook profiles.

use std::sync::Arc;

use sta_content::{ContentDb, MapDef, Profile, RaceBoarding, RaceRepair, StartPos, UnitDef};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3, TICK_HZ};

use crate::command::{AlertState, Command, CommandKind, Edit, Order, Subsystem, SystemField};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, WorldSource};

const AHEAD: (Fixed, Fixed) = (Fixed::ZERO, Fixed::ONE);

fn v(x: i32, z: i32) -> Vec3 {
    Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::from_int(z) }
}

fn fx(x: f64) -> Fixed {
    Fixed::from_f64(x)
}

fn make_db(
    profile: Profile,
    boarding: RaceBoarding,
    repair: RaceRepair,
    patch: impl Fn(&mut UnitDef),
) -> Arc<ContentDb> {
    let fake = sta_content::fake::db();
    let mut rules = fake.rules().clone();
    rules = rules
        .with_race_boarding(vec![("fx".into(), boarding)])
        .with_race_repairs(vec![("fx".into(), repair)]);
    let mut b = ContentDb::builder().profile(profile).features(profile.features());
    for w in fake.weapons() {
        b = b.weapon(w.clone());
    }
    for u in fake.units() {
        let mut u = u.clone();
        match u.odf.as_str() {
            "fx_yard" => u.repair.repair_facility = Some(true),
            "fx_cruiser" => {
                u.hull = Fixed::from_int(1000);
                u.shields.max = Fixed::from_int(200);
                u.shields.recharge = Fixed::ZERO;
                u.crew = Fixed::from_int(100);
                u.race = "fx".into();
            }
            _ => {}
        }
        patch(&mut u);
        b = b.unit(u);
    }
    Arc::new(b.build().unwrap().with_rules(rules))
}

fn make_sim(db: Arc<ContentDb>, p1_control: Control, starts: Vec<StartPos>) -> Sim {
    let mut map = MapDef::empty();
    map.starts = starts;
    let players = vec![
        PlayerSetup { id: PlayerId(1), team: TeamId(1), race: "fx".into(), control: p1_control },
        PlayerSetup { id: PlayerId(2), team: TeamId(2), race: "fx".into(), control: Control::Human },
    ];
    Sim::from_setup(&GameSetup {
        seed: 7,
        map: Arc::new(map),
        content: db,
        players,
        options: GameOptions::default(),
    })
}

fn stamp_hit(sim: &mut Sim, target: EntityId) {
    let tick = sim.clock;
    sim.alerts.stamp(target, tick);
}

fn order_attack(sim: &mut Sim, owner: PlayerId, ship: EntityId, enemy: EntityId) {
    let c = Command {
        player: owner,
        seq: 1,
        kind: CommandKind::Order(Order::Attack { units: vec![ship], target: enemy }),
    };
    sim.step(&[c]);
}

#[test]
fn shield_branch_retreats_attacking_ai_craft_when_hit_recently_and_below_retreat_strength() {
    let db = make_db(
        Profile::Sta2Classic,
        RaceBoarding { retreat_strength: fx(0.30), crew_retreat_ratio: fx(0.15), ..RaceBoarding::default() },
        RaceRepair::default(),
        |_| {},
    );
    let mut sim = make_sim(Arc::clone(&db), Control::Ai(String::new()), Vec::new());
    let yard = sim.spawn_def(db.key("fx_yard").unwrap(), PlayerId(1), v(0, 0), (Fixed::ZERO, Fixed::ONE)).unwrap();
    let ship = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(1), v(0, 600), (Fixed::ZERO, Fixed::ONE)).unwrap();
    let enemy = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(2), v(0, 2000), (Fixed::ZERO, Fixed::ONE)).unwrap();

    // Below retreatStrength (20% < 30%) but NOT hit recently: attacking craft stays in combat.
    sim.unit_mut(ship).unwrap().shields.now[0] = Fixed::from_int(40);
    order_attack(&mut sim, PlayerId(1), ship, enemy);
    sim.step(&[]);
    assert_eq!(sim.repairs().yard_of(ship), None, "no recent enemy hit");

    // Stamp an enemy hit: next tick retreats to the yard.
    stamp_hit(&mut sim, ship);
    sim.step(&[]);
    assert_eq!(sim.repairs().yard_of(ship), Some(yard), "hit within 1 s and shields < retreatStrength");
}

#[test]
fn fo_hooks_measure_hull_when_max_hull_at_least_max_shields_and_shields_otherwise() {
    for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        // Case 1: max_hull (1000) >= max_shields (200) -> uses hull ratio.
        let db = make_db(
            profile,
            RaceBoarding { retreat_strength: fx(0.30), crew_retreat_ratio: fx(0.15), ..RaceBoarding::default() },
            RaceRepair::default(),
            |_| {},
        );
        let mut sim = make_sim(Arc::clone(&db), Control::Ai(String::new()), Vec::new());
        let yard = sim.spawn_def(db.key("fx_yard").unwrap(), PlayerId(1), v(0, 0), (Fixed::ZERO, Fixed::ONE)).unwrap();
        let ship = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(1), v(0, 600), (Fixed::ZERO, Fixed::ONE)).unwrap();
        let enemy = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(2), v(0, 2000), (Fixed::ZERO, Fixed::ONE)).unwrap();

        // Shields at 0% but hull at 80% (> 30%): must NOT retreat under FO hooks.
        sim.unit_mut(ship).unwrap().shields.now[0] = Fixed::ZERO;
        sim.unit_mut(ship).unwrap().hull[0] = Fixed::from_int(800);
        order_attack(&mut sim, PlayerId(1), ship, enemy);
        stamp_hit(&mut sim, ship);
        sim.step(&[]);
        assert_eq!(sim.repairs().yard_of(ship), None, "{profile:?}: hull is still above threshold");

        // Hull drops to 20% (< 30%): retreats.
        sim.unit_mut(ship).unwrap().hull[0] = Fixed::from_int(200);
        stamp_hit(&mut sim, ship);
        sim.step(&[]);
        assert_eq!(sim.repairs().yard_of(ship), Some(yard), "{profile:?}: hull dropped below threshold");

        // Case 2: max_shields (1500) > max_hull (1000) -> uses shield ratio.
        let db2 = make_db(
            profile,
            RaceBoarding { retreat_strength: fx(0.30), crew_retreat_ratio: fx(0.15), ..RaceBoarding::default() },
            RaceRepair::default(),
            |u| if u.odf == "fx_cruiser" { u.shields.max = Fixed::from_int(1500); },
        );
        let mut sim2 = make_sim(Arc::clone(&db2), Control::Ai(String::new()), Vec::new());
        let yard2 = sim2.spawn_def(db2.key("fx_yard").unwrap(), PlayerId(1), v(0, 0), (Fixed::ZERO, Fixed::ONE)).unwrap();
        let ship2 = sim2.spawn_def(db2.key("fx_cruiser").unwrap(), PlayerId(1), v(0, 600), (Fixed::ZERO, Fixed::ONE)).unwrap();
        let enemy2 = sim2.spawn_def(db2.key("fx_cruiser").unwrap(), PlayerId(2), v(0, 2000), (Fixed::ZERO, Fixed::ONE)).unwrap();
        sim2.unit_mut(ship2).unwrap().shields.now[0] = Fixed::from_int(300); // 20% < 30%
        order_attack(&mut sim2, PlayerId(1), ship2, enemy2);
        stamp_hit(&mut sim2, ship2);
        sim2.step(&[]);
        assert_eq!(sim2.repairs().yard_of(ship2), Some(yard2), "{profile:?}: max_shields > max_hull uses shields");
    }
}

#[test]
fn crew_branch_retreats_when_below_crew_retreat_ratio_and_team_pool_above_minimum() {
    let db = make_db(
        Profile::Sta2Classic,
        RaceBoarding { retreat_strength: fx(0.10), crew_retreat_ratio: fx(0.25), ..RaceBoarding::default() },
        RaceRepair::default(),
        |_| {},
    );
    let mut sim = make_sim(Arc::clone(&db), Control::Ai(String::new()), Vec::new());
    let yard = sim.spawn_def(db.key("fx_yard").unwrap(), PlayerId(1), v(0, 0), (Fixed::ZERO, Fixed::ONE)).unwrap();
    let ship = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(1), v(0, 600), (Fixed::ZERO, Fixed::ONE)).unwrap();
    let enemy = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(2), v(0, 2000), (Fixed::ZERO, Fixed::ONE)).unwrap();

    // Crew at 20% (< 25%), shields full, team crew pool = 100 (NOT > 100): must NOT retreat.
    sim.unit_mut(ship).unwrap().crew = Some([Fixed::from_int(20), Fixed::from_int(100)]);
    sim.economy.set_personnel(PlayerId(1), Some(Fixed::from_int(100)), None);
    order_attack(&mut sim, PlayerId(1), ship, enemy);
    sim.step(&[]);
    assert_eq!(sim.repairs().yard_of(ship), None, "crew pool at threshold does not trigger");

    // Raise crew pool above 100: retreats even without a recent enemy hit.
    sim.economy.set_personnel(PlayerId(1), Some(Fixed::from_int(101)), None);
    sim.step(&[]);
    assert_eq!(sim.repairs().yard_of(ship), Some(yard), "crew below crewRetreatRatio and pool > 100");
}

#[test]
fn idle_repair_uses_crew_red_status_in_a2_and_fo_but_not_a1() {
    for (profile, expected_idle) in [
        (Profile::Sta2Classic, true),
        (Profile::Fo3, true),
        (Profile::FleetOps4, true),
        (Profile::Fo4, true),
        (Profile::Sta1Classic, false),
    ] {
        let db = make_db(
            profile,
            RaceBoarding { retreat_strength: fx(0.10), crew_retreat_ratio: fx(0.05), ..RaceBoarding::default() },
            RaceRepair { crew_red_status: Some(fx(0.40)), ..RaceRepair::default() },
            |_| {},
        );
        let mut sim = make_sim(Arc::clone(&db), Control::Ai(String::new()), Vec::new());
        let yard = sim.spawn_def(db.key("fx_yard").unwrap(), PlayerId(1), v(0, 0), (Fixed::ZERO, Fixed::ONE)).unwrap();
        let ship = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(1), v(0, 600), (Fixed::ZERO, Fixed::ONE)).unwrap();
        // Idle craft: crew at 30% (below crewRedStatus 0.40, above crewRetreatRatio 0.05), pool > 100.
        sim.unit_mut(ship).unwrap().crew = Some([Fixed::from_int(30), Fixed::from_int(100)]);
        sim.economy.set_personnel(PlayerId(1), Some(Fixed::from_int(200)), None);
        sim.step(&[]);
        assert_eq!(
            sim.repairs().yard_of(ship),
            expected_idle.then_some(yard),
            "{profile:?}: idle repair with crewRedStatus"
        );
    }
}

#[test]
fn human_controlled_craft_never_auto_retreats() {
    for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let db = make_db(
            profile,
            RaceBoarding { retreat_strength: fx(0.50), crew_retreat_ratio: fx(0.50), ..RaceBoarding::default() },
            RaceRepair { crew_red_status: Some(fx(0.50)), ..RaceRepair::default() },
            |_| {},
        );
        let mut sim = make_sim(Arc::clone(&db), Control::Human, Vec::new());
        let _yard = sim.spawn_def(db.key("fx_yard").unwrap(), PlayerId(1), v(0, 0), (Fixed::ZERO, Fixed::ONE)).unwrap();
        let ship = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(1), v(0, 600), (Fixed::ZERO, Fixed::ONE)).unwrap();
        let enemy = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(2), v(0, 2000), (Fixed::ZERO, Fixed::ONE)).unwrap();
        sim.unit_mut(ship).unwrap().shields.now[0] = Fixed::ZERO;
        sim.unit_mut(ship).unwrap().hull[0] = Fixed::from_int(100);
        sim.unit_mut(ship).unwrap().crew = Some([Fixed::from_int(10), Fixed::from_int(100)]);
        sim.economy.set_personnel(PlayerId(1), Some(Fixed::from_int(500)), None);
        order_attack(&mut sim, PlayerId(1), ship, enemy);
        stamp_hit(&mut sim, ship);
        sim.step(&[]);
        assert_eq!(sim.repairs().yard_of(ship), None, "{profile:?}: human craft must not auto-retreat");
    }
}

fn starbase_craft_def() -> UnitDef {
    let mut u = UnitDef::new("fx_sb_craft", "craft");
    u.is_starbase = true;
    u.hull = Fixed::from_int(1000);
    u.shields.max = Fixed::from_int(200);
    u.shields.recharge = Fixed::ZERO;
    u.crew = Fixed::from_int(100);
    u.movement.max_speed = Fixed::from_int(50);
    u.race = "fx".into();
    u
}

#[test]
fn starbase_and_special_forces_craft_are_skipped() {
    let fake = sta_content::fake::db();
    let rules = fake
        .rules()
        .clone()
        .with_race_boarding(vec![(
            "fx".into(),
            RaceBoarding { retreat_strength: fx(0.50), crew_retreat_ratio: fx(0.50), ..RaceBoarding::default() },
        )]);
    let mut b = ContentDb::builder().profile(Profile::Sta2Classic).features(Profile::Sta2Classic.features());
    for w in fake.weapons() {
        b = b.weapon(w.clone());
    }
    for u in fake.units() {
        let mut u = u.clone();
        match u.odf.as_str() {
            "fx_yard" => u.repair.repair_facility = Some(true),
            "fx_cruiser" => {
                u.hull = Fixed::from_int(1000);
                u.shields.max = Fixed::from_int(200);
                u.shields.recharge = Fixed::ZERO;
                u.crew = Fixed::from_int(100);
                u.race = "fx".into();
            }
            _ => {}
        }
        b = b.unit(u);
    }
    let db = Arc::new(b.unit(starbase_craft_def()).build().unwrap().with_rules(rules));
    let mut sim = make_sim(Arc::clone(&db), Control::Ai(String::new()), Vec::new());
    let _yard = sim.spawn_def(db.key("fx_yard").unwrap(), PlayerId(1), v(0, 0), (Fixed::ZERO, Fixed::ONE)).unwrap();
    let sf_ship = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(1), v(0, 600), (Fixed::ZERO, Fixed::ONE)).unwrap();
    let sb_craft = sim.spawn_def(db.key("fx_sb_craft").unwrap(), PlayerId(1), v(0, 700), (Fixed::ZERO, Fixed::ONE)).unwrap();
    let enemy = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(2), v(0, 2000), (Fixed::ZERO, Fixed::ONE)).unwrap();

    // Mark `sf_ship` as special forces via script edit.
    sim.step(&[Command {
        player: PlayerId::SCRIPT,
        seq: 0,
        kind: CommandKind::Edit(Edit::SpecialForces(sf_ship, true)),
    }]);
    for id in [sf_ship, sb_craft] {
        sim.unit_mut(id).unwrap().shields.now[0] = Fixed::ZERO;
        sim.unit_mut(id).unwrap().crew = Some([Fixed::from_int(10), Fixed::from_int(100)]);
        order_attack(&mut sim, PlayerId(1), id, enemy);
        stamp_hit(&mut sim, id);
    }
    sim.economy.set_personnel(PlayerId(1), Some(Fixed::from_int(500)), None);
    sim.step(&[]);
    assert_eq!(sim.repairs().yard_of(sf_ship), None, "special-forces craft skipped");
    assert_eq!(sim.repairs().yard_of(sb_craft), None, "is_starbase craft skipped");
}

/// A craft without a yard looks for its spot once a second: `ship` is hit again and again until it breaks its attack
/// off, for a second at most.
fn under_fire_for_a_second(sim: &mut Sim, ship: EntityId) {
    for _ in 0..TICK_HZ {
        stamp_hit(sim, ship);
        sim.step(&[]);
        if sim.weapons.attack_of(ship).is_none() {
            break;
        }
    }
}

/// A cruiser of the computer seat below its retreat strength, hit just now while attacking a cruiser of seat 2,
/// under `profile` with no yard. `before` runs ahead of the tick that decides.
fn yardless(profile: Profile, before: impl FnOnce(&mut Sim)) -> (Sim, EntityId, EntityId) {
    yardless_side(profile, false, before)
}

/// [`yardless`], with seat 1 a mission's own computer side if `mission`.
fn yardless_side(profile: Profile, mission: bool, before: impl FnOnce(&mut Sim)) -> (Sim, EntityId, EntityId) {
    let db = make_db(
        profile,
        RaceBoarding { retreat_strength: fx(0.50), crew_retreat_ratio: fx(0.15), ..RaceBoarding::default() },
        RaceRepair::default(),
        |_| {},
    );
    // The start position is no fallback.
    let starts = vec![StartPos { slot: 1, pos: v(3000, -3000), heading: AHEAD }];
    let mut sim = make_sim(Arc::clone(&db), if mission { Control::Idle } else { Control::Ai(String::new()) }, starts);
    sim.scripted_mission = mission;
    let ship = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(1), v(0, 600), AHEAD).unwrap();
    let enemy = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(2), v(0, 2000), AHEAD).unwrap();
    sim.unit_mut(ship).unwrap().shields.now[0] = Fixed::ZERO;
    sim.unit_mut(ship).unwrap().hull[0] = Fixed::from_int(200);
    order_attack(&mut sim, PlayerId(1), ship, enemy);
    before(&mut sim);
    under_fire_for_a_second(&mut sim, ship);
    (sim, ship, enemy)
}

const HOOKS: [Profile; 3] = [Profile::Fo3, Profile::FleetOps4, Profile::Fo4];

#[test]
fn without_a_yard_a_hook_craft_warps_to_its_sides_current_base() {
    let (first, second) = (v(-3000, -3000), v(-2500, 2500));
    for profile in HOOKS {
        let (sim, ship, _) = yardless(profile, |sim| assert!(sim.set_base_site(PlayerId(1), first)));
        assert_eq!(sim.weapons.attack_of(ship), None, "{profile:?}: the attack ends");
        assert_eq!(sim.unit(ship).unwrap().target, Some(first), "{profile:?}");
        let (sim, ship, _) = yardless(profile, |sim| {
            sim.set_base_site(PlayerId(1), first);
            sim.set_base_site(PlayerId(1), second);
        });
        assert_eq!(sim.unit(ship).unwrap().target, Some(second), "{profile:?}: the base moved");
    }
    let (sim, ship, enemy) = yardless(Profile::Sta2Classic, |_| {});
    assert_eq!(sim.weapons.attack_of(ship), Some(enemy), "stock Armada II has no fallback");
}

#[test]
fn without_a_base_a_hook_craft_fights_on() {
    for profile in HOOKS {
        // A starbase of its own founds nothing by itself.
        let (sim, ship, enemy) = yardless(profile, |sim| {
            let station = sim.content.as_ref().unwrap().key("fx_station").unwrap();
            sim.spawn_def(station, PlayerId(1), v(-1000, -1000), AHEAD).unwrap();
        });
        assert_eq!(sim.weapons.attack_of(ship), Some(enemy), "{profile:?}");
        assert!(!sim.view().is_retreating(ship), "{profile:?}");
    }
}

#[test]
fn a_captured_base_is_still_the_fallback_and_a_taken_spot_is_passed_over() {
    let site = v(-3000, -3000);
    for profile in HOOKS {
        let (sim, ship, _) = yardless(profile, |sim| {
            sim.set_base_site(PlayerId(1), site);
            let station = sim.content.as_ref().unwrap().key("fx_station").unwrap();
            sim.spawn_def(station, PlayerId(2), site, AHEAD).unwrap();
        });
        assert_eq!(sim.weapons.attack_of(ship), None, "{profile:?}: the side's site stands");
        let to = sim.unit(ship).unwrap().target.expect("it is on its way");
        assert_ne!(to, site, "{profile:?}: the station stands there");
        assert!(crate::combat::weapons::flat(to, site).1 < Fixed::from_int(1500), "{profile:?}: an open spot beside it, {to:?}");
    }
}

/// A cruiser of the computer seat with whole shields and its yard, attacking and just hit; `shields_off` takes its
/// generator down first. Its hull is scratched, so that a yard takes it in whatever its shields say.
fn downed(profile: Profile, shields: i32, shields_off: impl FnOnce(&mut Sim, EntityId)) -> bool {
    let db = make_db(
        profile,
        RaceBoarding { retreat_strength: fx(0.50), crew_retreat_ratio: fx(0.0), ..RaceBoarding::default() },
        RaceRepair::default(),
        |u| if u.odf == "fx_cruiser" { u.system_hit_points = [Fixed::from_int(100); 5]; },
    );
    let mut sim = make_sim(Arc::clone(&db), Control::Ai(String::new()), Vec::new());
    sim.spawn_def(db.key("fx_yard").unwrap(), PlayerId(1), v(0, 0), AHEAD).unwrap();
    let ship = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(1), v(0, 600), AHEAD).unwrap();
    let enemy = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(2), v(0, 4000), AHEAD).unwrap();
    let unit = sim.unit_mut(ship).unwrap();
    unit.shields.now[0] = Fixed::from_int(shields);
    unit.hull[0] = unit.hull[1] - Fixed::from_int(10);
    order_attack(&mut sim, PlayerId(1), ship, enemy);
    shields_off(&mut sim, ship);
    sim.step(&[]);
    assert_eq!(sim.repairs().yard_of(ship), None, "{profile:?}: not hit yet");
    // Shields shot away while the generator is off do not count. Under a timed effect hits go past the pool.
    if !sim.specials.shields_held(ship, sim.clock) {
        sim.unit_mut(ship).unwrap().shields.now[0] = Fixed::ZERO;
    }
    stamp_hit(&mut sim, ship);
    sim.step(&[]);
    sim.repairs().yard_of(ship).is_some()
}

#[test]
fn a_generator_disabled_without_a_record_sends_the_craft_off_and_one_lost_to_damage_changes_nothing() {
    let switch_off = |sim: &mut Sim, id| {
        assert!(sim.apply_edit(PlayerId::SCRIPT, &Edit::Subsystem(id, Subsystem::Shields, false)));
    };
    let destroy = |sim: &mut Sim, id| {
        let n = crate::combat::damage::system(Subsystem::Shields);
        sim.subsystems.edit(id, |row| {
            row.damage[n] = Fixed::from_int(100).to_bits();
            row.off |= 1 << n;
        });
    };
    let effect = |sim: &mut Sim, id| sim.specials.hold_a2_for_test(id, Subsystem::Shields, sim.clock + 100);
    // The raw fields a Roots script writes: the online state is not asked, the flag alone is, and records nothing.
    let offline = |sim: &mut Sim, id| {
        let n = crate::combat::damage::system(Subsystem::Shields);
        // Damaged, so that it does not come back by itself.
        sim.subsystems.edit(id, |row| row.damage[n] = Fixed::from_int(50).to_bits());
        assert!(sim.apply_edit(PlayerId::SCRIPT, &Edit::CraftSystem(id, Subsystem::Shields, SystemField::Active(false))));
    };
    let flagged = |sim: &mut Sim, id| {
        assert!(sim.apply_edit(PlayerId::SCRIPT, &Edit::CraftSystem(id, Subsystem::Shields, SystemField::PermanentDisable(true))));
    };
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        assert_eq!(downed(profile, 200, offline), profile == Profile::Sta2Classic, "{profile:?}: offline, not disabled");
        assert!(downed(profile, 200, flagged), "{profile:?}: disabled without a record");
        // The usual measure: the shields shot away in stock Armada II, the whole hull under the hooks.
        assert_eq!(downed(profile, 200, destroy), profile == Profile::Sta2Classic, "{profile:?}: destroyed");
        // A script records no shield points; an effect does under the hooks (the other causes: `downed_shields_tests`).
        for shields in [200, 0] {
            assert!(downed(profile, shields, switch_off), "{profile:?}: a script, {shields} points left");
            let goes = profile == Profile::Sta2Classic || shields == 0;
            assert_eq!(downed(profile, shields, effect), goes, "{profile:?}: an effect, {shields} points left");
        }
    }
}

/// A computer craft under Armada I's shield disruptor leaves no record in STA64, and a snapshot with one is
/// refused.
#[test]
fn an_armada_one_craft_under_a_shield_disruptor_saves_and_loads() {
    let db = make_db(Profile::Sta1Classic, RaceBoarding::default(), RaceRepair::default(), |_| {});
    let mut sim = make_sim(Arc::clone(&db), Control::Ai(String::new()), Vec::new());
    let ship = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(1), v(0, 600), AHEAD).unwrap();
    sim.step(&[]);
    sim.specials.hold_a1_shields_for_test(ship, sim.clock + 100);
    sim.step(&[]);
    assert!(sim.specials.shields_held(ship, sim.clock));
    assert!(sim.nebula_shields.is_empty());
    let loaded = Sim::from_snapshot(&sim.snapshot(), Some(db)).unwrap();
    assert_eq!(loaded.digest(), sim.digest());
}

/// A mission script's AI-team flag decides whose craft retreat: a computer seat made human stays, a human seat with
/// the flag on goes.
#[test]
fn a_scripts_ai_team_flag_decides_whose_craft_retreat() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        for (control, edit, goes) in [
            (Control::Ai(String::new()), None, true),
            (Control::Ai(String::new()), Some(Edit::AiTeam { seat: PlayerId(1), ai: false, lobby: true }), false),
            (Control::Human, None, false),
            (Control::Human, Some(Edit::AiTeam { seat: PlayerId(1), ai: true, lobby: false }), true),
        ] {
            let db = make_db(
                profile, RaceBoarding { retreat_strength: fx(0.50), ..RaceBoarding::default() }, RaceRepair::default(), |_| {},
            );
            let mut sim = make_sim(Arc::clone(&db), control, Vec::new());
            if let Some(edit) = &edit {
                assert!(sim.apply_edit(PlayerId::SCRIPT, edit));
            }
            let yard = sim.spawn_def(db.key("fx_yard").unwrap(), PlayerId(1), v(0, 0), AHEAD).unwrap();
            let ship = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(1), v(0, 600), AHEAD).unwrap();
            let enemy = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(2), v(0, 2000), AHEAD).unwrap();
            let u = sim.unit_mut(ship).unwrap();
            (u.hull[0], u.shields.now[0]) = (Fixed::from_int(200), Fixed::ZERO);
            order_attack(&mut sim, PlayerId(1), ship, enemy);
            stamp_hit(&mut sim, ship);
            sim.step(&[]);
            assert_eq!(sim.repairs().yard_of(ship), goes.then_some(yard), "{profile:?}, {edit:?}");
        }
    }
}

/// A computer side with its base site at the origin and no yard, and an idle cruiser too damaged to stay out at each
/// of `at`.
fn idle_at_base(profile: Profile, at: &[Vec3]) -> (Sim, Vec<EntityId>) {
    let db = make_db(
        profile,
        RaceBoarding { retreat_strength: fx(0.50), crew_retreat_ratio: fx(0.0), ..RaceBoarding::default() },
        RaceRepair::default(),
        // With engines, so the Fleet Operations games' sites pass over it: it still holds its spot.
        |u| if u.odf == "fx_cruiser" { u.system_hit_points[0] = Fixed::from_int(100) },
    );
    let mut sim = make_sim(Arc::clone(&db), Control::Ai(String::new()), Vec::new());
    sim.set_base_site(PlayerId(1), Vec3::ZERO);
    let ships = at.iter().map(|&at| {
        let ship = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(1), at, AHEAD).unwrap();
        let u = sim.unit_mut(ship).unwrap();
        (u.hull[0], u.shields.now[0]) = (Fixed::from_int(200), Fixed::ZERO);
        ship
    }).collect();
    (sim, ships)
}

/// Too damaged to stay out.
fn damage(sim: &mut Sim, ship: EntityId) {
    let u = sim.unit_mut(ship).unwrap();
    (u.hull[0], u.shields.now[0]) = (Fixed::from_int(200), Fixed::ZERO);
}

/// Accepted difference (docs/DIFFERENCES.md): a craft on its spot stays there when a spot nearer the base falls free and
/// when another craft stands on its own. The original would send it on, as it counts the craft itself as an obstacle.
#[test]
fn a_craft_parked_at_a_crowded_base_stays_parked() {
    for profile in HOOKS {
        let (mut sim, _) = idle_at_base(profile, &[]);
        let db = Arc::clone(sim.content.as_ref().unwrap());
        let cruiser = db.key("fx_cruiser").unwrap();
        let next = |sim: &Sim| sim.open_spot_among(&db, cruiser, EntityId::NONE, Vec3::ZERO, sim.spots_taken(&db, EntityId::NONE));
        // The inner rings and the first row of the fourth are taken: out of the arrival range of the site itself.
        let others: Vec<EntityId> = (0..32).map(|_| {
            let at = next(&sim);
            sim.spawn_def(cruiser, PlayerId(1), at, AHEAD).unwrap()
        }).collect();
        let place = next(&sim);
        let ship = sim.spawn_def(cruiser, PlayerId(1), place, AHEAD).unwrap();
        damage(&mut sim, ship);
        assert!(crate::combat::weapons::flat(place, next(&sim)).1 > Fixed::from_int(200), "{profile:?}: the next spot is far off");
        let stays = |sim: &mut Sim, when: &str| for _ in 0..2 * TICK_HZ {
            sim.step(&[]);
            assert_eq!(sim.unit(ship).unwrap().target, None, "{profile:?}: {when}");
        };
        stays(&mut sim, "arrived");
        sim.unit_mut(others[0]).unwrap().pos = v(6000, 6000);
        stays(&mut sim, "the spot at the site is free");
        sim.unit_mut(others[1]).unwrap().pos = sim.unit(ship).unwrap().pos;
        stays(&mut sim, "another craft on its spot");
    }
}

/// Each craft looks for its spot once a second, on a tick of its own. Before: on every tick.
#[test]
fn craft_look_for_a_spot_once_a_second() {
    for profile in HOOKS {
        let (mut sim, ships) = idle_at_base(profile, &[v(1500, 0), v(-1500, 0), v(0, 4000)]);
        let mut left = vec![0];
        for _ in 0..TICK_HZ {
            sim.step(&[]);
            left.push(ships.iter().filter(|&&ship| sim.unit(ship).unwrap().target.is_some()).count());
        }
        assert_eq!(left.last(), Some(&3), "{profile:?}: all within a second");
        assert!(left.windows(2).all(|w| w[1] - w[0] <= 1), "{profile:?}: one at a time, {left:?}");
    }
}

/// Accepted difference (docs/DIFFERENCES.md): craft sent on the same tick get a spot each, fly there and park. By its code
/// the original gives them the same one.
#[test]
fn craft_sent_on_the_same_tick_get_a_spot_each() {
    for profile in HOOKS {
        let (mut sim, ships) = idle_at_base(profile, &[v(3000, 0)]);
        let db = Arc::clone(sim.content.as_ref().unwrap());
        let cruiser = db.key("fx_cruiser").unwrap();
        // Healthy craft far away take the ids between, so that both look on the same tick.
        for i in 1..TICK_HZ as i32 {
            sim.spawn_def(cruiser, PlayerId(1), v(-6000 + 200 * i, -6000), AHEAD).unwrap();
        }
        let ships = [ships[0], sim.spawn_def(cruiser, PlayerId(1), v(3000, 600), AHEAD).unwrap()];
        assert_eq!(ships[1].0 - ships[0].0, TICK_HZ, "the same tick");
        damage(&mut sim, ships[1]);
        let mut goals = [None; 2];
        for _ in 0..TICK_HZ {
            sim.step(&[]);
            goals = ships.map(|ship| sim.unit(ship).unwrap().target);
            if goals != [None; 2] {
                break;
            }
        }
        assert_eq!(goals, [Some(Vec3::ZERO), Some(v(-75, -75))], "{profile:?}");

        // The spots are saved with the match.
        let loaded = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
        assert_eq!((loaded.digest(), loaded.retreat_spots.rows()), (sim.digest(), sim.retreat_spots.rows()));
        assert_eq!(loaded.retreat_spots.rows().len(), 2, "{profile:?}");

        for _ in 0..60 * TICK_HZ {
            sim.step(&[]);
            if sim.retreat_spots.rows().iter().all(|(_, spot)| spot.parked) {
                break;
            }
        }
        let parked = sim.retreat_spots.rows();
        assert_eq!(parked.iter().map(|row| row.0).collect::<Vec<_>>(), ships, "{profile:?}");
        assert!(parked.iter().all(|(_, spot)| spot.parked), "{profile:?}: both arrive");
        for _ in 0..2 * TICK_HZ {
            sim.step(&[]);
        }
        assert_eq!(sim.retreat_spots.rows(), parked, "{profile:?}: and stay");
    }
}

/// A flight that ends well short of the spot (here as the stuck watch ends it) is tried
/// again if it brought the craft nearer. One that did not is not repeated.
#[test]
fn a_craft_that_stops_short_of_its_spot_tries_again_only_after_getting_nearer() {
    for profile in HOOKS {
        for nearer in [true, false] {
            let from = v(6000, 0);
            let (mut sim, ships) = idle_at_base(profile, &[from]);
            let ship = ships[0];
            let flies = |sim: &Sim| sim.unit(ship).unwrap().target.is_some();
            let flown = |sim: &Sim| crate::combat::weapons::flat(sim.unit(ship).unwrap().pos, from).1;
            for _ in 0..30 * TICK_HZ {
                sim.step(&[]);
                if flies(&sim) && (!nearer || flown(&sim) > Fixed::from_int(500)) {
                    break;
                }
            }
            assert!(flies(&sim), "{profile:?}: on its way");
            sim.movement.clear_waypoints(ship);
            sim.scripted.remove(ship);
            sim.approach_warp.remove(ship);
            sim.unit_mut(ship).unwrap().target = None;
            let left = crate::combat::weapons::flat(sim.unit(ship).unwrap().pos, Vec3::ZERO).1;
            assert!(left > Fixed::from_int(1000), "{profile:?}: far from its spot");
            let mut again = false;
            for _ in 0..3 * TICK_HZ {
                sim.step(&[]);
                again = flies(&sim);
                if again {
                    break;
                }
            }
            assert_eq!(again, nearer, "{profile:?}: {:?}", sim.unit(ship).unwrap().target);
            assert_eq!(sim.retreat_spots.rows().iter().map(|(_, spot)| spot.parked).collect::<Vec<_>>(), [!nearer], "{profile:?}");
        }
    }
}

/// A parked craft leaves for the base its side moves to.
#[test]
fn a_parked_craft_follows_its_side_to_a_new_base() {
    for profile in HOOKS {
        let (mut sim, ships) = idle_at_base(profile, &[v(1500, 0)]);
        for _ in 0..60 * TICK_HZ {
            sim.step(&[]);
            if sim.retreat_spots.rows().iter().any(|(_, spot)| spot.parked) {
                break;
            }
        }
        assert_eq!(sim.unit(ships[0]).unwrap().target, None, "{profile:?}: parked");
        let second = v(-3000, 3000);
        sim.set_base_site(PlayerId(1), second);
        for _ in 0..TICK_HZ {
            sim.step(&[]);
        }
        assert_eq!(sim.unit(ships[0]).unwrap().target, Some(second), "{profile:?}");
    }
}

#[test]
fn a_malformed_record_of_retreat_spots_is_refused() {
    use super::retreat_spots::RetreatSpot;
    use crate::snapshot::chain;
    let spot = RetreatSpot { site: Vec3::ZERO, at: v(75, 0), start: Fixed::from_int(500), parked: false };
    let with = |bytes: &[u8], rows: Vec<(EntityId, RetreatSpot)>| chain::with(bytes, chain::RETREAT_SPOTS, chain::enc(&rows));
    let scene = |profile| {
        let db = make_db(profile, RaceBoarding::default(), RaceRepair::default(), |_| {});
        let mut sim = make_sim(Arc::clone(&db), Control::Ai(String::new()), Vec::new());
        let ids = [0, 600].map(|z| sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(1), v(0, z), AHEAD).unwrap());
        (sim.snapshot(), db, ids)
    };
    for profile in HOOKS {
        let (bytes, db, [a, b]) = scene(profile);
        assert!(Sim::from_snapshot(&with(&bytes, vec![(a, spot), (b, spot)]), Some(Arc::clone(&db))).is_ok(), "{profile:?}");
        for bad in [vec![(b, spot), (a, spot)], vec![(a, spot), (a, spot)], vec![(EntityId(999), spot)]] {
            assert_eq!(chain::corrupt(&with(&bytes, bad), Some(Arc::clone(&db))), "retreat spots out of order", "{profile:?}");
        }
    }
    let (bytes, db, [a, _]) = scene(Profile::Sta2Classic);
    assert_eq!(chain::corrupt(&with(&bytes, vec![(a, spot)]), Some(db)), "retreat spots out of order", "stock Armada II has none");
}

/// Whether an idle, damaged cruiser of the computer seat leaves for its yard, at `alert`, with an enemy in reach
/// or none, in a scripted mission or not.
fn idle_leaves(profile: Profile, alert: AlertState, enemy: bool, mission: bool) -> bool {
    let db = make_db(
        profile,
        RaceBoarding { retreat_strength: fx(0.50), crew_retreat_ratio: fx(0.0), ..RaceBoarding::default() },
        RaceRepair::default(),
        |_| {},
    );
    // A mission's own computer sides are idle seats.
    let mut sim = make_sim(Arc::clone(&db), if mission { Control::Idle } else { Control::Ai(String::new()) }, Vec::new());
    sim.scripted_mission = mission;
    sim.spawn_def(db.key("fx_yard").unwrap(), PlayerId(1), v(0, 0), AHEAD).unwrap();
    let ship = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(1), v(0, 600), AHEAD).unwrap();
    if enemy {
        sim.spawn_def(db.key("fx_station").unwrap(), PlayerId(2), v(0, 850), AHEAD).unwrap();
    }
    sim.edit_alert(ship, alert);
    let u = sim.unit_mut(ship).unwrap();
    (u.hull[0], u.shields.now[0]) = (Fixed::from_int(200), Fixed::ZERO);
    sim.step(&[]);
    sim.repairs().yard_of(ship).is_some()
}

#[test]
fn an_idle_craft_stays_in_missions_and_while_it_holds_a_target() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        assert!(idle_leaves(profile, AlertState::Yellow, false, false), "{profile:?}: nothing to fire at");
        assert!(!idle_leaves(profile, AlertState::Yellow, true, false), "{profile:?}: a target in reach");
        assert!(idle_leaves(profile, AlertState::Green, true, false), "{profile:?}: green alert fires at nothing");
        assert!(!idle_leaves(profile, AlertState::Yellow, false, true), "{profile:?}: a mission");
    }
}

#[test]
fn armada_one_ai_attacking_craft_retreats_on_shield_or_crew_branch() {
    let db = make_db(
        Profile::Sta1Classic,
        RaceBoarding { retreat_strength: fx(0.30), crew_retreat_ratio: fx(0.25), ..RaceBoarding::default() },
        RaceRepair::default(),
        |_| {},
    );
    let mut sim = make_sim(Arc::clone(&db), Control::Ai(String::new()), Vec::new());
    let yard = sim.spawn_def(db.key("fx_yard").unwrap(), PlayerId(1), v(0, 0), (Fixed::ZERO, Fixed::ONE)).unwrap();
    let ship = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(1), v(0, 600), (Fixed::ZERO, Fixed::ONE)).unwrap();
    let enemy = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(2), v(0, 2000), (Fixed::ZERO, Fixed::ONE)).unwrap();

    // Advance past any initial tick, damage shields below 30%, stamp hit, order attack.
    sim.step(&[]);
    sim.unit_mut(ship).unwrap().shields.now[0] = Fixed::from_int(40);
    order_attack(&mut sim, PlayerId(1), ship, enemy);
    stamp_hit(&mut sim, ship);
    sim.step(&[]);
    assert_eq!(sim.repairs().yard_of(ship), Some(yard), "A1 AI attacking craft retreats to yard");

    // Stale hit (>= 1 s ago) does not trigger shield branch.
    for _ in 0..=TICK_HZ {
        sim.step(&[]);
    }
    let ship2 = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(1), v(200, 600), (Fixed::ZERO, Fixed::ONE)).unwrap();
    sim.unit_mut(ship2).unwrap().shields.now[0] = Fixed::from_int(40);
    let old = sim.clock - u64::from(TICK_HZ);
    sim.alerts.stamp(ship2, old);
    order_attack(&mut sim, PlayerId(1), ship2, enemy);
    sim.step(&[]);
    assert_eq!(sim.repairs().yard_of(ship2), None, "A1 hit older than 1 s does not trigger");

    // Crew branch in A1: crew below crewRetreatRatio and team pool > 100 triggers retreat.
    let ship3 = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(1), v(400, 600), (Fixed::ZERO, Fixed::ONE)).unwrap();
    sim.unit_mut(ship3).unwrap().crew = Some([Fixed::from_int(10), Fixed::from_int(100)]);
    sim.economy.set_personnel(PlayerId(1), Some(Fixed::from_int(150)), None);
    order_attack(&mut sim, PlayerId(1), ship3, enemy);
    sim.step(&[]);
    assert_eq!(sim.repairs().yard_of(ship3), Some(yard), "A1 AI attacking craft retreats on crew branch");
}

#[test]
fn fo_can_shipyard_repair_false_falls_back_to_the_base_even_with_a_yard() {
    let base = v(-2000, 1500);
    let db = make_db(
        Profile::Fo4,
        RaceBoarding { retreat_strength: fx(0.50), crew_retreat_ratio: fx(0.15), ..RaceBoarding::default() },
        RaceRepair::default(),
        |u| {
            if u.odf == "fx_cruiser" {
                u.repair.can_shipyard_repair = Some(false);
            }
        },
    );
    let mut sim = make_sim(Arc::clone(&db), Control::Ai(String::new()), Vec::new());
    let _yard = sim.spawn_def(db.key("fx_yard").unwrap(), PlayerId(1), v(0, 0), (Fixed::ZERO, Fixed::ONE)).unwrap();
    sim.set_base_site(PlayerId(1), base);
    let ship = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(1), v(0, 600), (Fixed::ZERO, Fixed::ONE)).unwrap();
    let enemy = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(2), v(0, 2000), (Fixed::ZERO, Fixed::ONE)).unwrap();

    sim.unit_mut(ship).unwrap().shields.now[0] = Fixed::ZERO;
    sim.unit_mut(ship).unwrap().hull[0] = Fixed::from_int(200);
    order_attack(&mut sim, PlayerId(1), ship, enemy);
    under_fire_for_a_second(&mut sim, ship);

    assert_eq!(sim.repairs().yard_of(ship), None, "canShipyardRepair = 0 refuses yard repair");
    assert_eq!(sim.weapons.attack_of(ship), None, "attack cancelled when fallback warp accepted");
    assert_eq!(sim.unit(ship).unwrap().target, Some(base), "warps to its side's base");
}

#[test]
fn queued_craft_does_not_retrigger_and_zero_crew_class_skips_crew_branch() {
    let db = make_db(
        Profile::Sta2Classic,
        RaceBoarding { retreat_strength: fx(0.10), crew_retreat_ratio: fx(0.50), ..RaceBoarding::default() },
        RaceRepair { crew_red_status: Some(fx(0.50)), ..RaceRepair::default() },
        |u| {
            if u.odf == "fx_cruiser" {
                u.crew = Fixed::ZERO;
            }
        },
    );
    let mut sim = make_sim(Arc::clone(&db), Control::Ai(String::new()), Vec::new());
    let yard1 = sim.spawn_def(db.key("fx_yard").unwrap(), PlayerId(1), v(0, 0), (Fixed::ZERO, Fixed::ONE)).unwrap();
    let yard2 = sim.spawn_def(db.key("fx_yard").unwrap(), PlayerId(1), v(0, 500), (Fixed::ZERO, Fixed::ONE)).unwrap();
    let ship = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(1), v(0, 600), (Fixed::ZERO, Fixed::ONE)).unwrap();
    let enemy = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(2), v(0, 2000), (Fixed::ZERO, Fixed::ONE)).unwrap();

    // Class with crew cost 0 skips the crew branch even with low crew and large team pool.
    sim.unit_mut(ship).unwrap().crew = Some([Fixed::from_int(1), Fixed::from_int(100)]);
    sim.economy.set_personnel(PlayerId(1), Some(Fixed::from_int(500)), None);
    order_attack(&mut sim, PlayerId(1), ship, enemy);
    sim.step(&[]);
    assert_eq!(sim.repairs().yard_of(ship), None, "crew cost 0 skips crew branch");

    // Explicitly queue at the farther yard1, then drop shields and stamp hit: must NOT re-trigger to yard2.
    sim.unit_mut(ship).unwrap().shields.now[0] = Fixed::ZERO;
    sim.step(&[Command {
        player: PlayerId(1),
        seq: 2,
        kind: CommandKind::Order(Order::Repair { units: vec![ship], yard: Some(yard1) }),
    }]);
    assert_eq!(sim.repairs().yard_of(ship), Some(yard1));
    assert_ne!(yard1, yard2);
    stamp_hit(&mut sim, ship);
    sim.step(&[]);
    assert_eq!(sim.repairs().yard_of(ship), Some(yard1), "already-queued craft does not re-trigger");
}

#[test]
fn craft_with_live_scripted_order_is_skipped() {
    let db = make_db(
        Profile::Sta2Classic,
        RaceBoarding { retreat_strength: fx(0.50), crew_retreat_ratio: fx(0.50), ..RaceBoarding::default() },
        RaceRepair::default(),
        |_| {},
    );
    let mut sim = make_sim(Arc::clone(&db), Control::Ai(String::new()), Vec::new());
    let _yard = sim.spawn_def(db.key("fx_yard").unwrap(), PlayerId(1), v(0, 0), (Fixed::ZERO, Fixed::ONE)).unwrap();
    let ship = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(1), v(0, 600), (Fixed::ZERO, Fixed::ONE)).unwrap();
    let enemy = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(2), v(0, 2000), (Fixed::ZERO, Fixed::ONE)).unwrap();

    // Give the craft a scripted Patrol job, then deplete shields and stamp a hit.
    sim.step(&[Command {
        player: PlayerId::SCRIPT,
        seq: 1,
        kind: CommandKind::ScriptOrder(Order::Patrol { units: vec![ship], points: vec![v(0, 600), v(0, 1200)] }),
    }]);
    assert!(sim.scripted.job(ship).is_some(), "scripted job is active");
    sim.unit_mut(ship).unwrap().shields.now[0] = Fixed::ZERO;
    sim.unit_mut(ship).unwrap().crew = Some([Fixed::from_int(10), Fixed::from_int(100)]);
    sim.economy.set_personnel(PlayerId(1), Some(Fixed::from_int(500)), None);
    let _ = enemy;
    stamp_hit(&mut sim, ship);
    sim.step(&[]);
    assert_eq!(sim.repairs().yard_of(ship), None, "live scripted job is not overridden");
    assert!(sim.scripted.job(ship).is_some(), "scripted job stays intact");
}

#[test]
fn priority_repair_marker_clears_when_yard_is_lost_or_captured() {
    let db = make_db(Profile::Fo4, RaceBoarding::default(), RaceRepair::default(), |_| {});
    let mut sim = make_sim(Arc::clone(&db), Control::Ai(String::new()), Vec::new());
    let yard = sim.spawn_def(db.key("fx_yard").unwrap(), PlayerId(1), v(0, 0), (Fixed::ZERO, Fixed::ONE)).unwrap();
    let ship = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(1), v(0, 600), (Fixed::ZERO, Fixed::ONE)).unwrap();
    sim.unit_mut(ship).unwrap().hull[0] = Fixed::from_int(500);
    sim.step(&[Command {
        player: PlayerId(1),
        seq: 1,
        kind: CommandKind::Order(Order::PriorityRepair { units: vec![ship], yard: Some(yard) }),
    }]);
    assert!(sim.repairs().is_priority(ship));
    assert!(sim.view().is_getting_repaired(ship));

    // Destroying the yard clears both the queue entry and the priority marker.
    sim.despawn(yard, None);
    assert!(!sim.repairs().is_priority(ship), "priority marker cleared on yard loss");
    assert!(!sim.view().is_getting_repaired(ship), "view no longer reports GettingRepaired");
}

/// A computer's ship that has gone over to another enemy retreats like one on its first target, and so does one
/// told to attack without a target.
#[test]
fn a_ship_that_attacks_without_a_target_retreats_too() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        for ordered in [false, true] {
            let db = make_db(
                profile,
                RaceBoarding { retreat_strength: fx(0.30), crew_retreat_ratio: fx(0.15), ..RaceBoarding::default() },
                RaceRepair::default(),
                |u| if u.odf == "fx_cruiser" { u.shields.max = Fixed::from_int(1500); u.sensor = Fixed::from_int(3000); },
            );
            let mut sim = make_sim(Arc::clone(&db), Control::Ai(String::new()), Vec::new());
            let yard = sim.spawn_def(db.key("fx_yard").unwrap(), PlayerId(1), v(0, 0), AHEAD).unwrap();
            let cruiser = db.key("fx_cruiser").unwrap();
            let ship = sim.spawn_def(cruiser, PlayerId(1), v(0, 600), AHEAD).unwrap();
            let first = sim.spawn_def(cruiser, PlayerId(2), v(0, 2000), AHEAD).unwrap();
            let second = sim.spawn_def(cruiser, PlayerId(2), v(400, 2000), AHEAD).unwrap();
            if ordered {
                sim.step(&[Command { player: PlayerId(1), seq: 1, kind: CommandKind::Order(Order::AttackAny { units: vec![ship] }) }]);
            } else {
                order_attack(&mut sim, PlayerId(1), ship, first);
                sim.step(&[Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(Edit::Remove(first)) }]);
            }
            sim.step(&[]);
            sim.step(&[]);
            let what = format!("{profile:?}, ordered {ordered}");
            assert!(sim.attacks_without_a_target(ship) && sim.weapons.attack_of(ship).is_some(), "{what}: fights on");
            assert!(ordered || sim.weapons.attack_of(ship) == Some(second), "{what}: the second one");
            assert_eq!(sim.repairs().yard_of(ship), None, "{what}: healthy");
            sim.unit_mut(ship).unwrap().shields.now[0] = Fixed::from_int(150);
            stamp_hit(&mut sim, ship);
            sim.step(&[]);
            assert_eq!(sim.repairs().yard_of(ship), Some(yard), "{what}: retreats");
            sim.step(&[]);
            assert!(sim.weapons.attack_of(ship).is_none() && sim.scripted.job(ship).is_none(), "{what}: the attack is over");
        }
    }
}

/// A mission script's attack orders reach special-forces craft only, and those fight on.
#[test]
fn a_special_forces_ship_that_attacks_without_a_target_fights_on() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let db = make_db(
            profile,
            RaceBoarding { retreat_strength: fx(0.30), crew_retreat_ratio: fx(0.15), ..RaceBoarding::default() },
            RaceRepair::default(),
            |u| if u.odf == "fx_cruiser" { u.shields.max = Fixed::from_int(1500); u.sensor = Fixed::from_int(3000); },
        );
        let mut sim = make_sim(Arc::clone(&db), Control::Ai(String::new()), Vec::new());
        sim.spawn_def(db.key("fx_yard").unwrap(), PlayerId(1), v(0, 0), AHEAD).unwrap();
        let cruiser = db.key("fx_cruiser").unwrap();
        let ship = sim.spawn_def(cruiser, PlayerId(1), v(0, 600), AHEAD).unwrap();
        let enemy = sim.spawn_def(cruiser, PlayerId(2), v(0, 2000), AHEAD).unwrap();
        let script = |kind| Command { player: PlayerId::SCRIPT, seq: 0, kind };
        sim.step(&[
            script(CommandKind::Edit(Edit::SpecialForces(ship, true))),
            script(CommandKind::Order(Order::AttackAny { units: vec![ship] })),
        ]);
        sim.step(&[]);
        assert_eq!(sim.weapons.attack_of(ship), Some(enemy), "{profile:?}: attacks");
        sim.unit_mut(ship).unwrap().shields.now[0] = Fixed::from_int(150);
        stamp_hit(&mut sim, ship);
        sim.step(&[]);
        assert_eq!(sim.repairs().yard_of(ship), None, "{profile:?}: stays");
        assert!(sim.attacks_without_a_target(ship), "{profile:?}: fights on");
    }
}

/// Who owns the ship in [`attacker_leaves`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    /// A mission's own computer side.
    Mission,
    /// The human's in a mission.
    MissionHuman,
    /// An idle seat outside missions, which counts as a human's.
    IdleOutsideMissions,
}

/// Whether a ship on the attack leaves for its yard, once it is hit with its shields down (`shields_down`) or runs
/// short of crew. It attacks a target, or anything (`any`).
fn attacker_leaves(profile: Profile, side: Side, any: bool, shields_down: bool) -> bool {
    let db = make_db(
        profile,
        RaceBoarding { retreat_strength: fx(0.30), crew_retreat_ratio: fx(0.25), ..RaceBoarding::default() },
        RaceRepair::default(),
        |u| if u.odf == "fx_cruiser" { u.shields.max = Fixed::from_int(1500); u.sensor = Fixed::from_int(3000); },
    );
    let control = if side == Side::MissionHuman { Control::Human } else { Control::Idle };
    let mut sim = make_sim(Arc::clone(&db), control, Vec::new());
    sim.scripted_mission = side != Side::IdleOutsideMissions;
    sim.economy.set_personnel(PlayerId(1), Some(Fixed::from_int(200)), None);
    let yard = sim.spawn_def(db.key("fx_yard").unwrap(), PlayerId(1), v(0, 0), AHEAD).unwrap();
    let cruiser = db.key("fx_cruiser").unwrap();
    let ship = sim.spawn_def(cruiser, PlayerId(1), v(0, 600), AHEAD).unwrap();
    let enemy = sim.spawn_def(cruiser, PlayerId(2), v(0, 2000), AHEAD).unwrap();
    if any {
        sim.step(&[Command { player: PlayerId(1), seq: 1, kind: CommandKind::Order(Order::AttackAny { units: vec![ship] }) }]);
        sim.step(&[]);
    } else {
        order_attack(&mut sim, PlayerId(1), ship, enemy);
    }
    assert_eq!(sim.weapons.attack_of(ship), Some(enemy), "{profile:?}, {side:?}, any {any}: attacks");
    assert_eq!(sim.repairs().yard_of(ship), None, "{profile:?}, {side:?}, any {any}: healthy");
    if shields_down {
        sim.unit_mut(ship).unwrap().shields.now[0] = Fixed::from_int(150);
        stamp_hit(&mut sim, ship);
    } else {
        sim.unit_mut(ship).unwrap().crew = Some([Fixed::from_int(10), Fixed::from_int(100)]);
    }
    sim.step(&[]);
    sim.repairs().yard_of(ship) == Some(yard)
}

/// A mission's own computer sides retreat like a computer player's; the human's ships fight on, and so do those of an
/// idle seat outside missions. Idle ships in missions: [`an_idle_craft_stays_in_missions_and_while_it_holds_a_target`].
#[test]
fn a_missions_computer_sides_retreat_from_an_attack() {
    for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        for shields_down in [true, false] {
            for any in [false, true] {
                // Armada I has no attack without a target.
                if any && profile == Profile::Sta1Classic {
                    continue;
                }
                for side in [Side::Mission, Side::MissionHuman, Side::IdleOutsideMissions] {
                    let leaves = attacker_leaves(profile, side, any, shields_down);
                    assert_eq!(leaves, side == Side::Mission, "{profile:?}, {side:?}, any {any}, shields {shields_down}");
                }
            }
        }
    }
}

/// Without a yard they warp to their side's base, and the computer player's plan is told so, to leave them alone.
#[test]
fn a_missions_computer_craft_without_a_yard_warps_to_its_base() {
    let base = v(-3000, -3000);
    for profile in HOOKS {
        let (sim, ship, _) = yardless_side(profile, true, |sim| assert!(sim.set_base_site(PlayerId(1), base)));
        assert_eq!(sim.weapons.attack_of(ship), None, "{profile:?}: the attack ends");
        assert_eq!(sim.unit(ship).unwrap().target, Some(base), "{profile:?}");
        assert!(sim.view().is_retreating(ship), "{profile:?}: the plan leaves it alone");
    }
}

/// A computer side's craft on a warp move of any other kind is not reported as retreating, in a mission or outside: the
/// planner goes on ordering it.
#[test]
fn a_warp_move_that_is_no_retreat_is_not_reported_as_one() {
    let base = v(-3000, -3000);
    for profile in HOOKS {
        for mission in [true, false] {
            let (mut sim, ship, _) = yardless_side(profile, mission, |_| {});
            sim.apply(&Command {
                player: PlayerId(1), seq: 0,
                kind: CommandKind::ScriptOrder(Order::MoveWarp { units: vec![ship], to: base, queue: false, mode: None }),
            });
            assert!(matches!(sim.scripted.job(ship), Some(crate::orders::Job::Warp)), "{profile:?}: it warps");
            assert!(!sim.view().is_retreating(ship), "{profile:?}, mission {mission}");
        }
    }
}

/// Whether an idle craft of a computer side leaves `OUT` for its yard or base. Its class has no shield system and
/// `shields` shield points, and its hull stands at `hull` of 1000.
fn without_a_generator_leaves(profile: Profile, shields: i32, hull: i32) -> bool {
    let db = make_db(
        profile,
        RaceBoarding { retreat_strength: fx(0.50), crew_retreat_ratio: fx(0.0), ..RaceBoarding::default() },
        RaceRepair::default(),
        |u| if u.odf == "fx_cruiser" {
            u.shields.max = Fixed::from_int(shields);
            u.systems_absent = 1 << crate::combat::damage::system(Subsystem::Shields);
        },
    );
    let mut sim = make_sim(Arc::clone(&db), Control::Ai(String::new()), Vec::new());
    sim.set_base_site(PlayerId(1), v(-3000, 0));
    sim.spawn_def(db.key("fx_yard").unwrap(), PlayerId(1), v(-3000, 0), AHEAD).unwrap();
    let ship = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(1), OUT, AHEAD).unwrap();
    assert!(sim.system_switched_off(ship, crate::combat::damage::system(Subsystem::Shields)), "{profile:?}: starts off");
    sim.unit_mut(ship).unwrap().hull[0] = Fixed::from_int(hull);
    for _ in 0..3 * TICK_HZ {
        sim.step(&[]);
    }
    sim.unit(ship).unwrap().pos != OUT
}

/// A shield system the class never had is not one lost in a fight: the usual measure counts.
#[test]
fn a_craft_without_a_shield_system_goes_home_only_when_damaged() {
    for profile in FAMILY {
        assert!(!without_a_generator_leaves(profile, 0, 1000), "{profile:?}: no shields, undamaged");
        assert!(without_a_generator_leaves(profile, 0, 400), "{profile:?}: no shields, hull shot up");
        assert!(!without_a_generator_leaves(profile, 200, 900), "{profile:?}: shields full, a scratch on the hull");
        // Stock Armada II measures the shields alone, and there are none.
        assert_eq!(without_a_generator_leaves(profile, 0, 900), profile == Profile::Sta2Classic, "{profile:?}: no shields, a scratch");
    }
}

/// A computer side with a base and a yard far away, and beside neither a badly damaged craft. `turns`: it has begun to turn into a station there.
fn turning_craft(profile: Profile, turns: bool) -> (Sim, EntityId) {
    let db = make_db(
        profile,
        RaceBoarding { retreat_strength: fx(0.20), crew_retreat_ratio: fx(0.0), ..RaceBoarding::default() },
        RaceRepair::default(),
        |u| match u.odf.as_str() {
            "fx_cruiser" => {
                u.class = sta_content::ClassLabel::new("evolver");
                u.shields.max = Fixed::ZERO;
                u.build.list = vec![sta_content::DefRef::new("fx_station")];
            }
            "fx_station" => {
                u.is_starbase = true;
                u.build.cost = Vec::new();
                u.build.ticks = 3000;
            }
            _ => {}
        },
    );
    let mut sim = make_sim(Arc::clone(&db), Control::Ai(String::new()), Vec::new());
    sim.set_base_site(PlayerId(1), v(-3000, 0));
    sim.spawn_def(db.key("fx_yard").unwrap(), PlayerId(1), v(-3000, 0), AHEAD).unwrap();
    let craft = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(1), OUT, AHEAD).unwrap();
    sim.unit_mut(craft).unwrap().hull[0] = Fixed::from_int(100);
    let mut commands = Vec::new();
    if turns {
        let order = Order::Build { builder: craft, what: db.key("fx_station").unwrap(), at: Some(OUT) };
        commands.push(Command { player: PlayerId(1), seq: 1, kind: CommandKind::Order(order) });
    }
    sim.step(&commands);
    assert_eq!(is_turning(&sim, craft), turns, "{profile:?}");
    (sim, craft)
}

/// Where [`turning_craft`] puts it.
const OUT: Vec3 = Vec3 { x: Fixed::ZERO, y: Fixed::ZERO, z: Fixed::from_int(600) };

fn is_turning(sim: &Sim, craft: EntityId) -> bool {
    sim.production.is_turning(sim.content.as_deref().unwrap(), &sim.units, craft)
}

const FAMILY: [Profile; 4] = [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];

#[test]
fn a_craft_that_turns_into_its_station_is_not_sent_home() {
    for profile in FAMILY {
        for turns in [true, false] {
            let (mut sim, craft) = turning_craft(profile, turns);
            for _ in 0..3 * TICK_HZ {
                sim.step(&[]);
            }
            let stays = sim.unit(craft).is_some_and(|u| u.pos == OUT && u.target.is_none());
            assert_eq!((stays, is_turning(&sim, craft)), (turns, turns), "{profile:?}: only an idle one leaves");
        }
    }
}

/// With an attack of its own it would count as attacking, and a craft that attacks is sent home once it is hit.
#[test]
fn a_craft_that_turns_into_its_station_takes_up_no_fight_and_keeps_its_build_under_fire() {
    for profile in FAMILY {
        let (mut sim, craft) = turning_craft(profile, true);
        let cruiser = sim.content.as_deref().unwrap().key("fx_cruiser").unwrap();
        let enemy = sim.spawn_def(cruiser, PlayerId(2), v(0, 900), AHEAD).unwrap();
        order_attack(&mut sim, PlayerId(2), enemy, craft);
        for _ in 0..3 * TICK_HZ {
            sim.unit_mut(craft).unwrap().hull[0] = Fixed::from_int(200);
            stamp_hit(&mut sim, craft);
            sim.step(&[]);
            assert_eq!(sim.weapons.attack_of(craft), None, "{profile:?}");
        }
        assert!(is_turning(&sim, craft), "{profile:?}");
    }
}

/// Armada I's craft have one pool, which STA64 keeps in the hull. The computer's craft leaves once that is below
/// `retreatStrength`, not with the first hit. While a nebula or a cloak holds the pool at zero, the points on record
/// count.
#[test]
fn an_armada_one_craft_retreats_by_its_one_pool() {
    let db = make_db(
        Profile::Sta1Classic,
        RaceBoarding { retreat_strength: fx(0.30), crew_retreat_ratio: fx(0.0), ..RaceBoarding::default() },
        RaceRepair::default(),
        |u| if u.odf == "fx_cruiser" { u.shields.max = Fixed::ZERO; },
    );
    for (pool, held, leaves) in [(800, None, false), (200, None, true), (0, Some(800), false), (0, Some(0), true)] {
        let mut sim = make_sim(Arc::clone(&db), Control::Ai(String::new()), Vec::new());
        sim.spawn_def(db.key("fx_yard").unwrap(), PlayerId(1), v(0, 0), AHEAD).unwrap();
        let ship = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(1), v(0, 600), AHEAD).unwrap();
        let enemy = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(2), v(0, 4000), AHEAD).unwrap();
        order_attack(&mut sim, PlayerId(1), ship, enemy);
        sim.unit_mut(ship).unwrap().hull[0] = Fixed::from_int(pool).max(crate::combat::casualty::A1_HEALTH_ZERO);
        if let Some(points) = held {
            sim.nebula_shields.hold_pool(ship, Fixed::from_int(points));
        }
        stamp_hit(&mut sim, ship);
        sim.step_ai_retreat();
        assert_eq!(sim.repairs().yard_of(ship).is_some(), leaves, "pool {pool}, on record {held:?}");
    }
}

/// A craft that leaves for a yard by itself leaves its group like one ordered there: the others go on to the group's
/// goal, and none of them follows it to the yard.
#[test]
fn a_craft_that_retreats_leaves_its_group() {
    let db = make_db(
        Profile::Sta2Classic,
        RaceBoarding { retreat_strength: fx(0.30), crew_retreat_ratio: fx(0.15), ..RaceBoarding::default() },
        RaceRepair::default(),
        |_| {},
    );
    let mut sim = make_sim(Arc::clone(&db), Control::Ai(String::new()), Vec::new());
    let yard = sim.spawn_def(db.key("fx_yard").unwrap(), PlayerId(1), v(0, 0), AHEAD).unwrap();
    let ships: Vec<EntityId> = (0..3).map(|i| sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(1), v(100 * i, 600), AHEAD).unwrap()).collect();
    let enemy = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(2), v(0, 9000), AHEAD).unwrap();
    let to = v(0, 8000);
    sim.step(&[Command { player: PlayerId(1), seq: 1, kind: CommandKind::Order(Order::Move { units: ships.clone(), to, queue: false, mode: None }) }]);
    let group = sim.group_of(ships[0]).map(|g| g.id);
    assert!(group.is_some() && ships.iter().all(|&id| sim.group_of(id).map(|g| g.id) == group), "one group under way");
    let leader = sim.group_of(ships[0]).unwrap().leader;

    // The leader fires back on the way and is hit below its retreat strength.
    sim.weapons.set_attack(leader, enemy);
    let unit = sim.unit_mut(leader).unwrap();
    unit.shields.now[0] = Fixed::from_int(40);
    unit.hull[0] = unit.hull[1] - Fixed::from_int(10);
    stamp_hit(&mut sim, leader);
    sim.step_ai_retreat();

    assert_eq!(sim.repairs().yard_of(leader), Some(yard), "it goes to the yard");
    assert!(sim.group_of(leader).is_none(), "and is out of the group");
    for &id in ships.iter().filter(|&&id| id != leader) {
        assert_eq!(sim.group_of(id).map(|g| g.id), group, "the others stay together");
        assert_ne!(sim.group_of(id).unwrap().leader, leader, "under one of their own");
    }
}

/// A player's repair order to a whole selection takes out of the group only the craft a yard takes: the others go on
/// together, and a later order to all of them makes one group again. Before: the order broke the group up for every
/// craft of the selection, damaged or not.
#[test]
fn a_repair_order_leaves_the_undamaged_of_a_group_together() {
    let db = make_db(Profile::Sta2Classic, RaceBoarding::default(), RaceRepair::default(), |_| {});
    let mut sim = make_sim(Arc::clone(&db), Control::Human, Vec::new());
    let yard = sim.spawn_def(db.key("fx_yard").unwrap(), PlayerId(1), v(0, 0), AHEAD).unwrap();
    let ships: Vec<EntityId> = (0..3).map(|i| sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(1), v(100 * i, 600), AHEAD).unwrap()).collect();
    let order = |seq, order| Command { player: PlayerId(1), seq, kind: CommandKind::Order(order) };
    let to = v(0, 8000);
    sim.step(&[order(1, Order::Move { units: ships.clone(), to, queue: false, mode: None })]);
    let group = sim.group_of(ships[0]).map(|g| g.id);
    assert!(group.is_some() && ships.iter().all(|&id| sim.group_of(id).map(|g| g.id) == group), "one group under way");

    let damaged = ships[1];
    let unit = sim.unit_mut(damaged).unwrap();
    unit.hull[0] = unit.hull[1] / Fixed::from_int(2);
    sim.step(&[order(2, Order::Repair { units: ships.clone(), yard: None })]);
    assert_eq!(sim.repairs().yard_of(damaged), Some(yard), "the damaged one goes to the yard");
    assert!(sim.group_of(damaged).is_none(), "and is out of the group");
    for &id in ships.iter().filter(|&&id| id != damaged) {
        assert_eq!(sim.repairs().yard_of(id), None);
        assert_eq!(sim.group_of(id).map(|g| g.id), group, "the others stay together");
        assert!(sim.unit(id).unwrap().target.is_some(), "and under way");
    }

    // The next order to the selection reaches it in the yard's line and groups all three again.
    sim.step(&[order(3, Order::Move { units: ships.clone(), to, queue: false, mode: None })]);
    assert_eq!(sim.repairs().yard_of(damaged), None, "the move takes it out of the line");
    let again = sim.group_of(damaged).map(|g| g.id);
    assert!(again.is_some() && ships.iter().all(|&id| sim.group_of(id).map(|g| g.id) == again), "one group again");
}

/// Without a yard the craft falls back to a spot at its base, and leaves its group as on the trip to a yard. Before:
/// it stayed the group's leader, and the others followed it home.
#[test]
fn a_craft_that_falls_back_to_its_base_leaves_its_group() {
    let site = v(-3000, -3000);
    for profile in HOOKS {
        let db = make_db(
            profile,
            RaceBoarding { retreat_strength: fx(0.50), crew_retreat_ratio: fx(0.15), ..RaceBoarding::default() },
            RaceRepair::default(),
            |_| {},
        );
        let mut sim = make_sim(Arc::clone(&db), Control::Ai(String::new()), vec![StartPos { slot: 1, pos: v(3000, -3000), heading: AHEAD }]);
        assert!(sim.set_base_site(PlayerId(1), site));
        let ships: Vec<EntityId> = (0..3).map(|i| sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(1), v(100 * i, 600), AHEAD).unwrap()).collect();
        let enemy = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(2), v(0, 2000), AHEAD).unwrap();
        sim.step(&[Command { player: PlayerId(1), seq: 1, kind: CommandKind::Order(Order::Move { units: ships.clone(), to: v(0, 8000), queue: false, mode: None }) }]);
        let group = sim.group_of(ships[0]).map(|g| g.id);
        assert!(group.is_some() && ships.iter().all(|&id| sim.group_of(id).map(|g| g.id) == group), "{profile:?}: one group under way");
        let leader = sim.group_of(ships[0]).unwrap().leader;

        sim.weapons.set_attack(leader, enemy);
        sim.unit_mut(leader).unwrap().shields.now[0] = Fixed::ZERO;
        sim.unit_mut(leader).unwrap().hull[0] = Fixed::from_int(200);
        under_fire_for_a_second(&mut sim, leader);

        assert!(sim.retreat_spots.rows().iter().any(|(id, _)| *id == leader), "{profile:?}: it falls back");
        assert!(sim.group_of(leader).is_none(), "{profile:?}: and is out of the group");
        for &id in ships.iter().filter(|&&id| id != leader) {
            assert_eq!(sim.group_of(id).map(|g| g.id), group, "{profile:?}: the others stay together");
        }
    }
}
