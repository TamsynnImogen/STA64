//! #1786: in the Armada II family a freighter mines at the node's `miningRate` times its race's
//! `miningRateModifier`, a node keeps one pool per resource, and a freighter carries only the
//! resources it has a hold for. Armada I and Native keep the freighter's own rate and STA64's
//! hold default. Invented numbers throughout.

use sta_content::{NodeIncome, Profile, UnitDef};

use super::tests::{game_with_content, mine, spawn, v};
use super::*;
use std::sync::Arc;

use crate::world::NEUTRAL;
use crate::WorldSource;

const A2_FAMILY: [Profile; 4] = [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];

fn fx(v: f64) -> Fixed {
    Fixed::from_f64(v)
}

/// The fake database under `profile`, with a node `fx_rock` (dilithium its own resource) of
/// `income`, the fake miner changed by `miner`, and the miner's race factor `race`.
fn world(profile: Profile, income: Option<NodeIncome>, race: Option<Fixed>, miner: impl Fn(&mut UnitDef)) -> sta_content::ContentDb {
    with_beams(profile, income, race, miner, &[])
}

fn with_beams(
    profile: Profile,
    income: Option<NodeIncome>,
    race: Option<Fixed>,
    miner: impl Fn(&mut UnitDef),
    beams: &[Option<f32>],
) -> sta_content::ContentDb {
    let base = sta_content::fake::db();
    let mut builder = sta_content::ContentDb::builder().profile(profile).features(base.features().clone());
    for unit in base.units() {
        let mut unit = unit.clone();
        if unit.odf == "fx_miner" {
            miner(&mut unit);
            for (i, &duration) in beams.iter().enumerate() {
                use sta_content::{DefRef, Hardpoint, WeaponDef, WeaponKind};
                let name = format!("fx_extractor_{i}");
                let mut beam = WeaponDef::new(&name, "minebm", WeaponKind::Beam);
                beam.duration = 80;
                beam.refire = 60;
                beam.look.sprite_duration = duration;
                builder = builder.weapon(beam);
                unit.hardpoints.push(Hardpoint {
                    weapon: DefRef::new(&name),
                    node: "vent".into(),
                    arc: None,
                });
            }
        }
        builder = builder.unit(unit);
    }
    for weapon in base.weapons() {
        builder = builder.weapon(weapon.clone());
    }
    let mut rock = UnitDef::new("fx_rock", "planet");
    rock.resource = Some(sta_content::resources::DILITHIUM as u8);
    rock.node_income = income;
    let rules = base.rules().clone().with_race_mining(race.map(|m| vec![("fx".to_owned(), m)]).unwrap_or_default());
    builder.unit(rock).build().unwrap().with_rules(rules)
}

/// A miner ordered onto the node at the same spot; the sim after the order, the miner, the node.
fn start(db: sta_content::ContentDb) -> (crate::Sim, EntityId, EntityId) {
    let mut sim = game_with_content(db);
    let node = spawn(&mut sim, "fx_rock", NEUTRAL, v(0, 0));
    let miner = spawn(&mut sim, "fx_miner", PlayerId(0), v(0, 0));
    assert!(mine(&mut sim, 0, miner, node));
    (sim, miner, node)
}

fn cargo(sim: &crate::Sim, miner: EntityId) -> Fixed {
    sim.economy.cargo(miner).unwrap_or(Fixed::ZERO)
}

/// Cargo gained over one second of mining.
fn per_second(sim: &mut crate::Sim, miner: EntityId) -> Fixed {
    let before = cargo(sim, miner);
    for _ in 0..TICK_HZ {
        sim.step(&[]);
    }
    cargo(sim, miner) - before
}

fn near(a: Fixed, b: f64) -> bool {
    (f64::from(a.to_f32()) - b).abs() < 0.01
}

fn big_dilithium_hold(u: &mut UnitDef) {
    u.holds = Some([Fixed::from_int(1000), Fixed::ZERO, Fixed::ZERO, Fixed::ZERO]);
    u.max_dilithium = Fixed::from_int(1000);
    // The Armada II family's freighter class reads no rate; this one must not count there.
    u.mining_rate = Fixed::from_int(40);
}

