//! SIM-72: orbital station income. Authored numbers only.

use super::tests::{game_with_content, spawn, v};
use super::*;
use crate::WorldSource;
use crate::world::NEUTRAL;
use sta_content::{ContentBuilder, DefRef, Hardpoint, NodeIncome, Rules, StationMining, UnitDef, WeaponDef, WeaponKind};

const PERIOD: u32 = 45;
const ALIVE: u32 = 37;

struct Case {
    node: NodeIncome,
    station: StationMining,
    race: Option<Fixed>,
}

fn case() -> Case {
    Case {
        node: NodeIncome { mining_rate: Some(Fixed::from_int(6)), amounts: [None, None, Some(Fixed::from_int(1000)), None], ..NodeIncome::default() },
        station: StationMining { multiplier: Some(Fixed::from_f64(0.5)), can_handle: Some([false, false, true, false]) },
        race: Some(Fixed::from_int(2)),
    }
}

fn db(c: &Case, node: bool, beam: bool) -> sta_content::ContentDb {
    db_as(sta_content::Profile::Native, c, node, beam)
}

fn db_as(profile: sta_content::Profile, c: &Case, node: bool, beam: bool) -> sta_content::ContentDb {
    let mut weapon = WeaponDef::new("o_beam", "minebm", WeaponKind::Beam);
    weapon.refire = u64::from(PERIOD);
    weapon.duration = u64::from(ALIVE);
    let mut station = UnitDef::new("o_station", "p_mining");
    station.orbit_time = Some(Fixed::ZERO);
    station.station_mining = Some(c.station);
    if beam {
        station.hardpoints = vec![Hardpoint { weapon: DefRef::new("o_beam"), node: "hp01".into(), arc: None }];
    }
    let mut world = UnitDef::new("o_world", "planet");
    world.radius = Fixed::from_int(200);
    world.resource = Some(2);
    world.can_have_orbital_station = true;
    world.node_income = node.then_some(c.node);
    let rules = Rules::default().with_race_mining(c.race.map(|m| vec![("fx".to_owned(), m)]).unwrap_or_default());
    ContentBuilder::default().profile(profile).weapon(weapon).unit(station).unit(world).build().unwrap().with_rules(rules)
}

/// A planet at the origin and a station at `at` for `owner`; ticks run; the owner's metal and the node.
fn run(db: sta_content::ContentDb, at: Vec3, owner: PlayerId, ticks: u32) -> (crate::Sim, Fixed, Option<Fixed>) {
    let mut sim = game_with_content(db);
    let world = spawn(&mut sim, "o_world", NEUTRAL, v(0, 0));
    spawn(&mut sim, "o_station", owner, at);
    for _ in 0..ticks {
        sim.step(&[]);
    }
    let metal = sim.view().players.iter().find(|p| p.id == PlayerId(0)).unwrap().resources.get(2).copied().unwrap_or(Fixed::ZERO);
    let left = sim.economy.nodes.get(world).copied();
    (sim, metal, left)
}

fn near(a: Fixed, b: f64) -> bool {
    (f64::from(a.to_f32()) - b).abs() < 0.3
}

const RING: i32 = 275;

#[test]
fn a_beam_pulse_pays_rate_times_multiplier_times_race_modifier() {
    // 6 x 0.5 x 2 = 6 a second: 0.2 a tick for 37 of every 45 ticks; ten whole periods.
    let (_, metal, left) = run(db(&case(), true, true), v(RING, 0), PlayerId(0), PERIOD * 10);
    assert!(near(metal, 74.2), "{metal:?}");
    assert!(near(left.unwrap(), 1000.0 - 74.2), "{left:?}");
}

#[test]
fn a_race_without_a_modifier_counts_one() {
    let mut c = case();
    c.race = None;
    let (_, metal, _) = run(db(&c, true, true), v(RING, 0), PlayerId(0), PERIOD * 10);
    assert!(near(metal, 37.1), "{metal:?}");
}

#[test]
fn the_node_limits_the_take_and_holds_at_the_trickle_amount() {
    let mut c = case();
    c.node.amounts = [None, None, Some(Fixed::from_int(50)), None];
    // No trickle data: the node runs dry and the stock stops at what it held.
    let (_, metal, left) = run(db(&c, true, true), v(RING, 0), PlayerId(0), PERIOD * 40);
    assert!(near(metal, 50.0), "{metal:?}");
    assert_eq!(left, Some(Fixed::ZERO));
    // A floor of 20 and a fraction of a quarter: it holds there and keeps paying a trickle.
    c.node.trickle_amount = Some(Fixed::from_int(20));
    c.node.trickle_fraction = Some(Fixed::from_f64(0.25));
    let (_, metal, left) = run(db(&c, true, true), v(RING, 0), PlayerId(0), PERIOD * 40);
    assert_eq!(left, Some(Fixed::from_int(20)));
    assert!(f64::from(metal.to_f32()) > 31.0 && f64::from(metal.to_f32()) < 120.0, "{metal:?}");
}

