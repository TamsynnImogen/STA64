//! The Armada II family computer seats' red-alert pursuit (`aiName`, #2400), over authored
//! content (no game data).

use std::sync::Arc;

use sta_content::{ContentDb, DefRef, Hardpoint, MapDef, PathingRules, Profile, Rules, UnitDef, WeaponDef, WeaponKind};
use sta_core::TeamId;

use crate::command::{AlertState, AutonomyKind, AutonomyLevel, Command, CommandKind, Edit, Order, ScoutPlan};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::view::UnitFlags;
use crate::warp_override_tests::script;
use crate::{EntityId, Fixed, PlayerId, Sim, Vec3, WorldSource};

const A2_FAMILY: [Profile; 4] = [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];

fn v(x: i32, z: i32) -> Vec3 {
    Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::from_int(z) }
}

/// `pu_ship` (gun range 400, scan 1000), `pu_meek` (`canAttack = 0`), `pu_scout` (`scout = 1`),
/// `pu_sniper` (gun range 1500, cannot move) and `pu_target` (unarmed, cannot move).
fn db(profile: Profile) -> Arc<ContentDb> {
    let gun = |odf: &str, range: i32| {
        let mut w = WeaponDef::new(odf, "phaser", WeaponKind::Beam);
        w.range = Fixed::from_int(range);
        w.damage = Fixed::from_int(10);
        w.refire = 15;
        w.duration = 5;
        w
    };
    let mut ship = UnitDef::new("pu_ship", "craft");
    ship.race = "pu".into();
    ship.movement = sta_content::MoveStats::from_f32(140.0, 1.0, 1.0, 1.0, 1.0);
    ship.radius = Fixed::from_int(20);
    ship.sensor = Fixed::from_int(1000);
    ship.hull = Fixed::from_int(100_000);
    ship.hardpoints = vec![Hardpoint { weapon: DefRef::new("pu_gun"), node: "hp01".into(), arc: None }];
    let mut meek = ship.clone();
    meek.odf = "pu_meek".into();
    meek.stats.can_attack = Some(false);
    let mut scout = ship.clone();
    scout.odf = "pu_scout".into();
    scout.scout = true;
    let mut sniper = ship.clone();
    sniper.odf = "pu_sniper".into();
    sniper.movement = sta_content::MoveStats::from_f32(0.0, 0.0, 0.0, 0.0, 0.0);
    sniper.sensor = Fixed::from_int(2000);
    sniper.hardpoints = vec![Hardpoint { weapon: DefRef::new("pu_long"), node: "hp01".into(), arc: None }];
    let mut target = sniper.clone();
    target.odf = "pu_target".into();
    target.hardpoints.clear();
    let off = PathingRules { enabled: false, ..Default::default() };
    Arc::new(
        ContentDb::builder()
            .profile(profile)
            .features(profile.features())
            .weapon(gun("pu_gun", 400))
            .weapon(gun("pu_long", 1500))
            .unit(ship)
            .unit(meek)
            .unit(scout)
            .unit(sniper)
            .unit(target)
            .build()
            .expect("consistent")
            .with_rules(Rules::default().with_pathing(off)),
    )
}

/// Seat 1 is a human, seat 2 under `control`; a skirmish.
fn game(profile: Profile, control: Control) -> Sim {
    game_in(profile, control, false)
}

/// [`game`], in a scripted mission when `mission`.
fn game_in(profile: Profile, control: Control, mission: bool) -> Sim {
    let mut map = MapDef::empty();
    if mission {
        map.mission = Some("pu_mission.lua".into());
    }
    map.bounds = (Vec3 { x: Fixed::ZERO, y: Fixed::from_int(-500), z: Fixed::ZERO }, Vec3 { x: Fixed::from_int(8000), y: Fixed::from_int(500), z: Fixed::from_int(8000) });
    let seat = |id, control| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "pu".into(), control };
    Sim::from_setup(&GameSetup { seed: 5, map: Arc::new(map), content: db(profile), players: vec![seat(1, Control::Human), seat(2, control)], options: GameOptions::default() })
}

fn computer() -> Control {
    Control::Ai("skirmish".into())
}

fn put(sim: &mut Sim, odf: &str, owner: u8, at: Vec3) -> EntityId {
    let key = sim.content().unwrap().key(odf).unwrap();
    sim.spawn_def(key, PlayerId(owner), at, (Fixed::ZERO, Fixed::ONE)).unwrap()
}

fn run(sim: &mut Sim, ticks: u32) {
    for _ in 0..ticks {
        WorldSource::step(sim, &[]);
    }
}

/// Seat 2's `odf` at the centre, an unarmed enemy 800 away: inside its scan radius, outside its
/// gun range. `setup` runs before the first step. Whether the unit takes an attack order on the
/// enemy within a second.
fn pursues_scanned_enemy(profile: Profile, control: Control, odf: &str, setup: impl FnOnce(&mut Sim, EntityId)) -> bool {
    pursues_scanned_enemy_in(profile, control, false, odf, setup)
}

