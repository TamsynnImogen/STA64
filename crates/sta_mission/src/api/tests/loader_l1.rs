//! Roots loader rules on the Lua side (#2028 batch L1): each follows MMM's loader
//! (`mmm_loader.dll`, read from its source; the engine parts from the executable, static).
//! Made-up names and values throughout.

use super::*;
use sta_content::{ContentDb, MapDef, Profile, UnitDef};

/// A runtime over `units` (ODF name, class label) on `profile`, each entry spawned for seat 0,
/// with `script` loaded. Returns the runtime, the sim and the spawned ids in order.
fn world(profile: Profile, units: &[(&str, &str)], script: &str, edit: impl Fn(&mut UnitDef)) -> (MissionRuntime, Sim, Vec<EntityId>) {
    let mut b = ContentDb::builder().profile(profile);
    for (i, (name, class)) in units.iter().enumerate() {
        if units[..i].iter().any(|(n, _)| n == name) {
            continue;
        }
        let mut d = UnitDef::new(name, class);
        d.hull = Fixed::from_int(100);
        edit(&mut d);
        b = b.unit(d);
    }
    let db = Arc::new(b.build().unwrap());
    let seat = |n| PlayerSetup { id: PlayerId(n), team: TeamId(n), race: "fx".into(), control: Control::Idle };
    let setup = GameSetup { seed: 3, map: Arc::new(MapDef::empty()), content: db.clone(), players: vec![seat(0)], options: GameOptions::default() };
    let mut sim = Sim::from_setup(&setup);
    let ids = units
        .iter()
        .enumerate()
        .map(|(i, (name, _))| {
            let at = Vec3::from_f32([i as f32 * 500.0, 0.0, 0.0]);
            sim.spawn_def(db.key(name).unwrap(), PlayerId(0), at, (Fixed::ONE, Fixed::ZERO)).unwrap()
        })
        .collect();
    let cfg = MissionConfig { content: Some(db), view: Some((*sim.view()).clone()), ..MissionConfig::default() };
    let rt = MissionRuntime::from_source_with("missions/T.lua", script, 1, cfg);
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    (rt, sim, ids)
}

/// One controller tick on `view` at `tick` with `events`.
fn think(rt: &mut MissionRuntime, view: &WorldView, tick: u64, events: &[SimEvent]) {
    let mut view = view.clone();
    view.tick = tick;
    rt.think(&view, events, &mut Vec::new());
}

#[test]
fn find_with_a_number_returns_at_most_that_many_and_stops_filtering() {
    let g = game(
        r#"
        CALLS = 0
        local f = EntityFinder(function(e) CALLS = CALLS + 1; return e.player.number == 1 end)
        local found = f:find(1)
        N, ID = #found, found[1].id
        ALL = #f:find(0)
        "#,
    );
    assert_eq!((g.global::<i64>("N"), g.global::<u32>("ID")), (1, FOE.0), "a number is a cap, not a player filter");
    // Ids 1..5: the filter ran up to the first seat-1 unit (id 4), then over all five for `find(0)`.
    assert_eq!(g.global::<i64>("CALLS"), 4 + 5);
    assert_eq!(g.global::<i64>("ALL"), 2, "a cap below one returns every match");
}

