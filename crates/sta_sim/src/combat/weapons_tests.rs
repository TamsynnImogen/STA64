use super::weapons::*;
use crate::command::{Command, CommandKind, Order};
use crate::event::{SimEvent, Target};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, WorldSource};
use sta_content::FireArc;
use sta_core::{ContentKey, EntityId, Fixed, PlayerId, TeamId, Vec3};
use std::sync::Arc;

fn v(x: i32, y: i32, z: i32) -> Vec3 {
    Vec3 {
        x: Fixed::from_int(x),
        y: Fixed::from_int(y),
        z: Fixed::from_int(z),
    }
}

const AHEAD: (Fixed, Fixed) = (Fixed::ZERO, Fixed::ONE);

/// The `firing` fixture (bench/scenes/firing.ini) on the fake content: a
/// shooter at (2000, 0, 2000) facing +z and a target, both stationary. Fake
/// ships stand in for the Galaxy and the Borg cube (CON-03 brings the real
/// ODFs).
fn firing(target_at: Vec3) -> (Sim, EntityId, EntityId) {
    firing_in(sta_content::fake::db(), target_at)
}

fn firing_in(db: sta_content::ContentDb, target_at: Vec3) -> (Sim, EntityId, EntityId) {
    let seat = |id| PlayerSetup {
        id: PlayerId(id),
        team: TeamId(id),
        race: "fx".into(),
        control: Control::Idle,
    };
    let (cruiser, frigate) = (db.key("fx_cruiser").unwrap(), db.key("fx_frigate").unwrap());
    let setup = GameSetup {
        seed: 7,
        map: Arc::new(sta_content::MapDef::empty()),
        content: Arc::new(db),
        players: vec![seat(1), seat(2)],
        options: GameOptions::default(),
    };
    let mut sim = Sim::from_setup(&setup);
    let shooter = sim
        .spawn_def(cruiser, PlayerId(1), v(2000, 0, 2000), AHEAD)
        .unwrap();
    let target = sim
        .spawn_def(frigate, PlayerId(2), target_at, AHEAD)
        .unwrap();
    (sim, shooter, target)
}

fn attack(player: u8, shooter: EntityId, target: EntityId) -> Command {
    Command {
        player: PlayerId(player),
        seq: 0,
        kind: CommandKind::Order(Order::Attack {
            units: vec![shooter],
            target,
        }),
    }
}

/// `(tick, event)` for every Fired and Hit over `ticks` ticks; tick 0
/// carries `cmd`.
fn run(sim: &mut Sim, cmd: Option<Command>, ticks: u64) -> Vec<(u64, SimEvent)> {
    let mut out = Vec::new();
    for t in 0..ticks {
        let cmds: Vec<Command> = if t == 0 {
            cmd.clone().into_iter().collect()
        } else {
            Vec::new()
        };
        for e in sim.step(&cmds).events {
            // The first ship (the shooter) only; the target may shoot back.
            if matches!(
                e,
                SimEvent::Fired {
                    shooter: EntityId(1),
                    ..
                } | SimEvent::Hit {
                    by: EntityId(1),
                    ..
                }
            ) {
                out.push((t, e));
            }
        }
    }
    out
}

/// Ticks of the `Fired`s of one hardpoint and of the `Hit`s of its weapon.
fn marks(ev: &[(u64, SimEvent)], hp: u8) -> (Vec<u64>, Vec<u64>) {
    let weapon: Option<ContentKey> = ev.iter().find_map(|(_, e)| match e {
        SimEvent::Fired {
            weapon, hardpoint, ..
        } if *hardpoint == hp => Some(*weapon),
        _ => None,
    });
    let fired = ev
        .iter()
        .filter(|(_, e)| matches!(e, SimEvent::Fired { hardpoint, .. } if *hardpoint == hp))
        .map(|(t, _)| *t)
        .collect();
    let hits = ev
        .iter()
        .filter(|(_, e)| matches!(e, SimEvent::Hit { weapon: w, .. } if Some(*w) == weapon))
        .map(|(t, _)| *t)
        .collect();
    (fired, hits)
}