#[test]
fn armada2_family_freighters_mine_at_the_node_rate_times_their_race_factor() {
    let income = NodeIncome { mining_rate: Some(Fixed::from_int(6)), ..NodeIncome::default() };
    for profile in A2_FAMILY {
        let (mut sim, miner, _) = start(world(profile, Some(income), Some(fx(1.5)), big_dilithium_hold));
        let got = per_second(&mut sim, miner);
        assert!(near(got, 9.0), "{profile:?}: {got:?}");
        // Without a race factor the node's rate alone.
        let (mut sim, miner, _) = start(world(profile, Some(income), None, big_dilithium_hold));
        let got = per_second(&mut sim, miner);
        assert!(near(got, 6.0), "{profile:?}: {got:?}");
    }
}

#[test]
fn a_node_without_a_rate_mines_at_ten_in_the_armada2_family() {
    for profile in A2_FAMILY {
        let (mut sim, miner, _) = start(world(profile, None, None, big_dilithium_hold));
        let got = per_second(&mut sim, miner);
        assert!(near(got, 10.0), "{profile:?}: {got:?}");
    }
}

#[test]
fn native_freighters_keep_their_own_rate_and_armada_one_its_default() {
    let income = NodeIncome { mining_rate: Some(Fixed::from_int(6)), ..NodeIncome::default() };
    for (profile, expected) in [(Profile::Native, 40.0), (Profile::Sta1Classic, 15.0)] {
        let (mut sim, miner, _) = start(world(profile, Some(income), Some(fx(1.5)), |u| {
            u.max_dilithium = Fixed::from_int(1000);
            // What content gives: Armada I reads no `miningRate`.
            u.mining_rate = if profile == Profile::Native { Fixed::from_int(40) } else { Fixed::ZERO };
        }));
        let got = per_second(&mut sim, miner);
        assert!(near(got, expected), "{profile:?}: {got:?}");
    }
}

fn supply_hold(u: &mut UnitDef) {
    u.holds = Some([Fixed::ZERO, Fixed::ZERO, Fixed::ZERO, Fixed::from_int(25)]);
}

/// A dilithium node that also holds 50 of the biomatter slot.
fn two_pools() -> NodeIncome {
    NodeIncome {
        mining_rate: Some(Fixed::from_int(5)),
        amounts: [Some(Fixed::from_int(900)), None, None, Some(Fixed::from_int(50))],
        ..NodeIncome::default()
    }
}

#[test]
fn a_freighter_mines_the_other_pool_of_a_node_and_leaves_the_node_s_own_alone() {
    for profile in A2_FAMILY {
        let (mut sim, miner, node) = start(world(profile, Some(two_pools()), None, supply_hold));
        let m = *sim.economy.miners.get(miner).unwrap();
        assert_eq!(m.res, sta_content::resources::BIOMATTER as u8, "{profile:?}");
        for _ in 0..(TICK_HZ * 6) {
            sim.step(&[]);
        }
        // A full hold of 25 taken from the biomatter pool; the dilithium pool untouched.
        assert_eq!(sim.economy.pools.get(&(node, sta_content::resources::BIOMATTER as u8)).copied(), Some(Fixed::from_int(25)), "{profile:?}");
        assert!(sim.economy.nodes.get(node).is_none(), "{profile:?}");
    }
}