#[test]
fn condition_monitors_pass_their_receivers_and_follow_the_loader() {
    let mut rt = MissionRuntime::from_source(
        "missions/T.lua",
        r#"
        R = { tag = 'r' }; STOPS = 0; SECOND = false
        M = Monitor('twin', false, R, function(t, m, arg) COND = t.tag .. arg; return true end, 'x')
        M2 = Monitor('twin', false, nil, function(m, arg) return false end, nil)
        M:hook('h', MonitorHook.Type.OnTrue, R, function(t, m, h) HOOK = t.tag .. h.id end, nil)
        M:hook('h', MonitorHook.Type.OnTrue, nil, function() SECOND = true end, nil)
        M:hook('s', MonitorHook.Type.OnStop, nil, function(m, h) STOPS = STOPS + 1 end, nil)
        "#,
        1,
    );
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    assert_eq!(rt.eval::<i64>("return #Monitor.getAll()").unwrap(), 2, "a repeated id makes another monitor");
    assert!(rt.eval::<bool>("return Monitor.find('twin') == M").unwrap(), "find answers the first");
    rt.step(1);
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    assert_eq!(rt.eval::<String>("return COND").unwrap(), "rx", "the condition table is passed first");
    assert_eq!(rt.eval::<String>("return HOOK").unwrap(), "rh", "the hook table is passed first");
    assert!(rt.eval::<bool>("return SECOND == false").unwrap(), "the first hook with an id stays");
    assert_eq!(rt.eval::<String>("return M.hooks.h.id .. M.hooks.s.id").unwrap(), "hs");
    let unhooked: (bool, bool, bool) = rt.eval("return M:unhook('nope'), M:unhook(M.hooks.h), M:unhook('h')").unwrap();
    assert_eq!(unhooked, (false, true, false));
    // A hook object removes its own hook only: not another monitor's hook of the same id, and
    // not a hook that replaced it under its id.
    rt.eval::<()>(
        r#"
        M2:hook('h', MonitorHook.Type.OnTrue, nil, function() end, nil)
        OTHER = M2.hooks.h
        M:hook('h', MonitorHook.Type.OnTrue, nil, function() end, nil)
        OLD = M.hooks.s
        M:unhook('s')
        M:hook('s', MonitorHook.Type.OnStop, nil, function(m, h) STOPS = STOPS + 1 end, nil)
        "#,
    )
    .unwrap();
    let by_object: (bool, bool, bool, bool) = rt.eval("return M:unhook(OTHER), M:unhook(OLD), M2.hooks.h ~= nil, M.hooks.s ~= nil").unwrap();
    assert_eq!(by_object, (false, false, true, true));
    assert!(rt.eval::<bool>("return M:unhook(M.hooks.h)").unwrap(), "its own hook object removes it");
    rt.eval::<()>("M:stop(); M:stop()").unwrap();
    assert_eq!(rt.eval::<i64>("return STOPS").unwrap(), 2, "every stop call runs the stop hooks");
    assert_eq!(rt.eval::<i64>("return #Monitor.getAll()").unwrap(), 1);
}

#[test]
fn handles_of_a_replaced_unit_follow_the_successor_on_fleet_operations_profiles() {
    for (profile, follows) in [(Profile::Fo4, true), (Profile::Fo3, true), (Profile::Sta2Classic, false)] {
        let script = "A = EntityFinder():find({ odf = 'l_old' })[1]; B = EntityFinder():find({ odf = 'l_old' })[1]";
        let (mut rt, sim, ids) = world(profile, &[("l_old", "craft"), ("l_new", "craft")], script, |_| {});
        let (old, new) = (ids[0], ids[1]);
        let mut view = (*sim.view()).clone();
        view.units.retain(|u| u.id != old);
        think(&mut rt, &view, 1, &[SimEvent::Replaced { old, new, select: false }]);
        let read: (u32, u32, bool) = rt.eval("return A.id, B.id, A.valid").unwrap();
        let want = if follows { new } else { old };
        assert_eq!((read.0, read.1, read.2), (want.0, want.0, follows), "{profile:?}");
        assert!(rt.errors().is_empty(), "{:?}", rt.errors());
        // A handle made later for the old unit names it, not its successor, and the handles
        // made before keep following.
        think(&mut rt, &(*sim.view()).clone(), 2, &[]);
        let later: (u32, u32) = rt.eval("return EntityFinder():findOne({ odf = 'l_old' }).id, A.id").unwrap();
        assert_eq!(later, (old.0, want.0), "{profile:?}");
    }
}

#[test]
fn the_handle_of_a_spawn_follows_its_units_successor_too() {
    for (profile, follows) in [(Profile::Fo4, true), (Profile::Sta2Classic, false)] {
        let script = "A = Entity.add('l_old', 0, Vector(0, 0, 900))";
        let (mut rt, mut sim, ids) = world(profile, &[("l_new", "craft"), ("l_old", "craft")], script, |_| {});
        let out = sim.step(&rt.take_commands());
        rt.think(&out.view, &out.events, &mut Vec::new());
        let old = EntityId(rt.eval::<u32>("return A.id").unwrap());
        let new = ids[0];
        assert!(old != new && old != ids[1], "{profile:?}: the script's own unit");
        let mut view = (*out.view).clone();
        view.units.retain(|u| u.id != old);
        think(&mut rt, &view, out.view.tick + 1, &[SimEvent::Replaced { old, new, select: false }]);
        assert!(rt.errors().is_empty(), "{:?}", rt.errors());
        let read: (u32, bool) = rt.eval("return A.id, A.valid").unwrap();
        let named = if follows { new } else { old };
        assert_eq!(read, (named.0, follows), "{profile:?}");
    }
}

