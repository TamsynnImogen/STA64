//! The right-click group vote ([`super::context_order`]) and what the sim
//! does with the winning order for units that cannot carry it out.

use std::sync::Arc;

use sta_content::{ContentDb, DefRef, Hardpoint, MapDef, Profile, UnitDef};

use super::context_order;
use crate::command::{Command, CommandKind, Order};
use crate::view::Relation;
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{EntityId, Fixed, PlayerId, Sim, TeamId, Vec3, WorldSource};

struct Scene {
    sim: Sim,
    db: Arc<ContentDb>,
    miner: EntityId,
    cruiser: EntityId,
    cruiser2: EntityId,
    moon: EntityId,
    enemy: EntityId,
}

fn scene() -> Scene {
    let db = Arc::new(sta_content::fake::db());
    let setup = GameSetup {
        seed: 5,
        map: Arc::new(MapDef::empty()),
        content: db.clone(),
        players: [0, 1]
            .map(|id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control: Control::Idle })
            .to_vec(),
        options: GameOptions::default(),
    };
    let mut sim = Sim::from_setup(&setup);
    let h = (Fixed::ZERO, Fixed::ONE);
    let at = |x: f32, z: f32| Vec3::from_f32([x, 0.0, z]);
    let mut spawn = |odf: &str, owner: u8, x: f32, z: f32| sim.spawn_def(db.key(odf).unwrap(), PlayerId(owner), at(x, z), h).unwrap();
    let miner = spawn("fx_miner", 0, 900.0, 1000.0);
    let cruiser = spawn("fx_cruiser", 0, 1100.0, 1000.0);
    let cruiser2 = spawn("fx_cruiser", 0, 1300.0, 1000.0);
    let moon = spawn("fx_moon", 255, 1000.0, 2200.0);
    let enemy = spawn("fx_frigate", 1, 1000.0, 6000.0);
    Scene { sim, db, miner, cruiser, cruiser2, moon, enemy }
}

#[test]
fn mixed_group_on_a_resource_sends_mine_to_everyone() {
    let s = scene();
    let v = s.sim.view();
    let own = [s.cruiser, s.miner];
    assert_eq!(
        context_order(Some(&s.db), &v, PlayerId(0), &own, s.moon),
        Some(Order::Mine { units: own.to_vec(), node: s.moon })
    );
}

#[test]
fn nobody_votes_gives_a_plain_move() {
    let s = scene();
    let v = s.sim.view();
    // Warships on a moon, an unarmed miner on an enemy: no vote, a move.
    assert_eq!(context_order(Some(&s.db), &v, PlayerId(0), &[s.cruiser, s.cruiser2], s.moon), None);
    assert_eq!(context_order(Some(&s.db), &v, PlayerId(0), &[s.miner], s.enemy), None);
}

#[test]
fn an_enemy_site_under_construction_votes_no_attack() {
    let mut s = scene();
    let order = |s: &Scene| context_order(Some(&s.db), &s.sim.view(), PlayerId(0), &[s.cruiser], s.enemy);
    s.sim.units.get_mut(s.enemy).unwrap().progress = Some(Fixed::ZERO);
    assert_eq!(order(&s), None);
    s.sim.units.get_mut(s.enemy).unwrap().progress = None;
    assert_eq!(order(&s), Some(Order::Attack { units: vec![s.cruiser], target: s.enemy }));
}

#[test]
fn attack_outvotes_mine_and_goes_to_unarmed_units_too() {
    let s = scene();
    let v = s.sim.view();
    let own = [s.miner, s.cruiser];
    assert_eq!(
        context_order(Some(&s.db), &v, PlayerId(0), &own, s.enemy),
        Some(Order::Attack { units: own.to_vec(), target: s.enemy })
    );
}

