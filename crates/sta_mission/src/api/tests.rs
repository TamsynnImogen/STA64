//! Per-function tests: scripts drive a real `Sim` on `fake::db()` and a
//! `two_bases()` map with a few units added.

use std::sync::Arc;

use sta_content::MapObject;
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};
use sta_sim::command::{CommandKind, Edit, Order};
use sta_sim::setup::{Control, Controller, GameOptions, GameSetup, PlayerSetup};
use sta_sim::view::{Relation, WorldView};
use sta_sim::{Sim, SimEvent, WorldSource};

use super::{MissionConfig, ObjectiveState};
use crate::runtime::MissionRuntime;

fn v(x: i32, z: i32) -> Vec3 {
    Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::from_int(z) }
}

fn obj(odf: &str, owner: u8, pos: Vec3, label: &str) -> MapObject {
    MapObject { odf: odf.into(), owner: Some(owner), pos, heading: (Fixed::ONE, Fixed::ZERO), label: Some(label.into()), initial: None }
}

/// Ids by spawn order: 1 moon, 2 hero (p0 cruiser), 3 wing (p0 frigate),
/// 4 foe (p1 frigate, 300 from hero), 5 far (p1 miner).
const HERO: EntityId = EntityId(2);
const FOE: EntityId = EntityId(4);

struct Game {
    sim: Sim,
    rt: MissionRuntime,
    view: Arc<WorldView>,
    events: Vec<SimEvent>,
    seen: Vec<SimEvent>,
}

fn game(script: &str) -> Game {
    game_with(script, false)
}

/// [`game`] with every craft flagged as special forces: script orders do nothing on an
/// unflagged craft (LUA-28), and the taint tests below order their craft.
fn game_flagged(script: &str) -> Game {
    game_with(script, true)
}

fn game_with(script: &str, flag: bool) -> Game {
    game_in(script, flag, Arc::new(sta_content::fake::db()))
}

/// [`game_with`] on `content`, which must hold `fake::db()`'s units.
fn game_in(script: &str, flag: bool, content: Arc<sta_content::ContentDb>) -> Game {
    let mut map = sta_content::fake::two_bases();
    map.objects.push(obj("fx_cruiser", 0, v(-1000, 0), "hero"));
    map.objects.push(obj("fx_frigate", 0, v(-900, 200), "wing"));
    map.objects.push(obj("fx_frigate", 1, v(-700, 0), "foe"));
    map.objects.push(obj("fx_miner", 1, v(3000, 0), "far"));
    let seat = |id: u8, control| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control };
    let setup = GameSetup {
        seed: 3,
        map: Arc::new(map),
        content: content.clone(),
        players: vec![seat(0, Control::Human), seat(1, Control::Idle)],
        options: GameOptions::default(),
    };
    let mut sim = Sim::from_setup(&setup);
    if flag {
        super::special_forces::flag_all(&mut sim, &content);
    }
    let cfg = MissionConfig {
        seat: Some(PlayerId(0)),
        content: Some(content),
        labels: sim.labels.iter().map(|(id, l)| (id, l.clone())).collect(),
        view: Some((*sim.view()).clone()),
        ..MissionConfig::default()
    };
    let rt = MissionRuntime::from_source_with("missions/T.lua", script, 1, cfg);
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    let view = sim.view();
    Game { sim, rt, view, events: Vec::new(), seen: Vec::new() }
}

impl Game {
    fn run(&mut self, ticks: u32) {
        for _ in 0..ticks {
            let mut out = Vec::new();
            self.rt.think(&self.view, &self.events, &mut out);
            let o = self.sim.step(&out);
            self.view = o.view;
            self.events = o.events;
            self.seen.extend(self.events.iter().cloned());
        }
        assert!(self.rt.errors().is_empty(), "{:?}", self.rt.errors());
        assert!(!self.seen.iter().any(|e| matches!(e, SimEvent::Rejected { .. })), "{:?}", self.seen);
    }

    fn global<T: mlua::FromLua + crate::runtime::EvalResult>(&self, name: &str) -> T {
        self.rt.eval(&format!("return {name}")).unwrap()
    }

    fn pos(&self, id: EntityId) -> Option<[f32; 3]> {
        self.view.unit(id).map(|u| u.pos.to_f32())
    }
}

#[test]
fn converted_order_namespace_dispatches_attack_and_stop_through_the_sim() {
    let mut g = game(
        r#"
        assert(rawequal(GameObject.Order, Order))
        assert(type(GameObject.Order.Attack) == 'string')
        HERO_HANDLE = EntityFinder():findOne('hero')
        HERO_HANDLE:giveOrder(GameObject.Order.Attack, EntityFinder():findOne('foe'))
        "#,
    );
    let mut replay = g.sim.clone();
    let attack = g.rt.take_commands();
    assert_eq!(attack.len(), 1);
    assert_eq!(attack[0].player, PlayerId(0));
    assert_eq!(attack[0].kind, CommandKind::ScriptOrder(Order::Attack { units: vec![HERO], target: FOE }));
    let out = g.sim.step(&attack);
    assert_eq!(replay.step(&attack).events, out.events);
    assert!(!out.events.iter().any(|e| matches!(e, SimEvent::Rejected { .. })));

    let mut commands = Vec::new();
    g.rt.think(&out.view, &out.events, &mut commands);
    assert!(commands.is_empty());
    g.rt.eval::<()>("HERO_HANDLE:giveOrder(GameObject.Order.Stop)").unwrap();
    let stop = g.rt.take_commands();
    assert_eq!(stop.len(), 1);
    assert_eq!(stop[0].player, PlayerId(0));
    assert_eq!(stop[0].kind, CommandKind::ScriptOrder(Order::Stop { units: vec![HERO] }));
    let out = g.sim.step(&stop);
    assert_eq!(replay.step(&stop).events, out.events);
    assert!(!out.events.iter().any(|e| matches!(e, SimEvent::Rejected { .. })));
    assert_eq!(g.sim.digest(), replay.digest());
    assert!(g.rt.unsupported().is_empty());
}

