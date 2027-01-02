//! #2050: the Armada II family's idle scouts and computer-player recycling, planned from
//! hand-built views over the fake content (made up for tests: no game data).

use std::sync::Arc;

use sta_content::{ContentDb, Profile};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};
use sta_sim::command::{Command, CommandKind, Order, TradeResource};
use sta_sim::view::{PlayerView, UnitFlags, UnitView, WorldView};

use super::plan::MapConfig;
use super::strategic_map::{MapUnit, Side, StrategicMap};
use super::{Params, SkirmishConfig, SkirmishController, PERIOD};

const ME: PlayerId = PlayerId(0);
const SCOUT: EntityId = EntityId(10);
const YARD: EntityId = EntityId(1);

/// The fake content under `profile`, with `fx_scout` (a frigate whose ODF sets `scout`) and
/// the yard given the recycler flag and an exchange rate of one half.
fn content(profile: Profile) -> Arc<ContentDb> {
    let fake = sta_content::fake::db();
    // Armada I names its craft classes differently.
    let class = if profile == Profile::Sta1Classic { "wingman" } else { "craft" };
    let (defs, _) = sta_content::odf::load_with(
        profile, &Default::default(), &["fx_scout".into()],
        &mut |_, layer| (layer == 0).then(|| format!("classLabel = \"{class}\"\nscout = 1")),
    ).unwrap();
    let raw = Arc::clone(&defs.units().next().unwrap().raw);
    let mut b = ContentDb::builder().profile(profile).features(fake.features().clone());
    for w in fake.weapons() {
        b = b.weapon(w.clone());
    }
    for u in fake.units() {
        let mut u = u.clone();
        if u.odf == "fx_yard" {
            u.repair.recycle_exchange_rate = Some(Fixed::ONE / Fixed::from_int(2));
        }
        if u.odf == "fx_frigate" {
            let mut scout = u.clone();
            scout.odf = "fx_scout".into();
            scout.raw = Arc::clone(&raw);
            b = b.unit(scout);
        }
        b = b.unit(u);
    }
    Arc::new(b.build().unwrap())
}

fn controller(db: &Arc<ContentDb>, instant_action: bool, scout_one_in: u32) -> SkirmishController {
    let cfg = SkirmishConfig {
        player: ME, race: "fx".into(), content: Arc::clone(db), home: Vec3::ZERO,
        enemy_starts: vec![Vec3 { x: Fixed::from_int(5000), ..Vec3::ZERO }], nodes: Vec::new(), map: None, seed: 3,
        params: Params { scout_one_in, ..Params::default() },
    };
    let mut ai = SkirmishController::with_period(cfg, PERIOD);
    ai.instant_action = instant_action;
    ai
}

fn me(dilithium: i32, metal: i32) -> PlayerView {
    PlayerView {
        crew: None, id: ME, team: TeamId(0),
        resources: vec![Fixed::from_int(dilithium), Fixed::ZERO, Fixed::from_int(metal), Fixed::ZERO],
        officers: [Fixed::ZERO; 2], eliminated: false, relations: Vec::new(),
    }
}

fn view(db: &ContentDb, units: &[(u32, &str)]) -> WorldView {
    let unit = |&(id, def): &(u32, &str)| UnitView {
        id: EntityId(id), def: db.key(def).unwrap(), owner: ME, pos: Vec3::ZERO,
        heading: (Fixed::ONE, Fixed::ZERO), speed: Fixed::ZERO, hull: [Fixed::ONE; 2],
        shields: [[Fixed::ZERO; 2]; 4], crew: None, energy: None, autonomy: None,
        flags: UnitFlags::SELECTABLE, progress: None,
    };
    WorldView { units: units.iter().map(unit).collect(), ..WorldView::default() }
}

fn orders_of(out: &[Command], id: EntityId) -> Vec<&Order> {
    out.iter().filter_map(|c| match &c.kind {
        CommandKind::Order(o @ (Order::Scout { units } | Order::Move { units, .. } | Order::Attack { units, .. }))
            if units.contains(&id) => Some(o),
        _ => None,
    }).collect()
}

