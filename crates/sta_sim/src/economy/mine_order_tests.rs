//! Mine-order rules of the Armada II family closed after the remembered station (`node_choice`,
//! `remembered`): freighters whose stop handler mines again keep looking for a node (after
//! unloading any cargo), and a stock freighter whose station is lost on the way goes on to the
//! next station or a node. Authored numbers and invented names only.

use super::node_choice_tests::{AI, HUMAN, content, game, loaded};
use super::tests::{spawn, v};
use super::*;
use crate::command::{Command, CommandKind, Order};
use crate::world::NEUTRAL;
use crate::{Sim, WorldSource};
use sta_content::Profile;

const A2_FAMILY: [Profile; 4] = [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];

fn mine(sim: &mut Sim, player: PlayerId, f: EntityId, target: EntityId) {
    let order = Order::Mine { units: vec![f], node: target };
    sim.step(&[Command { player, seq: 1, kind: CommandKind::Order(order) }]);
}

fn full(sim: &Sim, f: EntityId) -> i32 {
    let db = sim.content().unwrap();
    let def = sim.unit(f).unwrap().def;
    (capacity_for(db, def, 0, cfg_of(db, def).unwrap().capacity).to_bits() >> 32) as i32
}

/// The node `f` works once it has unloaded once (`None`: it never finished unloading).
fn node_after_unloading(sim: &mut Sim, f: EntityId, steps: u32) -> Option<EntityId> {
    let mut unloading = false;
    for _ in 0..steps {
        sim.step(&[]);
        let phase = sim.economy.miners.get(f).map(|m| m.phase);
        if phase == Some(Phase::Unloading) {
            unloading = true;
        } else if unloading {
            return sim.economy.miners.get(f).map(|m| m.node);
        }
    }
    None
}

/// A full freighter of `owner` working a moon far from the station, a second moon beside the
/// station. Returns (sim, freighter, far moon, near moon).
fn two_moons(profile: Profile, owner: PlayerId) -> (Sim, EntityId, EntityId, EntityId) {
    let mut sim = game(content(profile, |_| {}));
    spawn(&mut sim, "fx_station", owner, v(2400, 0));
    let far = spawn(&mut sim, "fx_moon", NEUTRAL, v(600, 0));
    let near = spawn(&mut sim, "fx_moon", NEUTRAL, v(2600, 300));
    let f = spawn(&mut sim, "fx_miner", owner, v(800, 0));
    // Both moons seen by the human seat, so its pick is not what differs.
    for _ in 0..3 {
        sim.step(&[]);
    }
    mine(&mut sim, owner, f, far);
    let cargo = full(&sim, f);
    sim.economy.miners.get_mut(f).unwrap().cargo = Fixed::from_int(cargo);
    (sim, f, far, near)
}

/// In the Armada II family a computer player's freighter drops the node its order named when it
/// docks, and picks again from the station once empty: the moon beside the station. A human
/// team's freighter, and every freighter in Armada I and Native, goes back to its named node.
#[test]
fn a_computer_freighter_drops_its_node_at_the_station_and_picks_from_there() {
    for profile in A2_FAMILY.into_iter().chain([Profile::Sta1Classic, Profile::Native]) {
        for owner in [HUMAN, AI] {
            let (mut sim, f, far, near) = two_moons(profile, owner);
            let expected = if owner == AI && profile.is_armada2() { near } else { far };
            assert_eq!(node_after_unloading(&mut sim, f, 20_000), Some(expected), "{profile:?} {owner:?}");
        }
    }
}

/// The station `f` unloads at, within `steps`.
fn unloads_at(sim: &mut Sim, f: EntityId, steps: u32) -> Option<EntityId> {
    for _ in 0..steps {
        sim.step(&[]);
        if sim.economy.miners.get(f).is_some_and(|m| m.phase == Phase::Unloading) {
            return sim.economy.docks.get(f).map(|t| t.station);
        }
    }
    None
}

#[test]
fn a_computer_freighter_whose_node_runs_dry_unloads_at_its_remembered_station_first() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4] {
        let mut sim = game(content(profile, |_| {}));
        spawn(&mut sim, "fx_station", AI, v(2400, 0));
        let far = spawn(&mut sim, "fx_station", AI, v(-2000, 0));
        let small = spawn(&mut sim, "fx_small", NEUTRAL, v(2200, 300));
        let f = spawn(&mut sim, "fx_miner", AI, v(2000, 0));
        mine(&mut sim, AI, f, small);
        mine(&mut sim, AI, f, far);
        assert_eq!(sim.economy.remembered_of(f), Some(far), "{profile:?}");
        // The small node runs dry with the hold part full and no other node on the map.
        assert_eq!(unloads_at(&mut sim, f, 20_000), Some(far), "{profile:?}");
    }
}