#[test]
fn entity_hooks_read_as_a_table_by_id() {
    let g = game(
        r#"
        local hero = EntityFinder():findOne('hero')
        hero:hook('first', EntityHook.Type.OnDestroy, nil, function() end, 'a')
        hero:hook('second', EntityHook.Type.OnReplace, nil, function() end, nil)
        local h = EntityFinder():findOne('hero').hooks
        IDS = h.first.id .. h.second.id
        KINDS = h.first.hookType * 10 + h.second.hookType
        ARG = h.first.argument
        "#,
    );
    assert_eq!(g.global::<String>("IDS"), "firstsecond");
    assert_eq!(g.global::<i64>("KINDS"), 1);
    assert_eq!(g.global::<String>("ARG"), "a");
}

#[test]
fn a_craft_name_is_its_drawn_name_until_a_script_renames_it() {
    let names = |d: &mut UnitDef| {
        if d.class.0 == "craft" {
            d.stats.possible_craft_names = vec!["Made Up".into()];
        }
    };
    let script = "S = EntityFinder():find({ odf = 'l_ship' }); D = EntityFinder():find({ odf = 'l_dock' })[1]; G = EntityFinder():find({ odf = 'l_gate' })[1]";
    let units = [("l_ship", "craft"), ("l_ship", "craft"), ("l_dock", "background_obj"), ("l_gate", "wormhole_obj")];
    let (mut rt, _, _) = world(Profile::Fo4, &units, script, names);
    let read: (String, String, String) = rt.eval("return S[1].name, S[2].name, G.name").unwrap();
    // The second craft of the class takes the repeat suffix (`sta_sim::craft_names`).
    assert_eq!((read.0.as_str(), read.1.as_str()), ("Made Up", "Made Up-A"));
    assert_eq!(read.2, "", "a gate with no name a script gave it");
    assert!(rt.eval::<bool>("return EntityFinder(function(e) return e.name == 'Made Up' end):findOne() ~= nil").unwrap());
    rt.eval::<()>("S[1].name = 'Renamed'").unwrap();
    assert_eq!(rt.eval::<String>("return S[1].name").unwrap(), "Renamed");
    // Other classes have no `name`: a write stays on the handle and changes nothing.
    rt.eval::<()>("D.name = 'kept'").unwrap();
    assert_eq!(rt.eval::<String>("return D.name").unwrap(), "kept");
    assert!(rt.eval::<bool>("return EntityFinder():find({ odf = 'l_dock' })[1].name ~= 'kept'").unwrap());
    let edits: Vec<Edit> = rt.take_commands().into_iter().filter_map(|c| match c.kind {
        CommandKind::Edit(e) => Some(e),
        _ => None,
    }).collect();
    assert_eq!(edits.len(), 1, "only the craft rename is an edit: {edits:?}");
}

#[test]
fn add_weapon_asks_the_simulation_for_the_named_weapon_class() {
    for (profile, sent) in [(Profile::Fo4, 1), (Profile::Sta2Classic, 0)] {
        let gun = sta_content::WeaponDef::new("l_gun", "phaser", sta_content::WeaponKind::Beam);
        let db = Arc::new(ContentDb::builder().profile(profile).unit(UnitDef::new("l_ship", "craft")).weapon(gun).build().unwrap());
        let seat = PlayerSetup { id: PlayerId(0), team: TeamId(0), race: "fx".into(), control: Control::Idle };
        let setup = GameSetup { seed: 3, map: Arc::new(MapDef::empty()), content: db.clone(), players: vec![seat], options: GameOptions::default() };
        let mut sim = Sim::from_setup(&setup);
        let ship = sim.spawn_def(db.key("l_ship").unwrap(), PlayerId(0), Vec3::ZERO, (Fixed::ONE, Fixed::ZERO)).unwrap();
        let key = db.key("l_gun").unwrap();
        let cfg = MissionConfig { content: Some(db), view: Some((*sim.view()).clone()), ..MissionConfig::default() };
        let mut rt = MissionRuntime::from_source_with("missions/T.lua", "", 1, cfg);
        rt.eval::<()>("local e = EntityFinder():findOne('l_ship'); e:addWeapon('l_gun.odf'); e:addWeapon('l_ship')").unwrap();
        let added: Vec<_> = rt.take_commands().into_iter().map(|c| c.kind).collect();
        assert_eq!(added, vec![CommandKind::Edit(Edit::AddWeapon(ship, key)); sent], "{profile:?}");
        assert!(rt.eval::<()>("EntityFinder():findOne('l_ship'):addWeapon(5)").is_err());
        assert_eq!(rt.unsupported().iter().filter(|(call, _)| call == "Entity:addWeapon: weapon 'l_ship' not found").count(), 1, "{profile:?}: a unit is no weapon");
    }
}