/// The orders `id` gets over three plans of a base with one scout and three frigates.
fn scout_orders(profile: Profile, instant_action: bool, scout_one_in: u32) -> Vec<Order> {
    let db = content(profile);
    let mut ai = controller(&db, instant_action, scout_one_in);
    let view = view(&db, &[(1, "fx_yard"), (2, "fx_station"), (10, "fx_scout"), (11, "fx_frigate"), (12, "fx_frigate"), (13, "fx_frigate")]);
    let mut all = Vec::new();
    for _ in 0..3 {
        let mut out = Vec::new();
        ai.plan(&view, &me(0, 0), &mut out, true);
        all.extend(orders_of(&out, SCOUT).into_iter().cloned());
    }
    all
}

#[test]
fn an_armada_two_family_scout_that_draws_the_job_scouts_once_and_leaves_the_planner() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::Fo4, Profile::FleetOps4] {
        let orders = scout_orders(profile, true, 1);
        assert!(matches!(orders.as_slice(), [Order::Scout { units }] if units == &[SCOUT]), "{profile:?}: {orders:?}");
    }
}

/// The simulation is told of a drawn scout, which then goes on scouting as special forces.
#[test]
fn a_drawn_scout_is_reserved_and_keeps_its_job() {
    for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::Fo4, Profile::FleetOps4] {
        let db = content(profile);
        let mut ai = controller(&db, true, 1);
        let mut view = view(&db, &[(1, "fx_yard"), (10, "fx_scout"), (11, "fx_frigate")]);
        let mut plan = |view: &WorldView| {
            let mut out = Vec::new();
            ai.plan(view, &me(0, 0), &mut out, true);
            let reserved: Vec<EntityId> = out.iter().filter_map(|c| match c.kind { CommandKind::Reserve(id) => Some(id), _ => None }).collect();
            (reserved, orders_of(&out, SCOUT).len())
        };
        if profile == Profile::Sta1Classic {
            assert!(plan(&view).0.is_empty());
            continue;
        }
        view.attrs.under_way = vec![SCOUT];
        assert_eq!(plan(&view), (vec![], 0), "{profile:?}: on its way to the rally point");
        // Drifting on without anywhere to go is idle.
        (view.attrs.under_way, view.units[1].speed) = (Vec::new(), Fixed::ONE);
        assert_eq!(plan(&view), (vec![SCOUT], 1), "{profile:?}");
        view.attrs.special_forces = vec![SCOUT];
        assert_eq!(plan(&view), (vec![], 0), "{profile:?}: goes on");
        assert!(ai.reserved_ship_counts(SCOUT) && ai.scout_draws.get(&SCOUT) == Some(&true), "{profile:?}");
    }
}

#[test]
fn a_scout_that_loses_the_draw_plays_as_any_ship() {
    // One in a million: the seeded draw does not pick it, and the planner sends it to rally.
    let orders = scout_orders(Profile::Sta2Classic, true, 1_000_000);
    assert!(!orders.is_empty() && orders.iter().all(|o| !matches!(o, Order::Scout { .. })), "{orders:?}");
}

#[test]
fn missions_and_armada_one_have_no_idle_scout_draw() {
    // A mission's computer player (not instant action) and Armada I's planner leave the scout
    // to the ordinary jobs.
    for (profile, instant_action) in [(Profile::Sta2Classic, false), (Profile::Sta1Classic, true)] {
        let orders = scout_orders(profile, instant_action, 1);
        assert!(orders.iter().all(|o| !matches!(o, Order::Scout { .. })), "{profile:?}: {orders:?}");
    }
}

#[test]
fn scout_draws_survive_a_save() {
    use sta_sim::setup::Controller;
    let db = content(Profile::Sta2Classic);
    let mut ai = controller(&db, true, 1);
    let view = view(&db, &[(1, "fx_yard"), (10, "fx_scout")]);
    ai.plan(&view, &me(0, 0), &mut Vec::new(), true);
    let saved = ai.save_state().unwrap();
    let mut restored = controller(&db, true, 1_000_000);
    restored.restore_state(&saved).unwrap();
    assert_eq!(restored.scout_draws, ai.scout_draws);
    assert_eq!(restored.scout_draws.get(&SCOUT), Some(&true));
}