#[test]
fn filter_and_point_metatables_can_queue_orders_without_context_borrow_panics() {
    let mut g = game(r#"
        local h = EntityFinder():findOne('hero')
        local filter = setmetatable({}, { __index = function(_, name)
            if name == 'player' then h:giveOrder(Order.Stop); return Player(0) end
        end })
        FILTERED = {}
        for _, u in ipairs(EntityFinder():find(filter)) do FILTERED[#FILTERED+1] = u.id end
        local p = setmetatable({y=0,z=0}, { __index = function(_, name)
            if name == 'x' then h:giveOrder(Order.Stop); return -600 end
        end })
        h:giveOrder(Order.Go, p)
        Monitor():hook(Monitor.Enters, p, 120, function() end)
    "#);
    assert_eq!(g.global::<Vec<u32>>("FILTERED"), [HERO.0, 3]);
    let commands = g.rt.take_commands();
    assert_eq!(commands.len(), 4);
    assert_eq!(commands.iter().filter(|c| matches!(c.kind, CommandKind::ScriptOrder(Order::Stop { .. }))).count(), 3);
    assert_eq!(commands.iter().filter(|c| matches!(c.kind, CommandKind::ScriptOrder(Order::Move { .. }))).count(), 1);
    assert!(!g.sim.step(&commands).events.iter().any(|e| matches!(e, SimEvent::Rejected { .. })));
    assert!(g.rt.unsupported().is_empty());
}

#[test]
fn entity_types_follow_the_engine_class_tree() {
    use super::entity::{is_type, type_number, ENTITY_TYPES};
    let t = |name: &str| ENTITY_TYPES.iter().find(|(n, _)| *n == name).unwrap().1;
    // The loader's numbers, as scripts read them.
    assert_eq!((t("Entity"), t("GameObject"), t("Craft"), t("Wormhole"), t("Nebula")), (0, 1, 2, 30, 31));
    // The craft classes by engine label: planets, pods, planet mining bases, mining stations and
    // cargo ships are craft too.
    for class in ["craft", "sensor", "shipyard", "starbase", "mining", "planet", "pod", "p_mining", "cargo_ship", "research", "colony"] {
        assert!(is_type(class, t("Craft")), "{class} must be a Craft");
        assert!(is_type(class, t("GameObject")));
    }
    for class in ["shipyard", "starbase", "mining", "planet", "research", "constructionrig", "evolver"] {
        assert!(is_type(class, t("Producer")), "{class} must be a Producer");
    }
    assert!(is_type("Starbase", t("Shipyard")));
    // The Fleet Operations yard class is a shipyard, so a producer and a craft.
    for ty in ["Shipyard", "Producer", "Craft"] {
        assert!(is_type("buildyard", t(ty)), "the Fleet Operations yard must be a {ty}");
    }
    assert!(!is_type("buildyard", t("Starbase")));
    assert!(is_type("wormhole_obj", t("Wormhole")) && is_type("wormhole_obj", t("AreaEffectObject")));
    assert!(!is_type("wormhole_obj", t("Craft")));
    assert!(!is_type("sensor", t("Producer")));
    assert!(!is_type("shipyard", t("Starbase")));
    assert!(!is_type("unknown", t("Craft")));
    assert!(!is_type("craft", t("Missile")), "no shot handles in v1");
    // STA64 also takes the names.
    assert_eq!(type_number(&mlua::Value::Integer(30)), Some(30));
}

#[test]
fn entity_properties_read_the_view_and_content() {
    let g = game(
        r#"
        local h = EntityFinder():findOne('hero')
        ID, ODF, CLASS, OWNER, LABEL, VALID = h.id, h.odf, h.class.label, h.player.number, h.label, h.valid
        HULL, MAXHULL, X = h.hull, h.maxHull, h.position.x
        ISCRAFT, ISSTAR, ISENT, ISGO = h:isType(Entity.Type.Craft), h:isType(Entity.Type.Starbase), h:isType(Entity.Type.Entity), h:isType(Entity.Type.GameObject)
        RACE = h.race
        SAME = (h == EntityFinder():findOne('hero'))
        DIFF = (h == EntityFinder():findOne('foe'))
        CREW = h.crew
        "#,
    );
    assert_eq!(g.global::<u32>("ID"), HERO.0);
    assert_eq!(g.global::<String>("ODF"), "fx_cruiser.odf");
    assert_eq!(g.global::<String>("CLASS"), "craft");
    assert_eq!(g.global::<u8>("OWNER"), 0);
    assert_eq!(g.global::<String>("LABEL"), "hero");
    assert!(g.global::<bool>("VALID"));
    assert_eq!(g.global::<f64>("HULL"), 1.0, "a fraction of the maximum");
    assert_eq!(g.global::<f64>("MAXHULL"), 800.0);
    assert_eq!(g.global::<f64>("X"), -1000.0);
    assert!(g.global::<bool>("ISCRAFT") && g.global::<bool>("ISENT") && g.global::<bool>("ISGO"));
    assert!(!g.global::<bool>("ISSTAR"));
    assert_eq!(g.global::<String>("RACE"), "fx");
    assert!(g.global::<bool>("SAME") && !g.global::<bool>("DIFF"));
    assert_eq!(g.global::<f64>("CREW"), 300.0);
}

#[test]
fn finder_filters_and_orders_results() {
    let g = game(
        r#"
        local f = EntityFinder()
        local function ids(t) local r = {} for i, e in ipairs(t) do r[i] = e.id end return table.concat(r, ',') end
        ALL = ids(f:find({}))
        P0 = ids(f:find({ player = 0 }))
        P1 = ids(f:find({ player = Player(1) }))
        FRIG = ids(f:find({ odf = 'fx_frigate' }))
        CLS = ids(f:find({ class = 'freighter' }))
        BYTYPE = ids(f:find({ type = Entity.Type.Craft }))
        NEAR = ids(f:find({ center = Vector(-1000, 0, 0), radius = 350 }))
        NEARENT = ids(f:find({ center = f:findOne('hero'), radius = 150, player = 0 }))
        NAME = ids(f:find('foe'))
        NONE = (f:findOne('nope') == nil)
        NONE2 = #f:find({ label = 'nope' })
        STATIC = EntityFinder.findOne('far').id
        CAP = ids(f:find(2))
        ONE = ids({ f:findOne(1) })
        "#,
    );
    assert_eq!(g.global::<String>("ALL"), "1,2,3,4,5");
    assert_eq!(g.global::<String>("P0"), "2,3");
    assert_eq!(g.global::<String>("P1"), "4,5");
    assert_eq!(g.global::<String>("FRIG"), "3,4");
    assert_eq!(g.global::<String>("CLS"), "5");
    assert_eq!(g.global::<String>("BYTYPE"), "1,2,3,4,5", "the moon is a planet, a craft");
    assert_eq!(g.global::<String>("NEAR"), "2,3,4");
    assert_eq!(g.global::<String>("NEARENT"), "2");
    assert_eq!(g.global::<String>("NAME"), "4");
    assert!(g.global::<bool>("NONE"));
    assert_eq!(g.global::<i64>("NONE2"), 0);
    assert_eq!(g.global::<u32>("STATIC"), 5);
    assert_eq!(g.global::<String>("CAP"), "1,2", "a number is the most matches find returns");
    assert_eq!(g.global::<String>("ONE"), "4", "findOne keeps STA64's player filter");
}

#[test]
fn give_order_moves_the_unit() {
    let mut g = game(
        r#"
        local hero, sent = EntityFinder():findOne('hero'), false
        MMM.register(function(t)
          if not sent then sent = true; hero:giveOrder(Order.Go, Vector(-1000, 0, 1500)) end
        end)
        "#,
    );
    let start = g.pos(HERO).unwrap();
    g.run(300);
    let end = g.pos(HERO).unwrap();
    assert!(end[2] > start[2] + 100.0, "{start:?} -> {end:?}");
}

#[test]
fn orders_become_player_commands_and_edits_come_from_script() {
    let mut g = game(
        r#"
        local f = EntityFinder()
        local hero, foe = f:findOne('hero'), f:findOne('foe')
        hero:giveOrder(Order.Attack, foe)
        hero:giveOrder(Order.Go, foe, true)
        hero:giveOrder(Order.Stop)
        hero:giveOrder(Order.SpecialAttack, Vector(1, 2, 3))
        hero:cloak(); hero:decloak()
        hero:giveOrder(Order.Patrol, foe)
        foe:giveOrder(Order.Go)
        foe:remove()
        foe.invincible = true
        foe.hull = 10
        foe.player = 0
        Player(0).resources.metal = 500
        "#,
    );
    let cmds = g.rt.take_commands();
    let kinds: Vec<_> = cmds.iter().map(|c| (c.player.0, c.seq)).collect();
    // Orders come from the unit's owner (0 for hero, 1 for foe), edits from SCRIPT (254).
    assert_eq!(kinds, [(0, 1), (0, 2), (0, 3), (0, 4), (0, 5), (0, 6), (254, 1), (254, 2), (254, 3), (254, 4), (254, 5)]);
    assert!(matches!(&cmds[0].kind, CommandKind::ScriptOrder(Order::Attack { target, .. }) if *target == FOE));
    assert!(matches!(&cmds[1].kind, CommandKind::ScriptOrder(Order::Move { queue: true, .. })));
    assert!(matches!(&cmds[3].kind, CommandKind::ScriptOrder(Order::Special { slot: 0, .. })));
    assert!(matches!(&cmds[4].kind, CommandKind::ScriptOrder(Order::Cloak { on: true, .. })));
    assert!(matches!(&cmds[10].kind, CommandKind::Edit(Edit::Cargo(PlayerId(0), 2, _))));
    let unsupported = g.rt.unsupported();
    assert_eq!(
        unsupported,
        [("giveOrder Go: no point".to_owned(), 1), ("giveOrder Patrol".to_owned(), 1)]
    );
    g.run(1);
}

/// Roots: the movement and special-weapon autonomy orders set the level and then stop the unit;
/// they are neither a move nor a special attack (read from the executable, static).
#[test]
fn autonomy_orders_set_the_level_then_stop() {
    use sta_sim::command::{AutonomyKind, AutonomyLevel};
    let mut g = game(
        r#"
        local hero = EntityFinder():findOne('hero')
        hero:giveOrder(Order.MoveHigh, Vector(1, 2, 3))
        hero:giveOrder(Order.MoveLow)
        hero:giveOrder(Order.SpecialWeaponNone)
        hero:giveOrder(Order.SpecialWeaponMedium, Vector(1, 2, 3))
        hero:giveOrder(Order.SpecialWeaponHigh)
        hero:giveOrder(Order.MoveMedium)
        "#,
    );
    let orders: Vec<_> = g.rt.take_commands().into_iter().map(|c| match c.kind {
        CommandKind::Order(order) | CommandKind::ScriptOrder(order) => order,
        other => panic!("not an order: {other:?}"),
    }).collect();
    let expected = [
        (AutonomyKind::Movement, AutonomyLevel::High),
        (AutonomyKind::Movement, AutonomyLevel::Low),
        (AutonomyKind::SpecialWeapon, AutonomyLevel::Low),
        (AutonomyKind::SpecialWeapon, AutonomyLevel::Medium),
        (AutonomyKind::SpecialWeapon, AutonomyLevel::High),
        (AutonomyKind::Movement, AutonomyLevel::Medium),
    ];
    assert_eq!(orders.len(), 2 * expected.len(), "{orders:?}");
    for (pair, (want_kind, want_level)) in orders.chunks(2).zip(expected) {
        assert!(matches!(&pair[0], Order::Autonomy { units, kind, level } if units == &[HERO] && *kind == want_kind && *level == want_level), "{pair:?}");
        assert!(matches!(&pair[1], Order::Stop { units } if units == &[HERO]), "{pair:?}");
    }
    assert!(g.rt.unsupported().is_empty(), "{:?}", g.rt.unsupported());
}

/// Roots: `giveOrder(order)` and `giveOrder(order, number)` hand the engine the caller itself as
/// the object, through the call that acts only on a live craft (stations and the rest of the
/// engine's craft class tree included). On any other object the call does nothing: no order, no
/// note (read from the executable, static).
#[test]
fn give_order_without_a_unit_does_nothing_on_a_non_craft_caller() {
    use sta_content::{ContentDb, MapDef, Profile, UnitDef};

    let db = Arc::new(ContentDb::builder().profile(Profile::Fo4)
        .unit(UnitDef::new("gateway", "wormhole_obj"))
        .unit(UnitDef::new("post", "starbase"))
        .unit(UnitDef::new("shuttle", "craft")).build().unwrap());
    let seat = |n| PlayerSetup { id: PlayerId(n), team: TeamId(n), race: "fx".into(), control: Control::Idle };
    let setup = GameSetup { seed: 3, map: Arc::new(MapDef::empty()), content: db.clone(), players: vec![seat(0), seat(1)], options: GameOptions::default() };
    let mut sim = Sim::from_setup(&setup);
    let spawn = |sim: &mut Sim, name| sim.spawn_def(db.key(name).unwrap(), PlayerId(0), Vec3::ZERO, (Fixed::ONE, Fixed::ZERO)).unwrap();
    spawn(&mut sim, "gateway");
    let (post, ship) = (spawn(&mut sim, "post"), spawn(&mut sim, "shuttle"));
    let cfg = MissionConfig { content: Some(db.clone()), view: Some((*sim.view()).clone()), ..MissionConfig::default() };
    let forms = ["Order.Stop", "Order.GreenAlert", "Order.Scout", "Order.Mine", "Order.SpecialAttack", "Order.MoveHigh", "Order.SpecialWeaponHigh"];
    // The same craft as seen while it is dying.
    let mut dying_view = (*sim.view()).clone();
    dying_view.units.iter_mut().filter(|u| u.id == ship).for_each(|u| u.flags.0 |= sta_sim::view::UnitFlags::DYING.0);
    let dying_view = Arc::new(dying_view);
    for caller in ["gateway", "post", "shuttle", "dying"] {
        let name = if caller == "dying" { "shuttle" } else { caller };
        let calls: String = forms.iter().map(|o| format!("U:giveOrder({o}); U:giveOrder({o}, 3)\n")).collect();
        let mut rt = MissionRuntime::from_source_with("missions/T.lua", &format!("U = EntityFinder():findOne('{name}')\nassert(U)"), 1, cfg.clone());
        if caller == "dying" {
            rt.think(&dying_view, &[], &mut Vec::new());
        }
        rt.eval::<()>(&calls).unwrap();
        assert!(rt.errors().is_empty(), "{caller}: {:?}", rt.errors());
        let ordered: Vec<EntityId> = rt.take_commands().into_iter().flat_map(|c| match c.kind {
            CommandKind::Order(order) | CommandKind::ScriptOrder(order) => match order {
                Order::Stop { units } | Order::Alert { units, .. } | Order::Scout { units } | Order::Mine { units, .. }
                | Order::Special { units, .. } | Order::Autonomy { units, .. } => units,
                other => panic!("{caller}: unexpected order {other:?}"),
            },
            other => panic!("{caller}: not an order: {other:?}"),
        }).collect();
        if caller == "gateway" || caller == "dying" {
            assert!(ordered.is_empty(), "a non-craft or dying unit takes no order: {ordered:?}");
        } else {
            let id = if caller == "post" { post } else { ship };
            // The autonomy orders are two each (the level, then Stop).
            assert_eq!(ordered.len(), 2 * forms.len() + 4, "{caller}: {ordered:?}");
            assert!(ordered.iter().all(|&u| u == id), "{caller}: {ordered:?}");
        }
        assert!(rt.unsupported().is_empty(), "{caller}: {:?}", rt.unsupported());
    }
    // With a number, Mine targets the unit itself.
    let mut rt = MissionRuntime::from_source_with("missions/T.lua", "EntityFinder():findOne('shuttle'):giveOrder(Order.Mine, 1)", 1, cfg.clone());
    let mine: Vec<_> = rt.take_commands().into_iter().map(|c| c.kind).collect();
    assert!(matches!(&mine[..], [CommandKind::Order(Order::Mine { units, node }) | CommandKind::ScriptOrder(Order::Mine { units, node })] if units == &[ship] && *node == ship), "{mine:?}");
    // A nil second argument is the object form, which the engine does not limit to craft: on a
    // non-craft caller `Go` with nil is still counted, as on a craft.
    let mut rt = MissionRuntime::from_source_with("missions/T.lua", "EntityFinder():findOne('gateway'):giveOrder(Order.Go, nil)", 1, cfg);
    assert!(rt.take_commands().is_empty());
    assert_eq!(rt.unsupported(), [("giveOrder Go: no point".to_owned(), 1)]);
}

/// Roots (#2028 C2): MMM hands the engine's command the point, object or path as given; scout,
/// search and destroy and repair ignore it, an attack toward a point is a point attack, the warp
/// forms of Go ask for warp, and Go and Patrol fly a `Path`.
#[test]
fn give_order_passes_the_target_kind_the_engine_command_reads() {
    let mut g = game(
        r#"
        local f = EntityFinder()
        local hero, foe = f:findOne('hero'), f:findOne('foe')
        hero:giveOrder(Order.Scout, Vector(1, 0, 2))
        hero:giveOrder(Order.SearchAndDestroy, foe)
        hero:giveOrder(Order.SearchAndDestroy)
        hero:giveOrder(Order.Repair)
        hero:giveOrder(Order.Attack, Vector(10, 0, 20))
        hero:giveOrder(Order.GoWarp, Vector(30, 0, 40))
        local p = Path('c2_route')
        p:append(Vector(100, 0, 0)); p:append(Vector(200, 0, 0))
        hero:giveOrder(Order.GoWarp, p)
        hero:giveOrder(Order.Patrol, p)
        hero:giveOrder(Order.Go, Path('c2_nothing'))
        "#,
    );
    let orders: Vec<_> = g.rt.take_commands().into_iter().map(|c| match c.kind {
        CommandKind::Order(order) | CommandKind::ScriptOrder(order) => order,
        other => panic!("not an order: {other:?}"),
    }).collect();
    let v = |x: i32, z: i32| Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::from_int(z) };
    let units = vec![HERO];
    assert_eq!(
        orders,
        [
            Order::Scout { units: units.clone() },
            Order::SearchAndDestroy { units: units.clone() },
            Order::SearchAndDestroy { units: units.clone() },
            Order::Repair { units: units.clone(), yard: None },
            Order::AttackPoint { units: units.clone(), at: v(10, 20) },
            Order::MoveWarp { units: units.clone(), to: v(30, 40), queue: false, mode: None },
            Order::MoveWarp { units: units.clone(), to: v(100, 0), queue: false, mode: None },
            Order::Move { units: units.clone(), to: v(200, 0), queue: true, mode: None },
            Order::Patrol { units, points: vec![v(100, 0), v(200, 0)] },
        ]
    );
    // A path with no points gives nothing and is counted.
    assert_eq!(g.rt.unsupported(), [("giveOrder Go: path without points".to_owned(), 1)]);
}

#[test]
fn immediate_cloak_and_explode_become_script_edits_on_a_spawned_ship() {
    let content = Arc::new(sta_sim::specials::fixture::db());
    let mut g = game_in(
        r#"
        Entity.add('fx_cloaker', 1, Vector(0, 0, 500))
        SPAWNED = Entity.add('fx_cloaker', 1, Vector(0, 0, 800))
        SPAWNED:immediateCloak()
        local foe = EntityFinder():findOne('foe')
        foe:immediateCloak()
        "#,
        false,
        content,
    );
    let first = g.rt.take_commands();
    // Two spawn requests; the ship without a device queues nothing, the pending one waits.
    assert_eq!(first.len(), 2, "{first:?}");
    assert!(first.iter().all(|c| matches!(c.kind, CommandKind::Edit(Edit::SpawnRequest { .. }))));
    let out = g.sim.step(&first);
    let mut cmds = Vec::new();
    g.rt.think(&out.view, &out.events, &mut cmds);
    let spawned: u32 = g.rt.eval("return SPAWNED.id").unwrap();
    // Not an owner's order: the engine routine runs for the script, unchecked.
    assert!(
        matches!(cmds.as_slice(), [c] if c.player == PlayerId::SCRIPT
            && c.kind == CommandKind::Edit(Edit::ImmediateCloak(EntityId(spawned)))),
        "{cmds:?}"
    );
    g.rt.eval::<()>("EntityFinder(function(e) return e.odf == 'fx_cloaker.odf' end):findOne():immediateCloak()").unwrap();
    let found = g.rt.take_commands();
    assert!(matches!(found.as_slice(), [c] if matches!(c.kind, CommandKind::Edit(Edit::ImmediateCloak(_)))), "{found:?}");
    let out = g.sim.step(&[cmds, found].concat());
    assert!(!out.events.iter().any(|e| matches!(e, SimEvent::Rejected { .. })));
    assert!(out.view.units.iter().filter(|u| u.flags.contains(sta_sim::view::UnitFlags::CLOAKED)).count() == 2);
    g.rt.think(&out.view, &out.events, &mut Vec::new());
    assert!(g.rt.eval::<bool>("return SPAWNED.cloaked").unwrap());
    // `canCloak` reads the ability check alone: a device and its cost, whatever the state.
    assert!(g.rt.eval::<bool>("return SPAWNED.canCloak").unwrap());
    assert!(!g.rt.eval::<bool>("return EntityFinder():findOne('hero').canCloak").unwrap());

    // `explode()` destroys the craft at once, as the A2 `ExplodeNow` call does.
    g.rt.eval::<()>("SPAWNED:explode()").unwrap();
    let cmds = g.rt.take_commands();
    assert!(matches!(cmds.as_slice(), [c] if c.kind == CommandKind::Edit(Edit::Kill(EntityId(spawned)))), "{cmds:?}");
    assert!(g.rt.unsupported().is_empty(), "{:?}", g.rt.unsupported());
}

#[test]
fn cloaked_reads_true_while_engaging_cloaked_and_decloaking() {
    // The engine's "is cloaked" test is true in every cloak state, not only once fully cloaked
    // (read from the Roots MMM loader, static).
    use sta_sim::view::CloakPhase;
    let content = Arc::new(sta_sim::specials::fixture::db());
    let mut g = game_in("SPAWNED = Entity.add('fx_cloaker', 1, Vector(0, 0, 800))", false, content);
    let first = g.rt.take_commands();
    let out = g.sim.step(&first);
    g.rt.think(&out.view, &out.events, &mut Vec::new());
    let id = EntityId(g.rt.eval::<u32>("return SPAWNED.id").unwrap());
    assert!(!g.rt.eval::<bool>("return SPAWNED.cloaked").unwrap());
    let step = |g: &mut Game, script: &str| {
        g.rt.eval::<()>(script).unwrap();
        let cmds = g.rt.take_commands();
        let out = g.sim.step(&cmds);
        g.rt.think(&out.view, &out.events, &mut Vec::new());
        (out.view.cloak_of(id).map(|r| r.phase), g.rt.eval::<bool>("return SPAWNED.cloaked").unwrap())
    };
    assert_eq!(step(&mut g, "SPAWNED:cloak()"), (Some(CloakPhase::Engaging), true));
    let mut last = (None, false);
    for _ in 0..60 {
        last = step(&mut g, "");
    }
    assert_eq!(last, (Some(CloakPhase::Cloaked), true));
    assert!(step(&mut g, "SPAWNED:decloak()").1, "true once the decloak is ordered");
    assert_eq!(step(&mut g, "").0, Some(CloakPhase::Disengaging), "the decloak runs");
    assert!(g.rt.eval::<bool>("return SPAWNED.cloaked").unwrap(), "true while decloaking");
    for _ in 0..60 {
        last = step(&mut g, "");
    }
    assert_eq!(last, (None, false));
}

#[test]
fn an_unbound_entity_method_is_reported_as_unsupported() {
    // Nil, as on the loader's objects: a call of it raises.
    let mut g = game(
        r#"
        local hero = EntityFinder():findOne('hero')
        CALLED = pcall(function() hero:noSuchMethod() end)
        AGAIN = pcall(function() hero:noSuchMethod() end)
        "#,
    );
    assert!(!g.global::<bool>("CALLED") && !g.global::<bool>("AGAIN"));
    assert!(g.rt.take_commands().is_empty());
    assert_eq!(g.rt.unsupported(), [("stub field entity.noSuchMethod".to_owned(), 2)]);
}

/// A member the loader's objects have and STA64 does not bind yet keeps the stand-in, so a script that
/// calls it goes on; a name the loader does not have either reads nil. Both are counted.
#[test]
fn an_unbound_member_of_the_loaders_own_list_does_not_stop_a_script() {
    let g = game(
        r#"
        local hero = EntityFinder():findOne('hero')
        OWN = pcall(function() hero:home() end)
        OWN_READ = hero.home ~= nil
        NEITHER = pcall(function() hero:noSuchMethod() end)
        NEITHER_READ = hero.noSuchField == nil
        "#,
    );
    assert!(g.global::<bool>("OWN") && g.global::<bool>("OWN_READ"), "the loader's own member: the stand-in");
    assert!(!g.global::<bool>("NEITHER") && g.global::<bool>("NEITHER_READ"), "no member of the loader: nil");
    assert_eq!(
        g.rt.unsupported(),
        [("stub field entity.home".to_owned(), 2), ("stub field entity.noSuchField".to_owned(), 1), ("stub field entity.noSuchMethod".to_owned(), 1)],
    );
}

#[test]
fn monitor_on_destroy_fires_once() {
    let mut g = game(
        r#"
        FIRED, WHO, OWNER = 0, nil, nil
        local foe = EntityFinder():findOne('foe')
        M = Monitor()
        M:hook(Monitor.Destroyed, foe, function(dead)
          FIRED = FIRED + 1; WHO = dead.id; OWNER = dead.odf; VALID = dead.valid
        end)
        Monitor.timer(3, function() foe:remove() end)
        "#,
    );
    g.run(60);
    assert_eq!(g.global::<i64>("FIRED"), 0);
    g.run(120);
    assert_eq!(g.global::<i64>("FIRED"), 1);
    assert_eq!(g.global::<u32>("WHO"), FOE.0);
    assert!(!g.global::<bool>("VALID"));
    assert!(g.seen.iter().any(|e| matches!(e, SimEvent::Destroyed { id, .. } if *id == FOE)));
    g.run(60);
    assert_eq!(g.global::<i64>("FIRED"), 1);
    assert_eq!(g.global::<String>("M.state"), "Stopped");
}

#[test]
fn monitor_on_destroy_fires_when_combat_kills() {
    let mut g = game(
        r#"
        FIRED = 0
        local f = EntityFinder()
        local hero, foe = f:findOne('hero'), f:findOne('foe')
        Monitor.destroyed(foe, function() FIRED = FIRED + 1 end)
        hero:giveOrder(Order.Attack, foe)
        "#,
    );
    g.run(3000);
    assert!(g.view.unit(FOE).is_none(), "foe survived");
    assert_eq!(g.global::<i64>("FIRED"), 1);
}

#[test]
fn monitor_enters_fires_for_newcomers_only() {
    let mut g = game(
        r#"
        ENTERED = {}
        local hero, sent = EntityFinder():findOne('hero'), false
        -- hero starts at x=-1000: outside this ball; foe (-700) is inside.
        M = Monitor()
        M:hook(Monitor.Enters, Vector(-700, 0, 0), 120, function(u) ENTERED[#ENTERED + 1] = u.id end)
        MMM.register(function()
          if not sent then sent = true; hero:giveOrder(Order.Go, Vector(-700, 0, 100)) end
        end)
        "#,
    );
    g.run(600);
    let ids: Vec<u32> = g.global("ENTERED");
    assert_eq!(ids, [HERO.0], "{:?}", g.pos(HERO));
}

#[test]
fn monitor_timer_once_and_repeating_stop_and_unhook() {
    let mut g = game(
        r#"
        ONCE, EVERY, STOPPED = 0, 0, 0
        Monitor.timer(2, function() ONCE = ONCE + 1 end)
        Monitor.timer(1, function() EVERY = EVERY + 1 end, true)
        local m = Monitor()
        m:hook(Monitor.Timer, 3, function() STOPPED = STOPPED + 1 end)
        HOOKS = m.hooks
        m:stop()
        STATE = m.state
        BAD = Monitor()
        BAD:hook('Nonsense', 1)
        "#,
    );
    g.run(5 * 30 + 1);
    assert_eq!(g.global::<i64>("ONCE"), 1);
    assert_eq!(g.global::<i64>("EVERY"), 5);
    assert_eq!(g.global::<i64>("STOPPED"), 0);
    assert_eq!(g.global::<i64>("HOOKS"), 1);
    assert_eq!(g.global::<String>("STATE"), "Stopped");
    assert_eq!(g.rt.unsupported(), [("Monitor:hook Nonsense".to_owned(), 1)]);
}

#[test]
fn monitor_stop_all_and_error_isolation() {
    let mut g = game(
        r#"
        N, E = 0, 0
        Monitor.timer(1, function() N = N + 1 end, true)
        Monitor.timer(1, function() E = E + 1; error('boom') end, true)
        MMM.register(function(t) if t >= 3.5 then Monitor.stopAll() end end)
        "#,
    );
    for _ in 0..(5 * 30) {
        let mut out = Vec::new();
        g.rt.think(&g.view, &g.events, &mut out);
        let o = g.sim.step(&out);
        g.view = o.view;
        g.events = o.events;
    }
    assert_eq!(g.global::<i64>("N"), 3);
    assert_eq!(g.global::<i64>("E"), 3);
    assert_eq!(g.rt.errors().len(), 3);
    assert!(g.rt.errors()[0].contains("boom"));
}

#[test]
fn objectives_add_complete_fail() {
    let mut g = game(
        r#"
        local list = Objectives.objectives
        A = list:add('Destroy the foe')
        B = list:add{ title = 'Protect the hero', description = 'Do not lose it' }
        C = Objectives.objectives:add('Third')
        BEFORE = A.state
        A:complete()
        C:fail()
        B.description = 'changed'
        COUNT, COUNT2, LEN = Objectives.count, list.count, #list
        VISIBLE = Objectives.visible
        Objectives.visible = false
        TITLE = list:get(2).title
        STATES = A.state .. B.state .. C.state
        Objectives.load('whatever.obj')
        "#,
    );
    g.run(2);
    assert_eq!(g.global::<String>("BEFORE"), "active");
    assert_eq!((g.global::<i64>("COUNT"), g.global::<i64>("COUNT2"), g.global::<i64>("LEN")), (3, 3, 3));
    assert!(g.global::<bool>("VISIBLE"));
    assert_eq!(g.global::<String>("TITLE"), "Protect the hero");
    assert_eq!(g.global::<String>("STATES"), "completeactivefailed");
    let o = g.rt.objectives();
    assert_eq!(o.len(), 3);
    assert_eq!(o[0].state, ObjectiveState::Complete);
    assert_eq!(o[1].state, ObjectiveState::Active);
    assert_eq!(o[1].description, "changed");
    assert_eq!(o[2].state, ObjectiveState::Failed);
    assert_eq!((o[0].id, o[1].id, o[2].id), (1, 2, 3));
}

#[test]
fn player_relations_and_overrides() {
    let mut g = game(
        r#"
        local p0, p1 = Player(0), Player.get(1)
        R01, R10, SELF = p0:getRelation(p1), p1:getRelation(0), p0:getRelation(p0)
        p0:setRelation(p1, Relation.Ally)
        R01B, R10B = p0:getRelation(1), p1:getRelation(p0)
        p1:setRelation(p0, Relation.Neutral)
        R10C = p1:getRelation(p0)
        NAME, NUM, LOCAL = p0.name, p1.number, Game.localPlayer.number
        EQ = (Player(1) == p1) and (Player(0) ~= p1)
        OWNER_IS_P0 = EntityFinder():findOne('hero').player == p0
        p0:loadAIP('whatever.aip')
        -- A name the loader's player does not have reads nil ([`super::handle_fields::unbound`]).
        UNKNOWN = p0.nothingHere == nil
        "#,
    );
    g.run(1);
    assert!(g.global::<bool>("UNKNOWN"));
    assert_eq!(g.global::<String>("R01"), "Enemy");
    assert_eq!(g.global::<String>("R10"), "Enemy");
    assert_eq!(g.global::<String>("SELF"), "Ally");
    assert_eq!(g.global::<String>("R01B"), "Ally");
    assert_eq!(g.global::<String>("R10B"), "Enemy");
    assert_eq!(g.global::<String>("R10C"), "Neutral");
    assert_eq!(g.global::<String>("NAME"), "Player 0");
    assert_eq!((g.global::<u8>("NUM"), g.global::<u8>("LOCAL")), (1, 0));
    assert!(g.global::<bool>("EQ") && g.global::<bool>("OWNER_IS_P0"));
    assert_eq!(g.rt.relation(PlayerId(0), PlayerId(1)), Relation::Ally);
    assert_eq!(g.rt.relation(PlayerId(1), PlayerId(0)), Relation::Neutral);
}

#[test]
fn resources_read_and_edit() {
    let mut g = game(
        r#"
        local p, done = Player(0), false
        MMM.register(function()
          if not done then done = true; p.resources.metal = 500; p.resources.dilithium = 40; p.resources.bogus = 1 end
          METAL = p.resources.metal
        end)
        "#,
    );
    g.run(5);
    assert_eq!(g.global::<f64>("METAL"), 500.0);
    assert_eq!(g.view.player(PlayerId(0)).unwrap().resources[0].to_f32(), 40.0);
    assert_eq!(g.rt.unsupported(), [("resources.bogus = x".to_owned(), 1)]);
}

#[test]
fn game_mission_and_print() {
    let mut g = game(
        r#"
        print('hello', 1)
        MMM.register(function(t) TIME = Game.time; SEED = Game.seed; SLOT = Game.localSlot; Mission.finish(true) end)
        "#,
    );
    g.run(30);
    assert!(g.rt.finished());
    assert_eq!(g.rt.log(), ["hello\t1"]);
    assert_eq!(g.global::<f64>("TIME"), 29.0 / 30.0);
    assert_eq!((g.global::<i64>("SEED"), g.global::<i64>("SLOT")), (1, 0));
}

#[test]
fn vector_arithmetic() {
    let g = game(
        r#"
        local a, b = Vector(1, 2, 3), Vector(4, 6, 3)
        local s, d, m = a + b, b - a, a * 2
        S = s.x .. ',' .. s.y .. ',' .. s.z
        D = (b - a).length
        M = m.z
        DOT = a:dot(b)
        EQ = (a == Vector(1, 2, 3))
        "#,
    );
    assert_eq!(g.global::<String>("S"), "5,8,6");
    assert_eq!(g.global::<f64>("D"), 5.0);
    assert_eq!(g.global::<f64>("M"), 6.0);
    assert_eq!(g.global::<f64>("DOT"), 4.0 + 12.0 + 9.0);
    assert!(g.global::<bool>("EQ"));
}

#[test]
fn same_script_same_commands() {
    let src = r#"
        local f = EntityFinder()
        MMM.register(function(t)
          for _, e in ipairs(f:find({ player = 0 })) do
            e:giveOrder(Order.Go, Vector(math.random(-500, 500), 0, math.random(-500, 500)))
          end
        end)
        "#;
    let cmds = |()| {
        let mut g = game(src);
        let mut all = Vec::new();
        for _ in 0..30 {
            let mut out = Vec::new();
            g.rt.think(&g.view, &[], &mut out);
            all.extend(out);
        }
        all
    };
    assert_eq!(cmds(()), cmds(()));
}

/// Without a view the finders see nothing and nothing errors.
#[test]
fn empty_world_is_safe() {
    let mut rt = MissionRuntime::from_source(
        "missions/T.lua",
        "local e = EntityFinder():findOne('x'); R = e == nil\nMMM.register(function() local n = #EntityFinder():find({}) end)",
        1,
    );
    let mut out = Vec::new();
    for _ in 0..3 {
        rt.think(&WorldView::default(), &[], &mut out);
    }
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    assert!(out.is_empty());
}

#[test]
fn finder_constructor_predicates_filter_and_combine_with_query_filters() {
    let g = game(r#"
        local f = EntityFinder(function(e) return e.player.number == 0 end)
        local function ids(t) local r={} for i,e in ipairs(t) do r[i]=e.id end return table.concat(r, ',') end
        ALL = ids(f:find())
        FRIG = ids(f:find({odf='FX_FRIGATE.ODF'}))
        FIRST = f:findOne().id
        STATIC = ids(EntityFinder.find(function(e) return e.label == 'foe' end))
        BYFILE = EntityFinder():findOne('FX_CRUISER.ODF').id
        RELATION = Player.Relation.Enemy == Relation.Enemy
    "#);
    assert_eq!(g.global::<String>("ALL"), "2,3");
    assert_eq!(g.global::<String>("FRIG"), "3");
    assert_eq!(g.global::<u32>("FIRST"), HERO.0);
    assert_eq!(g.global::<String>("STATIC"), "4");
    assert_eq!(g.global::<u32>("BYFILE"), HERO.0);
    assert!(g.global::<bool>("RELATION"));
}

#[test]
fn finder_predicates_can_reenter_the_api_and_queue_edits() {
    let mut g = game(r#"
        local f = EntityFinder(function(e)
            if e.player.number == 0 then e.hull = 10; return true end
            return false
        end)
        COUNT = #f:find()
    "#);
    assert_eq!(g.global::<u32>("COUNT"), 2);
    assert_eq!(g.rt.take_commands().len(), 2);
    assert!(g.rt.unsupported().is_empty());
}

#[test]
fn finder_predicates_are_isolated_and_errors_remain_visible() {
    let g = game(r#"
        local a = EntityFinder(function(e) return e.label == 'hero' end)
        local b = EntityFinder(function(e) return e.label == 'foe' end)
        A, B = a:findOne().id, b:findOne().id
        OK = pcall(function() EntityFinder(function() error('predicate failed') end):find() end)
        INVALID = pcall(function() EntityFinder(3) end)
        AGAIN = a:findOne().id
    "#);
    assert_eq!(g.global::<u32>("A"), HERO.0);
    assert_eq!(g.global::<u32>("B"), FOE.0);
    // A raising filter counts as passed (MMM's rule): the search completes.
    assert!(g.global::<bool>("OK"));
    // A number is no filter: every entity passes (MMM's constructor, #2028 C5).
    assert!(g.global::<bool>("INVALID"));
    assert_eq!(g.global::<u32>("AGAIN"), HERO.0);
}

#[test]
fn officers_and_crew_assignments_queue_the_typed_edits_and_are_not_counted() {
    let mut g = game("MMM.register(function() Player(0).maxOfficers = 777; Player(0).resources.crew = 321; EntityFinder():find()[2].crew = 5 end)");
    let mut out = Vec::new();
    g.rt.think(&g.view, &g.events, &mut out);
    let edits: Vec<_> = out.iter().filter_map(|c| match &c.kind { CommandKind::Edit(e) => Some(e.clone()), _ => None }).collect();
    assert!(edits.contains(&Edit::MaxOfficers(PlayerId(0), Fixed::from_int(777))), "{edits:?}");
    assert!(edits.contains(&Edit::TeamCrew(PlayerId(0), Fixed::from_int(321))), "{edits:?}");
    assert!(edits.contains(&Edit::UnitCrew(HERO, Fixed::from_int(5))), "{edits:?}");
    let unsupported = g.rt.unsupported();
    assert!(unsupported.iter().all(|(n, _)| !n.contains("maxOfficers") && !n.contains("resources.crew") && !n.contains("Entity.crew")), "{unsupported:?}");
}

#[test]
fn personnel_assignment_edge_cases_are_recorded_not_aborting() {
    let mut g = game("MMM.register(function() local e = EntityFinder():find()[2]; e.crew = nil; e.crew = 0/0; Player(0).maxOfficers = 5; DONE = true end)");
    for _ in 0..3 {
        let mut out = Vec::new();
        g.rt.think(&g.view, &g.events, &mut out);
        let o = g.sim.step(&out);
        g.view = o.view;
        g.events = o.events;
    }
    assert!(g.global::<bool>("DONE"), "the callback was not aborted: {:?}", g.rt.errors());
    let names: Vec<String> = g.rt.unsupported().into_iter().map(|(n, _)| n).collect();
    // A seat with no officer limit takes the script's (SIM-54: a raw write in the original).
    assert!(!names.iter().any(|n| n.contains("Player.maxOfficers")), "{names:?}");
    for want in ["Entity.crew = non-number", "Entity.crew = non-finite"] {
        assert!(names.iter().any(|n| n.contains(want)), "{want} in {names:?}");
    }
    let mut g = game("MMM.register(function() Player(0).maxOfficers = 0/0 end)");
    let mut out = Vec::new();
    g.rt.think(&g.view, &g.events, &mut out);
    assert!(g.rt.errors().iter().any(|e| e.contains("requires a finite number")), "{:?}", g.rt.errors());
}

#[test]
fn entity_shields_is_a_fraction_of_the_maximum_applied_by_the_sim() {
    let mut g = game(
        "MMM.register(function()
            local e = EntityFinder():find()[2]
            e.shields = 0.0
            DONE = true
        end)",
    );
    g.run(3);
    assert!(g.global::<bool>("DONE"));
    assert!(g.rt.unsupported().iter().all(|(n, _)| !n.contains("Entity.shields")));
    let hero = g.sim.units.get(HERO).unwrap();
    assert!(hero.shields.now[0] < hero.shields.max, "{:?}", hero.shields);
}

// ---- SIM-54: attribute assignments, read back at once and applied by the sim ----

#[test]
fn max_hull_is_a_per_unit_clock_that_reads_back_at_once_and_reaches_the_sim() {
    // The Roots idiom: a unit's maxHull as a counter, `x.maxHull = x.maxHull + 1.0`, several times
    // in one hook; the other cruiser-class unit is untouched.
    let mut g = game(
        "MMM.register(function()
            if DONE == true then return end
            local e = EntityFinder():find()[2]
            e.maxHull = 1
            for i = 1, 3 do e.maxHull = e.maxHull + 1.0 end
            SEEN = e.maxHull
            e.hullValue = 7000
            HULL = e.hullValue
            e.name = 'Relay Station'
            NAME = e.name
            e.race = Race.find('fx')
            RACE = e.race
            DONE = true
        end)",
    );
    g.run(3);
    assert!(g.global::<bool>("DONE"));
    assert_eq!(g.global::<f64>("SEEN"), 4.0);
    assert_eq!(g.global::<f64>("HULL"), 7000.0);
    assert_eq!(g.global::<String>("NAME"), "Relay Station");
    assert_eq!(g.global::<String>("RACE"), "fx");
    let hero = g.sim.units.get(HERO).unwrap();
    assert_eq!(hero.hull, [Fixed::from_int(7000), Fixed::from_int(4)]);
    assert_eq!(g.sim.units.get(EntityId(3)).unwrap().hull[1], g.sim.content().unwrap().unit(g.sim.units.get(EntityId(3)).unwrap().def).unwrap().hull);
    assert_eq!(g.view.attrs.names, vec![(HERO, "Relay Station".to_string())]);
    let unsupported = g.rt.unsupported();
    assert!(unsupported.iter().all(|(n, _)| !n.contains("maxHull") && !n.contains("hullValue") && !n.contains("Entity.name")), "{unsupported:?}");
}

#[test]
fn assignments_on_a_unit_added_this_tick_are_held_and_read_back_until_it_lands() {
    let mut g = game(
        "MMM.register(function()
            if DONE == true then return end
            local n = Entity.add('fx_frigate', Player(0), Vector(500, 0, 500))
            n.maxCrew = 20
            n.crew = 12
            n.maxHull = 99
            n.maxShields = 360
            n.shields = 0.5
            n.name = 'Reinforcement'
            n.forward = Vector(1, 0, 0)
            READ = n.maxHull
            NAME = n.name
            DONE = true
        end)",
    );
    g.run(4);
    assert!(g.global::<bool>("DONE"));
    assert_eq!(g.global::<f64>("READ"), 99.0);
    assert_eq!(g.global::<String>("NAME"), "Reinforcement");
    let id = g.sim.units.iter().map(|u| u.id).max().unwrap();
    let u = g.sim.units.get(id).unwrap();
    assert_eq!(u.crew, Some([Fixed::from_int(12), Fixed::from_int(20)]));
    assert_eq!(u.hull[1], Fixed::from_int(99));
    assert_eq!(u.shields.max, Fixed::from_int(360));
    assert!(u.shields.now[0] >= Fixed::from_int(180) && u.shields.now[0] < Fixed::from_int(190), "{:?}", u.shields);
    assert_eq!(u.heading, (Fixed::ONE, Fixed::ZERO));
    assert_eq!(g.view.attrs.names, vec![(id, "Reinforcement".to_string())]);
    let unsupported = g.rt.unsupported();
    assert!(unsupported.iter().all(|(n, _)| !n.contains("pending")), "{unsupported:?}");
}

#[test]
fn shields_on_every_craft_class_object_skip_a_spawn_removed_at_once() {
    // A Roots opening idiom: add a unit, remove it, then set the shields of every object of the
    // engine's craft class, which also holds planets and hidden helper objects.
    let mut g = game(
        "MMM.register(function()
            if DONE == true then return end
            local n = Entity.add('fx_frigate', Player(0), Vector(500, 0, 500))
            Entity.remove(n)
            local all = EntityFinder(function(e) return e:isType(Entity.Type.Craft) end):find()
            COUNT = #all
            for _, v in pairs(all) do v.shields = 1.0 end
            DONE = true
        end)",
    );
    g.run(4);
    assert!(g.global::<bool>("DONE"));
    let after: f64 = g.rt.eval("return #EntityFinder(function(e) return e:isType(Entity.Type.Craft) end):find()").unwrap();
    assert_eq!(g.global::<f64>("COUNT"), after, "the removed spawn is not listed");
    let names: Vec<String> = g.rt.unsupported().into_iter().map(|(n, _)| n).collect();
    assert!(!names.iter().any(|n| n.contains("Entity.shields") || n.contains("pending")), "{names:?}");
    assert!(g.rt.errors().is_empty(), "{:?}", g.rt.errors());
}

#[test]
fn entity_forward_and_omega_queue_sim_edits_and_bad_input_is_recorded() {
    let mut g = game(
        "MMM.register(function()
            local e = EntityFinder():find()[2]
            e.forward = Vector(0, 3, -4)
            e.omega = Vector(0, 0.5, 0)
            e.forward = Vector(0, 5, 0)
            e.forward = Vector(0/0, 0, 1)
            e.omega = 5
            DONE = true
        end)",
    );
    g.run(3);
    assert!(g.global::<bool>("DONE"), "bad input must not abort the callback");
    let hero = g.sim.units.get(HERO).unwrap();
    // y is ignored for the facing; (0, -4) normalised is -z.
    assert_eq!(hero.heading, (sta_core::Fixed::ZERO, -sta_core::Fixed::ONE));
    // The omega edit reached the sim and was accepted; the unit's engines are on, so it changed nothing.
    assert_eq!(hero.omega, sta_core::Fixed::ZERO);
    let names: Vec<String> = g.rt.unsupported().into_iter().map(|(n, _)| n).collect();
    assert!(names.iter().any(|n| n.contains("no horizontal direction")), "{names:?}");
    assert!(names.iter().any(|n| n.contains("Entity.forward = a Vector without finite")), "{names:?}");
    assert!(names.iter().any(|n| n.contains("Entity.omega = non-Vector")), "{names:?}");
    assert!(!names.iter().any(|n| n.contains("simulation rejected")), "{names:?}");
}

#[test]
fn recorded_assignments_keep_the_callback_running_and_name_each_gap() {
    let mut g = game(
        "MMM.register(function()
            local p = Player(0)
            p.race = Race.find('fx'); p.color = Color(1, 0, 0); p.name = 'x'
            local e = EntityFinder():find()[2]
            e.movementAutonomy = 1
            e.specialWeaponAutonomy = 1
            DONE = true
        end)",
    );
    g.run(2);
    assert!(g.global::<bool>("DONE"));
    let names: Vec<String> = g.rt.unsupported().into_iter().map(|(n, _)| n).collect();
    // SIM-54: race and name are applied, not counted, and read back; so are the seat's name and
    // the autonomy levels (#2028 C5) and the seat's colour (#2028 H1), which the simulation keeps.
    assert!(!names.iter().any(|n| n.contains("race") || n.contains("name") || n.contains("Autonomy") || n.contains("color")), "{names:?}");
    let red = [Fixed::ONE, Fixed::ZERO, Fixed::ZERO];
    assert_eq!(g.view.appearance.seat_colour(PlayerId(0)), Some(red));
}

