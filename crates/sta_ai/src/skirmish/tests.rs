//! The skirmish AI against `IdleController` on the fake `two_bases` map
//! (AI-02's done-when), and the properties the plan asks of it.
//!
//! The harness plays the part of the game mode: it seats the AI as player 0
//! and an idle opponent as player 1, and gives both what a skirmish start
//! gives (a station, a yard and 1000 dilithium) with bench edits, since
//! `Sim::from_setup` spawns nothing at start positions yet.

use std::collections::BTreeSet;

use sta_content::{Aip, BuildItem, ContentDb, DefRef, TechTree};
use sta_core::{EntityId, Fixed, PlayerId, TICK_HZ, TeamId, Tick, Vec3};
use sta_sim::command::{Command, CommandKind, Edit, Order};
use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use sta_sim::{Sim, SimEvent, WorldSource};

use super::*;
use crate::Registry;

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const LIMIT_MINUTES: u64 = 30;

fn rebuilt(tree: Option<&str>) -> ContentDb {
    let fake = sta_content::fake::db();
    let mut b = ContentDb::builder().profile(fake.profile()).features(fake.features().clone());
    for w in fake.weapons() {
        b = b.weapon(w.clone());
    }
    for u in fake.units() {
        b = b.unit(u.clone());
    }
    if let Some(t) = tree {
        let (t, w) = TechTree::parse("t.tt", t);
        assert!(w.is_empty(), "{w:?}");
        b = b.tech_tree(t);
    }
    b.build().unwrap()
}

/// `rebuilt`, for the special-forces tests.
pub(super) fn rebuilt_for_flags(tree: Option<&str>) -> ContentDb {
    rebuilt(tree)
}

fn setup(seed: u64, content: ContentDb) -> GameSetup {
    let seat = |id: u8, control| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control };
    GameSetup {
        seed,
        map: Arc::new(sta_content::fake::two_bases()),
        content: Arc::new(content),
        players: vec![seat(0, Control::Ai(SKIRMISH.into())), seat(1, Control::Ai(crate::IDLE.into()))],
        options: GameOptions::default(),
    }
}

/// A station, a yard and 1000 dilithium for each seat.
fn start(sim: &mut Sim, setup: &GameSetup) {
    let key = |odf: &str| setup.content.key(odf).unwrap();
    let mut seq = 0;
    let mut cmd = |e: Edit| {
        seq += 1;
        Command { player: PlayerId::BENCH, seq, kind: CommandKind::Edit(e) }
    };
    let mut batch = Vec::new();
    for (i, s) in setup.map.starts.iter().enumerate() {
        let p = PlayerId(i as u8);
        for (odf, dz) in [("fx_station", 0), ("fx_yard", 300)] {
            let pos = Vec3 { x: s.pos.x, y: s.pos.y, z: s.pos.z + Fixed::from_int(dz) };
            batch.push(cmd(Edit::Spawn { odf: key(odf), player: p, pos, heading: s.heading }));
        }
        batch.push(cmd(Edit::Cargo(p, 0, Fixed::from_int(1000))));
    }
    sim.step(&batch);
}

#[test]
fn saved_skirmish_planners_continue_issuing_the_same_orders() {
    let registry = Registry::builtin();
    for name in [SKIRMISH_EASY, SKIRMISH, SKIRMISH_HARD] {
        let setup = setup(7, sta_content::fake::db());
        let mut live = registry.create_for_seat(name, &setup, P0).unwrap();
        let mut sim = Sim::from_setup(&setup);
        start(&mut sim, &setup);
        let mut events = Vec::new();
        for _ in 0..900 {
            let mut commands = Vec::new();
            live.think(&sim.view(), &events, &mut commands);
            events = sim.step(&commands).events;
        }
        let saved = live.save_state().unwrap();
        let mut restored = registry.create_for_seat(name, &setup, P0).unwrap();
        assert_ne!(restored.save_state().unwrap(), saved, "{name} never advanced");
        restored.restore_state(&saved).unwrap();
        assert_eq!(restored.save_state().unwrap(), saved);
        let mut loaded = Sim::from_snapshot(&sim.snapshot(), Some(setup.content.clone())).unwrap();
        let mut restored_events = events.clone();
        let mut sent = 0;
        for _ in 0..900 {
            let mut expected = Vec::new();
            let mut actual = Vec::new();
            live.think(&sim.view(), &events, &mut expected);
            restored.think(&loaded.view(), &restored_events, &mut actual);
            assert_eq!(actual, expected, "{name}, tick {}", sim.tick);
            sent += actual.len();
            events = sim.step(&expected).events;
            restored_events = loaded.step(&actual).events;
            assert_eq!(events, restored_events);
            assert_eq!(sim.digest(), loaded.digest());
        }
        assert!(sent > 0, "{name} issued no orders after loading");
    }
}

#[test]
fn skirmish_freighters_choose_a_compatible_resource_even_when_the_wrong_slot_ranks_first() {
    use sta_content::resources::{DILITHIUM, METAL};

    // Native names its nodes (the Armada II family's freighters choose their own, below).
    let base = sta_content::fake::db();
    let mut builder = ContentDb::builder()
        .profile(sta_content::Profile::Native)
        .features(base.features().clone());
    for weapon in base.weapons() {
        builder = builder.weapon(weapon.clone());
    }
    for unit in base.units() {
        let mut unit = unit.clone();
        if unit.odf == "fx_miner" {
            unit.mining_resources = Some([true, true, false, false]);
        }
        builder = builder.unit(unit);
    }
    let mut ore = sta_content::UnitDef::new("fx_ore", "planet");
    ore.resource = Some(METAL as u8);
    let mut setup = setup(7, builder.unit(ore).build().unwrap());
    setup.map = Arc::new(sta_content::MapDef::empty());
    let mut sim = Sim::from_setup(&setup);
    let db = &setup.content;
    let position = |x| Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::ZERO };
    let heading = (Fixed::ZERO, Fixed::ONE);
    sim.spawn_def(db.key("fx_station").unwrap(), P0, position(0), heading).unwrap();
    let miner = sim.spawn_def(db.key("fx_miner").unwrap(), P0, position(0), heading).unwrap();
    let ore = sim.spawn_def(db.key("fx_ore").unwrap(), sta_sim::world::NEUTRAL, position(10), heading).unwrap();
    let moon = sim.spawn_def(db.key("fx_moon").unwrap(), sta_sim::world::NEUTRAL, position(100), heading).unwrap();
    sim.step(&[Command {
        player: PlayerId::BENCH,
        seq: 0,
        kind: CommandKind::Edit(Edit::Cargo(P0, DILITHIUM as u8, Fixed::from_int(1000))),
    }]);

    let mut ai = SkirmishController::new(SkirmishConfig::from_setup(&setup, P0).unwrap());
    let view = sim.view();
    assert!(view.visible_to(P0).into_iter().any(|u| u.id == ore));
    assert!(view.visible_to(P0).into_iter().any(|u| u.id == moon));
    let mut out = Vec::new();
    ai.think_as(&view, &[], &mut out, Think::FullNow);
    let mining: Vec<_> = out.iter().filter_map(|command| match &command.kind {
        CommandKind::Order(Order::Mine { units, node }) => Some((units.as_slice(), *node)),
        _ => None,
    }).collect();
    assert_eq!(mining, [([miner].as_slice(), moon)]);
    assert!(!sim.step(&out).events.iter().any(|e| matches!(e, SimEvent::Rejected { .. })));
}

#[test]
fn skirmish_freighters_go_to_a_node_for_its_other_pool() {
    use sta_content::resources::DILITHIUM;

    // A freighter that carries only the biomatter slot, and a dilithium node that also holds some
    // of it (invented values). The AI must send it there, also after a save and restore.
    for profile in [sta_content::Profile::Fo3, sta_content::Profile::FleetOps4] {
        let base = sta_content::fake::db();
        let mut builder = ContentDb::builder().profile(profile).features(base.features().clone());
        for weapon in base.weapons() {
            builder = builder.weapon(weapon.clone());
        }
        for unit in base.units() {
            let mut unit = unit.clone();
            if unit.odf == "fx_miner" {
                unit.holds = Some([Fixed::ZERO, Fixed::ZERO, Fixed::ZERO, Fixed::from_int(25)]);
            }
            builder = builder.unit(unit);
        }
        let mut shared = sta_content::UnitDef::new("fx_shared", "planet");
        shared.resource = Some(DILITHIUM as u8);
        shared.node_income = Some(sta_content::NodeIncome {
            amounts: [Some(Fixed::from_int(900)), None, None, Some(Fixed::from_int(300))],
            ..sta_content::NodeIncome::default()
        });
        let mut setup = setup(7, builder.unit(shared).build().unwrap());
        setup.map = Arc::new(sta_content::MapDef::empty());
        let mut sim = Sim::from_setup(&setup);
        let db = &setup.content;
        let position = |x| Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::ZERO };
        let heading = (Fixed::ZERO, Fixed::ONE);
        sim.spawn_def(db.key("fx_station").unwrap(), P0, position(0), heading).unwrap();
        let miner = sim.spawn_def(db.key("fx_miner").unwrap(), P0, position(0), heading).unwrap();
        let node = sim.spawn_def(db.key("fx_shared").unwrap(), sta_sim::world::NEUTRAL, position(100), heading).unwrap();
        sim.step(&[]);
        let mining = |out: &[Command]| -> Vec<(Vec<EntityId>, EntityId)> {
            out.iter().filter_map(|command| match &command.kind {
                CommandKind::Order(Order::Mine { units, node }) => Some((units.clone(), *node)),
                _ => None,
            }).collect()
        };
        let mut ai = SkirmishController::new(SkirmishConfig::from_setup(&setup, P0).unwrap());
        let mut out = Vec::new();
        ai.think_as(&sim.view(), &[], &mut out, Think::FullNow);
        // The Armada II family's computer player orders Mine without a node; the freighter's own
        // pick (sta_sim) finds the node's other pool.
        assert!(sim.view().units.iter().any(|u| u.id == node), "{profile:?}");
        assert_eq!(mining(&out), [(vec![miner], EntityId::NONE)], "{profile:?}");
        let events = sim.step(&out).events;
        assert!(!events.iter().any(|e| matches!(e, SimEvent::Rejected { .. })), "{profile:?}");
        // The node definitions survive a save.
        let mut restored = SkirmishController::new(SkirmishConfig::from_setup(&setup, P0).unwrap());
        let record = ai.save_state().unwrap();
        restored.restore_state(&record).unwrap();
        assert_eq!(restored.node_defs, ai.node_defs, "{profile:?}");
        assert_eq!(restored.save_state().unwrap(), record, "{profile:?}");
    }
}

#[test]
fn saved_wave_with_a_hard_minimum_above_the_aip_cap_restores() {
    let setup = setup(7, sta_content::fake::db());
    let (aip, warnings) = Aip::parse("small-wave.aip", "int max_attack_force = 1;\nint min_attack_force = 1;");
    assert!(warnings.is_empty());
    let config = || {
        let mut cfg = SkirmishConfig::from_setup(&setup, P0).unwrap().with_aip(&aip);
        cfg.params.min_attack = 3;
        cfg
    };
    let mut live = SkirmishController::new(config());
    live.raise_ceiling_and_draw();
    assert_eq!((live.wave_size, live.next_wave), (1, 3));

    let mut restored = SkirmishController::new(config());
    let record = live.save_state().unwrap();
    restored.restore_state(&record).unwrap();
    assert_eq!(restored.save_state().unwrap(), record);
    for _ in 0..5 {
        live.raise_ceiling_and_draw();
        restored.raise_ceiling_and_draw();
        assert_eq!(restored.save_state(), live.save_state());
    }

    live.next_wave = 2;
    assert!(restored.restore_state(&live.save_state().unwrap()).is_err());
}

#[test]
fn armada_one_strategy_uses_the_game_clock_and_staggers_teams_after_reset() {
    let setup = setup(7, ContentDb::builder().profile(sta_content::Profile::Sta1Classic).build().unwrap());
    let (aip, warnings) = Aip::parse("phase.aip", "int recompute_strategy_period = 8;");
    assert!(warnings.is_empty());
    let config = |seat| SkirmishConfig::from_setup(&setup, seat).unwrap().with_aip(&aip);
    let mut first = SkirmishController::new(config(P0));
    let mut second = SkirmishController::new(config(P1));
    assert!(first.reset_strategy_cycle(11));
    assert!(second.reset_strategy_cycle(11));
    let mut view = (*Sim::from_setup(&setup).view()).clone();
    view.tick = 53;
    view.clock = 12;
    first.think(&view, &[], &mut Vec::new());
    second.think(&view, &[], &mut Vec::new());
    assert_eq!(first.last_strategy_clock, Some(12));
    assert_eq!(second.last_strategy_clock, None);

    view.tick += 1;
    view.clock += 1;
    second.think(&view, &[], &mut Vec::new());
    assert_eq!(second.last_strategy_clock, Some(13));

    let saved = second.save_state().unwrap();
    let mut resumed = SkirmishController::new(config(P1));
    resumed.restore_state(&saved).unwrap();
    assert_eq!(resumed.strategy_epoch, 11);
    assert!(!resumed.a1_strategy_due(13));
    assert!(!resumed.a1_strategy_due(20));
    assert!(resumed.a1_strategy_due(21));

    let mut legacy = saved;
    let clock_record = postcard::to_allocvec(&(11u64, Some(13u64))).unwrap();
    let node_defs = postcard::to_allocvec(&BTreeMap::<EntityId, sta_core::ContentKey>::new()).unwrap();
    let scout_draws = postcard::to_allocvec(&BTreeMap::<EntityId, bool>::new()).unwrap();
    let plan_sent = postcard::to_allocvec(&resumed.plan_sent).unwrap();
    let plan_cursor = postcard::to_allocvec(&resumed.plan_cursor).unwrap();
    let strategic = postcard::to_allocvec(&resumed.strategic).unwrap();
    let goals = postcard::to_allocvec(&resumed.goals).unwrap();
    let fleets = postcard::to_allocvec(&resumed.fleets).unwrap();
    legacy.data.truncate(legacy.data.len() - clock_record.len() - node_defs.len() - scout_draws.len() - plan_sent.len() - plan_cursor.len()
        - strategic.len() - goals.len() - fleets.len());
    legacy.version = 1;
    resumed.restore_state(&legacy).unwrap();
    assert_eq!((resumed.strategy_epoch, resumed.last_strategy_clock), (0, None));
}

struct Run {
    /// Tick the game was over at, if it was.
    won_at: Option<Tick>,
    winners: Option<Vec<PlayerId>>,
    digest: u64,
    rejected: usize,
    peak_miners: usize,
    sim: Sim,
}

/// Play until the game is over or `minutes` pass. `aip` tunes player 0.
/// Fails if the AI ever orders an attack or mining on something it cannot see.
fn play(setup: &GameSetup, aip: Option<&Aip>, minutes: u64) -> Run {
    let reg = Registry::builtin();
    let mut sim = Sim::from_setup(setup);
    start(&mut sim, setup);
    let mut ctl: Vec<_> = setup
        .players
        .iter()
        .map(|p| match (&p.control, aip, p.id) {
            (Control::Ai(n), Some(aip), P0) if n == SKIRMISH => {
                let cfg = SkirmishConfig::from_setup(setup, p.id).unwrap().with_aip(aip);
                Box::new(SkirmishController::new(cfg)) as Box<dyn sta_sim::setup::Controller>
            }
            (Control::Ai(n), ..) => reg.create_for_seat(n, setup, p.id).unwrap(),
            _ => unreachable!(),
        })
        .collect();
    let miner = setup.content.key("fx_miner").unwrap();
    let (mut events, mut rejected, mut peak_miners) = (Vec::<SimEvent>::new(), 0, 0);
    let mut won_at = None;
    // A node once seen is remembered, as a player remembers where the moon is.
    let mut ever_seen: BTreeSet<EntityId> = BTreeSet::new();
    for _ in 0..minutes * 60 * u64::from(TICK_HZ) {
        let view = sim.view();
        let mut out = Vec::new();
        for c in &mut ctl {
            c.think(&view, &events, &mut out);
        }
        ever_seen.extend(view.visible_to(P0).iter().map(|u| u.id));
        for c in &out {
            if let CommandKind::Order(Order::Attack { target, .. } | Order::Mine { node: target, .. }) = &c.kind {
                assert!(ever_seen.contains(target), "tick {}: ordered on {target:?}, which seat 0 has never seen", view.tick);
            }
        }
        let o = sim.step(&out);
        rejected += o.events.iter().filter(|e| matches!(e, SimEvent::Rejected { player, .. } if *player == P0)).count();
        events = o.events;
        peak_miners = peak_miners.max(o.view.units.iter().filter(|u| u.owner == P0 && u.def == miner).count());
        if sim.winners().is_some() {
            won_at = Some(o.view.tick);
            break;
        }
    }
    Run { won_at, winners: sim.winners(), digest: sim.digest(), rejected, peak_miners, sim }
}

#[test]
fn beats_idle_on_two_bases_within_thirty_minutes() {
    let run = play(&setup(1, sta_content::fake::db()), None, LIMIT_MINUTES);
    let t = run.won_at.expect("the AI did not finish the idle player in 30 minutes");
    eprintln!("AI-02: skirmish beats idle on two_bases at {:.2} sim minutes (tick {t})", t as f64 / f64::from(TICK_HZ) / 60.0);
    assert_eq!(run.winners, Some(vec![P0]));
    assert!(t <= LIMIT_MINUTES * 60 * u64::from(TICK_HZ));
    assert_eq!(run.rejected, 0, "every order it sent was accepted");
    assert!(run.sim.view().player(P1).unwrap().eliminated);
}

