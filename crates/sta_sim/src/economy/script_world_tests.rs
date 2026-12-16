//! Mission writes of freighter holds and node flags, and the rows scripts read (#2028 batch R3
//! part 2). Authored numbers.

use super::tests::{game_with_content, mine, spawn, v};
use super::*;
use crate::command::FreighterHold;
use crate::world::NEUTRAL;
use crate::{Sim, WorldSource};
use sta_content::{NodeIncome, UnitDef};

fn world() -> sta_content::ContentDb {
    let base = sta_content::fake::db();
    let mut builder = sta_content::ContentDb::builder().profile(sta_content::Profile::Native).features(base.features().clone());
    for unit in base.units() {
        builder = builder.unit(unit.clone());
    }
    for weapon in base.weapons() {
        builder = builder.weapon(weapon.clone());
    }
    let mut planet = UnitDef::new("fx_world", "planet");
    planet.resource = Some(0);
    planet.node_income = Some(NodeIncome { amounts: [Some(Fixed::from_int(200)), None, None, None], ..NodeIncome::default() });
    builder.unit(planet).build().unwrap()
}

fn edit(sim: &mut Sim, from: PlayerId, e: Edit) -> bool {
    sim.apply_edit(from, &e)
}

fn stock(sim: &Sim, res: usize) -> Fixed {
    sim.view().players.iter().find(|p| p.id == PlayerId(0)).unwrap().resources.get(res).copied().unwrap_or(Fixed::ZERO)
}

fn reload(sim: &Sim) -> Sim {
    let back = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
    assert_eq!(back.digest(), sim.digest());
    back
}

#[test]
fn a_script_makes_a_node_infinite_and_its_amount_stays() {
    let mut sim = game_with_content(world());
    let node = spawn(&mut sim, "fx_world", NEUTRAL, v(0, 0));
    spawn(&mut sim, "fx_station", PlayerId(0), v(0, 0));
    let m = spawn(&mut sim, "fx_miner", PlayerId(0), v(0, 0));
    assert!(!sim.view().mission_objects.node(node).unwrap().infinite, "its data says it depletes");
    let before = sim.digest();
    assert!(!edit(&mut sim, PlayerId(0), Edit::NodeInfinite(node, true)), "scripts and the bench only");
    assert!(!edit(&mut sim, PlayerId::SCRIPT, Edit::NodeInfinite(m, true)), "no node");
    assert!(edit(&mut sim, PlayerId::SCRIPT, Edit::NodeInfinite(node, true)));
    assert_ne!(sim.digest(), before, "the flag is sim state");
    let mut sim = reload(&sim);
    assert!(sim.view().mission_objects.node(node).unwrap().infinite, "saved");
    assert!(mine(&mut sim, 0, m, node));
    for _ in 0..3000 {
        sim.step(&[]);
    }
    assert!(sim.economy.nodes.get(node).is_none_or(|&l| l == Fixed::from_int(200)), "never falls");
    assert!(stock(&sim, 0) > Fixed::from_int(200), "yet it gives more than it holds");
    assert!(edit(&mut sim, PlayerId::BENCH, Edit::NodeInfinite(node, false)));
    for _ in 0..3000 {
        sim.step(&[]);
    }
    assert_eq!(sim.economy.nodes.get(node).copied(), Some(Fixed::ZERO), "written back to depleting, it runs dry");
}

#[test]
fn a_node_row_names_its_miner_while_it_works() {
    let mut sim = game_with_content(world());
    let node = spawn(&mut sim, "fx_world", NEUTRAL, v(0, 0));
    spawn(&mut sim, "fx_station", PlayerId(0), v(2000, 0));
    let m = spawn(&mut sim, "fx_miner", PlayerId(0), v(0, 0));
    assert_eq!(sim.view().mission_objects.node(node).unwrap().miner, None);
    assert!(mine(&mut sim, 0, m, node));
    let mut seen = false;
    for _ in 0..600 {
        sim.step(&[]);
        let view = sim.view();
        let (row, f) = (view.mission_objects.node(node).unwrap(), view.mission_objects.freighter(m).unwrap());
        assert_eq!(f.source, Some(node), "its job's node");
        if row.miner == Some(m) {
            seen = true;
            assert!(!f.dropping_off);
        }
        if f.dropping_off {
            assert!(seen, "it worked the node before heading off");
            assert_eq!(row.miner, None, "no longer working it");
            return;
        }
    }
    panic!("the freighter never headed for the station");
}

