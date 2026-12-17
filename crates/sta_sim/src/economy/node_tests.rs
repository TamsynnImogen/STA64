//! CON-51: a planet's node follows its data (`amt<slot>`, `trickleAmount`,
//! `trickleMiningRateFraction`, `infinite`) for a miner too. Authored numbers.

use super::tests::{game_with_content, mine, spawn, v};
use super::*;
use crate::world::NEUTRAL;
use crate::WorldSource;
use sta_content::{NodeIncome, UnitDef};

fn refinery() -> UnitDef {
    let mut unit = UnitDef::new("refinery", "mining");
    unit.hull = Fixed::from_int(100);
    unit
}

fn world(profile: sta_content::Profile, income: Option<NodeIncome>) -> sta_content::ContentDb {
    world_of(profile, "planet", income)
}

fn world_of(profile: sta_content::Profile, class: &str, income: Option<NodeIncome>) -> sta_content::ContentDb {
    let base = sta_content::fake::db();
    let mut builder = sta_content::ContentDb::builder().profile(profile).features(base.features().clone());
    for unit in base.units() {
        builder = builder.unit(unit.clone());
    }
    for weapon in base.weapons() {
        builder = builder.weapon(weapon.clone());
    }
    let mut planet = UnitDef::new("fx_world", class);
    planet.resource = Some(0);
    planet.node_income = income;
    builder.unit(planet).unit(refinery()).build().unwrap()
}

fn amounts(dilithium: i32) -> [Option<Fixed>; RESOURCES] {
    [Some(Fixed::from_int(dilithium)), None, None, None]
}

fn left(sim: &crate::Sim, node: EntityId) -> Option<Fixed> {
    sim.economy.nodes.get(node).copied()
}

fn run_mining(income: Option<NodeIncome>, ticks: u32) -> (crate::Sim, EntityId) {
    run_mining_as(sta_content::Profile::Native, "planet", income, ticks)
}

fn run_mining_as(profile: sta_content::Profile, class: &str, income: Option<NodeIncome>, ticks: u32) -> (crate::Sim, EntityId) {
    let mut sim = game_with_content(world_of(profile, class, income));
    let node = spawn(&mut sim, "fx_world", NEUTRAL, v(0, 0));
    spawn(&mut sim, "fx_station", PlayerId(0), v(0, 0));
    let m = spawn(&mut sim, "fx_miner", PlayerId(0), v(0, 0));
    assert!(mine(&mut sim, 0, m, node));
    for _ in 0..ticks {
        sim.step(&[]);
    }
    (sim, node)
}

#[test]
fn a_planet_node_starts_with_its_data_amount_and_runs_dry() {
    let income = NodeIncome { amounts: amounts(200), ..NodeIncome::default() };
    let (sim, node) = run_mining(Some(income), 3000);
    assert_eq!(left(&sim, node), Some(Fixed::ZERO));
    let delivered = sim.view().players.iter().find(|p| p.id == PlayerId(0)).unwrap().resources[0];
    assert_eq!(delivered, Fixed::from_int(200));
}

#[test]
fn a_planet_without_data_holds_the_fixed_default() {
    let (sim, node) = run_mining(None, 300);
    assert!(left(&sim, node).unwrap() > Fixed::from_int(RICHNESS - 1000));
}

#[test]
fn a_node_at_its_trickle_amount_holds_there_and_still_yields() {
    let income = NodeIncome {
        amounts: amounts(200),
        trickle_amount: Some(Fixed::from_int(80)),
        trickle_fraction: Some(Fixed::from_f64(0.5)),
        ..NodeIncome::default()
    };
    let (sim, node) = run_mining(Some(income), 6000);
    assert_eq!(left(&sim, node), Some(Fixed::from_int(80)));
    let got = sim.view().players.iter().find(|p| p.id == PlayerId(0)).unwrap().resources[0];
    assert!(got > Fixed::from_int(120), "{got:?}");
}

/// #1786: in the Armada II family every node kind trickles, not only planets (read from the
/// executable, static; the hooks change none of it).
#[test]
fn a_moon_node_trickles_in_the_armada_two_family() {
    let income = NodeIncome {
        amounts: amounts(200),
        trickle_amount: Some(Fixed::from_int(80)),
        trickle_fraction: Some(Fixed::from_f64(0.5)),
        ..NodeIncome::default()
    };
    for profile in [sta_content::Profile::Sta2Classic, sta_content::Profile::Fo4] {
        let (sim, node) = run_mining_as(profile, "scrap", Some(income), 6000);
        assert_eq!(left(&sim, node), Some(Fixed::from_int(80)), "{profile:?}");
        let got = sim.view().players.iter().find(|p| p.id == PlayerId(0)).unwrap().resources[0];
        assert!(got > Fixed::from_int(120), "{profile:?} {got:?}");
    }
}