#[test]
fn the_win_is_deterministic() {
    let a = play(&setup(7, sta_content::fake::db()), None, LIMIT_MINUTES);
    let b = play(&setup(7, sta_content::fake::db()), None, LIMIT_MINUTES);
    assert!(a.won_at.is_some());
    assert_eq!((a.won_at, a.digest), (b.won_at, b.digest));
}

#[test]
fn other_seeds_win_too() {
    for seed in [2, 3] {
        let run = play(&setup(seed, sta_content::fake::db()), None, LIMIT_MINUTES);
        assert_eq!(run.winners, Some(vec![P0]), "seed {seed}");
        eprintln!("AI-02: seed {seed} won at tick {:?}", run.won_at);
    }
}

#[test]
fn the_tech_tree_gates_what_it_builds() {
    // The tree does not list the cruiser, so the sim would refuse it.
    let db = rebuilt(Some("fx_frigate 0\nfx_miner 0\nfx_yard 0\nfx_station 0\n"));
    let cruiser = db.key("fx_cruiser").unwrap();
    let frigate = db.key("fx_frigate").unwrap();
    let run = play(&setup(1, db), None, 12);
    let view = run.sim.view();
    let mine = |k| view.units.iter().filter(|u| u.owner == P0 && u.def == k).count();
    assert_eq!(mine(cruiser), 0);
    assert!(mine(frigate) >= 4, "it still builds what it may: {}", mine(frigate));
    assert_eq!(run.rejected, 0);
}

#[test]
fn an_aip_sets_the_miner_count() {
    let (aip, w) = Aip::parse("t.aip", "int min_resource_force = 2;\nint min_attack_force = 3;\n");
    assert!(w.is_empty());
    let run = play(&setup(1, sta_content::fake::db()), Some(&aip), 6);
    assert_eq!(run.peak_miners, 2);
    let default = play(&setup(1, sta_content::fake::db()), None, 6);
    assert_eq!(default.peak_miners, params::DEFAULT_MINERS);
}

#[test]
fn registry_builds_it_for_a_seat_and_lists_it() {
    let reg = Registry::builtin();
    assert!(reg.names().contains(&SKIRMISH));
    let s = setup(1, sta_content::fake::db());
    assert!(reg.create_for_seat(SKIRMISH, &s, P0).is_ok());
    // A seat not in the setup gets a controller that does nothing.
    let mut stray = reg.create_for_seat(SKIRMISH, &s, PlayerId(5)).unwrap();
    let mut out = Vec::new();
    stray.think(&Sim::from_setup(&s).view(), &[], &mut out);
    assert!(out.is_empty());
    assert!(reg.create_for_seat("nope", &s, P0).is_err());
}

#[test]
fn skirmish_presets_plan_on_distinct_ticks() {
    let s = setup(1, sta_content::fake::db());
    let reg = Registry::builtin();
    for (name, first_tick) in [(SKIRMISH_HARD, 5), (SKIRMISH, PERIOD), (SKIRMISH_EASY, 30)] {
        let mut sim = Sim::from_setup(&s);
        start(&mut sim, &s);
        let mut ai = reg.create_for_seat(name, &s, P0).unwrap();
        let mut out = Vec::new();
        while sim.view().tick < first_tick {
            ai.think(&sim.view(), &[], &mut out);
            assert!(out.is_empty(), "{name} planned before tick {first_tick}");
            sim.step(&[]);
        }
        ai.think(&sim.view(), &[], &mut out);
        assert!(!out.is_empty(), "{name} did not plan on tick {first_tick}");
    }
}

#[test]
fn config_reads_the_map() {
    let s = setup(1, sta_content::fake::db());
    let c = SkirmishConfig::from_setup(&s, P0).unwrap();
    assert_eq!(c.home.x, Fixed::from_int(-4000));
    assert_eq!(c.enemy_starts, [Vec3 { x: Fixed::from_int(4000), y: Fixed::ZERO, z: Fixed::ZERO }]);
    assert_eq!(c.nodes.len(), 1, "the moon");
    assert_eq!(c.race, "fx");
}

#[test]
fn asteroid_scenery_is_not_a_mining_destination() {
    let fake = sta_content::fake::db();
    let mut builder = ContentDb::builder().profile(fake.profile()).features(fake.features().clone());
    for weapon in fake.weapons() { builder = builder.weapon(weapon.clone()); }
    for unit in fake.units() { builder = builder.unit(unit.clone()); }
    // Roots builds asteroid-belt scenery on the latinum nebula class.
    let scenery = sta_content::UnitDef::new("fx_scenery", "latinum");
    let mut ore = sta_content::UnitDef::new("fx_ore", "asteroid");
    ore.resource = Some(2);
    assert!(!EntityKind::mineable_def(&scenery));
    assert!(EntityKind::mineable_def(&ore));
    let mut s = setup(1, builder.unit(scenery).unit(ore).build().unwrap());
    let map = Arc::make_mut(&mut s.map);
    let placed = |odf: &str, x: i32| sta_content::MapObject {
        odf: odf.into(), owner: None,
        pos: Vec3 { x: Fixed::from_int(x), ..Vec3::ZERO },
        heading: (Fixed::ZERO, Fixed::ONE), label: None, initial: None,
    };
    let ore_at = placed("fx_ore", 2_000);
    map.objects.extend([placed("fx_scenery", 1_000), ore_at.clone()]);
    let config = SkirmishConfig::from_setup(&s, P0).unwrap();
    assert_eq!(config.nodes.len(), 2, "the original moon and the ore asteroid");
    assert!(config.nodes.contains(&ore_at.pos));
}

#[test]
fn fleet_ops_rig_chooses_a_clear_approach_to_a_legal_site() {
    let fake = sta_content::fake::db();
    let mut db = ContentDb::builder().profile(sta_content::Profile::Fo4);
    for weapon in fake.weapons() { db = db.weapon(weapon.clone()); }
    for def in fake.units() {
        let mut def = def.clone();
        if def.odf == "fx_station" { def.radius = Fixed::from_int(120); }
        db = db.unit(def);
    }
    let mut rig = sta_content::UnitDef::new("fx_rig", "constructionrig");
    rig.radius = Fixed::from_int(30);
    let mut setup = setup(7, db.unit(rig).build().unwrap());
    let map = Arc::make_mut(&mut setup.map);
    let place = |odf: &str, x: i32| sta_content::MapObject {
        odf: odf.into(), owner: Some(0), pos: Vec3 { x: Fixed::from_int(x), ..Vec3::ZERO },
        heading: (Fixed::ZERO, Fixed::ONE), label: None, initial: None,
    };
    map.regions.retain(|region| region.kind != sta_content::RegionKind::Nebula);
    map.objects = vec![place("fx_rig", -350), place("fx_station", 0)];
    let mut cfg = SkirmishConfig::from_setup(&setup, P0).unwrap();
    cfg.home = Vec3::ZERO;
    let ai = SkirmishController::new(cfg);
    let sim = Sim::from_setup(&setup);
    let view = sim.view();
    let builder = view.units.iter().find(|u| u.def == setup.content.key("fx_rig").unwrap()).unwrap().id;
    let product = setup.content.key("fx_station").unwrap();
    // The first free point of the grid lies behind the station, seen from the rig; the one taken does not.
    use sta_sim::production::site;
    let (db, rig, station) = (&setup.content, view.unit(builder).unwrap(), view.units.iter().find(|u| u.def == product).unwrap());
    let crosses = |at| site::station_blocks_approach(rig.pos, at, station.pos, Fixed::from_int(120), Fixed::from_int(30));
    let stands = |at| site::check_candidate(Some(&setup.map.bounds), site::candidate(db, product, at, site::FORWARD, view.attrs.map_depth),
        view.units.iter().filter(|u| u.id != builder).filter_map(|u| site::obstacle(db, u.def, u.pos, u.heading, view.attrs.map_depth))).is_ok();
    let on_grid = |(x, z): (i32, i32)| Vec3 { x: Fixed::from_int(x * station_sites::STEP), y: Fixed::ZERO, z: Fixed::from_int(z * station_sites::STEP) };
    let expected = station_sites::cells().map(on_grid).enumerate().find(|&(_, at)| stands(at) && !crosses(at)).unwrap();
    assert!(station_sites::cells().map(on_grid).any(|at| stands(at) && crosses(at)), "the setting tests nothing");
    assert_eq!(site_at_home(&ai, &view, builder, product), Some(expected));
}

#[test]
fn fleet_ops_rig_avoids_the_rotated_footprint_of_an_existing_station() {
    let mut product = sta_content::UnitDef::new("fx_yard", "shipyard");
    product.hull = Fixed::from_int(100);
    let mut blocker = sta_content::UnitDef::new("fx_blocker", "starbase");
    blocker.hull = Fixed::from_int(100);
    blocker.repair_bounds = Some(sta_content::repair_geometry::RepairBounds {
        min: Vec3::from_f32([-210.0, -5.0, -10.0]),
        max: Vec3::from_f32([20.0, 5.0, 10.0]),
    });
    let mut rig = sta_content::UnitDef::new("fx_rig", "constructionrig");
    rig.hull = Fixed::from_int(100);
    rig.movement = sta_content::MoveStats::from_f32(100.0, 1.0, 1.0, 1.0, 0.2);
    rig.build.list = vec![DefRef::new("fx_yard")];
    let db = ContentDb::builder().profile(sta_content::Profile::Fo4)
        .unit(rig).unit(product).unit(blocker).build().unwrap();
    let rules = db.rules().clone().with_a2fo_station_rotation(true);
    let mut setup = setup(7, db.with_rules(rules));
    let map = Arc::make_mut(&mut setup.map);
    let place = |odf: &str, pos, heading| sta_content::MapObject {
        odf: odf.into(), owner: Some(0), pos, heading, label: None, initial: None,
    };
    map.regions.retain(|region| region.kind != sta_content::RegionKind::Nebula);
    map.objects = vec![
        place("fx_rig", Vec3::from_f32([50.0, 0.0, 0.0]), (Fixed::ZERO, Fixed::ONE)),
        place("fx_blocker", Vec3::from_f32([550.0, 0.0, 170.0]), (-Fixed::ONE, Fixed::ZERO)),
    ];
    let mut cfg = SkirmishConfig::from_setup(&setup, P0).unwrap();
    cfg.home = Vec3::from_f32([50.0, 0.0, 0.0]);
    let ai = SkirmishController::new(cfg);
    let mut sim = Sim::from_setup(&setup);
    let view = sim.view();
    let builder = view.units.iter().find(|u| u.def == setup.content.key("fx_rig").unwrap()).unwrap().id;
    let what = setup.content.key("fx_yard").unwrap();
    let request = |at| Command { player: P0, seq: 1, kind: CommandKind::Order(Order::Build {
        builder, what, at: Some(at),
    }) };
    let old = sim.step(&[request(Vec3::from_f32([550.0, 0.0, 0.0]))]);
    assert!(old.events.iter().any(|event| matches!(event, SimEvent::Rejected { .. })));
    let (_, at) = site_at_home(&ai, &view, builder, what).unwrap();
    let admitted = sim.step(&[Command { seq: 2, ..request(at) }]);
    assert!(!admitted.events.iter().any(|event| matches!(event, SimEvent::Rejected { .. })));
    assert!(sim.production_view().iter().any(|row| {
        row.builder == builder && row.site.as_ref().is_some_and(|site| site.pos == at)
    }));
}

/// A station standing high above the first site blocks it unless the match is on the deep map depth,
/// where only what is within the site's vertical band does; the rig's search takes the depth from the
/// view, as the sim and the placement ghost do.
#[test]
fn a_rig_searches_the_sites_the_deep_map_depth_leaves_open() {
    use sta_content::MapDepth;
    let mut product = sta_content::UnitDef::new("fx_yard", "shipyard");
    product.hull = Fixed::from_int(100);
    let mut blocker = sta_content::UnitDef::new("fx_blocker", "shipyard");
    blocker.hull = Fixed::from_int(100);
    blocker.repair_bounds = Some(sta_content::repair_geometry::RepairBounds {
        min: Vec3::from_f32([-100.0, -5.0, -100.0]),
        max: Vec3::from_f32([100.0, 5.0, 100.0]),
    });
    let mut rig = sta_content::UnitDef::new("fx_rig", "constructionrig");
    rig.hull = Fixed::from_int(100);
    rig.movement = sta_content::MoveStats::from_f32(100.0, 1.0, 1.0, 1.0, 0.2);
    rig.build.list = vec![DefRef::new("fx_yard")];
    let db = ContentDb::builder().profile(sta_content::Profile::Sta2Classic).unit(rig).unit(product).unit(blocker).build().unwrap();
    let mut setup = setup(7, db);
    map_no_nebulae(&mut setup);
    let mut cfg = SkirmishConfig::from_setup(&setup, P0).unwrap();
    cfg.home = Vec3::ZERO;
    let ai = SkirmishController::new(cfg);
    let first = Vec3::ZERO; // the base's middle, the grid's first point
    let place = |odf: &str, pos| sta_content::MapObject {
        odf: odf.into(), owner: Some(0), pos, heading: (Fixed::ZERO, Fixed::ONE), label: None, initial: None,
    };
    Arc::make_mut(&mut setup.map).objects = vec![
        place("fx_rig", Vec3::from_f32([950.0, 0.0, 0.0])),
        place("fx_blocker", Vec3 { y: Fixed::from_int(1_000), ..first }),
    ];
    for (depth, blocked) in [(MapDepth::Normal, true), (MapDepth::Skinny, true), (MapDepth::Deep, false)] {
        setup.options.map_depth = depth;
        let mut sim = Sim::from_setup(&setup);
        let view = sim.view();
        let builder = view.units.iter().find(|u| u.def == setup.content.key("fx_rig").unwrap()).unwrap().id;
        let what = setup.content.key("fx_yard").unwrap();
        let (n, at) = site_at_home(&ai, &view, builder, what).unwrap();
        assert_eq!(n > 0, blocked, "{depth:?}");
        let out = sim.step(&[Command { player: P0, seq: 1, kind: CommandKind::Order(Order::Build { builder, what, at: Some(at) }) }]);
        assert!(!out.events.iter().any(|event| matches!(event, SimEvent::Rejected { .. })), "{depth:?}: the sim takes the site the AI chose");
        let again = sim.step(&[Command { player: P0, seq: 2, kind: CommandKind::Order(Order::Build { builder, what, at: Some(first) }) }]);
        assert_eq!(again.events.iter().any(|event| matches!(event, SimEvent::Rejected { .. })), blocked, "{depth:?}: the sim refuses what the AI skipped");
    }
}

/// The first point for `what` in the search round the seat's start.
fn site_at_home(ai: &SkirmishController, view: &WorldView, builder: EntityId, what: ContentKey) -> Option<(usize, Vec3)> {
    ai.construction_site(view, builder, what, ai.cfg.home, &Default::default())
}

fn map_no_nebulae(setup: &mut GameSetup) {
    Arc::make_mut(&mut setup.map).regions.retain(|region| region.kind != sta_content::RegionKind::Nebula);
}

#[test]
fn fleet_ops_rig_site_search_skips_the_nebula_square_the_sim_refuses() {
    let mut product = sta_content::UnitDef::new("fx_yard", "shipyard");
    product.hull = Fixed::from_int(100);
    let mut rig = sta_content::UnitDef::new("fx_rig", "constructionrig");
    rig.hull = Fixed::from_int(100);
    rig.movement = sta_content::MoveStats::from_f32(100.0, 1.0, 1.0, 1.0, 0.2);
    rig.build.list = vec![DefRef::new("fx_yard")];
    let db = ContentDb::builder().profile(sta_content::Profile::Fo4).unit(rig).unit(product).build().unwrap();
    let mut setup = setup(7, db);
    let map = Arc::make_mut(&mut setup.map);
    // The fake map's nebula blocks the square from 1800 to 4200 along z; the base's middle is inside it.
    map.objects = vec![sta_content::MapObject {
        odf: "fx_rig".into(), owner: Some(0), pos: Vec3::ZERO, heading: (Fixed::ZERO, Fixed::ONE),
        label: None, initial: None,
    }];
    let mut cfg = SkirmishConfig::from_setup(&setup, P0).unwrap();
    cfg.home = Vec3 { z: Fixed::from_int(1900), ..Vec3::ZERO };
    let ai = SkirmishController::new(cfg);
    let mut sim = Sim::from_setup(&setup);
    let view = sim.view();
    let builder = view.units.iter().find(|u| u.def == setup.content.key("fx_rig").unwrap()).unwrap().id;
    let what = setup.content.key("fx_yard").unwrap();
    let (index, at) = site_at_home(&ai, &view, builder, what).unwrap();
    assert!(index > 0, "the first point lies inside the nebula's square");
    let result = sim.step(&[Command { player: P0, seq: 1, kind: CommandKind::Order(Order::Build {
        builder, what, at: Some(at),
    }) }]);
    assert!(!result.events.iter().any(|event| matches!(event, SimEvent::Rejected { .. })));
}

