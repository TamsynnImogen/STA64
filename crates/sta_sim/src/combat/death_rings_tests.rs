//! The shockwave of a death explosion and the last attacker's credit (`death_rings.rs`), on authored content.

use std::sync::Arc;

use sta_content::{DeathRing, Profile, SelfDestructBlast, UnitDef};
use sta_core::{PlayerId, TeamId};

use super::*;
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::snapshot::chain;
use crate::{SimEvent, WorldSource};

const ARMADA_TWO: [Profile; 4] = [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];
/// Class radius 50 and `radiusFactor` 2: the ring goes 100 far.
const RADIUS: i32 = 50;

fn n(v: i32) -> Fixed {
    Fixed::from_int(v)
}

fn ring(delay: f64, minimum: i32) -> DeathRing {
    DeathRing {
        blast: SelfDestructBlast { damage: n(60), radius_factor: n(2), rate: n(300), variance: Fixed::ZERO, crew_loss: Default::default(), rows: None },
        delay: Fixed::from_f64(delay),
        minimum: n(minimum),
    }
}

fn content(profile: Profile, ring: DeathRing) -> Arc<ContentDb> {
    let mut ship = UnitDef::new("ship", "craft");
    ship.hull = n(500);
    ship.radius = n(RADIUS);
    ship.fx.explosion = Some("boom".into());
    let mut buoy = UnitDef::new("buoy", "craft");
    buoy.hull = n(500);
    let db = ContentDb::builder().profile(profile).features(profile.features()).unit(ship).unit(buoy).build().unwrap();
    Arc::new(db.with_death_rings([("boom", ring)]))
}

fn game(db: Arc<ContentDb>) -> Sim {
    let seat = |p| PlayerSetup { id: PlayerId(p), team: TeamId(p), race: "fx".into(), control: Control::Idle };
    Sim::from_setup(&GameSetup {
        seed: 5,
        map: Arc::new(sta_content::MapDef::empty()),
        content: db,
        players: vec![seat(0), seat(1)],
        options: GameOptions::default(),
    })
}

fn put(sim: &mut Sim, odf: &str, x: i32) -> EntityId {
    let key = sim.content().unwrap().key(odf).unwrap();
    sim.spawn_def(key, PlayerId(1), Vec3 { x: n(x), ..Vec3::ZERO }, (Fixed::ZERO, Fixed::ONE)).unwrap()
}

/// The ticks after the ship's removal in which each of `watched` is hit by a ring, over 120 ticks.
fn struck(sim: &mut Sim, watched: &[EntityId]) -> Vec<Vec<u32>> {
    let mut hits = vec![Vec::new(); watched.len()];
    for tick in 1..=120 {
        for event in sim.step(&[]).events {
            if let SimEvent::Hit { target, by, weapon, .. } = event {
                assert_eq!((by, weapon), (EntityId::NONE, ContentKey::NONE), "a death shockwave names no source");
                if let Some(i) = watched.iter().position(|id| *id == target) {
                    hits[i].push(tick);
                }
            }
        }
    }
    hits
}

/// A dead unit's shockwave starts in the first update after its delay, hurts what it reaches out to the radius
/// times `radiusFactor`, and ends.
#[test]
fn a_death_shockwave_starts_after_its_delay_and_ends_at_its_radius() {
    for profile in ARMADA_TWO {
        let mut sim = game(content(profile, ring(0.5, 0)));
        let ship = put(&mut sim, "ship", 0);
        let (near, far) = (put(&mut sim, "buoy", 60), put(&mut sim, "buoy", 160));
        assert!(sim.despawn(ship, None));
        let hits = struck(&mut sim, &[near, far]);
        // The ship dies between two ticks, which counts as a death in the tick to come, the first of these. The delay
        // is 15 ticks, so the ring's first update is in the 17th. It grows 20 a tick: past 60 in its fourth update,
        // 100 in its fifth.
        assert_eq!(hits, [vec![20, 21], vec![]], "{profile:?}");
        assert!(sim.death_rings.rings.is_empty(), "{profile:?}: over");
    }
}