#[test]
fn units_that_cannot_carry_the_winning_order_keep_their_own() {
    let mut s = scene();
    let order = |seq, o| Command { player: PlayerId(0), seq, kind: CommandKind::Order(o) };
    let away = Vec3::from_f32([1100.0, 0.0, 9000.0]);
    s.sim.step(&[order(1, Order::Move { units: vec![s.cruiser], to: away, queue: false, mode: None })]);
    let v = s.sim.view();
    let mine = context_order(Some(&s.db), &v, PlayerId(0), &[s.cruiser, s.miner], s.moon).unwrap();
    s.sim.step(&[order(2, mine)]);
    for _ in 0..90 {
        s.sim.step(&[]);
    }
    let v = s.sim.view();
    let pos = |id| v.unit(id).unwrap().pos;
    // The cruiser still heads for its point, past the moon; the miner for the moon.
    assert!(pos(s.cruiser).z > Fixed::from_int(1100), "cruiser kept its move: {:?}", pos(s.cruiser));
    assert_eq!(pos(s.cruiser).x, Fixed::from_int(1100), "straight on its course");
    assert!(pos(s.miner).z > Fixed::from_int(1000), "miner went to mine: {:?}", pos(s.miner));
}

/// A freighter whose mining beam is a hardpoint, and a construction rig with
/// a tractor beam (ordnance class `tractor_bm`), as stock ODFs give them: neither votes
/// Attack, so on an enemy they get a plain move.
#[test]
fn mining_and_tractor_beams_do_not_vote_attack() {
    use sta_content::{DefRef, Hardpoint, UnitDef, WeaponDef, WeaponKind};
    let fake = sta_content::fake::db();
    let mut b = ContentDb::builder().profile(fake.profile()).features(fake.features().clone());
    for u in fake.units() {
        b = b.unit(u.clone());
    }
    for w in fake.weapons() {
        b = b.weapon(w.clone());
    }
    let mut mine = WeaponDef::new("fx_minebeam", "minebm", WeaponKind::Projectile);
    mine.damage = Fixed::from_int(15);
    let tractor = WeaponDef::new("fx_tractor", "tractor_bm", WeaponKind::Beam);
    let hp = |w: &str| Hardpoint { weapon: DefRef::new(w), node: "hp01".into(), arc: None };
    let mut miner = fake.unit(fake.key("fx_miner").unwrap()).unwrap().clone();
    miner.odf = "fx_armed_miner".into();
    miner.hardpoints = vec![hp("fx_minebeam")];
    let mut rig = UnitDef::new("fx_tractor_rig", "constructionrig");
    rig.movement = miner.movement;
    rig.hull = Fixed::from_int(100);
    rig.hardpoints = vec![hp("fx_tractor")];
    let db = Arc::new(b.weapon(mine).weapon(tractor).unit(miner).unit(rig).build().unwrap());
    let setup = GameSetup {
        seed: 5,
        map: Arc::new(MapDef::empty()),
        content: db.clone(),
        players: [0, 1]
            .map(|id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control: Control::Idle })
            .to_vec(),
        options: GameOptions::default(),
    };
    let mut sim = Sim::from_setup(&setup);
    let h = (Fixed::ZERO, Fixed::ONE);
    let at = |x: f32| Vec3::from_f32([x, 0.0, 0.0]);
    let m = sim.spawn_def(db.key("fx_armed_miner").unwrap(), PlayerId(0), at(0.0), h).unwrap();
    let r = sim.spawn_def(db.key("fx_tractor_rig").unwrap(), PlayerId(0), at(200.0), h).unwrap();
    let c = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(0), at(400.0), h).unwrap();
    let e = sim.spawn_def(db.key("fx_frigate").unwrap(), PlayerId(1), at(3000.0), h).unwrap();
    let v = sim.view();
    assert_eq!(context_order(Some(&db), &v, PlayerId(0), &[m, r], e), None);
    let attack = context_order(Some(&db), &v, PlayerId(0), &[m, r, c], e).unwrap();
    assert_eq!(attack, Order::Attack { units: vec![m, r, c], target: e });
    // The sim takes it for the cruiser only; the miner and the rig keep theirs.
    sim.step(&[Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(attack.clone()) }]);
    assert_eq!((sim.weapons.attack_of(m), sim.weapons.attack_of(r), sim.weapons.attack_of(c)), (None, None, Some(e)));
    assert_eq!(super::takers(Some(&db), &v, &attack), vec![c]);
}