/// The search asks the sim's `beneficialBuildForce` rule: it finds a site near a listed object of its own and none
/// where there is no such object; the build list then goes on to the row that brings one. Invented content.
#[test]
fn a_rig_builds_a_forced_station_only_where_the_sim_lets_it() {
    for (profile, relay_stands) in [(Profile::Fo3, true), (Profile::Fo4, true), (Profile::Fo4, false)] {
        let mut product = sta_content::UnitDef::new("fx_yard", "shipyard");
        product.hull = Fixed::from_int(100);
        let text = "classLabel = \"shipyard\"\nbeneficialBuild = \"fx_relay\"\nbeneficialBuildRadius = 600\nbeneficialBuildForce = 1\n";
        let (loaded, _) = sta_content::odf::load_with(profile, &Default::default(), &["fx_yard".to_owned()], &mut |_, layer| (layer == 0).then(|| text.to_owned())).unwrap();
        product.raw = loaded.unit(loaded.key("fx_yard").unwrap()).unwrap().raw.clone();
        let mut relay = sta_content::UnitDef::new("fx_relay", "starbase");
        relay.hull = Fixed::from_int(100);
        let mut rig = sta_content::UnitDef::new("fx_rig", "constructionrig");
        rig.hull = Fixed::from_int(100);
        rig.movement = sta_content::MoveStats::from_f32(100.0, 1.0, 1.0, 1.0, 0.2);
        rig.build.list = ["fx_yard", "fx_relay"].map(DefRef::new).to_vec();
        let db = ContentDb::builder().profile(profile).unit(rig).unit(product).unit(relay).build().unwrap();
        let mut setup = setup(7, db);
        map_no_nebulae(&mut setup);
        let object = |odf: &str, x| sta_content::MapObject {
            odf: odf.into(), owner: Some(0), pos: Vec3 { x: Fixed::from_int(x), ..Vec3::ZERO },
            heading: (Fixed::ZERO, Fixed::ONE), label: None, initial: None,
        };
        let mut objects = vec![object("fx_rig", -300)];
        if relay_stands {
            objects.push(object("fx_relay", 900));
        }
        Arc::make_mut(&mut setup.map).objects = objects;
        let mut cfg = SkirmishConfig::from_setup(&setup, P0).unwrap();
        cfg.home = Vec3::ZERO;
        cfg.params.miners = 0;
        cfg.params.build_list = ["fx_yard", "fx_relay"].map(|name| BuildItem {
            unit: name.into(), count: Fixed::ONE, base: None, max: None, tech_level: None,
        }).to_vec();
        let mut ai = SkirmishController::new(cfg);
        let mut sim = Sim::from_setup(&setup);
        let view = sim.view();
        let key = |odf| setup.content.key(odf).unwrap();
        let builder = view.units.iter().find(|u| u.def == key("fx_rig")).unwrap().id;
        let what = key("fx_yard");
        let found = site_at_home(&ai, &view, builder, what);
        assert_eq!(found.is_some(), relay_stands, "{profile:?}");
        let mut out = Vec::new();
        ai.think_as(&view, &[], &mut out, Think::FullNow);
        let ordered: Vec<_> = out.iter().filter_map(|c| match c.kind { CommandKind::Order(Order::Build { what, .. }) => Some(what), _ => None }).collect();
        assert_eq!(ordered, [key(if relay_stands { "fx_yard" } else { "fx_relay" })], "{profile:?}: the list goes on");
        let Some((index, at)) = found else { continue };
        assert!(index > 0, "{profile:?}: the base's middle is too far from the relay");
        let result = sim.step(&[Command { player: P0, seq: 1, kind: CommandKind::Order(Order::Build { builder, what, at: Some(at) }) }]);
        assert!(!result.events.iter().any(|event| matches!(event, SimEvent::Rejected { .. })), "{profile:?}");
    }
}

/// A `footprintAligned` station (Fleet Operations 4, Roots): the computer tests and reserves the snapped site, the
/// point the sim builds at. Invented content.
#[test]
fn a_rig_tests_and_reserves_the_snapped_site_of_an_aligned_station() {
    use sta_sim::production::site;
    for profile in [sta_content::Profile::FleetOps4, sta_content::Profile::Fo4] {
        let mut product = sta_content::UnitDef::new("fx_yard", "shipyard");
        product.hull = Fixed::from_int(100);
        let names = ["fx_yard".to_owned()];
        let (loaded, _) = sta_content::odf::load_with(profile, &Default::default(), &names, &mut |_, layer| {
            (layer == 0).then(|| "classLabel = \"shipyard\"\nfootprintAligned = 1\n".to_owned())
        }).unwrap();
        product.raw = Arc::clone(&loaded.unit(loaded.key("fx_yard").unwrap()).unwrap().raw);
        let mut rig = sta_content::UnitDef::new("fx_rig", "constructionrig");
        rig.hull = Fixed::from_int(100);
        rig.movement = sta_content::MoveStats::from_f32(100.0, 1.0, 1.0, 1.0, 0.2);
        rig.build.list = vec![DefRef::new("fx_yard")];
        let db = ContentDb::builder().profile(profile).unit(rig).unit(product).build().unwrap();
        let mut setup = setup(7, db);
        let map = Arc::make_mut(&mut setup.map);
        map.regions.clear();
        map.objects = vec![sta_content::MapObject {
            odf: "fx_rig".into(), owner: Some(0), pos: Vec3::ZERO, heading: (Fixed::ZERO, Fixed::ONE),
            label: None, initial: None,
        }];
        let mut cfg = SkirmishConfig::from_setup(&setup, P0).unwrap();
        cfg.home = Vec3::from_f32([7.0, 0.0, 3.0]);
        let ai = SkirmishController::new(cfg);
        let mut sim = Sim::from_setup(&setup);
        let view = sim.view();
        let builder = view.units.iter().find(|u| u.def == setup.content.key("fx_rig").unwrap()).unwrap().id;
        let what = setup.content.key("fx_yard").unwrap();
        let (index, at) = site_at_home(&ai, &view, builder, what).unwrap();
        let (x, z) = station_sites::cells().nth(index).unwrap();
        let raw = Vec3 { x: Fixed::from_int(7 + x * station_sites::STEP), y: Fixed::ZERO, z: Fixed::from_int(3 + z * station_sites::STEP) };
        assert_ne!(at, raw, "{profile:?}: off the placement grid");
        assert_eq!(at, site::aligned(&setup.content, what, raw), "{profile:?}");
        let result = sim.step(&[Command { player: P0, seq: 1, kind: CommandKind::Order(Order::Build {
            builder, what, at: Some(at),
        }) }]);
        assert!(!result.events.iter().any(|event| matches!(event, SimEvent::Rejected { .. })), "{profile:?}");
        assert!(sim.production_view().iter().any(|row| row.site.as_ref().is_some_and(|site| site.pos == at)), "{profile:?}");
    }
}

/// Two craft that can turn into a station, of which the computer wants one.
struct Hive {
    ai: SkirmishController,
    sim: Sim,
    events: Vec<SimEvent>,
    orders: Vec<EntityId>,
    seq: u32,
    /// The craft the view shows as the other player's: the sim changes the owner of such a craft by boarding only.
    captured: Option<EntityId>,
}

impl Hive {
    fn new(profile: sta_content::Profile) -> Self {
        let mut hive = sta_content::UnitDef::new("fx_hive", "starbase");
        (hive.hull, hive.is_starbase, hive.build.ticks) = (Fixed::from_int(100), true, 2 * RIG_TIMEOUT);
        let mut embryo = sta_content::UnitDef::new("fx_embryo", "evolver");
        embryo.hull = Fixed::from_int(100);
        embryo.movement = sta_content::MoveStats::from_f32(140.0, 1.0, 1.0, 1.0, 0.2);
        embryo.build.list = vec![DefRef::new("fx_hive")];
        let db = ContentDb::builder().profile(profile).unit(hive).unit(embryo).build().unwrap();
        let mut setup = setup(7, db);
        let place = |x| sta_content::MapObject {
            odf: "fx_embryo".into(), owner: Some(0), pos: Vec3::from_f32([x, 0.0, 0.0]), heading: (Fixed::ZERO, Fixed::ONE),
            label: None, initial: None,
        };
        let map = Arc::make_mut(&mut setup.map);
        map.regions.clear();
        map.objects = vec![place(-300.0), place(300.0)];
        let mut cfg = SkirmishConfig::from_setup(&setup, P0).unwrap();
        cfg.home = Vec3::ZERO;
        cfg.params.build_list = vec![BuildItem { unit: "fx_hive".into(), count: Fixed::ONE, base: None, max: None, tech_level: None }];
        Self { ai: SkirmishController::new(cfg), sim: Sim::from_setup(&setup), events: Vec::new(), orders: Vec::new(), seq: 1 << 30, captured: None }
    }

    /// Runs `ticks`, or until a craft starts to turn if `start`.
    fn run(&mut self, ticks: Tick, start: bool) {
        for _ in 0..ticks {
            let (mut view, mut out) = (self.sim.view(), Vec::new());
            for unit in Arc::make_mut(&mut view).units.iter_mut().filter(|u| Some(u.id) == self.captured) {
                unit.owner = PlayerId(1);
            }
            self.ai.think(&view, &self.events, &mut out);
            self.orders.extend(out.iter().filter_map(|c| match c.kind {
                CommandKind::Order(Order::Build { builder, .. }) => Some(builder),
                _ => None,
            }));
            self.events = self.sim.step(&out).events;
            if start && self.events.iter().any(|e| matches!(e, SimEvent::BuildStarted { .. })) { return; }
        }
        assert!(!start, "no craft started to turn");
    }

    fn command(&mut self, kind: CommandKind) {
        self.seq += 1;
        let player = if matches!(kind, CommandKind::Edit(_)) { PlayerId::SCRIPT } else { P0 };
        let events = self.sim.step(&[Command { player, seq: self.seq, kind }]).events;
        self.events.extend(events);
    }
}

const HIVE_PROFILES: [sta_content::Profile; 5] = {
    use sta_content::Profile;
    [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4]
};

/// A craft that is turning into a station gets no second order, however long it takes, and the coming station counts:
/// a second craft is not sent to build the same. Invented content.
#[test]
fn a_craft_that_is_turning_into_a_station_is_left_at_it() {
    for profile in HIVE_PROFILES {
        let mut game = Hive::new(profile);
        game.run(3 * RIG_TIMEOUT, false);
        let hives = game.sim.view().units.iter().filter(|u| u.def == game.ai.cfg.content.key("fx_hive").unwrap()).count();
        assert_eq!((game.orders.len(), hives), (1, 1), "{profile:?}: orders, stations");
    }
}

/// The coming station counts no longer once the craft that was turning into it is lost, captured or stopped: the
/// computer orders the station again, long before a forgotten job would run out. Invented content.
#[test]
fn a_station_counts_no_longer_once_its_craft_stops_turning_into_a_station() {
    for profile in HIVE_PROFILES {
        for end in ["lost", "captured", "stopped"] {
            let mut game = Hive::new(profile);
            game.run(RIG_TIMEOUT, true);
            game.run(100, false);
            let [craft] = game.orders[..] else { panic!("{profile:?}: {:?}", game.orders) };
            match end {
                "lost" => game.command(CommandKind::Edit(Edit::Kill(craft))),
                "captured" => game.captured = Some(craft),
                _ => game.command(CommandKind::Order(Order::Stop { units: vec![craft] })),
            }
            game.run(RIG_TIMEOUT / 10, false);
            assert_eq!(game.orders.len(), 2, "{profile:?}: {end}: one new order");
        }
    }
}

/// A craft that is turning into a station keeps that station's room: the computer searches past it, as the sim refuses a
/// site there. Before it starts to turn the site is free. Invented content.
#[test]
fn a_rig_searches_past_a_craft_that_is_turning_into_a_station() {
    use sta_content::Profile;
    for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let mut product = sta_content::UnitDef::new("fx_yard", "shipyard");
        product.hull = Fixed::from_int(100);
        let mut hive = sta_content::UnitDef::new("fx_hive", "starbase");
        (hive.hull, hive.is_starbase) = (Fixed::from_int(100), true);
        hive.launch = Some(sta_content::def::LaunchPoint {
            offset: (Fixed::ZERO, Fixed::ZERO), height: Fixed::ZERO, dir: (Fixed::ZERO, Fixed::ONE), clear: Fixed::from_int(200), node: None,
        });
        // The standing station's model box is wider than the room the coming one keeps.
        hive.repair_bounds = Some(sta_content::repair_geometry::RepairBounds {
            min: Vec3::from_f32([-700.0, 0.0, -700.0]), max: Vec3::from_f32([700.0, 10.0, 700.0]),
        });
        hive.build.ticks = 600;
        let mut embryo = sta_content::UnitDef::new("fx_embryo", "evolver");
        (embryo.hull, embryo.radius) = (Fixed::from_int(100), Fixed::from_int(10));
        embryo.build.list = vec![DefRef::new("fx_hive")];
        let mut rig = sta_content::UnitDef::new("fx_rig", "constructionrig");
        rig.hull = Fixed::from_int(100);
        rig.movement = sta_content::MoveStats::from_f32(100.0, 1.0, 1.0, 1.0, 0.2);
        rig.build.list = vec![DefRef::new("fx_yard")];
        let db = ContentDb::builder().profile(profile).unit(rig).unit(product).unit(hive).unit(embryo).build().unwrap();
        let mut setup = setup(7, db);
        let place = |odf: &str, pos| sta_content::MapObject {
            odf: odf.into(), owner: Some(0), pos, heading: (Fixed::ZERO, Fixed::ONE), label: None, initial: None,
        };
        let mut cfg = SkirmishConfig::from_setup(&setup, P0).unwrap();
        cfg.home = Vec3::ZERO;
        let first = match station_sites::SiteSearch::of(profile) {
            station_sites::SiteSearch::Grid => cfg.home,
            station_sites::SiteSearch::Rings => SkirmishController::new(cfg.clone()).site(0),
        };
        let map = Arc::make_mut(&mut setup.map);
        map.regions.clear();
        // Beside the site, clear of the craft itself but not of the station it becomes.
        map.objects = vec![
            place("fx_rig", Vec3::from_f32([-900.0, 0.0, -900.0])),
            place("fx_embryo", Vec3 { x: first.x + Fixed::from_int(150), ..first }),
        ];
        // The controller must know the same map as the sim.
        cfg.map = Some(Arc::clone(&setup.map));
        let mut ai = SkirmishController::new(cfg);
        let mut sim = Sim::from_setup(&setup);
        let unit = |view: &WorldView, odf| view.units.iter().find(|u| u.def == setup.content.key(odf).unwrap()).unwrap().id;
        let view = sim.view();
        let (builder, embryo) = (unit(&view, "fx_rig"), unit(&view, "fx_embryo"));
        let what = setup.content.key("fx_yard").unwrap();
        assert_eq!(site_at_home(&ai, &view, builder, what), Some((0, first)), "{profile:?}: free before the craft turns");
        let build = |seq, builder, what, at| Command { player: P0, seq, kind: CommandKind::Order(Order::Build { builder, what, at }) };
        let refused = |out: &sta_sim::TickOutput| out.events.iter().any(|event| matches!(event, SimEvent::Rejected { .. }));
        assert!(!refused(&sim.step(&[build(1, embryo, setup.content.key("fx_hive").unwrap(), Some(view.unit(embryo).unwrap().pos))])), "{profile:?}");
        for _ in 0..30 { sim.step(&[]); }
        let view = sim.view();
        assert!(view.producer(embryo).is_some_and(|row| row.building.is_some()), "{profile:?}: the craft is turning");
        assert!(refused(&sim.step(&[build(2, builder, what, Some(first))])), "{profile:?}: the sim refuses the site beside it");
        let (index, at) = site_at_home(&ai, &view, builder, what).unwrap();
        assert!(index > 0, "{profile:?}: the computer searches past it");
        // The planner counts the craft as at its job while it orders; that takes no more room.
        ai.rig_jobs.insert(embryo, (setup.content.key("fx_hive").unwrap(), view.tick, view.unit(embryo).unwrap().pos));
        assert_eq!(site_at_home(&ai, &view, builder, what), Some((index, at)), "{profile:?}: the same room during a plan");
        assert!(!refused(&sim.step(&[build(3, builder, what, Some(at))])), "{profile:?}: the sim takes the site the computer chose");
    }
}

