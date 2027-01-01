//! The remaining Roots Lua loader calls (#2028 batch C5): each follows MMM's loader
//! (`mmm_loader.dll`, read from its source and binary, static).

use super::*;
use sta_sim::command::{AlertState, AutonomyKind, AutonomyLevel, MissionSwitch, Subsystem, SystemField};

fn orders(commands: Vec<sta_sim::command::Command>) -> Vec<(PlayerId, Order)> {
    commands.into_iter().filter_map(|c| match c.kind {
        CommandKind::Order(o) | CommandKind::ScriptOrder(o) => Some((c.player, o)),
        _ => None,
    }).collect()
}

/// Step the sim with commands the test took from the runtime, keeping the harness's view.
fn step(g: &mut Game, commands: &[sta_sim::command::Command]) {
    let out = g.sim.step(commands);
    g.view = out.view;
    g.events = out.events;
}

fn edits(commands: &[sta_sim::command::Command]) -> Vec<Edit> {
    commands.iter().filter_map(|c| match &c.kind {
        CommandKind::Edit(e) => Some(e.clone()),
        _ => None,
    }).collect()
}

#[test]
fn craft_autonomy_properties_set_the_level_without_a_stop_for_any_owner() {
    let mut g = game(
        r#"
        LEVELS = { Craft.MovementAutonomy.Low, Craft.MovementAutonomy.Medium, Craft.MovementAutonomy.High,
                   Craft.WeaponAutonomy.None, Craft.WeaponAutonomy.High, Craft.AlertState.Green, Craft.System.Sensors }
        local hero, foe = EntityFinder():findOne('hero'), EntityFinder():findOne('foe')
        hero.movementAutonomy = Craft.MovementAutonomy.High
        foe.specialWeaponAutonomy = Craft.WeaponAutonomy.None
        hero.movementAutonomy = 7
        "#,
    );
    assert_eq!(g.rt.eval::<Vec<i64>>("return LEVELS").unwrap(), [0, 1, 2, 0, 2, 2, 4]);
    let sent = orders(g.rt.take_commands());
    assert_eq!(sent, [
        (PlayerId::SCRIPT, Order::Autonomy { units: vec![HERO], kind: AutonomyKind::Movement, level: AutonomyLevel::High }),
        (PlayerId::SCRIPT, Order::Autonomy { units: vec![FOE], kind: AutonomyKind::SpecialWeapon, level: AutonomyLevel::Low }),
    ], "no Stop, and the other seat's craft too");
    assert_eq!(g.rt.unsupported().len(), 1, "the value outside the levels: {:?}", g.rt.unsupported());
    g.rt.eval::<()>("EntityFinder():findOne('hero').movementAutonomy = Craft.MovementAutonomy.High").unwrap();
    g.run(2);
    assert_eq!(g.rt.eval::<i64>("return EntityFinder():findOne('hero').movementAutonomy").unwrap(), 2);
}

/// `fake::db()`'s units and weapons on the Roots profile, every craft and station with 50 hit
/// points a system.
fn roots_db() -> Arc<sta_content::ContentDb> {
    let base = sta_content::fake::db();
    let mut b = sta_content::ContentDb::builder().profile(sta_content::Profile::Fo4).features(base.features().clone());
    for w in base.weapons() {
        b = b.weapon(w.clone());
    }
    for u in base.units() {
        let mut u = u.clone();
        u.system_hit_points = [Fixed::from_int(50); 5];
        b = b.unit(u);
    }
    Arc::new(b.build().unwrap())
}