/// Every idle colony ship goes for the nearest planet nobody holds, the later of two for the next one; ships that
/// repair, travel, colonise, break up or are special forces do not. In a skirmish one that can cleanse takes an enemy's planet
/// when no free one is left; a mission's never does.
#[test]
fn idle_colony_ships_go_for_the_nearest_free_planet() {
    use sta_content::def::ColonizeBeamDef;
    use sta_content::{DefRef, Hardpoint, MoveStats, PlanetRole, PopulationRules, Rules, UnitDef, WeaponDef, WeaponKind};
    use sta_sim::colony::ColonyView;
    use sta_sim::view::Relation;
    let n = Fixed::from_int;
    let (free, enemy) = (sta_sim::world::NEUTRAL, PlayerId(1));
    let bounds = (Vec3 { x: n(-4000), y: n(-500), z: n(-4000) }, Vec3 { x: n(4000), y: n(500), z: n(4000) });
    for (profile, instant_action) in [
        (Profile::Sta2Classic, true), (Profile::Fo3, true), (Profile::FleetOps4, true), (Profile::Fo4, true),
        (Profile::Sta2Classic, false), (Profile::Sta1Classic, true),
    ] {
        let mut planet = UnitDef::new("fx_world", "planet");
        planet.planet_role = Some(PlanetRole::Producer);
        planet.planet_colonizable = true;
        planet.planet_max_population = 2;
        let mut beam = WeaponDef::new("fx_settle", "colonybm", WeaponKind::Beam);
        beam.colonize_beam = Some(ColonizeBeamDef { amount: 100, transfer_ticks: 30, duration: 30, energy_cost: Fixed::ZERO });
        let mut ship = UnitDef::new("fx_settler", "colony");
        ship.movement = MoveStats::from_f32(100.0, 1.0, 1.0, 1.0, 0.2);
        ship.hardpoints = ["fx_settle", "fx_cleanse"].map(|weapon| Hardpoint { weapon: DefRef::new(weapon), node: "hp01".into(), arc: None }).to_vec();
        ship.cleansing_weapon = Some("fx_cleanse".into());
        let rules = Rules::default().with_population(PopulationRules { levels: [n(1000), n(2000), n(3000), n(5000)], civilian_rate_modifier: Fixed::ONE });
        let db = Arc::new(ContentDb::builder().profile(profile).features(profile.features())
            .weapon(beam).weapon(WeaponDef::new("fx_cleanse", "colonybm", WeaponKind::Beam)).unit(planet).unit(ship)
            .build().unwrap().with_rules(rules));
        // `threat`: where the strategic map holds one.
        let ask_in = |threat: Option<i32>, edit: &dyn Fn(&mut WorldView)| -> Vec<(u32, u32)> {
            let mut view = view(&db, &[(1, "fx_settler"), (2, "fx_settler"), (3, "fx_world"), (4, "fx_world"), (5, "fx_world"), (6, "fx_world")]);
            for (i, (owner, x)) in [(free, 3000), (free, 1000), (enemy, 100), (ME, 10)].into_iter().enumerate() {
                view.units[i + 2].owner = owner;
                view.units[i + 2].pos.x = n(x);
            }
            let (mut seat, mut other) = (me(0, 0), me(0, 0));
            (seat.relations, other.id) = (vec![(enemy, Relation::Enemy)], enemy);
            view.players = vec![seat, other];
            edit(&mut view);
            let mut out = Vec::new();
            let mut ai = controller(&db, instant_action, 2);
            ai.strategic = threat.map(|x| {
                let mut map = StrategicMap::new(bounds, &MapConfig {
                    threat_resolution: 500, death_resolution: 500, empire_resolution: 500, exploration_resolution: 500, goal_resolution: 500,
                    relaxation_coefficient: Fixed::ZERO, relaxation_cycles: 0,
                }).unwrap();
                map.update(&[MapUnit {
                    side: Side::Other, pos: Vec3 { x: n(x), ..Vec3::ZERO }, station: false, max_hull: n(100), max_shields: Fixed::ZERO,
                    attack_power: Fixed::ONE, intrinsic_value: Fixed::ONE, hook_skips: false,
                }], &[], false, Fixed::ZERO);
                map
            });
            ai.idle_colony_ships(&view, &mut out);
            out.iter().filter_map(|c| match &c.kind {
                CommandKind::Order(Order::Colonize { units, planet }) => Some((units[0].0, planet.0)),
                // To a yard of the simulation's choice, written as planet 0.
                CommandKind::Order(Order::Repair { units, yard: None }) => Some((units[0].0, 0)),
                _ => None,
            }).collect()
        };
        let ask = |edit: &dyn Fn(&mut WorldView)| ask_in(None, edit);
        let label = format!("{profile:?} {instant_action}");
        if profile == Profile::Sta1Classic {
            assert_eq!(ask(&|_| {}), [], "{label}");
            continue;
        }
        assert_eq!(ask(&|_| {}), [(1, 4), (2, 3)], "{label}");
        assert_eq!(ask_in(Some(1000), &|_| {}), [(1, 3), (2, 4)], "{label}: a safe planet before a dangerous one");
        assert_eq!(ask(&|view| view.attrs.special_forces = vec![EntityId(1)]), [(2, 4)], "{label}");
        assert_eq!(ask(&|view| view.attrs.under_way = vec![EntityId(1), EntityId(2)]), [], "{label}");
        assert_eq!(ask(&|view| view.units[0].flags = UnitFlags::DYING), [(2, 4)], "{label}: a ship breaking up takes no planet");
        let colonised = |id| ColonyView { id: EntityId(id), population: Fixed::ZERO, max_population: n(3000), colonizer: Some(EntityId(99)) };
        let foreign: Vec<(u32, u32)> = if instant_action { vec![(1, 5)] } else { Vec::new() };
        assert_eq!(ask(&|view| view.colonies = vec![colonised(3), colonised(4)]), foreign, "{label}");
        assert_eq!(ask(&|view| {
            view.colonies = vec![colonised(3), colonised(4)];
            view.players[0].relations = vec![(enemy, Relation::Ally)];
        }), [], "{label}: an ally's planet");
        assert_eq!(ask(&|view| view.tick = 1), [], "{label}: between two periods");
        // A planet the map gave to a seat that is not in the match is somebody's, as the simulation's order has it:
        // taken last and only by a ship that may. Before: it counted as free, and the order was refused there.
        let absent: Vec<(u32, u32)> = if instant_action { vec![(1, 3), (2, 5)] } else { vec![(1, 3)] };
        assert_eq!(ask(&|view| view.units[3].owner = PlayerId(7)), absent, "{label}: a planet of a seat not in the match");
        // A beam ship at the red mark, where colonising left it, gets no order the simulation would refuse and keeps
        // no planet from the next ship; it goes to a yard when one takes it. One that only recharges waits.
        let at_red = |view: &mut WorldView| view.units[0].crew = Some([n(25), n(100)]);
        assert_eq!(ask(&|view| at_red(view)), [(2, 4)], "{label}: short of crew, no yard takes it");
        assert_eq!(ask(&|view| {
            at_red(view);
            view.yard_takes = vec![EntityId(1)];
        }), [(2, 4), (1, 0)], "{label}: short of crew");
        assert_eq!(ask(&|view| {
            view.units[0].energy = Some([n(5), n(10)]);
            view.yard_takes = vec![EntityId(1)];
        }), [(2, 4)], "{label}: recharging");
        assert_eq!(ask(&|view| view.units[0].crew = Some([n(26), n(100)])), [(1, 4), (2, 3)], "{label}: crewed");
    }
}

