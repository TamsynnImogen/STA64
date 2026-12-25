//! LUA-28: the skirmish AI leaves special-forces craft alone. Fake content, authored scene.

use std::collections::BTreeSet;
use std::sync::Arc;

use sta_core::{EntityId, Fixed, PlayerId, TICK_HZ, TeamId, Vec3};
use sta_sim::command::{Command, CommandKind, Edit, Order};
use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use sta_sim::{Sim, SimEvent, WorldSource};

use crate::Registry;

fn v(x: i32, z: i32) -> Vec3 {
    Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::from_int(z) }
}

fn units_of(order: &Order) -> &[EntityId] {
    match order {
        Order::Move { units, .. }
        | Order::Attack { units, .. }
        | Order::AttackAny { units }
        | Order::Mine { units, .. }
        | Order::Stop { units }
        | Order::Patrol { units, .. }
        | Order::Special { units, .. } => units,
        _ => &[],
    }
}

/// Run the AI for `minutes`; returns every unit of seat 0 it ordered, with `flag` of the six
/// cruisers flagged first.
fn ordered(flag: bool, minutes: u64) -> (BTreeSet<EntityId>, Vec<EntityId>) {
    let seat = |id: u8, control| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control };
    let setup = GameSetup {
        seed: 5,
        map: Arc::new(sta_content::fake::two_bases()),
        content: Arc::new(sta_content::fake::db()),
        players: vec![seat(0, Control::Ai(super::SKIRMISH.into())), seat(1, Control::Idle)],
        options: GameOptions::default(),
    };
    let db = Arc::clone(&setup.content);
    let mut sim = Sim::from_setup(&setup);
    let ahead = (Fixed::ZERO, Fixed::ONE);
    let mut seq = 0;
    let mut bench = |e: Edit| {
        seq += 1;
        Command { player: PlayerId::BENCH, seq, kind: CommandKind::Edit(e) }
    };
    let mut batch = Vec::new();
    for (i, s) in setup.map.starts.iter().enumerate() {
        let p = PlayerId(i as u8);
        for (odf, dz) in [("fx_station", 0), ("fx_yard", 300)] {
            let pos = Vec3 { x: s.pos.x, y: s.pos.y, z: s.pos.z + Fixed::from_int(dz) };
            batch.push(bench(Edit::Spawn { odf: db.key(odf).unwrap(), player: p, pos, heading: s.heading }));
        }
        batch.push(bench(Edit::Cargo(p, 0, Fixed::from_int(1000))));
    }
    sim.step(&batch);
    let cruisers: Vec<EntityId> = (0..6)
        .map(|n| sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(0), v(1500 + 40 * n, 1500), ahead).unwrap())
        .collect();
    if flag {
        let edits: Vec<Command> = cruisers
            .iter()
            .enumerate()
            .map(|(n, id)| Command { player: PlayerId::SCRIPT, seq: n as u32 + 1, kind: CommandKind::Edit(Edit::SpecialForces(*id, true)) })
            .collect();
        sim.step(&edits);
        assert!(cruisers.iter().all(|id| sim.view().is_special_forces(*id)), "the view lists the flagged craft");
    }
    let mut ctl = Registry::builtin().create_for_seat(super::SKIRMISH, &setup, PlayerId(0)).unwrap();
    let (mut events, mut seen) = (Vec::<SimEvent>::new(), BTreeSet::new());
    for _ in 0..minutes * 60 * u64::from(TICK_HZ) {
        let view = sim.view();
        let mut out = Vec::new();
        ctl.think(&view, &events, &mut out);
        for c in &out {
            if let CommandKind::Order(o) = &c.kind {
                seen.extend(units_of(o).iter().copied());
            }
        }
        events = sim.step(&out).events;
    }
    (seen, cruisers)
}

#[test]
fn flagged_craft_get_no_orders_from_the_strategic_ai_and_unflagged_ones_do() {
    let (seen, cruisers) = ordered(false, 6);
    assert!(cruisers.iter().any(|c| seen.contains(c)), "control: the AI uses unflagged warships");
    let (seen, cruisers) = ordered(true, 6);
    assert!(cruisers.iter().all(|c| !seen.contains(c)), "no order named a flagged craft: {seen:?}");
}

