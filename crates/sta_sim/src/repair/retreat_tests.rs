//! Tests for AI-controlled craft retreat-to-repair (`retreatStrength`, `crewRetreatRatio`,
//! `crewRedStatus`) across Armada I, stock Armada II, and the Fleet Operations hook profiles.

use std::sync::Arc;

use sta_content::{ContentDb, MapDef, Profile, RaceBoarding, RaceRepair, StartPos, UnitDef};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3, TICK_HZ};

use crate::command::{Command, CommandKind, Edit, Order};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, WorldSource};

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

#[test]
fn fo_hooks_warp_to_rally_point_when_no_yard_exists_while_stock_a2_does_not() {
    let rally = v(-3000, -3000);
    let starts = vec![StartPos { slot: 1, pos: rally, heading: (Fixed::ZERO, Fixed::ONE) }];
    for (profile, expects_warp) in [
        (Profile::Fo3, true),
        (Profile::FleetOps4, true),
        (Profile::Fo4, true),
        (Profile::Sta2Classic, false),
    ] {
        let db = make_db(
            profile,
            RaceBoarding { retreat_strength: fx(0.50), crew_retreat_ratio: fx(0.15), ..RaceBoarding::default() },
            RaceRepair::default(),
            |_| {},
        );
        let mut sim = make_sim(Arc::clone(&db), Control::Ai(String::new()), starts.clone());
        let ship = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(1), v(0, 600), (Fixed::ZERO, Fixed::ONE)).unwrap();
        let enemy = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(2), v(0, 2000), (Fixed::ZERO, Fixed::ONE)).unwrap();

        sim.unit_mut(ship).unwrap().shields.now[0] = Fixed::ZERO;
        sim.unit_mut(ship).unwrap().hull[0] = Fixed::from_int(200);
        order_attack(&mut sim, PlayerId(1), ship, enemy);
        stamp_hit(&mut sim, ship);
        sim.step(&[]);

        if expects_warp {
            assert_eq!(sim.weapons.attack_of(ship), None, "{profile:?}: attack cancelled on fallback warp");
            assert_eq!(sim.unit(ship).unwrap().target, Some(rally), "{profile:?}: warps to rally point");
        } else {
            assert_eq!(sim.weapons.attack_of(ship), Some(enemy), "{profile:?}: stock A2 has no fallback warp");
        }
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
fn fo_can_shipyard_repair_false_falls_back_to_warp_even_with_a_yard_and_prefers_latest_base() {
    let start_pos = v(-3000, -3000);
    let starts = vec![StartPos { slot: 1, pos: start_pos, heading: (Fixed::ZERO, Fixed::ONE) }];
    let db = make_db(
        Profile::Fo4,
        RaceBoarding { retreat_strength: fx(0.50), crew_retreat_ratio: fx(0.15), ..RaceBoarding::default() },
        RaceRepair::default(),
        |u| {
            if u.odf == "fx_cruiser" {
                u.repair.can_shipyard_repair = Some(false);
            } else if u.odf == "fx_station" {
                u.is_starbase = true;
            }
        },
    );
    let mut sim = make_sim(Arc::clone(&db), Control::Ai(String::new()), starts);
    let _yard = sim.spawn_def(db.key("fx_yard").unwrap(), PlayerId(1), v(0, 0), (Fixed::ZERO, Fixed::ONE)).unwrap();
    let _older_base = sim.spawn_def(db.key("fx_station").unwrap(), PlayerId(1), v(-1000, -1000), (Fixed::ZERO, Fixed::ONE)).unwrap();
    let latest_base_pos = v(-2000, 1500);
    let _latest_base = sim.spawn_def(db.key("fx_station").unwrap(), PlayerId(1), latest_base_pos, (Fixed::ZERO, Fixed::ONE)).unwrap();
    let ship = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(1), v(0, 600), (Fixed::ZERO, Fixed::ONE)).unwrap();
    let enemy = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(2), v(0, 2000), (Fixed::ZERO, Fixed::ONE)).unwrap();

    sim.unit_mut(ship).unwrap().shields.now[0] = Fixed::ZERO;
    sim.unit_mut(ship).unwrap().hull[0] = Fixed::from_int(200);
    order_attack(&mut sim, PlayerId(1), ship, enemy);
    stamp_hit(&mut sim, ship);
    sim.step(&[]);

    assert_eq!(sim.repairs().yard_of(ship), None, "canShipyardRepair = 0 refuses yard repair");
    assert_eq!(sim.weapons.attack_of(ship), None, "attack cancelled when fallback warp accepted");
    assert_eq!(sim.unit(ship).unwrap().target, Some(latest_base_pos), "warps to most recently founded base");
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
