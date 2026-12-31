use super::*;
use sta_content::fake;
use sta_sim::command::LocalRouter;
use sta_sim::{SimEvent, WorldSource};

fn cfg(opponent: Opponent) -> SkirmishCfg {
    SkirmishCfg { seat: 0, opponent, race: None, opponent_race: None }
}

fn setup(opponent: Opponent) -> (GameSetup, Races) {
    let (map, db) = (Arc::new(fake::two_bases()), Arc::new(fake::db()));
    let races = Races::default();
    let s = seats(&map, &cfg(opponent), &races, &db).expect("two starts");
    (GameSetup { seed: 5, map, content: db, players: s.players, options: Default::default() }, races)
}

#[test]
fn noai_is_a_local_skirmish_launch_option() {
    for flag in ["--noai", "-noai"] {
        let cfg = LaunchConfig::parse([flag.to_owned()]);
        assert!(cfg.noai && cfg.unknown.is_empty());
        assert_eq!(SkirmishCfg::from_launch(&cfg).opponent, Opponent::Idle);
    }
}

#[test]
fn seats_are_the_local_player_and_one_opponent() {
    let (map, db) = (fake::two_bases(), fake::db());
    let s = seats(&map, &cfg(Opponent::Skirmish), &Races::default(), &db).unwrap();
    let controls: Vec<_> = s.players.iter().map(|p| (p.id.0, p.team.0, p.control.clone())).collect();
    assert_eq!(controls, [(0, 0, Control::Human), (1, 1, Control::Ai("skirmish".into()))]);
    assert_eq!(s.players[0].race, "fx");
    assert_eq!(s.local.name, "fx");
    assert!(s.summary.contains("skirmish AI"), "{}", s.summary);

    let idle = seats(&map, &SkirmishCfg { seat: 1, ..cfg(Opponent::Idle) }, &Races::default(), &db).unwrap();
    let controls: Vec<_> = idle.players.iter().map(|p| (p.id.0, p.control.clone())).collect();
    assert_eq!(controls, [(0, Control::Idle), (1, Control::Human)]);

    let missing = seats(&map, &SkirmishCfg { seat: 7, ..cfg(Opponent::Idle) }, &Races::default(), &db);
    assert!(missing.err().unwrap().contains("seat 7"));
    let mut one = map.clone();
    one.starts.truncate(1);
    assert!(seats(&one, &cfg(Opponent::Idle), &Races::default(), &db).is_err());
}

#[test]
fn seats_respect_catalogue_eligibility_including_explicit_requests() {
    let (map, db) = (fake::two_bases(), fake::db());
    assert!(seats(&map, &cfg(Opponent::Idle), &Races::from_defs(Vec::new()), &db)
        .err().unwrap().contains("no playable races"));
    let mut loader = |name: &str, version| {
        if version != 0 { return None; }
        match name.trim_end_matches(".odf") {
            "races" => Some("numberofraces=2\nrace0=allowed\nrace1=observer".into()),
            "allowed" => Some("name=fx\ninstantActionSlot=0".into()),
            "observer" => Some("name=observer".into()),
            _ => None,
        }
    };
    let (races, _) = Races::load_with(&mut loader);
    let wanted = SkirmishCfg { race: Some("observer".into()), ..cfg(Opponent::Idle) };
    let s = seats(&map, &wanted, &races, &db).unwrap();
    assert_eq!(s.local.name, "fx");
    assert!(s.players.iter().all(|p| p.race == "fx"));
}

#[test]
fn offered_player_keys_cannot_be_shadowed_by_an_npc_odf_stem() {
    let (map, db) = (fake::two_bases(), fake::db());
    let (races, _) = Races::load_with(&mut |name, version| {
        if version != 0 { return None; }
        match name.trim_end_matches(".odf") {
            "races" => Some("numberofraces=2\nrace0=allowed\nrace1=fx".into()),
            "allowed" => Some("name=fx\ninstantActionSlot=0\ninterfaceConfiguration=correct.cfg\ninterfaceSprites=authored.spr".into()),
            "fx" => Some("name=npc\ninterfaceConfiguration=wrong.cfg\ninterfaceSprites=wrong.spr".into()),
            _ => None,
        }
    });
    let wanted = SkirmishCfg { race: Some("FX".into()), ..cfg(Opponent::Idle) };
    let s = seats(&map, &wanted, &races, &db).unwrap();
    assert_eq!(s.local.name, "fx");
    assert_eq!(s.local.interface.as_deref(), Some("correct.cfg"));
    assert_eq!(s.local.interface_sprites.as_deref(), Some("authored.spr"));
}

#[test]
fn local_race_skin_resets_between_matches_and_does_not_follow_selection() {
    use crate::render::gui_sprites::GuiSkin;
    let mut app = App::new();
    app.init_resource::<GuiSkin>()
        .insert_resource(crate::ui::hud::HudConfig::default())
        .insert_resource(crate::sim_link::Selection::default())
        .add_systems(Update, apply_race);
    app.insert_resource(LocalRace {
        name: "local".into(), interface: None,
        interface_sprites: Some("authored.spr".into()), music: Vec::new(), sprites_override_global: false, button_sounds: None,
    });
    app.update();
    assert_eq!(app.world().resource::<GuiSkin>().table.as_deref(), Some("authored.spr"));
    app.world_mut().resource_mut::<crate::sim_link::Selection>().0.push(sta_sim::EntityId(123));
    app.update();
    assert_eq!(app.world().resource::<GuiSkin>().table.as_deref(), Some("authored.spr"));
    app.insert_resource(LocalRace {
        name: "no_skin".into(), interface: None, interface_sprites: None, music: Vec::new(), sprites_override_global: false, button_sounds: None,
    });
    app.update();
    assert_eq!(app.world().resource::<GuiSkin>().table, None);
    app.world_mut().resource_mut::<LocalRace>().interface_sprites = Some("second.spr".into());
    app.update();
    assert_eq!(app.world().resource::<GuiSkin>().table.as_deref(), Some("second.spr"));
    app.world_mut().resource_mut::<LocalRace>().sprites_override_global = true;
    app.update();
    assert!(app.world().resource::<GuiSkin>().override_global);
    app.world_mut().remove_resource::<LocalRace>();
    app.update();
    assert_eq!(app.world().resource::<GuiSkin>().table, None);
    assert!(!app.world().resource::<GuiSkin>().override_global, "no race resets the opt-in");
}

#[test]
fn only_the_ai_seat_gets_a_controller() {
    let (s, _) = setup(Opponent::Skirmish);
    assert_eq!(controllers(&s).len(), 1);
    let (s, _) = setup(Opponent::Idle);
    assert_eq!(controllers(&s).len(), 0);
}

#[test]
fn the_verdict_follows_eliminations() {
    let (s, races) = setup(Opponent::Idle);
    let mut sim = sta_sim::Sim::from_setup_with_starts(&s, &races).0;
    let view = sim.view();
    assert_eq!(verdict(&view, PlayerId(0)), None);
    let mut v = (*view).clone();
    v.players[1].eliminated = true;
    assert_eq!(verdict(&v, PlayerId(0)), Some(Verdict::Victory));
    assert_eq!(verdict(&v, PlayerId(1)), Some(Verdict::Defeat));
    v.players[0].eliminated = true;
    assert_eq!(verdict(&v, PlayerId(0)), Some(Verdict::Defeat));
    let _ = sim.step(&[]);
}