#[test]
fn retreating_ai_craft_reaches_yard_while_skirmish_controller_runs() {
    use sta_content::{ContentDb, Profile, RaceBoarding};
    let fake = sta_content::fake::db();
    let rules = fake
        .rules()
        .clone()
        .with_race_boarding(vec![("fx".into(), RaceBoarding { retreat_strength: Fixed::from_f64(0.50), ..RaceBoarding::default() })]);
    let mut b = ContentDb::builder().profile(Profile::Sta2Classic).features(Profile::Sta2Classic.features());
    for w in fake.weapons() {
        b = b.weapon(w.clone());
    }
    for u in fake.units() {
        let mut u = u.clone();
        match u.odf.as_str() {
            "fx_yard" => u.repair.repair_facility = Some(true),
            "fx_cruiser" => {
                u.hull = Fixed::from_int(1000);
                u.shields.max = Fixed::from_int(200);
                u.shields.recharge = Fixed::from_f64(0.1);
                u.stats.health_rate = Some(Fixed::from_int(2));
                u.race = "fx".into();
            }
            _ => {}
        }
        b = b.unit(u);
    }
    let db = Arc::new(b.build().unwrap().with_rules(rules));
    let seat = |id: u8, control| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control };
    let setup = GameSetup {
        seed: 5,
        map: Arc::new(sta_content::fake::two_bases()),
        content: Arc::clone(&db),
        players: vec![seat(0, Control::Ai(super::SKIRMISH.into())), seat(1, Control::Idle)],
        options: GameOptions::default(),
    };
    let mut sim = Sim::from_setup(&setup);
    let ahead = (Fixed::ZERO, Fixed::ONE);
    let yard = sim.spawn_def(db.key("fx_yard").unwrap(), PlayerId(0), v(0, 0), ahead).unwrap();
    let ship = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(0), v(0, 600), ahead).unwrap();
    // Beyond the ship's scan radius: an enemy its idle pick held would send it pursuing on the
    // first idle tick, before it is queued for repair (the engine's idle repair runs only without
    // a pick, and then the pursuit; `sta_sim` `alert::a2`).
    let enemy = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(1), v(0, 1700), ahead).unwrap();
    // Damage shields and hull below retreatStrength so idle repair queues the ship at `yard`.
    sim.step(&[
        Command { player: PlayerId::SCRIPT, seq: 1, kind: CommandKind::Edit(Edit::ShieldPercent(ship, Fixed::from_f64(0.10))) },
        Command { player: PlayerId::SCRIPT, seq: 2, kind: CommandKind::Edit(Edit::Damage(ship, Fixed::from_int(300))) },
    ]);
    sim.step(&[]);
    assert_eq!(sim.repairs().yard_of(ship), Some(yard), "sim queued the damaged AI craft at its yard");
    assert!(sim.view().is_getting_repaired(ship), "view reports GettingRepaired");

    let mut ctl = Registry::builtin().create_for_seat(super::SKIRMISH, &setup, PlayerId(0)).unwrap();
    let mut events = Vec::<SimEvent>::new();
    let mut reached_full = false;
    for tick in 0..30 * u64::from(TICK_HZ) {
        // Keep the enemy moving so `engage`/`go` would re-issue Move if the AI touched `ship`.
        if tick % 15 == 0 {
            let to = v(if (tick / 15) % 2 == 0 { 200 } else { -200 }, 1700);
            let _ = sim.step(&[Command {
                player: PlayerId::SCRIPT,
                seq: tick as u32 + 1,
                kind: CommandKind::ScriptOrder(Order::Move { units: vec![enemy], to, queue: false, mode: None }),
            }]);
        }
        let view = sim.view();
        let repairing_now = view.is_getting_repaired(ship);
        let mut out = Vec::new();
        ctl.think(&view, &events, &mut out);
        if repairing_now {
            for c in &out {
                if let CommandKind::Order(o) = &c.kind {
                    assert!(!units_of(o).contains(&ship), "AI must not order craft while queued for repair: {o:?}");
                }
            }
        }
        events = sim.step(&out).events;
        if sim.unit(ship).is_some_and(|u| u.hull[0] >= u.hull[1] && u.shields.now[0] >= u.shields.max) {
            reached_full = true;
            break;
        }
    }
    assert!(reached_full, "retreating AI craft should reach the yard and finish repairing without flip-flopping");
}

