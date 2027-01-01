//! #2028: how an Armada II family freighter picks its own resource node (`node_choice`).
//! Authored numbers and invented names only.

use super::tests::{spawn, v};
use super::*;
use crate::command::{Command, CommandKind, Edit, Order};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::world::NEUTRAL;
use crate::{Sim, WorldSource};
use sta_content::{MapDef, NodeIncome, Profile, UnitDef};
use sta_core::TeamId;
use std::sync::Arc;

pub(super) const HUMAN: PlayerId = PlayerId(0);
pub(super) const AI: PlayerId = PlayerId(1);

pub(super) fn n(v: i32) -> Fixed {
    Fixed::from_int(v)
}

fn v3(x: i32, y: i32, z: i32) -> Vec3 {
    Vec3 { x: n(x), y: n(y), z: n(z) }
}

/// The fake content under `profile`: nodes mine at the fake freighter's rate, the station takes
/// dilithium, plus a few invented node and freighter classes.
pub(super) fn content(profile: Profile, edit: impl Fn(&mut UnitDef)) -> sta_content::ContentDb {
    let base = sta_content::fake::db();
    let mut builder = sta_content::ContentDb::builder().profile(profile).features(base.features().clone());
    for weapon in base.weapons() {
        builder = builder.weapon(weapon.clone());
    }
    let rate = NodeIncome { mining_rate: Some(n(15)), ..NodeIncome::default() };
    for unit in base.units() {
        let mut unit = unit.clone();
        match unit.odf.as_str() {
            "fx_moon" => unit.node_income = Some(rate),
            "fx_station" => {
                if profile == Profile::Sta1Classic { unit.class.0 = "mining".into(); }
                unit.station_mining = Some(sta_content::StationMining { multiplier: None, can_handle: Some([true, false, false, false]) });
            }
            _ => {}
        }
        edit(&mut unit);
        builder = builder.unit(unit);
    }
    let node = |name: &str, income: NodeIncome| {
        let mut d = UnitDef::new(name, "planet");
        d.resource = Some(0);
        d.node_income = Some(income);
        d
    };
    let small = node("fx_small", NodeIncome { amounts: [Some(n(30)), None, None, None], ..rate });
    let mut latinum = node("fx_latinum", NodeIncome { amounts: [None, Some(n(500)), None, None], ..rate });
    latinum.resource = Some(1);
    let low = node("fx_low", NodeIncome { amounts: [Some(n(100)), None, None, None], trickle_amount: Some(n(100)), trickle_fraction: Some(Fixed::from_f64(0.5)), ..rate });
    let mut host = node("fx_host", rate);
    host.can_have_orbital_station = true;
    host.radius = n(50);
    let mut orbital = UnitDef::new("fx_orbital", "starbase");
    orbital.orbit_time = Some(n(60));
    orbital.hull = n(100);
    let mut other_race = base.units().find(|u| u.odf == "fx_miner").unwrap().clone();
    other_race.odf = "fx_miner_other_race".into();
    other_race.race = node_choice::ALWAYS_PREFERRED_RACE.into();
    edit(&mut other_race);
    builder.unit(small).unit(latinum).unit(low).unit(host).unit(orbital).unit(other_race).build().unwrap()
}

pub(super) fn game(content: sta_content::ContentDb) -> Sim {
    let seat = |id: u8, control| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control };
    Sim::from_setup(&GameSetup {
        seed: 5,
        map: Arc::new(MapDef::empty()),
        content: Arc::new(content),
        players: vec![seat(0, Control::Human), seat(1, Control::Ai("test".into()))],
        options: GameOptions::default(),
    })
}

/// Order `freighter` to mine without a node; whether the order was taken.
fn mine_anywhere(sim: &mut Sim, player: PlayerId, freighter: EntityId) -> bool {
    let order = Order::Mine { units: vec![freighter], node: EntityId::NONE };
    let out = sim.step(&[Command { player, seq: 1, kind: CommandKind::Order(order) }]);
    !out.events.iter().any(|e| matches!(e, SimEvent::Rejected { .. }))
}

/// `player` sends a resource plan asking `costs` (dilithium, latinum, metal); whether it was taken.
fn send_plan(sim: &mut Sim, player: PlayerId, costs: [i32; 3]) -> bool {
    let plan = crate::command::ResourcePlan { costs: costs.map(n), tendencies: [Fixed::ZERO; 3] };
    let out = sim.step(&[Command { player, seq: 7, kind: CommandKind::ResourcePlan(plan) }]);
    !out.events.iter().any(|e| matches!(e, SimEvent::Rejected { .. }))
}

/// A computer player's freighter looks first for the resource its team ranks highest: by its
/// shortage alone (no stock: dilithium, ranked first on a tie), then by the build plan the
/// computer player sends. A human team's freighter takes the nearest, and its seat may not send
/// a plan.
#[test]
fn a_computer_freighter_looks_first_for_the_resource_its_team_ranks_highest() {
    for profile in node_choice_tests_a2() {
        let mut sim = game(content(profile, |_| {}));
        let dilithium = spawn(&mut sim, "fx_moon", NEUTRAL, v(300, 0));
        let latinum = spawn(&mut sim, "fx_latinum", NEUTRAL, v(900, 0));
        for _ in 0..3 {
            sim.step(&[]);
        }
        let first = spawn(&mut sim, "fx_miner", AI, v(0, 0));
        assert!(mine_anywhere(&mut sim, AI, first));
        assert_eq!(node_of(&sim, first), Some(dilithium), "{profile:?}: no plan, equal shortages");
        assert!(send_plan(&mut sim, AI, [0, 400, 0]), "{profile:?}");
        let second = spawn(&mut sim, "fx_miner", AI, v(0, 0));
        assert!(mine_anywhere(&mut sim, AI, second));
        assert_eq!(node_of(&sim, second), Some(latinum), "{profile:?}: the plan asks for latinum");
        assert!(!send_plan(&mut sim, HUMAN, [0, 400, 0]), "{profile:?}: only a computer player's seat");
        // Beside the latinum node, which its team (no plan, equal shortages) would rank below
        // dilithium: a human team's freighter takes the nearest all the same.
        let human = spawn(&mut sim, "fx_miner", HUMAN, v(1000, 0));
        assert!(mine_anywhere(&mut sim, HUMAN, human));
        assert_eq!(node_of(&sim, human), Some(latinum), "{profile:?}: a human team's freighter takes the nearest");
    }
}