#[test]
fn condition_monitor_and_text_input_callbacks_get_a_hook_object_like_installed_scripts() {
    let mut g = game(
        "seen = {}
        local m = Monitor('done', false, nil, function() return true end, nil)
        m:hook('onDone', MonitorHook.Type.OnTrue, nil, function(monitor, hook)
            seen[#seen+1] = hook.argument; seen[#seen+1] = hook.id
        end, 7)",
    );
    g.run(2);
    assert_eq!(g.global::<i64>("seen[1]"), 7);
    assert_eq!(g.global::<String>("seen[2]"), "onDone");
}

// ---- LUA-13: an end that rests on a gap is blocked, any other stands -------

use crate::runtime::MissionEndState;

/// Ids: 2 hero (p0), 3 wing (p0), 4 foe (p1), 5 far (p1). NoteGap models
/// a failed call with a signature that names two handles.
fn end_state(script: &str) -> MissionEndState {
    let mut g = game_flagged(script);
    g.run(5);
    g.rt.mission_end(g.view.tick)
}

#[test]
fn an_end_with_no_gap_on_its_path_stands_even_with_unsupported_calls_elsewhere() {
    // A gap call on foe (4) and far (5), then a real loss decided on the hero
    // (2) and a count over the hero's team, which has nothing tainted.
    let s = "A2.NoteGap('Special_Attack', 4, 5, 'gtracbm')\nif A2.IsAlive(2) and A2.CountUnits(A2.GetRealTeam(2), 0) > 0 then A2.FailMission(A2.GetTime(), 0) end";
    assert_eq!(end_state(s), MissionEndState::Ended { won: false });
    let s = "A2.NoteGap('Special_Attack', 3, 5, 'gtracbm')\nif A2.IsAlive(2) then A2.SucceedMission(0, 0) end";
    assert_eq!(end_state(s), MissionEndState::Ended { won: true });
}

#[test]
fn an_end_read_off_a_tainted_handle_is_held_back_not_taken_as_clean() {
    let s = "A2.NoteGap('Special_Attack', 3, 5, 'gtracbm')\nif A2.IsAlive(3) then A2.SucceedMission(0, 0) end";
    match end_state(s) {
        MissionEndState::HeldWin(why) => assert!(why.contains("SucceedMission") && why.contains("IsAlive") && why.contains("object 3"), "{why}"),
        other => panic!("{other:?}"),
    }
    // The same on a handle named by a call that is not bound at all.
    let s = "A2.NoteGap('CommandAllShips', 2)\nif A2.IsCompromised(2, 99) then A2.FailMission(0, 0) end";
    assert!(matches!(end_state(s), MissionEndState::Blocked(_)));
}

#[test]
fn a_team_count_is_tainted_only_over_a_team_with_a_tainted_object() {
    // Foe (4) belongs to team B: a count over team B or over any team is read
    // off a gap; a count over the hero's team is not.
    let s = "A2.NoteGap('Special_Attack', 4, 5, 'gtracbm')\nif A2.CountUnits(A2.GetRealTeam(4), 0) > 0 then A2.SucceedMission(0, 0) end";
    assert!(matches!(end_state(s), MissionEndState::HeldWin(_)));
    let s = "A2.NoteGap('Special_Attack', 4, 5, 'gtracbm')\nif A2.CountUnits(-1, 0) > 0 then A2.SucceedMission(0, 0) end";
    assert!(matches!(end_state(s), MissionEndState::HeldWin(_)));
    let s = "A2.NoteGap('Special_Attack', 4, 5, 'gtracbm')\nif A2.CountUnits(A2.GetRealTeam(2), 0) > 0 then A2.SucceedMission(0, 0) end";
    assert_eq!(end_state(s), MissionEndState::Ended { won: true });
}

#[test]
fn a_handle_that_never_existed_blocks_only_after_a_handle_producing_gap() {
    let s = "if not A2.IsAlive(0) then A2.FailMission(0, 0) end";
    assert_eq!(end_state(s), MissionEndState::Ended { won: false });
    // Some other unsupported call changes nothing for it.
    let s = "A2.NoteGap('Special_Attack', 3, 5, 'gtracbm')\nif not A2.IsAlive(0) then A2.FailMission(0, 0) end";
    assert_eq!(end_state(s), MissionEndState::Ended { won: false });
    let s = "A2.NoteGap('BuildObject', 'x')\nif not A2.IsAlive(0) then A2.FailMission(0, 0) end";
    assert!(matches!(end_state(s), MissionEndState::Blocked(_)));
}

/// LUA-21: run `before` for two ticks, then show a view in which FOE is gone, run `after` and
/// give the end state. FOE (4) was alive in the first ticks, so it is a formerly live object.
fn end_state_after_removal(before: &str, after: &str) -> MissionEndState {
    let mut g = game_flagged(before);
    g.run(2);
    let mut v = (*g.view).clone();
    v.units.retain(|u| u.id != FOE);
    let v = Arc::new(v);
    g.rt.think(&v, &[], &mut Vec::new());
    g.rt.eval::<()>(after).unwrap();
    g.rt.mission_end(v.tick)
}

const DEAD_ANSWERS: [&str; 7] = [
    "A2.CountUnitsNearObject({h}, 10, -1, nil) == 0",
    "A2.CountVisibleUnitsNearObject({h}, 10, -1, true, nil) == 0",
    "A2.GetDistance(2, {h}) > 1e29",
    "A2.GetCrew({h}) < 0",
    "A2.GetCurrentHealth({h}) < 0",
    "A2.GetMaxHealth({h}) < 0",
    "A2.GetLocation({h}).x == 0",
];

fn lose_if(cond: &str, h: u32) -> String {
    format!("if {} then A2.FailMission(0, 0) end", cond.replace("{h}", &h.to_string()))
}

#[test]
fn a_dead_handle_answer_on_a_handle_a_failed_call_named_blocks_a_later_end() {
    for cond in DEAD_ANSWERS {
        let (before, after) = ("A2.NoteGap('Special_Attack', 4, 5, 'gtracbm')", lose_if(cond, 4));
        match end_state_after_removal(before, &after) {
            MissionEndState::Blocked(why) => assert!(why.contains("object 4") && why.contains("failed call (Special_Attack)"), "{cond}: {why}"),
            other => panic!("{cond}: {other:?}"),
        }
    }
}

#[test]
fn get_distance_judges_the_second_handle_when_the_first_is_absent() {
    // (absent, tainted): the second handle was named by a failed call and is gone.
    let after = "if A2.GetDistance(77, 4) > 1e29 then A2.FailMission(0, 0) end";
    match end_state_after_removal("A2.NoteGap('Special_Attack', 4, 5, 'gtracbm')", after) {
        MissionEndState::Blocked(why) => assert!(why.contains("object 4"), "{why}"),
        other => panic!("{other:?}"),
    }
    // (absent, formerly live and clean): the end stands.
    assert_eq!(end_state_after_removal("", after), MissionEndState::Ended { won: false });
}

#[test]
fn a_dead_handle_answer_on_a_formerly_live_object_is_clean_and_the_end_stands() {
    for cond in DEAD_ANSWERS {
        // No gap at all, and a gap on other objects: the destroyed object answers as the original does.
        for before in ["", "A2.NoteGap('Special_Attack', 3, 5, 'gtracbm')"] {
            let after = lose_if(cond, 4);
            assert_eq!(end_state_after_removal(before, &after), MissionEndState::Ended { won: false }, "{cond} / {before}");
        }
    }
}

#[test]
fn a_dead_handle_answer_on_a_handle_missing_because_of_a_gap_blocks_only_after_a_handle_producing_gap() {
    for cond in DEAD_ANSWERS {
        let after = lose_if(cond, 77);
        assert_eq!(end_state(&after), MissionEndState::Ended { won: false }, "{cond}");
        let gap = format!("A2.NoteGap('BuildObject', 'x')\n{after}");
        assert!(matches!(end_state(&gap), MissionEndState::Blocked(_)), "{cond}");
    }
}

#[test]
fn a_read_after_the_end_call_does_not_block_it_and_the_last_call_wins() {
    let s = "A2.FailMission(0, 0)\nA2.NoteGap('Special_Attack', 3, 5, 'gtracbm')\nlocal _ = A2.IsAlive(3)";
    assert_eq!(end_state(s), MissionEndState::Ended { won: false });
    // Reads never clear: a call after a tainted read is blocked, whatever it is.
    let s = "A2.NoteGap('Special_Attack', 3, 5, 'gtracbm')\nlocal _ = A2.IsAlive(3)\nA2.FailMission(0, 0)\nA2.SucceedMission(0, 0)";
    match end_state(s) {
        MissionEndState::HeldWin(why) => assert!(why.contains("SucceedMission"), "{why}"),
        other => panic!("{other:?}"),
    }
    // Two clean calls: the last one decides.
    assert_eq!(end_state("A2.FailMission(0, 0)\nA2.SucceedMission(0, 0)"), MissionEndState::Ended { won: true });
    assert_eq!(end_state("A2.SucceedMission(0, 0)\nA2.FailMission(0, 0)"), MissionEndState::Ended { won: false });
}

#[test]
fn a_raising_read_and_a_non_handle_integer_are_judged_apart() {
    // IsShipAliveAndOffMap has no data: its answer is a guess, so it is a tainted read.
    let s = "pcall(A2.IsShipAliveAndOffMap, 3)\nif A2.IsAlive(2) then A2.SucceedMission(0, 0) end";
    assert!(matches!(end_state(s), MissionEndState::HeldWin(_)));
    // A failed call whose first integer is no object (an objective index) taints nothing.
    let s = "pcall(A2.Special_Attack, 900, 901, 'gtracbm')\nif A2.CountUnits(A2.GetRealTeam(4), 0) > 0 then A2.SucceedMission(0, 0) end";
    assert_eq!(end_state(s), MissionEndState::Ended { won: true });
}

#[test]
fn a_gap_that_changes_who_fights_taints_every_later_read() {
    // A world-effect gap with no object, then a win decided on a healthy hero.
    let s = "A2.NoteGap('SetPerceivedTeam')\nif A2.IsAlive(2) then A2.SucceedMission(0, 0) end";
    assert!(matches!(end_state(s), MissionEndState::HeldWin(_)));
}

#[test]
fn a_raised_command_all_ships_is_a_world_effect_gap() {
    // Orders for many craft that did not go out (one of the engine's own commands): later reads are tainted.
    let s = "pcall(A2.CommandAllShips, 10, 0, nil, false, false)\nif A2.IsAlive(2) then A2.SucceedMission(0, 0) end";
    assert!(matches!(end_state(s), MissionEndState::HeldWin(_)));
}

#[test]
fn the_ai_switches_are_no_world_gap_and_block_no_end() {
    // LUA-20: bound, they are no gap; the queries behind an end read nothing from the AI.
    for call in ["DisableAllAITeams()", "EnableAllAITeams()", "ResetStrategyCycle()", "EnableTeam(1)", "DisableTeam(1)", "SetIsAITeam(1, true)"] {
        let s = format!("A2.{call}\nif A2.IsAlive(2) then A2.SucceedMission(0, 0) end");
        assert_eq!(end_state(&s), MissionEndState::Ended { won: true }, "{call}");
        let s = format!("A2.{call}\nif not A2.IsAlive(2) then A2.SucceedMission(0, 0) else A2.FailMission(0, 0) end");
        assert_eq!(end_state(&s), MissionEndState::Ended { won: false }, "{call}");
    }
    // The end queries the stock missions use answer as they do without the call, so the end is the
    // same exact state, not merely "not blocked".
    for query in ["A2.IsCompromised(2, 3)", "A2.CountUnits(A2.GetRealTeam(4), 0) > 0", "A2.CountStations(1) == 0"] {
        let body = format!("if {query} then A2.FailMission(0, 0) else A2.SucceedMission(0, 0) end");
        let plain = end_state(&body);
        assert!(matches!(plain, MissionEndState::Ended { .. }), "{query}: {plain:?}");
        for call in ["DisableAllAITeams()", "EnableAllAITeams()", "ResetStrategyCycle()"] {
            assert_eq!(end_state(&format!("A2.{call}\n{body}")), plain, "{query} after {call}");
        }
    }
}

#[test]
fn a_raised_ai_switch_is_a_gap_call_but_blocks_no_end_by_its_name() {
    // The wrapper treats a call that raises (wrong arity, wrong type) as a gap call. None of the
    // switches is a world effect, so no later read is tainted; and a team number taints no handle
    // (these three take a team first).
    for call in ["pcall(A2.DisableAllAITeams, 1)", "pcall(A2.EnableTeam, 'x')", "pcall(A2.DisableTeam, 3, 3)", "pcall(A2.SetIsAITeam, 3, 1)", "pcall(A2.ResetStrategyCycle, true)"] {
        // The call must really raise: the script ends only through the `not ok` branch, and a
        // call that returned normally leaves the mission running.
        let raised = format!("local ok, err = {call}\nif not ok and string.find(tostring(err), 'requires', 1, true) and A2.IsAlive(3) then A2.SucceedMission(0, 0) end");
        assert_eq!(end_state(&raised), MissionEndState::Ended { won: true }, "{call} raises, and a raise blocks no end");
        let s = format!("{call}\nif A2.IsAlive(3) then A2.SucceedMission(0, 0) end");
        assert_eq!(end_state(&s), MissionEndState::Ended { won: true }, "{call}");
    }
}

#[test]
fn a_gap_that_is_not_a_world_effect_taints_no_unrelated_read() {
    let s = "A2.NoteGap('CollisionPrevention', 1)\nif A2.IsAlive(2) then A2.SucceedMission(0, 0) end";
    assert_eq!(end_state(s), MissionEndState::Ended { won: true });
}

/// #1435: a rule that fires every tick calls the end again each tick with the time of that tick. The end must
/// not be pushed out for good: it is due once time is past the end that stood when the tick began.
#[test]
fn an_end_called_again_every_tick_with_the_current_time_ends_a_tick_later() {
    let call = |what: &str, time: &str| format!("Monitor('again', false, nil, function() A2.{what}({time}, 0) return false end, nil)");
    let mut g = game_flagged(&call("SucceedMission", "A2.GetTime()"));
    g.run(5);
    assert_eq!(g.rt.mission_end(g.view.tick), MissionEndState::Ended { won: true }, "called again at every tick, due on the next");
    // The same for a loss, and the outcome latches.
    let mut g = game_flagged(&call("FailMission", "A2.GetTime()"));
    g.run(4);
    assert_eq!(g.rt.mission_end(g.view.tick), MissionEndState::Ended { won: false });
    g.run(3);
    assert_eq!(g.rt.mission_end(g.view.tick), MissionEndState::Ended { won: false }, "an ended mission stays ended");
    // A time still ahead is pushed out by every call, as the original pushes it: it never comes due while re-called.
    let mut g = game_flagged(&call("SucceedMission", "A2.GetTime() + 100"));
    g.run(6);
    assert_eq!(g.rt.mission_end(g.view.tick), MissionEndState::Pending);
}

/// #1435: the shape of the won mission that did not end: an object the view showed is gone (FOE here),
/// the script removes it again (the call raises: it is not alive), and later a team-wide count decides the win.
const COUNT_WIN: &str = "if A2.CountUnits(-1, 0) > 0 then A2.SucceedMission(0, 0) end";

#[test]
fn a_call_on_an_object_that_is_already_gone_blocks_no_win() {
    // The failed call names a formerly live object that is gone: no effect was lost, the win stands.
    let after = format!("pcall(A2.RemoveObject, 4)\n{COUNT_WIN}");
    assert_eq!(end_state_after_removal("", &after), MissionEndState::Ended { won: true });
    // A loss decided by a count the same way.
    let after = "pcall(A2.RemoveObject, 4)\nif A2.CountUnits(-1, 0) > 0 then A2.FailMission(0, 0) end";
    assert_eq!(end_state_after_removal("", after), MissionEndState::Ended { won: false });
    // Repeated, the same.
    let after = format!("pcall(A2.RemoveObject, 4)\npcall(A2.RemoveObject, 4)\n{COUNT_WIN}");
    assert_eq!(end_state_after_removal("", &after), MissionEndState::Ended { won: true });
}

#[test]
fn only_the_removal_of_a_gone_object_is_skipped_every_other_call_naming_it_still_taints() {
    // The allow list is closed (`GONE_OBJECT_OK`): an edit, a call this code does not know, or an attack naming the
    // gone object holds back a team-wide count, by default.
    // (The cloak calls and the plain setters such as `SetRealTeam` and `SetSpecialEnergy` return
    // silently on a gone object, as the engine's do, so they no longer serve as the raising edit here.)
    for call in ["A2.NoteGap('SomeCallNobodyKnows', 4)", "A2.NoteGap('SetCurrentHealth', 4, 1)", "A2.NoteGap('Special_Attack', 4, 5, 'gtracbm')"] {
        let after = format!("{call}\n{COUNT_WIN}");
        assert!(matches!(end_state_after_removal("", &after), MissionEndState::HeldWin(_)), "{call}");
    }
}

#[test]
fn a_failed_presentation_call_taints_nothing_and_an_order_on_the_same_object_still_does() {
    // #1445: a camera shot or a title that fails on a live object changes no object, so a later
    // team-wide count still decides the end.
    for call in ["A2.NoteGap('CineractiveShot', 4, 4)", "A2.NoteGap('ShowTitle', 4)", "A2.NoteGap('CenterCamera', 4)"] {
        assert_eq!(end_state_after_removal(call, COUNT_WIN), MissionEndState::Ended { won: true }, "{call}");
    }
    // The real binding raising on the gone object: the same.
    let after = format!("pcall(A2.CineractiveShot, 4, 4)\n{COUNT_WIN}");
    assert_eq!(end_state_after_removal("", &after), MissionEndState::Ended { won: true });
    // A call that holds a step or orders the object is not on the list.
    for call in ["A2.NoteGap('CineractiveStart', 4)", "A2.NoteGap('SetCommandWhatWhoParamVO', 4, 37, 5, 2, false)"] {
        assert!(matches!(end_state_after_removal(call, COUNT_WIN), MissionEndState::HeldWin(_)), "{call}");
    }
}

#[test]
fn a_call_that_failed_on_a_live_or_dying_object_still_blocks_a_team_count() {
    // Alive when the call fails (a real gap): blocked, though the object is gone by the time of the end.
    let after = COUNT_WIN.to_owned();
    match end_state_after_removal("A2.NoteGap('Special_Attack', 4, 5, 'gtracbm')", &after) {
        // The reason names the kind of call the end rests on (#1445).
        MissionEndState::HeldWin(why) => assert!(why.contains("failed call (Special_Attack)"), "{why}"),
        other => panic!("{other:?}"),
    }
    // A dying object is still in the view: the refused call taints it with its owner.
    let mut g = game_flagged("");
    g.run(2);
    let mut v = (*g.view).clone();
    for u in v.units.iter_mut().filter(|u| u.id == FOE) {
        u.flags = u.flags.with(sta_sim::view::UnitFlags::DYING, true);
    }
    let v = Arc::new(v);
    g.rt.think(&v, &[], &mut Vec::new());
    g.rt.eval::<()>(&format!("pcall(A2.RemoveObject, 4, 7)\n{COUNT_WIN}")).unwrap();
    assert!(matches!(g.rt.mission_end(v.tick), MissionEndState::HeldWin(_)), "{:?}", g.rt.mission_end(v.tick));
}

#[test]
fn a_call_that_makes_something_or_changes_who_fights_taints_even_when_it_names_a_gone_object() {
    // Only a removal or an edit OF the gone object is skipped (STA64's own reasoning, INTERIM): a failed spawn or
    // build anchored on it, or a world effect, lost an effect that shows in a team count.
    for call in ["A2.NoteGap('SpawnShip', 4)", "A2.NoteGap('BuildObject', 4)", "A2.NoteGap('SetRelation', 4)"] {
        let after = format!("{call}\n{COUNT_WIN}");
        assert!(matches!(end_state_after_removal("", &after), MissionEndState::HeldWin(_)), "{call}");
    }
}

#[test]
fn an_object_that_is_hidden_or_cloaked_but_alive_still_taints_and_so_does_one_removed_in_the_same_tick() {
    // Hidden or cloaked: still in the sim's own list of units (visibility is separate data), so a failed call taints it.
    let mut g = game_flagged("");
    g.run(2);
    let mut v = (*g.view).clone();
    for u in v.units.iter_mut().filter(|u| u.id == FOE) {
        u.flags = u.flags.with(sta_sim::view::UnitFlags::CLOAKED, true);
    }
    v.visibility = vec![(PlayerId(0), vec![EntityId(2)])];
    let v = Arc::new(v);
    g.rt.think(&v, &[], &mut Vec::new());
    g.rt.eval::<()>(&format!("A2.NoteGap('Special_Attack', 4, 5, 'gtracbm')\n{COUNT_WIN}")).unwrap();
    assert!(matches!(g.rt.mission_end(v.tick), MissionEndState::HeldWin(_)), "{:?}", g.rt.mission_end(v.tick));
    // Removed earlier in the same tick: the view is fixed for the tick and still shows it, so a later failed call taints.
    let s = "A2.RemoveObject(4)\nA2.NoteGap('Special_Attack', 4, 5, 'gtracbm')";
    let mut g = game_flagged(s);
    g.run(2);
    g.rt.eval::<()>(COUNT_WIN).unwrap();
    assert!(matches!(g.rt.mission_end(g.view.tick), MissionEndState::HeldWin(_)), "{:?}", g.rt.mission_end(g.view.tick));
}

#[test]
fn an_end_from_an_earlier_tick_that_is_due_beats_a_call_made_now() {
    // Precedence of the tick-start rule (grade: the original checks before its rules run, read from the executable,
    // static; INTERIM): a win called at one tick is due at the next, and a loss called later at that tick does not
    // replace it first. On the older rule the later call replaced it and nothing was due.
    let script = "local n = 0\nMonitor('p', false, nil, function()\n n = n + 1\n if n == 3 then A2.SucceedMission(A2.GetTime(), 0) end\n if n == 4 then A2.FailMission(A2.GetTime() + 100, 0) end\n return false\nend, nil)";
    let mut g = game_flagged(script);
    // The host scans every tick and the first scan that finds the end due latches it.
    let mut last = MissionEndState::None;
    for _ in 0..8 {
        g.run(1);
        last = g.rt.mission_end(g.view.tick);
        if matches!(last, MissionEndState::Ended { .. }) {
            break;
        }
    }
    assert_eq!(last, MissionEndState::Ended { won: true });
}

// ---- SIM-54: team crew and officer calls with the engine's clamps ----

fn pooled(g: &mut Game) {
    let mut view = (*g.view).clone();
    view.players[0].crew = Some(Fixed::from_int(200));
    view.players[0].officers = [Fixed::from_int(10), Fixed::from_int(100)];
    view.attrs.seats[0].crew_capacity = Some(Fixed::from_int(250));
    view.attrs.seats[0].officer_limit = Some(Fixed::from_int(100));
    g.view = Arc::new(view);
}

#[test]
fn a2_team_calls_return_the_clamped_pool_queue_the_typed_edit_and_stub_the_officer_writes() {
    use sta_sim::command::TeamOp;
    let mut g = game("MMM.register(function()
        POOL = A2.GetTeamCrew(0); ADD = A2.AddCrew(0, 100.0); SET = A2.SetTeamCrew(0, 900.0)
        AO = A2.AddOfficers(0, 5.0); SO = A2.SetOfficers(0, 5.0)
        VAC = A2.GetOfficers(0); CAP = A2.GetOfficerCapacity(0)
        ok, why = pcall(A2.GetMaxCrew, 1)
        MAXCREW_FAILED = not ok
    end)");
    pooled(&mut g);
    let mut out = Vec::new();
    g.rt.think(&g.view, &g.events, &mut out);
    assert!(g.rt.errors().is_empty(), "{:?}", g.rt.errors());
    assert_eq!(g.global::<f64>("POOL"), 200.0);
    assert_eq!(g.global::<f64>("ADD"), 250.0, "clamped to the capacity");
    assert_eq!(g.global::<f64>("SET"), 250.0);
    assert_eq!((g.global::<f64>("AO"), g.global::<f64>("SO")), (0.0, 0.0), "stubs return 0.0");
    assert_eq!((g.global::<f64>("VAC"), g.global::<f64>("CAP")), (90.0, 100.0), "GetOfficers is the vacancies");
    assert!(g.global::<bool>("MAXCREW_FAILED"), "the fake content has no MAX_CREW");
    let edits: Vec<_> = out.iter().filter_map(|c| match &c.kind { CommandKind::Edit(e) => Some(e.clone()), _ => None }).collect();
    assert!(edits.contains(&Edit::TeamPool(PlayerId(0), TeamOp::CrewAddA2, Fixed::from_int(100))), "{edits:?}");
    assert!(edits.contains(&Edit::TeamPool(PlayerId(0), TeamOp::CrewSetA2, Fixed::from_int(900))), "{edits:?}");
    assert_eq!(edits.iter().filter(|e| matches!(e, Edit::TeamPool(..))).count(), 2, "the officer writes change nothing");
}

#[test]
fn roots_max_crew_is_a_raw_capacity_write_and_the_reads_follow_the_view() {
    use sta_sim::command::TeamOp;
    let mut g = game("MMM.register(function()
        Player(0).maxCrew = 400; MAXCREW = Player(0).maxCrew; MAXOFF = Player(0).maxOfficers; CREW = Player(0).resources.crew
    end)");
    pooled(&mut g);
    let mut out = Vec::new();
    g.rt.think(&g.view, &g.events, &mut out);
    assert!(g.rt.errors().is_empty(), "{:?}", g.rt.errors());
    assert_eq!((g.global::<f64>("MAXCREW"), g.global::<f64>("MAXOFF"), g.global::<f64>("CREW")), (250.0, 100.0, 200.0), "reads: capacity, raw limit, pool");
    let edits: Vec<_> = out.iter().filter_map(|c| match &c.kind { CommandKind::Edit(e) => Some(e.clone()), _ => None }).collect();
    assert!(edits.contains(&Edit::TeamPool(PlayerId(0), TeamOp::CapacityRaw, Fixed::from_int(400))), "{edits:?}");
    // Writing the capacity already in force sends nothing.
    let mut g = game("MMM.register(function() Player(0).maxCrew = 250 end)");
    pooled(&mut g);
    let mut out = Vec::new();
    g.rt.think(&g.view, &g.events, &mut out);
    assert!(!out.iter().any(|c| matches!(&c.kind, CommandKind::Edit(Edit::TeamPool(..)))));
}

#[test]
fn finder_object_with_evaluate_selects_through_its_method() {
    // A luabind-style finder class: MMM calls `evaluate(self, entity)` on it.
    let g = game(r#"
        class 'ByLabel'
        function ByLabel:__init(label) self.label = label end
        function ByLabel:evaluate(e) return e.label == self.label end
        FOUND = EntityFinder(ByLabel('foe')):findOne().id
        -- A plain table is a list of filters (#2028 C5): here one object filter.
        LISTED = EntityFinder({ ByLabel('hero') }):findOne().id
        NO_METHOD = pcall(function() EntityFinder({}):find() end)
    "#);
    assert!(g.rt.errors().is_empty(), "{:?}", g.rt.errors());
    assert_eq!(g.global::<u32>("FOUND"), FOE.0);
    assert_eq!(g.global::<u32>("LISTED"), HERO.0);
    // An empty list: no filter, so every entity matches.
    assert!(g.global::<bool>("NO_METHOD"));
}

#[test]
fn loader_settable_fields_do_not_abort_the_hook() {
    let mut g = game(r#"
        MMM.register(function()
            local e = EntityFinder():findOne('hero')
            local other = EntityFinder():findOne('foe')
            e.link = other
            e.expireOnClose = true
            e.deltaRoll = 0.1; e.deltaYaw = 0.2; e.deltaPitch = 0.3
            Player(0).useWormholes = false
            REACHED = true
        end)
    "#);
    let mut out = Vec::new();
    g.rt.think(&g.view, &g.events, &mut out);
    assert!(g.rt.errors().is_empty(), "{:?}", g.rt.errors());
    assert!(g.global::<bool>("REACHED"));
    // Neither craft is a wormhole: no wormhole edit but the team's travel switch.
    let wormholes: Vec<_> = out.iter().filter(|c| matches!(c.kind, CommandKind::Edit(Edit::Wormhole(_)))).collect();
    assert_eq!(wormholes.len(), 1, "{wormholes:?}");
    let unsupported: Vec<String> = g.rt.unsupported().into_iter().map(|(n, _)| n).collect();
    // On a craft the spin weights are plain handle fields (`script_text_tests` has the nebula's).
    assert!(unsupported.iter().all(|n| !n.contains(".delta")), "{unsupported:?}");
}

#[test]
fn color_is_a_bound_value_not_a_stub() {
    let g = game(r#"
        local c = Color(1, 0.5, 0)
        R, G, B = c.r, c.g, c.b
        SAME = Color(1, 0.5, 0) == c
        TEXT = tostring(c)
        BAD = pcall(function() return Color('red') end)
    "#);
    assert!(g.rt.errors().is_empty(), "{:?}", g.rt.errors());
    assert_eq!(g.rt.eval::<(f64, f64, f64)>("return R, G, B").unwrap(), (1.0, 0.5, 0.0));
    assert!(g.global::<bool>("SAME"));
    assert_eq!(g.global::<String>("TEXT"), "1,0.5,0");
    assert!(!g.global::<bool>("BAD"));
    let names: Vec<String> = g.rt.unsupported().into_iter().map(|(n, _)| n).collect();
    assert!(!names.iter().any(|n| n.contains("Color")), "{names:?}");
}

/// Roots: `hullValue` and `maxHull` of a handle that names nothing live read -1.0 (read from the
/// executable, static); a live one reads the view.
#[test]
fn a_dead_handle_reads_minus_one_for_hull_value_and_max_hull() {
    let mut g = game("H = EntityFinder():findOne('foe'); Entity.remove(H)");
    g.run(5);
    assert!(g.view.unit(FOE).is_none(), "the foe was removed");
    let read: (f64, f64) = g.rt.eval("return H.hullValue, H.maxHull").unwrap();
    assert_eq!(read, (-1.0, -1.0));
    let live: (f64, f64) = g.rt.eval("local h = EntityFinder():findOne('hero'); return h.hullValue, h.maxHull").unwrap();
    assert_eq!(live, (800.0, 800.0));
    assert_eq!(g.rt.eval::<f64>("return H.hull").unwrap(), 1.0, "-1 / -1, no guard");
    g.rt.eval::<()>("H.hull = 0.5").unwrap();
    assert!(g.rt.take_commands().is_empty(), "nothing to set on a dead handle");
}

/// Roots `hull` is `hullValue / maxHull`, and `hull = v` sets `hullValue` to `v * maxHull`
/// through the same setter (no destroy at 0, no upper clamp; read from the loader's source).
#[test]
fn hull_is_the_fraction_of_the_maximum_both_ways() {
    let mut g = game("MMM.register(function()
            if DONE == true then return end
            local h = EntityFinder():findOne('hero')
            h.hull = 0.25
            QUARTER = h.hull
            DONE = true
        end)");
    g.run(3);
    assert_eq!(g.global::<f64>("QUARTER"), 0.25, "reads back at once");
    assert_eq!(g.sim.units.get(HERO).unwrap().hull, [Fixed::from_int(200), Fixed::from_int(800)]);
    g.rt.eval::<()>("local h = EntityFinder():findOne('hero'); h.hull = 1.5").unwrap();
    g.run(2);
    assert_eq!(g.sim.units.get(HERO).unwrap().hull[0], Fixed::from_int(1200), "above the maximum is kept");
    g.rt.eval::<()>("local h = EntityFinder():findOne('hero'); h.hull = 0").unwrap();
    g.run(2);
    assert!(g.sim.units.get(HERO).is_some_and(|u| u.hull[0] > Fixed::ZERO), "0 does not destroy it");
    assert!(g.rt.unsupported().iter().all(|(n, _)| !n.contains("hull")), "{:?}", g.rt.unsupported());
}

mod loader_calls;
mod loader_extras;
mod loader_extras_2;
mod loader_l1;
mod class_objects;
mod producers;
mod docks;
mod economy_names;
mod seats_session;
mod world_names;
mod sim_reads;
mod draw_calls;
mod map_nebulae;
mod save_data;

/// A unit the script did not make (a yard's product, a bench spawn) joins the label table with its
/// class `label`, so `findOne` finds it; map units keep their own labels (read from the
/// executables, static; invented names).
#[test]
fn a_unit_made_after_the_start_is_found_by_its_class_label() {
    let fake = sta_content::fake::db();
    let mut b = sta_content::ContentDb::builder().profile(fake.profile()).features(fake.features().clone());
    for w in fake.weapons().cloned() {
        b = b.weapon(w);
    }
    for mut u in fake.units().cloned() {
        if u.odf == "fx_frigate" {
            u.stats.label = Some("built_one".into());
        }
        b = b.unit(u);
    }
    let content = Arc::new(b.build().unwrap());
    let mut g = game_in("", false, content.clone());
    let id = g.sim.units.next_id();
    let spawn = Edit::Spawn { odf: content.key("fx_frigate").unwrap(), player: PlayerId(0), pos: v(500, 500), heading: (Fixed::ZERO, Fixed::ONE) };
    let o = g.sim.step(&[sta_sim::command::Command { player: PlayerId::BENCH, seq: 0, kind: CommandKind::Edit(spawn) }]);
    g.view = o.view;
    g.events = o.events;
    g.run(2);
    assert!(g.rt.labels().contains(&(id, "built_one".to_owned())), "{:?}", g.rt.labels());
    assert_eq!(g.rt.eval::<Option<u32>>("return EntityFinder():findOne('built_one').id").unwrap(), Some(id.0));
    assert!(g.rt.labels().contains(&(EntityId(3), "wing".to_owned())), "a map label stays");
}