/// A producer station whose definition carries a positive speed takes a
/// right-click rally; a mobile construction rig does not (it keeps the move). Authored data.
#[test]
fn a_producer_with_a_physics_speed_rallies_and_a_rig_does_not() {
    let fake = sta_content::fake::db();
    let mut b = ContentDb::builder().profile(fake.profile()).features(fake.features().clone());
    for w in fake.weapons() { b = b.weapon(w.clone()); }
    for u in fake.units() {
        let mut u = u.clone();
        if u.odf == "fx_yard" { u.movement.max_speed = Fixed::from_int(20); }
        b = b.unit(u);
    }
    let mut rig = sta_content::UnitDef::new("fx_rig", "constructionrig");
    rig.movement.max_speed = Fixed::from_int(20);
    rig.build.list = vec![sta_content::DefRef::new("fx_station")];
    let db = Arc::new(b.unit(rig).build().unwrap());
    let setup = GameSetup {
        seed: 5,
        map: Arc::new(MapDef::empty()),
        content: db.clone(),
        players: [0, 1]
            .map(|id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control: Control::Idle })
            .to_vec(),
        options: GameOptions::default(),
    };
    let mut sim = Sim::from_setup(&setup);
    let h = (Fixed::ZERO, Fixed::ONE);
    let mut spawn = |odf: &str, owner: u8, x: f32| sim.spawn_def(db.key(odf).unwrap(), PlayerId(owner), Vec3::from_f32([x, 0.0, 1000.0]), h).unwrap();
    let yard = spawn("fx_yard", 0, 900.0);
    let rig = spawn("fx_rig", 0, 1100.0);
    let moon = spawn("fx_moon", 255, 1500.0);
    let v = sim.view();
    assert_eq!(
        context_order(Some(&db), &v, PlayerId(0), &[yard], moon),
        Some(Order::Rally { builders: vec![yard], at: crate::command::Target::Entity(moon) })
    );
    assert!(!super::rally_builders(Some(&db), &v, PlayerId(0), &[rig]));
    assert!(!super::rally_builders(Some(&db), &v, PlayerId(0), &[yard, rig]));
}

/// A colony ship votes Colonize on a colonizable planet it may take (the order of the armed command),
/// and nothing on one it may not.
#[test]
fn a_colony_ship_votes_colonize_on_a_colonizable_planet_and_is_refused_on_others() {
    for profile in Profile::ALL {
        colony_votes(profile);
    }
}