#[test]
fn an_infinite_node_never_falls() {
    let mut c = case();
    c.node.infinite = Some(true);
    let (_, metal, left) = run(db(&c, true, true), v(RING, 0), PlayerId(0), PERIOD * 10);
    assert!(near(metal, 74.2), "{metal:?}");
    assert!(left.is_none());
}

#[test]
fn nothing_is_paid_without_a_reason_to() {
    let base = case();
    let paid = |db: sta_content::ContentDb, at: Vec3, owner: PlayerId| run(db, at, owner, PERIOD * 10).1;
    // Off the ring, owned by nobody, no beam, no node data: nothing.
    assert_eq!(paid(db(&base, true, true), v(RING + 40, 0), PlayerId(0)), Fixed::ZERO);
    assert_eq!(paid(db(&base, true, true), v(RING, 0), NEUTRAL), Fixed::ZERO);
    assert_eq!(paid(db(&base, true, false), v(RING, 0), PlayerId(0)), Fixed::ZERO);
    assert_eq!(paid(db(&base, false, true), v(RING, 0), PlayerId(0)), Fixed::ZERO);
    // A station that does not handle the node's resource, or has no multiplier.
    let mut other = case();
    other.station.can_handle = Some([true, false, false, false]);
    assert_eq!(paid(db(&other, true, true), v(RING, 0), PlayerId(0)), Fixed::ZERO);
    let mut none = case();
    none.station.multiplier = None;
    assert_eq!(paid(db(&none, true, true), v(RING, 0), PlayerId(0)), Fixed::ZERO);
}

#[test]
fn a_station_with_its_weapons_off_earns_nothing() {
    use crate::command::{Command, CommandKind, Edit};
    let metal = |sim: &crate::Sim| sim.view().players.iter().find(|p| p.id == PlayerId(0)).unwrap().resources.get(2).copied().unwrap_or(Fixed::ZERO);
    let mut sim = game_with_content(db(&case(), true, true));
    spawn(&mut sim, "o_world", NEUTRAL, v(0, 0));
    let station = spawn(&mut sim, "o_station", PlayerId(0), v(RING, 0));
    sim.step(&[Command { player: PlayerId::BENCH, seq: 1, kind: CommandKind::Edit(Edit::Weapons(station, false)) }]);
    // The ticks before the switch-off may have paid; none after it do.
    let before = metal(&sim);
    for _ in 0..PERIOD * 4 {
        sim.step(&[]);
    }
    assert_eq!(metal(&sim), before);
    // Switched back on, it earns again.
    sim.step(&[Command { player: PlayerId::BENCH, seq: 2, kind: CommandKind::Edit(Edit::Weapons(station, true)) }]);
    for _ in 0..PERIOD * 4 {
        sim.step(&[]);
    }
    assert!(metal(&sim) > before);
}

#[test]
fn extreme_mod_values_cannot_wrap_into_a_negative_amount() {
    let mut c = case();
    c.node.mining_rate = Some(Fixed::from_int(2_000_000_000));
    c.node.amounts = [None, None, Some(Fixed::from_int(2_000_000_000)), None];
    c.station.multiplier = Some(Fixed::from_int(1_000_000_000));
    c.race = Some(Fixed::from_int(1_000_000_000));
    let (_, metal, _) = run(db(&c, true, true), v(RING, 0), PlayerId(0), PERIOD);
    // At most the cap a second over the living ticks.
    assert!(metal > Fixed::ZERO && metal < Fixed::from_int(1_300_000), "{metal:?}");
}

#[test]
fn income_needs_no_new_saved_state() {
    let (sim, metal, left) = run(db(&case(), true, true), v(RING, 0), PlayerId(0), 100);
    assert!(metal > Fixed::ZERO && left.is_some());
    // The stock and the node table are what the snapshot already carries.
    assert_eq!(Economy::from_rec(&sim.economy.to_rec()), sim.economy);
}

/// A new pin: the whole-state digest of a station earning over a run. Everything it depends on
/// is authored above, so a change here is a change of the income rule.
#[test]
fn the_digest_of_a_station_earning_over_a_run_is_pinned() {
    let (sim, _, _) = run(db(&case(), true, true), v(RING, 0), PlayerId(0), 300);
    assert_eq!(sim.digest(), 4_756_605_175_295_182_557);
}

