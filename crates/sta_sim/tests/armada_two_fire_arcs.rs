//! Restricted fire arcs in the Armada II family (stock, Fleet Operations 3.x and 4, Roots): a
//! weapon with `restrictFireArc` fires only at targets inside `fireArc` of its shooter's bow,
//! tested from the shooter's centre and strictly (in 3-D: about world +z for a unit with no
//! movement control, about the hull's pitched facing for a craft with a pitch servo; with the
//! axis pitched toward the target for other units that move, INTERIM); Roots turns the arc to the rear when
//! `fireEventID` names an event other than the events table's first. Armada I keeps its flat
//! bow wedge, Native its own switch. Read from the executables, static. Invented values.

use std::sync::Arc;

use sta_content::{ContentDb, MapDef, Overrides, Profile};
use sta_core::{Fixed, PlayerId, TeamId, Vec3};
use sta_sim::command::{Command, CommandKind, Edit, Order};
use sta_sim::setup::{Control, GameSetup, PlayerSetup};
use sta_sim::{Sim, SimEvent, WorldSource};

const A2_FAMILY: [Profile; 4] = [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];

/// The ship's physics file: a usual one, none (no movement control in the Armada II
/// engines), or one with a positive `combatSpeed` and no `impulseSpeed` (a control, no speed).
const MOVES: Option<&str> = Some("impulseSpeed = 50\ncombatSpeed = 40\nforwardAccel = 0.5\n");
/// As `MOVES`, with a pitch servo (every shipped smooth physics file has one).
const PITCHES: Option<&str> = Some("impulseSpeed = 50\ncombatSpeed = 40\nforwardAccel = 0.5\npitchOmega = 1\npitchAlpha = 1\n");
const STILL: Option<&str> = None;
const CONTROLLED_STILL: Option<&str> = Some("impulseSpeed = 0\ncombatSpeed = 40\n");
/// A positive `combatSpeed` far below the simulation's number resolution: still a control.
const TINY_COMBAT_SPEED: Option<&str> = Some("impulseSpeed = 0\ncombatSpeed = 0.0000000000001\n");

/// A ship with one restricted cannon (half-width 0.5 rad, about 29 degrees), run by the craft
/// controller (without one it would neither take the order nor fire), and a target ship.
/// `extra` goes into the cannon's ODF; `physics` is the ship's physics file, if any.
fn content(profile: Profile, extra: &str, physics: Option<&str>) -> Arc<ContentDb> {
    let class = if profile == Profile::Sta1Classic { "wingman" } else { "craft" };
    let phys_body = physics.unwrap_or("");
    let physics = if physics.is_some() { "physicsFile = \"ship_phys\"\n" } else { "" };
    let controller = sta_content::Controller::Craft.ai_name();
    let ship = format!("classLabel = \"{class}\"\naiName = \"{controller}\"\nmaxHealth = 500\nrangeScan = 1200\nweapon1 = \"gun\"\nweaponHardPoints1 = \"hp01\"\n{physics}");
    let gun = format!("classLabel = \"cannon\"\nrange = 650\nrestrictFireArc = 1\nfireArc = 0.5\nshotDelay = 1\nordName = \"round\"\n{extra}");
    let target = format!("classLabel = \"{class}\"\nmaxHealth = 100000\n");
    let files = [
        ("ship", ship.as_str()),
        ("ship_phys", phys_body),
        ("gun", gun.as_str()),
        ("round", "classLabel = \"photontorpedo\"\ndamageBase = 1\n"),
        ("target", target.as_str()),
    ];
    let names = files.iter().map(|(stem, _)| stem.to_string()).collect::<Vec<_>>();
    let (db, _) = sta_content::odf::load_with(profile, &Overrides::default(), &names, &mut |name, level| {
        let stem = name.strip_suffix(".odf")?;
        (level == 0).then_some(())?;
        files.iter().find(|(file, _)| *file == stem).map(|(_, body)| body.to_string())
    }).unwrap();
    Arc::new(db.with_game_events(vec!["First".into(), "Second".into()]))
}

