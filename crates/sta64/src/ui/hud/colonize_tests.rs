//! UI-38: the COLONIZE command: availability, target validity, the order.

use std::sync::Arc;

use sta_content::{ColonizePodDef, ContentDb, DefRef, Hardpoint, PlanetRole, PopulationRules, Rules, UnitDef, WeaponDef, WeaponKind};
use sta_sim::colony::ColonyView;
use sta_sim::command::Order;
use sta_sim::view::{PlayerView, Relation, UnitFlags, UnitView};
use sta_sim::world::NEUTRAL;
use sta_sim::{EntityId, Fixed, PlayerId, TeamId, Vec3, WorldView};

use super::model::{Act, Page, TargetMode, grid};
use super::*;

const ME: PlayerId = PlayerId(1);
// Ids: ships 1 pod ship, 2 Borg beam ship, 3 warship, 4 pod ship without the stock flag.
// Planets 10 unowned, 11 own, 12 teammate's, 13 ally's, 14 enemy's, 15 not colonizable, 16 with a colonizer,
// 17 dying. 20 a ship of the enemy.
fn db() -> Arc<ContentDb> {
    let n = |v: i32| Fixed::from_int(v);
    let mut pod = WeaponDef::new("ui_pod", "colonizerpod", WeaponKind::Projectile);
    pod.refire = 150;
    pod.colonize = Some(ColonizePodDef { party_size: n(100), orbit_range: n(150) });
    let beam = WeaponDef::new("ui_colbeam", "colonybm", WeaponKind::Beam);
    let mut gun = WeaponDef::new("ui_gun", "phaser", WeaponKind::Beam);
    gun.damage = Fixed::ONE;
    let flag = Arc::new(sta_odf::resolve("s", &mut |_| Some("colony_ship = 1".into())).unwrap());
    let ship = |odf: &str, class: &str, weapon: &str, flagged: bool| {
        let mut s = UnitDef::new(odf, class);
        s.movement.max_speed = Fixed::ONE;
        s.hardpoints = vec![Hardpoint { weapon: DefRef::new(weapon), node: "hp01".into(), arc: None }];
        if flagged {
            s.raw = flag.clone();
        }
        s
    };
    let planet = |odf: &str, colonizable: bool| {
        let mut p = UnitDef::new(odf, "planet");
        p.planet_role = Some(PlanetRole::Producer);
        p.planet_colonizable = colonizable;
        p.planet_max_population = u8::from(colonizable);
        p.radius = n(100);
        p
    };
    let rules = Rules::default().with_population(PopulationRules { levels: [n(1000), n(2000), n(3000), n(5000)], civilian_rate_modifier: Fixed::from_f64(0.2) });
    let db = ContentDb::builder()
        .weapon(pod)
        .weapon(beam)
        .weapon(gun)
        .unit(ship("ui_colony", "colony", "ui_pod", true))
        .unit(ship("ui_borg_colony", "colony", "ui_colbeam", true))
        .unit(ship("ui_warship", "cruiser", "ui_gun", false))
        .unit(ship("ui_unflagged", "colony", "ui_pod", false))
        .unit(planet("ui_planet", true))
        .unit(planet("ui_dead_planet", false))
        .build()
        .unwrap();
    Arc::new(db.with_rules(rules))
}