/// None for a unit no larger than `shockwaveMinimum`, for a removal without a death, or in Armada I and Native content,
/// which carries none.
#[test]
fn no_shockwave_for_a_small_unit_or_a_silent_removal() {
    for (minimum, silent, rings) in [(RADIUS, false, 0), (RADIUS - 1, false, 1), (0, true, 0)] {
        let mut sim = game(content(Profile::Sta2Classic, ring(0.0, minimum)));
        let ship = put(&mut sim, "ship", 0);
        assert!(if silent { sim.despawn_removed(ship) } else { sim.despawn(ship, None) });
        assert_eq!(sim.death_rings.rings.len(), rings, "minimum {minimum}, silent {silent}");
    }
}

/// A game saved before the ring starts and while it grows goes on the same; a damaged record is refused.
#[test]
fn a_waiting_and_a_growing_shockwave_are_saved() {
    let db = content(Profile::Fo4, ring(0.1, 0));
    let mut sim = game(db.clone());
    let ship = put(&mut sim, "ship", 0);
    let near = put(&mut sim, "buoy", 60);
    note_hit(&mut sim, near, ship);
    assert!(sim.despawn(ship, None));
    for tick in 0..12 {
        let bytes = sim.snapshot();
        let mut loaded = Sim::from_snapshot(&bytes, Some(db.clone())).unwrap();
        assert_eq!((loaded.digest(), &loaded.death_rings), (sim.digest(), &sim.death_rings), "tick {tick}");
        assert_eq!(loaded.step(&[]).events, sim.clone().step(&[]).events, "tick {tick}");
        sim.step(&[]);
    }
    assert_eq!(sim.death_rings.last_attacker(near), Some(ship), "kept when the attacker is gone");
    let (rings, _) = Sim::from_snapshot(&{
        let mut again = game(db.clone());
        let ship = put(&mut again, "ship", 0);
        again.despawn(ship, None);
        again.snapshot()
    }, Some(db.clone())).unwrap().death_rings.rec();
    let buoy = db.key("buoy").unwrap();
    let bad: [Rec; 3] = [
        (vec![Ring { def: buoy, ..rings[0] }], vec![]),
        (vec![Ring { reached: n(100), ..rings[0] }], vec![]),
        (vec![], vec![(EntityId(9999), near)]),
    ];
    for record in bad {
        let bytes = chain::with(&sim.snapshot(), chain::DEATH_RINGS, chain::enc(&record));
        assert!(chain::corrupt(&bytes, Some(db.clone())).contains("death shockwaves"), "{record:?}");
    }
}

/// `target` takes a registered hit by `by`.
fn note_hit(sim: &mut Sim, target: EntityId, by: EntityId) {
    let from = sim.events.len();
    sim.events.push(SimEvent::Hit { target, by, weapon: ContentKey::NONE, facing: 0, shield: Fixed::ZERO, hull: Fixed::ONE, at: Vec3::ZERO });
    sim.record_last_attackers(from);
    sim.events.truncate(from);
}

/// A kill whose damage names no source falls to the last craft that hit the victim, friend or foe; one that
/// names a source keeps it. Armada I (not read) and Native keep no such record.
#[test]
fn a_kill_without_a_source_is_the_last_attackers() {
    for profile in Profile::ALL {
        let mut sim = game(content(profile, ring(0.0, 0)));
        let ids: Vec<_> = (0..4).map(|i| put(&mut sim, "buoy", i * 200)).collect();
        note_hit(&mut sim, ids[0], ids[1]);
        note_hit(&mut sim, ids[0], ids[2]);
        let mut killed = [(ids[0], None), (ids[0], Some(ids[3])), (ids[3], None)];
        sim.credit_last_attackers(&mut killed);
        let last = ARMADA_TWO.contains(&profile).then_some(ids[2]);
        assert_eq!(killed.map(|k| k.1), [last, Some(ids[3]), None], "{profile:?}");
        assert!(sim.despawn_removed(ids[0]));
        assert_eq!(sim.death_rings.last_attacker(ids[0]), None, "{profile:?}: goes with its unit");
    }
}