/// The team's stock changes the ranking at the next pick: with dilithium well above its target
/// and none of latinum, latinum is the one short.
#[test]
fn the_ranking_follows_the_teams_stock_at_the_pick() {
    let mut sim = game(content(Profile::Sta2Classic, |_| {}));
    let dilithium = spawn(&mut sim, "fx_moon", NEUTRAL, v(300, 0));
    let latinum = spawn(&mut sim, "fx_latinum", NEUTRAL, v(900, 0));
    let set = |sim: &mut Sim, slot: u8, amount: i32| {
        let edit = crate::command::Edit::Cargo(AI, slot, n(amount));
        sim.step(&[Command { player: PlayerId::SCRIPT, seq: 1, kind: CommandKind::Edit(edit) }]);
    };
    set(&mut sim, 0, 5000);
    set(&mut sim, 1, 0);
    let f = spawn(&mut sim, "fx_miner", AI, v(0, 0));
    assert!(mine_anywhere(&mut sim, AI, f));
    assert_eq!(node_of(&sim, f), Some(latinum));
    set(&mut sim, 1, 5000);
    set(&mut sim, 0, 0);
    let g = spawn(&mut sim, "fx_miner", AI, v(0, 0));
    assert!(mine_anywhere(&mut sim, AI, g));
    assert_eq!(node_of(&sim, g), Some(dilithium));
}

fn node_choice_tests_a2() -> [Profile; 4] {
    [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4]
}

fn node_of(sim: &Sim, freighter: EntityId) -> Option<EntityId> {
    sim.economy.miners.get(freighter).map(|m| m.node)
}

pub(super) fn loaded(sim: &mut Sim, freighter: EntityId, cargo: i32) {
    sim.economy.miners.insert(freighter, Miner { node: EntityId::NONE, res: 0, cargo: n(cargo), unloaded: Fixed::ZERO, phase: Phase::Idle });
}

#[test]
fn a_freighter_told_to_mine_anywhere_unloads_first_then_picks_the_node_nearest_the_station() {
    let mut sim = game(content(Profile::Sta2Classic, |_| {}));
    spawn(&mut sim, "fx_station", HUMAN, v(0, 0));
    let near_station = spawn(&mut sim, "fx_moon", NEUTRAL, v(400, 0));
    let near_freighter = spawn(&mut sim, "fx_moon", NEUTRAL, v(2900, 0));
    let f = spawn(&mut sim, "fx_miner", HUMAN, v(2600, 0));
    loaded(&mut sim, f, 50);
    assert!(mine_anywhere(&mut sim, HUMAN, f));
    let mut picked = None;
    for _ in 0..6000 {
        sim.step(&[]);
        if let Some(node) = node_of(&sim, f).filter(|&node| node != EntityId::NONE) {
            picked = Some(node);
            break;
        }
    }
    assert_eq!(picked, Some(near_station), "not the node beside it ({near_freighter:?})");
    assert_eq!(sim.economy.stock_amount(HUMAN, 0), n(50), "the cargo was unloaded before the pick");
}

/// A station of its own that takes no dilithium (`<slot>TransferRate` absent): not a drop-off.
fn no_dilithium_drop_off(unit: &mut UnitDef) {
    if unit.odf == "fx_station" {
        unit.freight_transfer = Some([Fixed::ZERO, n(10), Fixed::ZERO, Fixed::ZERO]);
    }
}

/// Run until the freighter has a node; the node it picked.
fn first_pick(sim: &mut Sim, f: EntityId) -> Option<EntityId> {
    for _ in 0..6000 {
        sim.step(&[]);
        if let Some(node) = node_of(sim, f).filter(|&node| node != EntityId::NONE) {
            return Some(node);
        }
    }
    None
}

#[test]
fn with_no_station_for_its_cargo_a_loaded_freighter_keeps_it_and_picks_a_node() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4] {
        let mut sim = game(content(profile, no_dilithium_drop_off));
        spawn(&mut sim, "fx_station", HUMAN, v(0, 0));
        let beside = spawn(&mut sim, "fx_moon", NEUTRAL, v(2900, 0));
        let f = spawn(&mut sim, "fx_miner", HUMAN, v(2600, 0));
        loaded(&mut sim, f, 50);
        assert!(mine_anywhere(&mut sim, HUMAN, f), "{profile:?}");
        assert_eq!(first_pick(&mut sim, f), Some(beside), "{profile:?}: it mines on");
        assert_eq!(sim.economy.cargo(f), Some(n(50)), "{profile:?}: the load is kept");
        assert_eq!(sim.economy.stock_amount(HUMAN, 0), Fixed::ZERO, "{profile:?}: nothing banked");
    }
}

#[test]
fn a_roots_freighter_told_to_mine_anywhere_picks_from_where_it_stands_without_unloading() {
    let mut sim = game(content(Profile::Fo4, |_| {}));
    spawn(&mut sim, "fx_station", HUMAN, v(0, 0));
    let near_station = spawn(&mut sim, "fx_moon", NEUTRAL, v(400, 0));
    let beside = spawn(&mut sim, "fx_moon", NEUTRAL, v(2900, 0));
    let f = spawn(&mut sim, "fx_miner", HUMAN, v(2600, 0));
    loaded(&mut sim, f, 50);
    assert!(mine_anywhere(&mut sim, HUMAN, f));
    assert_eq!(first_pick(&mut sim, f), Some(beside), "not the node by the station ({near_station:?})");
    assert_eq!(sim.economy.stock_amount(HUMAN, 0), Fixed::ZERO, "no unload trip before the pick");
}

#[test]
fn with_no_node_to_pick_the_cargo_is_unloaded_and_the_freighter_waits() {
    let mut sim = game(content(Profile::Sta2Classic, |_| {}));
    spawn(&mut sim, "fx_station", HUMAN, v(0, 0));
    let f = spawn(&mut sim, "fx_miner", HUMAN, v(300, 0));
    loaded(&mut sim, f, 50);
    assert!(mine_anywhere(&mut sim, HUMAN, f), "the order is taken");
    for _ in 0..3000 {
        sim.step(&[]);
    }
    assert_eq!(sim.economy.stock_amount(HUMAN, 0), n(50));
    let m = *sim.economy.miners.get(f).expect("the order stays");
    assert_eq!((m.node, m.cargo, m.phase), (EntityId::NONE, Fixed::ZERO, Phase::ToNode));
    // Back at the station it unloaded at, with a node to mine at last.
    let moon = spawn(&mut sim, "fx_moon", NEUTRAL, v(300, 0));
    sim.step(&[]);
    sim.step(&[]);
    assert_eq!(node_of(&sim, f), Some(moon));
}