fn colony_votes(profile: Profile) {
    use crate::colony::ColonyView;
    use crate::view::{UnitFlags, UnitView, WorldView};
    use sta_content::{ColonizePodDef, DefRef, Hardpoint, PlanetRole, PopulationRules, Rules, UnitDef, WeaponDef, WeaponKind};
    let n = Fixed::from_int;
    let mut pod = WeaponDef::new("cx_pod", "colonizerpod", WeaponKind::Projectile);
    pod.refire = 150;
    pod.colonize = Some(ColonizePodDef { party_size: n(100), orbit_range: n(150) });
    let mut ship = UnitDef::new("cx_colony", "colony");
    ship.movement.max_speed = Fixed::ONE;
    ship.hardpoints = vec![Hardpoint { weapon: DefRef::new("cx_pod"), node: "hp01".into(), arc: None }];
    let planet = |odf: &str, colonizable: bool| {
        let mut p = UnitDef::new(odf, "planet");
        p.planet_role = Some(PlanetRole::Producer);
        p.planet_colonizable = colonizable;
        p.planet_max_population = u8::from(colonizable);
        p
    };
    let rules = Rules::default().with_population(PopulationRules { levels: [n(1000), n(2000), n(3000), n(5000)], civilian_rate_modifier: Fixed::from_f64(0.2) });
    let mut warship = UnitDef::new("cx_warship", "craft");
    warship.movement.max_speed = Fixed::ONE;
    let db = ContentDb::builder().profile(profile).weapon(pod).unit(warship).unit(ship).unit(planet("cx_planet", true)).unit(planet("cx_dead", false)).build().unwrap().with_rules(rules);
    let make = |id: u32, odf: &str, owner: PlayerId| UnitView {
        id: EntityId(id), def: db.key(odf).unwrap(), owner,
        pos: Vec3::ZERO, heading: (Fixed::ZERO, Fixed::ONE), speed: Fixed::ZERO,
        hull: [Fixed::ONE; 2], shields: [[Fixed::ZERO; 2]; 4], crew: None, energy: None, autonomy: None,
        flags: UnitFlags::SELECTABLE, progress: None,
    };
    let view = WorldView {
        units: vec![
            make(1, "cx_colony", PlayerId(0)),
            make(2, "cx_warship", PlayerId(0)),
            make(10, "cx_planet", crate::world::NEUTRAL),
            make(11, "cx_planet", PlayerId(1)),
            make(12, "cx_dead", crate::world::NEUTRAL),
            make(13, "cx_planet", crate::world::NEUTRAL),
        ],
        colonies: vec![ColonyView { id: EntityId(13), population: Fixed::ZERO, max_population: n(1000), colonizer: Some(EntityId(9)) }],
        ..Default::default()
    };
    let me = PlayerId(0);
    let ask = |planet: u32| context_order(Some(&db), &view, me, &[EntityId(1)], EntityId(planet));
    assert_eq!(ask(10), Some(Order::Colonize { units: vec![EntityId(1)], planet: EntityId(10) }));
    assert_eq!(ask(11), None, "a foreign planet needs a ship that can cleanse");
    assert_eq!(ask(12), None, "not colonizable");
    assert_eq!(ask(13), None, "a colonizer is already at work");
    assert_eq!(super::takers(Some(&db), &view, &ask(10).unwrap()), vec![EntityId(1)]);
    // The Armada II family refuses the click there; with a craft that has no action on a planet it is a plain move.
    let refused = |own: &[u32], planet: u32| {
        super::colonize_refused(Some(&db), &view, &own.iter().copied().map(EntityId).collect::<Vec<_>>(), EntityId(planet))
    };
    assert!(!refused(&[1], 10));
    for planet in [11, 12, 13] {
        assert_eq!(refused(&[1], planet), profile.is_armada2(), "{profile:?} {planet}");
        assert!(!refused(&[1, 2], planet) && !refused(&[2], planet) && !refused(&[], planet), "{profile:?} {planet}");
    }
    assert!(!refused(&[1], 2), "a ship is no planet");
}

