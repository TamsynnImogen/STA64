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
fn a_freighter_without_a_node_takes_the_next_one_that_appears() {
    let cases = A2_FAMILY.iter().flat_map(|&p| [(p, AI, false), (p, HUMAN, false)]).chain([(Profile::Fo4, HUMAN, true)]);
    for (profile, owner, marked) in cases {
        let (mut sim, f) = no_node(profile, owner, marked);
        assert_eq!(sim.economy.miners.get(f).map(|m| (m.node, m.phase)), Some((EntityId::NONE, Phase::ToNode)), "{profile:?} {owner:?}");
        let moon = spawn(&mut sim, "fx_moon", NEUTRAL, v(300, 0));
        // Seen at the end of the first tick, picked in the second.
        sim.step(&[]);
        sim.step(&[]);
        assert_eq!(sim.economy.miners.get(f).map(|m| m.node), Some(moon), "{profile:?} {owner:?}");
    }
}

/// With a load aboard, no station and no node, a freighter waits the same way an empty one does.
#[test]
fn a_loaded_freighter_with_nowhere_to_go_waits_and_takes_the_next_node() {
    for profile in A2_FAMILY {
        let mut sim = game(content(profile, |_| {}));
        let f = spawn(&mut sim, "fx_miner", HUMAN, v(0, 0));
        loaded(&mut sim, f, 40);
        mine(&mut sim, HUMAN, f, EntityId::NONE);
        for _ in 0..5 {
            sim.step(&[]);
        }
        assert!(sim.unit(f).unwrap().target.is_none(), "{profile:?}");
        let moon = spawn(&mut sim, "fx_moon", NEUTRAL, v(300, 0));
        sim.step(&[]);
        sim.step(&[]);
        assert_eq!(sim.economy.miners.get(f).map(|m| (m.node, m.cargo)), Some((moon, Fixed::from_int(40))), "{profile:?}");
    }
}