/// The whole chain through the real loader: authored station, weapon, ordnance, planet and node
/// ODFs (invented numbers). The mining beam's ordnance class is not a beam class, so its weapon
/// loads as a projectile kind; its `lifeSpan` must still reach the income window.
#[test]
fn a_station_built_from_odfs_credits_metal_end_to_end() {
    let files: Vec<(&str, &str)> = vec![
        ("u_station", "unitName = \"s\"\nclassLabel = \"p_mining\"\norbitTime = 0\nminingMultiplier = 0.6\nresourcesCanHandle = \"metal\"\nweapon1 = \"w_mine\"\nweaponHardPoints1 = \"hp01\"\n"),
        ("u_world", "unitName = \"w\"\nclassLabel = \"planet\"\nresource = \"n\"\n"),
        ("n", "canHaveOrbitalStation = 1\nminingRate = 6\namtmetal = 1000\n"),
        ("w_mine", "wpnName = \"m\"\nclassLabel = \"cannon\"\nordName = \"o_mine\"\nrange = 150\nshotDelay = 1.7\n"),
        ("o_mine", "classLabel = \"minebm\"\nlifeSpan = 0.9\nshotSpeed = 1000\n"),
    ];
    let stems: Vec<String> = files.iter().map(|f| f.0.to_owned()).collect();
    let (db, _) = sta_content::odf::load_with(sta_content::Profile::Sta2Classic, &sta_content::Overrides::default(), &stems, &mut |n, v| {
        files.iter().find(|f| f.0 == n.trim_end_matches(".odf") && v == 0).map(|f| f.1.to_owned())
    })
    .unwrap();
    let mut sim = game_with_content(db);
    spawn(&mut sim, "u_world", NEUTRAL, v(0, 0));
    spawn(&mut sim, "u_station", PlayerId(0), v(crate::production::orbit::ALTITUDE, 0));
    for _ in 0..51 * 10 {
        sim.step(&[]);
    }
    let metal = sim.view().players.iter().find(|p| p.id == PlayerId(0)).unwrap().resources.get(2).copied().unwrap_or(Fixed::ZERO);
    // 6 x 0.6 a second is 0.12 a tick while the beam lives: its lifeSpan in ticks (27) of every
    // 51 (the shot delay), over ten periods, within a tick or two of the spawn.
    assert!(near(metal, 32.5), "{metal:?}");
}

/// #1786: the station drains the first pool in engine order that it handles and the node holds,
/// and banks metal whatever it drains (read from the executable, static).
#[test]
fn a_station_drains_its_first_handled_pool_and_banks_metal() {
    let mut c = case();
    c.node.amounts = [Some(Fixed::from_int(30)), None, Some(Fixed::from_int(1000)), None];
    c.station.can_handle = Some([true, false, true, false]);
    // Native keeps the node's own resource (metal here) and banks it as itself.
    let (sim, metal, metal_left) = run(db(&c, true, true), v(RING, 0), PlayerId(0), PERIOD * 10);
    assert!(sim.economy.pools.is_empty(), "Native leaves the dilithium pool alone");
    assert!(near(metal, 74.2) && near(metal_left.unwrap(), 1000.0 - 74.2), "{metal:?} {metal_left:?}");
    let (sim, metal, metal_left) = run(db_as(sta_content::Profile::Fo4, &c, true, true), v(RING, 0), PlayerId(0), PERIOD * 10);
    let world = sim.economy.pools.keys().next().map(|(id, _)| *id).expect("the dilithium pool was written");
    // Dilithium first: its 30 run dry, then metal; all of it is paid as metal.
    assert_eq!(sim.economy.pools.get(&(world, 0)).copied(), Some(Fixed::ZERO));
    assert!(near(metal, 74.2), "{metal:?}");
    assert!(near(metal_left.unwrap(), 1000.0 - 44.2), "{metal_left:?}");
    let dilithium = sim.view().players.iter().find(|p| p.id == PlayerId(0)).unwrap().resources.first().copied().unwrap_or(Fixed::ZERO);
    assert_eq!(dilithium, Fixed::ZERO);
}

/// The node still loses what a full store cannot take.
#[test]
fn a_station_pays_up_to_the_teams_maximum() {
    let c = case();
    let with = |header: &str| run(db_as(sta_content::Profile::Fo4, &c, true, true).with_rules(Rules::from_header(header).0), v(RING, 0), PlayerId(0), PERIOD * 10);
    // The same header without the maximum: what the station takes from the node when nothing stops the store.
    let (_, free, free_left) = with("");
    assert!(free > Fixed::from_int(30), "{free:?}");
    let (_, metal, left) = with("int MAX_METAL = 30;\n");
    assert_eq!(metal, Fixed::from_int(30));
    assert_eq!(left, free_left);
    assert!(left.unwrap() < Fixed::from_int(1000 - 30), "{left:?}");
}