/// Done-when for SIM-04 (TOOL-02's bench runner does not exist yet):
/// `firing`'s `fire.start` is a `Fired`, `fire.end` is `Fired` + `duration`.
/// Beam (refire 45, duration 15): fires at 0, 45, 90, ..., hitting at once.
/// Torpedo (refire 90, 400 u/s = 13.33 u/tick over 350 u): fires at 0, 90,
/// first move on the next tick, arrives 27 ticks after firing.
#[test]
fn firing_scene_marks_at_expected_ticks() {
    let (mut sim, s, t) = firing(v(2000, 0, 2350));
    let ev = run(&mut sim, Some(attack(1, s, t)), 200);
    let (beam_fired, beam_hits) = marks(&ev, 0);
    assert_eq!(beam_fired, [0, 45, 90, 135, 180]);
    assert_eq!(beam_hits, beam_fired);
    let beam_ends: Vec<u64> = beam_fired.iter().map(|f| f + 15).collect();
    assert_eq!(beam_ends, [15, 60, 105, 150, 195]);
    let (tp_fired, tp_hits) = marks(&ev, 1);
    assert_eq!(tp_fired, [0, 90, 180]);
    assert_eq!(tp_hits, [27, 117]);
    // Everything is the cruiser shooting the frigate, which faces away from it.
    assert!(ev.iter().all(|(_, e)| match e {
        SimEvent::Fired {
            shooter, target, ..
        } => *shooter == s && *target == Target::Entity(t),
        SimEvent::Hit {
            target, by, facing, ..
        } => *target == t && *by == s && *facing == 1,
        _ => false,
    }));
    // Pinned: the digest of the run, mounts and shots included. Moved from
    // 0xe740_56a9_e426_fdd1 when SIM-05 began applying damage (shields drop).
    assert_eq!(crate::unit_status_tests::digest_before_crew(&sim), 0x357d_b900_f0d7_a140);
    assert_eq!(sim.digest(), 0x1141_876f_409b_389f);
}

#[test]
fn fire_arc_blocks_the_beam_but_not_the_torpedo() {
    // Behind the shooter: the beam's fore arc excludes it, the torpedo's
    // all-round mount fires.
    let (mut sim, s, t) = firing(v(2000, 0, 1650));
    // Engines off: an attacker in range would otherwise turn to face its
    // target (SIM-36) and bring the beam to bear.
    let u = sim.units.get_mut(s).unwrap();
    u.flags = u.flags.with(crate::view::UnitFlags::ENGINES_OFF, true);
    let ev = run(&mut sim, Some(attack(1, s, t)), 100);
    assert!(marks(&ev, 0).0.is_empty());
    assert_eq!(marks(&ev, 1).0, [0, 90]);
}

#[test]
fn range_limits_fire_and_enemies_are_found_without_an_order() {
    // 700 away: the beam's range of 600 falls short, the torpedo's 900 reaches.
    let (mut sim, ..) = firing(v(2000, 0, 2700));
    let ev = run(&mut sim, None, 60);
    assert!(marks(&ev, 0).0.is_empty());
    assert_eq!(marks(&ev, 1).0, [0]);
}

/// The fake content with `fire_reach_radii` set to `reach`, the shooter's bounding radius 40
/// and the target's 60.
fn reach_content(reach: bool) -> sta_content::ContentDb {
    reach_content_with(reach, 60)
}

/// As [`reach_content`], with the target's bounding radius `target`.
fn reach_content_with(reach: bool, target: i32) -> sta_content::ContentDb {
    let fake = sta_content::fake::db();
    let mut features = fake.features().clone();
    features.fire_reach_radii = reach;
    let mut b = sta_content::ContentDb::builder().profile(fake.profile()).features(features);
    for w in fake.weapons().cloned() {
        b = b.weapon(w);
    }
    for mut u in fake.units().cloned() {
        u.radius = match u.odf.as_str() {
            "fx_cruiser" => Fixed::from_int(40),
            "fx_frigate" => Fixed::from_int(target),
            _ => u.radius,
        };
        b = b.unit(u);
    }
    b.build().unwrap()
}

/// #883 `fire_reach_radii` (measured on stock Armada II): the beam (range 600) reaches a target
/// whose centre lies within range plus both radii (100), measured in 3D; without the switch,
/// centre to centre.
#[test]
fn fire_reach_adds_both_radii_in_three_dimensions() {
    for (reach, at, fires) in [
        (true, v(2000, 0, 2699), true),
        (true, v(2000, 0, 2701), false),
        // 650 on the plane, 300 up: about 716 apart in 3D.
        (true, v(2000, 300, 2650), false),
        (false, v(2000, 0, 2599), true),
        (false, v(2000, 0, 2650), false),
    ] {
        // No order: the idle pick, as the parked shooters on the bench (an order would close in).
        let (mut sim, ..) = firing_in(reach_content(reach), at);
        let ev = run(&mut sim, None, 30);
        assert_eq!(!marks(&ev, 0).0.is_empty(), fires, "reach {reach}, target at {at:?}");
    }
}