#[test]
fn a_freighter_whose_named_node_runs_dry_picks_the_next_on_its_own() {
    let mut sim = game(content(Profile::Sta2Classic, |_| {}));
    spawn(&mut sim, "fx_station", HUMAN, v(0, 0));
    let dry = spawn(&mut sim, "fx_small", NEUTRAL, v(200, 0));
    let next = spawn(&mut sim, "fx_moon", NEUTRAL, v(900, 0));
    let f = spawn(&mut sim, "fx_miner", HUMAN, v(100, 0));
    assert!(super::tests::mine(&mut sim, HUMAN.0, f, dry));
    let mut moved = false;
    for _ in 0..6000 {
        sim.step(&[]);
        if node_of(&sim, f) == Some(next) {
            moved = true;
            break;
        }
    }
    assert!(moved, "still on {:?}", node_of(&sim, f));
    // The node gives what it carries: the load stays aboard and goes home only when full.
    let m = *sim.economy.miners.get(f).unwrap();
    assert_eq!((m.res, m.cargo, m.phase), (0, n(30), Phase::ToNode), "the load is kept");
    assert_eq!(sim.economy.stock_amount(HUMAN, 0), Fixed::ZERO, "no trip home first");
}

/// A freighter mines its named node dry with 30 dilithium aboard; the only node left gives
/// latinum. Returns the sim, the freighter and the latinum node.
fn dry_beside_latinum(profile: Profile) -> (Sim, EntityId, EntityId) {
    let mut sim = game(content(profile, |_| {}));
    spawn(&mut sim, "fx_station", HUMAN, v(0, 0));
    let dry = spawn(&mut sim, "fx_small", NEUTRAL, v(200, 0));
    let latinum = spawn(&mut sim, "fx_latinum", NEUTRAL, v(900, 0));
    let f = spawn(&mut sim, "fx_miner", HUMAN, v(100, 0));
    assert!(super::tests::mine(&mut sim, HUMAN.0, f, dry), "{profile:?}");
    (sim, f, latinum)
}

/// The hold holds one resource: a freighter whose node runs dry with cargo aboard, picking a node
/// of another resource, empties its hold there and mines on, as every Armada II family engine does.
#[test]
fn a_freighter_whose_node_runs_dry_drops_its_cargo_for_a_node_of_another_resource() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let (mut sim, f, latinum) = dry_beside_latinum(profile);
        let mut picked = false;
        for _ in 0..6000 {
            sim.step(&[]);
            if node_of(&sim, f) == Some(latinum) {
                picked = true;
                break;
            }
        }
        assert!(picked, "{profile:?}: still on {:?}", node_of(&sim, f));
        let m = *sim.economy.miners.get(f).unwrap();
        assert_eq!((m.res, m.cargo), (1, Fixed::ZERO), "{profile:?}: hold emptied, latinum now");
        assert_eq!(m.phase, Phase::ToNode, "{profile:?}: it heads for the node, not a station");
        for _ in 0..3000 {
            sim.step(&[]);
        }
        assert_eq!(sim.economy.stock_amount(HUMAN, 0), Fixed::ZERO, "{profile:?}: the dilithium never banked");
    }
}

/// Armada I (not measured) and Native keep STA64's own rule: the cargo goes home.
#[test]
fn outside_the_armada_ii_family_a_dry_node_still_sends_the_cargo_home() {
    for profile in [Profile::Sta1Classic, Profile::Native] {
        let (mut sim, _, _) = dry_beside_latinum(profile);
        for _ in 0..6000 {
            sim.step(&[]);
        }
        assert_eq!(sim.economy.stock_amount(HUMAN, 0), n(30), "{profile:?}: the dilithium banked");
    }
}

#[test]
fn distance_is_three_dimensional_and_a_tie_keeps_the_first_node() {
    let mut sim = game(content(Profile::Sta2Classic, |_| {}));
    spawn(&mut sim, "fx_station", HUMAN, v(0, 0));
    let _above = spawn(&mut sim, "fx_moon", NEUTRAL, v3(300, 1000, 0));
    let level = spawn(&mut sim, "fx_moon", NEUTRAL, v(600, 0));
    let f = spawn(&mut sim, "fx_miner", HUMAN, v(0, 0));
    assert!(mine_anywhere(&mut sim, HUMAN, f));
    assert_eq!(node_of(&sim, f), Some(level));

    let mut sim = game(content(Profile::Sta2Classic, |_| {}));
    spawn(&mut sim, "fx_station", HUMAN, v(0, 0));
    let first = spawn(&mut sim, "fx_moon", NEUTRAL, v(500, 0));
    let _second = spawn(&mut sim, "fx_moon", NEUTRAL, v(-500, 0));
    let f = spawn(&mut sim, "fx_miner", HUMAN, v(0, 0));
    assert!(mine_anywhere(&mut sim, HUMAN, f));
    assert_eq!(node_of(&sim, f), Some(first));
}

#[test]
fn a_node_with_an_orbital_mining_station_is_skipped() {
    let mut sim = game(content(Profile::Sta2Classic, |_| {}));
    spawn(&mut sim, "fx_station", HUMAN, v(0, 0));
    let host = spawn(&mut sim, "fx_host", NEUTRAL, v(300, 0));
    let free = spawn(&mut sim, "fx_moon", NEUTRAL, v(700, 0));
    let db = Arc::clone(sim.content.as_ref().unwrap());
    let (planets, _) = crate::production::orbit::from_entities(&db, &sim.units);
    let planet = planets.iter().find(|p| p.id == host).unwrap();
    let slot = crate::production::orbit::slot(planet, v(300, 500));
    spawn(&mut sim, "fx_orbital", HUMAN, slot.at);
    let f = spawn(&mut sim, "fx_miner", HUMAN, v(0, 0));
    assert!(mine_anywhere(&mut sim, HUMAN, f));
    assert_eq!(node_of(&sim, f), Some(free));
}

/// A node nearer the freighter that its team never saw, one farther that its station sees, and a
/// unit of the higher-numbered seat beside the near one.
fn unseen_setup(profile: Profile) -> (Sim, EntityId, EntityId, EntityId) {
    let mut sim = game(content(profile, |_| {}));
    spawn(&mut sim, "fx_station", HUMAN, v(3000, 0));
    let unseen = spawn(&mut sim, "fx_moon", NEUTRAL, v(-700, 0));
    let seen = spawn(&mut sim, "fx_moon", NEUTRAL, v(1700, 0));
    spawn(&mut sim, "fx_miner", AI, v(-700, 100));
    let f = spawn(&mut sim, "fx_miner", HUMAN, v(0, 0));
    (sim, f, unseen, seen)
}