#[test]
fn a_script_fills_an_idle_freighters_hold_and_it_delivers_it() {
    let mut sim = game_with_content(world());
    let node = spawn(&mut sim, "fx_world", NEUTRAL, v(1000, 0));
    let station = spawn(&mut sim, "fx_station", PlayerId(0), v(-1000, 0));
    let m = spawn(&mut sim, "fx_miner", PlayerId(0), v(0, 0));
    let row = sim.view().mission_objects.freighter(m).copied().unwrap();
    assert_eq!((row.amount, row.resource, row.source, row.station, row.dropping_off), (Fixed::ZERO, 0, None, None, false));
    assert!(row.holds[0] > Fixed::ZERO, "a dilithium hold");
    assert!(!edit(&mut sim, PlayerId::SCRIPT, Edit::FreighterHold(m, FreighterHold::Resource(4))), "no such stock slot");
    assert!(!edit(&mut sim, PlayerId::SCRIPT, Edit::FreighterHold(node, FreighterHold::Amount(Fixed::ONE))), "no freighter");
    assert!(!edit(&mut sim, PlayerId(0), Edit::FreighterHold(m, FreighterHold::Amount(Fixed::ONE))), "scripts and the bench only");
    assert!(edit(&mut sim, PlayerId::SCRIPT, Edit::FreighterHold(m, FreighterHold::Amount(Fixed::from_int(-5)))));
    assert_eq!(sim.view().mission_objects.freighter(m).unwrap().amount, Fixed::ZERO, "kept at 0");
    assert!(edit(&mut sim, PlayerId::SCRIPT, Edit::FreighterHold(m, FreighterHold::Amount(Fixed::from_int(70)))));
    sim.step(&[]);
    let sim2 = reload(&sim);
    let row = sim2.view().mission_objects.freighter(m).copied().unwrap();
    assert_eq!((row.amount, row.resource, row.source), (Fixed::from_int(70), 0, None), "held while idle, and saved");
    let mut sim = sim2;
    let start = stock(&sim, 0);
    assert!(mine(&mut sim, 0, m, node));
    let row = sim.view().mission_objects.freighter(m).copied().unwrap();
    assert!(row.dropping_off, "a loaded freighter heads off to unload first");
    // `station` is the remembered drop-off (`remembered`), not the station it heads for.
    assert_eq!((row.source, row.station), (Some(node), None));
    assert!(sim.economy.docks.get(m).is_some_and(|t| t.station == station));
    for _ in 0..3000 {
        if stock(&sim, 0) - start >= Fixed::from_int(70) {
            return;
        }
        sim.step(&[]);
    }
    panic!("the written load was never unloaded");
}

/// A planet with dilithium and latinum, and a freighter that carries dilithium only.
fn two_resource_world() -> sta_content::ContentDb {
    let base = sta_content::fake::db();
    let mut builder = sta_content::ContentDb::builder().profile(sta_content::Profile::Native).features(base.features().clone());
    for unit in base.units() {
        builder = builder.unit(unit.clone());
    }
    for weapon in base.weapons() {
        builder = builder.weapon(weapon.clone());
    }
    let mut planet = UnitDef::new("fx_world", "planet");
    planet.resource = Some(0);
    let amounts = [Some(Fixed::from_int(200)), Some(Fixed::from_int(200)), None, None];
    planet.node_income = Some(NodeIncome { amounts, ..NodeIncome::default() });
    let mut hauler = base.units().find(|u| u.odf == "fx_miner").unwrap().clone();
    hauler.odf = "fx_dhauler".into();
    hauler.holds = Some([Fixed::from_int(50), Fixed::ZERO, Fixed::ZERO, Fixed::ZERO]);
    builder.unit(planet).unit(hauler).build().unwrap()
}