#[test]
fn a_stock_freighter_whose_station_is_lost_on_the_way_mines_on() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4] {
        let mut sim = game(content(profile, |_| {}));
        let station = spawn(&mut sim, "fx_station", HUMAN, v(-3000, 0));
        let moon = spawn(&mut sim, "fx_moon", NEUTRAL, v(2200, 300));
        let f = spawn(&mut sim, "fx_miner", HUMAN, v(2000, 0));
        loaded(&mut sim, f, 40);
        mine(&mut sim, HUMAN, f, station);
        for _ in 0..5 {
            sim.step(&[]);
        }
        assert_eq!(sim.economy.miners.get(f).map(|m| m.phase), Some(Phase::ToDock), "{profile:?}: heading home");
        sim.units.get_mut(station).unwrap().owner = AI;
        sim.step(&[]);
        let m = sim.economy.miners.get(f).copied().unwrap();
        assert_eq!((m.node, m.phase, m.cargo), (moon, Phase::ToNode, Fixed::from_int(40)), "{profile:?}");
    }
}

#[test]
fn a_freighter_whose_remembered_station_is_lost_on_the_way_takes_the_nearest_other() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4] {
        let mut sim = game(content(profile, |_| {}));
        let other = spawn(&mut sim, "fx_station", HUMAN, v(2400, 0));
        let far = spawn(&mut sim, "fx_station", HUMAN, v(-3000, 0));
        let f = spawn(&mut sim, "fx_miner", HUMAN, v(2000, 0));
        loaded(&mut sim, f, 40);
        mine(&mut sim, HUMAN, f, far);
        for _ in 0..5 {
            sim.step(&[]);
        }
        sim.units.get_mut(far).unwrap().owner = AI;
        assert_eq!(unloads_at(&mut sim, f, 20_000), Some(other), "{profile:?}");
    }
}

/// A freighter of `owner` told to mine with no node on the map; the class carries Roots' marker
/// when `marked`.
fn no_node(profile: Profile, owner: PlayerId, marked: bool) -> (Sim, EntityId) {
    let mut sim = game(content(profile, |u| {
        if marked && u.odf == "fx_miner" {
            u.latinum_freighter = Some(sta_content::LatinumFreighter {
                explosion_units: Fixed::ZERO,
                speed_fraction: Fixed::ONE,
                stop_resumes_mining: true,
            });
        }
    }));
    let f = spawn(&mut sim, "fx_miner", owner, v(0, 0));
    mine(&mut sim, owner, f, EntityId::NONE);
    for _ in 0..5 {
        sim.step(&[]);
    }
    (sim, f)
}

#[test]
fn freighters_whose_stop_handler_mines_again_keep_looking_for_a_node() {
    let cases = A2_FAMILY.iter().map(|&p| (p, AI, false)).chain([(Profile::Fo4, HUMAN, true)]);
    for (profile, owner, marked) in cases {
        let (mut sim, f) = no_node(profile, owner, marked);
        assert_eq!(sim.economy.miners.get(f).map(|m| (m.node, m.phase)), Some((EntityId::NONE, Phase::ToNode)), "{profile:?} {owner:?}");
        let moon = spawn(&mut sim, "fx_moon", NEUTRAL, v(300, 0));
        sim.step(&[]);
        assert_eq!(sim.economy.miners.get(f).map(|m| m.node), Some(moon), "{profile:?} {owner:?}");
    }
}

#[test]
fn other_freighters_end_the_work_when_no_node_is_left() {
    let cases = [Profile::Sta2Classic, Profile::Fo4].into_iter().map(|p| (p, HUMAN, false))
        .chain([(Profile::Sta2Classic, HUMAN, true), (Profile::Sta1Classic, AI, false), (Profile::Native, AI, false)]);
    for (profile, owner, marked) in cases {
        let (sim, f) = no_node(profile, owner, marked);
        assert_eq!(sim.economy.miners.get(f), None, "{profile:?} {owner:?} marked {marked}");
    }
}

/// A script's Mine order aimed at a live object that is no node, no drop-off and no ships-weapon
/// target (here an own craft): the Armada II family mines on without a node (inferred); elsewhere,
/// and for a player's order everywhere, it is refused and the old work stays.
#[test]
fn a_scripts_mine_order_on_another_object_is_mine_without_a_node_a_players_is_refused() {
    for profile in A2_FAMILY.into_iter().chain([Profile::Sta1Classic, Profile::Native]) {
        for script in [false, true] {
            let mut sim = game(content(profile, |_| {}));
            let moon = spawn(&mut sim, "fx_moon", NEUTRAL, v(300, 0));
            let other = spawn(&mut sim, "fx_miner", HUMAN, v(-300, 0));
            let f = spawn(&mut sim, "fx_miner", HUMAN, v(0, 0));
            for _ in 0..3 {
                sim.step(&[]);
            }
            let order = Order::Mine { units: vec![f], node: other };
            let kind = if script { CommandKind::ScriptOrder(order) } else { CommandKind::Order(order) };
            sim.step(&[Command { player: HUMAN, seq: 1, kind }]);
            sim.step(&[]);
            let node = sim.economy.miners.get(f).map(|m| m.node);
            let expected = (script && profile.is_armada2()).then_some(moon);
            assert_eq!(node, expected, "{profile:?} script {script}");
        }
    }
}