#[test]
fn a_human_freighter_skips_a_node_its_team_has_not_seen() {
    let (mut sim, f, _, seen) = unseen_setup(Profile::Sta2Classic);
    assert!(mine_anywhere(&mut sim, HUMAN, f));
    assert_eq!(node_of(&sim, f), Some(seen), "a higher seat's sight does not count in stock Armada II");
}

/// Nor does an ally's sight (read from the executable, static).
#[test]
fn a_human_freighter_skips_a_node_only_an_ally_has_seen() {
    let (mut sim, f, _, seen) = unseen_setup(Profile::Sta2Classic);
    assert!(sim.set_relation(HUMAN, AI, crate::view::Relation::Ally) && sim.set_relation(AI, HUMAN, crate::view::Relation::Ally));
    assert!(mine_anywhere(&mut sim, HUMAN, f));
    assert_eq!(node_of(&sim, f), Some(seen));
}

/// A match without fog and shroud, in the setup a game starts with: no seat has to find a node first.
#[test]
fn with_all_nodes_seen_a_human_freighter_takes_the_nearest_of_all() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        for all in [false, true] {
            let mut sim = game(content(profile, |_| {}));
            spawn(&mut sim, "fx_station", HUMAN, v(3000, 0));
            let unseen = spawn(&mut sim, "fx_moon", NEUTRAL, v(-700, 0));
            let seen = spawn(&mut sim, "fx_moon", NEUTRAL, v(1700, 0));
            let f = spawn(&mut sim, "fx_miner", HUMAN, v(0, 0));
            let options = crate::setup::GameOptions { all_nodes_seen: all, ..Default::default() };
            sim.match_switches = crate::match_switches::MatchSwitches::of(&options, sim.content.as_ref().unwrap());
            sim.step(&[]);
            assert!(mine_anywhere(&mut sim, HUMAN, f));
            assert_eq!(node_of(&sim, f), Some(if all { unseen } else { seen }), "{profile:?}");
            let db = sim.content.clone();
            let restored = Sim::from_snapshot(&sim.snapshot(), db).unwrap();
            assert_eq!(restored.match_switches, sim.match_switches);
        }
    }
}

#[test]
fn fleet_operations_also_counts_a_node_a_higher_seat_has_seen() {
    let (mut sim, f, unseen, _) = unseen_setup(Profile::Fo4);
    assert!(mine_anywhere(&mut sim, HUMAN, f));
    assert_eq!(node_of(&sim, f), Some(unseen));
}

/// An AI freighter at the origin, a near node with `others` freighters of either seat on it, and
/// a far one.
fn cap_setup(profile: Profile, size: Option<i64>, others: usize, derelict: bool) -> (Sim, EntityId, EntityId, EntityId) {
    let header = if profile.has_fo_hook() { "int cfgFREIGHTERS_PER_MOON = 5;\n" } else { "int cfgFREIGHTERS_PER_MOON = 2;\n" };
    let rules = sta_content::Rules::from_header(header).0;
    let mut sim = game(content(profile, |u| if u.odf == "fx_miner" { u.freighter_size = size; }).with_rules(rules));
    let near = spawn(&mut sim, "fx_moon", NEUTRAL, v(300, 0));
    let far = spawn(&mut sim, "fx_moon", NEUTRAL, v(800, 0));
    for i in 0..others {
        let owner = if i % 2 == 0 { HUMAN } else { AI };
        let other = spawn(&mut sim, "fx_miner", owner, v(-5000, 1000 * i as i32));
        sim.economy.miners.insert(other, Miner { node: near, res: 0, cargo: Fixed::ZERO, unloaded: Fixed::ZERO, phase: Phase::ToNode });
        if derelict && i == 0 {
            sim.subsystems.edit(other, |r| r.derelict = true);
        }
    }
    let f = spawn(&mut sim, "fx_miner", AI, v(0, 0));
    (sim, f, near, far)
}

#[test]
fn a_computer_freighter_skips_a_node_at_its_freighter_cap_of_any_team() {
    let (mut sim, f, _, far) = cap_setup(Profile::Sta2Classic, None, 2, false);
    assert!(mine_anywhere(&mut sim, AI, f));
    assert_eq!(node_of(&sim, f), Some(far));

    let (mut sim, f, near, _) = cap_setup(Profile::Sta2Classic, None, 1, false);
    assert!(mine_anywhere(&mut sim, AI, f));
    assert_eq!(node_of(&sim, f), Some(near), "one of two");

    let (mut sim, f, near, _) = cap_setup(Profile::Sta2Classic, None, 2, true);
    assert!(mine_anywhere(&mut sim, AI, f));
    assert_eq!(node_of(&sim, f), Some(near), "a derelict freighter does not count");
}

#[test]
fn fleet_operations_caps_the_summed_freighter_size() {
    let (mut sim, f, near, _) = cap_setup(Profile::Fo4, Some(2), 1, false);
    assert!(mine_anywhere(&mut sim, AI, f));
    assert_eq!(node_of(&sim, f), Some(near), "2 + 2 fit in 5");

    let (mut sim, f, _, far) = cap_setup(Profile::Fo4, Some(2), 2, false);
    assert!(mine_anywhere(&mut sim, AI, f));
    assert_eq!(node_of(&sim, f), Some(far), "2 + 4 do not");
}

#[test]
fn a_computer_freighter_passes_a_node_at_its_trickle_amount_for_one_within_reach() {
    let mut sim = game(content(Profile::Sta2Classic, |_| {}));
    spawn(&mut sim, "fx_station", HUMAN, v(0, 0));
    let low = spawn(&mut sim, "fx_low", NEUTRAL, v(300, 0));
    let full = spawn(&mut sim, "fx_moon", NEUTRAL, v(900, 0));
    let ai = spawn(&mut sim, "fx_miner", AI, v(0, 0));
    let human = spawn(&mut sim, "fx_miner", HUMAN, v(0, 0));
    assert!(mine_anywhere(&mut sim, AI, ai));
    assert!(mine_anywhere(&mut sim, HUMAN, human));
    assert_eq!(node_of(&sim, ai), Some(full));
    assert_eq!(node_of(&sim, human), Some(low), "a human team's freighter weighs no trickle");
}