#[test]
fn fo_warp_fallback_craft_reaches_base_while_skirmish_controller_runs() {
    use sta_content::{ContentDb, Profile, RaceBoarding};
    let fake = sta_content::fake::db();
    let rules = fake
        .rules()
        .clone()
        .with_race_boarding(vec![("fx".into(), RaceBoarding { retreat_strength: Fixed::from_f64(0.50), ..RaceBoarding::default() })]);
    let mut b = ContentDb::builder().profile(Profile::Fo4).features(Profile::Fo4.features());
    for w in fake.weapons() {
        b = b.weapon(w.clone());
    }
    for u in fake.units() {
        let mut u = u.clone();
        match u.odf.as_str() {
            "fx_station" => u.is_starbase = true,
            "fx_cruiser" => {
                u.hull = Fixed::from_int(1000);
                u.shields.max = Fixed::from_int(200);
                u.shields.recharge = Fixed::ZERO;
                u.race = "fx".into();
            }
            _ => {}
        }
        b = b.unit(u);
    }
    let db = Arc::new(b.build().unwrap().with_rules(rules));
    let seat = |id: u8, control| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control };
    let setup = GameSetup {
        seed: 5,
        map: Arc::new(sta_content::fake::two_bases()),
        content: Arc::clone(&db),
        players: vec![seat(0, Control::Ai(super::SKIRMISH.into())), seat(1, Control::Idle)],
        options: GameOptions::default(),
    };
    let mut sim = Sim::from_setup(&setup);
    let ahead = (Fixed::ZERO, Fixed::ONE);
    let base_pos = v(-1500, 0);
    let _base = sim.spawn_def(db.key("fx_station").unwrap(), PlayerId(0), base_pos, ahead).unwrap();
    let ship = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(0), v(0, 0), ahead).unwrap();
    // Beyond the ship's scan radius (see the test above).
    let enemy = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(1), v(1200, 0), ahead).unwrap();

    // No repair yard exists: damage hull below 50% (FO measures hull when max_hull >= max_shields). The
    // seat has founded its base.
    sim.step(&[
        Command { player: PlayerId(0), seq: 0, kind: CommandKind::BaseSite(base_pos) },
        Command { player: PlayerId::SCRIPT, seq: 1, kind: CommandKind::Edit(Edit::Damage(ship, Fixed::from_int(800))) },
    ]);
    // A craft looks for its spot once a second.
    for _ in 0..TICK_HZ {
        if !sim.view().is_retreating(ship) {
            sim.step(&[]);
        }
    }
    assert!(sim.view().is_retreating(ship), "view reports FO warp-fallback craft as retreating");

    let mut ctl = Registry::builtin().create_for_seat(super::SKIRMISH, &setup, PlayerId(0)).unwrap();
    let mut events = Vec::<SimEvent>::new();
    let mut arrived = false;
    for tick in 0..40 * u64::from(TICK_HZ) {
        if tick % 15 == 0 {
            let to = v(1200, if (tick / 15) % 2 == 0 { 200 } else { -200 });
            let _ = sim.step(&[Command {
                player: PlayerId::SCRIPT,
                seq: tick as u32 + 1,
                kind: CommandKind::ScriptOrder(Order::Move { units: vec![enemy], to, queue: false, mode: None }),
            }]);
        }
        let view = sim.view();
        let retreating_now = view.is_retreating(ship);
        let mut out = Vec::new();
        ctl.think(&view, &events, &mut out);
        if retreating_now {
            for c in &out {
                if let CommandKind::Order(o) = &c.kind {
                    assert!(!units_of(o).contains(&ship), "AI must not order FO warp-retreating craft: {o:?}");
                }
            }
        }
        events = sim.step(&out).events;
        if let Some(u) = sim.unit(ship) {
            let dx = (u.pos.x - base_pos.x).abs();
            let dz = (u.pos.z - base_pos.z).abs();
            // The nearest spot clear of the station and its footprint buffer.
            if dx < Fixed::from_int(300) && dz < Fixed::from_int(300) {
                arrived = true;
                break;
            }
        }
    }
    assert!(arrived, "FO warp-fallback craft should arrive near its base without flip-flopping");
}