/// The real setup path on fake content: `seats` -> `GameSetup` -> `start` (starting
/// forces and stock, controllers) -> a `SimLink` with the controllers, stepped as the
/// game steps it. The AI seat (1) has a yard and a miner and nothing else; it mines,
/// builds warships, attacks the idle seat (0) and eliminates it.
#[test]
fn the_skirmish_ai_builds_and_attacks_in_the_game_setup_path() {
    let (s, races) = setup(Opponent::Skirmish);
    let (sim, _, ctrl) = start(&s, &races);
    let mut link = SimLink::new(Box::new(sim), Box::new(LocalRouter::new()), PlayerId(0)).with_controllers(ctrl);
    assert_eq!(link.controllers(), 1);

    let ai = PlayerId(1);
    let (mut built, mut hits, mut rejected, mut won_at) = (0, 0, 0, None);
    let mut shooters = std::collections::BTreeSet::new();
    for _ in 0..45_000 {
        let events = link.tick().expect("local router never stalls");
        let view = link.curr().clone();
        for e in &events {
            match e {
                SimEvent::Built { id, .. } if view.unit(*id).is_some_and(|u| u.owner == ai) => built += 1,
                SimEvent::Hit { by, .. } => {
                    if let Some(u) = view.unit(*by).filter(|u| u.owner == ai) {
                        hits += 1;
                        shooters.insert(u.def);
                    }
                }
                SimEvent::Rejected { player, .. } if *player == ai => rejected += 1,
                _ => {}
            }
        }
        if verdict(&view, PlayerId(0)).is_some() {
            won_at = Some(view.tick);
            break;
        }
    }
    println!("skirmish AI: {built} units built, {hits} hits from {} kinds of ship, {rejected} rejected, eliminated the idle seat at {won_at:?}", shooters.len());
    assert!(built >= 3, "the AI built warships ({built})");
    assert!(hits > 0, "the AI's ships hit the idle seat");
    assert_eq!(rejected, 0, "no order of the AI was rejected");
    let tick = won_at.expect("the AI wins");
    assert_eq!(verdict(link.curr(), PlayerId(0)), Some(Verdict::Defeat));
    assert_eq!(verdict(link.curr(), ai), Some(Verdict::Victory));
    assert!(tick < 45_000);
}

#[test]
fn an_idle_opponent_never_acts_and_survives() {
    let (s, races) = setup(Opponent::Idle);
    let (sim, _, ctrl) = start(&s, &races);
    assert!(ctrl.is_empty());
    let mut link = SimLink::new(Box::new(sim), Box::new(LocalRouter::new()), PlayerId(0)).with_controllers(ctrl);
    let before = link.curr().units.len();
    for _ in 0..600 {
        link.tick().unwrap();
    }
    assert_eq!(link.curr().units.len(), before);
    assert_eq!(verdict(link.curr(), PlayerId(0)), None);
}

/// A map of the install a skirmish of two can start on: `sta_testkit::a_map`'s when it has two start positions, else
/// the first that has (the originals keep their one-player maps in the same folder). `None` after the skip line.
pub(crate) fn skirmish_map(vfs: &sta_vfs::Vfs, db: &ContentDb, index: &sta_content::OdfIndex) -> Option<String> {
    let first = sta_testkit::a_map(vfs)?;
    let stems = vfs.list("bzn").iter()
        .filter_map(|p| std::path::Path::new(p).file_name()?.to_str()?.rsplit_once('.').filter(|(_, ext)| ext.eq_ignore_ascii_case("bzn")).map(|(stem, _)| stem.to_owned()))
        .collect::<Vec<_>>();
    let starts = |name: &str| {
        let bzn = vfs.read(&format!("bzn/{name}.bzn")).and_then(Result::ok).and_then(|raw| sta_bzn::parse(&raw).ok());
        if bzn.is_none() { eprintln!("the map {name} does not read or parse: passed over"); }
        bzn.map_or(0, |bzn| sta_content::MapDef::from_bzn_in(&bzn, db, vfs, index).0.starts.len())
    };
    if let Some(named) = sta_testkit::var("STA64_TEST_MAP").filter(|named| first.eq_ignore_ascii_case(named)) {
        assert!(starts(&first) >= 2, "{named} (STA64_TEST_MAP) has fewer than two start positions");
    }
    let found = std::iter::once(first).chain(stems).find(|name| starts(name) >= 2);
    if found.is_none() {
        sta_testkit::skip("no map of the install has two start positions");
    }
    found
}