fn recycled(profile: Profile, dilithium: i32, metal: i32) -> Vec<TradeResource> {
    let db = content(profile);
    let mut ai = controller(&db, true, 2);
    let view = view(&db, &[(1, "fx_yard"), (2, "fx_station")]);
    let mut out = Vec::new();
    ai.recycle_resources(&view, &me(dilithium, metal), &mut out);
    out.iter().filter_map(|c| match &c.kind {
        CommandKind::Order(Order::RecycleResources { units, from }) if units == &[YARD] => Some(*from),
        _ => None,
    }).collect()
}

#[test]
fn a_computer_yard_with_the_recycler_flag_changes_the_plentiful_resource_into_the_short_one() {
    // Metal 3000, no dilithium: each lot costs 200 metal for 100 dilithium, until the metal is
    // no longer more than five times the dilithium (3000 - 200n <= 5 * 100n after 5 lots).
    assert_eq!(recycled(Profile::Sta2Classic, 0, 3000), vec![TradeResource::Metal; 5]);
    // The other way round.
    assert_eq!(recycled(Profile::Fo3, 3000, 0), vec![TradeResource::Dilithium; 5]);
    // Not lopsided: nothing.
    assert!(recycled(Profile::Sta2Classic, 500, 1200).is_empty());
    // Plenty but under the threshold of 1200: nothing.
    assert!(recycled(Profile::Sta2Classic, 0, 1200).is_empty());
}

