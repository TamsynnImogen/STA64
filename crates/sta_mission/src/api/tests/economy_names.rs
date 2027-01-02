//! The resource node, cargo ship, planet, colony ship and special energy names of MMM's loader
//! (#2028 batch R3, part 1), as the Roots loader (`mmm_loader.dll`, read from its source and
//! binary, static) gives them. Made-up names; the view rows are written by hand (the sim side is
//! tested in `sta_sim`: `economy`, `colony` and `specials`).

use sta_content::{ContentDb, MapDef, PlanetRole, PopulationRules, Profile, Rules, TradeGood, TradeStationDef, UnitDef};
use sta_sim::colony::ColonyView;
use sta_sim::command::{ColonyCounter, ScriptObjectWrite, TradeResource};
use sta_sim::view::{CargoHoldRow, CargoShipRow, ColonyShipRow};

use super::*;

struct Scene {
    rt: MissionRuntime,
    view: WorldView,
    /// rock, hauler, bazaar, world, seeder, skiff
    ids: [EntityId; 6],
}

fn n(x: i32) -> Fixed {
    Fixed::from_int(x)
}

fn unit(name: &str, class: &str) -> UnitDef {
    let mut d = UnitDef::new(name, class);
    d.hull = n(100);
    d
}

fn scene() -> Scene {
    let mut rock = unit("q_rock", "moon");
    rock.resource = Some(0);
    let mut hauler = unit("q_hauler", "cargo_ship");
    hauler.trade_cargo_capacity = Some(n(500));
    let mut bazaar = unit("q_bazaar", "trading_station");
    bazaar.trade_station = Some(TradeStationDef {
        transfer_rate: n(10),
        profit_share: Fixed::ZERO,
        goods: vec![TradeGood { key: "q_spice".into(), value: n(3) }, TradeGood { key: "q_silk".into(), value: n(2) }],
    });
    let mut world = unit("q_world", "planet");
    world.planet_role = Some(PlanetRole::Producer);
    world.planet_max_population = 2;
    let mut skiff = unit("q_skiff", "craft");
    skiff.special_energy_max = n(80);
    let rules = Rules::default().with_population(PopulationRules { levels: [n(1000), n(2000), n(3000), n(4000)], civilian_rate_modifier: Fixed::ONE });
    let db = Arc::new(
        ContentDb::builder()
            .profile(Profile::Fo4)
            .unit(rock)
            .unit(hauler)
            .unit(bazaar)
            .unit(world)
            .unit(unit("q_seeder", "colony"))
            .unit(skiff)
            .build()
            .unwrap()
            .with_rules(rules),
    );
    let seat = |n| PlayerSetup { id: PlayerId(n), team: TeamId(n), race: "fx".into(), control: Control::Idle };
    let setup = GameSetup { seed: 3, map: Arc::new(MapDef::empty()), content: db.clone(), players: vec![seat(0)], options: GameOptions::default() };
    let mut sim = Sim::from_setup(&setup);
    let ids = ["q_rock", "q_hauler", "q_bazaar", "q_world", "q_seeder", "q_skiff"].map(|odf| {
        let at = Vec3::from_f32([db.key(odf).unwrap().0 as f32 * 500.0, 0.0, 0.0]);
        sim.spawn_def(db.key(odf).unwrap(), PlayerId(0), at, (Fixed::ONE, Fixed::ZERO)).unwrap()
    });
    let [rock, hauler, bazaar, world, seeder, skiff] = ids;
    let mut view = (*sim.view()).clone();
    view.mission_cargo.nodes = vec![(rock, [n(700), n(0), n(40), n(5)])];
    view.mission_cargo.cargo_ships = vec![CargoShipRow {
        id: hauler,
        start: Some(bazaar),
        goal: Some(skiff),
        trading: true,
        next: None,
        hold: Some(CargoHoldRow { amount: n(500), resource: None, goods: Some((bazaar, n(2))) }),
    }];
    view.colonies = vec![ColonyView { id: world, population: n(1500), max_population: n(2000), colonizer: Some(seeder) }];
    view.mission_cargo.colony_ships = vec![ColonyShipRow {
        id: seeder,
        planet: world,
        colonists: Fixed::from_f64(300.75),
        initial_colonists: n(400),
        initial_population: Fixed::from_f64(1000.5),
    }];
    view.mission_objects.script.goods = vec![(hauler, "q_silk".into())];
    view.mission_objects.script.goods = vec![(hauler, "q_silk".into())];
    for u in view.units.iter_mut().filter(|u| u.id == skiff) {
        u.energy = Some([n(30), n(80)]);
    }
    let cfg = MissionConfig { content: Some(db), view: Some(view.clone()), ..MissionConfig::default() };
    let rt = MissionRuntime::from_source_with(
        "missions/T.lua",
        "function U(odf) return EntityFinder(function(e) return e.odf == odf .. '.odf' end):findOne() end",
        1,
        cfg,
    );
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    Scene { rt, view, ids }
}