/// With an install variable (docs/GATED_TESTS.md): a skirmish on a real
/// multiplayer map (`STA64_TEST_MAP`, else [`skirmish_map`]) built as the game builds it.
/// Each seat gets its race's start units and stock, and the AI seat issues orders that
/// the sim accepts. Prints what the AI did in the first minutes.
/// `STA64_TEST_AI_TICKS` changes the default 9,000-tick budget (at most one hour).
/// `STA64_TEST_AI_REQUIRE_COMBAT=1` also requires mining, a newly built armed
/// craft, and that craft hitting the human opponent.
#[test]
fn install_skirmish_starts_and_the_ai_acts() {
    let Some(found) = sta_testkit::install_with_mod(sta_testkit::Kind::Any) else { return };
    let root = found.root_string();
    let ticks: u64 = std::env::var("STA64_TEST_AI_TICKS").map_or(9000, |s| s.parse().expect("STA64_TEST_AI_TICKS is an integer"));
    assert!((1..=108_000).contains(&ticks), "STA64_TEST_AI_TICKS must be between 1 and 108000");
    let require_combat = std::env::var("STA64_TEST_AI_REQUIRE_COMBAT").is_ok_and(|s| s == "1");
    let m = found.mod_string();
    let vfs = sta_vfs::Vfs::mount_install(std::path::Path::new(&root), Some(m.as_str()).filter(|m| !m.is_empty())).unwrap();
    let (index, _) = sta_content::OdfIndex::build(&vfs);
    let (db, _) = ContentDb::load(&vfs, &index).unwrap();
    let (races, _) = Races::load(&vfs, &index);
    let db = Arc::new(db);
    let Some(map_name) = skirmish_map(&vfs, &db, &index) else { return };
    if let Some(requested) = sta_testkit::var("STA64_TEST_MAP") {
        assert!(map_name.eq_ignore_ascii_case(&requested), "{requested} is not mounted in {root} + {m}");
    }
    let bzn = sta_bzn::parse(&vfs.read(&format!("bzn/{map_name}.bzn")).expect("map exists").unwrap()).unwrap();
    let cfg = SkirmishCfg { seat: 0, opponent: Opponent::Skirmish, race: std::env::var("STA64_TEST_RACE").ok(), opponent_race: std::env::var("STA64_TEST_OPPONENT_RACE").ok() };
    let side = crate::map::build_sim(&bzn, &map_name, &db, &index, &vfs, Some(0), Some((&cfg, &races)));
    let plan = side.skirmish.expect("a skirmish").unwrap_or_else(|e| panic!("{e}"));
    println!("{}", plan.summary);
    let side_starts: Vec<_> = bzn.start_locs.iter().map(|s| (s.team, s.pos[0] as i64, s.pos[2] as i64)).collect();
    println!("team objects {:?}", bzn.objects.iter().filter(|o| o.team > 0).map(|o| (o.odf.clone(), o.team, o.transform[9] as i64, o.transform[11] as i64)).collect::<Vec<_>>());
    let ai = PlayerId(plan.players.iter().find(|p| matches!(p.control, Control::Ai(_))).unwrap().id.0);
    let mut link = SimLink::new(Box::new(side.sim), Box::new(LocalRouter::new()), PlayerId(0)).with_controllers(side.controllers);
    assert_eq!(link.controllers(), 1);
    let name = |k| db.name(k).unwrap_or("?").to_owned();
    let (mut built, mut rejected, mut mined) = (Vec::new(), 0, 0);
    let mut armed_built = std::collections::BTreeSet::new();
    let mut built_ship_hits = 0;
    let armed = |key| db.unit(key).is_some_and(|d| {
        sta_sim::world::EntityKind::of_def(d) == sta_sim::world::EntityKind::Craft
            && d.class.0 != "constructionrig" && !d.mines()
            && d.hardpoints.iter().filter_map(|hp| db.weapon(hp.weapon.key))
                .any(|w| sta_sim::combat::weapons::attacks_units(w) && w.resource.is_none()
                    && w.damage > sta_sim::Fixed::ZERO && w.range > sta_sim::Fixed::ZERO)
    });
    let view = link.curr().clone();
    for p in &view.players {
        let mine: Vec<_> = view.units.iter().filter(|u| u.owner == p.id).map(|u| name(u.def)).collect();
        let at: Vec<_> = view.units.iter().filter(|u| u.owner == p.id).map(|u| (name(u.def), u.pos.x.to_f32() as i64, u.pos.z.to_f32() as i64)).collect();
        println!("seat {} at {at:?}; starts {:?}", p.id.0, side_starts);
        println!("seat {}: {mine:?} stock {:?}", p.id.0, p.resources.iter().map(|r| r.to_f32() as i64).collect::<Vec<_>>());
        if p.id == ai {
            assert!(!mine.is_empty(), "the AI seat has start units");
        }
    }
    for _ in 0..ticks {
        let pending = link.in_flight().to_vec();
        for e in link.tick().unwrap() {
            match e {
                SimEvent::Built { id, .. } => {
                    let v = link.curr();
                    if let Some(u) = v.unit(id).filter(|u| u.owner == ai) {
                        built.push((v.tick, name(u.def)));
                        if armed(u.def) { armed_built.insert(id); }
                    }
                }
                SimEvent::Hit { by, target, .. }
                    if armed_built.contains(&by) && link.curr().unit(target).is_some_and(|u| u.owner == PlayerId(0)) => built_ship_hits += 1,
                SimEvent::Rejected { player, seq } if player == ai => {
                    rejected += 1;
                    let command = pending.iter().find(|c| c.player == player && c.seq == seq);
                    let names = command.and_then(|c| match &c.kind {
                        sta_sim::command::CommandKind::Order(sta_sim::command::Order::Build { builder, what, .. }) =>
                            Some((link.curr().unit(*builder).map(|u| name(u.def)), name(*what))),
                        _ => None,
                    });
                    eprintln!("AI order rejected at tick {}: {:?} {names:?}", link.curr().tick, command.map(|c| &c.kind));
                }
                SimEvent::Delivered { player, .. } if player == ai => mined += 1,
                _ => {}
            }
        }
    }
    let v = link.curr();
    println!("after {ticks} ticks: AI built {built:?}, {} armed craft built, {built_ship_hits} hits from built craft, {rejected} rejected, {mined} deliveries; AI units now {:?}", armed_built.len(), v.units.iter().filter(|u| u.owner == ai).map(|u| name(u.def)).collect::<Vec<_>>());
    assert!(!built.is_empty(), "the AI built something in {ticks} ticks");
    assert_eq!(rejected, 0, "the sim accepted every order of the AI");
    if require_combat {
        assert!(mined > 0, "the AI delivered mined resources");
        assert!(!armed_built.is_empty(), "the AI produced an armed craft");
        assert!(built_ship_hits > 0, "a newly built armed craft hit the opponent");
    }
}