#[test]
fn welding_rigs_are_skipped_until_the_building_flag_clears() {
    let fake = sta_content::fake::db();
    let mut rig = sta_content::UnitDef::new("fx_rig", "craft");
    rig.race = "fx".into();
    rig.class.0 = "constructionrig".into();
    rig.build.list = vec![DefRef::new("fx_station")];
    let mut b = ContentDb::builder().profile(fake.profile()).features(fake.features().clone());
    for w in fake.weapons() {
        b = b.weapon(w.clone());
    }
    for u in fake.units() {
        b = b.unit(u.clone());
    }
    let db = Arc::new(b.unit(rig).build().unwrap());
    let rig_key = db.key("fx_rig").unwrap();
    let station_key = db.key("fx_station").unwrap();
    let mut cfg = SkirmishConfig {
        player: P0,
        race: "fx".into(),
        content: db,
        home: Vec3::ZERO,
        enemy_starts: Vec::new(),
        nodes: Vec::new(),
        map: None,
        seed: 1,
        params: Params::default(),
    };
    cfg.params.build_list = vec![BuildItem {
        unit: "fx_station".into(),
        count: Fixed::from_int(2),
        base: None,
        max: None,
        tech_level: None,
    }];
    let me = PlayerView { crew: None,
        id: P0,
        team: TeamId(0),
        resources: vec![Fixed::from_int(10_000); 4],
        officers: [Fixed::ZERO; 2],
        eliminated: false,
        relations: Vec::new(),
    };
    let rig_view = |id, building| sta_sim::view::UnitView {
        id: EntityId(id),
        def: rig_key,
        owner: P0,
        pos: Vec3::ZERO,
        heading: (Fixed::ONE, Fixed::ZERO),
        speed: Fixed::ZERO,
        hull: [Fixed::ONE; 2],
        shields: [[Fixed::ZERO; 2]; 4],
        crew: None,
        energy: None, autonomy: None,
        flags: sta_sim::view::UnitFlags::SELECTABLE.with(sta_sim::view::UnitFlags::BUILDING, building),
        progress: None,
    };
    let run = |units| {
        let view = WorldView { units, ..WorldView::default() };
        let mut ai = SkirmishController::new(cfg.clone());
        let mut out = Vec::new();
        ai.plan(&view, &me, &mut out, true);
        out
    };
    let builds = |out: &[Command]| {
        out.iter().filter_map(|c| match &c.kind {
            CommandKind::Order(Order::Build { builder, what, .. }) => Some((*builder, *what)),
            _ => None,
        }).collect::<Vec<_>>()
    };

    // Its own units count even when the view shows them to no one (`hidden = 1`
    // helpers that are tech-tree prerequisites): it plans from `units`.
    let unseen = WorldView { units: vec![rig_view(1, false)], visibility: vec![(P0, Vec::new())], ..WorldView::default() };
    let mut ai = SkirmishController::new(cfg.clone());
    let mut out = Vec::new();
    ai.plan(&unseen, &me, &mut out, true);
    assert_eq!(builds(&out), [(EntityId(1), station_key)], "an own unit outside the visible set still counts");

    assert!(builds(&run(vec![rig_view(1, true)])).is_empty(), "a welding rig must not receive another build order");
    assert_eq!(builds(&run(vec![rig_view(1, true), rig_view(2, false)])), [(EntityId(2), station_key)]);
    assert_eq!(builds(&run(vec![rig_view(1, false)])), [(EntityId(1), station_key)], "the rig is available again once BUILDING clears");
}

#[test]
fn empty_aip_builds_only_an_available_miner_station_prerequisite_once() {
    let fake = sta_content::fake::db();
    let mut base = fake.unit(fake.key("fx_station").unwrap()).unwrap().clone();
    base.build.list = vec![DefRef::new("fx_miner"), DefRef::new("fx_frigate")];
    base.build.ticks = 30;
    let mut rig = sta_content::UnitDef::new("fx_rig", "constructionrig");
    rig.race = "fx".into();
    rig.movement = sta_content::MoveStats::from_f32(140.0, 1.0, 1.0, 1.0, 0.2);
    rig.hull = Fixed::from_int(100);
    rig.build.list = vec![DefRef::new("fx_decoy"), DefRef::new("fx_refinery")];
    let mut refinery = sta_content::UnitDef::new("fx_refinery", "mining");
    refinery.race = "fx".into();
    refinery.hull = Fixed::from_int(100);
    refinery.build.cost = vec![Fixed::from_int(200)];
    refinery.build.ticks = 30;
    let mut decoy = sta_content::UnitDef::new("fx_decoy", "mining");
    decoy.race = "fx".into();
    decoy.build.cost = vec![Fixed::from_int(1)];
    let (tree, warnings) = TechTree::parse(
        "miner.tt",
        "fx_station 0\nfx_rig 0\nfx_miner 1 fx_refinery\nfx_frigate 0\nfx_refinery 0\nfx_decoy 0\n",
    );
    assert!(warnings.is_empty(), "{warnings:?}");
    let mut builder = ContentDb::builder().profile(fake.profile()).features(fake.features().clone()).tech_tree(tree);
    for weapon in fake.weapons() {
        builder = builder.weapon(weapon.clone());
    }
    for unit in fake.units() {
        let mut unit = if unit.odf == "fx_station" { base.clone() } else { unit.clone() };
        if unit.odf == "fx_miner" {
            unit.build.ticks = 30;
            unit.build.cost = vec![Fixed::from_int(100)];
        }
        if unit.odf == "fx_frigate" {
            unit.build.cost = vec![Fixed::from_int(150)];
        }
        builder = builder.unit(unit);
    }
    let db = Arc::new(builder.unit(rig).unit(refinery).unit(decoy).build().unwrap());
    let key = |name| db.key(name).unwrap();
    let mut cfg = SkirmishConfig {
        player: P0,
        race: "fx".into(),
        content: Arc::clone(&db),
        home: Vec3::ZERO,
        enemy_starts: Vec::new(),
        nodes: Vec::new(),
        map: None,
        seed: 1,
        params: Params::default(),
    };
    let me = PlayerView {
        crew: None,
        id: P0,
        team: TeamId(0),
        resources: vec![Fixed::from_int(1000); 4],
        officers: [Fixed::ZERO; 2],
        eliminated: false,
        relations: Vec::new(),
    };
    let unit = |id, def| sta_sim::view::UnitView {
        id: EntityId(id),
        def,
        owner: P0,
        pos: Vec3::ZERO,
        heading: (Fixed::ONE, Fixed::ZERO),
        speed: Fixed::ZERO,
        hull: [Fixed::ONE; 2],
        shields: [[Fixed::ZERO; 2]; 4],
        crew: None,
        energy: None,
        autonomy: None,
        flags: sta_sim::view::UnitFlags::SELECTABLE,
        progress: None,
    };
    let view = WorldView { units: vec![unit(1, key("fx_station")), unit(2, key("fx_rig")), unit(3, key("fx_rig"))], ..WorldView::default() };
    let builds = |out: &[Command]| out.iter().filter_map(|c| match c.kind {
        CommandKind::Order(Order::Build { builder, what, .. }) => Some((builder, what)),
        _ => None,
    }).collect::<Vec<_>>();

    let mut ai = SkirmishController::new(cfg.clone());
    let mut out = Vec::new();
    ai.plan(&view, &me, &mut out, true);
    assert_eq!(builds(&out), [(EntityId(2), key("fx_refinery"))], "the decoy is cheaper but does not unlock mining");
    let scarce = PlayerView { resources: vec![Fixed::from_int(200); 4], ..me.clone() };
    let mut scarce_ai = SkirmishController::new(cfg.clone());
    out.clear();
    scarce_ai.plan(&view, &scarce, &mut out, true);
    assert_eq!(builds(&out), [(EntityId(2), key("fx_refinery"))], "the yard must save station funds instead of buying a warship");
    out.clear();
    ai.plan(&view, &me, &mut out, true);
    assert!(builds(&out).is_empty(), "the in-flight rig job prevents duplicate construction and preserves miner funds");

    cfg.params.build_list = vec![BuildItem { unit: "fx_decoy".into(), count: Fixed::ONE, base: None, max: None, tech_level: None }];
    let mut ai = SkirmishController::new(cfg.clone());
    out.clear();
    ai.plan(&view, &me, &mut out, true);
    assert_eq!(builds(&out), [(EntityId(1), key("fx_frigate")), (EntityId(2), key("fx_decoy"))], "an explicit AIP row retains its policy");

    let (locked_tree, warnings) = TechTree::parse(
        "multi-level.tt",
        "fx_station 0\nfx_rig 0\nfx_miner 1 fx_refinery\nfx_frigate 0\nfx_refinery 1 fx_gate\nfx_decoy 0\nfx_gate 0\n",
    );
    assert!(warnings.is_empty(), "{warnings:?}");
    let mut gate = sta_content::UnitDef::new("fx_gate", "mining");
    gate.race = "fx".into();
    let mut locked_builder = ContentDb::builder()
        .profile(cfg.content.profile())
        .features(cfg.content.features().clone())
        .tech_tree(locked_tree)
        .unit(gate);
    for weapon in cfg.content.weapons() {
        locked_builder = locked_builder.weapon(weapon.clone());
    }
    for unit in cfg.content.units() {
        locked_builder = locked_builder.unit(unit.clone());
    }
    let mut locked_cfg = cfg.clone();
    locked_cfg.params.build_list.clear();
    locked_cfg.content = Arc::new(locked_builder.build().unwrap());
    let locked_view = WorldView {
        units: vec![
            unit(1, locked_cfg.content.key("fx_station").unwrap()),
            unit(2, locked_cfg.content.key("fx_rig").unwrap()),
        ],
        ..WorldView::default()
    };
    let mut locked_ai = SkirmishController::new(locked_cfg);
    out.clear();
    locked_ai.plan(&locked_view, &me, &mut out, true);
    assert_eq!(builds(&out), [(EntityId(1), locked_ai.cfg.content.key("fx_frigate").unwrap())], "a locked prerequisite must not freeze normal yard production");

    let (alt_tree, warnings) = TechTree::parse(
        "alternate-miner.tt",
        "fx_station 0\nfx_rig 0\nfx_miner 1 fx_refinery\nfx_alt_miner 0\nfx_frigate 0\nfx_refinery 0\nfx_decoy 0\n",
    );
    assert!(warnings.is_empty(), "{warnings:?}");
    let mut alt_base = base.clone();
    alt_base.build.list.insert(0, DefRef::new("fx_alt_miner"));
    let mut alt_miner = sta_content::UnitDef::new("fx_alt_miner", "freighter");
    alt_miner.race = "fx".into();
    alt_miner.build.cost = vec![Fixed::from_int(100)];
    let mut alt_builder = ContentDb::builder()
        .profile(cfg.content.profile())
        .features(cfg.content.features().clone())
        .tech_tree(alt_tree)
        .unit(alt_miner);
    for weapon in cfg.content.weapons() {
        alt_builder = alt_builder.weapon(weapon.clone());
    }
    for existing in cfg.content.units() {
        alt_builder = alt_builder.unit(if existing.odf == "fx_station" { alt_base.clone() } else { existing.clone() });
    }
    let mut alt_cfg = cfg.clone();
    alt_cfg.params.build_list.clear();
    alt_cfg.content = Arc::new(alt_builder.build().unwrap());
    let alt_view = WorldView {
        units: vec![
            unit(1, alt_cfg.content.key("fx_station").unwrap()),
            unit(2, alt_cfg.content.key("fx_rig").unwrap()),
        ],
        ..WorldView::default()
    };
    let alt_miner_key = alt_cfg.content.key("fx_alt_miner").unwrap();
    let mut alt_ai = SkirmishController::new(alt_cfg);
    out.clear();
    alt_ai.plan(&alt_view, &scarce, &mut out, true);
    assert_eq!(builds(&out), [(EntityId(1), alt_miner_key)], "an available miner takes precedence over a locked alternate's station");

    // Exercise admission and completion as well as planning. The starting
    // constructor and base mirror the Classic dependency chain, but use
    // authored fake definitions so this remains install-independent.
    let game = GameSetup { content: Arc::clone(&cfg.content), ..setup(1, sta_content::fake::db()) };
    let mut sim = Sim::from_setup(&game);
    let at = game.map.starts[0].pos;
    let spawn = |odf, player, pos| Command {
        player: PlayerId::BENCH,
        seq: 0,
        kind: CommandKind::Edit(Edit::Spawn { odf: key(odf), player, pos, heading: (Fixed::ONE, Fixed::ZERO) }),
    };
    sim.step(&[
        spawn("fx_station", P0, at),
        spawn("fx_rig", P0, Vec3 { x: at.x + Fixed::from_int(400), ..at }),
        spawn("fx_station", P1, game.map.starts[1].pos),
        // After paying 200 for the station, 150 is enough for a warship but
        // not for that warship and the 100-cost miner.
        Command { player: PlayerId::BENCH, seq: 1, kind: CommandKind::Edit(Edit::Cargo(P0, 0, Fixed::from_int(350))) },
    ]);
    let mut ai = SkirmishController::new(SkirmishConfig::from_setup(&game, P0).unwrap());
    let mut events = Vec::new();
    let (mut built_refinery, mut built_miner, mut mining, mut rejected, mut early_warship) = (false, false, false, 0, false);
    for _ in 0..3000 {
        let mut orders = Vec::new();
        ai.think(&sim.view(), &events, &mut orders);
        let output = sim.step(&orders);
        rejected += output.events.iter().filter(|e| matches!(e, SimEvent::Rejected { player, .. } if *player == P0)).count();
        for e in &output.events {
            if let SimEvent::Built { id, .. } = e {
                early_warship |= !built_miner && output.view.units.iter().any(|u| u.id == *id && u.def == key("fx_frigate"));
                built_refinery |= output.view.units.iter().any(|u| u.id == *id && u.def == key("fx_refinery"));
                built_miner |= output.view.units.iter().any(|u| u.id == *id && u.def == key("fx_miner"));
            }
            mining |= matches!(e, SimEvent::MinerPhase { phase: sta_sim::MinerPhase::Mining, .. });
        }
        events = output.events;
        if built_refinery && built_miner && mining { break; }
    }
    assert!(built_refinery && built_miner && mining, "refinery={built_refinery}, miner={built_miner}, mining={mining}");
    assert!(!early_warship, "a warship spent the reserved miner budget before mining started");
    assert_eq!(rejected, 0);
}

/// A freighter available from the start need not have anywhere to unload (#2337).
#[test]
fn classic_empty_aip_supplies_one_working_receiver_for_unlocked_miners() {
    let fake = sta_content::fake::db();
    let mut rig = sta_content::UnitDef::new("fx_rig", "constructionrig");
    rig.race = "fx".into();
    rig.hull = Fixed::from_int(100);
    rig.movement = sta_content::MoveStats::from_f32(140.0, 1.0, 1.0, 1.0, 0.2);
    rig.build.list = vec![DefRef::new("fx_idle"), DefRef::new("fx_receiver")];
    let mut receiver = sta_content::UnitDef::new("fx_receiver", "mining");
    receiver.race = "fx".into();
    receiver.hull = Fixed::from_int(100);
    receiver.build.ticks = 30;
    receiver.build.cost = vec![Fixed::from_int(200)];
    let mut idle = sta_content::UnitDef::new("fx_idle", "mining");
    idle.race = "fx".into();
    idle.build.cost = vec![Fixed::ONE];
    idle.freight_transfer = Some([Fixed::ZERO; sta_content::resources::SLOTS]);
    let mut builder = ContentDb::builder().profile(Profile::Sta1Classic).features(fake.features().clone());
    for weapon in fake.weapons() { builder = builder.weapon(weapon.clone()); }
    for unit in fake.units() { builder = builder.unit(unit.clone()); }
    let game = setup(7, builder.unit(rig).unit(receiver).unit(idle).build().unwrap());
    let key = |name| game.content.key(name).unwrap();
    let mut sim = Sim::from_setup(&game);
    start(&mut sim, &game);
    let at = game.map.starts[0].pos;
    let spawn = |name, dx| Command {
        player: PlayerId::BENCH,
        seq: 0,
        kind: CommandKind::Edit(Edit::Spawn {
            odf: key(name), player: P0, heading: (Fixed::ONE, Fixed::ZERO),
            pos: Vec3 { x: at.x + Fixed::from_int(dx), ..at },
        }),
    };
    sim.step(&[spawn("fx_miner", 100), spawn("fx_rig", 250), spawn("fx_rig", -250),
        Command { player: PlayerId::BENCH, seq: 1, kind: CommandKind::Edit(Edit::Cargo(P0, 0, Fixed::from_int(200))) }]);
    let mut cfg = SkirmishConfig::from_setup(&game, P0).unwrap();
    cfg.params.miners = 1;
    // An explicit plan must still take precedence over the economic fallback.
    let mut authored = cfg.clone();
    authored.params.build_list.push(BuildItem {
        unit: "fx_idle".into(), count: Fixed::ONE, base: None, max: None, tech_level: None,
    });
    let view = sim.view();
    let mut planned = Vec::new();
    SkirmishController::new(authored).plan(&view, view.player(P0).unwrap(), &mut planned, true);
    assert!(!planned.iter().any(|c| matches!(c.kind,
        CommandKind::Order(Order::Build { what, .. }) if what == key("fx_receiver"))));

    let mut restored = false;
    let mut ai = SkirmishController::new(cfg.clone());
    let mut events = Vec::new();
    let mut deployments = Vec::new();
    let mut delivered = false;
    for _ in 0..4500 {
        let mut orders = Vec::new();
        ai.think(&sim.view(), &events, &mut orders);
        for c in &orders {
            if let CommandKind::Order(Order::Build { what, at: Some(_), .. }) = c.kind {
                deployments.push(what);
            }
        }
        events = sim.step(&orders).events;
        assert!(!events.iter().any(|e| matches!(e, SimEvent::Rejected { player: P0, .. })));
        if !restored && !deployments.is_empty() {
            // Resume with a deployment pending. A second rig must not order a duplicate.
            let saved = ai.save_state().unwrap();
            ai = SkirmishController::new(cfg.clone());
            ai.restore_state(&saved).unwrap();
            let loaded = Sim::from_snapshot(&sim.snapshot(), Some(game.content.clone())).unwrap();
            assert_eq!(loaded.digest(), sim.digest());
            sim = loaded;
            restored = true;
        }
        if events.iter().any(|e| matches!(e, SimEvent::Delivered { player: P0, .. })) {
            delivered = true;
            break;
        }
    }
    assert_eq!(deployments, [key("fx_receiver")]);
    assert!(delivered, "the completed station must actually accept the miner's cargo");
}