#[test]
fn the_fallback_ranking_keeps_the_engines_quirk_and_one_race_ranks_every_node_first() {
    // The farther node comes first: the nearer low node replaces it, as the stored best carries
    // the penalty and the comparison does not.
    let mut sim = game(content(Profile::Sta2Classic, |_| {}));
    let full = spawn(&mut sim, "fx_moon", NEUTRAL, v(900, 0));
    let low = spawn(&mut sim, "fx_low", NEUTRAL, v(300, 0));
    let ai = spawn(&mut sim, "fx_miner", AI, v(0, 0));
    let other = spawn(&mut sim, "fx_miner_other_race", AI, v(0, 0));
    // The team ranks latinum first, which neither node holds: only the fallback ranks them.
    assert!(send_plan(&mut sim, AI, [0, 100, 0]));
    assert!(mine_anywhere(&mut sim, AI, ai));
    assert!(mine_anywhere(&mut sim, AI, other));
    assert_eq!(node_of(&sim, ai), Some(low));
    assert_eq!(node_of(&sim, other), Some(full), "the preferred set weighs the penalty");
}

/// An AI freighter at the origin, a near node beside a strong craft of the other seat, a far one.
fn threat_setup(profile: Profile, map: Option<sta_content::StrategicMap>, freighter_owner: PlayerId) -> (Sim, EntityId, EntityId, EntityId) {
    let db = content(profile, |u| if u.odf == "fx_cruiser" { u.attack_power = Some(n(10)); });
    let db = match map {
        Some(map) => db.with_strategic_map(map),
        None => db,
    };
    let mut sim = game(db);
    let enemy = if freighter_owner == AI { HUMAN } else { AI };
    spawn(&mut sim, "fx_station", freighter_owner, v(0, 0));
    let near = spawn(&mut sim, "fx_moon", NEUTRAL, v(300, 0));
    let far = spawn(&mut sim, "fx_moon", NEUTRAL, v(900, 0));
    spawn(&mut sim, "fx_cruiser", enemy, v(300, 200));
    let f = spawn(&mut sim, "fx_miner", freighter_owner, v(0, 0));
    (sim, f, near, far)
}

fn strategic_map() -> sta_content::StrategicMap {
    sta_content::StrategicMap { threat_map_resolution: Some(640), relaxation_coefficient: Some(Fixed::from_f64(0.75)), relaxation_cycles: Some(3), ..Default::default() }
}

#[test]
fn a_stock_computer_freighter_takes_a_farther_node_over_a_threatened_one() {
    let (mut sim, f, _, far) = threat_setup(Profile::Sta2Classic, Some(strategic_map()), AI);
    assert!(mine_anywhere(&mut sim, AI, f));
    assert_eq!(node_of(&sim, f), Some(far));
}

#[test]
fn threat_is_not_weighed_for_a_human_team_in_fleet_operations_or_without_a_threat_map() {
    let (mut sim, f, near, _) = threat_setup(Profile::Sta2Classic, Some(strategic_map()), HUMAN);
    assert!(mine_anywhere(&mut sim, HUMAN, f));
    assert_eq!(node_of(&sim, f), Some(near), "human team");

    let (mut sim, f, near, _) = threat_setup(Profile::Fo4, Some(strategic_map()), AI);
    assert!(mine_anywhere(&mut sim, AI, f));
    assert_eq!(node_of(&sim, f), Some(near), "Fleet Operations");

    let (mut sim, f, near, _) = threat_setup(Profile::Sta2Classic, None, AI);
    assert!(mine_anywhere(&mut sim, AI, f));
    assert_eq!(node_of(&sim, f), Some(near), "no threat map settings");
}

#[test]
fn the_threat_spreads_to_neighbouring_cells_and_fades_below_the_floor() {
    let mut map = ThreatMapProbe::new(100, Fixed::from_f64(0.5), 2);
    map.add((0, 0), n(400));
    map.relax();
    assert_eq!(map.at((0, 1)), n(200));
    assert_eq!(map.at((0, 2)), n(100));
    // 400 x 0.5 / 1.41 on the diagonal.
    assert_eq!(map.at((1, 1)), Fixed::from_int(200) / Fixed::from_f64(1.41));

    // One step out holds 40; the second cycle spreads 4 from it, written below the floor as 0.
    let mut map = ThreatMapProbe::new(100, Fixed::from_f64(0.1), 2);
    map.add((0, 0), n(400));
    map.relax();
    let one = map.at((0, 1));
    assert!(one > n(39) && one < n(41), "{one:?}");
    assert_eq!(map.at((0, 2)), Fixed::ZERO);
    assert_eq!(map.at((2, 2)), Fixed::ZERO);
}

/// A threat map without a sim, for the spread rule.
struct ThreatMapProbe(node_choice::ThreatMap, Fixed, i64);

impl ThreatMapProbe {
    fn new(resolution: i64, coefficient: Fixed, cycles: i64) -> Self {
        ThreatMapProbe(node_choice::ThreatMap::empty(resolution), coefficient, cycles)
    }
    fn add(&mut self, cell: (i64, i64), value: Fixed) {
        self.0.insert(cell, value);
    }
    fn relax(&mut self) {
        self.0.relax(self.1, self.2);
    }
    fn at(&self, cell: (i64, i64)) -> Fixed {
        self.0.cell_value(cell)
    }
}

#[test]
fn seen_nodes_survive_a_snapshot() {
    let mut sim = game(content(Profile::Sta2Classic, |_| {}));
    spawn(&mut sim, "fx_station", HUMAN, v(0, 0));
    let node = spawn(&mut sim, "fx_moon", NEUTRAL, v(300, 0));
    assert!(sim.economy.seen_rows().iter().any(|&(id, bits)| id == node && bits & 1 != 0));
    let restored = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
    assert_eq!(restored.economy.seen_rows(), sim.economy.seen_rows());
    assert_eq!(restored.digest(), sim.digest());
}

#[test]
fn seen_rows_with_no_bit_or_a_bit_outside_the_seats_are_refused() {
    let mut sim = game(content(Profile::Sta2Classic, |_| {}));
    let node = spawn(&mut sim, "fx_moon", NEUTRAL, v(300, 0));
    let players = [(HUMAN, TeamId(0)), (AI, TeamId(1))];
    assert!(sim.economy.restore_seen(vec![(node, 0b11)], &sim.units, &players).is_some());
    assert!(sim.economy.restore_seen(vec![(node, 0)], &sim.units, &players).is_none(), "no bit");
    assert!(sim.economy.restore_seen(vec![(node, 0b100)], &sim.units, &players).is_none(), "seat 2 is not in the setup");
}