/// With an install variable (docs/GATED_TESTS.md; `STA64_TEST_MAP` picks the map): on a real skirmish
/// map (default `boobytrap`) the player's construction ship, ordered to build a structure
/// at sites 100 to 1200 off, starts building when the player can pay (the HUD refuses the click when not; the
/// sim, pay on deploy, accepts it and the deploy waits on funds).
#[test]
fn install_skirmish_rig_starts_building() {
    use sta_sim::command::{Command, CommandKind, Edit, Order};
    let Some(found) = sta_testkit::install_with_mod(sta_testkit::Kind::Any) else { return };
    let root = found.root_string();
    let m = found.mod_string();
    let vfs = sta_vfs::Vfs::mount_install(std::path::Path::new(&root), Some(m.as_str()).filter(|m| !m.is_empty())).unwrap();
    let (index, _) = sta_content::OdfIndex::build(&vfs);
    let (db, _) = ContentDb::load(&vfs, &index).unwrap();
    let (races, _) = Races::load(&vfs, &index);
    let db = Arc::new(db);
    let Some(map_name) = skirmish_map(&vfs, &db, &index) else { return };
    let bzn = sta_bzn::parse(&vfs.read(&format!("bzn/{map_name}.bzn")).expect("map exists").unwrap()).unwrap();
    let cfg = SkirmishCfg { seat: 0, opponent: Opponent::Skirmish, race: Some("federation".into()), opponent_race: None };
    let mut tried = 0;
    for funded in [false, true] {
        let mut clear_here = 0;
        for (i, (d, a)) in [(150.0f32, 0.0f32), (300.0, 90.0), (300.0, 200.0), (600.0, 300.0), (100.0, 45.0), (600.0, 120.0), (900.0, 0.0), (900.0, 180.0), (1200.0, 270.0)].into_iter().enumerate() {
            // The first five always; a crowded start needs the later sites too, the others do not.
            if i >= 5 && clear_here >= 3 { break; }
            let side = crate::map::build_sim(&bzn, &map_name, &db, &index, &vfs, Some(0), Some((&cfg, &races)));
            side.skirmish.expect("a skirmish").unwrap_or_else(|e| panic!("{e}"));
            let bounds = side.setup.map.bounds;
            let regions = &side.setup.map.regions;
            let seat_race = side.setup.players[0].race.clone();
            let mut sim = side.sim;
            let balance = sta_sim::Fixed::from_int(if funded { 100_000 } else { 0 });
            let stock = (0..sta_content::resources::SLOTS)
                .map(|slot| Command {
                    player: PlayerId::BENCH,
                    seq: 1 + slot as u32,
                    kind: CommandKind::Edit(Edit::Cargo(PlayerId(0), slot as u8, balance)),
                })
                .collect::<Vec<_>>();
            sim.step(&stock);
            // Some mods start with a base alone: give the seat its race's construction ship.
            let is_rig = |def| db.unit(def).is_some_and(|d| d.class.0 == "constructionrig");
            let start = sim.view();
            if !start.units.iter().any(|u| u.owner == PlayerId(0) && is_rig(u.def)) {
                assert!(db.profile().has_fo_hook(), "the original games start with a construction ship");
                let base = start.units.iter().find(|u| u.owner == PlayerId(0)).expect("a start unit").pos;
                let odf = sta_content::race::basic_builder(&db, &seat_race)
                    .or_else(|| races.playable().iter().find_map(|r| sta_content::race::basic_builder(&db, &r.name)))
                    .expect("a construction ship in the content");
                let pos = sta_sim::Vec3 { x: base.x + sta_sim::Fixed::from_int(400), ..base };
                sim.step(&[Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(Edit::Spawn {
                    odf, player: PlayerId(0), pos, heading: (sta_sim::Fixed::ONE, sta_sim::Fixed::ZERO) }) }]);
            }
            let mut link = SimLink::new(Box::new(sim), Box::new(LocalRouter::new()), PlayerId(0));
            let view = link.curr().clone();
            let rig = view.units.iter().find(|u| u.owner == PlayerId(0) && db.unit(u.def).is_some_and(|d| d.class.0 == "constructionrig")).expect("a rig");
            let bd = db.unit(rig.def).unwrap();
            // What the start lets the seat build: a base can be out of reach while it has one.
            let own = view.units.iter().filter(|u| u.owner == PlayerId(0))
                .fold(sta_content::techtree::Owned::new(&bd.race), |own, u| own.with(db.name(u.def).unwrap_or(""), 1));
            let allowed = |odf: &str| db.tech_tree()
                .is_none_or(|tree| tree.availability_for_builder(&db, odf, &bd.odf, &own, false).is_available());
            let what = bd.build.list.iter().filter(|r| allowed(&r.odf)).find(|r| db.unit(r.key).is_some_and(|d| {
                (!d.buildable_by_owner_race_only || d.race.eq_ignore_ascii_case(&seat_race)) && d.required_allied_race.is_none() && sta_sim::world::EntityKind::of_def(d) == sta_sim::world::EntityKind::Station
                    && sta_sim::world::EntityKind::build_requires_site(bd, d) && d.build.ticks > 0
                    && d.build.cost.iter().any(|&cost| cost > sta_sim::Fixed::ZERO)
            })).expect("buildable");
            let r = a.to_radians();
            let at = sta_sim::Vec3::from_f32([rig.pos.x.to_f32() + d * r.sin(), rig.pos.y.to_f32(), rig.pos.z.to_f32() + d * r.cos()]);
            // Use the live placement ghost's oriented footprints and map regions.
            // The older square-footprint helper can miss an overlapping structure.
            let ghost = crate::ui::hud::placement::ghost_site_with_context(
                &db, Some(&bounds), &view, what.key, rig.id, at, 0, regions, link.production(),
            );
            let clear = ghost.status.is_ok();
            tried += usize::from(clear);
            clear_here += usize::from(clear);
            link.submit(CommandKind::Order(Order::Build { builder: rig.id, what: what.key, at: Some(at) }));
            let (mut started, mut rejected) = (false, false);
            for _ in 0..3000 {
                for e in link.tick().unwrap() {
                    started |= matches!(e, SimEvent::BuildStarted { builder, .. } if builder == rig.id);
                    rejected |= matches!(e, SimEvent::Rejected { .. });
                }
                if started || rejected {
                    break;
                }
            }
            println!("{} d{d} a{a} clear {clear} funded {funded}: started {started} rejected {rejected}", what.odf);
            let reject_unfunded = db.unit_features(bd).pay_on_queue;
            assert_eq!(
                (started, rejected),
                (clear && funded, !clear || !funded && reject_unfunded),
                "{} builds {} at {d} {a}, seat race {seat_race}, site {:?}", bd.odf, what.odf, ghost.status,
            );
        }
    }
    assert!(tried >= 4, "only {tried} clear sites tried");
}