/// Whether the ship, at (1500, 0, 1500) facing `heading` with its engines off and ordered to
/// attack a target at `offset` from it, fires within a few seconds.
fn fires(db: &Arc<ContentDb>, offset: [f32; 3], heading: (Fixed, Fixed)) -> bool {
    let seats = [0, 1].map(|id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "test".into(), control: Control::Human });
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 17, content: db.clone(), map: Arc::new(MapDef::empty()), players: seats.into(), options: Default::default(),
    });
    let shooter = sim.spawn_def(db.key("ship").unwrap(), PlayerId(0), Vec3::from_f32([1500.0, 0.0, 1500.0]), heading).unwrap();
    let at = [1500.0 + offset[0], offset[1], 1500.0 + offset[2]];
    let target = sim.spawn_def(db.key("target").unwrap(), PlayerId(1), Vec3::from_f32(at), heading).unwrap();
    let stop = Command { player: PlayerId::BENCH, seq: 0, kind: CommandKind::Edit(Edit::Engines(shooter, false)) };
    let attack = Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(Order::Attack { units: vec![shooter], target }) };
    let mut fired = false;
    for i in 0..200 {
        let batch = if i == 0 { vec![stop.clone(), attack.clone()] } else { Vec::new() };
        let out = sim.step(&batch);
        fired |= out.events.iter().any(|e| matches!(e, SimEvent::Fired { shooter: id, .. } if *id == shooter));
    }
    assert_eq!(sim.unit(shooter).unwrap().heading, heading, "the shooter does not turn");
    fired
}

const NORTH: (Fixed, Fixed) = (Fixed::ZERO, Fixed::ONE);
const AHEAD: [f32; 3] = [0.0, 0.0, 400.0];
const ASTERN: [f32; 3] = [0.0, 0.0, -400.0];
/// Straight ahead on the plane, 45 degrees up: inside a flat 29-degree wedge, outside the cone.
const ABOVE: [f32; 3] = [0.0, 300.0, 300.0];
/// Close and well above the bow: about 80 degrees up.
const OVERHEAD: [f32; 3] = [0.0, 300.0, 50.0];
/// 30 degrees to starboard, a little outside the half-width.
const BESIDE: [f32; 3] = [200.0, 0.0, 346.0];

#[test]
fn restricted_weapons_fire_only_inside_their_arc() {
    for profile in A2_FAMILY {
        let db = content(profile, "", MOVES);
        assert!(fires(&db, AHEAD, NORTH), "{profile:?}");
        assert!(!fires(&db, ASTERN, NORTH), "{profile:?}");
        assert!(!fires(&db, BESIDE, NORTH), "{profile:?}");
        // INTERIM: a craft that moves with no pitch servo has its axis pitched toward the target,
        // so a target above the bow is inside, even close by; the bearing still limits it.
        assert!(fires(&db, ABOVE, NORTH), "{profile:?}");
        assert!(fires(&db, OVERHEAD, NORTH), "{profile:?}");
        assert!(!fires(&db, [200.0, 300.0, 346.0], NORTH), "{profile:?}");
        // A unit with no movement control keeps the full 3-D test.
        let still = content(profile, "", STILL);
        assert!(fires(&still, AHEAD, NORTH), "{profile:?}");
        assert!(!fires(&still, ABOVE, NORTH), "{profile:?}");
        assert!(!fires(&still, OVERHEAD, NORTH), "{profile:?}");
        // The arc turns with the ship.
        let east = (Fixed::ONE, Fixed::ZERO);
        assert!(fires(&db, [400.0, 0.0, 0.0], east), "{profile:?}");
        assert!(!fires(&db, AHEAD, east), "{profile:?}");
    }
}