/// A rig can supply a shipyard once the station's miner economy is running.
#[test]
fn empty_aip_builds_one_armed_ship_producer_after_mining() {
    let fake = sta_content::fake::db();
    let mut rig = sta_content::UnitDef::new("fx_rig", "constructionrig");
    rig.race = "fx".into();
    rig.hull = Fixed::from_int(100);
    rig.movement = sta_content::MoveStats::from_f32(140.0, 1.0, 1.0, 1.0, 0.2);
    rig.build.list = vec![DefRef::new("fx_decoy"), DefRef::new("fx_yard")];
    let mut decoy = sta_content::UnitDef::new("fx_decoy", "mining");
    decoy.race = "fx".into();
    decoy.build.cost = vec![Fixed::ONE];
    let (tree, warnings) = TechTree::parse("armed.tt", "fx_station 0\nfx_rig 0\nfx_miner 0\nfx_yard 0\nfx_frigate 1 fx_yard\nfx_cruiser 1 fx_yard\nfx_decoy 0\n");
    assert!(warnings.is_empty(), "{warnings:?}");
    let mut builder = ContentDb::builder().profile(fake.profile()).features(fake.features().clone()).tech_tree(tree);
    for weapon in fake.weapons() { builder = builder.weapon(weapon.clone()); }
    for unit in fake.units() { builder = builder.unit(unit.clone()); }
    let db = Arc::new(builder.unit(rig).unit(decoy).build().unwrap());
    let key = |name| db.key(name).unwrap();
    let mut cfg = SkirmishConfig {
        player: P0, race: "fx".into(), content: Arc::clone(&db), home: Vec3::ZERO,
        enemy_starts: Vec::new(), nodes: Vec::new(), map: None, seed: 1, params: Params::default(),
    };
    cfg.params.miners = 1;
    let me = PlayerView {
        crew: None, id: P0, team: TeamId(0), resources: vec![Fixed::from_int(2000); 4],
        officers: [Fixed::ZERO; 2], eliminated: false, relations: Vec::new(),
    };
    let unit = |id, def, progress| sta_sim::view::UnitView {
        id: EntityId(id), def, owner: P0, pos: Vec3::ZERO,
        heading: (Fixed::ONE, Fixed::ZERO), speed: Fixed::ZERO,
        hull: [Fixed::ONE; 2], shields: [[Fixed::ZERO; 2]; 4],
        crew: None, energy: None, autonomy: None,
        flags: sta_sim::view::UnitFlags::SELECTABLE, progress,
    };
    let base = vec![unit(1, key("fx_station"), None), unit(2, key("fx_rig"), None), unit(3, key("fx_rig"), None)];
    let orders = |view: &WorldView, cfg: SkirmishConfig| {
        let mut ai = SkirmishController::new(cfg);
        let mut out = Vec::new();
        ai.plan(view, &me, &mut out, true);
        (ai, out)
    };
    let builds = |out: &[Command]| out.iter().filter_map(|c| match c.kind {
        CommandKind::Order(Order::Build { builder, what, .. }) => Some((builder, what)),
        _ => None,
    }).collect::<Vec<_>>();
    let (_, out) = orders(&WorldView { units: base.clone(), ..WorldView::default() }, cfg.clone());
    assert_eq!(builds(&out), [(EntityId(1), key("fx_miner"))], "miner is first; no station yet");
    let mut mined = base.clone();
    mined.push(unit(4, key("fx_miner"), None));
    let (mut ai, out) = orders(&WorldView { units: mined.clone(), ..WorldView::default() }, cfg.clone());
    assert_eq!(builds(&out), [(EntityId(2), key("fx_yard"))], "one producer, not the cheaper decoy");
    let mut two_miners = cfg.clone();
    two_miners.params.miners = 2;
    let (_, out) = orders(&WorldView { units: mined.clone(), ..WorldView::default() }, two_miners);
    assert_eq!(builds(&out), [(EntityId(1), key("fx_miner")), (EntityId(2), key("fx_yard"))], "a queued miner meets the goal while an existing miner is already finished");
    let mut retry = Vec::new();
    ai.plan(&WorldView { units: mined.clone(), ..WorldView::default() }, &me, &mut retry, true);
    assert!(builds(&retry).is_empty(), "pending rig job prevents another producer");
    mined.push(unit(5, key("fx_yard"), Some(Fixed::from_f64(0.5))));
    let (_, out) = orders(&WorldView { units: mined.clone(), ..WorldView::default() }, cfg.clone());
    assert!(builds(&out).is_empty(), "unfinished yard counts as an incoming producer");
    mined.last_mut().unwrap().progress = None;
    let (_, out) = orders(&WorldView { units: mined.clone(), ..WorldView::default() }, cfg.clone());
    assert!(builds(&out).iter().any(|&(builder, what)| builder == EntityId(5) && armed_craft(&db, what)), "finished yard builds an armed craft");

    cfg.params.build_list = vec![BuildItem { unit: "fx_decoy".into(), count: Fixed::ONE, base: None, max: None, tech_level: None }];
    let (_, out) = orders(&WorldView { units: base, ..WorldView::default() }, cfg.clone());
    assert!(!builds(&out).iter().any(|&(_, what)| what == key("fx_yard")), "explicit AIP does not trigger fallback");

    // A direct candidate must itself be available, and adding it must be
    // sufficient to make a real armed craft available.
    for (case, text) in [
        ("locked yard", "fx_station 0\nfx_rig 0\nfx_miner 0\nfx_yard 1 fx_gate\nfx_frigate 1 fx_yard\nfx_cruiser 1 fx_yard\nfx_decoy 0\n"),
        ("locked armament", "fx_station 0\nfx_rig 0\nfx_miner 0\nfx_yard 0\nfx_frigate 1 fx_gate\nfx_cruiser 1 fx_gate\nfx_decoy 0\n"),
    ] {
        let (tree, warnings) = TechTree::parse("locked.tt", text);
        assert!(warnings.is_empty(), "{case}: {warnings:?}");
        let mut b = ContentDb::builder().profile(db.profile()).features(db.features().clone()).tech_tree(tree);
        for weapon in db.weapons() { b = b.weapon(weapon.clone()); }
        for unit in db.units() { b = b.unit(unit.clone()); }
        let mut locked_cfg = cfg.clone();
        locked_cfg.params.build_list.clear();
        locked_cfg.content = Arc::new(b.build().unwrap());
        let (_, out) = orders(&WorldView { units: mined[..4].to_vec(), ..WorldView::default() }, locked_cfg);
        assert!(builds(&out).is_empty(), "{case}: no station order or reserved budget without an available direct path");
    }
    let mut unarmed = ContentDb::builder().profile(db.profile()).features(db.features().clone());
    for weapon in db.weapons() { unarmed = unarmed.weapon(weapon.clone()); }
    let point_defence = db.unit(key("fx_station")).unwrap().hardpoints[1].clone();
    for mut unit in db.units().cloned() {
        if unit.odf == "fx_frigate" || unit.odf == "fx_cruiser" {
            unit.hardpoints = vec![point_defence.clone()];
        }
        unarmed = unarmed.unit(unit);
    }
    let (tree, warnings) = TechTree::parse("unarmed.tt", "fx_station 0\nfx_rig 0\nfx_miner 0\nfx_yard 0\nfx_frigate 1 fx_yard\nfx_cruiser 1 fx_yard\nfx_decoy 0\n");
    assert!(warnings.is_empty(), "{warnings:?}");
    let mut unarmed_cfg = cfg.clone();
    unarmed_cfg.params.build_list.clear();
    unarmed_cfg.content = Arc::new(unarmed.tech_tree(tree).build().unwrap());
    let (_, out) = orders(&WorldView { units: mined[..4].to_vec(), ..WorldView::default() }, unarmed_cfg);
    assert!(builds(&out).is_empty(), "point defence alone cannot justify a yard");
    for case in ["minebm", "tractor_bm", "cloakingdevice", "resourceweapon"] {
        let mut b = ContentDb::builder().profile(db.profile()).features(db.features().clone());
        for mut weapon in db.weapons().cloned() {
            if weapon.odf == "fx_beam" {
                weapon.class.0 = case.into();
                if case == "resourceweapon" {
                    weapon.resource = Some(sta_content::ResourceWeaponDef {
                        add: [Fixed::ZERO; 4], crew: Fixed::ZERO, one_time: false,
                        always_player: false, always_ai: false,
                    });
                }
            }
            b = b.weapon(weapon);
        }
        let beam_mount = db.unit(key("fx_frigate")).unwrap().hardpoints[0].clone();
        for mut unit in db.units().cloned() {
            if unit.odf == "fx_frigate" || unit.odf == "fx_cruiser" {
                unit.hardpoints = vec![beam_mount.clone()];
            }
            b = b.unit(unit);
        }
        let (tree, warnings) = TechTree::parse("tool.tt", "fx_station 0\nfx_rig 0\nfx_miner 0\nfx_yard 0\nfx_frigate 1 fx_yard\nfx_cruiser 1 fx_yard\nfx_decoy 0\n");
        assert!(warnings.is_empty(), "{case}: {warnings:?}");
        let mut tool_cfg = cfg.clone();
        tool_cfg.params.build_list.clear();
        tool_cfg.content = Arc::new(b.tech_tree(tree).build().unwrap());
        let (_, out) = orders(&WorldView { units: mined[..4].to_vec(), ..WorldView::default() }, tool_cfg);
        assert!(builds(&out).is_empty(), "{case}: positive-damage, positive-range noncombat mount cannot justify a yard");
    }

    let game = GameSetup { content: Arc::clone(&db), ..setup(1, sta_content::fake::db()) };
    let run = || {
        let mut sim = Sim::from_setup(&game);
        let at = game.map.starts[0].pos;
        let spawn = |odf, player, pos| Command {
            player: PlayerId::BENCH, seq: 0,
            kind: CommandKind::Edit(Edit::Spawn { odf: key(odf), player, pos, heading: (Fixed::ONE, Fixed::ZERO) }),
        };
        sim.step(&[
            spawn("fx_station", P0, at),
            spawn("fx_rig", P0, Vec3 { x: at.x + Fixed::from_int(400), ..at }),
            spawn("fx_miner", P0, Vec3 { x: at.x + Fixed::from_int(300), ..at }),
            spawn("fx_station", P1, game.map.starts[1].pos),
            Command { player: PlayerId::BENCH, seq: 1, kind: CommandKind::Edit(Edit::Cargo(P0, 0, Fixed::from_int(5000))) },
        ]);
        let mut ai = SkirmishController::new(SkirmishConfig::from_setup(&game, P0).unwrap());
        ai.cfg.params.miners = 1;
        ai.cfg.params.min_attack = 1;
        ai.cfg.params.max_attack = 1;
        ai.cfg.params.defence = 0;
        let mut events = Vec::new();
        let mut commands = Vec::new();
        let (mut yard, mut armed, mut attack, mut rejected) = (false, false, false, 0);
        for _ in 0..8000 {
            let mut orders = Vec::new();
            ai.think(&sim.view(), &events, &mut orders);
            attack |= orders.iter().any(|c| matches!(c.kind, CommandKind::Order(Order::Attack { .. })));
            if !orders.is_empty() { commands.push((sim.view().tick, orders.clone())); }
            let output = sim.step(&orders);
            rejected += output.events.iter().filter(|e| matches!(e, SimEvent::Rejected { player, .. } if *player == P0)).count();
            yard |= output.view.units.iter().any(|u| u.owner == P0 && u.def == key("fx_yard") && finished(u));
            armed |= output.view.units.iter().any(|u| u.owner == P0 && armed_craft(&db, u.def) && finished(u));
            events = output.events;
            if yard && armed && attack { break; }
        }
        (yard, armed, attack, rejected, sim.digest(), commands)
    };
    let first = run();
    assert!(first.0 && first.1 && first.2, "yard={}, armed={}, attack={}", first.0, first.1, first.2);
    assert_eq!(first.3, 0, "all orders accepted");
    assert_eq!(first, run(), "the same seed yields the same result and digest");
}

#[test]
fn fo4_aip_counts_promoted_craft_by_distance_below_grid() {
    let make_db = |profile, variant_tag| {
        let fake = sta_content::fake::db();
        let mut builder = ContentDb::builder().profile(profile).features(fake.features().clone());
        for weapon in fake.weapons() {
            builder = builder.weapon(weapon.clone());
        }
        for unit in fake.units() {
            let mut unit = unit.clone();
            if unit.odf == "fx_cruiser" {
                unit.stats.distance_below_grid = Some(Fixed::from_int(50));
            }
            if unit.odf == "fx_yard" {
                // The promoted craft exists in the world but cannot be queued
                // directly; the yard can still build the base class.
                let mut veteran = fake.unit(fake.key("fx_cruiser").unwrap()).unwrap().clone();
                veteran.odf = "fx_cruiser_veteran".into();
                veteran.stats.distance_below_grid = Some(variant_tag);
                veteran.build.list.clear();
                builder = builder.unit(veteran);
            }
            builder = builder.unit(unit);
        }
        Arc::new(builder.build().unwrap())
    };
    let run = |profile, variant_tag, count| {
        let db = make_db(profile, variant_tag);
        let key = |name| db.key(name).unwrap();
        let mut cfg = SkirmishConfig {
            player: P0,
            race: "fx".into(),
            content: Arc::clone(&db),
            home: Vec3::ZERO,
            enemy_starts: Vec::new(),
            nodes: Vec::new(),
            map: None,
            seed: 1,
            params: Params::default(),
        };
        cfg.params.miners = 0;
        cfg.params.build_list = vec![BuildItem { unit: "fx_cruiser".into(), count, base: None, max: None, tech_level: None }];
        let me = PlayerView {
            crew: None,
            id: P0,
            team: TeamId(0),
            resources: vec![Fixed::from_int(10_000); 4],
            officers: [Fixed::ZERO; 2],
            eliminated: false,
            relations: Vec::new(),
        };
        let unit = |id, odf| sta_sim::view::UnitView {
            id: EntityId(id),
            def: key(odf),
            owner: P0,
            pos: Vec3::ZERO,
            heading: (Fixed::ONE, Fixed::ZERO),
            speed: Fixed::ZERO,
            hull: [Fixed::ONE; 2],
            shields: [[Fixed::ZERO; 2]; 4],
            crew: None,
            energy: None,
            autonomy: None,
            flags: sta_sim::view::UnitFlags::SELECTABLE,
            progress: None,
        };
        let view = WorldView {
            units: vec![unit(1, "fx_station"), unit(2, "fx_yard"), unit(3, "fx_cruiser_veteran")],
            ..WorldView::default()
        };
        let mut ai = SkirmishController::new(cfg);
        let mut out = Vec::new();
        ai.plan(&view, &me, &mut out, true);
        out.into_iter().filter_map(|c| match c.kind {
            CommandKind::Order(Order::Build { what, .. }) => Some(what),
            _ => None,
        }).collect::<Vec<_>>()
    };

    let fo4_base = make_db(sta_content::Profile::Fo4, Fixed::from_int(50));
    let fo4_cruiser = fo4_base.key("fx_cruiser").unwrap();
    assert!(
        !run(sta_content::Profile::Fo4, Fixed::from_int(50), Fixed::ONE).contains(&fo4_cruiser),
        "a matched promoted craft satisfies the explicit base-class row and blocks generic fallback"
    );
    assert!(
        run(sta_content::Profile::Fo4, Fixed::from_int(50), Fixed::from_int(2)).contains(&fo4_cruiser),
        "a higher requested count still wants another base-class craft"
    );
    assert!(
        run(sta_content::Profile::Fo4, Fixed::from_int(51), Fixed::ONE).contains(&fo4_cruiser),
        "a nonmatching promotion tag does not satisfy the base-class row"
    );
    assert!(
        run(sta_content::Profile::Native, Fixed::from_int(50), Fixed::ONE).contains(&fo4_cruiser),
        "non-Fo4 profiles match the explicit ODF key exactly"
    );
}

/// Both seats plan on the same ticks. A stagger by seat number once gave seat
/// 1 every plan one tick before seat 0, which decided mirror games for it.
#[test]
fn every_seat_plans_on_the_same_ticks() {
    let s = GameSetup {
        players: (0..2)
            .map(|i| PlayerSetup { id: PlayerId(i), team: TeamId(i), race: "fx".into(), control: Control::Ai(SKIRMISH.into()) })
            .collect(),
        ..setup(1, sta_content::fake::db())
    };
    let reg = Registry::builtin();
    let mut sim = Sim::from_setup(&s);
    start(&mut sim, &s);
    let mut ctl: Vec<_> = (0..2).map(|i| reg.create_for_seat(SKIRMISH, &s, PlayerId(i)).unwrap()).collect();
    let mut planned = [0usize; 2];
    for _ in 0..90 {
        let view = sim.view();
        let mut all = Vec::new();
        for (i, c) in ctl.iter_mut().enumerate() {
            let mut out = Vec::new();
            c.think(&view, &[], &mut out);
            assert!(view.tick.is_multiple_of(PERIOD) || out.is_empty(), "seat {i} planned off the period, at tick {}", view.tick);
            planned[i] += usize::from(!out.is_empty());
            all.extend(out);
        }
        sim.step(&all);
    }
    assert!(planned[0] > 0 && planned[0] == planned[1], "{planned:?}");
}