fn edits(rt: &mut MissionRuntime) -> Vec<Edit> {
    rt.take_commands().into_iter().filter_map(|c| match c.kind {
        CommandKind::Edit(e) => Some(e),
        _ => None,
    }).collect()
}

#[test]
fn a_node_reads_and_writes_its_resources_by_name_and_alias() {
    let mut s = scene();
    let [rock, ..] = s.ids;
    let read: (f64, f64, f64, f64, f64, f64) = s.rt.eval(
        "local r = U('q_rock').resources
         return r.dilithium, r.metal, r.collectiveConnections, r.supply, r.crew, r.officers",
    ).unwrap();
    assert_eq!(read, (700.0, 40.0, 40.0, 5.0, 0.0, 0.0), "aliases share a slot; a node starts without crew or officers");
    assert!(s.rt.unsupported().is_empty(), "{:?}", s.rt.unsupported());
    s.rt.eval::<()>("local r = U('q_rock').resources; r.dilithium = 12.5; r.tritanium = 3; r.officers = 2").unwrap();
    assert_eq!(edits(&mut s.rt), [
        Edit::NodeAmount(rock, 0, Fixed::from_f64(12.5)),
        Edit::NodeAmount(rock, 1, n(3)),
        Edit::ScriptObject(rock, ScriptObjectWrite::NodeStaff { officers: true, amount: n(2) }),
    ]);
    assert_eq!(s.rt.eval::<(f64, f64)>("local r = U('q_rock').resources; return r.officers, r.crew").unwrap(), (2.0, 0.0), "read back at once");
    s.view.mission_objects.script.staff = vec![(rock, [n(7), n(2)])];
    s.view.tick += 1;
    s.rt.think(&s.view, &[], &mut Vec::new());
    assert_eq!(s.rt.eval::<f64>("return U('q_rock').resources.crew").unwrap(), 7.0, "as the sim keeps it");
    assert!(s.rt.unsupported().is_empty(), "{:?}", s.rt.unsupported());
}

#[test]
fn resources_on_an_entity_that_is_no_node_is_nil_and_counted() {
    let s = scene();
    assert!(s.rt.eval::<bool>("return U('q_skiff').resources == nil").unwrap(), "the original dereferences a null interface");
    assert!(s.rt.unsupported().iter().any(|(k, _)| k.contains("Entity.resources")), "{:?}", s.rt.unsupported());
}

#[test]
fn a_cargo_ship_reads_its_route_and_goods() {
    let s = scene();
    let [_, _, bazaar, _, _, skiff] = s.ids;
    let hold: (f64, String, i64, bool, f64) =
        s.rt.eval("local h = U('q_hauler'); return h.cargoAmount, h.cargoName, h.currentCargo, h.full, h.maxCargo").unwrap();
    assert_eq!(hold, (500.0, "q_silk".into(), 0, true, 500.0), "the goods the hold was filled with");
    let route: (i64, u32, u32, bool) =
        s.rt.eval("local h = U('q_hauler'); return h.nextCargo, h.startStation.id, h.destinationStation.id, h.trading").unwrap();
    assert_eq!(route, (0, bazaar.0, skiff.0, true));
    assert!(s.rt.unsupported().is_empty(), "{:?}", s.rt.unsupported());
}

#[test]
fn a_cargo_ship_with_a_resource_reads_its_number_and_no_goods_name() {
    let mut s = scene();
    let [_, hauler, ..] = s.ids;
    s.view.mission_cargo.cargo_ships = vec![CargoShipRow {
        id: hauler,
        start: None,
        goal: None,
        trading: false,
        next: Some(TradeResource::Metal),
        hold: Some(CargoHoldRow { amount: n(120), resource: Some(TradeResource::Metal), goods: None }),
    }];
    // A ship that holds a resource keeps no goods name.
    s.view.mission_objects.script.goods.clear();
    s.rt.think(&s.view, &[], &mut Vec::new());
    let read: (String, i64, bool, i64, bool, bool) = s.rt.eval(
        "local h = U('q_hauler'); return h.cargoName, h.currentCargo, h.full, h.nextCargo, h.startStation == nil, h.trading",
    ).unwrap();
    assert_eq!(read, ("".into(), 4, false, 4, true, false), "metal is the loader's resource 4");
}

#[test]
fn cargo_ship_names_on_another_class_are_names_it_does_not_have() {
    let s = scene();
    let read: f64 = s.rt.eval("local k = U('q_skiff'); k.cargoAmount = 9; return k.cargoAmount").unwrap();
    assert_eq!(read, 9.0, "stored on the handle");
    s.rt.eval::<()>("local _ = U('q_world').trading").unwrap();
    assert!(s.rt.unsupported().iter().any(|(k, _)| k.contains("trading")), "{:?}", s.rt.unsupported());
}