fn pursues_scanned_enemy_in(profile: Profile, control: Control, mission: bool, odf: &str, setup: impl FnOnce(&mut Sim, EntityId)) -> bool {
    let mut sim = game_in(profile, control, mission);
    let ship = put(&mut sim, odf, 2, v(3000, 3000));
    let enemy = put(&mut sim, "pu_target", 1, v(3800, 3000));
    setup(&mut sim, ship);
    run(&mut sim, 30);
    sim.weapons.attack_of(ship) == Some(enemy)
}

#[test]
fn an_idle_computer_craft_at_red_attacks_the_enemy_its_idle_pick_holds_out_of_gun_range() {
    for profile in A2_FAMILY {
        for mission in [false, true] {
            assert!(pursues_scanned_enemy_in(profile, computer(), mission, "pu_ship", |_, _| {}), "{profile:?} mission {mission}");
            // A human seat's craft has no such branch, and the assist has nothing to answer.
            assert!(!pursues_scanned_enemy_in(profile, Control::Remote, mission, "pu_ship", |_, _| {}), "{profile:?} mission {mission}");
        }
    }
}

#[test]
fn the_pursuit_leaves_derelicts_alone() {
    for profile in A2_FAMILY {
        assert!(!pursues_scanned_enemy(profile, computer(), "pu_ship", |sim, _| {
            let enemy = sim.units.iter().find(|u| u.owner == PlayerId(1)).unwrap().id;
            sim.subsystems.edit(enemy, |r| r.derelict = true);
        }), "{profile:?}");
    }
}

/// An idle seat stands in for a mission's own computer side: it pursues in a scripted mission
/// only, not in a skirmish (an Idle or agent-played seat, a seat whose AI was switched off).
#[test]
fn an_idle_seat_pursues_only_in_a_scripted_mission() {
    for profile in A2_FAMILY {
        assert!(pursues_scanned_enemy_in(profile, Control::Idle, true, "pu_ship", |_, _| {}), "{profile:?}");
        assert!(!pursues_scanned_enemy_in(profile, Control::Idle, false, "pu_ship", |_, _| {}), "{profile:?}");
    }
}

/// A mission script's switch of a seat's AI team flag (`ai_team`) decides whether its craft pursue:
/// a human seat set true pursues; a mission computer seat made human (`Player.isAI = false`) does
/// not, until `SetIsAITeam` sets it again; `SetIsAITeam(computer seat, false)` alone is forced back.
#[test]
fn the_ai_team_flag_a_mission_script_writes_decides_the_pursuit() {
    let set = |ai, lobby| Edit::AiTeam { seat: PlayerId(2), ai, lobby };
    for profile in A2_FAMILY {
        assert!(pursues_scanned_enemy_in(profile, Control::Remote, true, "pu_ship", |s, _| assert!(script(s, set(true, false)))), "{profile:?}");
        assert!(pursues_scanned_enemy_in(profile, Control::Idle, true, "pu_ship", |s, _| assert!(script(s, set(false, false)))), "{profile:?}");
        assert!(!pursues_scanned_enemy_in(profile, Control::Idle, true, "pu_ship", |s, _| assert!(script(s, set(false, true)))), "{profile:?}");
        assert!(!pursues_scanned_enemy_in(profile, computer(), false, "pu_ship", |s, _| assert!(script(s, set(false, true)))), "{profile:?}");
        assert!(pursues_scanned_enemy_in(profile, Control::Idle, true, "pu_ship", |s, _| {
            assert!(script(s, set(false, true)));
            assert!(script(s, set(true, false)));
        }), "{profile:?}");
    }
}

/// The scripted-mission mark survives a snapshot.
#[test]
fn the_scripted_mission_mark_survives_a_snapshot() {
    for mission in [false, true] {
        let sim = game_in(Profile::Fo4, Control::Idle, mission);
        let back = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).expect("loads");
        assert_eq!(back.scripted_mission, mission);
    }
}

/// A computer craft queued or docked at a yard for repair is not in the stop state and does not
/// leave to pursue an enemy in its scan radius.
#[test]
fn a_computer_craft_at_a_yard_for_repair_does_not_pursue() {
    let fake = sta_content::fake::db();
    let mut b = ContentDb::builder().profile(Profile::Sta2Classic).features(Profile::Sta2Classic.features());
    for w in fake.weapons() {
        b = b.weapon(w.clone());
    }
    for u in fake.units() {
        let mut u = u.clone();
        if u.odf == "fx_yard" {
            u.repair.repair_facility = Some(true);
        }
        b = b.unit(u);
    }
    let db = Arc::new(b.build().unwrap().with_rules(fake.rules().clone()));
    let seat = |id: u8, control| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control };
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 5,
        map: Arc::new(sta_content::fake::two_bases()),
        content: Arc::clone(&db),
        players: vec![seat(0, computer()), seat(1, Control::Remote)],
        options: GameOptions::default(),
    });
    let ahead = (Fixed::ZERO, Fixed::ONE);
    let yard = sim.spawn_def(db.key("fx_yard").unwrap(), PlayerId(0), v(0, 0), ahead).unwrap();
    let ship = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(0), v(0, 300), ahead).unwrap();
    // Within the ship's scan radius, unarmed and still.
    let enemy = sim.spawn_def(db.key("fx_miner").unwrap(), PlayerId(1), v(0, 1000), ahead).unwrap();
    let u = sim.units.get_mut(enemy).unwrap();
    u.flags = u.flags.with(UnitFlags::ENGINES_OFF, true);
    sim.units.get_mut(ship).unwrap().hull[0] = Fixed::from_int(1);
    assert!(sim.apply_repair(PlayerId::SCRIPT, &[ship], Some(yard), false));
    let mut held = false;
    for _ in 0..30 * 60 {
        WorldSource::step(&mut sim, &[]);
        let queued = sim.repairs.yard_of(ship).is_some();
        if !queued {
            break;
        }
        held |= sim.movement.course(ship).is_none_or(|c| c.waypoints.is_empty()) && sim.unit(ship).unwrap().target.is_none();
        assert_eq!(sim.weapons.attack_of(ship), None, "pursued from the yard");
    }
    assert!(held, "the ship sat at the yard with no course of its own");
}

