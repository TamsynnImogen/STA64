//! The campaign level's factor on damage (`difficulty.rs`), on authored content.

use std::sync::Arc;

use sta_content::{CfgRules, ContentDb, Difficulty, MapDef, Profile, Rules, UnitDef};
use sta_core::{ContentKey, EntityId, Fixed, PlayerId, TeamId, Vec3};

use super::*;
use crate::combat::casualty::Ctx;
use crate::setup::PlayerSetup;
use crate::{Sim, SimEvent, WorldSource};

const HULL: i32 = 1_000;

fn n(v: i32) -> Fixed {
    Fixed::from_int(v)
}

/// Ships without shields that hits reach whole. The header sets easy to a quarter and leaves hard to the engine.
fn content(profile: Profile) -> Arc<ContentDb> {
    let mut features = profile.features();
    features.crew_loss_on_hit = false;
    let mut ship = UnitDef::new("ship", "craft");
    ship.hull = n(HULL);
    let mut rules = Rules::default();
    rules.cfg.easy_damage = Some(Fixed::from_f64(0.25));
    Arc::new(ContentDb::builder().profile(profile).features(features).unit(ship).build().unwrap().with_rules(rules))
}

/// Seat 0 is played by `zero`, seat 1 by nobody; a ship of each.
fn game(db: &Arc<ContentDb>, zero: Control, level: Option<Difficulty>) -> (Sim, [EntityId; 2]) {
    let seat = |id, control| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control };
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 5,
        map: Arc::new(MapDef::empty()),
        content: Arc::clone(db),
        players: vec![seat(0, zero), seat(1, Control::Idle)],
        options: GameOptions { campaign_difficulty: level, ..GameOptions::default() },
    });
    let ids = [0, 1].map(|p| {
        let at = Vec3 { x: n(i32::from(p) * 900), y: Fixed::ZERO, z: Fixed::ZERO };
        sim.spawn_def(db.key("ship").unwrap(), PlayerId(p), at, (Fixed::ZERO, Fixed::ONE)).unwrap()
    });
    (sim, ids)
}

/// What a hit of 100 takes off the hull.
fn taken(sim: &mut Sim, db: &ContentDb, target: EntityId) -> Fixed {
    let before = sim.units.get(target).unwrap().hull[0];
    let origin = Vec3 { x: Fixed::ZERO, y: Fixed::ZERO, z: Fixed::ZERO };
    let mut events = vec![SimEvent::Hit { target, by: EntityId(999), weapon: ContentKey(999), facing: 0, shield: Fixed::ZERO, hull: n(100), at: origin }];
    let mut ctx = Ctx { upgrades: &Default::default(), subsystems: &mut sim.subsystems, rng: &mut sim.rng, switches: &sim.switches, colonies: &mut sim.colonies, holds: None };
    crate::combat::damage::apply(&mut sim.units, db, &mut events, 0, &mut ctx, &mut sim.zero_shield_holds, sim.tick, &sim.specials, &[]);
    before - sim.units.get(target).unwrap().hull[0]
}

#[test]
fn the_level_scales_the_damage_the_human_players_units_take() {
    for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let db = content(profile);
        let hard = n(100) * CfgRules::DEFAULT_HARD_DAMAGE;
        for (level, wanted) in [
            (Some(Difficulty::Easy), n(25)),
            (Some(Difficulty::Normal), n(100)),
            (Some(Difficulty::Hard), hard),
            (Some(Difficulty::Hardcore), hard),
            (None, n(100)),
        ] {
            let (mut sim, [human, other]) = game(&db, Control::Human, level);
            assert_eq!(taken(&mut sim, &db, human), wanted, "{profile:?} {level:?}");
            assert_eq!(taken(&mut sim, &db, other), n(100), "{profile:?} {level:?}: only the human player's");
        }
        // A seat played on another machine: not a single-player game.
        let (mut sim, [remote, _]) = game(&db, Control::Remote, Some(Difficulty::Easy));
        assert_eq!(taken(&mut sim, &db, remote), n(100), "{profile:?}");
    }
    let db = content(Profile::Native);
    let (mut sim, [human, _]) = game(&db, Control::Human, Some(Difficulty::Easy));
    assert_eq!(taken(&mut sim, &db, human), n(100), "STA64's own profile has no such factor");
}

#[test]
fn a_snapshot_keeps_the_factor_and_the_digest_tells_the_levels_apart() {
    let db = content(Profile::Sta2Classic);
    let (sim, [human, _]) = game(&db, Control::Human, Some(Difficulty::Easy));
    let mut back = Sim::from_snapshot(&sim.snapshot(), Some(Arc::clone(&db))).expect("the snapshot loads");
    assert_eq!(back.digest(), sim.digest());
    assert_eq!(back.view().script_reads.damage_on_level(PlayerId(0), n(8)), n(2), "a script's damage takes it too");
    assert_eq!(taken(&mut back, &db, human), n(25));
    let mut other = sim.subsystems.clone();
    other.set_difficulty(vec![(PlayerId(0), n(2))]);
    let hash = |table: &Subsystems| {
        let mut h = Fnv::new();
        table.hash_into(&mut h);
        h.0
    };
    assert_ne!(hash(&other), hash(&sim.subsystems));
}

#[test]
fn bad_factor_rows_are_refused() {
    let db = content(Profile::Sta2Classic);
    let row = |seat, factor| (PlayerId(seat), n(factor));
    let mut table = Subsystems::default();
    assert!(table.restore_difficulty(vec![row(1, 2), row(0, 2)], Some(&db)).is_none(), "out of order");
    assert!(table.restore_difficulty(vec![row(0, -1)], Some(&db)).is_none(), "below zero");
    assert!(table.restore_difficulty(vec![row(0, 2)], Some(&content(Profile::Native))).is_none(), "no such rule");
    assert!(table.restore_difficulty(vec![row(0, 2)], Some(&db)).is_some());
}