/// #1786: an amount authored below the floor is raised to it, and an infinite node at or below
/// its floor takes the trickle branch too (the engine's order, read from the executable, static).
#[test]
fn a_node_below_its_floor_is_raised_to_it_and_an_infinite_one_trickles_there() {
    for infinite in [None, Some(true)] {
        let income = NodeIncome {
            amounts: amounts(50),
            trickle_amount: Some(Fixed::from_int(80)),
            trickle_fraction: Some(Fixed::from_f64(0.25)),
            infinite,
            ..NodeIncome::default()
        };
        let (sim, node) = run_mining_as(sta_content::Profile::Sta2Classic, "planet", Some(income), 3000);
        assert_eq!(left(&sim, node), Some(Fixed::from_int(80)), "{infinite:?}");
        let got = sim.view().players.iter().find(|p| p.id == PlayerId(0)).unwrap().resources[0];
        assert!(got > Fixed::ZERO, "{infinite:?}");
    }
}

#[test]
fn an_infinite_node_never_falls() {
    let income = NodeIncome { amounts: amounts(200), infinite: Some(true), ..NodeIncome::default() };
    let (sim, node) = run_mining(Some(income), 3000);
    assert!(left(&sim, node).is_none_or(|l| l == Fixed::from_int(200)));
    let got = sim.view().players.iter().find(|p| p.id == PlayerId(0)).unwrap().resources[0];
    assert!(got > Fixed::from_int(200));
}

#[test]
fn armada_one_waits_with_its_load_until_a_processor_exists() {
    let mut sim = game_with_content(world(sta_content::Profile::Sta1Classic, None));
    let player = PlayerId(0);
    let node = spawn(&mut sim, "fx_moon", NEUTRAL, v(0, 0));
    spawn(&mut sim, "fx_station", player, v(0, 0));
    let ship = spawn(&mut sim, "fx_miner", player, v(0, 0));
    assert!(mine(&mut sim, 0, ship, node));
    for _ in 0..600 { sim.step(&[]); }
    assert_eq!(sim.economy.stock_amount(player, 0), Fixed::ZERO);
    assert!(sim.economy.cargo(ship).unwrap() > Fixed::ZERO);
    assert!(sim.economy.docks.get(ship).is_none());
    let receiver = spawn(&mut sim, "refinery", player, v(50, 0));
    for _ in 0..600 {
        sim.step(&[]);
        if let Some(ticket) = sim.economy.docks.get(ship) {
            assert_eq!(ticket.station, receiver);
        }
    }
    assert!(sim.economy.stock_amount(player, 0) > Fixed::ZERO);
}

#[test]
fn a_full_armada_one_stock_releases_the_berth_and_retains_the_remaining_cargo() {
    use crate::command::{Command, CommandKind, TeamOp};

    let profile = sta_content::Profile::Sta1Classic;
    let rules = sta_content::Rules::from_header("int cfgMaxDilithium = 20;\n").0;
    let mut sim = game_with_content(world(profile, None).with_rules(rules));
    let node = spawn(&mut sim, "fx_world", NEUTRAL, v(0, 0));
    let player = PlayerId(0);
    spawn(&mut sim, "refinery", player, v(0, 0));
    let freighter = spawn(&mut sim, "fx_miner", player, v(0, 0));
    assert!(mine(&mut sim, player.0, freighter, node));
    for _ in 0..3000 {
        sim.step(&[]);
    }
    assert_eq!(sim.economy.stock_amount(player, 0), Fixed::from_int(20));
    let held = sim.economy.cargo(freighter).unwrap();
    assert!(held > Fixed::ZERO);
    assert!(sim.economy.docks.get(freighter).is_none());

    sim.step(&[Command { player: PlayerId::SCRIPT, seq: 1, kind: CommandKind::Edit(Edit::TeamPool(player, TeamOp::DilithiumSetA1, Fixed::ZERO)) }]);
    for _ in 0..100 {
        sim.step(&[]);
    }
    assert_eq!(sim.economy.stock_amount(player, 0), Fixed::from_int(20));
    assert!(sim.economy.cargo(freighter).unwrap() < held);
}