/// A freighter of `owner` working the named node `low` at its trickle floor, beside another node
/// `other_at` away from it.
fn trickle_floor_setup(owner: PlayerId, other_at: i32) -> (Sim, EntityId, EntityId, EntityId) {
    let rules = sta_content::Rules::from_header("int cfgFREIGHTERS_PER_MOON = 10;\n").0;
    let mut sim = game(content(Profile::Sta2Classic, |_| {}).with_rules(rules));
    spawn(&mut sim, "fx_station", owner, v(-3000, 0));
    // The trickle node comes first: the fallback ranking keeps its first node only while no later
    // one comes nearer than its stored score.
    let low = spawn(&mut sim, "fx_low", NEUTRAL, v(-2600, 0));
    let other = spawn(&mut sim, "fx_moon", NEUTRAL, v(-2600 + other_at, 0));
    let f = spawn(&mut sim, "fx_miner", owner, v(-2700, 0));
    assert!(super::tests::mine(&mut sim, owner.0, f, low));
    (sim, f, low, other)
}

/// Whether `f` keeps `low` for `steps` steps, and what its owner gathered meanwhile (in the hold
/// and unloaded).
fn stays(sim: &mut Sim, f: EntityId, low: EntityId, steps: u32) -> (bool, Fixed) {
    let owner = sim.units.get(f).unwrap().owner;
    for _ in 0..steps {
        sim.step(&[]);
        if node_of(sim, f) != Some(low) {
            return (false, Fixed::ZERO);
        }
    }
    (true, sim.economy.miners.get(f).unwrap().cargo + sim.economy.stock_amount(owner, 0))
}

#[test]
fn a_human_freighter_at_a_trickle_floor_keeps_mining_it_at_the_trickle_rate() {
    let (mut sim, f, low, _) = trickle_floor_setup(HUMAN, 1500);
    let (kept, mined) = stays(&mut sim, f, low, 600);
    assert!(kept, "it re-picks the nearest node it has seen, the same one");
    assert!(mined > Fixed::ZERO, "it went on mining");
}

#[test]
fn a_computer_freighter_at_a_trickle_floor_leaves_only_for_a_node_within_the_trickle_penalty() {
    let (mut sim, f, low, _) = trickle_floor_setup(AI, 7000);
    let (kept, mined) = stays(&mut sim, f, low, 600);
    assert!(kept, "the other node lies beyond the penalty");
    assert!(mined > Fixed::ZERO, "it went on mining");

    let (mut sim, f, _, other) = trickle_floor_setup(AI, 1500);
    sim.step(&[]);
    assert_eq!(node_of(&sim, f), Some(other));
}

#[test]
fn freighters_at_a_trickle_floor_count_the_others_on_each_node_once_a_step() {
    let mut sim = game(content(Profile::Sta2Classic, |_| {}).with_strategic_map(strategic_map()));
    spawn(&mut sim, "fx_station", AI, v(0, 0));
    let low = spawn(&mut sim, "fx_low", NEUTRAL, v(300, 0));
    let units: Vec<EntityId> = (0..3).map(|k| spawn(&mut sim, "fx_miner", AI, v(250 + 20 * k, 0))).collect();
    sim.step(&[Command { player: AI, seq: 1, kind: CommandKind::Order(Order::Mine { units: units.clone(), node: low }) }]);
    for _ in 0..5 {
        node_choice::ON_NODE_BUILDS.with(|b| b.set(0));
        sim.step(&[]);
        assert!(units.iter().all(|&f| node_of(&sim, f) == Some(low)), "all three re-picked the floor node");
        assert_eq!(node_choice::ON_NODE_BUILDS.with(std::cell::Cell::get), 1);
    }
}

/// Roots, computer seat: a loaded freighter told to mine without a node picks from where it
/// stands, not from the station, and still passes a node at its freighter cap or trickle amount.
#[test]
fn a_loaded_roots_computer_freighter_picks_from_where_it_stands_within_cap_and_trickle() {
    // Cap: the near node holds two freighters of size two (2 + 4 > 5).
    let (mut sim, f, _, far) = cap_setup(Profile::Fo4, Some(2), 2, false);
    spawn(&mut sim, "fx_station", AI, v(6000, 0));
    let by_station = spawn(&mut sim, "fx_moon", NEUTRAL, v(6100, 0));
    loaded(&mut sim, f, 50);
    assert!(mine_anywhere(&mut sim, AI, f));
    assert_eq!(first_pick(&mut sim, f), Some(far), "capped node passed, not the one by the station ({by_station:?})");
    assert_eq!(sim.economy.stock_amount(AI, 0), Fixed::ZERO, "no unload trip before the pick");

    // Trickle: the near node at its trickle amount is passed for one within reach.
    let mut sim = game(content(Profile::Fo4, |_| {}));
    spawn(&mut sim, "fx_station", AI, v(6000, 0));
    let by_station = spawn(&mut sim, "fx_moon", NEUTRAL, v(6100, 0));
    spawn(&mut sim, "fx_low", NEUTRAL, v(300, 0));
    let full = spawn(&mut sim, "fx_moon", NEUTRAL, v(900, 0));
    let ai = spawn(&mut sim, "fx_miner", AI, v(0, 0));
    loaded(&mut sim, ai, 50);
    assert!(mine_anywhere(&mut sim, AI, ai));
    assert_eq!(first_pick(&mut sim, ai), Some(full), "trickle node passed, not the one by the station ({by_station:?})");
}

/// A freighter holds one resource: picking a node of another resource with no station to take
/// the old cargo empties the hold and switches to the node's resource (Armada II family alike).
#[test]
fn with_no_drop_off_a_pick_of_another_resource_drops_the_old_cargo() {
    for profile in [Profile::Sta2Classic, Profile::Fo4] {
        let mut sim = game(content(profile, |_| {}));
        let moon = spawn(&mut sim, "fx_moon", NEUTRAL, v(2900, 0));
        let f = spawn(&mut sim, "fx_miner", HUMAN, v(2600, 0));
        // Latinum aboard, no station of its team at all; the only node gives dilithium.
        sim.economy.miners.insert(f, Miner { node: EntityId::NONE, res: 1, cargo: n(50), unloaded: Fixed::ZERO, phase: Phase::Idle });
        assert!(mine_anywhere(&mut sim, HUMAN, f), "{profile:?}");
        assert_eq!(first_pick(&mut sim, f), Some(moon), "{profile:?}");
        let m = *sim.economy.miners.get(f).unwrap();
        assert_eq!((m.res, m.cargo), (0, Fixed::ZERO), "{profile:?}: hold emptied, dilithium now");
        assert_eq!(m.phase, Phase::ToNode, "{profile:?}: it heads for the node, not a station");
        assert_eq!(sim.economy.stock_amount(HUMAN, 1), Fixed::ZERO, "{profile:?}: nothing banked");
    }
}