#[test]
fn craft_systems_have_two_flags_and_a_maximum() {
    let mut g = game_in("SYS = EntityFinder():findOne('hero').systems; SYS.engines.permanentDisable = true", false, roots_db());
    let sent = g.rt.take_commands();
    assert_eq!(edits(&sent), [Edit::CraftSystem(HERO, Subsystem::Engines, SystemField::PermanentDisable(true))]);
    step(&mut g, &sent);
    g.run(1);
    let read = |g: &Game| g.rt.eval::<(bool, bool, bool, bool)>(
        "local s = EntityFinder():findOne('hero').systems; return s.engines.permanentDisable, s.engines.active, s.weapons.permanentDisable, s.weapons.active",
    ).unwrap();
    assert_eq!(read(&g), (true, true, false, true), "the flag alone takes nothing offline");
    g.rt.eval::<()>("local s = EntityFinder():findOne('hero').systems; s.engines.active = false; s.weapons.active = false; s.sensors.maxHitpoints = 80").unwrap();
    let sent = g.rt.take_commands();
    assert_eq!(edits(&sent), [
        Edit::CraftSystem(HERO, Subsystem::Engines, SystemField::Active(false)),
        Edit::CraftSystem(HERO, Subsystem::Weapons, SystemField::Active(false)),
        Edit::CraftSystem(HERO, Subsystem::Sensors, SystemField::MaxHitpoints(80)),
    ]);
    step(&mut g, &sent);
    g.run(1);
    assert_eq!(read(&g), (true, false, false, false), "both off for the step");
    g.run(1);
    assert_eq!(read(&g), (true, false, false, true), "the whole one is back; the permanent one stays off");
    let sensors: (i64, f64, f64) = g.rt.eval("local s = EntityFinder():findOne('hero').systems.sensors; return s.maxHitpoints, s.hitpoints, s.health").unwrap();
    // The crew mends it up to the maximum the script wrote: two steps' worth by now.
    let (max, points, health) = sensors;
    assert!(max == 80 && (50.0..50.2).contains(&points) && points > 50.0, "the craft's own maximum: {sensors:?}");
    assert!((health - points / 80.0).abs() < 1e-6, "{sensors:?}");
    // A planet is a craft too (the engine's planet class is built on its craft class): it has `systems`.
    assert!(g.rt.eval::<bool>("return EntityFinder():findOne(function(e) return e.class.label == 'planet' end).systems ~= nil").unwrap());
}

#[test]
fn replace_builds_the_new_object_and_moves_only_this_handle() {
    let mut g = game(
        r#"
        H = EntityFinder():findOne('hero')
        OLD = EntityFinder():findOne('hero')
        H:replace('fx_frigate')
        "#,
    );
    let sent = g.rt.take_commands();
    let frigate = sta_content::fake::db().key("fx_frigate").unwrap();
    assert!(matches!(edits(&sent)[..], [Edit::A1ReplaceRequest { old: HERO, odf, .. }] if odf == frigate), "{sent:?}");
    step(&mut g, &sent);
    g.run(2);
    let (new_id, odf, old_valid): (Option<u32>, String, bool) = g.rt.eval("return H.id, H.odf, OLD.valid").unwrap();
    assert!(new_id.is_some_and(|id| id != HERO.0), "{new_id:?}");
    assert_eq!(odf, "fx_frigate.odf");
    assert!(!old_valid, "outside the Fleet Operations hook profiles the other handles keep the old object");
    // An ODF the content lacks keeps the object and the handle, and is counted.
    g.rt.eval::<()>("H:replace('no_such_ship')").unwrap();
    assert!(g.rt.take_commands().is_empty());
    assert_eq!(g.rt.eval::<Option<u32>>("return H.id").unwrap(), new_id);
    assert!(g.rt.unsupported().iter().any(|(n, _)| n.contains("Entity:replace")));
}