#[test]
fn the_pools_are_hashed_saved_and_restored() {
    let (mut sim, miner, node) = start(world(Profile::Fo4, Some(two_pools()), None, supply_hold));
    sim.step(&[]);
    let pool = sim.economy.pools.get(&(node, sta_content::resources::BIOMATTER as u8)).copied();
    assert!(pool.is_some_and(|p| p < Fixed::from_int(50)));
    let db = Arc::clone(sim.content.as_ref().unwrap());
    let back = crate::Sim::from_snapshot(&sim.snapshot(), Some(db)).unwrap();
    assert_eq!(back.economy.pools, sim.economy.pools);
    assert_eq!(back.view().digest, sim.view().digest);
    assert_eq!(cargo(&back, miner), cargo(&sim, miner));
    // The same world with the pool full hashes differently.
    let mut full = sim.clone();
    full.economy.pools.clear();
    assert_ne!(full.view().digest, sim.view().digest);

    // A snapshot from before the pools loads with them full.
    let old = crate::snapshot::chain::legacy(&sim.snapshot(), crate::snapshot::chain::NODE_POOLS, 119);
    let back = crate::Sim::from_snapshot(&old, Some(Arc::clone(sim.content.as_ref().unwrap()))).unwrap();
    assert!(back.economy.pools.is_empty());

    let db = sim.content.as_deref();
    let n = node.0;
    let mut e = Economy::default();
    assert!(!e.restore_pool_rows(&[(n, 3, 5), (n, 3, 6)], &sim.units, db), "rows must ascend");
    assert!(!e.restore_pool_rows(&[(n, 4, 5)], &sim.units, db), "no such slot");
    assert!(!e.restore_pool_rows(&[(n, 1, -1)], &sim.units, db), "negative amount");
    assert!(!e.restore_pool_rows(&[(n, 0, 5)], &sim.units, db), "the node's own resource is in the node table");
    assert!(!e.restore_pool_rows(&[(miner.0, 3, 5)], &sim.units, db), "not a node");
    assert!(!e.restore_pool_rows(&[(9999, 3, 5)], &sim.units, db), "no such entity");
    assert!(e.restore_pool_rows(&[(n, 1, 5), (n, 3, 6)], &sim.units, db));
}

#[test]
fn a_freighter_whose_pool_runs_dry_stops_instead_of_shuttling_empty() {
    // A small supply pool beside the node's dilithium, and a station to unload at.
    let mut income = two_pools();
    income.amounts[3] = Some(Fixed::from_int(10));
    for profile in A2_FAMILY {
        let mut sim = game_with_content(world(profile, Some(income), None, supply_hold));
        let node = spawn(&mut sim, "fx_rock", NEUTRAL, v(0, 0));
        spawn(&mut sim, "fx_station", PlayerId(0), v(300, 0));
        let miner = spawn(&mut sim, "fx_miner", PlayerId(0), v(0, 0));
        assert!(mine(&mut sim, 0, miner, node));
        let (mut delivered, mut empty) = (0, 0);
        for _ in 0..(TICK_HZ * 120) {
            for e in sim.step(&[]).events {
                if let SimEvent::Delivered { amount, .. } = e {
                    delivered += 1;
                    if amount == Fixed::ZERO {
                        empty += 1;
                    }
                }
            }
        }
        assert_eq!(empty, 0, "{profile:?}: an empty hold was delivered");
        assert_eq!(sim.economy.pools.get(&(node, sta_content::resources::BIOMATTER as u8)).copied(), Some(Fixed::ZERO), "{profile:?}");
        // The node no longer holds what it carries and no other node does: its work ends
        // (`node_choice`), it is not on the way to the dock.
        if profile == Profile::Fo4 {
            // Roots stops there with the load aboard (no remembered station).
            assert_eq!(delivered, 0, "{profile:?}: the pool's 10 stay aboard");
            let m = sim.economy.miners.get(miner).copied().expect("the load is kept on an idle record");
            assert_eq!((m.cargo, m.phase), (Fixed::from_int(10), Phase::Idle), "{profile:?}");
        } else {
            assert_eq!(delivered, 1, "{profile:?}: one delivery from a pool of 10");
            assert!(sim.economy.miners.get(miner).is_none(), "{profile:?}");
        }
    }
}