#[test]
fn attacking_ai_craft_under_fire_retreats_and_reaches_yard_while_skirmish_controller_runs() {
    use sta_content::{ContentDb, Profile, RaceBoarding};
    let fake = sta_content::fake::db();
    let rules = fake
        .rules()
        .clone()
        .with_race_boarding(vec![("fx".into(), RaceBoarding { retreat_strength: Fixed::from_f64(0.50), ..RaceBoarding::default() })]);
    let mut b = ContentDb::builder().profile(Profile::Sta2Classic).features(Profile::Sta2Classic.features());
    for w in fake.weapons() {
        b = b.weapon(w.clone());
    }
    for u in fake.units() {
        let mut u = u.clone();
        match u.odf.as_str() {
            "fx_yard" => u.repair.repair_facility = Some(true),
            "fx_cruiser" => {
                u.hull = Fixed::from_int(1000);
                u.shields.max = Fixed::from_int(200);
                u.shields.recharge = Fixed::from_f64(0.1);
                u.stats.health_rate = Some(Fixed::from_int(2));
                u.race = "fx".into();
            }
            _ => {}
        }
        b = b.unit(u);
    }
    let db = Arc::new(b.build().unwrap().with_rules(rules));
    let seat = |id: u8, control| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control };
    let setup = GameSetup {
        seed: 5,
        map: Arc::new(sta_content::fake::two_bases()),
        content: Arc::clone(&db),
        players: vec![seat(0, Control::Ai(super::SKIRMISH.into())), seat(1, Control::Idle)],
        options: GameOptions::default(),
    };
    let mut sim = Sim::from_setup(&setup);
    let ahead = (Fixed::ZERO, Fixed::ONE);
    let yard = sim.spawn_def(db.key("fx_yard").unwrap(), PlayerId(0), v(0, 0), ahead).unwrap();
    let ship = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(0), v(0, 600), ahead).unwrap();
    let enemy = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(1), v(0, 750), ahead).unwrap();

    // Order both craft to attack each other, and drop `ship`'s shields below 50% so the enemy's first hit triggers retreat.
    sim.step(&[
        Command { player: PlayerId(0), seq: 1, kind: CommandKind::Order(Order::Attack { units: vec![ship], target: enemy }) },
        Command { player: PlayerId::SCRIPT, seq: 2, kind: CommandKind::ScriptOrder(Order::Attack { units: vec![enemy], target: ship }) },
        Command { player: PlayerId::SCRIPT, seq: 3, kind: CommandKind::Edit(Edit::ShieldPercent(ship, Fixed::from_f64(0.20))) },
    ]);

    let mut ctl = Registry::builtin().create_for_seat(super::SKIRMISH, &setup, PlayerId(0)).unwrap();
    let mut events = Vec::<SimEvent>::new();
    let mut queued_at_yard = false;
    let mut reached_full = false;
    for _ in 0..40 * u64::from(TICK_HZ) {
        let view = sim.view();
        let retreating_now = view.is_retreating(ship);
        if sim.repairs().yard_of(ship) == Some(yard) {
            queued_at_yard = true;
        }
        let mut out = Vec::new();
        ctl.think(&view, &events, &mut out);
        if retreating_now {
            for c in &out {
                if let CommandKind::Order(o) = &c.kind {
                    assert!(!units_of(o).contains(&ship), "AI must not order attacking craft once retreating: {o:?}");
                }
            }
        }
        events = sim.step(&out).events;
        if queued_at_yard && sim.unit(ship).is_some_and(|u| u.shields.now[0] >= u.shields.max && u.hull[0] >= u.hull[1]) {
            reached_full = true;
            break;
        }
    }
    assert!(queued_at_yard, "attacking craft under fire should trigger retreat to yard");
    assert!(reached_full, "attacking craft should reach the yard and finish repairing without flip-flopping");
}

