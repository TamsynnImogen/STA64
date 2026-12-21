//! The Armada II family's mining beam window and the single-player campaign's difficulty factor on
//! mining (`beam_window`). Invented numbers throughout.

use std::sync::Arc;

use sta_content::{DefRef, Difficulty, Hardpoint, NodeIncome, Profile, UnitDef, WeaponDef, WeaponKind};
use sta_content::MapDef;
use sta_core::TeamId;

use super::tests::{mine, spawn, v};
use super::*;
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::world::NEUTRAL;
use crate::{Sim, WorldSource};
use crate::command::Command;

const A2_FAMILY: [Profile; 4] = [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];
/// The node's rate: 0.2 a tick.
const RATE: i32 = 6;
const DELAY: u64 = 45;

/// How the freighter's mining beam is set up: the shot's life in ticks (`None`: no `lifeSpan`).
#[derive(Clone, Copy)]
struct Beam {
    life: Option<u64>,
}

/// The fake database under `profile`: a node `fx_rock` of rate [`RATE`] holding plenty, and the fake
/// miner with a big dilithium hold and, with `beam`, a mining beam of shot delay [`DELAY`]. `cfg`
/// edits the header's rules.
fn content(profile: Profile, beam: Option<Beam>, cfg: impl Fn(&mut sta_content::CfgRules)) -> sta_content::ContentDb {
    let base = sta_content::fake::db();
    let mut builder = sta_content::ContentDb::builder().profile(profile).features(base.features().clone());
    for unit in base.units() {
        let mut unit = unit.clone();
        if unit.odf == "fx_miner" {
            unit.holds = Some([Fixed::from_int(100_000), Fixed::ZERO, Fixed::ZERO, Fixed::ZERO]);
            unit.max_dilithium = Fixed::from_int(100_000);
            unit.mining_rate = Fixed::from_int(RATE);
            if let Some(b) = beam {
                let mut w = WeaponDef::new("fx_extractor", "minebm", WeaponKind::Projectile);
                w.refire = DELAY;
                w.duration = b.life.unwrap_or(0);
                w.endless_mining_beam = b.life.is_none();
                builder = builder.weapon(w);
                unit.hardpoints = vec![Hardpoint { weapon: DefRef::new("fx_extractor"), node: "vent".into(), arc: None }];
            }
        }
        builder = builder.unit(unit);
    }
    for weapon in base.weapons() {
        builder = builder.weapon(weapon.clone());
    }
    let mut rock = UnitDef::new("fx_rock", "planet");
    rock.resource = Some(sta_content::resources::DILITHIUM as u8);
    rock.node_income = Some(NodeIncome {
        mining_rate: Some(Fixed::from_int(RATE)),
        amounts: [Some(Fixed::from_int(1_000_000)), None, None, None],
        ..NodeIncome::default()
    });
    let mut rules = base.rules().clone();
    cfg(&mut rules.cfg);
    builder.unit(rock).build().unwrap().with_rules(rules)
}

/// A match on `db`: seat 0 played by `zero`, seat 1 by a computer player, with `difficulty`.
fn game(db: sta_content::ContentDb, zero: Control, difficulty: Option<Difficulty>) -> Sim {
    let seat = |id, control| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control };
    let options = GameOptions { campaign_difficulty: difficulty, ..GameOptions::default() };
    Sim::from_setup(&GameSetup {
        seed: 3,
        map: Arc::new(MapDef::empty()),
        content: Arc::new(db),
        players: vec![seat(0, zero), seat(1, Control::Ai("idle".into()))],
        options,
    })
}

/// A freighter of `owner` ordered onto a node at its spot; the miner.
fn start(sim: &mut Sim, owner: u8) -> EntityId {
    let node = spawn(sim, "fx_rock", NEUTRAL, v(i32::from(owner) * 5000, 0));
    let miner = spawn(sim, "fx_miner", PlayerId(owner), v(i32::from(owner) * 5000, 0));
    assert!(mine(sim, owner, miner, node));
    miner
}

fn cargo(sim: &Sim, miner: EntityId) -> f64 {
    f64::from(sim.economy.cargo(miner).unwrap_or(Fixed::ZERO).to_f32())
}