#[test]
fn arc_maths() {
    let arc = Some(FireArc {
        dir: (Fixed::ZERO, Fixed::ONE),
        min_dot: Fixed::from_f64(std::f64::consts::FRAC_1_SQRT_2),
    });
    let o = v(0, 0, 0);
    assert!(in_arc(AHEAD, arc, o, v(0, 0, 10)));
    assert!(in_arc(AHEAD, arc, o, v(9, 0, 10)));
    assert!(!in_arc(AHEAD, arc, o, v(11, 0, 10)));
    assert!(!in_arc(AHEAD, arc, o, v(0, 0, -10)));
    // Facing +x, ahead is +x; a starboard arc (dir +x) then looks toward -z.
    let east = (Fixed::ONE, Fixed::ZERO);
    assert!(in_arc(east, arc, o, v(10, 0, 0)));
    let stbd = Some(FireArc {
        dir: (Fixed::ONE, Fixed::ZERO),
        min_dot: Fixed::from_f64(std::f64::consts::FRAC_1_SQRT_2),
    });
    assert!(in_arc(east, stbd, o, v(0, 0, -10)));
    assert!(!in_arc(east, stbd, o, v(0, 0, 10)));
    assert!(in_arc(east, None, o, v(-5, 0, 5)));
}

/// The Armada II family's arc: 3-D from the shooter's centre and strict, where the flat wedge
/// of Armada I and Native is level and takes its edge.
#[test]
fn cone_maths() {
    let o = v(0, 0, 0);
    let arc = |min_dot: Fixed| FireArc { dir: (Fixed::ZERO, Fixed::ONE), min_dot };
    // About cos(0.58), the engines' default half-width.
    let narrow = arc(Fixed::from_f64(0.8365));
    assert!(in_cone(AHEAD, narrow, o, v(0, 0, 10)));
    assert!(in_cone(AHEAD, narrow, o, v(6, 0, 10)));
    assert!(!in_cone(AHEAD, narrow, o, v(7, 0, 10)));
    // Straight ahead on the plane but 45 degrees up: inside the flat wedge, outside the cone.
    assert!(in_arc(AHEAD, Some(narrow), o, v(0, 10, 10)));
    assert!(!in_cone(AHEAD, narrow, o, v(0, 10, 10)));
    assert!(in_cone(AHEAD, narrow, o, v(0, 5, 10)));
    // On the edge (90 degrees off a half-width of 90): the flat wedge takes it, the cone does not.
    let half = arc(Fixed::ZERO);
    assert!(in_arc(AHEAD, Some(half), o, v(10, 0, 0)));
    assert!(!in_cone(AHEAD, half, o, v(10, 0, 0)));
    assert!(in_cone(AHEAD, half, o, v(10, 0, 1)));
    // Dead astern: a half-width of exactly pi fails it, a wider one passes; so for a target at
    // the shooter's centre.
    let pi = arc(-Fixed::ONE);
    let open = arc(Fixed::from_int(-2));
    assert!(!in_cone(AHEAD, pi, o, v(0, 0, -10)));
    assert!(in_cone(AHEAD, pi, o, v(1, 0, -10)));
    assert!(in_cone(AHEAD, open, o, v(0, 0, -10)));
    assert!(!in_cone(AHEAD, pi, o, o));
    assert!(in_cone(AHEAD, open, o, o));
    assert!(in_arc(AHEAD, Some(narrow), o, o), "the flat wedge keeps a target at the centre");
    // Far apart: no overflow in the wide maths.
    assert!(in_cone(AHEAD, narrow, v(-30_000, 0, -30_000), v(-30_000, 100, 30_000)));
    // Facing east, a rear axis looks west.
    let west = (-Fixed::ONE, Fixed::ZERO);
    assert!(in_cone(west, narrow, o, v(-10, 0, 1)));
    assert!(!in_cone(west, narrow, o, v(10, 0, 1)));
    // INTERIM pitched cone: the height drops out, the bearing stays strict; straight above is
    // on the axis; the shooter's own centre is still dead astern.
    assert!(in_pitched_cone(AHEAD, narrow, o, v(0, 10, 10)));
    assert!(in_pitched_cone(AHEAD, narrow, o, v(0, 100, 1)));
    assert!(in_pitched_cone(AHEAD, narrow, o, v(0, 50, 0)));
    assert!(!in_pitched_cone(AHEAD, narrow, o, v(7, 30, 10)));
    assert!(!in_pitched_cone(AHEAD, half, o, v(10, 5, 0)));
    assert!(!in_pitched_cone(AHEAD, pi, o, o));
    assert!(!in_pitched_cone(AHEAD, arc(Fixed::from_int(2)), o, v(0, 50, 0)), "a closed arc stays closed");
    // A level hull is the plain cone; a hull pitched 45 degrees up looks at the target above the
    // bow and no longer at the one level ahead; pitched down, at the one below.
    let up = Fixed::from_f64(std::f64::consts::FRAC_PI_4);
    for to in [v(0, 0, 10), v(6, 0, 10), v(7, 0, 10), v(0, 10, 10), v(0, 5, 10)] {
        assert_eq!(in_hull_cone(AHEAD, Fixed::ZERO, narrow, o, to), in_cone(AHEAD, narrow, o, to), "{to:?}");
    }
    assert!(in_hull_cone(AHEAD, up, narrow, o, v(0, 10, 10)));
    assert!(!in_hull_cone(AHEAD, up, narrow, o, v(0, 0, 10)));
    assert!(in_hull_cone(AHEAD, -up, narrow, o, v(0, -10, 10)));
    assert!(!in_hull_cone(AHEAD, -up, narrow, o, v(0, 10, 10)));
    // The whole facing reversed (Roots' rear flag): heading and pitch both negated.
    assert!(in_hull_cone((Fixed::ZERO, -Fixed::ONE), -up, narrow, o, v(0, -10, -10)));
    assert!(!in_hull_cone(AHEAD, up, pi, o, o), "the centre is still dead astern");
}