/// A freighter mines its named node dry with 30 dilithium aboard and no other node on the map.
fn dry_with_no_node_left(profile: Profile) -> (Sim, EntityId) {
    let mut sim = game(content(profile, |_| {}));
    spawn(&mut sim, "fx_station", HUMAN, v(0, 0));
    let dry = spawn(&mut sim, "fx_small", NEUTRAL, v(200, 0));
    let f = spawn(&mut sim, "fx_miner", HUMAN, v(100, 0));
    assert!(super::tests::mine(&mut sim, HUMAN.0, f, dry), "{profile:?}");
    (sim, f)
}

/// Roots' mining step, with no node left and no remembered station (STA64 gives no order that
/// sets one): the freighter waits where it is and the load stays aboard, however long.
#[test]
fn a_roots_freighter_whose_node_runs_dry_with_no_node_left_stops_with_its_load() {
    let (mut sim, f) = dry_with_no_node_left(Profile::Fo4);
    for _ in 0..6000 {
        sim.step(&[]);
    }
    let m = *sim.economy.miners.get(f).expect("the order stays");
    assert_eq!((m.node, m.res, m.cargo, m.phase), (EntityId::NONE, 0, n(30), Phase::ToNode), "it waits, load aboard");
    assert_eq!(sim.economy.stock_amount(HUMAN, 0), Fixed::ZERO, "nothing banked");
    assert!(sim.economy.docks.get(f).is_none(), "no berth taken");
}

/// The same step for a Mine order without a node given to a loaded Roots freighter with no node on
/// the map: it stops with the load aboard instead of taking it home.
#[test]
fn a_loaded_roots_freighter_told_to_mine_with_no_node_anywhere_stops_with_its_load() {
    let mut sim = game(content(Profile::Fo4, |_| {}));
    spawn(&mut sim, "fx_station", HUMAN, v(0, 0));
    let f = spawn(&mut sim, "fx_miner", HUMAN, v(300, 0));
    loaded(&mut sim, f, 50);
    assert!(mine_anywhere(&mut sim, HUMAN, f), "the order is taken");
    for _ in 0..3000 {
        sim.step(&[]);
    }
    let m = *sim.economy.miners.get(f).expect("the order stays");
    assert_eq!((m.cargo, m.phase), (n(50), Phase::ToNode), "it waits, load aboard");
    assert_eq!(sim.economy.stock_amount(HUMAN, 0), Fixed::ZERO, "nothing banked");
}

/// The other Armada II family engines (and Armada I, Native) take the cargo home to the nearest
/// station that takes it. Guard: unchanged.
#[test]
fn outside_roots_a_dry_node_with_no_node_left_sends_the_cargo_home() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Sta1Classic, Profile::Native] {
        let (mut sim, _) = dry_with_no_node_left(profile);
        for _ in 0..6000 {
            sim.step(&[]);
        }
        assert_eq!(sim.economy.stock_amount(HUMAN, 0), n(30), "{profile:?}: the dilithium banked");
    }
}

/// A full hold changes nothing: with no remembered station (STA64 never sets one) Roots' step
/// does not look for a station, so a full Roots freighter with no node left waits too.
#[test]
fn a_full_roots_freighter_with_no_node_left_stops_with_its_load() {
    let mut sim = game(content(Profile::Fo4, |_| {}));
    spawn(&mut sim, "fx_station", HUMAN, v(0, 0));
    let f = spawn(&mut sim, "fx_miner", HUMAN, v(300, 0));
    let db = sim.content.clone().unwrap();
    let def = sim.units.get(f).unwrap().def;
    let capacity = capacity_for(&db, def, 0, cfg_of(&db, def).unwrap().capacity);
    sim.economy.miners.insert(f, Miner { node: EntityId::NONE, res: 0, cargo: capacity, unloaded: Fixed::ZERO, phase: Phase::Idle });
    assert!(mine_anywhere(&mut sim, HUMAN, f), "the order is taken");
    for _ in 0..3000 {
        sim.step(&[]);
    }
    let m = *sim.economy.miners.get(f).expect("the order stays");
    assert_eq!((m.cargo, m.phase), (capacity, Phase::ToNode), "it waits with a full hold");
    assert_eq!(sim.economy.stock_amount(HUMAN, 0), Fixed::ZERO, "nothing banked");
}

/// Two freighters sent off their node by a move keep it (Armada II family) and still count for a
/// computer player's freighters-per-node limit, as the engine counts every craft whose node field
/// names the node (read from the executables, static): a third freighter picks the far node.
#[test]
fn freighters_that_kept_their_node_count_for_the_computer_cap() {
    let (mut sim, f, near, far) = cap_setup(Profile::Sta2Classic, None, 0, false);
    let others: Vec<EntityId> = (0..2).map(|i| spawn(&mut sim, "fx_miner", AI, v(-200, 100 * i))).collect();
    for &o in &others {
        let order = Order::Mine { units: vec![o], node: near };
        sim.step(&[Command { player: AI, seq: 1, kind: CommandKind::Order(order) }]);
    }
    let away = Order::Move { units: others.clone(), to: v(-3000, 0), queue: false, mode: None };
    sim.step(&[Command { player: AI, seq: 2, kind: CommandKind::Order(away) }]);
    for &o in &others {
        assert_eq!(sim.economy.miners.get(o).map(|m| (m.node, m.phase)), Some((near, Phase::Idle)));
    }
    assert!(mine_anywhere(&mut sim, AI, f));
    assert_eq!(node_of(&sim, f), Some(far));
}

/// How the seat [`AI`] is run in the tests below, and whether its AI-team flag is then set.
#[derive(Clone, Copy, Debug)]
enum Run {
    Skirmish,
    /// A mission's own computer side (an idle seat).
    Mission,
    /// The same, after a mission script made it a human's (`Player.isAI = false`).
    MissionMadeHuman,
    Human,
    /// A human's seat a mission script gave the flag (`SetIsAITeam`).
    HumanFlagged,
}

const RUNS: [(Run, bool); 5] = [(Run::Skirmish, true), (Run::Mission, true), (Run::MissionMadeHuman, false), (Run::Human, false), (Run::HumanFlagged, true)];

fn run_as(sim: &mut Sim, run: Run) {
    sim.ai_seats = if matches!(run, Run::Skirmish) { vec![AI] } else { Vec::new() };
    sim.idle_seats = if matches!(run, Run::Mission | Run::MissionMadeHuman) { vec![AI] } else { Vec::new() };
    let flag = match run {
        Run::MissionMadeHuman => Edit::AiTeam { seat: AI, ai: false, lobby: true },
        Run::HumanFlagged => Edit::AiTeam { seat: AI, ai: true, lobby: false },
        Run::Skirmish | Run::Mission | Run::Human => return,
    };
    assert!(sim.apply_edit(PlayerId::SCRIPT, &flag), "{run:?}");
}