#[test]
fn a_planet_reads_its_colony_and_writes_its_population() {
    let mut s = scene();
    let [_, _, _, world, seeder, _] = s.ids;
    let read: (u32, f64, f64, i64, i64) = s.rt.eval(
        "local w = U('q_world'); return w.colonyShip.id, w.maxPopulation, w.population, w.populationLevel, Planet.PopulationLevel.Light",
    ).unwrap();
    assert_eq!(read, (seeder.0, 2000.0, 1500.0, 2, 2), "the level's cap from the population rules");
    s.rt.eval::<()>("U('q_world').population = 250").unwrap();
    assert_eq!(edits(&mut s.rt), [Edit::PlanetPopulation(world, n(250))]);
}

#[test]
fn a_colony_ship_reads_and_writes_its_order_counters() {
    let mut s = scene();
    let [_, _, _, world, seeder, _] = s.ids;
    let read: (u32, i64, i64, f64) = s.rt.eval(
        "local c = U('q_seeder'); return c.planet.id, c.colonists, c.initialColonists, c.initialPopulation",
    ).unwrap();
    assert_eq!(read, (world.0, 300, 400, 1000.5), "the colonist counts are whole numbers");
    s.rt.eval::<()>("local c = U('q_seeder'); c.colonists = 99.9; c.initialColonists = 120; c.initialPopulation = 7.5").unwrap();
    assert_eq!(edits(&mut s.rt), [
        Edit::ColonyShip(seeder, ColonyCounter::Colonists, n(99)),
        Edit::ColonyShip(seeder, ColonyCounter::InitialColonists, n(120)),
        Edit::ColonyShip(seeder, ColonyCounter::InitialPopulation, Fixed::from_f64(7.5)),
    ]);
}

#[test]
fn a_colony_ship_with_no_order_keeps_its_own_counters() {
    let mut s = scene();
    s.view.mission_cargo.colony_ships.clear();
    s.rt.think(&s.view, &[], &mut Vec::new());
    let read: (bool, i64) = s.rt.eval("local c = U('q_seeder'); return c.planet == nil, c.colonists").unwrap();
    assert_eq!(read, (true, 0));
    s.rt.eval::<()>("U('q_seeder').colonists = 5").unwrap();
    assert_eq!(edits(&mut s.rt), [Edit::ColonyShip(s.ids[4], ColonyCounter::Colonists, n(5))]);
    assert_eq!(s.rt.eval::<i64>("return U('q_seeder').colonists").unwrap(), 5, "read back at once");
    s.view.mission_objects.script.colony = vec![(s.ids[4], [n(5), n(6), n(7)])];
    s.view.tick += 1;
    s.rt.think(&s.view, &[], &mut Vec::new());
    let kept: (i64, i64, f64) = s.rt.eval("local c = U('q_seeder'); return c.colonists, c.initialColonists, c.initialPopulation").unwrap();
    assert_eq!(kept, (5, 6, 7.0), "as the sim keeps them");
    assert!(s.rt.unsupported().is_empty(), "{:?}", s.rt.unsupported());
}

#[test]
fn max_special_energy_reads_and_writes_the_maximum() {
    let mut s = scene();
    let skiff = s.ids[5];
    assert_eq!(s.rt.eval::<f64>("return U('q_skiff').maxSpecialEnergy").unwrap(), 80.0);
    s.rt.eval::<()>("U('q_skiff').maxSpecialEnergy = 50").unwrap();
    assert_eq!(edits(&mut s.rt), [Edit::MaxSpecialEnergy(skiff, n(50))]);
    assert_eq!(s.rt.eval::<f64>("return U('q_skiff').maxSpecialEnergy").unwrap(), 50.0, "read back before the sim answers");
}

#[test]
fn the_special_energy_value_setter_writes_the_maximum() {
    let mut s = scene();
    let skiff = s.ids[5];
    s.rt.eval::<()>("U('q_skiff').specialEnergyValue = 64").unwrap();
    assert_eq!(edits(&mut s.rt), [Edit::MaxSpecialEnergy(skiff, n(64))], "the loader's setter writes the maximum, not the energy");
    assert!(s.rt.unsupported().is_empty(), "{:?}", s.rt.unsupported());
}

#[test]
fn writes_read_back_on_the_tick_they_are_made() {
    let s = scene();
    let read: (f64, f64, f64, i64, f64) = s.rt.eval(
        "local r, w, c = U('q_rock').resources, U('q_world'), U('q_seeder')
         r.dilithium = 5; r.dilithium = 8; r.metal = -4
         w.population = 10; w.population = 20
         c.colonists = 12.7; c.colonists = 30.2; c.initialPopulation = 6.5
         return r.dilithium, r.metal, w.population, c.colonists, c.initialPopulation",
    ).unwrap();
    assert_eq!(read, (8.0, 0.0, 20.0, 30, 6.5), "the last write, as the sim will keep it");
}