/// With an install variable (docs/GATED_TESTS.md; `STA64_TEST_MAP` picks the map): on a real skirmish map the
/// player's freighter mines and unloads each resource kind it can handle. An incompatible
/// resource gives no context Mine order, and a direct Mine order is refused.
#[test]
fn install_skirmish_freighter_mines_a_moon() {
    use sta_sim::command::{Command, CommandKind, Edit, Order};
    use sta_sim::view::Relation;
    let Some(found) = sta_testkit::install_with_mod(sta_testkit::Kind::Any) else { return };
    let root = found.root_string();
    let m = found.mod_string();
    let vfs = sta_vfs::Vfs::mount_install(std::path::Path::new(&root), Some(m.as_str()).filter(|m| !m.is_empty())).unwrap();
    let (index, _) = sta_content::OdfIndex::build(&vfs);
    let (db, _) = ContentDb::load(&vfs, &index).unwrap();
    let (races, _) = Races::load(&vfs, &index);
    let db = Arc::new(db);
    let Some(map_name) = skirmish_map(&vfs, &db, &index) else { return };
    let bzn = sta_bzn::parse(&vfs.read(&format!("bzn/{map_name}.bzn")).expect("map exists").unwrap()).unwrap();
    let cfg = SkirmishCfg { seat: 0, opponent: Opponent::Skirmish, race: Some("federation".into()), opponent_race: None };
    let centre = [bzn.min_extent[0] + bzn.size[0] * 0.5, bzn.min_extent[2] + bzn.size[2] * 0.5];
    let mut tried: Vec<String> = Vec::new();
    let mut failed: Vec<String> = Vec::new();
    // One trial per resource definition the map places (a moon of each kind).
    for nth in 0.. {
        let side = crate::map::build_sim(&bzn, &map_name, &db, &index, &vfs, Some(0), Some((&cfg, &races)));
        side.skirmish.expect("a skirmish").unwrap_or_else(|e| panic!("{e}"));
        let side_map = side.setup.map.clone();
        let mut sim = side.sim;
        let moons: Vec<_> = sta_sim::WorldSource::view(&sim)
            .units
            .iter()
            .filter_map(|u| {
                let def = db.unit(u.def).filter(|d| sta_sim::world::EntityKind::mineable_def(d))?;
                def.resource?;
                Some((def.odf.clone(), u.id, u.pos, sta_content::resources::node_slots(def), def.radius))
            })
            .collect();
        let mut kinds: Vec<&String> = Vec::new();
        for (odf, ..) in &moons {
            if !kinds.contains(&odf) {
                kinds.push(odf);
            }
        }
        let Some(kind) = kinds.get(nth).map(|k| (*k).clone()) else { break };
        let (_, moon_id, moon_pos, offered, moon_radius) = moons.iter().find(|m| m.0 == kind).cloned().unwrap();
        // Prefer a mobile, crewed miner from the selected side. Mods can rename
        // the freighter and can split the resources between different classes.
        let miner = db.units().filter(|d| d.mines() && d.crew > sta_sim::Fixed::ZERO && d.movement.max_speed > sta_sim::Fixed::ZERO)
            .min_by_key(|d| {
                let supports = offered.iter().enumerate().any(|(s, &yes)| yes && d.can_mine_resource(s));
                (!cfg.race.as_ref().is_some_and(|race| d.race.eq_ignore_ascii_case(race)), !supports, d.key)
            }).expect("a crewed mining ship");
        let key = miner.key;
        // The resource it takes there: the first one the moon gives that it can carry.
        let carried = (0..sta_content::resources::SLOTS).find(|&s| offered[s] && miner.can_mine_resource(s));
        let supported = carried.is_some();
        let resource = carried.unwrap_or_else(|| offered.iter().position(|&o| o).unwrap_or(0));
        let (dx, dz) = (centre[0] - moon_pos.x.to_f32(), centre[1] - moon_pos.z.to_f32());
        let len = (dx * dx + dz * dz).sqrt().max(1.0);
        let at = sta_sim::Vec3::from_f32([moon_pos.x.to_f32() + dx / len * 250.0, moon_pos.y.to_f32(), moon_pos.z.to_f32() + dz / len * 250.0]);
        let heading = (sta_sim::Fixed::ZERO, sta_sim::Fixed::ONE);
        let fid = sim.spawn_def(key, PlayerId(0), at, heading).expect("spawned");
        // Stock A2 starbases unload latinum. Other resources need a transfer station
        // that supplies their authored rate. Give this mining fixture a nearby berth.
        if supported {
            let takes_cargo = |def: &sta_content::UnitDef| {
                def.receives_freight_in(db.profile()) && def.freight_transfer
                    .is_none_or(|rates| rates[resource] > sta_sim::Fixed::ZERO)
            };
            let berth = db.units().filter(|d| takes_cargo(d) && !sta_sim::world::EntityKind::orderable_def(d))
                .min_by_key(|d| (!d.race.eq_ignore_ascii_case(&miner.race), d.radius))
                .unwrap_or_else(|| panic!("no transfer station for {kind} resource {resource}"));
            let gap = (moon_radius + berth.radius).to_f32() + 480.0;
            let dock_pos = sta_sim::Vec3::from_f32([
                moon_pos.x.to_f32() + dx / len * gap,
                moon_pos.y.to_f32(),
                moon_pos.z.to_f32() + dz / len * gap,
            ]);
            sim.spawn_def(berth.key, PlayerId(0), dock_pos, heading).expect("transfer station");
        }
        // A nearby enemy base can destroy the freighter or its transfer station.
        // Keep the mounted map and check delivery independently of combat.
        let truce = [(0, 1), (1, 0)].map(|(from, to)| Command {
            player: PlayerId::BENCH,
            seq: u32::from(from),
            kind: CommandKind::Edit(Edit::SetRelation { from: PlayerId(from), to: PlayerId(to), relation: Relation::Neutral }),
        });
        sim.step(&truce);
        let mut link = SimLink::new(Box::new(sim), Box::new(LocalRouter::new()), PlayerId(0));
        link.tick().unwrap();
        let view = link.curr().clone();
        let freighter = view.unit(fid).expect("the freighter");
        let moon = view.unit(moon_id).expect("the moon");
        assert_eq!(moon.owner, sta_sim::world::NEUTRAL);
        // The right-click on the moon: a Mine order, which the sim accepts.
        let order = crate::input::context::context_order(Some(&*db), &view, PlayerId(0), &[freighter.id], moon.id);
        if !supported {
            assert!(order.is_none(), "a freighter cannot mine {kind} by right-clicking");
            link.submit(CommandKind::Order(Order::Mine { units: vec![fid], node: moon_id }));
            let mut rejected = false;
            for _ in 0..600 {
                for event in link.tick().unwrap() {
                    rejected |= matches!(event, SimEvent::Rejected { player, .. } if player == PlayerId(0));
                    assert!(!matches!(event, SimEvent::MinerPhase { id, .. } if id == fid), "{kind} began mining");
                }
            }
            assert!(rejected, "direct Mine on {kind} was accepted");
            let cargo = link.cargo().iter().find(|row| row.entity == fid).expect("freighter cargo");
            assert_eq!(cargo.amount, sta_sim::Fixed::ZERO, "{kind} entered the cargo hold");
            println!("{kind}: slot {resource} refused as authored");
            continue;
        }
        let order = order.unwrap_or_else(|| panic!("a freighter right-clicked on {kind} mines it"));
        assert!(matches!(&order, Order::Mine { node, .. } if *node == moon.id));
        link.submit(CommandKind::Order(order));
        let (mut rejected, mut delivered) = (false, false);
        for _ in 0..30_000 {
            for e in link.tick().unwrap() {
                rejected |= matches!(e, SimEvent::Rejected { .. });
                delivered |= matches!(e, SimEvent::Delivered { player, resource: slot, .. } if player == PlayerId(0) && usize::from(slot) == resource);
            }
            if delivered {
                break;
            }
        }
        let f = link.curr().unit(freighter.id).map(|u| u.pos);
        let inside: Vec<String> = side_map.regions.iter().filter_map(|r| match r.shape {
            sta_content::RegionShape::Sphere { centre, radius } => {
                let d = |p: sta_sim::Vec3| { let (x, z) = ((p.x - centre.x).to_f32(), (p.z - centre.z).to_f32()); (x * x + z * z).sqrt() };
                (d(moon_pos) < radius.to_f32() || f.is_some_and(|f| d(f) < radius.to_f32())).then(|| format!("{:?} {} moon_in {} fr_in {}", r.kind, r.odf, d(moon_pos) < radius.to_f32(), f.is_some_and(|f| d(f) < radius.to_f32())))
            }
            _ => None,
        }).collect();
        println!("{kind}: moon {moon_id:?} at {:?} start {at:?} end {f:?} rejected {rejected} delivered {delivered} regions {inside:?}", moon_pos);
        tried.push(kind.clone());
        if rejected || !delivered {
            failed.push(kind);
        }
    }
    assert!(!tried.is_empty(), "the map places a resource the freighter can mine");
    assert!(failed.is_empty(), "no mining of {failed:?} (tried {tried:?})");
}