/// Which way a freighter chooses hangs on its owner's AI-team flag alone, however it came to be
/// set: a mission's own computer side counts, and a mission script's switch decides.
#[test]
fn the_ai_team_flag_decides_how_a_freighter_picks_its_node() {
    for profile in node_choice_tests_a2() {
        for (run, computer) in RUNS {
            // The cap on a node counts for a computer player's freighter only.
            let (mut sim, f, near, far) = cap_setup(profile, Some(2), 2, false);
            spawn(&mut sim, "fx_station", AI, v(0, 0));
            run_as(&mut sim, run);
            assert!(mine_anywhere(&mut sim, AI, f));
            assert_eq!(node_of(&sim, f), Some(if computer { far } else { near }), "{profile:?} {run:?}: cap");

            // A node its team never saw is open to a computer player's freighter only.
            let mut sim = game(content(profile, |_| {}));
            run_as(&mut sim, run);
            let hidden = spawn(&mut sim, "fx_moon", NEUTRAL, v(9000, 0));
            let f = spawn(&mut sim, "fx_miner", AI, v(0, 0));
            assert!(mine_anywhere(&mut sim, AI, f));
            assert_eq!(node_of(&sim, f) == Some(hidden), computer, "{profile:?} {run:?}: unseen node");
        }
    }
}

/// With no node left, the freighter of a seat with the flag waits and mines the next node that
/// appears; without the flag its work ends.
#[test]
fn a_mission_sides_freighter_looks_again_when_no_node_is_left() {
    for profile in node_choice_tests_a2() {
        for (run, _) in RUNS {
            let mut sim = game(content(profile, |_| {}));
            run_as(&mut sim, run);
            spawn(&mut sim, "fx_station", AI, v(0, 0));
            let f = spawn(&mut sim, "fx_miner", AI, v(0, 100));
            assert!(mine_anywhere(&mut sim, AI, f));
            for _ in 0..5 {
                sim.step(&[]);
            }
            let moon = spawn(&mut sim, "fx_moon", NEUTRAL, v(300, 0));
            for _ in 0..5 {
                sim.step(&[]);
            }
            assert_eq!(node_of(&sim, f), Some(moon), "{profile:?} {run:?}");
        }
    }
}

/// A freighter aimed at a station keeps its node, and one that docks drops it, only where the
/// flag is set.
#[test]
fn a_mission_sides_freighter_treats_its_node_as_a_computer_players() {
    for profile in node_choice_tests_a2() {
        for (run, computer) in RUNS {
            let mut sim = game(content(profile, |_| {}));
            run_as(&mut sim, run);
            let station = spawn(&mut sim, "fx_station", AI, v(0, 0));
            let far = spawn(&mut sim, "fx_moon", NEUTRAL, v(1500, 0));
            let near = spawn(&mut sim, "fx_moon", NEUTRAL, v(400, 0));
            let f = spawn(&mut sim, "fx_miner", AI, v(1500, 200));
            let mine = |sim: &mut Sim, node| {
                sim.step(&[Command { player: AI, seq: 1, kind: CommandKind::Order(Order::Mine { units: vec![f], node }) }]);
            };
            mine(&mut sim, far);
            // Full: it goes home and picks where to go from there.
            let hold = cfg_of(&sim.content.clone().unwrap(), sim.units.get(f).unwrap().def).unwrap().capacity;
            sim.economy.miners.insert(f, Miner { node: far, res: 0, cargo: hold, unloaded: Fixed::ZERO, phase: Phase::ToDock });
            let docked = (0..20_000).any(|_| {
                sim.step(&[]);
                sim.economy.miners.get(f).is_some_and(|m| m.cargo == Fixed::ZERO && m.phase == Phase::ToNode)
            });
            assert!(docked, "{profile:?} {run:?}: unloaded");
            assert_eq!(node_of(&sim, f), Some(if computer { near } else { far }), "{profile:?} {run:?}: after unloading");

            mine(&mut sim, far);
            assert_eq!(node_of(&sim, f), Some(far), "{profile:?} {run:?}: ordered back");
            // One that drops its node picks another at once, the near one beside the station.
            mine(&mut sim, station);
            assert_eq!(node_of(&sim, f) == Some(far), computer, "{profile:?} {run:?}: aimed at a station");
        }
    }
}

/// A Roots freighter takes a gate pair that shortens the way to its node and back, with its team's travel switch off.
#[test]
fn a_roots_freighter_works_through_a_gate_pair() {
    for (profile, through) in [(Profile::Fo4, true), (Profile::Fo3, false), (Profile::FleetOps4, false), (Profile::Sta2Classic, false)] {
        let base = content(profile, |_| {});
        let mut builder = sta_content::ContentDb::builder().profile(profile).features(base.features().clone());
        for weapon in base.weapons() {
            builder = builder.weapon(weapon.clone());
        }
        for unit in base.units() {
            builder = builder.unit(unit.clone());
        }
        let mut sim = game(builder.unit(UnitDef::new("fx_gate", "wormhole_obj")).build().unwrap());
        spawn(&mut sim, "fx_station", HUMAN, v(0, 0));
        let moon = spawn(&mut sim, "fx_moon", NEUTRAL, v(6000, 0));
        let (near, far) = (spawn(&mut sim, "fx_gate", NEUTRAL, v(400, 600)), spawn(&mut sim, "fx_gate", NEUTRAL, v(5600, 600)));
        let link = Edit::Wormhole(crate::command::WormholeEdit::Link(near, far));
        sim.step(&[Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(link) }]);
        let f = spawn(&mut sim, "fx_miner", HUMAN, v(200, 200));
        assert!(super::tests::mine(&mut sim, HUMAN.0, f, moon), "{profile:?}");
        let (mut there, mut back) = (false, false);
        for _ in 0..20_000 {
            for e in sim.step(&[]).events {
                if let SimEvent::WormholeTransported { from, .. } = e {
                    there |= from == near;
                    back |= from == far;
                }
            }
            if sim.economy.stock_amount(HUMAN, 0) > Fixed::ZERO {
                break;
            }
        }
        assert!(sim.economy.stock_amount(HUMAN, 0) > Fixed::ZERO, "{profile:?}: it delivers");
        assert_eq!((there, back), (through, through), "{profile:?}");
    }
}