/// On the Fleet Operations hook profiles `replace` is the hook's: the label and a replacement link
/// carry over, the `OnReplace` hooks run with the new object, and an unknown ODF leaves the handle
/// naming nothing.
#[test]
fn replace_on_the_hook_profiles_is_the_hooks_replacement() {
    let mut g = game_in(
        r#"
        LOG = {}
        H = EntityFinder():findOne('hero')
        H:hook('r', EntityHook.Type.OnReplace, nil, function(e, hook) LOG[#LOG+1] = e.odf end, nil)
        H:replace('fx_frigate')
        "#,
        false,
        roots_db(),
    );
    let sent = g.rt.take_commands();
    assert!(matches!(edits(&sent)[..], [Edit::ScriptReplace { old: HERO, .. }]), "{sent:?}");
    step(&mut g, &sent);
    g.run(2);
    let (new_id, odf, log): (Option<u32>, String, Vec<String>) = g.rt.eval("return H.id, H.odf, LOG").unwrap();
    let new_id = new_id.expect("the new object");
    assert_ne!(new_id, HERO.0);
    assert_eq!((odf.as_str(), log), ("fx_frigate.odf", vec!["fx_frigate.odf".to_owned()]));
    assert!(g.rt.labels().contains(&(EntityId(new_id), "hero".to_owned())), "the label moved with it");
    assert_eq!(g.rt.eval::<Option<u32>>("return EntityFinder():findOne('hero').id").unwrap(), Some(new_id));
    // An unknown ODF keeps the object; the handle names nothing.
    g.rt.eval::<()>("W = EntityFinder():findOne('wing'); W:replace('no_such_ship')").unwrap();
    assert!(g.rt.take_commands().is_empty());
    assert!(!g.rt.eval::<bool>("return W.valid").unwrap());
    assert!(g.rt.eval::<bool>("return EntityFinder():findOne('wing').valid").unwrap(), "the object stays");
}

#[test]
fn entity_on_destroy_hooks_fire_once_with_nil_when_the_unit_is_gone() {
    let mut g = game(
        r#"
        LOG = {}
        local foe = EntityFinder():findOne('foe')
        local receiver = { name = 'r' }
        FIRST = foe:hook('d', EntityHook.Type.OnDestroy, nil, function(e, hook) LOG[#LOG+1] = tostring(e == nil) .. hook.id .. hook.argument end, 5)
        AGAIN = foe:hook('d', EntityHook.Type.OnDestroy, nil, function() LOG[#LOG+1] = 'again' end, 6)
        EntityFinder():findOne('foe'):hook('r', EntityHook.Type.OnDestroy, receiver, function(self, e, hook) LOG[#LOG+1] = self.name end, nil)
        foe:hook('gone', EntityHook.Type.OnDestroy, nil, function() LOG[#LOG+1] = 'unhooked' end, nil)
        UNHOOK = { foe:unhook('gone'), foe:unhook('gone') }
        HOOKS = foe.hooks.d.argument
        Entity.remove(foe)
        "#,
    );
    let (first, again, hooks): (bool, bool, i64) = g.rt.eval("return FIRST, AGAIN, HOOKS").unwrap();
    assert_eq!((first, again, hooks), (true, false, 5));
    assert_eq!(g.rt.eval::<(bool, bool)>("return UNHOOK[1], UNHOOK[2]").unwrap(), (true, false));
    g.run(6);
    let mut log = g.rt.eval::<Vec<String>>("return LOG").unwrap();
    log.sort();
    assert_eq!(log, ["r".to_string(), "trued5".to_string()]);
}

#[test]
fn race_post_load_sets_the_seat_race_and_nil_does_nothing() {
    let mut g = game("Player(0):racePostLoad(Race.find('fx')); Player(1):racePostLoad(nil)");
    assert_eq!(edits(&g.rt.take_commands()), [Edit::PlayerRace(PlayerId(0), "fx".into())]);
    assert!(g.rt.unsupported().is_empty(), "{:?}", g.rt.unsupported());
}

#[test]
fn player_name_is_the_seats_name_on_every_handle() {
    let g = game("Player(1).name = 'Rival'; NAME = Player(1).name; OTHER = Player(0).name");
    assert_eq!(g.global::<String>("NAME"), "Rival");
    assert_eq!(g.global::<String>("OTHER"), "Player 0");
    assert!(g.rt.unsupported().is_empty(), "{:?}", g.rt.unsupported());
}

#[test]
fn game_switches_follow_the_armada_ii_calls_and_allow_save_reads_false() {
    let mut g = game(
        r#"
        Game.allowSave = false
        Game.ferengiCanSteal = false
        Game.allowWarp = false
        Game.myField = 3
        READ = { Game.allowSave, Game.ferengiCanSteal, Game.ferengiCanTrade, Game.allowWarp, Game.myField }
        "#,
    );
    assert!(!g.rt.save_enabled());
    assert_eq!(edits(&g.rt.take_commands()), [
        Edit::MissionSwitch(MissionSwitch::FerengiSteal, false),
        Edit::MissionSwitch(MissionSwitch::AllowWarp, false),
    ]);
    let read: (bool, bool, bool, bool, i64) = g.rt.eval("return READ[1], READ[2], READ[3], READ[4], READ[5]").unwrap();
    assert_eq!(read, (false, false, true, false, 3));
    g.rt.eval::<()>("Game.allowSave = true").unwrap();
    assert!(g.rt.save_enabled());
    assert!(!g.rt.eval::<bool>("return Game.allowSave").unwrap(), "the loader's getter answers false");
}

#[test]
fn matrix_rotates_translates_and_reads_cells() {
    let g = game(
        r#"
        local p = Matrix.rotationY(math.pi / 2) * Vector(0, 0, 1)
        R = { p.x, p.y, p.z }
        local t = Matrix.translation(Vector(1, 2, 3)) * Vector(1, 1, 1)
        T = { t.x, t.y, t.z }
        local m = Matrix()
        m:set(1, 2, 5); m:set(9, 9, 7)
        CELLS = { m:get(1, 2), m:get(2, 1), m:get(9, 9), m:transpose():get(2, 1) }
        "#,
    );
    let r = g.rt.eval::<Vec<f64>>("return R").unwrap();
    assert!((r[0] - 1.0).abs() < 1e-9 && r[1].abs() < 1e-9 && r[2].abs() < 1e-9, "{r:?}");
    assert_eq!(g.rt.eval::<Vec<f64>>("return T").unwrap(), [2.0, 3.0, 4.0]);
    assert_eq!(g.rt.eval::<Vec<f64>>("return CELLS").unwrap(), [5.0, 0.0, 0.0, 5.0]);
}

#[test]
fn a_new_path_takes_points_and_every_lookup_finds_it() {
    let g = game(
        r#"
        local p = Path('made')
        p:append(Vector(1, 0, 1)); p:append(Vector(2, 0, 2)); p:prepend(Vector(0, 0, 0))
        SET = { p:set(3, Vector(9, 0, 9)), p:set(4, Vector(1, 1, 1)) }
        local q = Path('made')
        COUNT, LAST = q.count, q.points[3].x
        "#,
    );
    assert_eq!(g.rt.eval::<(bool, bool)>("return SET[1], SET[2]").unwrap(), (true, false));
    assert_eq!(g.rt.eval::<(i64, f64)>("return COUNT, LAST").unwrap(), (3, 9.0));
}

#[test]
fn ui_justify_has_the_loaders_numbers() {
    let g = game("C, TL, CBL = UI.Justify.Center, UI.Justify.TopLeft, UI.Justify.CenterByLine");
    assert_eq!(g.rt.eval::<(i64, i64, i64)>("return C, TL, CBL").unwrap(), (10, 0, 26));
    assert!(g.rt.unsupported().is_empty(), "{:?}", g.rt.unsupported());
}

#[test]
fn alert_orders_set_the_alert_as_the_owner() {
    let mut g = game("EntityFinder():findOne('hero'):giveOrder(Order.GreenAlert); EntityFinder():findOne('hero'):giveOrder(GameObject.Order.RedAlert)");
    assert_eq!(orders(g.rt.take_commands()), [
        (PlayerId(0), Order::Alert { units: vec![HERO], level: AlertState::Green }),
        (PlayerId(0), Order::Alert { units: vec![HERO], level: AlertState::Red }),
    ]);
    assert!(g.rt.unsupported().is_empty(), "{:?}", g.rt.unsupported());
}

#[test]
fn monitor_hooks_of_every_kind_fire_on_their_change() {
    let mut g = game(
        r#"
        P = false; LOG = {}
        local function put(x) return function() LOG[#LOG+1] = x end end
        M = Monitor('m', false, nil, function() return P end, nil)
        for name, kind in pairs({ on = MonitorHook.Type.OnTrue, off = MonitorHook.Type.OnFalse, wt = MonitorHook.Type.WhileTrue,
                                  wf = MonitorHook.Type.WhileFalse, stop = MonitorHook.Type.OnStop }) do
            M:hook(name, kind, nil, put(name), nil)
        end
        N = Monitor('n', false, nil, function() return true end, nil)
        N:hook('stop', MonitorHook.Type.OnStop, nil, put('stopAll'), nil)
        "#,
    );
    g.run(1);
    g.rt.eval::<()>("P = true").unwrap();
    g.run(2);
    g.rt.eval::<()>("P = false").unwrap();
    g.run(1);
    g.rt.eval::<()>("M:stop(); Monitor.stopAll()").unwrap();
    g.run(1);
    assert_eq!(g.rt.eval::<Vec<String>>("return LOG").unwrap(), ["wf", "on", "wt", "off", "stop"]);
}

#[test]
fn finder_lists_and_non_filters_follow_the_loader() {
    let g = game(
        r#"
        class 'NoMethod'
        ALL = #EntityFinder():find()
        LIST = #EntityFinder({ function(e) return e:isType(Entity.Type.Craft) end, function(e) return e.label == 'hero' end }):find()
        NUMBER = #EntityFinder(42):find()
        OBJECT = #EntityFinder(NoMethod()):find()
        "#,
    );
    let (all, list, number, object): (i64, i64, i64, i64) = g.rt.eval("return ALL, LIST, NUMBER, OBJECT").unwrap();
    assert_eq!(list, 1);
    assert_eq!((number, object), (all, all), "no filter: every entity");
}

#[test]
fn entity_on_replace_hooks_get_the_successor_and_follow_it() {
    let mut g = game(
        r#"
        LOG = {}
        local foe = EntityFinder():findOne('foe')
        foe:hook('r', EntityHook.Type.OnReplace, nil, function(e, hook) LOG[#LOG+1] = e.id end, nil)
        foe:hook('d', EntityHook.Type.OnDestroy, nil, function() LOG[#LOG+1] = -1 end, nil)
        "#,
    );
    let replaced = [SimEvent::Replaced { old: FOE, new: HERO, select: false }];
    let mut out = Vec::new();
    g.rt.think(&g.view, &replaced, &mut out);
    assert_eq!(g.rt.eval::<Vec<i64>>("return LOG").unwrap(), [i64::from(HERO.0)]);
    // The hooks now belong to the successor.
    assert_eq!(g.rt.eval::<i64>("local n = 0; for _ in pairs(EntityFinder():findOne('hero').hooks) do n = n + 1 end; return n").unwrap(), 2);
    assert!(g.rt.errors().is_empty(), "{:?}", g.rt.errors());
}

#[test]
fn engine_plumbing_names_are_accepted_and_ignored_without_a_count() {
    let mut g = game(
        r#"
        Debug.debugDraw(true); Debug.createConsole(); Debug.circle(1, 2, 3)
        Debug.connect('h', 1); Debug.disconnect()
        KEY = Debug.getKeyState('a')
        local e = EntityFinder():findOne('hero')
        NILS = { e.type == nil, e.dropping == nil, e.soundPlayed == nil }
        e.type = 3
        T2 = e.type
        "#,
    );
    let (key, nils, t2): (bool, Vec<bool>, i64) = g.rt.eval("return KEY, NILS, T2").unwrap();
    assert_eq!((key, nils, t2), (false, vec![true; 3], 3));
    assert!(g.rt.take_commands().is_empty());
    assert!(g.rt.unsupported().is_empty(), "{:?}", g.rt.unsupported());
}

#[test]
fn an_unknown_debug_key_is_counted() {
    let mut g = game("X = Debug.someUnboundCall");
    let _ = g.rt.take_commands();
    assert!(g.rt.unsupported().iter().any(|(n, _)| n.contains("Debug")), "{:?}", g.rt.unsupported());
}