/// Cargo gained over `ticks` ticks.
fn gained(sim: &mut Sim, miner: EntityId, ticks: u64) -> f64 {
    let before = cargo(sim, miner);
    for _ in 0..ticks {
        sim.step(&[]);
    }
    cargo(sim, miner) - before
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.05
}

/// Per tick, the node's rate.
fn per_tick() -> f64 {
    f64::from(RATE) / f64::from(TICK_HZ)
}

#[test]
fn a_freighter_mines_only_while_a_shot_lives() {
    for profile in A2_FAMILY {
        let mut sim = game(content(profile, Some(Beam { life: Some(37) }), |_| {}), Control::Human, None);
        let miner = start(&mut sim, 0);
        // Any ten whole shot delays hold ten shots of 37 ticks each.
        let got = gained(&mut sim, miner, DELAY * 10);
        assert!(near(got, per_tick() * 370.0), "{profile:?}: {got}");
    }
}

#[test]
fn shots_that_outlive_the_delay_add_up() {
    for profile in A2_FAMILY {
        let mut sim = game(content(profile, Some(Beam { life: Some(DELAY * 2) }), |_| {}), Control::Human, None);
        let miner = start(&mut sim, 0);
        gained(&mut sim, miner, DELAY * 2);
        // From then on two shots live at every tick.
        let got = gained(&mut sim, miner, DELAY * 10);
        assert!(near(got, per_tick() * 2.0 * 450.0), "{profile:?}: {got}");
    }
}

#[test]
fn a_shot_of_no_life_mines_one_tick_and_one_without_a_life_span_never_ends() {
    let mut sim = game(content(Profile::Fo4, Some(Beam { life: Some(0) }), |_| {}), Control::Human, None);
    let miner = start(&mut sim, 0);
    let got = gained(&mut sim, miner, DELAY * 10);
    assert!(near(got, per_tick() * 10.0), "{got}");

    let mut sim = game(content(Profile::Fo4, Some(Beam { life: None }), |_| {}), Control::Human, None);
    let miner = start(&mut sim, 0);
    let first = gained(&mut sim, miner, DELAY);
    let second = gained(&mut sim, miner, DELAY);
    let third = gained(&mut sim, miner, DELAY);
    assert!(second > first * 1.5 && third > second * 1.3, "{first} {second} {third}");
}

#[test]
fn a_stopped_freighter_finishes_its_live_shots_without_firing_new_ones() {
    for profile in A2_FAMILY {
        let mut sim = game(content(profile, Some(Beam { life: Some(30) }), |_| {}), Control::Human, None);
        let miner = start(&mut sim, 0);
        // Step 10 ticks: one shot fired on tick 1 (ends at tick 31), 10 ticks mined so far.
        let before_stop = gained(&mut sim, miner, 10);
        assert!(near(before_stop, per_tick() * 10.0), "{profile:?}: before_stop={before_stop}");
        let stop = Command { player: PlayerId(0), seq: 2, kind: crate::command::CommandKind::Order(crate::command::Order::Stop { units: vec![miner] }) };
        sim.step(&[stop]);
        // The live shot stays alive and mines for its remaining 20 ticks (1 on the stop tick + 19 more),
        // then stops; no second shot fires even after DELAY ticks.
        let after_stop = gained(&mut sim, miner, DELAY * 2);
        let total = before_stop + (cargo(&sim, miner) - before_stop);
        assert!(near(total, per_tick() * 30.0), "{profile:?}: total={total} after_stop={after_stop}");
        assert!(sim.economy.beam_rows().iter().all(|(_, _, _, ends)| ends.is_empty()), "{profile:?}: {:?}", sim.economy.beam_rows());
    }
}