/// The Armada II family's arc gate takes a craft's hull pitch where it has a pitch servo: the
/// engines' smooth control answers the pitched model axis as its facing (read from the
/// executable, static). Invented values.
#[test]
fn the_arc_gate_follows_the_hull_pitch() {
    use crate::kinematics::attitude::Attitude;
    let files = [
        ("ship", "classLabel = \"craft\"\nmaxHealth = 500\nweapon1 = \"gun\"\nweaponHardPoints1 = \"hp01\"\nphysicsFile = \"ship_phys\"\n"),
        ("ship_phys", "impulseSpeed = 50\ncombatSpeed = 40\npitchOmega = 1\npitchAlpha = 1\n"),
        ("gun", "classLabel = \"cannon\"\nrange = 650\nrestrictFireArc = 1\nfireArc = 0.5\nordName = \"round\"\n"),
        ("round", "classLabel = \"photontorpedo\"\ndamageBase = 1\n"),
    ];
    let names = files.iter().map(|(stem, _)| stem.to_string()).collect::<Vec<_>>();
    for (profile, rear) in [(sta_content::Profile::Sta2Classic, false), (sta_content::Profile::Fo4, false), (sta_content::Profile::Fo4, true)] {
        let gun = if rear { format!("{}fireEventID = \"Second\"\n", files[2].1) } else { files[2].1.to_owned() };
        let (db, _) = sta_content::odf::load_with(profile, &sta_content::Overrides::default(), &names, &mut |name, level| {
            let stem = name.strip_suffix(".odf")?;
            (level == 0).then_some(())?;
            if stem == "gun" {
                return Some(gun.clone());
            }
            files.iter().find(|(file, _)| *file == stem).map(|(_, body)| body.to_string())
        }).unwrap();
        let db = Arc::new(db.with_game_events(vec!["First".into(), "Second".into()]));
        let def = db.unit(db.key("ship").unwrap()).unwrap();
        let w = db.weapon(def.hardpoints[0].weapon.key).unwrap();
        let arc = ArcGate::for_unit_mount(&db, def, w, def.hardpoints[0].arc.filter(|_| db.legacy_fire_arcs(def, w)));
        let seat = |id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "test".into(), control: Control::Idle };
        let mut sim = Sim::from_setup(&GameSetup {
            seed: 1, content: db.clone(), map: Arc::new(sta_content::MapDef::empty()), players: vec![seat(0)], options: GameOptions::default(),
        });
        let id = sim.spawn_def(db.key("ship").unwrap(), PlayerId(0), v(1000, 0, 1000), AHEAD).unwrap();
        let sign = if rear { -1 } else { 1 };
        let (ahead, above) = (v(1000, 0, 1000 + 400 * sign), v(1000, 300 * sign, 1000 + 300 * sign));
        let unit = sim.units.get_mut(id).unwrap();
        assert!(arc.allows(unit, ahead), "{profile:?} rear {rear}: level hull, target on the axis");
        assert!(!arc.allows(unit, above), "{profile:?} rear {rear}: level hull, target 45 degrees off");
        unit.attitude = Some(Attitude { pitch: Fixed::from_f64(std::f64::consts::FRAC_PI_4), ..Attitude::default() });
        assert!(!arc.allows(unit, ahead), "{profile:?} rear {rear}: pitched hull, the level target is off the axis");
        assert!(arc.allows(unit, above), "{profile:?} rear {rear}: pitched hull looks at it");
    }
}