#[test]
fn outside_the_armada_two_family_the_work_ends_when_no_node_is_left() {
    for profile in [Profile::Sta1Classic, Profile::Native] {
        let (sim, f) = no_node(profile, AI, false);
        assert_eq!(sim.economy.miners.get(f), None, "{profile:?}");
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

/// A script's Mine order aimed at a live object that is no node, no drop-off and no ships-weapon
/// target, given to a freighter that works a node and remembers a station: the Armada II family
/// keeps both (the engine sets the Mine command and clears neither; read from the executables,
/// static), so the freighter goes on to its far node, not the one nearest to it.
#[test]
fn a_scripts_mine_order_on_another_object_keeps_the_node_and_the_remembered_station() {
    for profile in A2_FAMILY {
        let mut sim = game(content(profile, |_| {}));
        let station = spawn(&mut sim, "fx_station", HUMAN, v(2400, 0));
        let far = spawn(&mut sim, "fx_moon", NEUTRAL, v(600, 0));
        let near = spawn(&mut sim, "fx_moon", NEUTRAL, v(2600, 300));
        let other = spawn(&mut sim, "fx_miner", HUMAN, v(-300, 0));
        let f = spawn(&mut sim, "fx_miner", HUMAN, v(2500, 0));
        for _ in 0..3 {
            sim.step(&[]);
        }
        // A part load, so the station stays remembered (an empty freighter without a node
        // forgets it at once).
        loaded(&mut sim, f, 10);
        mine(&mut sim, HUMAN, f, station);
        mine(&mut sim, HUMAN, f, far);
        assert_eq!(sim.economy.remembered_of(f), Some(station), "{profile:?}: a node order keeps the station");
        let order = Order::Mine { units: vec![f], node: other };
        sim.step(&[Command { player: HUMAN, seq: 2, kind: CommandKind::ScriptOrder(order) }]);
        for _ in 0..3 {
            sim.step(&[]);
        }
        let node = sim.economy.miners.get(f).map(|m| m.node);
        assert_eq!(node, Some(far), "{profile:?}: not the nearest node {near:?}");
        assert_eq!(sim.economy.remembered_of(f), Some(station), "{profile:?}");
    }
}

/// Fake content where the freighter carries dilithium (its first hold) and latinum, and the
/// station takes latinum only.
fn latinum_content(profile: Profile) -> sta_content::ContentDb {
    content(profile, |u| {
        let mut slots = [Fixed::ZERO; sta_content::resources::SLOTS];
        match u.odf.as_str() {
            "fx_miner" => {
                slots[0] = Fixed::from_int(100);
                slots[1] = Fixed::from_int(100);
                u.holds = Some(slots);
            }
            "fx_station" => {
                slots[1] = Fixed::from_int(10);
                u.freight_transfer = Some(slots);
            }
            _ => {}
        }
    })
}

/// An empty freighter whose work ends keeps the resource it last carried in the Armada II family
/// (the engine's freighter field outlives the job; read from the executables, static): a
/// right-click on an own station that takes only that resource is still its Mine order there.
/// Armada I and Native drop the record, as before.
#[test]
fn an_empty_freighter_keeps_the_last_resource_it_carried_after_its_work_ends() {
    for profile in A2_FAMILY.into_iter().chain([Profile::Sta1Classic, Profile::Native]) {
        let mut sim = game(latinum_content(profile));
        let station = spawn(&mut sim, "fx_station", HUMAN, v(2400, 0));
        let f = spawn(&mut sim, "fx_miner", HUMAN, v(2000, 0));
        sim.economy.miners.insert(f, Miner { node: EntityId::NONE, res: 1, cargo: Fixed::ZERO, unloaded: Fixed::ZERO, phase: Phase::ToNode });
        let to = v(1500, 0);
        sim.step(&[Command { player: HUMAN, seq: 1, kind: CommandKind::Order(Order::Move { units: vec![f], to, queue: false, mode: None }) }]);
        for _ in 0..5 {
            sim.step(&[]);
        }
        let a2 = profile.is_armada2();
        let kept = sim.economy.miners.get(f).map(|m| (m.res, m.cargo, m.phase));
        assert_eq!(kept, a2.then_some((1, Fixed::ZERO, Phase::Idle)), "{profile:?}");
        assert_eq!(sim.view().mission_cargo.hold(f).and_then(|h| h.carried), a2.then_some(1), "{profile:?}");
        let db = std::sync::Arc::clone(sim.content.as_ref().unwrap());
        let order = crate::context::context_order(Some(&db), &sim.view(), HUMAN, &[f], station);
        assert_eq!(order == Some(Order::Mine { units: vec![f], node: station }), a2, "{profile:?}: {order:?}");
    }
    // The class's first hold leaves no record behind: nothing to remember.
    let mut sim = game(latinum_content(Profile::Sta2Classic));
    let f = spawn(&mut sim, "fx_miner", HUMAN, v(2000, 0));
    sim.economy.miners.insert(f, Miner { node: EntityId::NONE, res: 0, cargo: Fixed::ZERO, unloaded: Fixed::ZERO, phase: Phase::ToNode });
    sim.step(&[Command { player: HUMAN, seq: 1, kind: CommandKind::Order(Order::Move { units: vec![f], to: v(1500, 0), queue: false, mode: None }) }]);
    assert_eq!(sim.economy.miners.get(f), None);
}

/// The engine walks its nodes in the order they registered, which is the order they were created
/// (a node registers when it is built and leaves the list in place when it goes; read from the
/// executables, static). STA64 walks them by ascending entity id, and ids are handed out in
/// creation order and never reused: the two orders are one, also for a node created by an edit
/// after another was removed. On a tie the earlier node wins in both.
/// (Map objects are spawned in map-file order, `spawn.rs`, so a map's nodes follow the same rule.)
#[test]
fn nodes_are_walked_in_creation_order_after_a_removal_and_a_later_creation() {
    for profile in A2_FAMILY.into_iter().chain([Profile::Sta1Classic, Profile::Native]) {
        let mut sim = game(content(profile, |_| {}));
        spawn(&mut sim, "fx_station", HUMAN, v(0, 2000));
        let first = spawn(&mut sim, "fx_moon", NEUTRAL, v(500, 0));
        let kept = spawn(&mut sim, "fx_moon", NEUTRAL, v(-500, 0));
        let f = spawn(&mut sim, "fx_miner", HUMAN, v(0, 0));
        sim.step(&[Command { player: PlayerId::BENCH, seq: 1, kind: CommandKind::Edit(crate::command::Edit::Kill(first)) }]);
        let odf = sim.content().unwrap().key("fx_moon").unwrap();
        let pos = v(500, 0);
        sim.step(&[Command { player: PlayerId::BENCH, seq: 2, kind: CommandKind::Edit(crate::command::Edit::Spawn { odf, player: NEUTRAL, pos, heading: (Fixed::ONE, Fixed::ZERO) }) }]);
        let later = sim.units.iter().filter(|u| u.kind == crate::world::EntityKind::Resource).map(|u| u.id).max().expect("the new node");
        assert!(later > kept && later > f, "{profile:?}: a later node gets a later id, never a freed one");
        for _ in 0..3 {
            sim.step(&[]);
        }
        let order = Order::Mine { units: vec![f], node: EntityId::NONE };
        sim.step(&[Command { player: HUMAN, seq: 3, kind: CommandKind::Order(order) }]);
        for _ in 0..3 {
            sim.step(&[]);
        }
        assert_eq!(sim.economy.miners.get(f).map(|m| m.node), Some(kept), "{profile:?}: the tie goes to the earlier node");
    }
}

/// The same order given to a freighter that is mining with a part load: the engine changes only
/// the command, so it goes on mining (no early trip home, its load kept).
#[test]
fn a_scripts_mine_order_on_another_object_leaves_a_mining_freighter_at_work() {
    for profile in A2_FAMILY {
        let mut sim = game(content(profile, |_| {}));
        spawn(&mut sim, "fx_station", HUMAN, v(2400, 0));
        let moon = spawn(&mut sim, "fx_moon", NEUTRAL, v(600, 0));
        let other = spawn(&mut sim, "fx_miner", HUMAN, v(-300, 0));
        let f = spawn(&mut sim, "fx_miner", HUMAN, v(700, 0));
        mine(&mut sim, HUMAN, f, moon);
        let mut steps = 0;
        while !sim.economy.miners.get(f).is_some_and(|m| m.phase == Phase::Mining && m.cargo > Fixed::ZERO) {
            sim.step(&[]);
            steps += 1;
            assert!(steps < 5_000, "{profile:?}: never mined");
        }
        let before = sim.economy.miners.get(f).unwrap().cargo;
        let order = Order::Mine { units: vec![f], node: other };
        sim.step(&[Command { player: HUMAN, seq: 2, kind: CommandKind::ScriptOrder(order) }]);
        let m = *sim.economy.miners.get(f).unwrap();
        assert_eq!((m.phase, m.node), (Phase::Mining, moon), "{profile:?}");
        assert!(m.cargo >= before, "{profile:?}: the load stays");
    }
}

/// Its node removed while it is on its way, hold empty: in the Armada II family it waits on its Mine order for
/// another node and keeps the last resource. Elsewhere the work ends.
#[test]
fn an_empty_freighter_whose_node_goes_keeps_the_last_resource() {
    for profile in A2_FAMILY.into_iter().chain([Profile::Sta1Classic, Profile::Native]) {
        let mut sim = game(latinum_content(profile));
        let node = spawn(&mut sim, "fx_latinum", NEUTRAL, v(3000, 0));
        let f = spawn(&mut sim, "fx_miner", HUMAN, v(0, 0));
        sim.economy.miners.insert(f, Miner { node, res: 1, cargo: Fixed::ZERO, unloaded: Fixed::ZERO, phase: Phase::ToNode });
        sim.step(&[Command { player: PlayerId::BENCH, seq: 1, kind: CommandKind::Edit(crate::command::Edit::Kill(node)) }]);
        for _ in 0..5 {
            sim.step(&[]);
        }
        let kept = sim.economy.miners.get(f).map(|m| (m.res, m.phase));
        assert_eq!(kept, profile.is_armada2().then_some((1, Phase::ToNode)), "{profile:?}");
    }
}

/// An empty freighter keeps its node across a move in the Armada II family (the engine's node
/// field is cleared only by a Mine without a target, a Mine turned attack and a stop; read from
/// the executables, static): a script's later Mine on an object that is no node sends it back to
/// that node, not to the nearest one. A stop clears it. Armada I and Native drop the record.
#[test]
fn an_empty_freighter_keeps_its_node_across_a_move_until_a_stop() {
    for profile in A2_FAMILY.into_iter().chain([Profile::Sta1Classic, Profile::Native]) {
        let mut sim = game(content(profile, |_| {}));
        let far = spawn(&mut sim, "fx_moon", NEUTRAL, v(600, 0));
        let near = spawn(&mut sim, "fx_moon", NEUTRAL, v(2600, 300));
        let other = spawn(&mut sim, "fx_miner", HUMAN, v(-300, 0));
        let f = spawn(&mut sim, "fx_miner", HUMAN, v(2500, 0));
        mine(&mut sim, HUMAN, f, far);
        let a2 = profile.is_armada2();
        sim.step(&[Command { player: HUMAN, seq: 2, kind: CommandKind::Order(Order::Move { units: vec![f], to: v(2400, 200), queue: false, mode: None }) }]);
        for _ in 0..3 {
            sim.step(&[]);
        }
        let kept = sim.economy.miners.get(f).map(|m| (m.node, m.phase));
        assert_eq!(kept, a2.then_some((far, Phase::Idle)), "{profile:?}");
        assert!(!sim.economy.is_mining(f), "{profile:?}");
        if a2 {
            let order = Order::Mine { units: vec![f], node: other };
            sim.step(&[Command { player: HUMAN, seq: 3, kind: CommandKind::ScriptOrder(order) }]);
            sim.step(&[]);
            assert_eq!(sim.economy.miners.get(f).map(|m| m.node), Some(far), "{profile:?}: not {near:?}");
            // Moved again, then stopped: the stop clears the node.
            sim.step(&[Command { player: HUMAN, seq: 4, kind: CommandKind::Order(Order::Move { units: vec![f], to: v(2400, 200), queue: false, mode: None }) }]);
            sim.step(&[Command { player: HUMAN, seq: 5, kind: CommandKind::Order(Order::Stop { units: vec![f] }) }]);
            sim.step(&[]);
            assert_eq!(sim.economy.miners.get(f).map(|m| m.node).filter(|&n| n != EntityId::NONE), None, "{profile:?}");
        }
    }
}

/// A kept node goes when the node goes: the idle record keeps nothing of it.
#[test]
fn a_kept_node_goes_with_the_node() {
    let mut sim = game(content(Profile::Sta2Classic, |_| {}));
    let moon = spawn(&mut sim, "fx_moon", NEUTRAL, v(600, 0));
    let f = spawn(&mut sim, "fx_miner", HUMAN, v(2500, 0));
    mine(&mut sim, HUMAN, f, moon);
    sim.step(&[Command { player: HUMAN, seq: 2, kind: CommandKind::Order(Order::Move { units: vec![f], to: v(2400, 200), queue: false, mode: None }) }]);
    assert_eq!(sim.economy.miners.get(f).map(|m| m.node), Some(moon));
    sim.units.remove(moon);
    sim.step(&[]);
    assert_eq!(sim.economy.miners.get(f).map(|m| m.node).filter(|&n| n != EntityId::NONE), None);
}

/// A Mine order on an own craft, given to a freighter whose class names a weapon for ships: the
/// Armada II family turns it into an attack whatever the target's owner and clears the node, so
/// the freighter stops mining even where its weapon will not fire (read from the executables,
/// static). Armada I and Native keep STA64's rule: only an enemy is attacked, and the order on an
/// own craft is refused, so the freighter mines on.
#[test]
fn a_mine_order_on_an_own_craft_ends_the_work_of_a_freighter_with_a_weapon_for_ships() {
    let armed = sta_content::fake::db().units().find(|u| u.odf == "fx_frigate").unwrap().hardpoints.clone();
    for profile in A2_FAMILY.into_iter().chain([Profile::Sta1Classic, Profile::Native]) {
        let mut sim = game(content(profile, |u| {
            if u.odf == "fx_miner" {
                u.hardpoints = armed.clone();
                u.weapon_for_ships = Some("fx_beam".to_owned());
            }
        }));
        let moon = spawn(&mut sim, "fx_moon", NEUTRAL, v(600, 0));
        let own = spawn(&mut sim, "fx_frigate", HUMAN, v(-300, 0));
        let f = spawn(&mut sim, "fx_miner", HUMAN, v(500, 0));
        mine(&mut sim, HUMAN, f, moon);
        assert!(sim.economy.is_mining(f), "{profile:?}");
        mine(&mut sim, HUMAN, f, own);
        sim.step(&[]);
        let a2 = profile.is_armada2();
        assert_eq!(sim.economy.is_mining(f), !a2, "{profile:?}");
        let node = sim.economy.miners.get(f).map(|m| m.node).filter(|&n| n != EntityId::NONE);
        assert_eq!(node, (!a2).then_some(moon), "{profile:?}");
        // The Armada II family keeps the own craft as its target (closing in), but its hardpoint
        // weapon's masks refuse to fire at it.
        assert_eq!(sim.weapons.attack_of(f), a2.then_some(own), "{profile:?}");
        let hull = sim.unit(own).unwrap().hull[0];
        for _ in 0..60 {
            sim.step(&[]);
        }
        assert_eq!(sim.unit(own).unwrap().hull[0], hull, "{profile:?}: no fire at an own craft");
    }
}

/// A script's Mine order whose target is the freighter itself (Roots `giveOrder(Order.Mine, n)`).
/// The engine's Mine case treats it as any other live object that is no node: a freighter whose
/// class names a weapon for ships turns it into an attack on itself, which its weapon refuses
/// (own team), and its node is cleared; any other freighter keeps its node and mines on. A craft
/// that is no freighter is left alone (read from the executable, static).
#[test]
fn a_scripts_mine_order_on_the_freighter_itself_follows_the_other_object_rule() {
    let armed = sta_content::fake::db().units().find(|u| u.odf == "fx_frigate").unwrap().hardpoints.clone();
    for (profile, with_weapon) in A2_FAMILY.into_iter().flat_map(|p| [(p, true), (p, false)]) {
        let mut sim = game(content(profile, |u| {
            if with_weapon && u.odf == "fx_miner" {
                u.hardpoints = armed.clone();
                u.weapon_for_ships = Some("fx_beam".to_owned());
            }
        }));
        let moon = spawn(&mut sim, "fx_moon", NEUTRAL, v(600, 0));
        let f = spawn(&mut sim, "fx_miner", HUMAN, v(500, 0));
        mine(&mut sim, HUMAN, f, moon);
        assert!(sim.economy.is_mining(f), "{profile:?}");
        let (hull, pos) = (sim.unit(f).unwrap().hull[0], sim.unit(f).unwrap().pos);
        let order = Order::Mine { units: vec![f], node: f };
        sim.step(&[Command { player: HUMAN, seq: 2, kind: CommandKind::ScriptOrder(order) }]);
        for _ in 0..60 {
            sim.step(&[]);
        }
        let node = sim.economy.miners.get(f).map(|m| m.node).filter(|&n| n != EntityId::NONE);
        if with_weapon {
            assert!(!sim.economy.is_mining(f), "{profile:?}: the work ends");
            assert_eq!(node, None, "{profile:?}: the node is cleared");
            // The engine keeps itself as the attack target at range zero: it neither moves nor fires.
            assert_eq!(sim.unit(f).unwrap().pos, pos, "{profile:?}: holds");
            assert_eq!(sim.unit(f).unwrap().hull[0], hull, "{profile:?}: never fires at itself");
        } else {
            assert_eq!(node, Some(moon), "{profile:?}: the node is kept");
            assert!(sim.economy.is_mining(f), "{profile:?}: mines on");
        }
    }
}

/// An idle empty record whose node is gone: Armada I and Native drop it, as before (the node and
/// the carried resource are kept only in the Armada II family).
#[test]
fn an_idle_record_whose_node_is_gone_goes_outside_the_armada_two_family() {
    for profile in [Profile::Sta1Classic, Profile::Native] {
        let mut sim = game(latinum_content(profile));
        let moon = spawn(&mut sim, "fx_moon", NEUTRAL, v(600, 0));
        let f = spawn(&mut sim, "fx_miner", HUMAN, v(2000, 0));
        sim.economy.miners.insert(f, Miner { node: moon, res: 1, cargo: Fixed::ZERO, unloaded: Fixed::ZERO, phase: Phase::Idle });
        sim.units.remove(moon);
        sim.step(&[]);
        assert_eq!(sim.economy.miners.get(f), None, "{profile:?}");
    }
}

fn armed_freighters(profile: Profile) -> Sim {
    let armed = sta_content::fake::db().units().find(|u| u.odf == "fx_frigate").unwrap().hardpoints.clone();
    game(content(profile, |u| {
        if u.odf == "fx_miner" {
            u.hardpoints = armed.clone();
            u.weapon_for_ships = Some("fx_beam".to_owned());
        }
    }))
}

/// An armed empty freighter keeps its node across an attack order (Armada II family), and a Mine
/// order on an own craft then replaces that attack with one on the own craft, as the engine's new
/// attack command replaces the old one, while its weapon does not fire at the own craft (read from the executables,
/// static).
#[test]
fn an_attack_keeps_the_node_and_a_refused_conversion_ends_the_attack() {
    for profile in A2_FAMILY {
        let mut sim = armed_freighters(profile);
        let moon = spawn(&mut sim, "fx_moon", NEUTRAL, v(600, 0));
        let own = spawn(&mut sim, "fx_frigate", HUMAN, v(-300, 0));
        let enemy = spawn(&mut sim, "fx_frigate", AI, v(900, 0));
        let f = spawn(&mut sim, "fx_miner", HUMAN, v(500, 0));
        mine(&mut sim, HUMAN, f, moon);
        sim.step(&[Command { player: HUMAN, seq: 2, kind: CommandKind::Order(Order::Attack { units: vec![f], target: enemy }) }]);
        assert_eq!(sim.weapons.attack_of(f), Some(enemy), "{profile:?}");
        assert_eq!(sim.economy.miners.get(f).map(|m| m.node), Some(moon), "{profile:?}: kept across the attack");
        mine(&mut sim, HUMAN, f, own);
        assert_eq!(sim.weapons.attack_of(f), Some(own), "{profile:?}: the conversion replaces the attack");
        assert!(!sim.economy.is_mining(f), "{profile:?}");
    }
}

/// An idle empty record with a live node: Armada I and Native drop it, as before (only the
/// Armada II family keeps a node on an idle record).
#[test]
fn an_idle_record_with_a_live_node_goes_outside_the_armada_two_family() {
    for profile in [Profile::Sta1Classic, Profile::Native] {
        let mut sim = game(latinum_content(profile));
        let moon = spawn(&mut sim, "fx_moon", NEUTRAL, v(600, 0));
        let f = spawn(&mut sim, "fx_miner", HUMAN, v(2000, 0));
        sim.economy.miners.insert(f, Miner { node: moon, res: 1, cargo: Fixed::ZERO, unloaded: Fixed::ZERO, phase: Phase::Idle });
        sim.step(&[]);
        assert_eq!(sim.economy.miners.get(f), None, "{profile:?}");
    }
}

/// A Mine order turned attack with a weapon on a hardpoint, aimed at a neutral craft: the Armada
/// II family attacks it, as the engine's generic fire test passes a target that is neither ally
/// nor enemy (read from the executables, static). Armada I and Native keep the earlier rule: no
/// attack, and the freighter mines on.
#[test]
fn a_freighter_with_a_hardpoint_weapon_for_ships_attacks_a_neutral_craft() {
    for profile in A2_FAMILY.into_iter().chain([Profile::Sta1Classic, Profile::Native]) {
        let mut sim = armed_freighters(profile);
        let moon = spawn(&mut sim, "fx_moon", NEUTRAL, v(600, 0));
        let neutral = spawn(&mut sim, "fx_frigate", NEUTRAL, v(900, 0));
        let f = spawn(&mut sim, "fx_miner", HUMAN, v(500, 0));
        mine(&mut sim, HUMAN, f, moon);
        mine(&mut sim, HUMAN, f, neutral);
        let a2 = profile.is_armada2();
        assert_eq!(sim.weapons.attack_of(f), a2.then_some(neutral), "{profile:?}");
        assert_eq!(sim.economy.ship_attack(f), a2.then_some(neutral), "{profile:?}");
        assert_eq!(sim.economy.is_mining(f), !a2, "{profile:?}");
    }
}

/// A Mine order turned attack on an own station (a yard: no transfer station, which the order
/// would only remember): a station is a craft to the engine, so the
/// freighter keeps it as its target, closes on it and never fires (the hardpoint weapon's masks
/// refuse an own unit). A planet without resources is no craft: the engine drops it at once and
/// the freighter waits where it is (read from the executables, static).
#[test]
fn an_own_station_is_kept_without_fire_and_a_planet_is_dropped_at_once() {
    for profile in A2_FAMILY {
        let mut sim = armed_freighters(profile);
        let moon = spawn(&mut sim, "fx_moon", NEUTRAL, v(600, 0));
        let station = spawn(&mut sim, "fx_yard", HUMAN, v(3000, 0));
        let f = spawn(&mut sim, "fx_miner", HUMAN, v(500, 0));
        mine(&mut sim, HUMAN, f, moon);
        mine(&mut sim, HUMAN, f, station);
        assert_eq!(sim.economy.ship_attack(f), Some(station), "{profile:?}");
        let hull = sim.unit(station).unwrap().hull[0];
        let start = sim.unit(f).unwrap().pos.x;
        for _ in 0..300 {
            sim.step(&[]);
        }
        assert!(sim.unit(f).unwrap().pos.x > start, "{profile:?}: closes on the station");
        assert_eq!(sim.unit(station).unwrap().hull[0], hull, "{profile:?}: never fires");
        assert_eq!(sim.economy.ship_attack(f), Some(station), "{profile:?}");
        let back = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
        assert_eq!((back.economy.ship_attack(f), back.digest()), (Some(station), sim.digest()), "{profile:?}: saved");
        // A stop ends it.
        sim.step(&[Command { player: HUMAN, seq: 9, kind: CommandKind::Order(Order::Stop { units: vec![f] }) }]);
        assert_eq!(sim.economy.ship_attack(f), None, "{profile:?}");
    }
}

/// While its Mine attack is on an own station, which its weapon refuses, a freighter fires at no other enemy in reach
/// either, in Roots too, whose combat craft do so on their way (the freighter's controller fires no regular weapon by
/// itself; read from the executable, static).
#[test]
fn a_freighter_on_its_mine_attack_leaves_other_enemies_alone() {
    for profile in A2_FAMILY {
        let mut sim = armed_freighters(profile);
        let moon = spawn(&mut sim, "fx_moon", NEUTRAL, v(600, 0));
        let station = spawn(&mut sim, "fx_yard", HUMAN, v(700, 0));
        let f = spawn(&mut sim, "fx_miner", HUMAN, v(500, 0));
        let enemy = spawn(&mut sim, "fx_frigate", AI, v(560, 60));
        let e = sim.units.get_mut(enemy).unwrap();
        e.flags = e.flags.with(crate::view::UnitFlags::WEAPONS_OFF, true);
        mine(&mut sim, HUMAN, f, moon);
        mine(&mut sim, HUMAN, f, station);
        assert_eq!(sim.economy.ship_attack(f), Some(station), "{profile:?}");
        for _ in 0..150 {
            let events = sim.step(&[]).events;
            let shot = events.iter().any(|e| matches!(e, crate::event::SimEvent::Fired { shooter, target: crate::command::Target::Entity(t), .. } if *shooter == f && *t == enemy));
            assert!(!shot, "{profile:?}");
        }
        assert_eq!(sim.economy.ship_attack(f), Some(station), "{profile:?}");
    }
}

/// A freighter whose `weaponIndexForShips` names a weapon STA64 has no mount for: the engine's
/// weapon list holds every weapon the class names, so it takes the order as an attack all the
/// same (the index is not checked against the list; read from the executable, static). In the
/// Armada II family the freighter stops mining, closes on a craft target and never fires.
/// Armada I and Native: the order does nothing for it, and it mines on.
#[test]
fn a_freighter_whose_weapon_for_ships_is_not_mounted_stops_mining_and_closes_in() {
    for profile in A2_FAMILY.into_iter().chain([Profile::Sta1Classic, Profile::Native]) {
        let mut sim = game(content(profile, |u| {
            if u.odf == "fx_miner" {
                u.weapon_for_ships = Some("fx_beam".to_owned());
            }
        }));
        let moon = spawn(&mut sim, "fx_moon", NEUTRAL, v(600, 0));
        let enemy = spawn(&mut sim, "fx_frigate", AI, v(4000, 0));
        let f = spawn(&mut sim, "fx_miner", HUMAN, v(500, 0));
        mine(&mut sim, HUMAN, f, moon);
        mine(&mut sim, HUMAN, f, enemy);
        let a2 = profile.is_armada2();
        assert_eq!(sim.economy.is_mining(f), !a2, "{profile:?}");
        assert_eq!(sim.economy.ship_attack(f), a2.then_some(enemy), "{profile:?}");
        if a2 {
            sim.step(&[]);
            assert_eq!(sim.unit(f).unwrap().target.map(|t| t.x), Some(sim.unit(enemy).unwrap().pos.x), "{profile:?}");
            // It aims itself: move-goal displacement leaves its approach alone.
            assert!(!sim.on_plain_move(sim.unit(f).unwrap()), "{profile:?}");
            // A cloaked target is approached by where it is.
            let e = sim.units.get_mut(enemy).unwrap();
            e.flags = e.flags.with(crate::view::UnitFlags::CLOAKED, true);
            sim.units.get_mut(enemy).unwrap().pos.x = Fixed::from_int(4200);
            sim.step(&[]);
            assert_eq!(sim.economy.ship_attack(f), Some(enemy), "{profile:?}");
            assert_eq!(sim.unit(f).unwrap().target.map(|t| t.x), Some(Fixed::from_int(4200)), "{profile:?}");
        }
    }
}

/// An empty freighter keeps its node across a scripted order (a patrol) in the Armada II family,
/// as across a move (the engine clears the node only on a stop, a Mine without a target and a
/// Mine turned attack; read from the executables, static). Armada I and Native drop it.
#[test]
fn an_empty_freighter_keeps_its_node_across_a_scripted_patrol() {
    for profile in A2_FAMILY.into_iter().chain([Profile::Sta1Classic, Profile::Native]) {
        let mut sim = game(content(profile, |_| {}));
        let moon = spawn(&mut sim, "fx_moon", NEUTRAL, v(600, 0));
        let f = spawn(&mut sim, "fx_miner", HUMAN, v(2500, 0));
        mine(&mut sim, HUMAN, f, moon);
        let patrol = Order::Patrol { units: vec![f], points: vec![v(2400, 200), v(2600, 400)] };
        sim.step(&[Command { player: HUMAN, seq: 2, kind: CommandKind::ScriptOrder(patrol) }]);
        sim.step(&[]);
        let kept = sim.economy.miners.get(f).map(|m| (m.node, m.phase));
        assert_eq!(kept, profile.is_armada2().then_some((moon, Phase::Idle)), "{profile:?}");
        assert!(!sim.economy.is_mining(f), "{profile:?}");
    }
}

/// A converted attack's row goes with its target or its freighter when either is removed, so a
/// snapshot taken after that loads (no row names a unit that is gone).
#[test]
fn a_converted_attack_goes_with_a_removed_target_and_the_snapshot_loads() {
    let mut sim = armed_freighters(Profile::Sta2Classic);
    let yard = spawn(&mut sim, "fx_yard", HUMAN, v(3000, 0));
    let f = spawn(&mut sim, "fx_miner", HUMAN, v(500, 0));
    let g = spawn(&mut sim, "fx_miner", HUMAN, v(400, 0));
    mine(&mut sim, HUMAN, f, yard);
    mine(&mut sim, HUMAN, g, f);
    assert_eq!((sim.economy.ship_attack(f), sim.economy.ship_attack(g)), (Some(yard), Some(f)));
    assert!(sim.despawn_removed(yard));
    assert_eq!(sim.economy.ship_attack(f), None);
    assert!(sim.despawn_removed(f));
    assert_eq!(sim.economy.ship_attack(g), None);
    assert!(Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).is_ok());
}

/// Every later Mine order ends a converted attack, one aimed at a transfer station too (which
/// only makes the freighter remember the station).
#[test]
fn a_mine_order_on_a_transfer_station_ends_a_converted_attack() {
    let mut sim = armed_freighters(Profile::Sta2Classic);
    let yard = spawn(&mut sim, "fx_yard", HUMAN, v(3000, 0));
    let station = spawn(&mut sim, "fx_station", HUMAN, v(-3000, 0));
    let f = spawn(&mut sim, "fx_miner", HUMAN, v(500, 0));
    mine(&mut sim, HUMAN, f, yard);
    assert_eq!(sim.economy.ship_attack(f), Some(yard));
    mine(&mut sim, HUMAN, f, station);
    assert_eq!(sim.economy.ship_attack(f), None);
}

/// A planet without resources is kept as the target of a weapon that takes planets
/// (`targetEnemyPlanets`), and dropped at once otherwise (read from the executables, static).
#[test]
fn a_planet_is_kept_only_by_a_weapon_that_takes_planets() {
    for takes in [false, true] {
        let base = sta_content::fake::db();
        let armed = base.units().find(|u| u.odf == "fx_frigate").unwrap().hardpoints.clone();
        let mut builder = sta_content::ContentDb::builder().profile(Profile::Sta2Classic).features(base.features().clone());
        for weapon in base.weapons() {
            let mut weapon = weapon.clone();
            if weapon.odf == "fx_beam" {
                weapon.base.targets.enemy_planets = Some(takes);
            }
            builder = builder.weapon(weapon);
        }
        for unit in base.units() {
            let mut unit = unit.clone();
            if unit.odf == "fx_miner" {
                unit.hardpoints = armed.clone();
                unit.weapon_for_ships = Some("fx_beam".to_owned());
            }
            builder = builder.unit(unit);
        }
        let mut rock = sta_content::UnitDef::new("fx_rock", "planet");
        rock.planet_role = Some(sta_content::PlanetRole::Background);
        rock.hull = Fixed::from_int(500);
        let mut sim = game(builder.unit(rock).build().unwrap());
        let planet = spawn(&mut sim, "fx_rock", NEUTRAL, v(3000, 0));
        let f = spawn(&mut sim, "fx_miner", HUMAN, v(500, 0));
        mine(&mut sim, HUMAN, f, planet);
        assert_eq!(sim.economy.ship_attack(f), takes.then_some(planet), "takes planets: {takes}");
    }
}