fn feed(selected: &[u32], mutate: impl FnOnce(&mut Vec<UnitView>, &mut WorldView)) -> HudFeed {
    let db = db();
    let make = |id: u32, odf: &str, owner: PlayerId| UnitView {
        id: EntityId(id), def: db.key(odf).unwrap(), owner,
        pos: Vec3::ZERO, heading: (Fixed::ZERO, Fixed::ONE), speed: Fixed::ZERO,
        hull: [Fixed::ONE; 2], shields: [[Fixed::ZERO; 2]; 4], crew: None, energy: None, autonomy: None,
        flags: UnitFlags::SELECTABLE, progress: None,
    };
    let mut units = vec![
        make(1, "ui_colony", ME), make(2, "ui_borg_colony", ME), make(3, "ui_warship", ME), make(4, "ui_unflagged", ME),
        make(10, "ui_planet", NEUTRAL), make(11, "ui_planet", ME), make(12, "ui_planet", PlayerId(2)),
        make(13, "ui_planet", PlayerId(3)), make(14, "ui_planet", PlayerId(4)), make(15, "ui_dead_planet", NEUTRAL),
        make(16, "ui_planet", NEUTRAL), make(17, "ui_planet", NEUTRAL), make(20, "ui_warship", PlayerId(4)),
    ];
    units.iter_mut().find(|u| u.id == EntityId(17)).unwrap().flags = UnitFlags::SELECTABLE.with(UnitFlags::DYING, true);
    let player = |id: u8, team: u8, relations: Vec<(PlayerId, Relation)>| PlayerView {
        crew: None, id: PlayerId(id), team: TeamId(team), resources: Vec::new(), officers: [Fixed::ZERO; 2], eliminated: false, relations,
    };
    let mut view = WorldView {
        players: vec![
            player(1, 1, vec![(PlayerId(3), Relation::Ally), (PlayerId(4), Relation::Enemy)]),
            player(2, 1, Vec::new()), player(3, 3, Vec::new()), player(4, 4, Vec::new()),
        ],
        colonies: vec![ColonyView { id: EntityId(16), population: Fixed::ZERO, max_population: Fixed::from_int(1000), colonizer: Some(EntityId(9)) }],
        ..Default::default()
    };
    mutate(&mut units, &mut view);
    view.units = units;
    HudFeed { view: Arc::new(view), player: ME, selected: selected.iter().copied().map(EntityId).collect(), content: Some(db), ..Default::default() }
}

fn colonize(f: &HudFeed, planet: u32) -> Option<(Vec<Order>, Vec<EntityId>)> {
    target_order(f, TargetMode::Colonize, Some(EntityId(planet)), None)
}

#[test]
fn offered_for_pod_colony_ships_of_the_stock_command_source_only() {
    let offered = |sel: &[u32]| target_mode_available(&feed(sel, |_, _| {}), TargetMode::Colonize);
    assert!(offered(&[1]));
    assert!(!offered(&[2]), "a Borg beam ship: the sim refuses its order");
    assert!(!offered(&[3]), "a warship");
    assert!(!offered(&[4]), "no `colony_ship` flag, the command's source");
    assert!(!offered(&[]));
    // As Mine: shown when any selected unit can, the order goes to those.
    assert!(offered(&[3, 1]));
    // A welding / building ship takes nothing.
    assert!(!target_mode_available(&feed(&[1], |u, _| u[0].flags = UnitFlags::SELECTABLE.with(UnitFlags::BUILDING, true)), TargetMode::Colonize));
    // Someone else's ship is not ours to order.
    assert!(!target_mode_available(&feed(&[1], |u, _| u[0].owner = PlayerId(4)), TargetMode::Colonize));
}

#[test]
fn grid_shows_the_button_with_the_stock_sprite_only_for_colony_ships() {
    let on = grid(&feed(&[1], |_, _| {}), Page::Top);
    let b = on.iter().find(|b| b.act == Act::Target(TargetMode::Colonize)).expect("COLONIZE button");
    assert_eq!(b.sprite_names, ["b_colonize"]);
    assert_eq!(b.cell, 8);
    assert!(on.iter().any(|b| b.act == Act::Target(TargetMode::Move)), "the colony ship still moves");
    for sel in [&[3][..], &[2], &[4]] {
        assert!(!grid(&feed(sel, |_, _| {}), Page::Top).iter().any(|b| b.act == Act::Target(TargetMode::Colonize)), "{sel:?}");
    }
}

#[test]
fn target_validity_follows_the_sims_gate() {
    let f = feed(&[1], |_, _| {});
    assert!(colonize(&f, 10).is_some(), "unowned");
    assert!(colonize(&f, 11).is_some(), "own");
    assert!(colonize(&f, 12).is_none(), "a teammate's");
    assert!(colonize(&f, 13).is_none(), "an ally's");
    assert!(colonize(&f, 14).is_none(), "an enemy's");
    assert!(colonize(&f, 20).is_none(), "a ship");
    assert!(colonize(&f, 1).is_none(), "the colony ship itself");
    assert!(colonize(&f, 15).is_none(), "a planet that is not colonizable");
    assert!(colonize(&f, 16).is_none(), "another colonizer is at work");
    assert!(colonize(&f, 17).is_none(), "a dying planet");
    assert!(colonize(&f, 99).is_none(), "not in the view");
    assert!(target_order(&f, TargetMode::Colonize, None, Some(Vec3::ZERO)).is_none(), "ground is not a planet");
}