#[test]
fn yellow_green_and_can_not_attack_craft_do_not_pursue() {
    for profile in A2_FAMILY {
        for level in [AlertState::Yellow, AlertState::Green] {
            assert!(!pursues_scanned_enemy(profile, computer(), "pu_ship", |sim, ship| assert!(script(sim, Edit::Alert(ship, level)))), "{profile:?} {level:?}");
        }
        assert!(!pursues_scanned_enemy(profile, computer(), "pu_meek", |_, _| {}), "{profile:?}");
    }
}

#[test]
fn the_special_forces_flag_does_not_stop_the_pursuit() {
    for profile in A2_FAMILY {
        assert!(pursues_scanned_enemy(profile, computer(), "pu_ship", |sim, ship| assert!(script(sim, Edit::SpecialForces(ship, true)))), "{profile:?}");
    }
}

#[test]
fn a_cloaked_computer_craft_pursues_only_under_roots() {
    for profile in A2_FAMILY {
        let cloak = |sim: &mut Sim, ship: EntityId| {
            let u = sim.units.get_mut(ship).unwrap();
            u.flags = u.flags.with(UnitFlags::CLOAKED, true);
        };
        // One tick: the pursuit runs before anything could change the flag.
        let mut sim = game(profile, computer());
        let ship = put(&mut sim, "pu_ship", 2, v(3000, 3000));
        let enemy = put(&mut sim, "pu_target", 1, v(3800, 3000));
        cloak(&mut sim, ship);
        WorldSource::step(&mut sim, &[]);
        assert_eq!(sim.weapons.attack_of(ship) == Some(enemy), profile == Profile::Fo4, "{profile:?}");
    }
}

#[test]
fn outside_missions_a_scout_flagged_computer_craft_pursues_only_under_roots() {
    for profile in A2_FAMILY {
        // The seat's scouting plan marks a skirmish (the draw itself is the computer player's).
        let skirmish = |sim: &mut Sim, _: EntityId| {
            let plan = Command { player: PlayerId(2), seq: 0, kind: CommandKind::ScoutPlan(ScoutPlan { roam: Fixed::ZERO }) };
            WorldSource::step(sim, &[plan]);
        };
        assert_eq!(pursues_scanned_enemy(profile, computer(), "pu_scout", skirmish), profile == Profile::Fo4, "{profile:?}");
        // In a mission (no plan) the routine goes straight to the pursuit.
        assert!(pursues_scanned_enemy(profile, computer(), "pu_scout", |_, _| {}), "{profile:?}");
    }
}

/// Seat 2's craft at `level` movement autonomy, hit by an enemy sniper from beyond its scan
/// radius. Whether it takes an attack order on the sniper within ten seconds.
fn answers_the_sniper(profile: Profile, control: Control, level: AutonomyLevel) -> bool {
    let mut sim = game(profile, control);
    let ship = put(&mut sim, "pu_ship", 2, v(3000, 3000));
    let sniper = put(&mut sim, "pu_sniper", 1, v(4400, 3000));
    let autonomy = Command { player: PlayerId::BENCH, seq: 0, kind: CommandKind::Order(Order::Autonomy { units: vec![ship], kind: AutonomyKind::Movement, level }) };
    let fire = Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(Order::Attack { units: vec![sniper], target: ship }) };
    WorldSource::step(&mut sim, &[autonomy, fire]);
    for _ in 0..30 * 10 {
        WorldSource::step(&mut sim, &[]);
        if sim.weapons.attack_of(ship) == Some(sniper) {
            return true;
        }
    }
    false
}

#[test]
fn under_roots_a_computer_craft_at_medium_or_low_autonomy_answers_its_attacker() {
    for level in [AutonomyLevel::Low, AutonomyLevel::Medium] {
        assert!(answers_the_sniper(Profile::Fo4, computer(), level), "{level:?}");
        // Roots' assist acts only at high autonomy, so a human seat's craft stays.
        assert!(!answers_the_sniper(Profile::Fo4, Control::Remote, level), "{level:?}");
    }
    for profile in A2_FAMILY {
        assert!(answers_the_sniper(profile, computer(), AutonomyLevel::High), "{profile:?}");
    }
}