/// #1786: a node without `miningRate` mines at the engine's default in every Armada II family
/// profile (the content reader resolves it for loaded data; the sim falls back the same way).
#[test]
fn a_node_without_a_rate_mines_at_the_engine_default() {
    let mut c = case();
    c.node.mining_rate = None;
    c.race = None;
    // 10 x 0.5 a second for 37 of every 45 ticks over ten periods; Native needs an authored rate.
    for profile in [sta_content::Profile::Sta2Classic, sta_content::Profile::Fo4] {
        let (_, metal, _) = run(db_as(profile, &c, true, true), v(RING, 0), PlayerId(0), PERIOD * 10);
        assert!(near(metal, 61.7), "{profile:?} {metal:?}");
    }
    let (_, metal, _) = run(db(&c, true, true), v(RING, 0), PlayerId(0), PERIOD * 10);
    assert_eq!(metal, Fixed::ZERO);
}

/// Metal paid over ten whole periods by a station of `profile` whose shots live `life` ticks,
/// with the campaign `difficulty`.
fn paid_with(profile: sta_content::Profile, life: u64, difficulty: Option<sta_content::Difficulty>) -> Fixed {
    let mut c = case();
    c.node.amounts = [None, None, Some(Fixed::from_int(100_000)), None];
    let mut db = db_as(profile, &c, true, true);
    let mut w = db.weapons().find(|w| w.odf == "o_beam").unwrap().clone();
    w.duration = life;
    let mut b = ContentBuilder::default().profile(profile).weapon(w);
    for u in db.units() {
        b = b.unit(u.clone());
    }
    let rules = db.rules().clone();
    db = b.build().unwrap().with_rules(rules);
    let seat = |id, control| crate::setup::PlayerSetup { id: PlayerId(id), team: sta_core::TeamId(id), race: "fx".into(), control };
    let options = crate::setup::GameOptions { campaign_difficulty: difficulty, ..Default::default() };
    let mut sim = crate::Sim::from_setup(&crate::setup::GameSetup {
        seed: 3,
        map: std::sync::Arc::new(sta_content::MapDef::empty()),
        content: std::sync::Arc::new(db),
        players: vec![seat(0, crate::setup::Control::Human), seat(1, crate::setup::Control::Idle)],
        options,
    });
    spawn(&mut sim, "o_world", NEUTRAL, v(0, 0));
    spawn(&mut sim, "o_station", PlayerId(0), v(RING, 0));
    for _ in 0..PERIOD * 2 {
        sim.step(&[]);
    }
    let metal = |sim: &crate::Sim| sim.view().players.iter().find(|p| p.id == PlayerId(0)).unwrap().resources.get(2).copied().unwrap_or(Fixed::ZERO);
    let before = metal(&sim);
    for _ in 0..PERIOD * 10 {
        sim.step(&[]);
    }
    metal(&sim) - before
}

#[test]
fn an_armada2_family_station_counts_every_live_shot() {
    // 6 x 0.5 x 2 = 6 a second, 0.2 a tick per live shot.
    for profile in [sta_content::Profile::Sta2Classic, sta_content::Profile::Fo4] {
        assert!(near(paid_with(profile, u64::from(ALIVE), None), 74.0), "{profile:?}");
        // Shots that live two periods overlap: two live at every tick.
        assert!(near(paid_with(profile, u64::from(PERIOD) * 2, None), 180.0), "{profile:?}");
        // A shot of no life still mines the tick it is fired on.
        assert!(near(paid_with(profile, 0, None), 2.0), "{profile:?}");
    }
    // Native keeps one pulse a period, and none without a life.
    assert!(near(paid_with(sta_content::Profile::Native, u64::from(PERIOD) * 2, None), 90.0));
    assert_eq!(paid_with(sta_content::Profile::Native, 0, None), Fixed::ZERO);
}

#[test]
fn the_campaign_difficulty_scales_the_human_players_station() {
    let normal = 74.0;
    let easy = paid_with(sta_content::Profile::Sta2Classic, u64::from(ALIVE), Some(sta_content::Difficulty::Easy));
    assert!(near(easy, normal * f64::from(sta_content::CfgRules::DEFAULT_EASY_MINING_MODIFIER.to_f32())), "{easy:?}");
    let hard = paid_with(sta_content::Profile::Fo4, u64::from(ALIVE), Some(sta_content::Difficulty::Hardcore));
    assert!(near(hard, normal * f64::from(sta_content::CfgRules::DEFAULT_HARD_MINING_MODIFIER.to_f32())), "{hard:?}");
}
