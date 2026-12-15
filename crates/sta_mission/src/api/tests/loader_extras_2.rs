//! More Roots Lua loader names on existing seams (#2028 batch R1, part 2): each follows MMM's
//! loader (`mmm_loader.dll`, read from its source and binary, static).

use super::*;

#[test]
fn accel_and_alpha_read_back_what_the_script_wrote_and_move_nothing() {
    let mut g = game(
        r#"
        local hero = EntityFinder():findOne('hero')
        local a0 = hero.accel
        BEFORE = { a0.x, a0.y, a0.z, hero.alpha.y }
        hero.accel = Vector(1, 2, 3)
        hero.alpha = Vector(0, -0.5, 0)
        "#,
    );
    let before: Vec<f64> = g.global("BEFORE");
    assert_eq!(before, [0.0; 4], "the zero vector before any write");
    assert!(g.rt.take_commands().is_empty(), "no edit: nothing in the sim reads them");
    let start = g.pos(HERO);
    g.run(3);
    assert_eq!(g.pos(HERO), start, "motion unchanged");
    let read: (f64, f64, f64, f64) = g.rt.eval("local h = EntityFinder():findOne('hero'); return h.accel.x, h.accel.z, h.alpha.y, EntityFinder():findOne('wing').accel.x").unwrap();
    assert_eq!(read, (1.0, 3.0, -0.5, 0.0));
    assert!(g.rt.eval::<()>("EntityFinder():findOne('hero').accel = 5").is_err(), "a Vector only");
}

#[test]
fn ai_controlled_and_player_is_ai_ask_the_ai_team_test() {
    let g = game("");
    assert!(!g.rt.eval::<bool>("return EntityFinder():findOne('foe').aiControlled").unwrap());
    assert!(!g.rt.eval::<bool>("return Player(1).isAI").unwrap());
    let counted = g.rt.unsupported();
    assert!(counted.iter().any(|(k, _)| k.contains("Entity.aiControlled")) && counted.iter().any(|(k, _)| k.contains("Player.isAI")), "no hub: counted, {counted:?}");
    let hub = sta_ai::MissionAiHub::new(sta_ai::AipLibrary::default());
    let seat = |id: u8, control| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control };
    let setup = GameSetup {
        seed: 3,
        map: Arc::new(sta_content::fake::two_bases()),
        content: Arc::new(sta_content::fake::db()),
        players: vec![seat(0, Control::Human), seat(1, Control::Idle)],
        options: GameOptions::default(),
    };
    let _ai = hub.controller(&setup, PlayerId(1));
    g.rt.attach_ai_hub(hub.clone());
    let read = || g.rt.eval::<(bool, bool, bool, bool)>(
        "return EntityFinder():findOne('foe').aiControlled, EntityFinder():findOne('hero').aiControlled, Player(1).isAI, Player(0).isAI",
    ).unwrap();
    // `Player.isAI` also asks that the seat's AI is switched on (batch L2).
    assert_eq!(read(), (true, false, false, false));
    hub.submit_requests([sta_ai::AiRequest::Enable(PlayerId(1))]);
    assert_eq!(read(), (true, false, true, false));
}

#[test]
fn class_is_an_object_with_label_odf_and_name() {
    let g = game("C = EntityFinder():findOne('hero').class; C.name = 'Renamed'");
    let read: (String, String, String) = g.rt.eval("return C.label, C.odf, C.name").unwrap();
    let db = sta_content::fake::db();
    let def = db.unit(db.key("fx_cruiser").unwrap()).unwrap();
    assert_eq!(read, (def.class.0.clone(), "fx_cruiser.odf".into(), def.raw.str("unitName").unwrap_or_default().to_owned()));
    assert!(g.rt.unsupported().iter().any(|(k, _)| k.contains("GameObjectClass.name")), "the setter waits on a ruling: counted");
}

#[test]
fn map_bounds_and_resource_types() {
    let lo = Vec3::from_f32([-800.0, -50.0, -600.0]);
    let hi = Vec3::from_f32([900.0, 50.0, 700.0]);
    let cfg = MissionConfig { map_bounds: Some((lo, hi)), ..MissionConfig::default() };
    let rt = MissionRuntime::from_source_with("missions/T.lua", "", 1, cfg);
    let read: (f64, f64, f64, f64) = rt.eval("return Map.min.x, Map.min.z, Map.max.x, Map.max.y").unwrap();
    // y is the combat ceiling, the engine's default without a header (batch L2).
    assert_eq!(read, (-800.0, -600.0, 900.0, 80.0));
    rt.eval::<()>("Map.min = Vector(1, 2, 3)").unwrap();
    assert_eq!(rt.eval::<f64>("return Map.min.x").unwrap(), -800.0, "the setter waits on a ruling");
    assert!(rt.unsupported().iter().any(|(k, _)| k.contains("Map.min =")), "{:?}", rt.unsupported());
    let types: Vec<i64> = rt.eval(
        "local T = Resources.Type; return { T.Crew, T.Officers, T.Dilithium, T.Latinum, T.Metal, T.Biomatter, T.Tritanium, T.Supply, T.CollectiveConnections }",
    ).unwrap();
    assert_eq!(types, [0, 1, 2, 3, 4, 5, 3, 5, 4]);
    let bare = MissionRuntime::from_source("missions/T.lua", "", 1);
    assert_eq!(bare.eval::<f64>("return Map.max.x").unwrap(), 0.0);
    assert!(bare.unsupported().iter().any(|(k, _)| k.contains("no map bounds")));
}