#[test]
fn a_freighter_with_a_weapon_for_ships_votes_mine_on_an_enemy_ship_only() {
    let mut harvester = sta_content::UnitDef::new("harvester", "freighter");
    harvester.weapon_for_ships = Some("drain".into());
    let mut ship = sta_content::UnitDef::new("ship", "craft");
    ship.hull = Fixed::from_int(100);
    let db = Arc::new(ContentDb::builder().profile(sta_content::Profile::Sta2Classic)
        .unit(harvester).unit(sta_content::UnitDef::new("plain", "freighter"))
        .unit(ship).build().unwrap());
    let setup = GameSetup {
        seed: 5,
        map: Arc::new(MapDef::empty()),
        content: db.clone(),
        players: [0, 1]
            .map(|id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control: Control::Idle })
            .to_vec(),
        options: GameOptions::default(),
    };
    let mut sim = Sim::from_setup(&setup);
    let mut spawn = |odf: &str, owner: u8, x: f32| sim.spawn_def(db.key(odf).unwrap(), PlayerId(owner),
        Vec3::from_f32([x, 0.0, 0.0]), (Fixed::ZERO, Fixed::ONE)).unwrap();
    let (with, without) = (spawn("harvester", 0, 0.0), spawn("plain", 0, 50.0));
    let (own, enemy) = (spawn("ship", 0, -500.0), spawn("ship", 1, 500.0));
    let mut v = (*sim.view()).clone();
    assert_eq!(context_order(Some(&db), &v, PlayerId(0), &[with], enemy), Some(Order::Mine { units: vec![with], node: enemy }));
    assert_eq!(context_order(Some(&db), &v, PlayerId(0), &[with], own), None);
    assert_eq!(context_order(Some(&db), &v, PlayerId(0), &[without], enemy), None);
    assert_eq!(super::takers(Some(&db), &v, &Order::Mine { units: vec![with, without], node: enemy }), vec![with]);
    v.perceived_owners = vec![(own, PlayerId(1)), (enemy, PlayerId(0))];
    assert_eq!(context_order(Some(&db), &v, PlayerId(0), &[with], enemy), None, "an enemy that shows our colours");
    assert_eq!(context_order(Some(&db), &v, PlayerId(0), &[with], own), Some(Order::Mine { units: vec![with], node: own }), "our ship that shows an enemy");
}

/// Two seats at war with one unit of `mine` for seat 0 and one of `theirs` for seat 1.
fn face_off(profile: Profile, mine: UnitDef, theirs: UnitDef, denied: &[&str]) -> (Sim, Arc<ContentDb>, EntityId, EntityId) {
    let gun = sta_content::fake::db().weapons().next().unwrap().clone();
    let (a, b) = (mine.odf.clone(), theirs.odf.clone());
    let rules = sta_content::Rules::default().with_trade_denied(denied.iter().map(|r| r.to_string()).collect());
    let db = Arc::new(ContentDb::builder().profile(profile).weapon(gun).unit(mine).unit(theirs).build().unwrap().with_rules(rules));
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 5,
        map: Arc::new(MapDef::empty()),
        content: db.clone(),
        players: [0, 1].map(|id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control: Control::Idle }).to_vec(),
        options: GameOptions::default(),
    });
    let mut spawn = |odf: &str, owner: u8, x: f32| {
        sim.spawn_def(db.key(odf).unwrap(), PlayerId(owner), Vec3::from_f32([x, 0.0, 0.0]), (Fixed::ZERO, Fixed::ONE)).unwrap()
    };
    let (a, b) = (spawn(&a, 0, 0.0), spawn(&b, 1, 500.0));
    (sim, db, a, b)
}

/// A right-click asks the owner a unit shows in the Armada II family, so a disguise holds; Armada I
/// and Native ask the real one.
#[test]
fn a_right_click_does_not_give_away_a_disguised_ship_in_the_armada_two_family() {
    for profile in Profile::ALL {
        let ship = |name: &str| {
            let mut d = UnitDef::new(name, "craft");
            d.hull = Fixed::from_int(100);
            d
        };
        let mut armed = ship("armed");
        let gun = sta_content::fake::db().weapons().next().unwrap().odf.clone();
        armed.hardpoints.push(Hardpoint { weapon: DefRef::new(gun), node: String::new(), arc: None });
        let (sim, db, own, other) = face_off(profile, armed, ship("spy"), &[]);
        let attack = |view: &crate::WorldView| matches!(context_order(Some(&db), view, PlayerId(0), &[own], other), Some(Order::Attack { .. }));
        let mut view = (*sim.view()).clone();
        assert!(attack(&view), "{profile:?}: an open enemy");
        view.perceived_owners = vec![(other, PlayerId(0))];
        assert_eq!(attack(&view), !profile.is_armada2(), "{profile:?}: an enemy that shows our colours");
        // Our own ship and an ally's, showing an enemy: no test of the real owner comes first.
        for (owner, relation) in [(PlayerId(0), None), (PlayerId(2), Some(Relation::Ally))] {
            let mut view = (*sim.view()).clone();
            view.units.iter_mut().find(|u| u.id == other).unwrap().owner = owner;
            if let Some(relation) = relation {
                view.players.iter_mut().find(|p| p.id == PlayerId(0)).unwrap().relations.push((owner, relation));
            }
            assert!(!attack(&view), "{profile:?}: a friend, {owner:?},");
            view.perceived_owners = vec![(other, PlayerId(1))];
            assert_eq!(attack(&view), profile.is_armada2(), "{profile:?}: a friend, {owner:?}, that shows an enemy");
        }
    }
}