/// The next wave's size is drawn from the seed between the AIP's minimum and
/// the growing ceiling, so seeded games differ; and a seed gives the same
/// draws every time.
#[test]
fn wave_sizes_are_drawn_from_the_seed_within_the_aip_range() {
    let sizes = |seed: u64| {
        let s = setup(seed, sta_content::fake::db());
        let mut c = SkirmishController::new(SkirmishConfig::from_setup(&s, P0).unwrap());
        let (lo, hi) = (c.cfg.params.min_attack, c.cfg.params.max_attack);
        (0..12)
            .map(|_| {
                c.raise_ceiling_and_draw();
                assert!((lo..=hi).contains(&c.next_wave), "{} outside {lo}..={hi}", c.next_wave);
                assert!(c.next_wave <= c.wave_size);
                c.next_wave
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(sizes(5), sizes(5));
    let all: BTreeSet<Vec<usize>> = (1..=8).map(sizes).collect();
    assert!(all.len() > 4, "eight seeds, {} different wave plans", all.len());
}

#[test]
fn an_order_the_sim_could_not_serve_is_sent_again() {
    let s = setup(1, sta_content::fake::db());
    let mut ai = SkirmishController::new(SkirmishConfig::from_setup(&s, P0).unwrap());
    let unit = EntityId(7);
    let to = Vec3 { x: Fixed::from_int(10), y: Fixed::ZERO, z: Fixed::from_int(20) };
    let mut out = Vec::new();
    ai.go(0, &mut out, unit, to);
    ai.go(1, &mut out, unit, to);
    assert_eq!(out.len(), 1, "the same order is not repeated while it is live");
    ai.absorb(&WorldView { tick: 2, ..WorldView::default() }, &[SimEvent::OrderBlocked { id: unit }]);
    ai.go(3, &mut out, unit, to);
    assert_eq!(out.len(), 1, "a hold keeps the order: not sent again");
    ai.absorb(&WorldView { tick: 4, ..WorldView::default() }, &[SimEvent::OrderAbandoned { id: unit }]);
    ai.go(5, &mut out, unit, to);
    assert_eq!(out.len(), 2, "after OrderAbandoned the AI sends it again");
    // A builder that could not get to its site is free for the next station.
    ai.deploy_station(6, &mut out, unit, s.content.key("fx_station").unwrap(), to);
    ai.absorb(&WorldView { tick: 7, ..WorldView::default() }, &[SimEvent::OrderBlocked { id: unit }]);
    assert!(ai.rig_jobs.contains_key(&unit));
    ai.absorb(&WorldView { tick: 8, ..WorldView::default() }, &[SimEvent::OrderAbandoned { id: unit }]);
    assert!(ai.rig_jobs.is_empty());
}

/// A job a mission script took out of a yard's queue is no longer counted as under way.
#[test]
fn a_job_a_script_took_out_of_the_queue_is_not_under_way() {
    let s = setup(1, sta_content::fake::db());
    let mut ai = SkirmishController::new(SkirmishConfig::from_setup(&s, P0).unwrap());
    let yard = EntityId(7);
    let [ship, other] = ["fx_cruiser", "fx_miner"].map(|odf| s.content.key(odf).unwrap());
    ai.queued.insert(yard, vec![(1, ship), (2, other), (3, ship)]);
    ai.absorb(&WorldView { tick: 1, ..WorldView::default() }, &[SimEvent::ScriptDequeued { builder: EntityId(8), what: ship }]);
    assert_eq!(ai.queued[&yard].len(), 3, "another yard's");
    ai.absorb(&WorldView { tick: 2, ..WorldView::default() }, &[SimEvent::ScriptDequeued { builder: yard, what: ship }]);
    assert_eq!(ai.queued[&yard], [(1, ship), (2, other)], "the later of two alike goes");
    ai.absorb(&WorldView { tick: 3, ..WorldView::default() }, &[SimEvent::ScriptDequeued { builder: yard, what: other }, SimEvent::ScriptDequeued { builder: yard, what: other }]);
    assert_eq!(ai.queued[&yard], [(1, ship)], "one it did not order changes nothing");
}

/// A builder on a long way keeps its job; one that stands without having begun is free after a while.
#[test]
fn a_builder_on_its_way_keeps_its_job() {
    let s = setup(1, sta_content::fake::db());
    let mut ai = SkirmishController::new(SkirmishConfig::from_setup(&s, P0).unwrap());
    let (rig, mut view) = (EntityId(7), (*Sim::from_setup(&s).view()).clone());
    ai.deploy_station(0, &mut Vec::new(), rig, s.content.key("fx_station").unwrap(), Vec3::ZERO);
    let own = BTreeSet::from([rig]);
    view.tick = 3 * RIG_TIMEOUT;
    view.attrs.under_way = vec![rig];
    ai.forget_rig_jobs(&view, &own);
    assert!(ai.rig_jobs.contains_key(&rig), "still under way");
    view.attrs.under_way.clear();
    ai.forget_rig_jobs(&view, &own);
    assert!(ai.rig_jobs.is_empty(), "it stands, and nothing came of the order");
}

/// A site that solids standing still shut in takes the points round it out of the search; another player's does not.
#[test]
fn a_site_out_of_reach_takes_its_neighbours_out_of_the_search() {
    let mut b = ContentDb::builder().profile(sta_content::Profile::Sta2Classic);
    for u in sta_content::fake::db().units() {
        let mut u = u.clone();
        u.hardpoints.clear();
        b = b.unit(u);
    }
    let s = setup(1, b.build().unwrap());
    let mut ai = SkirmishController::new(SkirmishConfig::from_setup(&s, P0).unwrap());
    let home = ai.cfg.home;
    let builder = Own { id: EntityId(7), def: s.content.key("fx_station").unwrap(), pos: home, role: Role::Rig, finished: true, welding: false };
    let rules = rules::BaseRules::of(s.content.profile()).unwrap();
    ai.choose_base(rules, &Sim::from_setup(&s).view(), &[builder], &builder, s.content.key("fx_yard").unwrap(), 0);
    let (site, from) = (station_sites::point(home, (4, 0)), station_sites::point(home, (6, 0)));
    let next_to_it = station_sites::cells().position(|cell| cell == (4, 1)).unwrap();
    let rig = EntityId(7);
    let event = SimEvent::SiteOutOfReach { builder: rig, site, from };
    ai.absorb(&WorldView { tick: 1, ..WorldView::default() }, std::slice::from_ref(&event));
    assert!(!ai.base_sites.rests(0, next_to_it), "not its builder");
    ai.deploy_station(2, &mut Vec::new(), rig, s.content.key("fx_station").unwrap(), site);
    ai.absorb(&WorldView { tick: 3, ..WorldView::default() }, &[event, SimEvent::OrderAbandoned { id: rig }]);
    assert!(ai.base_sites.rests(0, next_to_it));
    assert!(ai.rig_jobs.is_empty(), "the builder is free");
}

#[test]
fn fleet_roles_require_a_regular_attack_mount_and_keep_mining_priority() {
    let fake = sta_content::fake::db();
    let cruiser = fake.unit(fake.key("fx_cruiser").unwrap()).unwrap();
    let miner = fake.unit(fake.key("fx_miner").unwrap()).unwrap();
    let mut unarmed = cruiser.clone();
    unarmed.odf = "test_unarmed".into();
    unarmed.hardpoints.clear();
    let mut civilian = miner.clone();
    civilian.odf = "test_armed_civilian".into();
    civilian.miner_off = true;
    civilian.hardpoints.clone_from(&cruiser.hardpoints);
    let mut mining = civilian.clone();
    mining.odf = "test_armed_miner".into();
    mining.miner_off = false;
    let mut forbidden = cruiser.clone();
    forbidden.odf = "test_attack_disabled".into();
    forbidden.stats.can_attack = Some(false);
    let forbidden_game = forbidden.clone();
    let mut special = cruiser.clone();
    special.odf = "test_special_only".into();
    special.hardpoints.truncate(1);
    special.hardpoints[0].weapon = DefRef::new("test_special");
    let mut special_weapon = fake.weapon(fake.key("fx_beam").unwrap()).unwrap().clone();
    special_weapon.odf = "test_special".into();
    special_weapon.base.special = Some(true);

    let mut builder = ContentDb::builder();
    for weapon in fake.weapons() {
        builder = builder.weapon(weapon.clone());
    }
    let db = builder.weapon(special_weapon)
        .unit(cruiser.clone()).unit(unarmed).unit(civilian).unit(mining).unit(forbidden).unit(special)
        .build().unwrap();
    for (name, role) in [
        ("fx_cruiser", Role::Warship),
        ("test_unarmed", Role::Other),
        ("test_armed_civilian", Role::Warship),
        ("test_armed_miner", Role::Miner),
        ("test_attack_disabled", Role::Other),
        ("test_special_only", Role::Other),
    ] {
        assert_eq!(fleet_role(&db, db.key(name).unwrap()), role, "{name}");
    }
    // #1766: a game profile takes the player's attack order for a `canAttack = 0` class, but the
    // AI's build list still passes over it (static).
    let game = ContentDb::builder().profile(sta_content::Profile::Sta2Classic);
    let game = fake.weapons().fold(game, |b, w| b.weapon(w.clone()));
    let game = game.unit(cruiser.clone()).unit(forbidden_game).build().unwrap();
    assert!(sta_sim::combat::weapons::can_attack(&game, game.unit(game.key("test_attack_disabled").unwrap()).unwrap()));
    assert_eq!(fleet_role(&game, game.key("test_attack_disabled").unwrap()), Role::Other);
    assert_eq!(fleet_role(&game, game.key("fx_cruiser").unwrap()), Role::Warship);
}

/// AI-05, `collisionRadius`: the Roots engine (`Fo4`) takes no warship whose radius float has a
/// zero low byte into fleets; every other profile ignores the key here.
#[test]
fn roots_leaves_warships_whose_collision_radius_float_has_a_zero_low_byte_out_of_fleets() {
    let fake = sta_content::fake::db();
    let with = |profile: sta_content::Profile, r: Option<f64>| {
        let mut b = ContentDb::builder().profile(profile).features(profile.features());
        for w in fake.weapons() {
            b = b.weapon(w.clone());
        }
        for u in fake.units() {
            let mut u = u.clone();
            if u.odf == "fx_cruiser" {
                u.stats.collision_radius = r.map(sta_sim::Fixed::from_f64);
            }
            b = b.unit(u);
        }
        b.build().unwrap()
    };
    use sta_content::Profile;
    // Whole numbers and halves have a zero low byte; 2.1 and 3.3 do not; zero and negatives set no radius.
    let roots = [
        (None, Role::Warship),
        (Some(6.0), Role::Other),
        (Some(4.0), Role::Other),
        (Some(2.5), Role::Other),
        (Some(2.1), Role::Warship),
        (Some(3.3), Role::Warship),
        (Some(0.0), Role::Warship),
        (Some(-4.0), Role::Warship),
    ];
    for (r, want) in roots {
        let db = with(Profile::Fo4, r);
        assert_eq!(super::fleet_role(&db, db.key("fx_cruiser").unwrap()), want, "Fo4 collisionRadius {r:?}");
    }
    for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Native] {
        let db = with(profile, Some(4.0));
        assert_eq!(super::fleet_role(&db, db.key("fx_cruiser").unwrap()), Role::Warship, "{profile:?}");
    }
    // Only warships are gated: a non-agent miner still mines (the unit list feeds mining).
    let with_miner = |profile: Profile, r: Option<f64>| {
        let mut b = ContentDb::builder().profile(profile).features(profile.features());
        for w in fake.weapons() {
            b = b.weapon(w.clone());
        }
        for u in fake.units() {
            let mut u = u.clone();
            if u.odf == "fx_miner" {
                u.stats.collision_radius = r.map(sta_sim::Fixed::from_f64);
            }
            b = b.unit(u);
        }
        b.build().unwrap()
    };
    let db = with_miner(Profile::Fo4, Some(4.0));
    assert_eq!(super::fleet_role(&db, db.key("fx_miner").unwrap()), Role::Miner);
    let db = with_miner(Profile::Sta2Classic, Some(4.0));
    assert_eq!(super::fleet_role(&db, db.key("fx_miner").unwrap()), Role::Miner);
}

/// A plan that switches the tech test off builds a locked entry of its list, and the simulation, told of it, takes
/// the order; what the list does not name stays locked, and so does everything while the plan tests. Armada I's
/// plans have no such switch.
#[test]
fn a_plan_without_the_tech_test_builds_the_locked_entries_of_its_list_only() {
    use sta_content::Profile;
    let base = sta_content::fake::db();
    let content = |profile| {
        // Both ships wait on a station nobody has.
        let tree = TechTree::parse("plan.tt", "fx_station 0\nfx_yard 0\nfx_miner 0\nfx_turret 0\nfx_frigate 1 fx_turret\nfx_cruiser 1 fx_turret\n").0;
        let mut builder = ContentDb::builder().profile(profile).features(base.features().clone()).tech_tree(tree);
        for weapon in base.weapons() { builder = builder.weapon(weapon.clone()); }
        for unit in base.units() { builder = builder.unit(unit.clone()); }
        builder.build().unwrap()
    };
    for (profile, tests, built) in [
        (Profile::Sta2Classic, 0, true), (Profile::Fo3, 0, true), (Profile::FleetOps4, 0, true), (Profile::Fo4, 0, true),
        (Profile::Fo4, 1, false), (Profile::Sta1Classic, 0, false),
    ] {
        let setup = setup(7, content(profile));
        let mut sim = Sim::from_setup(&setup);
        start(&mut sim, &setup);
        let (aip, _) = Aip::parse("plan.aip", &format!(
            "int checkTechnologyAvailable = {tests};\nBuild_List_Element the_build_list[MAX_ELEMENTS] = {{{{ \"fx_frigate.odf\", 1 }}}};\n"));
        let mut ai = SkirmishController::new(SkirmishConfig::from_setup(&setup, P0).unwrap().with_aip(&aip));
        ai.cfg.params.miners = 0;
        let mut ordered = BTreeSet::new();
        for _ in 0..3 {
            let mut out = Vec::new();
            ai.think_as(&sim.view(), &[], &mut out, Think::FullNow);
            ordered.extend(out.iter().filter_map(|c| match c.kind { CommandKind::Order(Order::Build { what, .. }) => Some(what), _ => None }));
            let events = sim.step(&out).events;
            assert!(!events.iter().any(|e| matches!(e, SimEvent::Rejected { .. })), "{profile:?} {tests}: {out:?}");
        }
        let expected: BTreeSet<_> = built.then(|| setup.content.key("fx_frigate").unwrap()).into_iter().collect();
        assert_eq!(ordered, expected, "{profile:?} {tests}");
    }
}

/// The Armada II family's computer player sends what its build plan asks of each resource: the
/// entry it works on (the first not yet built enough) and the two after it, `count x cost`,
/// with its AIP's tendencies; again only when that changes, also across a save. Armada I sends
/// none.
#[test]
fn the_resource_plan_covers_the_entry_worked_on_and_the_two_after_it() {
    let base = sta_content::fake::db();
    let content = |profile, tree: Option<&str>| {
        let mut builder = ContentDb::builder().profile(profile).features(base.features().clone());
        if let Some(text) = tree {
            builder = builder.tech_tree(TechTree::parse("plan.tt", text).0);
        }
        for weapon in base.weapons() {
            builder = builder.weapon(weapon.clone());
        }
        for unit in base.units() {
            let mut unit = unit.clone();
            if unit.odf == "fx_frigate" {
                unit.build.cost = vec![Fixed::from_int(250), Fixed::from_int(100), Fixed::from_int(7)];
            }
            builder = builder.unit(unit);
        }
        builder.build().unwrap()
    };
    // The plan keeps the tech test, so a withheld row stays out.
    let text = "int checkTechnologyAvailable = 1;\ndouble resource_latinum_tendency = 0.5;\n\
        Build_List_Element the_build_list[MAX_ELEMENTS] = {{ \"fx_miner.odf\", 1 }, { \"fx_frigate.odf\", 2 }, \
        { \"fx_cruiser.odf\", 1 }, { \"fx_frigate.odf\", 3 }, { \"fx_cruiser.odf\", 9 }};\n";
    // No struct header: the rows read by position (unit, count), with a warning.
    let (aip, _) = Aip::parse("plan.aip", text);
    assert_eq!(aip.build_list("the_build_list").map(|l| l.len()), Some(5));
    let plans = |out: &[Command]| -> Vec<ResourcePlan> {
        out.iter().filter_map(|c| match c.kind { CommandKind::ResourcePlan(p) => Some(p), _ => None }).collect()
    };
    // The last case's tree withholds the frigate: the cursor passes its rows and stops at the
    // cruiser, which the window then counts from.
    let withheld = "fx_station 0\nfx_yard 0\nfx_miner 0\nfx_cruiser 0\nfx_frigate -1\n";
    let cases = [
        (sta_content::Profile::Sta2Classic, None),
        (sta_content::Profile::Fo4, None),
        (sta_content::Profile::Sta1Classic, None),
        (sta_content::Profile::Sta2Classic, Some(withheld)),
    ];
    for (profile, tree) in cases {
        let setup = setup(7, content(profile, tree));
        let mut sim = Sim::from_setup(&setup);
        start(&mut sim, &setup);
        let db = &setup.content;
        sim.spawn_def(db.key("fx_miner").unwrap(), P0, Vec3::ZERO, (Fixed::ZERO, Fixed::ONE)).unwrap();
        let cfg = || SkirmishConfig::from_setup(&setup, P0).unwrap().with_aip(&aip);
        let mut ai = SkirmishController::new(cfg());
        let mut out = Vec::new();
        ai.think_as(&sim.view(), &[], &mut out, Think::FullNow);
        let sent = plans(&out);
        if profile == sta_content::Profile::Sta1Classic {
            assert!(sent.is_empty(), "{profile:?}");
            continue;
        }
        // The miner row is built: the window is two frigates, a cruiser and three frigates; with
        // the frigate withheld, a cruiser, three frigates and nine cruisers. Each class counts at what
        // the seat pays for it, its handicap included.
        let view = sim.view();
        let paid = |odf: &str| view.build_cost(P0, &db.unit(db.key(odf).unwrap()).unwrap().build.cost);
        let (frigate, cruiser) = (paid("fx_frigate"), paid("fx_cruiser"));
        let (frigates, cruisers) = if tree.is_some() { (3, 10) } else { (5, 1) };
        let costs = {
            use sta_content::resources::{DILITHIUM, LATINUM, METAL};
            // A class lists its costs only as far as it has any.
            let of = |cost: &[Fixed], res: usize| cost.get(res).copied().unwrap_or(Fixed::ZERO);
            [DILITHIUM, LATINUM, METAL].map(|res| of(&frigate, res) * Fixed::from_int(frigates) + of(&cruiser, res) * Fixed::from_int(cruisers))
        };
        assert_ne!(frigate, db.unit(db.key("fx_frigate").unwrap()).unwrap().build.cost, "{profile:?}: the seat has a handicap");
        assert_eq!(sent, [ResourcePlan { costs, tendencies: [Fixed::ZERO, Fixed::from_f64(0.5), Fixed::ZERO] }], "{profile:?} {tree:?}");
        if tree.is_some() {
            // The cruiser it queued meets the cruiser goal (the first row of a unit sets it):
            // the cursor passes the withheld frigates and every met row, and the plan empties
            // instead of holding at a row it can never finish.
            let mut next = Vec::new();
            ai.think_as(&sim.view(), &[], &mut next, Think::FullNow);
            assert_eq!(plans(&next).first().map(|p| p.costs), Some([Fixed::ZERO; 3]), "{profile:?} {tree:?}");
            continue;
        }
        let mut again = Vec::new();
        ai.think_as(&sim.view(), &[], &mut again, Think::FullNow);
        assert!(plans(&again).is_empty(), "{profile:?}: unchanged, not sent again");
        let mut restored = SkirmishController::new(cfg());
        restored.restore_state(&ai.save_state().unwrap()).unwrap();
        let mut after = Vec::new();
        restored.think_as(&sim.view(), &[], &mut after, Think::FullNow);
        assert!(plans(&after).is_empty(), "{profile:?}: the last plan sent is saved");
    }
}

/// A row the planner never finishes holds the plan's cursor for a while only: after
/// `PLAN_STALL_PLANS` plans on it in which the team could build it, with no unit of it added, the
/// cursor passes it for good. A unit added, or the cursor moving, starts the count again; plans
/// spent waiting (locked, or saving for its cost) do not count, however many.
#[test]
fn the_plan_cursor_passes_a_row_it_has_sat_on_too_long() {
    let mut c = PlanCursor::default();
    for _ in 0..PLAN_STALL_PLANS - 1 {
        assert!(!c.stalled(4, 0, 10, true));
    }
    // One unit of it added: the count starts again.
    assert!(!c.stalled(4, 1, 10, true));
    for _ in 0..PLAN_STALL_PLANS - 2 {
        assert!(!c.stalled(4, 1, 10, true));
    }
    assert!(c.stalled(4, 1, 10, true));
    assert_eq!(c.floor, 5);
    // Past the last row there is nothing to pass.
    for _ in 0..PLAN_STALL_PLANS * 2 {
        assert!(!c.stalled(10, 0, 10, true));
    }
    assert_eq!(c.floor, 5);
    // The floor holds: with it the plan starts at the next row the counts leave open.
    let db = sta_content::fake::db();
    let row = |unit: &str| BuildItem { unit: unit.into(), count: Fixed::ONE, base: None, max: None, tech_level: None };
    let rows = [row("fx_frigate"), row("fx_cruiser")];
    let plan = |floor| SkirmishController::resource_plan(&db, &rows, &Params::default(), floor, |_| true, <[Fixed]>::to_vec);
    assert_eq!(plan(0).1, 0);
    assert_eq!(plan(1), (ResourcePlan { costs: [Fixed::from_int(600), Fixed::ZERO, Fixed::ZERO], tendencies: [Fixed::ZERO; 3] }, 1));
}

/// A row the team cannot pay for (or has not unlocked) is never passed, so the plan keeps asking
/// for what it saves for; once it can, the count runs.
#[test]
fn the_plan_cursor_never_passes_a_row_it_is_saving_for() {
    let mut c = PlanCursor::default();
    for _ in 0..PLAN_STALL_PLANS * 3 {
        assert!(!c.stalled(2, 0, 10, false));
    }
    assert_eq!(c.floor, 0);
    for _ in 0..PLAN_STALL_PLANS - 1 {
        assert!(!c.stalled(2, 0, 10, true));
    }
    // Waiting again in between does not lose the count.
    assert!(!c.stalled(2, 0, 10, false));
    assert!(c.stalled(2, 0, 10, true));
    assert_eq!(c.floor, 3);

    // In a game: a frigate row the seat cannot pay for keeps the frigate's latinum in the plan.
    let base = sta_content::fake::db();
    let mut builder = ContentDb::builder().profile(sta_content::Profile::Sta2Classic).features(base.features().clone());
    for weapon in base.weapons() {
        builder = builder.weapon(weapon.clone());
    }
    for unit in base.units() {
        let mut unit = unit.clone();
        if unit.odf == "fx_frigate" {
            unit.build.cost = vec![Fixed::ZERO, Fixed::from_int(100_000), Fixed::ZERO];
        }
        builder = builder.unit(unit);
    }
    let setup = setup(7, builder.build().unwrap());
    let mut sim = Sim::from_setup(&setup);
    start(&mut sim, &setup);
    let text = "Build_List_Element the_build_list[MAX_ELEMENTS] = {{ \"fx_frigate.odf\", 1 }};\n";
    let (aip, _) = Aip::parse("save.aip", text);
    let mut ai = SkirmishController::new(SkirmishConfig::from_setup(&setup, P0).unwrap().with_aip(&aip));
    let mut last = None;
    for _ in 0..PLAN_STALL_PLANS + 10 {
        let mut out = Vec::new();
        ai.think_as(&sim.view(), &[], &mut out, Think::FullNow);
        last = out.iter().find_map(|c| match c.kind { CommandKind::ResourcePlan(p) => Some(p), _ => None }).or(last);
    }
    assert_eq!(ai.plan_cursor.floor, 0);
    // At what the seat pays, its handicap included.
    let paid = sim.view().build_cost(P0, &[Fixed::ZERO, Fixed::from_int(100_000), Fixed::ZERO]);
    assert_eq!(last.map(|p| p.costs[1]), Some(paid[1]));
}

/// A save in the middle of a stall keeps the count: restored at 100 plans, the row is passed at
/// the same plan as without the save.
#[test]
fn a_saved_stall_count_carries_on_after_loading() {
    let setup = setup(7, sta_content::fake::db());
    let mut ai = SkirmishController::new(SkirmishConfig::from_setup(&setup, P0).unwrap());
    for _ in 0..100 {
        assert!(!ai.plan_cursor.stalled(1, 0, 4, true));
    }
    let mut restored = SkirmishController::new(SkirmishConfig::from_setup(&setup, P0).unwrap());
    restored.restore_state(&ai.save_state().unwrap()).unwrap();
    assert_eq!(restored.plan_cursor, ai.plan_cursor);
    for _ in 100..PLAN_STALL_PLANS - 1 {
        assert!(!restored.plan_cursor.stalled(1, 0, 4, true));
    }
    assert!(restored.plan_cursor.stalled(1, 0, 4, true));
    assert_eq!(restored.plan_cursor.floor, 2);
}

/// The craft the yard is ordered to build with this team crew, these officers (`[used, limit]`) and this build list.
/// A cruiser takes 10 officers, a frigate 5, each 100 crew.
fn craft_ordered(profile: Profile, crew: i32, officers: [i32; 2], list: &[&str]) -> Vec<String> {
    let fake = sta_content::fake::db();
    let mut b = ContentDb::builder().profile(profile).features(fake.features().clone());
    for weapon in fake.weapons() { b = b.weapon(weapon.clone()); }
    for mut unit in fake.units().cloned() {
        if unit.odf == "fx_frigate" || unit.odf == "fx_cruiser" {
            unit.crew = Fixed::from_int(100);
            unit.build.officers = Fixed::from_int(if unit.odf == "fx_cruiser" { 10 } else { 5 });
        }
        b = b.unit(unit);
    }
    let db = Arc::new(b.build().unwrap());
    let key = |name| db.key(name).unwrap();
    let mut cfg = SkirmishConfig {
        player: P0, race: "fx".into(), content: Arc::clone(&db), home: Vec3::ZERO,
        enemy_starts: Vec::new(), nodes: Vec::new(), map: None, seed: 1, params: Params::default(),
    };
    cfg.params.miners = 1;
    cfg.params.build_list = list.iter()
        .map(|unit| BuildItem { unit: unit.to_string(), count: Fixed::ONE, base: None, max: None, tech_level: None })
        .collect();
    let me = PlayerView {
        crew: Some(Fixed::from_int(crew)), id: P0, team: TeamId(0), resources: vec![Fixed::from_int(10_000); 4],
        officers: officers.map(Fixed::from_int), eliminated: false, relations: Vec::new(),
    };
    let unit = |id, def| sta_sim::view::UnitView {
        id: EntityId(id), def, owner: P0, pos: Vec3::ZERO,
        heading: (Fixed::ONE, Fixed::ZERO), speed: Fixed::ZERO,
        hull: [Fixed::ONE; 2], shields: [[Fixed::ZERO; 2]; 4],
        crew: None, energy: None, autonomy: None,
        flags: sta_sim::view::UnitFlags::SELECTABLE, progress: None,
    };
    let units = vec![unit(1, key("fx_station")), unit(4, key("fx_miner")), unit(5, key("fx_yard"))];
    let mut ai = SkirmishController::new(cfg);
    let mut out = Vec::new();
    ai.plan(&WorldView { units, ..WorldView::default() }, &me, &mut out, true);
    out.iter().filter_map(|c| match c.kind {
        CommandKind::Order(Order::Build { builder: EntityId(5), what, .. }) => db.name(what).map(str::to_string),
        _ => None,
    }).collect()
}

/// The Armada II family's builds take the team crew with the other costs, so a yard does not order
/// a craft whose `crewCost` the team crew (less what waiting jobs hold back) cannot cover. Native
/// takes no crew for a build.
#[test]
fn a_yard_orders_no_craft_the_team_crew_cannot_cover() {
    let ordered = |profile, crew| craft_ordered(profile, crew, [0; 2], &[]).len();
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        assert_eq!(ordered(profile, 50), 0, "{profile:?}: 50 crew cover no 100-crew craft");
        assert!(ordered(profile, 1_000) > 0, "{profile:?}");
    }
    assert!(ordered(Profile::Native, 50) > 0, "Native builds take no crew");
}

/// What needs more officers than are free is not ordered, so the seat does not repeat an order the match refuses.
#[test]
fn a_yard_orders_no_craft_the_officers_cannot_cover() {
    for profile in [Profile::Native, Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let ordered = |used| craft_ordered(profile, 1_000, [used, 100], &[]).len();
        assert!(ordered(95) > 0, "{profile:?}: five officers are free");
        assert_eq!(ordered(96), 0, "{profile:?}: four officers are free");
        assert_eq!(ordered(100), 0, "{profile:?}: none is free");
        assert!(!craft_ordered(profile, 1_000, [0; 2], &[]).is_empty(), "{profile:?}: no limit");
    }
}

/// With a build list the yard waits for the row it works on, as for one it cannot pay (read from the executable,
/// static, for the Armada II family): it does not go on to a later row that has room.
#[test]
fn a_yard_waits_with_its_list_until_officers_are_free() {
    for profile in [Profile::Native, Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let ordered = |used| craft_ordered(profile, 1_000, [used, 100], &["fx_cruiser", "fx_frigate"]);
        assert!(ordered(94).is_empty(), "{profile:?}: room for the frigate alone");
        assert_eq!(ordered(90), ["fx_cruiser"], "{profile:?}");
    }
}

#[test]
fn research_uses_another_station_when_the_last_pod_slot_is_reserved_or_filled() {
    check_last_socket(sta_content::Profile::Sta1Classic, "pod");
}

#[test]
fn attached_yards_reserve_the_last_socket_before_the_next_ai_order() {
    check_last_socket(sta_content::Profile::FleetOps4, "shipyard");
}

fn check_last_socket(profile: sta_content::Profile, first: &str) {
    use sta_content::{RepairAttachment, ResearchSlot, UnitDef};
    let mut station = UnitDef::new("lab", "research");
    station.hull = Fixed::from_int(100);
    station.build.list = ["first", "second"].map(DefRef::new).to_vec();
    station.research_slots.push(ResearchSlot {
        node: "research".into(),
        reserved_for: None,
        pose: Some(RepairAttachment {
            origin: Vec3::ZERO,
            axes: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]].map(Vec3::from_f32),
        }),
    });
    let pod = |name: &str| {
        let mut unit = UnitDef::new(name, if name == "first" { first } else { "pod" });
        unit.hull = Fixed::from_int(10);
        unit.build.ticks = 12;
        unit
    };
    let db = ContentDb::builder().profile(profile)
        .unit(station).unit(pod("first")).unit(pod("second")).build().unwrap();
    let setup = setup(17, db);
    let key = |name| setup.content.key(name).unwrap();
    let mut cfg = SkirmishConfig::from_setup(&setup, P0).unwrap();
    cfg.params.miners = 0;
    cfg.params.build_list = ["first", "second"].map(|name| BuildItem {
        unit: name.into(), count: Fixed::ONE, base: None, max: None, tech_level: None,
    }).to_vec();
    let mut sim = Sim::from_setup(&setup);
    let lab = |s: &mut Sim, x| s.spawn_def(key("lab"), P0, Vec3::from_f32([x, 0., 800.]), (Fixed::ZERO, Fixed::ONE)).unwrap();
    let a = lab(&mut sim, 800.);
    let mut ai = SkirmishController::new(cfg);
    let plan = |ai: &mut SkirmishController, sim: &mut Sim, events: &[SimEvent]| {
        let mut out = Vec::new();
        ai.think_as(&sim.view(), events, &mut out, Think::FullNow);
        let orders = out.iter().filter_map(|c| match c.kind {
            CommandKind::Order(Order::Build { builder, what, .. }) => Some((builder, what)),
            _ => None,
        }).collect::<Vec<_>>();
        let events = sim.step(&out).events;
        assert!(!events.iter().any(|e| matches!(e, SimEvent::Rejected { .. })), "{orders:?}");
        (orders, events)
    };
    let (orders, mut events) = plan(&mut ai, &mut sim, &[]);
    assert_eq!(orders, [(a, key("first"))]);
    assert_eq!(sim.view().producer(a).unwrap().queue, [key("first")]);
    for _ in 0..20 {
        let (orders, next) = plan(&mut ai, &mut sim, &events);
        assert!(orders.is_empty());
        events = next;
    }
    assert_eq!(sim.view().producer(a).unwrap().pods.len(), 1);
    let mut loaded = Sim::from_snapshot(&sim.snapshot(), Some(setup.content.clone())).unwrap();
    let b = lab(&mut loaded, 1400.);
    assert_eq!(plan(&mut ai, &mut loaded, &events).0, [(b, key("second"))]);
}