#[test]
fn armada_one_and_yards_without_the_flag_do_not_recycle() {
    assert!(recycled(Profile::Sta1Classic, 0, 3000).is_empty());
    let db = content(Profile::Sta2Classic);
    let mut ai = controller(&db, true, 2);
    let mut out = Vec::new();
    ai.recycle_resources(&view(&db, &[(2, "fx_station")]), &me(0, 3000), &mut out);
    assert!(out.is_empty(), "{out:?}");
}

/// The scouting plans `ai` sends over three plans of a base with one scout.
fn scout_plans(ai: &mut SkirmishController, db: &ContentDb) -> Vec<Fixed> {
    let view = view(db, &[(1, "fx_yard"), (10, "fx_scout")]);
    let mut sent = Vec::new();
    for _ in 0..3 {
        let mut out = Vec::new();
        ai.plan(&view, &me(0, 0), &mut out, true);
        sent.extend(out.iter().filter_map(|c| match c.kind {
            CommandKind::ScoutPlan(plan) => Some(plan.roam),
            _ => None,
        }));
    }
    sent
}

#[test]
fn a_skirmish_seat_sends_its_plans_roaming_chance_once_and_again_when_it_changes() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let db = content(profile);
        let mut ai = controller(&db, true, 1);
        assert_eq!(scout_plans(&mut ai, &db), vec![Fixed::ZERO], "{profile:?}: no plan sets it, so 0");
        ai.cfg.params.overlay(&sta_content::Aip::parse("roam.aip", "double scoutRandomlyRatio = 0.25;\n").0);
        assert_eq!(scout_plans(&mut ai, &db), vec![Fixed::from_f64(0.25)], "{profile:?}");
        // A value above one is sent as one: the engine compares a draw below one with it.
        ai.cfg.params.overlay(&sta_content::Aip::parse("more.aip", "double scoutRandomlyRatio = 3;\n").0);
        assert_eq!(scout_plans(&mut ai, &db), vec![Fixed::ONE], "{profile:?}");
    }
}

#[test]
fn missions_and_armada_one_send_no_scouting_plan() {
    for (profile, instant_action) in [(Profile::Sta2Classic, false), (Profile::Sta1Classic, true)] {
        let db = content(profile);
        let mut ai = controller(&db, instant_action, 1);
        assert!(scout_plans(&mut ai, &db).is_empty(), "{profile:?}");
    }
}

#[test]
fn the_scouting_plan_sent_survives_a_save() {
    use sta_sim::setup::Controller;
    let db = content(Profile::Fo4);
    let mut ai = controller(&db, true, 1);
    assert_eq!(scout_plans(&mut ai, &db).len(), 1);
    let saved = ai.save_state().unwrap();
    let mut resumed = controller(&db, true, 1);
    resumed.restore_state(&saved).unwrap();
    assert!(scout_plans(&mut resumed, &db).is_empty(), "already sent before the save");
}