#[test]
fn a_written_resource_the_freighter_cannot_carry_sends_its_load_home_and_takes_nothing_back() {
    let mut sim = game_with_content(two_resource_world());
    let node = spawn(&mut sim, "fx_world", NEUTRAL, v(0, 0));
    spawn(&mut sim, "fx_station", PlayerId(0), v(3000, 0));
    let m = spawn(&mut sim, "fx_dhauler", PlayerId(0), v(0, 0));
    assert!(mine(&mut sim, 0, m, node));
    let row = |sim: &Sim| sim.view().mission_objects.freighter(m).copied().unwrap();
    for _ in 0..600 {
        sim.step(&[]);
        if row(&sim).amount > Fixed::ZERO {
            break;
        }
    }
    let loaded = row(&sim);
    assert!(loaded.amount > Fixed::ZERO && !loaded.dropping_off, "mining: {loaded:?}");
    assert!(edit(&mut sim, PlayerId::SCRIPT, Edit::FreighterHold(m, FreighterHold::Resource(1))));
    let latinum = |sim: &Sim| sim.economy.left_of(sim.content().unwrap(), node, sim.unit(node).unwrap().def, 1);
    let before = latinum(&sim);
    for _ in 0..5 {
        sim.step(&[]);
        assert!(row(&sim).amount >= loaded.amount, "the load never flows back: {:?}", row(&sim));
    }
    assert_eq!(latinum(&sim), before, "the node gains nothing");
    assert!(row(&sim).dropping_off, "a load with no hold for it is a full hold: it goes to unload");
}

#[test]
fn a_written_resource_on_an_idle_empty_freighter_stays() {
    let mut sim = game_with_content(world());
    let m = spawn(&mut sim, "fx_miner", PlayerId(0), v(0, 0));
    assert!(edit(&mut sim, PlayerId::SCRIPT, Edit::FreighterHold(m, FreighterHold::Resource(2))));
    for _ in 0..5 {
        sim.step(&[]);
    }
    let sim = reload(&sim);
    let row = sim.view().mission_objects.freighter(m).copied().unwrap();
    assert_eq!((row.resource, row.amount), (2, Fixed::ZERO), "kept, and saved");
}

#[test]
fn a_snapshot_with_a_node_flag_on_anything_but_a_node_is_refused() {
    let mut sim = game_with_content(world());
    let node = spawn(&mut sim, "fx_world", NEUTRAL, v(0, 0));
    let m = spawn(&mut sim, "fx_miner", PlayerId(0), v(0, 0));
    assert!(edit(&mut sim, PlayerId::SCRIPT, Edit::NodeInfinite(node, true)));
    reload(&sim);
    sim.economy.infinite.insert(m, true);
    assert!(matches!(Sim::from_snapshot(&sim.snapshot(), sim.content.clone()), Err(crate::snapshot::SnapshotError::Corrupt(_))));
    sim.economy.infinite.remove(&m);
    sim.economy.infinite.insert(EntityId(9999), true);
    assert!(Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).is_err(), "nor of a unit that is gone");
}

#[test]
fn a_removed_node_takes_its_flag_with_it() {
    let mut sim = game_with_content(world());
    let node = spawn(&mut sim, "fx_world", NEUTRAL, v(0, 0));
    assert!(edit(&mut sim, PlayerId::SCRIPT, Edit::NodeInfinite(node, true)));
    let before = sim.digest();
    assert!(edit(&mut sim, PlayerId::BENCH, Edit::Remove(node)));
    assert!(sim.economy.infinite.is_empty());
    assert_ne!(sim.digest(), before);
    reload(&sim);
}