/// A planet a construction ship is on its way to is taken: the next one goes to the other planet, and a third to none.
#[test]
fn construction_ships_go_to_a_planet_each_for_an_orbital_station() {
    let fake = sta_content::fake::db();
    let mut b = ContentDb::builder().profile(Profile::Sta2Classic).features(fake.features().clone());
    for weapon in fake.weapons() { b = b.weapon(weapon.clone()); }
    for unit in fake.units().cloned() { b = b.unit(unit); }
    let mut rig = sta_content::UnitDef::new("fx_rig", "constructionrig");
    rig.race = "fx".into();
    rig.build.list = vec![DefRef::new("fx_orbital")];
    let mut orbital = sta_content::UnitDef::new("fx_orbital", "p_mining");
    orbital.orbit_time = Some(Fixed::from_int(120));
    let mut world = sta_content::UnitDef::new("fx_world", "planet");
    world.radius = Fixed::from_int(200);
    world.can_have_orbital_station = true;
    let db = Arc::new(b.unit(rig).unit(orbital).unit(world).build().unwrap());
    let key = |name| db.key(name).unwrap();
    let mut cfg = SkirmishConfig {
        player: P0, race: "fx".into(), content: Arc::clone(&db), home: Vec3::ZERO,
        enemy_starts: Vec::new(), nodes: Vec::new(), map: None, seed: 1, params: Params::default(),
    };
    cfg.params.miners = 0;
    cfg.params.build_list = vec![BuildItem { unit: "fx_orbital".into(), count: Fixed::from_int(3), base: None, max: None, tech_level: None }];
    let me = PlayerView {
        crew: None, id: P0, team: TeamId(0), resources: vec![Fixed::from_int(10_000); 4],
        officers: [Fixed::ZERO; 2], eliminated: false, relations: Vec::new(),
    };
    let unit = |id, def, owner, x: i32| sta_sim::view::UnitView {
        id: EntityId(id), def, owner, pos: Vec3 { x: Fixed::from_int(x), ..Vec3::ZERO },
        heading: (Fixed::ONE, Fixed::ZERO), speed: Fixed::ZERO,
        hull: [Fixed::ONE; 2], shields: [[Fixed::ZERO; 2]; 4],
        crew: None, energy: None, autonomy: None,
        flags: sta_sim::view::UnitFlags::SELECTABLE, progress: None,
    };
    let mut units = vec![
        unit(1, key("fx_station"), P0, 0), unit(2, key("fx_world"), sta_sim::world::NEUTRAL, 1000), unit(3, key("fx_world"), sta_sim::world::NEUTRAL, 3000),
    ];
    let mut ai = SkirmishController::new(cfg);
    // One construction ship more at every plan.
    let sent: Vec<Vec<i32>> = (4..7).map(|id| {
        units.push(unit(id, key("fx_rig"), P0, 0));
        let mut out = Vec::new();
        ai.plan(&WorldView { units: units.clone(), ..WorldView::default() }, &me, &mut out, true);
        out.iter().filter_map(|c| match c.kind {
            CommandKind::Order(Order::Build { builder, at: Some(at), .. }) if builder == EntityId(id) => Some(at.x.to_f32().round() as i32),
            _ => None,
        }).collect()
    }).collect();
    assert_eq!(sent, [vec![1000], vec![3000], vec![]]);
}