#[test]
fn a_planet_with_no_hull_is_refused_even_when_not_flagged_dying() {
    let f = feed(&[1], |units, _| {
        let p = units.iter_mut().find(|u| u.id == EntityId(10)).unwrap();
        assert!(!p.flags.contains(UnitFlags::DYING));
        p.hull = [Fixed::ZERO; 2];
    });
    assert!(colonize(&f, 10).is_none(), "hull 0 is not alive, as the sim's alive()");
}

#[test]
fn issues_order_colonize_for_the_colony_ships_of_the_selection() {
    let f = feed(&[1], |_, _| {});
    let (orders, ids) = colonize(&f, 10).unwrap();
    assert!(matches!(orders.as_slice(), [Order::Colonize { units, planet: EntityId(10) }] if units == &[EntityId(1)]));
    assert_eq!(ids, [EntityId(1)]);
    // A mixed selection: only the colony ship takes part.
    let (orders, ids) = colonize(&feed(&[3, 1], |_, _| {}), 11).unwrap();
    assert!(matches!(orders.as_slice(), [Order::Colonize { units, planet: EntityId(11) }] if units == &[EntityId(1)]));
    assert_eq!(ids, [EntityId(1)]);
    // No colony ship among them: nothing.
    assert!(colonize(&feed(&[3], |_, _| {}), 10).is_none());
}

#[test]
fn without_population_rules_no_planet_is_a_target() {
    let mut f = feed(&[1], |_, _| {});
    // The pod ship and planet definitions exist but the content has no population rules.
    let mut b = ContentDb::builder();
    for w in f.content.as_deref().unwrap().weapons() { b = b.weapon(w.clone()); }
    for u in f.content.as_deref().unwrap().units() { b = b.unit(u.clone()); }
    f.content = Some(Arc::new(b.build().unwrap()));
    assert!(colonize(&f, 10).is_none());
}

#[test]
fn visible_planet_population_tracks_the_colony_and_clears_in_fog() {
    use super::status::population_text;

    let mut f = feed(&[10], |_, _| {});
    let planet = EntityId(10);
    assert_eq!(population_text(&f, planet).as_deref(), Some("Population 0/1000"));
    assert_eq!(population_text(&f, EntityId(15)).as_deref(), Some("Population 0/0"));
    assert_eq!(population_text(&f, EntityId(1)), None);
    let view = Arc::make_mut(&mut f.view);
    view.colonies.insert(0, ColonyView {
        id: planet,
        population: Fixed::from_int(125),
        max_population: Fixed::from_int(1000),
        colonizer: None,
    });
    assert_eq!(population_text(&f, planet).as_deref(), Some("Population 125/1000"));
    Arc::make_mut(&mut f.view).visibility = vec![(ME, Vec::new())];
    assert_eq!(population_text(&f, planet), None);
}