/// With an install variable (docs/GATED_TESTS.md; `STA64_TEST_MAP` picks the map): which unit the real picking
/// (`unit_under`) returns for rays aimed at the centre of each resource moon of a real map, with
/// the pickable set the map view gives (a click radius from the model's bounds for mobile,
/// player-owned and resource units; hidden `hidden = 1` units are not drawn). Strategic icons are
/// not modelled. Prints one line per moon.
#[test]
fn install_map_picks_resource_moons() {
    use bevy::ecs::system::RunSystemOnce;
    use bevy::prelude::*;
    let Some(found) = sta_testkit::install_with_mod(sta_testkit::Kind::Any) else { return };
    let root = found.root_string();
    let m = found.mod_string();
    let vfs = sta_vfs::Vfs::mount_install(std::path::Path::new(&root), Some(m.as_str()).filter(|m| !m.is_empty())).unwrap();
    let (index, _) = sta_content::OdfIndex::build(&vfs);
    let (db, _) = ContentDb::load(&vfs, &index).unwrap();
    let (races, _) = Races::load(&vfs, &index);
    let db = Arc::new(db);
    let Some(map_name) = skirmish_map(&vfs, &db, &index) else { return };
    let bzn = sta_bzn::parse(&vfs.read(&format!("bzn/{map_name}.bzn")).expect("map exists").unwrap()).unwrap();
    let cfg = SkirmishCfg { seat: 0, opponent: Opponent::Skirmish, race: Some("federation".into()), opponent_race: None };
    let side = crate::map::build_sim(&bzn, &map_name, &db, &index, &vfs, Some(0), Some((&cfg, &races)));
    side.skirmish.expect("a skirmish").unwrap_or_else(|e| panic!("{e}"));
    let view = sta_sim::WorldSource::view(&side.sim);
    let mut app = App::new();
    let mut names = std::collections::HashMap::new();
    let mut pickable = 0;
    for u in &view.units {
        let Some(def) = db.unit(u.def) else { continue };
        names.insert(u.id, format!("{}@{}", def.odf, u.owner.0));
        if def.raw.i64("hidden").unwrap_or(0) != 0 {
            continue;
        }
        let owned = u.owner != sta_sim::world::NEUTRAL;
        if !(def.movement.max_speed > sta_sim::Fixed::ZERO || owned || def.resource.is_some()) {
            continue;
        }
        let Some((path, fmt)) = sta_assets::find_model(&vfs, def.model.to_ascii_lowercase().trim_end_matches(".sod")) else { continue };
        let Ok(model) = sta_assets::load_model(&vfs, &path, fmt) else { continue };
        let scale = def.raw.f32("ScaleSOD").filter(|s| *s > 0.0).unwrap_or(1.0);
        let radius = model.bounds().map(|(lo, hi)| (Vec3::from(hi) - Vec3::from(lo)).length() * 0.5).unwrap_or(20.0) * scale;
        let p = crate::render::units::to_bevy(u.pos.to_f32());
        app.world_mut().spawn((crate::sim_link::SimEntity(u.id), crate::render::units::SelectRadius(radius.max(5.0)), GlobalTransform::from(Transform::from_translation(p))));
        pickable += 1;
    }
    println!("pickable entities: {pickable}");
    let mut bad = 0;
    for u in &view.units {
        let Some(def) = db.unit(u.def).filter(|d| d.resource.is_some()) else { continue };
        let centre = crate::render::units::to_bevy(u.pos.to_f32());
        let mut hits: std::collections::BTreeMap<String, usize> = Default::default();
        let mut steep_own = 0;
        for az in [0.0f32, 90.0, 180.0, 270.0] {
            for pitch in [35.0f32, 55.0, 75.0, 89.0] {
                let (a, p) = (az.to_radians(), pitch.to_radians());
                let dir = Vec3::new(a.cos() * p.cos(), -p.sin(), a.sin() * p.cos());
                let ray = Ray3d::new(centre - dir * 4000.0, Dir3::new(dir).unwrap());
                let hit = app.world_mut().run_system_once(move |units: crate::input::select::Targetable| crate::input::select::unit_under(Vec2::ZERO, ray, &units)).unwrap();
                let name = hit.map(|id| names.get(&id).cloned().unwrap_or_default()).unwrap_or_else(|| "nothing".into());
                steep_own += usize::from(pitch >= 75.0 && hit == Some(u.id));
                *hits.entry(name).or_default() += 1;
            }
        }
        let own = hits.get(&format!("{}@{}", def.odf, u.owner.0)).copied().unwrap_or(0);
        println!("(steep poses picking the moon: {steep_own} of 8)");
        bad += usize::from(steep_own < 8);
        let _ = own;
        println!("{:?} {}: {hits:?}", u.id, def.odf);
    }
    println!("moons not always picked: {bad}");
    assert_eq!(bad, 0, "a steep ray at a moon's centre picks the moon");
}

/// With an install variable (docs/GATED_TESTS.md; `STA64_TEST_MAP` picks the map): what the real picking returns
/// across the visible disc of each resource moon when the owned units next to it are drawn as
/// strategic icons (a unit whose model is under `SYMBOL_ENTER_PX` pixels tall), at 3440x1440 and
/// 1920x1080 with the camera 60 degrees down, aimed at the moon, at a few distances. The units are
/// those seat 0 sees at the start (`visible_to`); an icon is a silhouette (`silhouette_size`) at
/// the model's centre. Prints one line per moon, resolution and distance: the share of the disc
/// that picks something else and what. A research probe: it prints and asserts nothing.
#[test]
fn install_map_icons_over_resource_moons() {
    use bevy::ecs::system::RunSystemOnce;
    use bevy::prelude::*;
    use crate::render::strategic::{Strategic, centre_for_bounds, shape_for, silhouette_size, SYMBOL_ENTER_PX};
    let Some(found) = sta_testkit::install_with_mod(sta_testkit::Kind::Any) else { return };
    let root = found.root_string();
    let m = found.mod_string();
    let vfs = sta_vfs::Vfs::mount_install(std::path::Path::new(&root), Some(m.as_str()).filter(|m| !m.is_empty())).unwrap();
    let (index, _) = sta_content::OdfIndex::build(&vfs);
    let (db, _) = ContentDb::load(&vfs, &index).unwrap();
    let (races, _) = Races::load(&vfs, &index);
    let db = Arc::new(db);
    let Some(map_name) = skirmish_map(&vfs, &db, &index) else { return };
    let bzn = sta_bzn::parse(&vfs.read(&format!("bzn/{map_name}.bzn")).expect("map exists").unwrap()).unwrap();
    let cfg = SkirmishCfg { seat: 0, opponent: Opponent::Skirmish, race: Some("federation".into()), opponent_race: None };
    let side = crate::map::build_sim(&bzn, &map_name, &db, &index, &vfs, Some(0), Some((&cfg, &races)));
    side.skirmish.expect("a skirmish").unwrap_or_else(|e| panic!("{e}"));
    let view = sta_sim::WorldSource::view(&side.sim);
    let seen: std::collections::BTreeSet<_> = view.visible_to(PlayerId(0)).iter().map(|u| u.id).collect();
    struct P { id: sta_sim::EntityId, name: String, pos: Vec3, radius: f32, centre: Vec3, owned: bool, class: String, mobile: bool }
    let mut all: Vec<P> = Vec::new();
    for u in &view.units {
        let Some(def) = db.unit(u.def) else { continue };
        if def.raw.i64("hidden").unwrap_or(0) != 0 {
            continue;
        }
        let owned = u.owner != sta_sim::world::NEUTRAL;
        let mobile = def.movement.max_speed > sta_sim::Fixed::ZERO;
        if !(mobile || owned || def.resource.is_some()) {
            continue;
        }
        let Some((path, fmt)) = sta_assets::find_model(&vfs, def.model.to_ascii_lowercase().trim_end_matches(".sod")) else { continue };
        let Ok(model) = sta_assets::load_model(&vfs, &path, fmt) else { continue };
        let scale = def.raw.f32("ScaleSOD").filter(|s| *s > 0.0).unwrap_or(1.0);
        let b = model.bounds();
        let radius = (b.map(|(lo, hi)| (Vec3::from(hi) - Vec3::from(lo)).length() * 0.5).unwrap_or(20.0) * scale).max(5.0);
        let centre = b.map(|(lo, hi)| centre_for_bounds(lo, hi, scale)).unwrap_or_default();
        all.push(P { id: u.id, name: format!("{}@{}", def.odf, u.owner.0), pos: crate::render::units::to_bevy(u.pos.to_f32()), radius, centre, owned, class: def.class.0.clone(), mobile });
    }
    let moons: Vec<&P> = all.iter().filter(|p| !p.owned && db.unit(view.unit(p.id).unwrap().def).is_some_and(|d| d.resource.is_some())).collect();
    for moon in &moons {
        println!("MOON {:?} {} radius {:.0} visible_to_seat0 {}", moon.id, moon.name, moon.radius, seen.contains(&moon.id));
    }
    let fov = std::f32::consts::FRAC_PI_4;
    for (w, h) in [(3440.0f32, 1440.0f32), (1920.0, 1080.0)] {
        let focal = h * 0.5 / (fov * 0.5).tan();
        for dist in [2500.0f32, 5000.0, 9000.0] {
            for moon in &moons {
                let target = moon.pos;
                let pitch = 60f32.to_radians();
                let eye = target + Vec3::new(0.0, pitch.sin(), pitch.cos()) * dist;
                let cam = Transform::from_translation(eye).looking_at(target, Vec3::Y);
                let (rot, inv) = (cam.rotation, cam.rotation.inverse());
                let project = |p: Vec3| -> Option<(Vec2, f32)> {
                    let c = inv * (p - eye);
                    let depth = -c.z;
                    (depth > 1.0).then(|| (Vec2::new(w * 0.5 + c.x / depth * focal, h * 0.5 - c.y / depth * focal), depth))
                };
                let mut app = App::new();
                for p in all.iter().filter(|p| p.owned || seen.contains(&p.id)) {
                    let gt = GlobalTransform::from(Transform::from_translation(p.pos));
                    let mut e = app.world_mut().spawn((crate::sim_link::SimEntity(p.id), crate::render::units::SelectRadius(p.radius), gt));
                    if p.owned && !matches!(p.class.as_str(), "background_obj" | "latinum" | "asteroidfield" | "nebula_obj" | "planet" | "wormhole_obj") {
                        let mut s = Strategic::new(shape_for(&p.class, p.mobile), Color::WHITE, p.radius).with_centre(p.centre);
                        s.size_px = silhouette_size(p.radius);
                        let centre = p.pos + p.centre;
                        if let Some((px, depth)) = project(centre) {
                            let projected = p.radius * focal / depth;
                            if projected <= SYMBOL_ENTER_PX && px.x >= 0.0 && px.x <= w && px.y >= 0.0 && px.y <= h {
                                s.symbol = true;
                                s.shown = 1.0;
                                s.screen = px;
                            }
                        }
                        e.insert(s);
                    }
                }
                let Some((c_px, depth)) = project(moon.pos) else { continue };
                let r_px = moon.radius * focal / depth;
                let mut pts = vec![c_px];
                for f in [0.25f32, 0.5, 0.75, 0.95] {
                    for k in 0..8 {
                        let a = k as f32 * std::f32::consts::FRAC_PI_4;
                        pts.push(c_px + Vec2::new(a.cos(), a.sin()) * r_px * f);
                    }
                }
                let mut other: std::collections::BTreeMap<String, usize> = Default::default();
                let mut centre_hit = String::new();
                for (i, px) in pts.iter().enumerate() {
                    let v = Vec3::new((px.x - w * 0.5) / focal, -(px.y - h * 0.5) / focal, -1.0);
                    let ray = Ray3d::new(eye, Dir3::new(rot * v).unwrap());
                    let cursor = *px;
                    let hit = app.world_mut().run_system_once(move |units: crate::input::select::Targetable| crate::input::select::unit_under(cursor, ray, &units)).unwrap();
                    let name = hit.and_then(|id| all.iter().find(|p| p.id == id)).map_or("nothing".to_owned(), |p| p.name.clone());
                    if i == 0 {
                        centre_hit = name.clone();
                    }
                    if hit != Some(moon.id) {
                        *other.entry(name).or_default() += 1;
                    }
                }
                let stolen: usize = other.values().sum();
                println!("PICK {w}x{h} dist {dist} {:?} {} disc {:.0}px: {:.0}% not the moon (centre {centre_hit}) {other:?}", moon.id, moon.name, r_px, 100.0 * stolen as f32 / pts.len() as f32);
            }
        }
    }
}