/// The offer to trade asks each unit's current race, as the sim does: a ship or a station that
/// changed race trades by its new one.
#[test]
fn a_right_click_offers_trade_by_the_units_current_race() {
    for profile in Profile::ALL {
        let mut ship = UnitDef::new("hauler", "craft");
        ship.race = "open".into();
        ship.trade_cargo_capacity = Some(Fixed::from_int(100));
        let mut station = UnitDef::new("market", "starbase");
        station.race = "open".into();
        station.trade_station = Some(sta_content::TradeStationDef { transfer_rate: Fixed::ONE, profit_share: Fixed::ZERO, goods: Vec::new() });
        let (sim, db, own, market) = face_off(profile, ship, station, &["closed"]);
        let trade = |races: Vec<(EntityId, &str)>| {
            let mut view = (*sim.view()).clone();
            view.attrs.races = races.into_iter().map(|(id, race)| (id, race.to_string())).collect();
            let owner = view.unit(market).unwrap().owner;
            view.players.iter_mut().find(|p| p.id == PlayerId(0)).unwrap().relations = vec![(owner, Relation::Ally)];
            matches!(context_order(Some(&db), &view, PlayerId(0), &[own], market), Some(Order::Trade { .. }))
        };
        assert!(trade(vec![]), "{profile:?}: the classes' race trades");
        assert!(!trade(vec![(own, "closed")]), "{profile:?}: the ship's new race does not");
        assert!(!trade(vec![(market, "closed")]), "{profile:?}: the station's new race does not");
        assert!(trade(vec![(own, "other"), (market, "other")]), "{profile:?}: another race that trades");
    }
}

/// The Armada II family offers trade with an ally's station only.
#[test]
fn a_right_click_offers_trade_with_an_allys_station() {
    for profile in Profile::ALL {
        let mut ship = UnitDef::new("hauler", "craft");
        ship.trade_cargo_capacity = Some(Fixed::from_int(100));
        let mut station = UnitDef::new("market", "starbase");
        station.trade_station = Some(sta_content::TradeStationDef { transfer_rate: Fixed::ONE, profit_share: Fixed::ZERO, goods: Vec::new() });
        let (sim, db, own, market) = face_off(profile, ship, station, &[]);
        for (relation, offered) in [(Relation::Ally, true), (Relation::Neutral, !profile.is_armada2()), (Relation::Enemy, !profile.is_armada2())] {
            let mut view = (*sim.view()).clone();
            let owner = view.unit(market).unwrap().owner;
            view.players.iter_mut().find(|p| p.id == PlayerId(0)).unwrap().relations = vec![(owner, relation)];
            let trade = matches!(context_order(Some(&db), &view, PlayerId(0), &[own], market), Some(Order::Trade { .. }));
            assert_eq!(trade, offered, "{profile:?}, {relation:?}");
        }
    }
}