#[test]
fn live_shots_stop_when_the_node_runs_dry_or_disappears() {
    for profile in A2_FAMILY {
        let mut db = content(profile, Some(Beam { life: Some(40) }), |_| {});
        // Shrink the node pool to 3 units so it runs dry mid-shot (rate = 0.2/tick -> 15 ticks).
        let mut builder = sta_content::ContentDb::builder().profile(profile).features(db.features().clone());
        for unit in db.units() {
            let mut u = unit.clone();
            if u.odf == "fx_rock" {
                u.node_income = Some(NodeIncome {
                    mining_rate: Some(Fixed::from_int(RATE)),
                    amounts: [Some(Fixed::from_int(3)), None, None, None],
                    ..NodeIncome::default()
                });
            }
            builder = builder.unit(u);
        }
        for w in db.weapons() {
            builder = builder.weapon(w.clone());
        }
        db = builder.build().unwrap().with_rules(db.rules().clone());

        let mut sim = game(db, Control::Human, None);
        let miner = start(&mut sim, 0);
        gained(&mut sim, miner, 5);
        let stop = Command { player: PlayerId(0), seq: 2, kind: crate::command::CommandKind::Order(crate::command::Order::Stop { units: vec![miner] }) };
        sim.step(&[stop]);
        gained(&mut sim, miner, 50);
        // The live shot drains the remaining pool and stops at 3.0 without exceeding it.
        assert!(near(cargo(&sim, miner), 3.0), "{profile:?}: cargo={}", cargo(&sim, miner));
    }
}

#[test]
fn freighters_outside_the_armada2_family_or_without_a_beam_mine_every_tick() {
    for (profile, beam) in [(Profile::Native, Some(Beam { life: Some(1) })), (Profile::Sta1Classic, Some(Beam { life: Some(1) })), (Profile::Sta2Classic, None)] {
        let mut sim = game(content(profile, beam, |_| {}), Control::Human, None);
        let miner = start(&mut sim, 0);
        let got = gained(&mut sim, miner, DELAY * 10);
        // Native and Armada I mine at the freighter's own rate, which this one sets to the node's.
        assert!(near(got, per_tick() * 450.0), "{profile:?}: {got}");
    }
}

#[test]
fn live_shots_survive_a_snapshot() {
    let mut sim = game(content(Profile::Fo3, Some(Beam { life: Some(DELAY * 2) }), |_| {}), Control::Human, Some(Difficulty::Easy));
    let miner = start(&mut sim, 0);
    gained(&mut sim, miner, DELAY * 2 + 7);
    assert!(!sim.economy.beam_rows().is_empty());
    let mut back = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).expect("the snapshot loads");
    assert_eq!(back.digest(), sim.digest());
    for _ in 0..DELAY * 3 {
        sim.step(&[]);
        back.step(&[]);
    }
    assert_eq!(back.digest(), sim.digest());
    assert_eq!(cargo(&back, miner), cargo(&sim, miner));
}

#[test]
fn bad_mining_shot_and_difficulty_rows_are_refused() {
    let db = content(Profile::Fo3, Some(Beam { life: Some(37) }), |_| {});
    let mut sim = game(db, Control::Human, None);
    let miner = start(&mut sim, 0);
    let units = sim.units.clone();
    let db = sim.content.clone();
    let mut e = Economy::default();
    // Rows out of order, for a non-freighter, with an unknown resource.
    assert!(e.restore_beams(vec![(miner, 0, 5, vec![]), (miner, 0, 5, vec![])], &units, db.as_deref()).is_none());
    assert!(e.restore_beams(vec![(EntityId(9999), 0, 5, vec![])], &units, db.as_deref()).is_none());
    assert!(e.restore_beams(vec![(miner, 9, 5, vec![])], &units, db.as_deref()).is_none());
    assert!(e.restore_beams(vec![(miner, 0, 5, vec![40, 50])], &units, db.as_deref()).is_some());
    // A factor below zero, or one outside the Armada II family.
    assert!(e.restore_mining_difficulty(vec![(PlayerId(0), -1)], db.as_deref()).is_none());
    let a1 = Arc::new(content(Profile::Sta1Classic, None, |_| {}));
    assert!(e.restore_mining_difficulty(vec![(PlayerId(0), Fixed::ONE.to_bits())], Some(&a1)).is_none());
    assert!(e.restore_mining_difficulty(vec![(PlayerId(0), Fixed::ONE.to_bits())], db.as_deref()).is_some());
}

/// Seat 0's yield per second, and seat 1's (a computer player), with `difficulty` and `zero` at seat 0.
fn yields(profile: Profile, zero: Control, difficulty: Option<Difficulty>, cfg: impl Fn(&mut sta_content::CfgRules)) -> (f64, f64) {
    let mut sim = game(content(profile, None, cfg), zero, difficulty);
    let human = start(&mut sim, 0);
    let computer = start(&mut sim, 1);
    let (h0, c0) = (cargo(&sim, human), cargo(&sim, computer));
    for _ in 0..TICK_HZ {
        sim.step(&[]);
    }
    (cargo(&sim, human) - h0, cargo(&sim, computer) - c0)
}