/// With an install variable (docs/GATED_TESTS.md; `STA64_TEST_MAP` picks the map): the miners a skirmish seat
/// owns at the start (a map's preplaced ones) are right-clicked onto each resource moon the seat
/// sees at the start. Prints the order `context_order` gives, whether the sim accepted it and
/// whether the miner delivered; also what a group of a miner and a non-miner gets.
#[test]
fn install_preplaced_miners_mine_the_moons_the_seat_sees() {
    use sta_sim::command::CommandKind;
    let Some(found) = sta_testkit::install_with_mod(sta_testkit::Kind::Any) else { return };
    let root = found.root_string();
    let m = found.mod_string();
    let vfs = sta_vfs::Vfs::mount_install(std::path::Path::new(&root), Some(m.as_str()).filter(|m| !m.is_empty())).unwrap();
    let (index, _) = sta_content::OdfIndex::build(&vfs);
    let (db, _) = ContentDb::load(&vfs, &index).unwrap();
    let (races, _) = Races::load(&vfs, &index);
    let db = Arc::new(db);
    let Some(map_name) = skirmish_map(&vfs, &db, &index) else { return };
    let bzn = sta_bzn::parse(&vfs.read(&format!("bzn/{map_name}.bzn")).expect("map exists").unwrap()).unwrap();
    let cfg = SkirmishCfg { seat: 0, opponent: Opponent::Skirmish, race: Some("federation".into()), opponent_race: None };
    let build = || {
        let side = crate::map::build_sim(&bzn, &map_name, &db, &index, &vfs, Some(0), Some((&cfg, &races)));
        side.skirmish.expect("a skirmish").unwrap_or_else(|e| panic!("{e}"));
        side.sim
    };
    let first = build();
    let view = sta_sim::WorldSource::view(&first);
    let moons: Vec<_> = view.visible_to(PlayerId(0)).iter().filter(|u| db.unit(u.def).is_some_and(|d| d.resource.is_some())).map(|u| (u.id, db.unit(u.def).unwrap().odf.clone())).collect();
    let miners: Vec<_> = view.units.iter().filter(|u| u.owner == PlayerId(0) && db.unit(u.def).is_some_and(|d| d.mines())).map(|u| (u.id, db.unit(u.def).unwrap().odf.clone(), u.pos)).collect();
    let other = view.units.iter().find(|u| u.owner == PlayerId(0) && db.unit(u.def).is_some_and(|d| !d.mines() && d.movement.max_speed > sta_sim::Fixed::ZERO)).map(|u| u.id);
    println!("seat 0 sees {} moons, owns {} miners; non-miner mobile unit {other:?}", moons.len(), miners.len());
    drop(first);
    for (moon, moon_odf) in &moons {
        for (miner, miner_odf, _) in miners.iter().take(3) {
            let mut link = SimLink::new(Box::new(build()), Box::new(LocalRouter::new()), PlayerId(0));
            link.tick().unwrap();
            let view = link.curr().clone();
            let order = crate::input::context::context_order(Some(&*db), &view, PlayerId(0), &[*miner], *moon);
            let mixed = other.and_then(|o| crate::input::context::context_order(Some(&*db), &view, PlayerId(0), &[*miner, o], *moon));
            let (mut rejected, mut delivered) = (false, false);
            if let Some(order) = order.clone() {
                link.submit(CommandKind::Order(order));
                for _ in 0..30_000 {
                    for e in link.tick().unwrap() {
                        rejected |= matches!(e, SimEvent::Rejected { .. });
                        delivered |= matches!(e, SimEvent::Delivered { player, .. } if player == PlayerId(0));
                    }
                    if delivered {
                        break;
                    }
                }
            }
            let alive = link.curr().unit(*miner).is_some();
            println!("MINE {miner_odf} {miner:?} -> {moon_odf} {moon:?}: order {} mixed {} rejected {rejected} delivered {delivered} alive {alive}", order.is_some(), mixed.map_or("move".to_owned(), |o| format!("{o:?}").chars().take(40).collect()));
        }
    }
}