#[test]
fn orders_are_checked() {
    let (mut sim, s, t) = firing(v(2000, 0, 2350));
    // Player 2 may not order player 1's ship; an unarmed or missing target fails.
    let out = sim.step(&[attack(2, s, t), attack(1, s, EntityId(99))]);
    let rejected = out
        .events
        .iter()
        .filter(|e| matches!(e, SimEvent::Rejected { .. }))
        .count();
    assert_eq!(rejected, 2);
    assert_eq!(
        sim.step(&[attack(1, s, t)])
            .events
            .iter()
            .filter(|e| matches!(e, SimEvent::Rejected { .. }))
            .count(),
        0
    );
}

#[test]
fn stop_clears_the_attack_order() {
    let (mut sim, s, t) = firing(v(2000, 0, 2350));
    sim.step(&[attack(1, s, t)]);
    assert_eq!(sim.weapons.attack_of(s), Some(t));
    // Another player's stop does nothing to it; the owner's clears it.
    let stop = |p| Command {
        player: PlayerId(p),
        seq: 1,
        kind: CommandKind::Order(Order::Stop { units: vec![s] }),
    };
    sim.step(&[stop(2)]);
    assert_eq!(sim.weapons.attack_of(s), Some(t));
    sim.step(&[stop(1)]);
    assert_eq!(sim.weapons.attack_of(s), None);
    // So does the stop that leaves a producer its builds.
    sim.step(&[attack(1, s, t)]);
    assert_eq!(sim.weapons.attack_of(s), Some(t));
    sim.step(&[Command { kind: CommandKind::Order(Order::StopKeepingQueue { units: vec![s] }), ..stop(1) }]);
    assert_eq!(sim.weapons.attack_of(s), None);
}

#[test]
fn same_run_same_digest() {
    let d = || {
        let (mut sim, s, t) = firing(v(2000, 0, 2350));
        run(&mut sim, Some(attack(1, s, t)), 150);
        sim.digest()
    };
    assert_eq!(d(), d());
}

/// Artillery range exceeds its own sensors. Player 3 shares player 1's vision.
fn artillery() -> (Sim, EntityId, EntityId) {
    artillery_kind(sta_content::WeaponKind::Beam)
}

fn artillery_kind(kind: sta_content::WeaponKind) -> (Sim, EntityId, EntityId) {
    use sta_content::{ContentDb, DefRef, Hardpoint, UnitDef, WeaponDef};
    let mut weapon = WeaponDef::new("sight_gun", "phaser", kind);
    weapon.range = Fixed::from_int(600);
    weapon.damage = Fixed::ONE;
    weapon.refire = 1;
    weapon.shot_speed = Fixed::from_int(3000);
    let mut gun = UnitDef::new("sight_artillery", "craft");
    gun.hull = Fixed::from_int(100);
    gun.sensor = Fixed::from_int(100);
    gun.hardpoints.push(Hardpoint { weapon: DefRef::new("sight_gun"), node: "hp01".into(), arc: None });
    let mut scout = UnitDef::new("sight_scout", "craft");
    scout.hull = Fixed::from_int(100);
    scout.sensor = Fixed::from_int(100);
    let db = ContentDb::builder().weapon(weapon).unit(gun).unit(scout).build().unwrap();
    let setup = GameSetup {
        seed: 340, map: Arc::new(sta_content::MapDef::empty()), content: Arc::new(db),
        players: [(1,1), (2,2), (3,1)].into_iter().map(|(id,team)| PlayerSetup {
            id: PlayerId(id), team: TeamId(team), race: "test".into(), control: Control::Idle,
        }).collect(), options: GameOptions::default(),
    };
    let mut sim = Sim::from_setup(&setup);
    let gun = sim.content.as_ref().unwrap().key("sight_artillery").unwrap();
    let scout = sim.content.as_ref().unwrap().key("sight_scout").unwrap();
    let shooter = sim.spawn_def(gun, PlayerId(1), v(2000,0,2000), AHEAD).unwrap();
    let target = sim.spawn_def(scout, PlayerId(2), v(2000,0,2500), AHEAD).unwrap();
    (sim, shooter, target)
}

