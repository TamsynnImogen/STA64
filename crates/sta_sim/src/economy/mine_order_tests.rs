//! Mine-order rules of the Armada II family closed after the remembered station (`node_choice`,
//! `remembered`): a computer player's freighter drops its node at the station, freighters whose
//! stop handler mines again keep looking for a node, and a stock freighter whose station is lost
//! on the way mines on. Authored numbers and invented names only.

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

#[test]
fn a_computer_players_freighter_picks_again_from_the_station_after_unloading() {
    for profile in A2_FAMILY {
        let (mut sim, f, _, near) = two_moons(profile, AI);
        assert_eq!(node_after_unloading(&mut sim, f, 20_000), Some(near), "{profile:?}");
    }
}

#[test]
fn a_human_freighter_and_other_profiles_go_back_to_their_node() {
    for profile in A2_FAMILY {
        let (mut sim, f, far, _) = two_moons(profile, HUMAN);
        assert_eq!(node_after_unloading(&mut sim, f, 20_000), Some(far), "{profile:?}: human");
    }
    for profile in [Profile::Sta1Classic, Profile::Native] {
        let (mut sim, f, far, _) = two_moons(profile, AI);
        assert_eq!(node_after_unloading(&mut sim, f, 20_000), Some(far), "{profile:?}: computer");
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