/// With an install variable (docs/GATED_TESTS.md; `STA64_TEST_MAP` picks the map): every resource object of a real
/// map (moons, latinum nebulae, producer planets) has the pick body the map view gives it and is
/// picked by a top-down ray through its centre and through a point inside its edge.
#[test]
fn install_map_resource_objects_are_pickable_top_down() {
    use bevy::ecs::system::RunSystemOnce;
    use bevy::prelude::*;
    let Some(found) = sta_testkit::install_with_mod(sta_testkit::Kind::Any) else { return };
    let root = found.root_string();
    let m = found.mod_string();
    let vfs = sta_vfs::Vfs::mount_install(std::path::Path::new(&root), Some(m.as_str()).filter(|m| !m.is_empty())).unwrap();
    let (index, _) = sta_content::OdfIndex::build(&vfs);
    let (db, _) = ContentDb::load(&vfs, &index).unwrap();
    let (races, _) = Races::load(&vfs, &index);
    let db = Arc::new(db);
    let Some(map_name) = skirmish_map(&vfs, &db, &index) else { return };
    let bzn = sta_bzn::parse(&vfs.read(&format!("bzn/{map_name}.bzn")).expect("map exists").unwrap()).unwrap();
    let cfg = SkirmishCfg { seat: 0, opponent: Opponent::Skirmish, race: Some("federation".into()), opponent_race: None };
    let side = crate::map::build_sim(&bzn, &map_name, &db, &index, &vfs, Some(0), Some((&cfg, &races)));
    let view = sta_sim::WorldSource::view(&side.sim);
    let mut app = App::new();
    let mut nodes = Vec::new();
    for u in &view.units {
        let Some(def) = db.unit(u.def).filter(|d| d.resource.is_some()) else { continue };
        let r = crate::shared::map_objects::ghost_pick_radius(def).unwrap_or_else(|| panic!("{} has no pick body", def.odf));
        let p = crate::render::units::to_bevy(u.pos.to_f32());
        app.world_mut().spawn((crate::sim_link::SimEntity(u.id), crate::render::units::SelectRadius(r), GlobalTransform::from(Transform::from_translation(p))));
        nodes.push((u.id, def.odf.clone(), p, r));
    }
    assert!(!nodes.is_empty(), "the map has resource objects");
    for &(id, ref odf, p, r) in &nodes {
        for off in [Vec3::ZERO, Vec3::X * r * 0.5] {
            let ray = Ray3d::new(p + off + Vec3::Y * 3000.0, Dir3::NEG_Y);
            let shared_ray = nodes.iter().any(|&(other, _, centre, radius)| {
                let delta = centre - ray.origin;
                other != id && delta.y <= 0.0 && delta.x.hypot(delta.z) <= radius
            });
            let hit = app.world_mut().run_system_once(move |units: crate::input::select::Targetable| crate::input::select::unit_under(Vec2::ZERO, ray, &units)).unwrap();
            // A neighbouring node may share the ray; the one picked is a resource object.
            assert!(hit.is_some(), "{odf} {id:?}: a top-down ray at offset {off:?} (radius {r}) picks nothing");
            if !shared_ray {
                assert_eq!(hit, Some(id), "{odf}: an unobstructed ray picks the node itself");
            }
        }
    }
}

/// The template, controller and tractor must work together in the actual mount.
/// Use a crewed ship selected by capability. On Armada I carry one neutral
/// map placement into the test arena when the selected map supplies one.
#[test]
fn install_salvage_of_a_derelict() {
    use sta_content::def::FerengiRole;
    use sta_sim::command::{Command, CommandKind, Edit};
    use sta_sim::{Fixed, Vec3};
    let Some(found) = sta_testkit::install_with_mod(sta_testkit::Kind::Any) else { return };
    let root = found.root_string();
    let m = found.mod_string();
    let vfs = sta_vfs::Vfs::mount_install(std::path::Path::new(&root), Some(m.as_str()).filter(|m| !m.is_empty())).unwrap();
    let (index, _) = sta_content::OdfIndex::build(&vfs);
    let (db, _) = ContentDb::load(&vfs, &index).unwrap();
    let (mut game, _) = setup(Opponent::Skirmish);
    let mut map = sta_content::MapDef::empty();
    map.bounds = (Vec3::from_f32([-1100., -250., -1100.]), Vec3::from_f32([1100., 250., 1100.]));
    let classic = db.profile() == sta_content::Profile::Sta1Classic;
    if classic && let Some(name) = sta_testkit::a_map(&vfs) {
        let raw = vfs.read(&format!("bzn/{name}.bzn")).unwrap().unwrap();
        let bzn = sta_bzn::parse(&raw).unwrap();
        let (source, _) = sta_content::MapDef::from_bzn_in(&bzn, &db, &vfs, &index);
        let scavenger = |odf: &str| db.key(odf).and_then(|k| db.unit(k))
            .is_some_and(|d| d.ferengi_role == Some(FerengiRole::Scavenger));
        let authored = bzn.objects.iter().filter(|o| o.team == 0 && scavenger(&o.odf)).count();
        let mut placements = source.objects.into_iter().filter(|o| o.owner.is_none() && scavenger(&o.odf));
        assert_eq!(placements.clone().count(), authored);
        eprintln!("Neutral salvage placements in {name}: {authored}");
        if let Some(mut actor) = placements.next() {
            actor.pos = Vec3::from_f32([550., 0., 0.]);
            map.objects.push(actor);
        }
    }
    let placed = !map.objects.is_empty();
    game.map = Arc::new(map);
    game.content = Arc::new(db);
    game.players.truncate(1);
    game.players[0].control = Control::Idle;
    let db = &game.content;
    let mut sim = sta_sim::Sim::from_setup(&game);
    let role = |key| db.unit(key).is_some_and(|d| d.ferengi_role == Some(FerengiRole::Scavenger));
    let def = db.units().find(|d| d.mines() && d.crew > Fixed::ZERO && d.movement.max_speed > Fixed::ZERO).expect("crewed freighter");
    let at = Vec3::ZERO;
    let id = sim.spawn_def(def.key, PlayerId(0), at, (Fixed::ZERO, Fixed::ONE)).unwrap();
    sim.step(&[Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(Edit::UnitCrew(id, Fixed::ZERO)) }]);
    let spawned = sim.view().units.iter().any(|u| role(u.def));
    let configured = db.units().any(|d| role(d.key));
    eprintln!("salvage profile {:?}, scavenger role {configured}, spawned {spawned}", db.profile());
    if !(placed || db.profile().is_armada2() && configured) {
        assert!(!spawned);
        return;
    }
    assert!(spawned);
    assert_eq!(sim.is_derelict(id), Some(true));
    let mut moved = false;
    for _ in 0..3600 {
        sim.step(&[]);
        let Some(unit) = sim.view().unit(id).cloned() else { assert!(moved); return };
        moved |= unit.pos != at;
    }
    panic!("salvage did not finish, moved={moved}");
}