fn fired_by(events: &[SimEvent], shooter: EntityId) -> bool {
    events.iter().any(|e| matches!(e, SimEvent::Fired { shooter: s, .. } if *s == shooter))
}

#[test]
fn artillery_needs_current_shared_vision_for_ordered_and_automatic_fire() {
    for ordered in [false, true] {
        let (mut sim, shooter, target) = artillery();
        let cmds: Vec<_> = ordered.then(|| attack(1,shooter,target)).into_iter().collect();
        assert!(!fired_by(&sim.step(&cmds).events, shooter));
        let scout = sim.content.as_ref().unwrap().key("sight_scout").unwrap();
        let spotter = sim.spawn_def(scout, PlayerId(3), v(2000,0,2550), AHEAD).unwrap();
        assert!(fired_by(&sim.step(&[]).events, shooter), "allied spotter, ordered={ordered}");
        sim.despawn(spotter, None);
        assert!(!fired_by(&sim.step(&[]).events, shooter), "explored fog is not current vision");
        if ordered { assert_eq!(sim.weapons.attack_of(shooter), Some(target)); }
        // Even with current allied sight the weapon's range still applies.
        sim.units.get_mut(target).unwrap().pos = v(2000,0,2700);
        sim.spawn_def(scout, PlayerId(3), v(2000,0,2750), AHEAD).unwrap();
        assert!(!fired_by(&sim.step(&[]).events, shooter));
        // Return inside range, then cloak: allied sensors cannot reveal it.
        sim.units.get_mut(target).unwrap().pos = v(2000,0,2500);
        let entity = sim.units.get_mut(target).unwrap();
        entity.flags = entity.flags.with(crate::view::UnitFlags::CLOAKED, true);
        sim.spawn_def(scout, PlayerId(3), v(2000,0,2550), AHEAD).unwrap();
        assert!(!fired_by(&sim.step(&[]).events, shooter));
    }
}

#[test]
fn unknown_owners_get_no_seated_vision_but_seatless_legacy_api_is_omniscient() {
    let (mut sim, shooter, target) = artillery();
    sim.units.get_mut(shooter).unwrap().owner = PlayerId(9);
    assert!(!fired_by(&sim.step(&[attack(9,shooter,target)]).events, shooter));
    sim.players.clear();
    assert!(fired_by(&sim.step(&[]).events, shooter));
}


#[test]
fn launched_projectiles_survive_lost_sight_and_snapshot_resume() {
    let (mut sim, shooter,target)=artillery_kind(sta_content::WeaponKind::Projectile);
    sim.units.get_mut(target).unwrap().pos=v(2000,0,2080);
    assert!(fired_by(&sim.step(&[attack(1,shooter,target)]).events,shooter));
    sim.units.get_mut(target).unwrap().pos=v(2000,0,2500);
    let bytes=sim.snapshot();
    let mut restored=Sim::from_snapshot(&bytes,sim.content.clone()).unwrap();
    let mut hit=false;
    for _ in 0..10 {
        let a=sim.step(&[]); let b=restored.step(&[]);
        assert_eq!(a.view.digest,b.view.digest);
        assert_eq!(a.events,b.events);
        assert!(!fired_by(&a.events,shooter),"no new shot without sight");
        hit |= a.events.iter().any(|e|matches!(e,SimEvent::Hit {target:t,by,..} if *t==target && *by==shooter));
    }
    assert!(hit,"already launched projectile should still arrive");
}