#[test]
fn objective_text_is_its_line() {
    let rt = MissionRuntime::from_source("missions/T.lua", "local o = Objectives.objectives:add('first line'); A = o.text; o.text = 'second line'", 1);
    let read: (String, String) = rt.eval("return A, Objectives.objectives[1].title").unwrap();
    assert_eq!(read, ("first line".into(), "second line".into()));
}

#[test]
fn monitor_find_and_get_all_list_the_running_monitors() {
    let rt = MissionRuntime::from_source(
        "missions/T.lua",
        r#"
        local yes = function() return true end
        A = Monitor('made_up_a', false, nil, yes, nil)
        B = Monitor('made_up_b', false, nil, yes, nil)
        "#,
        1,
    );
    let read: (bool, bool, i64) = rt.eval("return Monitor.find('made_up_b') == B, Monitor.find('nothing') == nil, #Monitor.getAll()").unwrap();
    assert_eq!(read, (true, true, 2));
    rt.eval::<()>("A:stop()").unwrap();
    let read: (bool, i64, String) = rt.eval("return Monitor.find('made_up_a') == nil, #Monitor.getAll(), Monitor.getAll()[1].id").unwrap();
    assert_eq!(read, (true, 1, "made_up_b".into()));
    rt.eval::<()>("Monitor.stopAll()").unwrap();
    assert_eq!(rt.eval::<i64>("return #Monitor.getAll()").unwrap(), 0);
    assert!(rt.eval::<()>("Monitor.find(3)").is_err(), "an id string");
}

#[test]
fn hook_type_writes_change_which_hooks_fire() {
    let mut g = game(
        r#"
        LOG = {}
        local foe = EntityFinder():findOne('foe')
        foe:hook('r', EntityHook.Type.OnReplace, nil, function() LOG[#LOG+1] = 'r' end, nil)
        local h = foe.hooks.r
        BEFORE = h.hookType
        h.hookType = EntityHook.Type.OnDestroy
        AFTER = EntityFinder():findOne('foe').hooks.r.hookType
        "#,
    );
    let read: (i64, i64) = g.rt.eval("return BEFORE, AFTER").unwrap();
    assert_eq!(read, (1, 0));
    let replaced = [SimEvent::Replaced { old: FOE, new: HERO, select: false }];
    let mut out = Vec::new();
    g.rt.think(&g.view, &replaced, &mut out);
    assert_eq!(g.rt.eval::<i64>("return #LOG").unwrap(), 0, "an OnDestroy hook does not fire on a replace");
    assert!(g.rt.eval::<()>("EntityFinder():findOne('hero').hooks.r.hookType = 'x'").is_err());

    // Monitor hooks: a WhileFalse hook turned OnTrue through the hook object its callback got
    // stops firing while the predicate stays false.
    let mut g = game(
        r#"
        W = 0
        local m = Monitor('made_up_m', false, nil, function() return false end, nil)
        m:hook('w', MonitorHook.Type.WhileFalse, nil, function(_, hook) W = W + 1; HOOK = hook end, nil)
        "#,
    );
    g.run(1);
    assert_eq!(g.global::<i64>("W"), 1);
    g.rt.eval::<()>("HOOK.hookType = MonitorHook.Type.OnTrue").unwrap();
    g.run(3);
    assert_eq!(g.global::<i64>("W"), 1);
    assert_eq!(g.rt.eval::<i64>("return HOOK.hookType").unwrap(), 0);
    assert!(g.rt.errors().is_empty(), "{:?}", g.rt.errors());
}

#[test]
fn text_input_hook_pattern_writes_change_the_hook() {
    let rt = MissionRuntime::from_source("missions/T.lua", "TextInput:hook('t', {}, function() end, nil, 'abc')", 1);
    let read: String = rt.eval("local h = TextInput.hooks.t; local p = h.pattern; h.pattern = '^go'; return p .. ' ' .. TextInput.hooks.t.pattern").unwrap();
    assert_eq!(read, "abc ^go");
    assert!(rt.eval::<()>("TextInput.hooks.t.pattern = '['").is_err(), "a malformed pattern raises");
    assert!(rt.eval::<()>("TextInput.hooks.t.pattern = 5").is_err());
    assert_eq!(rt.eval::<String>("return TextInput.hooks.t.pattern").unwrap(), "^go");
    assert_eq!(rt.eval::<String>("local h = TextInput.hooks.t; TextInput:unhook('t'); return h.pattern").unwrap(), "^go", "a gone hook keeps its last pattern");
}