#[test]
fn armada_one_keeps_its_flat_bow_wedge() {
    let db = content(Profile::Sta1Classic, "", MOVES);
    assert!(fires(&db, AHEAD, NORTH));
    assert!(!fires(&db, ASTERN, NORTH));
    // Level wedge: a target above the bow is inside.
    assert!(fires(&db, ABOVE, NORTH));
}

#[test]
fn native_restricted_arc_follows_its_switch_as_before() {
    // Native's arc switch is on by default and its arc is the flat wedge.
    let db = content(Profile::Native, "", MOVES);
    assert!(fires(&db, AHEAD, NORTH));
    assert!(!fires(&db, ASTERN, NORTH));
    assert!(fires(&db, ABOVE, NORTH));
}

#[test]
fn roots_rear_flag_turns_the_arc_astern() {
    for profile in A2_FAMILY {
        let db = content(profile, "fireEventID = \"Second\"\n", MOVES);
        let rear = profile == Profile::Fo4;
        assert_eq!(fires(&db, ASTERN, NORTH), rear, "{profile:?}");
        assert_eq!(fires(&db, AHEAD, NORTH), !rear, "{profile:?}");
        // The table's first entry, or a name it lacks, is no flag.
        for event in ["First", "Missing"] {
            let db = content(profile, &format!("fireEventID = \"{event}\"\n"), MOVES);
            assert!(fires(&db, AHEAD, NORTH), "{profile:?} {event}");
            assert!(!fires(&db, ASTERN, NORTH), "{profile:?} {event}");
        }
    }
}

#[test]
fn units_with_no_movement_control_take_their_arc_about_world_z() {
    let east = (Fixed::ONE, Fixed::ZERO);
    for profile in A2_FAMILY {
        let db = content(profile, "", STILL);
        assert!(fires(&db, AHEAD, east), "{profile:?}");
        assert!(!fires(&db, [400.0, 0.0, 0.0], east), "{profile:?}");
        // No speed but a positive `combatSpeed`, however small: the control exists, so the
        // heading counts.
        for physics in [CONTROLLED_STILL, TINY_COMBAT_SPEED] {
            let db = content(profile, "", physics);
            assert!(db.unit(db.key("ship").unwrap()).unwrap().movement_control, "{profile:?} {physics:?}");
            assert!(fires(&db, [400.0, 0.0, 0.0], east), "{profile:?} {physics:?}");
            assert!(!fires(&db, AHEAD, east), "{profile:?} {physics:?}");
        }
        let still = content(profile, "", STILL);
        assert!(!still.unit(still.key("ship").unwrap()).unwrap().movement_control, "{profile:?}");
    }
    // Native keeps the unit's heading.
    let db = content(Profile::Native, "", STILL);
    assert!(fires(&db, [400.0, 0.0, 0.0], east));
    assert!(!fires(&db, AHEAD, east));
}

/// A craft with a pitch servo takes the full 3-D test about its hull's facing: level at rest, so a
/// target well above the bow is outside the arc (the engines' facing is the pitched model axis;
/// read from the executable, static).
#[test]
fn a_craft_with_a_pitch_servo_tests_its_hull_facing() {
    for profile in A2_FAMILY {
        let db = content(profile, "", PITCHES);
        assert!(fires(&db, AHEAD, NORTH), "{profile:?}");
        assert!(fires(&db, [0.0, 100.0, 400.0], NORTH), "{profile:?}: 14 degrees up");
        assert!(!fires(&db, ABOVE, NORTH), "{profile:?}");
        assert!(!fires(&db, OVERHEAD, NORTH), "{profile:?}");
        assert!(!fires(&db, BESIDE, NORTH), "{profile:?}");
    }
    // Roots' rear flag: the same about the stern.
    let db = content(Profile::Fo4, "fireEventID = \"Second\"\n", PITCHES);
    assert!(fires(&db, ASTERN, NORTH));
    assert!(!fires(&db, [0.0, 300.0, -300.0], NORTH));
}