#[test]
fn invalid_as_target_units_are_not_picked_automatically() {
    use sta_content::{ContentDb, DefRef, Hardpoint, UnitDef, WeaponDef, WeaponKind};
    for invalid in [false, true] {
        let mut weapon = WeaponDef::new("gun", "phaser", WeaponKind::Beam);
        weapon.range = Fixed::from_int(600);
        weapon.damage = Fixed::ONE;
        weapon.refire = 1;
        let mut gun = UnitDef::new("shooter", "craft");
        gun.hull = Fixed::from_int(100);
        gun.sensor = Fixed::from_int(300);
        gun.hardpoints.push(Hardpoint { weapon: DefRef::new("gun"), node: "hp01".into(), arc: None });
        let mut dummy = UnitDef::new("dummy", "craft");
        dummy.hull = Fixed::from_int(100);
        dummy.invalid_as_target = invalid;
        let db = ContentDb::builder().weapon(weapon).unit(gun).unit(dummy).build().unwrap();
        let setup = GameSetup {
            seed: 1, map: Arc::new(sta_content::MapDef::empty()), content: Arc::new(db),
            players: [(1, 1), (2, 2)].into_iter().map(|(id, team)| PlayerSetup {
                id: PlayerId(id), team: TeamId(team), race: "test".into(), control: Control::Idle,
            }).collect(), options: GameOptions::default(),
        };
        let mut sim = Sim::from_setup(&setup);
        let key = |n| sim.content.as_ref().unwrap().key(n).unwrap();
        let (gun, dummy) = (key("shooter"), key("dummy"));
        let s = sim.spawn_def(gun, PlayerId(1), v(2000, 0, 2000), AHEAD).unwrap();
        let t = sim.spawn_def(dummy, PlayerId(2), v(2000, 0, 2100), AHEAD).unwrap();
        // Automatic fire.
        assert_eq!(fired_by(&sim.step(&[]).events, s), !invalid, "auto, invalid={invalid}");
        // An explicit order is accepted either way.
        let out = sim.step(&[attack(1, s, t)]);
        assert!(!out.events.iter().any(|e| matches!(e, SimEvent::Rejected { .. })), "order, invalid={invalid}");
    }
}

fn shooter_fired(ev: &[(u64, SimEvent)]) -> bool {
    ev.iter().any(|(_, e)| matches!(e, SimEvent::Fired { .. }))
}

/// A station under construction does not acquire or fire; once complete it does (stated by a
/// player). The unit stands in for the station: the gate is on the build progress.
#[test]
fn an_armed_unit_under_construction_holds_fire_until_complete() {
    let (mut sim, shooter, target) = firing(v(2000, 0, 2300));
    sim.units.get_mut(shooter).unwrap().progress = Some(Fixed::from_int(1) / Fixed::from_int(2));
    let ordered = sim.step(&[attack(1, shooter, target)]).events;
    assert!(sim.weapons.attack_of(shooter).is_none(), "an unfinished unit takes no attack order");
    assert!(!ordered.iter().any(|e| matches!(e, SimEvent::Fired { shooter: s, .. } if *s == shooter)));
    let ev = run(&mut sim, None, 120);
    assert!(!shooter_fired(&ev), "no shot while under construction");

    sim.units.get_mut(shooter).unwrap().progress = None;
    let ev = run(&mut sim, None, 120);
    assert!(shooter_fired(&ev), "fires once complete");
}

/// A save and reload in the middle of construction keeps the state: still no fire, then fire.
#[test]
fn a_snapshot_in_the_middle_of_construction_keeps_the_unfinished_state() {
    let (mut sim, shooter, _) = firing(v(2000, 0, 2300));
    sim.units.get_mut(shooter).unwrap().progress = Some(Fixed::from_int(1) / Fixed::from_int(4));
    let _ = run(&mut sim, None, 30);
    let bytes = sim.snapshot();
    let mut restored = Sim::from_snapshot(&bytes, sim.content.clone()).unwrap();
    assert_eq!(restored.unit(shooter).unwrap().progress, sim.unit(shooter).unwrap().progress);
    assert!(!shooter_fired(&run(&mut restored, None, 120)));
    restored.units.get_mut(shooter).unwrap().progress = None;
    assert!(shooter_fired(&run(&mut restored, None, 120)));
}

/// #883 `fire_reach_radii`: an attack approach stops once the target is within range plus both
/// radii (the torpedo's 900 plus 340: past the bare range), and in 3D: a target well above the
/// shooter is closed on until it is in reach, then fired on.
#[test]
fn an_attack_approach_stops_within_the_reach_with_radii_and_in_three_dimensions() {
    for (at, flat_only) in [(v(2000, 0, 5000), true), (v(2000, 500, 5000), false)] {
        let (mut sim, s, t) = firing_in(reach_content_with(true, 300), at);
        sim.step(&[attack(1, s, t)]);
        // Where the two stand when the torpedo first fires.
        let fired = (0..1200).find_map(|_| {
            let out = sim.step(&[]);
            out.events.iter().any(|e| matches!(e, SimEvent::Fired { shooter, hardpoint: 1, .. } if *shooter == s))
                .then(|| (sim.unit(s).unwrap().pos, sim.unit(t).unwrap().pos))
        });
        let Some((a, b)) = fired else { panic!("the torpedo never fires at a target at {at:?}") };
        assert!(within_3d(a, b, Fixed::from_int(1240)), "stopped in reach: {a:?} {b:?}");
        if flat_only {
            assert!(!within_3d(a, b, Fixed::from_int(900)), "stopped beyond the bare range: {a:?} {b:?}");
        }
    }
}