/// Plan once from a hand-built view: its own yard plus `crafts` (def name, flagged), the AIP
/// list asking for `count` of `want`; returns what the yard was told to build.
fn builds(tree: Option<&str>, want: &str, count: i32, crafts: &[(&str, bool)]) -> Vec<sta_core::ContentKey> {
    use sta_sim::view::{UnitFlags, UnitView, WorldView};
    let db = Arc::new(super::tests::rebuilt_for_flags(tree));
    let key = |n: &str| db.key(n).unwrap();
    let mut cfg = super::SkirmishConfig {
        player: PlayerId(0),
        race: "fx".into(),
        content: Arc::clone(&db),
        home: Vec3::ZERO,
        enemy_starts: Vec::new(),
        nodes: Vec::new(),
        map: None,
        seed: 1,
        params: super::Params::default(),
    };
    cfg.params.build_list = vec![sta_content::BuildItem {
        unit: want.into(),
        count: Fixed::from_int(count),
        base: None,
        max: None,
        tech_level: None,
    }];
    let me = sta_sim::view::PlayerView {
        crew: None,
        id: PlayerId(0),
        team: TeamId(0),
        resources: vec![Fixed::from_int(100_000); 4],
        officers: [Fixed::ZERO; 2],
        eliminated: false,
        relations: Vec::new(),
    };
    let unit = |id: u32, def: &str| UnitView {
        id: EntityId(id),
        def: key(def),
        owner: PlayerId(0),
        pos: Vec3::ZERO,
        heading: (Fixed::ONE, Fixed::ZERO),
        speed: Fixed::ZERO,
        hull: [Fixed::ONE; 2],
        shields: [[Fixed::ZERO; 2]; 4],
        crew: None,
        energy: None,
        autonomy: None,
        flags: UnitFlags::SELECTABLE,
        progress: None,
    };
    let mut units = vec![unit(1, "fx_yard"), unit(2, "fx_station")];
    let mut flagged = Vec::new();
    for (n, (def, on)) in crafts.iter().enumerate() {
        let id = 10 + n as u32;
        units.push(unit(id, def));
        if *on {
            flagged.push(EntityId(id));
        }
    }
    let mut view = WorldView { units, ..WorldView::default() };
    view.attrs.special_forces = flagged;
    let mut ai = super::SkirmishController::new(cfg);
    let mut out = Vec::new();
    ai.plan(&view, &me, &mut out, true);
    out.iter()
        .filter_map(|c| match &c.kind {
            CommandKind::Order(Order::Build { what, .. }) => Some(*what),
            _ => None,
        })
        .collect()
}

// With the list satisfied the yard still fills the army with the dearest warship (not the
// frigate), so these tests look for the listed class among what it builds.
#[test]
fn build_totals_leave_flagged_craft_out_so_the_ai_builds_replacements() {
    let frigate = sta_content::fake::db().key("fx_frigate").unwrap();
    // Control: two unflagged frigates meet a list asking for two frigates.
    let b = builds(None, "fx_frigate", 2, &[("fx_frigate", false), ("fx_frigate", false)]);
    assert!(!b.contains(&frigate), "{b:?}");
    // One of them flagged: the total is one, so it builds a replacement.
    let b = builds(None, "fx_frigate", 2, &[("fx_frigate", false), ("fx_frigate", true)]);
    assert_eq!(b.first(), Some(&frigate), "{b:?}");
}

#[test]
fn a_flagged_craft_still_counts_as_a_tech_prerequisite() {
    // The cruiser needs a frigate. Prerequisites count flagged craft (the rule names build totals).
    let tree = "fx_frigate 0\nfx_miner 0\nfx_yard 0\nfx_station 0\nfx_cruiser 1 fx_frigate\n";
    let cruiser = sta_content::fake::db().key("fx_cruiser").unwrap();
    let b = builds(Some(tree), "fx_cruiser", 1, &[]);
    assert!(!b.contains(&cruiser), "control: no frigate, no cruiser: {b:?}");
    for flagged in [false, true] {
        let b = builds(Some(tree), "fx_cruiser", 1, &[("fx_frigate", flagged)]);
        assert_eq!(b.first(), Some(&cruiser), "frigate flagged={flagged}: {b:?}");
    }
}