/// Stock A2's `planet.odf` gives colonized planets `buildItem0 = "shield"`.
/// Exercise the mounted definition, the ownership transition, and the ordinary HUD build action.
#[test]
fn stock_a2_colonized_planet_offers_its_authored_shield_build() {
    use sta_content::{MapDef, OdfIndex};
    use sta_sim::command::{Command, CommandKind, Edit};
    use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
    use sta_sim::{Sim, SimEvent, WorldSource};

    let Ok(root) = std::env::var("STA64_TEST_A2_STOCK_INSTALL") else { return };
    let overlay = std::env::var("STA64_TEST_A2_STOCK_MOD").ok();
    let vfs = sta_vfs::Vfs::mount_install(std::path::Path::new(&root), overlay.as_deref()).expect("Armada II mount");
    let (index, _) = OdfIndex::build(&vfs);
    let (db, _) = ContentDb::load(&vfs, &index).expect("stock A2 content");
    let planet_def = db.key("PB_CLSSM").and_then(|key| db.unit(key)).expect("Class M planet");
    let shield = db.key("shield").expect("planetary shield definition");
    assert_eq!(planet_def.planet_role, Some(PlanetRole::Producer));
    assert!(planet_def.build.list.iter().any(|item| item.key == shield), "stock planet.odf buildItem0");
    assert!(db.key("fcolony").is_some(), "stock Federation colony ship");
    let db = Arc::new(db);
    let seat = |id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "federation".into(), control: Control::Human };
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 1,
        map: Arc::new(MapDef::empty()),
        content: db.clone(),
        players: vec![seat(0), seat(1)],
        options: GameOptions::default(),
    });
    let send = |sim: &mut Sim, player: PlayerId, kind: CommandKind| {
        let out = sim.step(&[Command { player, seq: 0, kind }]);
        assert!(!out.events.iter().any(|event| matches!(event, SimEvent::Rejected { .. })), "command rejected: {:?}", out.events);
    };
    let spawn = |sim: &mut Sim, odf: &str, owner: PlayerId, pos: Vec3| {
        let key = db.key(odf).unwrap();
        send(sim, PlayerId::BENCH, CommandKind::Edit(Edit::Spawn {
            odf: key, player: owner, pos, heading: (Fixed::ZERO, Fixed::ONE),
        }));
        sim.view().units.iter().find(|unit| unit.def == key && unit.owner == owner)
            .expect("the requested object was spawned").id
    };
    let planet = spawn(&mut sim, "PB_CLSSM", NEUTRAL, Vec3::ZERO);
    let ship = spawn(&mut sim, "fcolony", PlayerId(0), Vec3::ZERO);
    let planet_feed = |sim: &Sim| HudFeed {
        view: sim.view(), player: PlayerId(0), selected: vec![planet], content: Some(db.clone()), ..Default::default()
    };
    assert!(grid(&planet_feed(&sim), Page::Top).is_empty(), "neutral planet has no build commands");
    send(&mut sim, PlayerId(0), CommandKind::Order(Order::Colonize { units: vec![ship], planet }));
    for _ in 0..3_000 {
        if sim.view().unit(planet).is_some_and(|unit| unit.owner == PlayerId(0)) { break; }
        sim.step(&[]);
    }
    let player = PlayerId(0);
    assert_eq!(sim.view().unit(planet).unwrap().owner, player, "colony ship must finish colonization");
    let price = &db.unit(shield).unwrap().build.cost;
    for (slot, &amount) in price.iter().enumerate().filter(|(_, amount)| **amount > Fixed::ZERO) {
        send(&mut sim, PlayerId::BENCH, CommandKind::Edit(Edit::Cargo(player, slot as u8, amount)));
    }
    let crew = db.unit(shield).unwrap().crew;
    if crew > Fixed::ZERO {
        send(&mut sim, PlayerId::BENCH, CommandKind::Edit(Edit::TeamCrew(player, crew)));
    }
    let f = planet_feed(&sim);
    assert!(f.view.colonies.iter().any(|colony| colony.id == planet && colony.population > Fixed::ZERO));
    let opener = grid(&f, Page::Top).into_iter().find(|button| button.act == Act::OpenBuild).expect("Research menu opener");
    assert_eq!(opener.sprite_names, ["b_research"]);
    let shield_button = grid(&f, Page::Build).into_iter().find(|button| {
        matches!(&button.act, Act::Build { what, .. } if *what == shield)
    }).expect("authored planetary shield build item");
    assert_eq!(shield_button.look, super::model::Look::Ready);
    let (kind, units) = super::model::command(&f, &shield_button.act).expect("HUD build command");
    assert_eq!(units, [planet]);
    assert!(matches!(&kind, CommandKind::Order(Order::Build { builder, what, at: None }) if *builder == planet && *what == shield));
    send(&mut sim, player, kind);
    assert!(sim.production_view().iter().any(|queue| queue.builder == planet &&
        queue.jobs.iter().any(|job| job.def == shield && job.paid && job.started)));
}