#[test]
fn the_campaign_difficulty_scales_only_the_human_players_mining() {
    for profile in A2_FAMILY {
        // The engine's own factors when the header sets none.
        let (easy, hard) = (f64::from(sta_content::CfgRules::DEFAULT_EASY_MINING_MODIFIER.to_f32()), f64::from(sta_content::CfgRules::DEFAULT_HARD_MINING_MODIFIER.to_f32()));
        for (level, factor) in [(Difficulty::Easy, easy), (Difficulty::Normal, 1.0), (Difficulty::Hard, hard), (Difficulty::Hardcore, hard)] {
            let (human, computer) = yields(profile, Control::Human, Some(level), |_| {});
            assert!(near(human, f64::from(RATE) * factor), "{profile:?} {level:?}: {human}");
            assert!(near(computer, f64::from(RATE)), "{profile:?} {level:?}: the computer player {computer}");
        }
        // The header's factors.
        let header = |c: &mut sta_content::CfgRules| {
            c.easy_mining_modifier = Some(Fixed::from_f64(1.25));
            c.hard_mining_modifier = Some(Fixed::ONE);
        };
        assert!(near(yields(profile, Control::Human, Some(Difficulty::Easy), header).0, f64::from(RATE) * 1.25));
        assert!(near(yields(profile, Control::Human, Some(Difficulty::Hard), header).0, f64::from(RATE)));
        // Not a campaign (skirmish, network): no factor. A seat played elsewhere: none.
        assert!(near(yields(profile, Control::Human, None, |_| {}).0, f64::from(RATE)));
        assert!(near(yields(profile, Control::Remote, Some(Difficulty::Easy), |_| {}).0, f64::from(RATE)));
        // A game with a seat played on another machine is not single-player: nobody takes it.
        assert!(near(networked_yield(profile), f64::from(RATE)), "{profile:?}");
    }
    // Armada I has no such factor.
    let (human, _) = yields(Profile::Sta1Classic, Control::Human, Some(Difficulty::Easy), |_| {});
    assert!(near(human, f64::from(RATE)), "{human}");
}

#[test]
fn a_saved_campaign_keeps_its_difficulty() {
    let mut sim = game(content(Profile::Fo4, None, |_| {}), Control::Human, Some(Difficulty::Hard));
    let hard_factor = sta_content::CfgRules::DEFAULT_HARD_MINING_MODIFIER;
    assert_eq!(sim.economy.mining_difficulty_rows(), vec![(PlayerId(0), hard_factor.to_bits())]);
    let hard = f64::from(hard_factor.to_f32());
    let miner = start(&mut sim, 0);
    let back = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).expect("the snapshot loads");
    assert_eq!(back.economy.mining_difficulty_rows(), sim.economy.mining_difficulty_rows());
    assert_eq!(back.digest(), sim.digest());
    let mut back = back;
    assert!(near(gained(&mut back, miner, u64::from(TICK_HZ)), f64::from(RATE) * hard));
    // The factor is part of the game: a match on normal digests differently.
    let normal = game(content(Profile::Fo4, None, |_| {}), Control::Human, Some(Difficulty::Normal));
    let hard = game(content(Profile::Fo4, None, |_| {}), Control::Human, Some(Difficulty::Hard));
    assert_ne!(normal.digest(), hard.digest());
}

/// Seat 0's yield per second on easy when seat 0 is played here and seat 1 on another machine.
fn networked_yield(profile: Profile) -> f64 {
    let seat = |id, control| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control };
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 3,
        map: Arc::new(MapDef::empty()),
        content: Arc::new(content(profile, None, |_| {})),
        players: vec![seat(0, Control::Human), seat(1, Control::Remote)],
        options: GameOptions { campaign_difficulty: Some(Difficulty::Easy), ..GameOptions::default() },
    });
    assert!(sim.economy.mining_difficulty_rows().is_empty());
    let miner = start(&mut sim, 0);
    gained(&mut sim, miner, u64::from(TICK_HZ))
}