/// The offer follows what the sim takes: a damaged system counts, whole weapons that are only switched off do not, nor
/// does a system a script disabled for good. Native has no such flag: a yard mends a switched-off system there.
#[test]
fn a_yard_is_offered_for_a_damaged_system_but_not_for_one_disabled_for_good() {
    use crate::command::Subsystem;
    let fake = sta_content::fake::db();
    for profile in [Profile::Sta2Classic, Profile::Native] {
        let mut b = ContentDb::builder().profile(profile).features(profile.features());
        for w in fake.weapons() {
            b = b.weapon(w.clone());
        }
        for mut u in fake.units().cloned() {
            if u.odf == "fx_yard" {
                u.repair.repair_facility = Some(true);
            }
            u.system_hit_points = [Fixed::from_int(100); 5];
            b = b.unit(u);
        }
        let db = Arc::new(b.build().unwrap());
        let seat = PlayerSetup { id: PlayerId(0), team: TeamId(0), race: "fx".into(), control: Control::Idle };
        let mut sim = Sim::from_setup(&GameSetup { seed: 5, map: Arc::new(MapDef::empty()), content: db.clone(), players: vec![seat], options: GameOptions::default() });
        let mut spawn = |odf: &str, x: f32| sim.spawn_def(db.key(odf).unwrap(), PlayerId(0), Vec3::from_f32([x, 0.0, 0.0]), (Fixed::ZERO, Fixed::ONE)).unwrap();
        let (ship, yard) = (spawn("fx_cruiser", 2000.0), spawn("fx_yard", 0.0));
        let offer = |sim: &Sim| context_order(Some(&db), &sim.view(), PlayerId(0), &[ship], yard);
        let repair = Some(Order::Repair { units: vec![ship], yard: Some(yard) });
        assert_eq!(offer(&sim), None, "{profile:?}: whole");
        assert!(sim.edit_subsystem_damage(ship, Subsystem::Weapons, Fixed::from_int(5)));
        assert_eq!(offer(&sim), repair, "{profile:?}: damaged");
        assert!(sim.edit_subsystem_switch(ship, Subsystem::Weapons, false));
        assert_eq!(offer(&sim), repair.clone().filter(|_| profile == Profile::Native), "{profile:?}: switched off by a script");
        // A repair ship is offered by the same rule.
        assert_eq!(super::looks_damaged(&db, &sim.view(), ship), profile == Profile::Native, "{profile:?}: switched off by a script");
        assert!(sim.edit_subsystem_damage(ship, Subsystem::Sensors, Fixed::from_int(5)));
        assert_eq!(offer(&sim), repair, "{profile:?}: another system is damaged");
        assert!(super::looks_damaged(&db, &sim.view(), ship), "{profile:?}: another system is damaged");
        // A tenth of a crew missing is enough for the sim, and so for the offer.
        for n in [Subsystem::Weapons, Subsystem::Sensors] {
            assert!(sim.edit_subsystem_damage(ship, n, Fixed::from_int(-5)));
        }
        assert_eq!(offer(&sim), None, "{profile:?}: whole again");
        let crew = sim.unit_mut(ship).unwrap().crew.as_mut().unwrap();
        crew[0] = crew[1] - Fixed::from_f64(0.5);
        sim.economy.set_personnel(PlayerId(0), Some(Fixed::ZERO), None);
        assert_eq!(offer(&sim), None, "{profile:?}: nobody to send");
        sim.economy.set_personnel(PlayerId(0), Some(Fixed::from_int(50)), None);
        assert_eq!(offer(&sim), repair, "{profile:?}: half a crew missing");
    }
}

/// In the Armada II family a move is refused when no selected craft has working engines; one that has takes all along.
#[test]
fn a_move_of_craft_with_dead_engines_is_refused_in_the_armada_two_family() {
    use crate::view::UnitFlags;
    for profile in Profile::ALL {
        let ship = |name: &str| UnitDef::new(name, "craft");
        let (sim, db, a, b) = face_off(profile, ship("one"), ship("two"), &[]);
        let mut view = (*sim.view()).clone();
        let refused = |view: &crate::WorldView, units: &[EntityId]| super::move_refused(Some(&db), view, units);
        assert!(!refused(&view, &[a, b]) && !refused(&view, &[]), "{profile:?}");
        view.units.iter_mut().find(|u| u.id == a).unwrap().flags = UnitFlags::ENGINES_OFF;
        assert_eq!(refused(&view, &[a]), profile.is_armada2(), "{profile:?}");
        assert!(!refused(&view, &[a, b]), "{profile:?}: one can fly");
    }
}