/// The fake content under `profile`: the cruiser with a hull circle and a class radius of 40, the frigate with a hull
/// circle of `hull`, a class radius of 200 and its shape 80 ahead of its origin; the cruiser's shape `behind` its own.
fn class_radius_content(profile: sta_content::Profile, hull: i32, behind: i32) -> sta_content::ContentDb {
    let fake = sta_content::fake::db();
    let mut b = sta_content::ContentDb::builder().profile(profile).features(profile.features());
    for w in fake.weapons().cloned() {
        b = b.weapon(w);
    }
    let a2 = profile.is_armada2();
    for mut u in fake.units().cloned() {
        match u.odf.as_str() {
            "fx_cruiser" => {
                u.radius = Fixed::from_int(40);
                if behind > 0 {
                    u.shield_geometry = Some(sta_content::def::ShieldGeometry { centre: v(0, 0, -behind), axes: v(20, 20, 40) });
                }
            }
            "fx_frigate" => {
                u.radius = Fixed::from_int(hull);
                u.build_radius = Fixed::from_int(if a2 { 200 } else { 0 });
                u.shield_geometry = Some(sta_content::def::ShieldGeometry { centre: v(0, 0, 80), axes: v(100, 60, 200) });
            }
            _ => {}
        }
        b = b.unit(u);
    }
    b.build().unwrap()
}

/// Armada II family: weapons reach by the class radii about the middle of the shape, whether the hull circle is wider or
/// narrower; Armada I by neither radius, on the plane.
#[test]
fn weapons_reach_by_the_class_radii_about_the_shape() {
    use sta_content::Profile;
    let range = Fixed::from_int(600);
    for hull in [330, 120] {
        for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            // The target faces +z, so its shape's middle is at 80 more: 600 + 40 + 200 from there.
            for (z, near) in [(2759, true), (2761, false), (1081, true), (1079, false)] {
                let (sim, s, t) = firing_in(class_radius_content(profile, hull, 0), v(2000, 0, z));
                let (u, t) = (sim.units.get(s).unwrap(), sim.units.get(t).unwrap());
                let db = sim.content.as_deref().unwrap();
                assert_eq!(in_fire_reach(db, u, t, range), near, "{profile:?}, hull {hull}, at {z}");
                assert_eq!(sphere_gap(db, u, t) <= range, near, "{profile:?}, hull {hull}, at {z}: gap");
            }
        }
        for (z, near) in [(2600, true), (2601, false)] {
            let (sim, s, t) = firing_in(class_radius_content(Profile::Sta1Classic, hull, 0), v(2000, 0, z));
            let (u, t) = (sim.units.get(s).unwrap(), sim.units.get(t).unwrap());
            assert_eq!(in_fire_reach(sim.content.as_deref().unwrap(), u, t, range), near, "Armada I, hull {hull}, at {z}");
        }
    }
}

/// Armada II family: a ship sent to attack stops within the reach of its weapons and fires, whichever side it comes from
/// and also when its own shape lies far behind its origin.
#[test]
fn an_attacker_stops_within_reach_from_every_side() {
    use sta_content::Profile;
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        for (hull, behind) in [(330, 0), (120, 0), (120, 120)] {
            for (x, z) in [(0, 1), (1, 1), (1, 0), (1, -1), (0, -1), (-1, -1), (-1, 0), (-1, 1)] {
                let (mut sim, s, t) = firing_in(class_radius_content(profile, hull, behind), v(2000 + 2500 * x, 0, 2000 + 2500 * z));
                let db = sim.content.clone().unwrap();
                let range = crate::movement::approach::attack_range(&db, db.unit(sim.units.get(s).unwrap().def).unwrap()).unwrap();
                sim.units.get_mut(t).unwrap().hull = [Fixed::from_int(1_000_000); 2];
                sim.step(&[attack(1, s, t)]);
                let mut fired = 0;
                for tick in 0..2400 {
                    let out = sim.step(&[]);
                    fired += u32::from(tick >= 1800 && out.events.iter().any(|e| matches!(e, SimEvent::Fired { shooter, .. } if *shooter == s)));
                }
                let (u, at) = (sim.units.get(s).unwrap(), sim.units.get(t).unwrap());
                let tag = format!("{profile:?}, hull {hull}, own shape {behind} behind, from ({x}, {z}): {:?}", u.pos.to_f32());
                assert!(in_fire_reach(&db, u, at, range), "{tag}: out of reach");
                assert!(fired > 0, "{tag}: silent");
            }
        }
    }
}