#[test]
fn a_background_planet_and_a_construction_placeholder_have_their_types() {
    let script = "function T(odf, t) return EntityFinder():find({ odf = odf })[1]:isType(t) end";
    let (rt, _, _) = world(Profile::Fo4, &[("l_ball", "planet_obj"), ("l_site", "constPlaceholder"), ("l_dust", "background_obj")], script, |_| {});
    let read: Vec<bool> = rt.eval(
        "local T1 = Entity.Type; return { T('l_ball', T1.BackgroundPlanet), T('l_ball', T1.BackgroundObject), \
         T('l_ball', T1.TerrainObject), T('l_site', T1.ConstructionObject), \
         T('l_ball', T1.Planet), T('l_dust', T1.BackgroundPlanet), T('l_site', T1.TerrainObject), T('l_site', T1.Craft) }",
    ).unwrap();
    assert_eq!(read, [true, true, true, true, false, false, false, false]);
}

#[test]
fn entity_types_are_the_loader_numbers_and_follow_the_engine_classes() {
    let script = "function T(odf, t) return EntityFinder():find({ odf = odf })[1]:isType(t) end";
    let units = [("l_world", "planet"), ("l_pod", "pod"), ("l_gate", "wormhole_obj"), ("l_rock", "asteroidfield")];
    let (rt, _, _) = world(Profile::Fo4, &units, script, |_| {});
    let numbers: (i64, i64, i64, i64) = rt.eval("return Entity.Type.Entity, Entity.Type.Craft, Entity.Type.Wormhole, Entity.Type.Nebula").unwrap();
    assert_eq!(numbers, (0, 2, 30, 31));
    let read: Vec<bool> = rt.eval(
        "return { T('l_world', Entity.Type.Craft), T('l_world', Entity.Type.Producer), T('l_pod', Entity.Type.Craft), \
         T('l_gate', Entity.Type.Wormhole), T('l_gate', Entity.Type.Craft), T('l_rock', Entity.Type.TerrainObject), \
         T('l_rock', Entity.Type.Craft), T('l_gate', 'Wormhole') }",
    ).unwrap();
    assert_eq!(read, [true, true, true, true, false, true, false, true]);
    let found: i64 = rt.eval("return #EntityFinder():find({ type = Entity.Type.Craft })").unwrap();
    assert_eq!(found, 2, "the planet and the pod");
}