#[test]
fn a_hold_of_zero_means_the_freighter_cannot_carry_that_resource() {
    let dilithium_only = NodeIncome { amounts: [Some(Fixed::from_int(900)), None, None, None], ..NodeIncome::default() };
    for profile in A2_FAMILY {
        let mut sim = game_with_content(world(profile, Some(dilithium_only), None, supply_hold));
        let node = spawn(&mut sim, "fx_rock", NEUTRAL, v(0, 0));
        let miner = spawn(&mut sim, "fx_miner", PlayerId(0), v(0, 0));
        assert!(!mine(&mut sim, 0, miner, node), "{profile:?}");
        assert!(sim.economy.miners.get(miner).is_none(), "{profile:?}");
    }
    // Native keeps STA64's default hold for a freighter that authors none.
    let mut sim = game_with_content(world(Profile::Native, Some(dilithium_only), None, |u| u.max_dilithium = Fixed::ZERO));
    let node = spawn(&mut sim, "fx_rock", NEUTRAL, v(0, 0));
    let miner = spawn(&mut sim, "fx_miner", PlayerId(0), v(0, 0));
    assert!(mine(&mut sim, 0, miner, node));
    assert!(sim.economy.miners.get(miner).is_some());
}

#[test]
fn a_freighter_with_a_hold_for_both_takes_the_first_slot_the_node_still_has() {
    let both = |u: &mut UnitDef| u.holds = Some([Fixed::from_int(20), Fixed::ZERO, Fixed::ZERO, Fixed::from_int(20)]);
    let mut income = two_pools();
    income.amounts[0] = Some(Fixed::from_int(10));
    let (mut sim, miner, node) = start(world(Profile::Fo3, Some(income), None, both));
    assert_eq!(sim.economy.miners.get(miner).unwrap().res, sta_content::resources::DILITHIUM as u8);
    // The dilithium runs out at 10 (a part load goes to dock); once empty, the next trip takes biomatter.
    for _ in 0..(TICK_HZ * 4) {
        sim.step(&[]);
    }
    assert_eq!(sim.economy.nodes.get(node).copied(), Some(Fixed::ZERO));
    let db = Arc::clone(sim.content.as_ref().unwrap());
    let miner_def = db.unit(sim.unit(miner).unwrap().def).unwrap();
    let node_def = sim.unit(node).unwrap().def;
    assert_eq!(sim.economy.preferred(&db, miner_def, node, node_def, None, |_| true), Some(sta_content::resources::BIOMATTER as u8));
}

#[test]
fn roots_zero_sprite_duration_credits_the_selected_pool_once_and_survives_restore() {
    use crate::command::{Command, CommandKind, Order};
    for profile in A2_FAMILY {
        let content = |second| {
            with_beams(
                profile,
                Some(two_pools()),
                None,
                supply_hold,
                &[Some(2.0), second],
            )
        };
        let ordinary = content(None);
        assert_eq!(ordinary.digest(), content(Some(0.001)).digest());
        let direct = content(Some(0.0));
        assert_eq!(
            ordinary.digest() != direct.digest(),
            profile == Profile::Fo4
        );
        let mut sim = game_with_content(direct);
        let node = spawn(&mut sim, "fx_rock", NEUTRAL, v(0, 0));
        let miner = spawn(&mut sim, "fx_miner", PlayerId(0), v(0, 0));
        let start_balance = sim.economy.stock_amount(PlayerId(0), 3);
        let other = sim.economy.stock_amount(PlayerId(1), 3);
        assert!(mine(&mut sim, 0, miner, node));
        let balance = |s: &crate::Sim| s.economy.stock_amount(PlayerId(0), 3);
        for _ in 0..15 {
            sim.step(&[]);
        }
        let remaining = |s: &crate::Sim| s.economy.pools[&(node, 3)];
        let after = remaining(&sim);
        assert!(after < fx(50.0));
        if profile != Profile::Fo4 {
            assert_eq!(cargo(&sim, miner), fx(50.0) - after);
            continue;
        }
        assert_eq!(cargo(&sim, miner), Fixed::ZERO);
        let initial = balance(&sim);
        assert_eq!(other, sim.economy.stock_amount(PlayerId(1), 3));
        assert_eq!(initial - start_balance, fx(50.0) - after);
        let mut copy = crate::Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
        for s in [&mut sim, &mut copy] {
            s.step(&[Command {
                player: PlayerId(0),
                seq: 2,
                kind: CommandKind::Order(Order::Stop { units: vec![miner] }),
            }]);
            // The live shot (duration 80) keeps crediting for the rest of its lifeSpan, then stops.
            for _ in 0..80 {
                s.step(&[]);
            }
            let settled_rem = remaining(s);
            let settled_bal = balance(s);
            assert!(settled_rem < after && settled_bal > initial);
            assert_eq!(settled_bal - initial, after - settled_rem);
            // Once the live shot expires, no new shot fires while stopped.
            for _ in 0..12 {
                s.step(&[]);
            }
            assert_eq!((remaining(s), balance(s)), (settled_rem, settled_bal));
            assert!(mine(s, 0, miner, node));
            for _ in 0..(12 * TICK_HZ) {
                s.step(&[]);
                if let Some(m) = s.economy.miners.get(miner) {
                    assert!(!matches!(m.phase, Phase::ToDock | Phase::Unloading));
                }
            }
            assert_eq!(remaining(s), Fixed::ZERO);
            assert_eq!(balance(s) - initial, after);
            assert_eq!(cargo(s, miner), Fixed::ZERO);
            assert!(s.economy.nodes.get(node).is_none());
        }
        assert_eq!(sim.digest(), copy.digest());
    }
}