/// The AI build step of the Armada II family (computer players only): a craft class with
/// `shipIsBuiltByShips` goes down the station path, so a builder that places it builds it and no
/// yard queues it; `shipIsBuiltByEvolution` is tested first and makes the AI ignore
/// `shipIsBuiltByShips`, so the yard orders the class as usual. Armada I reads neither key.
#[test]
fn built_by_ships_craft_go_to_a_builder_unless_built_by_evolution() {
    let builds = |profile: Profile, flags: &str| {
        let fake = sta_content::fake::db();
        let mut b = ContentDb::builder().profile(profile).features(fake.features().clone());
        for weapon in fake.weapons() { b = b.weapon(weapon.clone()); }
        for mut unit in fake.units().cloned() {
            if unit.odf == "fx_cruiser" {
                unit.stats.built_by_ships = Some(flags.contains("ships"));
                unit.stats.built_by_evolution = Some(flags.contains("evolution"));
            }
            b = b.unit(unit);
        }
        let mut rig = sta_content::UnitDef::new("fx_rig", "craft");
        rig.race = "fx".into();
        rig.class.0 = "constructionrig".into();
        rig.build.list = vec![DefRef::new("fx_cruiser")];
        let db = Arc::new(b.unit(rig).build().unwrap());
        let key = |name| db.key(name).unwrap();
        let mut cfg = SkirmishConfig {
            player: P0, race: "fx".into(), content: Arc::clone(&db), home: Vec3::ZERO,
            enemy_starts: Vec::new(), nodes: Vec::new(), map: None, seed: 1, params: Params::default(),
        };
        cfg.params.miners = 0;
        cfg.params.build_list = vec![BuildItem { unit: "fx_cruiser".into(), count: Fixed::ONE, base: None, max: None, tech_level: None }];
        let me = PlayerView {
            crew: None, id: P0, team: TeamId(0), resources: vec![Fixed::from_int(10_000); 4],
            officers: [Fixed::ZERO; 2], eliminated: false, relations: Vec::new(),
        };
        let unit = |id, def| sta_sim::view::UnitView {
            id: EntityId(id), def, owner: P0, pos: Vec3::ZERO,
            heading: (Fixed::ONE, Fixed::ZERO), speed: Fixed::ZERO,
            hull: [Fixed::ONE; 2], shields: [[Fixed::ZERO; 2]; 4],
            crew: None, energy: None, autonomy: None,
            flags: sta_sim::view::UnitFlags::SELECTABLE, progress: None,
        };
        let units = vec![unit(1, key("fx_station")), unit(2, key("fx_yard")), unit(3, key("fx_rig"))];
        let mut ai = SkirmishController::new(cfg);
        let mut out = Vec::new();
        ai.plan(&WorldView { units, ..WorldView::default() }, &me, &mut out, true);
        let cruiser = key("fx_cruiser");
        out.iter().filter_map(|c| match &c.kind {
            CommandKind::Order(Order::Build { builder, what, at }) if *what == cruiser => Some((*builder, at.is_some())),
            _ => None,
        }).collect::<Vec<_>>()
    };
    let (yard, rig) = ([(EntityId(2), false)], [(EntityId(3), true)]);
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        assert_eq!(builds(profile, ""), yard, "{profile:?}: an ordinary craft is queued at the yard");
        assert_eq!(builds(profile, "ships"), rig, "{profile:?}: built by ships, placed by the rig");
        assert_eq!(builds(profile, "ships evolution"), yard, "{profile:?}: evolution overrides ships");
        assert_eq!(builds(profile, "evolution"), yard, "{profile:?}: evolution alone changes nothing");
    }
    assert_eq!(builds(Profile::Sta1Classic, "ships"), builds(Profile::Sta1Classic, ""), "Armada I reads neither key");
}

/// The fake content in an Armada II family profile with a strategic map and invented `shipType`
/// letters, and an invented plan with the limits and priorities a computer player needs.
fn armada_two(profile: sta_content::Profile) -> (ContentDb, Aip) {
    let fake = sta_content::fake::db();
    let mut b = ContentDb::builder().profile(profile).features(profile.features());
    for w in fake.weapons() {
        b = b.weapon(w.clone());
    }
    for u in fake.units() {
        let mut u = u.clone();
        u.stats.ship_type = match u.odf.as_str() {
            "fx_frigate" => Some("c".into()),
            "fx_cruiser" => Some("b".into()),
            _ => None,
        };
        // Stations and yards are starbase classes, as in the games' data.
        if matches!(u.odf.as_str(), "fx_station" | "fx_yard") {
            u.is_starbase = true;
        }
        b = b.unit(u);
    }
    let settings = sta_content::StrategicMap {
        threat_map_resolution: Some(1000), relaxation_coefficient: Some(Fixed::from_f64(0.5)), relaxation_cycles: Some(1),
        death_map_resolution: Some(1000), empire_map_resolution: Some(1000), exploration_map_resolution: Some(1000),
        goal_map_resolution: Some(1000),
    };
    let limits: String = plan::GoalKind::ALL.iter().map(|k| format!("int MAX_EVAL_{0} = 1000;\nint MAX_EXEC_{0} = 1000;\n", k.suffix())).collect();
    let text = format!("{limits}int MAX_EXEC_EXPLORE = 2;\nint recompute_strategy_period = 100;\n\
        int attack_troops_priority = 100;\nint attack_enemy_base_priority = 300;\nint defend_priority = 200;\n\
        int resource_priority = 50;\nint intrinsic_value_bonus = 10;\nint exploration_priority = 200;\n\
        int min_attack_force = 2;\nint min_defense_force = 1;\nint min_exploration_force = 1;\nint min_escort_force = 1;\n\
        double max_matching_force_ratio = 1.0;\ndouble distance_from_goal_match_modifier = -0.01;\n\
        double fleetAIRatio = 0.2;\n");
    let (aip, warnings) = Aip::parse("invented.aip", &text);
    assert!(warnings.is_empty(), "{warnings:?}");
    (b.build().unwrap().with_strategic_map(settings), aip)
}

/// Sanity soak: an Armada II family seat against an idle one on `two_bases`. Its fleets carry
/// out the goals: it builds, explores, attacks and wins, every order is accepted, and it does
/// not flood the game with orders.
#[test]
fn an_armada_two_seat_builds_explores_and_attacks_with_its_fleets() {
    for profile in [sta_content::Profile::Sta2Classic, sta_content::Profile::Fo4] {
        let (db, aip) = armada_two(profile);
        // A seed whose match sees every kind of fleet: with some seeds no siege fleet forms.
        let setup = setup(3, db);
        let mut sim = Sim::from_setup(&setup);
        start(&mut sim, &setup);
        let cfg = SkirmishConfig::from_setup(&setup, P0).unwrap().with_aip(&aip);
        let mut ai = SkirmishController::new(cfg);
        // As the instant-action constructor sets it (the fake content has no race plan to mount):
        // the seat's craft draw for the strike forces.
        ai.instant_action = true;
        let reg = Registry::builtin();
        let mut idle = reg.create_for_seat(crate::IDLE, &setup, P1).unwrap();
        let (mut events, mut rejected, mut orders) = (Vec::<SimEvent>::new(), 0usize, 0usize);
        let mut kinds = BTreeSet::new();
        let mut peak_ships = 0;
        let mut won_at = None;
        for _ in 0..30 * 60 * u64::from(TICK_HZ) {
            let view = sim.view();
            let mut out = Vec::new();
            ai.think(&view, &events, &mut out);
            idle.think(&view, &events, &mut out);
            orders += out.iter().filter(|c| matches!(c.kind, CommandKind::Order(_))).count();
            if let Some(fleets) = ai.fleets() {
                kinds.extend(fleets.fleets().iter().map(|f| format!("{:?}{}", f.kind, if f.strike.is_some() { " strike" } else { "" })));
            }
            let o = sim.step(&out);
            rejected += o.events.iter().filter(|e| matches!(e, SimEvent::Rejected { player, .. } if *player == P0)).count();
            peak_ships = peak_ships.max(o.view.units.iter().filter(|u| u.owner == P0 && fleet_role(&setup.content, u.def) == Role::Warship).count());
            events = o.events;
            if sim.winners().is_some() {
                won_at = Some(o.view.tick);
                break;
            }
        }
        let ticks = sim.view().tick.max(1);
        eprintln!("P4 soak {profile:?}: won_at {won_at:?} winners {:?} orders {orders} ({:.1}/min) rejected {rejected} peak warships {peak_ships} fleet kinds {kinds:?} waves {}",
            sim.winners(), orders as f64 * 60.0 * f64::from(TICK_HZ) / ticks as f64, ai.waves.len());
        assert_eq!(sim.winners(), Some(vec![P0]), "{profile:?}: its fleets finish the idle seat");
        assert!(orders < (ticks / u64::from(TICK_HZ)) as usize, "{profile:?}: fewer than one order a second on average");
        assert!(ai.waves.is_empty(), "{profile:?}: no waves");
        assert!(peak_ships >= 2, "{profile:?}: it builds warships");
        assert!(kinds.contains("Attack") || kinds.contains("Attack strike"), "{profile:?}: attack fleets formed: {kinds:?}");
        for kind in ["Defend", "Explore", "Siege", "Attack strike"] {
            assert!(kinds.contains(kind), "{profile:?}: {kind} fleets formed: {kinds:?}");
        }
        assert_eq!(rejected, 0, "{profile:?}: every order is accepted");
    }
}

/// `armada_two` with the skirmish plan files under the engines' lookup names (invented contents):
/// the invented plan is the base plan, and each personality leans the priorities its own way.
fn armada_two_with_plans(profile: sta_content::Profile) -> ContentDb {
    use posture::files;
    let (db, base) = armada_two(profile);
    let personalities = [
        (files::EXPLORATION, "int exploration_priority = 400;\n"),
        (files::HARD_EXPLORATION, "int exploration_priority = 400;\nint min_attack_force = 3;\n"),
        (files::DEFENSIVE, "int defend_priority = 600;\nint attack_enemy_base_priority = 100;\n"),
        (files::HARD_DEFENSIVE, "int defend_priority = 600;\nint min_attack_force = 3;\n"),
        (files::AGGRESSIVE, "int attack_enemy_base_priority = 600;\nint attack_troops_priority = 200;\n"),
        (files::HARD_AGGRESSIVE, "int attack_enemy_base_priority = 800;\nint attack_troops_priority = 300;\n"),
        (files::VERY_AGGRESSIVE, "int attack_enemy_base_priority = 1200;\nint defend_priority = 50;\n"),
        (files::ROOTS_EASY_AGGRESSIVE, "int attack_enemy_base_priority = 500;\n"),
        (files::ROOTS_MODIFIED_AGGRESSIVE, "int attack_enemy_base_priority = 700;\n"),
    ];
    let mut db = db.with_base_plan(base);
    for (name, text) in personalities {
        db = db.with_plan_file(name, Aip::parse(name, text).0);
    }
    for suffix in [files::INSTANT_ACTION_LIST, files::DEFENSIVE_LIST, files::OFFENSIVE_LIST, files::ENDGAME_LIST] {
        let name = format!("fx{suffix}");
        db = db.with_plan_file(&name, Aip::parse(&name, "int min_resource_force = 2;\n").0);
    }
    db
}

/// Planner soak, part 5: two Armada II family skirmish seats (one normal, one hard) against each
/// other on `two_bases`. Each switches its plans with its strength and the time, calls for help
/// when attacked and answers the calls, with ships and strike forces; every order is accepted.
#[test]
fn two_armada_two_seats_switch_plans_and_answer_distress_calls() {
    for profile in [sta_content::Profile::Sta2Classic, sta_content::Profile::Fo4] {
        let db = armada_two_with_plans(profile);
        let mut setup = setup(2, db);
        setup.players[1].control = Control::Ai(SKIRMISH_HARD.into());
        let mut sim = Sim::from_setup(&setup);
        start(&mut sim, &setup);
        let mut seats: Vec<SkirmishController> = [(P0, posture::Difficulty::Normal, PERIOD), (P1, posture::Difficulty::Hard, 5)]
            .into_iter()
            .map(|(p, d, period)| SkirmishController::skirmish_seat(SkirmishConfig::for_instant_action(&setup, p).unwrap(), period, d))
            .collect();
        let (mut events, mut rejected) = (Vec::<SimEvent>::new(), 0usize);
        let mut calls = [0usize; 2];
        let mut answers = [0usize; 2];
        let mut strike_answers = [0usize; 2];
        let mut forced = [0usize; 2];
        let mut stances: [BTreeSet<String>; 2] = Default::default();
        let mut won_at = None;
        for _ in 0..30 * 60 * u64::from(TICK_HZ) {
            let view = sim.view();
            let mut out = Vec::new();
            for (i, ai) in seats.iter_mut().enumerate() {
                let layer = format!("{:?}", ai.distress);
                let called_strikes = |ai: &SkirmishController| ai.fleets().map_or(0, |f| f.fleets().iter()
                    .filter(|f| f.strike == Some(fleets::Strike { committed: true, priority: None }) && f.dest.is_some()).count());
                let strikes_before = called_strikes(ai);
                forced[i] += usize::from(ai.forced_now(view.clock));
                ai.think_as(&view, &events, &mut out, Think::Full);
                let from = out.len();
                ai.answer_distress(&view, &events, &mut out);
                if format!("{:?}", ai.distress) != layer {
                    calls[i] += 1;
                    answers[i] += out[from..].iter().filter(|c| matches!(c.kind, CommandKind::Order(Order::Attack { .. }))).count();
                    strike_answers[i] += called_strikes(ai).saturating_sub(strikes_before);
                }
                if let Some(stance) = ai.posture().stance {
                    stances[i].insert(format!("{stance:?}"));
                }
            }
            let o = sim.step(&out);
            rejected += o.events.iter().filter(|e| matches!(e, SimEvent::Rejected { .. })).count();
            events = o.events;
            if sim.winners().is_some() {
                won_at = Some(o.view.tick);
                break;
            }
        }
        for (i, ai) in seats.iter().enumerate() {
            eprintln!("P5 soak {profile:?} seat {i}: won_at {won_at:?} winners {:?} stances {:?} loads {} {:?} calls {} ship answers {} strike answers {} forced passes {} all-out ships {}",
                sim.winners(), stances[i], ai.posture().loaded.len(), ai.posture().loaded, calls[i], answers[i], strike_answers[i], forced[i], ai.posture().all_out.len());
        }
        assert!(seats.iter().all(|ai| !ai.posture().loaded.is_empty()), "{profile:?}: every seat loads its stance's plans");
        // A normal seat chooses its stance by its strength from the first step on, and leaves the easy one alone.
        assert!(!stances[0].is_empty() && !stances[0].contains("Easy"), "{profile:?}: {:?}", stances[0]);
        for i in 0..2 {
            assert!(forced[i] <= calls[i], "{profile:?} seat {i}: a forced pass answers a call");
        }
        assert!(calls.iter().sum::<usize>() > 0, "{profile:?}: attacked seats call for help");
        assert!(answers.iter().sum::<usize>() + strike_answers.iter().sum::<usize>() > 0, "{profile:?}: calls are answered");
        assert_eq!(rejected, 0, "{profile:?}: every order is accepted");
    }
}

#[test]
fn squadron_launches_complete_one_ai_queue_entry() {
    let s = setup(1, sta_content::fake::db());
    let mut ai = SkirmishController::new(SkirmishConfig::from_setup(&s, P0).unwrap());
    let yard = EntityId(20);
    let first = EntityId(21);
    let second = EntityId(22);
    let descriptor = s.content.key("fx_frigate").unwrap();
    let squad = sta_sim::production::squadrons::SquadView {
        id: 1, descriptor, owner: P0, slots: vec![Some(first), None],
    };
    let mut view = WorldView { squads: vec![squad], ..WorldView::default() };
    ai.queued.insert(yard, vec![(1, descriptor), (2, descriptor)]);
    ai.absorb(&view, &[SimEvent::Built { builder: yard, id: first }]);
    assert_eq!(ai.queued[&yard], [(2, descriptor)]);
    view.squads[0].slots[1] = Some(second);
    ai.absorb(&view, &[SimEvent::Built { builder: yard, id: second }]);
    assert_eq!(ai.queued[&yard], [(2, descriptor)]);
}