/// Roots gives no attack on a latinum field to a craft with a regular weapon that fires at a place; its armed Attack
/// takes the place. Another armed craft in the selection attacks the field, and then all do.
#[test]
fn roots_takes_the_place_of_a_latinum_field_for_a_weapon_aimed_at_places() {
    for profile in Profile::ALL {
        let plain = sta_content::fake::db().weapons().next().unwrap().clone();
        let mut mortar = plain.clone();
        mortar.odf = "mortar".into();
        mortar.base.targets.location = Some(true);
        let mut special = mortar.clone();
        special.odf = "special".into();
        special.base.special = Some(true);
        let ship = |name: &str, weapons: &[&str]| {
            let mut d = UnitDef::new(name, "craft");
            d.hull = Fixed::from_int(100);
            d.hardpoints = weapons.iter().map(|w| Hardpoint { weapon: DefRef::new(*w), node: String::new(), arc: None }).collect();
            d
        };
        let mut b = ContentDb::builder().profile(profile)
            .unit(ship("siege", &["mortar"])).unit(ship("gunboat", &[plain.odf.as_str()])).unit(ship("caster", &[plain.odf.as_str(), "special"]))
            .unit(ship("hull", &[])).unit(UnitDef::new("field", "latinum"));
        for w in [plain.clone(), mortar, special] {
            b = b.weapon(w);
        }
        let db = b.build().unwrap();
        let make = |id: u32, odf: &str, owner: u8| crate::view::UnitView {
            id: EntityId(id), def: db.key(odf).unwrap(), owner: PlayerId(owner),
            pos: Vec3::ZERO, heading: (Fixed::ZERO, Fixed::ONE), speed: Fixed::ZERO,
            hull: [Fixed::ONE; 2], shields: [[Fixed::ZERO; 2]; 4], crew: None, energy: None, autonomy: None,
            flags: crate::view::UnitFlags::SELECTABLE, progress: None,
        };
        // The field shows an enemy, so that a click votes at all.
        let view = crate::WorldView {
            units: vec![make(1, "siege", 0), make(2, "gunboat", 0), make(3, "caster", 0), make(4, "hull", 0), make(5, "field", 1), make(6, "hull", 1)],
            ..Default::default()
        };
        let roots = profile == Profile::Fo4;
        let ids = |units: &[u32]| units.iter().copied().map(EntityId).collect::<Vec<_>>();
        let attacks = |units: &[u32], target: u32| matches!(context_order(Some(&db), &view, PlayerId(0), &ids(units), EntityId(target)), Some(Order::Attack { .. }));
        let place = |units: &[u32], target: u32| super::armed_attack_takes_the_place(&db, &view, &ids(units), EntityId(target));
        assert_eq!((attacks(&[1], 5), place(&[1], 5)), (!roots, roots), "{profile:?}");
        assert_eq!((attacks(&[1, 4], 5), place(&[1, 4], 5)), (!roots, roots), "{profile:?}: an unarmed craft has no say");
        assert!(attacks(&[1, 2], 5) && !place(&[1, 2], 5), "{profile:?}: the gunboat attacks, and so do all");
        assert!(attacks(&[3], 5) && !place(&[3], 5), "{profile:?}: a special weapon does not count");
        assert!(attacks(&[1], 6) && !place(&[1], 6), "{profile:?}: another target");
        assert!(!place(&[4], 5), "{profile:?}: nobody is armed");
    }
}