#[test]
fn roots_direct_credit_requires_an_eligible_hold_and_ordinary_beams_still_fill_it() {
    for duration in [None, Some(0.02)] {
        let (mut sim, miner, node) = start(with_beams(
            Profile::Fo4,
            Some(two_pools()),
            None,
            supply_hold,
            &[Some(0.0), duration],
        ));
        let before = sim.economy.stock_amount(PlayerId(0), 3);
        for _ in 0..TICK_HZ {
            sim.step(&[]);
        }
        assert!(cargo(&sim, miner) > Fixed::ZERO);
        assert_eq!(cargo(&sim, miner), fx(50.0) - sim.economy.pools[&(node, 3)]);
        assert_eq!(sim.economy.stock_amount(PlayerId(0), 3), before);
    }
    let db = with_beams(
        Profile::Fo4,
        Some(two_pools()),
        None,
        |unit| unit.holds = Some([Fixed::ZERO; 4]),
        &[Some(0.0)],
    );
    let mut sim = game_with_content(db);
    let node = spawn(&mut sim, "fx_rock", NEUTRAL, v(0, 0));
    let miner = spawn(&mut sim, "fx_miner", PlayerId(0), v(0, 0));
    let before = sim.economy.stock_of(PlayerId(0));
    assert!(!mine(&mut sim, 0, miner, node));
    assert_eq!(sim.economy.stock_of(PlayerId(0)), before);
}

#[test]
fn a_pre_credit_content_hash_restores_cargo_for_zero_duration_roots_beams() {
    let content = |duration| {
        with_beams(
            Profile::Fo4,
            Some(two_pools()),
            None,
            supply_hold,
            &[duration],
        )
    };
    let old_hash = sta_content::ContentDigest::from_entries(content(None).older_entries().collect()).hash64();
    let direct = content(Some(0.0));
    assert_ne!(direct.hash(), old_hash);
    let legacy = direct.with_legacy_feature_rules(old_hash).unwrap();
    assert_eq!(legacy.hash(), old_hash);
    let (mut sim, miner, node) = start(legacy);
    let before = sim.economy.stock_amount(PlayerId(0), 3);
    for _ in 0..TICK_HZ {
        sim.step(&[]);
    }
    assert!(cargo(&sim, miner) > Fixed::ZERO);
    assert_eq!(sim.economy.stock_amount(PlayerId(0), 3), before);
    let mut resumed = crate::Sim::from_snapshot(&sim.snapshot(), Some(Arc::new(direct))).unwrap();
    for _ in 0..TICK_HZ {
        sim.step(&[]);
        resumed.step(&[]);
    }
    assert_eq!(sim.digest(), resumed.digest());
    assert_eq!(
        cargo(&resumed, miner),
        fx(50.0) - resumed.economy.pools[&(node, 3)]
    );
}