#[test]
fn update_time_spaces_text_input_entity_hooks_and_event_monitors() {
    let script = r#"
        Game.updateTime = 1
        LINES = {}; REPLACED = 0; GONE = 0
        TextInput:hook('t', {}, function(self, text) LINES[#LINES + 1] = text end, nil, '.')
        local a = EntityFinder():find({ odf = 'l_old' })[1]
        a:hook('r', EntityHook.Type.OnReplace, nil, function(e) REPLACED = REPLACED + 1; NEW = e.id end, nil)
        Monitor():hook(Monitor.Destroyed, EntityFinder():find({ odf = 'l_spare' })[1], function() GONE = GONE + 1 end)
    "#;
    let (mut rt, sim, ids) = world(Profile::Fo4, &[("l_old", "craft"), ("l_new", "craft"), ("l_spare", "craft")], script, |_| {});
    let (old, new, spare) = (ids[0], ids[1], ids[2]);
    let mut view = (*sim.view()).clone();
    let text = |seq, s: &str| SimEvent::MissionText { player: PlayerId(0), seq, text: s.into() };
    // A pass at 1 s (`TICK_HZ` ticks); the events of the ticks before it wait for it.
    let hz = u64::from(sta_core::TICK_HZ);
    think(&mut rt, &view, 1, &[text(1, "one")]);
    view.units.retain(|u| u.id != old && u.id != spare);
    think(&mut rt, &view, 2, &[SimEvent::Replaced { old, new, select: false }, SimEvent::Destroyed { id: spare, by: None, cause: sta_sim::event::Removal::Exploded }]);
    think(&mut rt, &view, 3, &[text(2, "two")]);
    let early: (i64, i64, i64) = rt.eval("return #LINES, REPLACED, GONE").unwrap();
    assert_eq!(early, (0, 0, 0), "nothing runs before the pass");
    think(&mut rt, &view, hz, &[]);
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    let at_pass: (String, i64, u32, i64) = rt.eval("return table.concat(LINES, ','), REPLACED, NEW, GONE").unwrap();
    assert_eq!(at_pass, ("one,two".into(), 1, new.0, 1), "the held events reach the pass");
    think(&mut rt, &view, hz + 1, &[]);
    assert_eq!(rt.eval::<(i64, i64)>("return #LINES + REPLACED, GONE").unwrap(), (3, 1), "delivered once");
}

#[test]
fn debug_command_line_is_the_same_on_every_peer_and_paths_built_from_it_resolve() {
    let roots = |folder: &str| {
        let db = ContentDb::builder().profile(Profile::Fo4).build().unwrap().with_packs(vec![folder.into(), "Data".into()]);
        MissionConfig { content: Some(Arc::new(db)), ..MissionConfig::default() }
    };
    let read = |p: &str| match p {
        "missions/T.lua" => Some(b"LINE = Debug.commandLine; include(Debug.commandLine .. 'part.lua')".to_vec()),
        "missions/part.lua" => Some(b"PART = true".to_vec()),
        _ => None,
    };
    // Two peers whose mod folders are named differently read the same line: the folder name is
    // not in the content digest.
    let lines: Vec<String> = ["MadeUpMod", "Another Name"]
        .into_iter()
        .map(|folder| {
            let rt = MissionRuntime::load_with("missions/T.lua", 1, roots(folder), read);
            assert!(rt.errors().is_empty(), "{:?}", rt.errors());
            assert!(rt.eval::<bool>("return PART").unwrap(), "a path built from the line resolves");
            rt.eval::<String>("return LINE").unwrap()
        })
        .collect();
    assert_eq!(lines, ["mods/", "mods/"]);
    // A path that names the local folder still resolves.
    let named = |p: &str| match p {
        "missions/T.lua" => Some(b"include('mods/MadeUpMod/part.lua')".to_vec()),
        "missions/part.lua" => Some(b"PART = true".to_vec()),
        _ => None,
    };
    let rt = MissionRuntime::load_with("missions/T.lua", 1, roots("MadeUpMod"), named);
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    // Other profiles run no mod switch: the loader's answer is "".
    let base = MissionConfig { content: Some(Arc::new(sta_content::fake::db().with_packs(vec!["MadeUpMod".into()]))), ..MissionConfig::default() };
    let rt = MissionRuntime::from_source_with("missions/T.lua", "", 1, base);
    assert_eq!(rt.eval::<String>("return Debug.commandLine").unwrap(), "");
}

#[test]
fn held_pass_events_stay_bounded_under_a_large_update_time() {
    use crate::api::{hold_pass_events, Ctx, MAX_HELD_LINES};
    let mut c = Ctx::new(MissionConfig::default(), 1);
    let (old, new, gone) = (EntityId(7), EntityId(8), EntityId(9));
    let destroyed = || SimEvent::Destroyed { id: gone, by: None, cause: sta_sim::event::Removal::Exploded };
    // A pass that does not come for many ticks: every tick reports the same destruction and
    // replacement again, and two typed lines.
    for tick in 0..10_000u32 {
        c.events = vec![
            destroyed(),
            SimEvent::Replaced { old, new, select: false },
            SimEvent::MissionText { player: PlayerId(0), seq: 2 * tick, text: "a".into() },
            SimEvent::MissionText { player: PlayerId(0), seq: 2 * tick + 1, text: "b".into() },
        ];
        hold_pass_events(&mut c);
    }
    let lines = c.pass_events.iter().filter(|e| matches!(e, SimEvent::MissionText { .. })).count();
    assert_eq!(lines, MAX_HELD_LINES);
    assert_eq!(c.pass_events.len(), MAX_HELD_LINES + 2, "each destruction and replacement is held once");
    assert!(matches!(c.pass_events[0], SimEvent::Destroyed { id, .. } if id == gone));
    assert!(matches!(c.pass_events[1], SimEvent::Replaced { old: o, new: n, .. } if o == old && n == new));
    // The first lines are the ones kept.
    assert!(matches!(&c.pass_events[2], SimEvent::MissionText { seq: 0, .. }));
}

#[test]
fn unit_references_no_handle_holds_are_pruned() {
    use crate::api::entity_ref::UnitRefs;
    let mut refs = UnitRefs::default();
    let kept = refs.get(EntityId(1));
    drop(refs.get(EntityId(2)));
    let followed = refs.get(EntityId(3));
    refs.follow(EntityId(3), EntityId(4));
    drop(followed);
    assert_eq!(refs.len(), 3, "entries stay until pruned");
    refs.prune();
    assert_eq!(refs.len(), 1, "only the reference a handle holds is left");
    assert_eq!(kept.id(), Some(EntityId(1)));
}