/// A new scout of a computer player whose plan lets none roam on waits where it came to rest outside its yard, not on a
/// point inside it, which it could only circle.
#[test]
fn a_new_scout_waits_at_its_rally_point_not_in_its_yard() {
    use sta_content::{DefRef, MapDef, MapObject, MoveStats, UnitDef};
    use sta_sim::setup::{Control, Controller, GameOptions, GameSetup, PlayerSetup};
    use sta_sim::{Sim, SimEvent, WorldSource};

    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let fake = content(profile);
        let mut scout = fake.unit(fake.key("fx_scout").unwrap()).unwrap().clone();
        scout.hardpoints.clear();
        scout.radius = Fixed::from_int(30);
        scout.movement = MoveStats::from_f32(150.0, 1.0, 1.0, 1.0, 1.0);
        scout.build.cost.clear();
        scout.build.officers = Fixed::ZERO;
        scout.build.ticks = 30;
        let mut yard = UnitDef::new("sc_yard", "shipyard");
        yard.race = "fx".into();
        yard.hull = Fixed::from_int(1000);
        yard.radius = Fixed::from_int(240);
        yard.build.list = vec![DefRef::new("fx_scout")];
        let db = Arc::new(ContentDb::builder().profile(profile).features(profile.features()).unit(scout).unit(yard).build().unwrap().with_strategic_map(sta_content::StrategicMap {
            threat_map_resolution: Some(2000), relaxation_coefficient: Some(Fixed::ZERO), relaxation_cycles: Some(0),
            death_map_resolution: Some(2000), empire_map_resolution: Some(2000), exploration_map_resolution: Some(2000),
            goal_map_resolution: Some(2000),
        }));
        let mut map = MapDef::empty();
        map.bounds = (Vec3::from_f32([-6000.0, -500.0, -6000.0]), Vec3::from_f32([6000.0, 500.0, 6000.0]));
        map.objects = vec![MapObject { odf: "sc_yard".into(), owner: Some(0), pos: Vec3::ZERO, heading: (Fixed::ZERO, Fixed::ONE), label: None, initial: None }];
        let setup = GameSetup {
            seed: 7, content: Arc::clone(&db), map: Arc::new(map),
            players: vec![PlayerSetup { id: ME, team: TeamId(1), race: "fx".into(), control: Control::Ai("skirmish".into()) }],
            options: GameOptions::default(),
        };
        let mut cfg = SkirmishConfig::from_setup(&setup, ME).unwrap();
        cfg.params.scout_one_in = 1;
        cfg.params.build_list.clear();
        assert_eq!(cfg.params.plan.values().scout_randomly_ratio, Fixed::ZERO, "none roams on");
        // Every tick a plan: also the one in which the yard lets the ship go.
        let mut ai = SkirmishController::with_period(cfg, 1);
        ai.instant_action = true;
        assert!(ai.fleets.is_some(), "with the fleets, which draw the scout before the plan sees it");
        let mut sim = Sim::from_setup(&setup);
        let yard = sim.view().units[0].id;
        let what = db.key("fx_scout").unwrap();
        let mut events = Vec::new();
        let (mut ordered, mut last) = (None, None);
        for tick in 0..150 * sta_core::TICK_HZ {
            let mut out = Vec::new();
            let view = sim.view();
            ai.think(&view, &events, &mut out);
            if tick == 0 {
                out.push(Command { player: ME, seq: u32::MAX, kind: CommandKind::Order(Order::Build { builder: yard, what, at: None }) });
            }
            let ship = view.units.iter().find(|u| u.def == what).map(|u| u.pos);
            if ordered.is_none() && out.iter().any(|c| matches!(c.kind, CommandKind::Order(Order::Scout { .. }))) {
                ordered = ship;
            }
            events = sim.step(&out).events;
            assert!(!events.iter().any(|e| matches!(e, SimEvent::OrderAbandoned { .. })), "{profile:?}: its order ended at {last:?}");
            last = ship;
        }
        let away = |at: Vec3| (at.x * at.x + at.z * at.z).sqrt();
        let (ordered, last) = (ordered.expect("sent scouting"), last.unwrap());
        assert!(away(ordered) > Fixed::from_int(270), "{profile:?}: ordered inside the yard, at {:?}", ordered.to_f32());
        let gap = Vec3 { x: last.x - ordered.x, y: Fixed::ZERO, z: last.z - ordered.z };
        assert!(away(gap) < Fixed::from_int(100), "{profile:?}: left {:?} for {:?}", ordered.to_f32(), last.to_f32());
    }
}