#[test]
fn an_inexhaustible_armada_one_moon_delivers_without_depleting() {
    let base = sta_content::fake::db();
    let mut builder = sta_content::ContentDb::builder()
        .profile(sta_content::Profile::Sta1Classic).features(base.features().clone());
    for unit in base.units() {
        builder = builder.unit(unit.clone());
    }
    for weapon in base.weapons() {
        builder = builder.weapon(weapon.clone());
    }
    let mut moon = UnitDef::new("fx_inexhaustible", "scrap");
    moon.resource = Some(0);
    moon.a1_infinite_moon = true;
    moon.node_income = Some(NodeIncome { amounts: amounts(200), ..NodeIncome::default() });
    let mut sim = game_with_content(builder.unit(moon).unit(refinery()).build().unwrap());
    let node = spawn(&mut sim, "fx_inexhaustible", NEUTRAL, v(0, 0));
    spawn(&mut sim, "refinery", PlayerId(0), v(0, 0));
    let freighter = spawn(&mut sim, "fx_miner", PlayerId(0), v(0, 0));
    assert!(mine(&mut sim, 0, freighter, node));
    for _ in 0..3000 { sim.step(&[]); }

    assert!(left(&sim, node).is_none_or(|remaining| remaining == Fixed::from_int(200)));
    assert!(sim.view().player(PlayerId(0)).unwrap().resources[0] > Fixed::from_int(200));
}

/// The key path: `isInfinite` of the node ODF, read by the content loader, keeps a planet's node
/// from falling and from ever meeting the trickle floor, for a miner.
#[test]
fn a_node_whose_odf_says_is_infinite_never_falls_for_a_miner() {
    let odf = |name: &str, text: &str| (name.to_owned(), text.to_owned());
    let files = [
        odf("u_world", "unitName = \"x\"\nclassLabel = \"planet\"\nresource = \"n\"\n"),
        odf("n", "canHaveOrbitalStation = 1\namtdilithium = 200\nisInfinite = 1\ntrickleAmount = 500\ntrickleMiningRateFraction = 0.01\n"),
    ];
    let (db, _) = sta_content::odf::load_with(sta_content::Profile::Sta2Classic, &sta_content::Overrides::default(), &["u_world".to_owned()], &mut |n, v| {
        files.iter().find(|f| f.0.trim_end_matches(".odf") == n.trim_end_matches(".odf") && v == 0).map(|f| f.1.clone())
    })
    .unwrap();
    let income = db.unit(db.key("u_world").unwrap()).unwrap().node_income;
    assert_eq!(income.and_then(|n| n.infinite), Some(true));
    let (sim, node) = run_mining(income, 3000);
    assert!(left(&sim, node).is_none_or(|l| l == Fixed::from_int(200)));
    let got = sim.view().players.iter().find(|p| p.id == PlayerId(0)).unwrap().resources[0];
    // Past the floor's 1 percent trickle by far: it never fell to the floor.
    assert!(got > Fixed::from_int(200), "{got:?}");
}

#[test]
fn a_derelict_at_the_head_of_the_line_keeps_its_cargo_and_releases_the_next_freighter() {
    let mut sim = game_with_content(world(sta_content::Profile::Sta1Classic, None));
    let player = PlayerId(0);
    let node = spawn(&mut sim, "fx_moon", NEUTRAL, v(500, 0));
    let station = spawn(&mut sim, "refinery", player, v(0, 0));
    let lost = spawn(&mut sim, "fx_miner", player, v(200, 0));
    let next = spawn(&mut sim, "fx_miner", player, v(0, 0));
    for id in [lost, next] {
        sim.economy.miners.insert(id, Miner {
            node, res: 0, cargo: Fixed::from_int(15), unloaded: Fixed::ZERO, phase: Phase::ToDock,
        });
        sim.economy.docks.insert(id, dock::Ticket { station, joined: Some(0), motion: None });
    }
    sim.subsystems.edit(lost, |row| row.derelict = true);
    sim.step(&[]);
    assert_eq!(sim.economy.cargo(lost), Some(Fixed::from_int(15)));
    assert!(sim.economy.docks.get(lost).is_none());
    assert!(sim.economy.stock_amount(player, 0) > Fixed::ZERO);
}
