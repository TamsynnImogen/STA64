//! Starting strengths are shared spawn rules, never a HUD-only substitution.

use std::sync::Arc;

use sta_content::{ContentDb, Features, MapDef, MapObject, Overrides, Profile, UnitDef};
use sta_core::{Fixed, PlayerId, TeamId, Vec3};
use sta_sim::command::{Command, CommandKind, Edit, Order};
use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use sta_sim::world::Entity;
use sta_sim::{Sim, SimEvent, WorldSource};

const HEADING: (Fixed, Fixed) = (Fixed::ZERO, Fixed::ONE);

fn n(value: i32) -> Fixed {
    Fixed::from_int(value)
}

fn object(name: &str) -> MapObject {
    MapObject {
        odf: name.into(),
        owner: Some(0),
        pos: Vec3::ZERO,
        heading: HEADING,
        label: None,
        initial: None,
    }
}

fn setup(content: Arc<ContentDb>, objects: Vec<MapObject>) -> GameSetup {
    let mut map = MapDef::empty();
    map.objects = objects;
    GameSetup {
        seed: 67,
        map: Arc::new(map),
        content,
        players: (0..2)
            .map(|id| PlayerSetup {
                id: PlayerId(id),
                team: TeamId(id),
                race: "fx".into(),
                control: Control::Idle,
            })
            .collect(),
        options: GameOptions::default(),
    }
}

#[test]
fn entity_initialization_preserves_partial_zero_and_directional_strengths() {
    let mut def = UnitDef::new("partial", "craft");
    def.hull = n(200);
    def.shields.max = n(80);
    for directional in [false, true] {
        let mut features = Features::default();
        features.directional_shields = directional;
        let full = Entity::from_def(&def, &features, PlayerId(0), Vec3::ZERO, HEADING);
        assert_eq!(full.hull, [n(200); 2]);
        assert_eq!(full.shields.view(), [[n(80); 2]; 4]);
        for (hull, shield) in [(90, 20), (0, 0)] {
            let mut partial = def.clone();
            partial.initial_hull = Some(n(hull));
            partial.initial_shields = Some(n(shield));
            let unit = Entity::from_def(&partial, &features, PlayerId(0), Vec3::ZERO, HEADING);
            assert_eq!(unit.hull, [n(hull), n(200)]);
            assert_eq!(unit.shields.view(), [[n(shield), n(80)]; 4]);
            assert_eq!(
                unit.shields.now,
                if directional {
                    [n(shield); 4]
                } else {
                    [n(shield), n(0), n(0), n(0)]
                }
            );
        }
    }
}

/// Starting values below the maxima. Only STA64's own profile reads the shield current from an ODF (no
/// game does); no profile reads `curHealth`, so the starting hull is set in code.
fn partial_start(initial: i32) -> Arc<ContentDb> {
    let text = "classLabel = \"craft\"\nmaxHealth = 150\nmaxShields = 150\ncurShields = 75\n";
    let (db, warnings) = sta_content::odf::load_with(
        Profile::Native,
        &Overrides::default(),
        &["partial".into()],
        &mut |_, _| Some(text.to_owned()),
    )
    .unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let mut def = db.unit(db.key("partial").unwrap()).unwrap().clone();
    def.initial_hull = Some(n(initial));
    let builder = ContentDb::builder().profile(db.profile()).features(db.features().clone()).unit(def);
    Arc::new(builder.build().unwrap())
}

#[test]
fn loaded_starting_values_reach_map_script_view_and_save_without_refilling() {
    let db = partial_start(75);
    let game = setup(db.clone(), vec![object("partial")]);
    let mut sim = Sim::from_setup(&game);
    let first = sim.view().units[0].id;
    assert_eq!(sim.unit(first).unwrap().hull, [n(75), n(150)]);
    assert_eq!(
        sim.view().unit(first).unwrap().shields,
        [[n(75), n(150)]; 4]
    );

    let second = sim
        .spawn_def(db.key("partial").unwrap(), PlayerId(0), Vec3::ZERO, HEADING)
        .unwrap();
    assert_eq!(sim.unit(second).unwrap().hull, [n(75), n(150)]);
    assert_eq!(
        sim.unit(second).unwrap().shields.view(),
        [[n(75), n(150)]; 4]
    );
    sim.step(&[Command {
        player: PlayerId::SCRIPT,
        seq: 1,
        kind: CommandKind::Edit(Edit::Hull(first, n(40))),
    }]);
    let bytes = sim.snapshot();
    let restored = Sim::from_snapshot(&bytes, Some(db)).unwrap();
    assert_eq!(restored.unit(first).unwrap().hull, [n(40), n(150)]);
    assert_eq!(
        restored.unit(first).unwrap().shields.view(),
        [[n(75), n(150)]; 4]
    );
    assert_eq!(restored.snapshot(), bytes);
    assert_eq!(restored.digest(), sim.digest());
    assert!(
        Sim::from_snapshot(&bytes, Some(partial_start(74))).is_err(),
        "changed starting rules must fail content admission"
    );
}

#[test]
fn armada_one_empty_scrap_hold_rejects_mining_even_after_restore() {
    let load = |body: &str| {
        let (db, _) = sta_content::odf::load_with(
            Profile::Sta1Classic,
            &Overrides::default(),
            &["carrier".into(), "source".into()],
            &mut |file, _| match file {
                "carrier.odf" => Some(format!("classLabel = freighter\nmaxHealth = 79\naiName = \"{}\"\n{body}", sta_content::Controller::Craft.ai_name())),
                "source.odf" => Some("classLabel = scrap\nresource = dilithium\n".into()),
                _ => None,
            },
        )
        .unwrap();
        Arc::new(db)
    };
    let empty = load("maxScrap = 0\n");
    let default = load("");
    assert_ne!(empty.digest(), default.digest());
    for (db, denied) in [
        (empty, true),
        (default, false),
        (load("maxScrap = 17\n"), false),
    ] {
        let game = setup(db.clone(), vec![object("carrier")]);
        let mut sim = Sim::from_setup(&game);
        let ship = sim.view().units[0].id;
        let node = sim
            .spawn_def(
                db.key("source").unwrap(),
                sta_sim::world::NEUTRAL,
                Vec3 {
                    x: n(83),
                    ..Vec3::ZERO
                },
                HEADING,
            )
            .unwrap();
        let capacity = db.unit(db.key("carrier").unwrap()).unwrap().max_dilithium;
        assert_eq!(capacity == Fixed::ZERO, denied);
        let mut restored = Sim::from_snapshot(&sim.snapshot(), Some(db)).unwrap();
        for world in [&mut sim, &mut restored] {
            assert_eq!(
                world.view().mission_cargo.hold(ship).unwrap().capacity,
                capacity
            );
            let out = world.step(&[Command {
                player: PlayerId(0),
                seq: 1,
                kind: CommandKind::Order(Order::Mine {
                    units: vec![ship],
                    node,
                }),
            }]);
            let rejected = out
                .events
                .iter()
                .any(|ev| matches!(ev, SimEvent::Rejected { .. }));
            assert_eq!(rejected, denied, "{:?}", out.events);
        }
        assert_eq!(restored.digest(), sim.digest());
        assert_eq!(restored.snapshot(), sim.snapshot());
    }
}

#[test]
fn completed_yard_production_uses_authored_starting_pools() {
    let fake = sta_content::fake::db();
    let mut builder = ContentDb::builder()
        .profile(fake.profile())
        .features(fake.features().clone());
    for weapon in fake.weapons() {
        builder = builder.weapon(weapon.clone());
    }
    for source in fake.units() {
        let mut def = source.clone();
        if def.odf == "fx_cruiser" {
            def.initial_hull = Some(n(90));
            def.initial_shields = Some(n(20));
            def.shields.recharge = Fixed::ZERO;
            def.build.ticks = 2;
            def.build.cost.clear();
            def.build.officers = Fixed::ZERO;
        }
        builder = builder.unit(def);
    }
    let db = Arc::new(builder.build().unwrap());
    let mut sim = Sim::from_setup(&setup(db.clone(), vec![object("fx_yard")]));
    let yard = sim.view().units[0].id;
    let order = Command {
        player: PlayerId(0),
        seq: 1,
        kind: CommandKind::Order(Order::Build {
            builder: yard,
            what: db.key("fx_cruiser").unwrap(),
            at: None,
        }),
    };
    let mut events = sim.step(&[order]).events;
    for _ in 0..5 {
        events.extend(sim.step(&[]).events);
    }
    assert!(
        !events
            .iter()
            .any(|event| matches!(event, SimEvent::Rejected { .. })),
        "{events:?}"
    );
    let id = events
        .iter()
        .find_map(|event| match event {
            SimEvent::Built { id, .. } => Some(*id),
            _ => None,
        })
        .expect("yard completed the ship");
    let unit = sim.unit(id).unwrap();
    assert_eq!(unit.hull, [n(90), n(800)]);
    assert_eq!(unit.shields.view(), [[n(20), n(400)]; 4]);
    assert_eq!(sim.view().unit(id).unwrap().hull, unit.hull);
}

#[test]
fn installed_classic_constructor_has_live_health_derived_shields() {
    let Ok(root) = std::env::var("STA64_POOL_TEST_INSTALL") else {
        return;
    };
    let active_mod = std::env::var("STA64_POOL_TEST_MOD").unwrap_or_else(|_| "STA2 Classic".into());
    let vfs = sta_vfs::Vfs::mount_install(std::path::Path::new(&root), Some(&active_mod)).unwrap();
    let (index, _) = sta_content::OdfIndex::build(&vfs);
    let (db, warnings) = ContentDb::load(&vfs, &index).unwrap();
    assert!(matches!(db.profile(), Profile::Sta2Classic | Profile::Fo4));
    let def = db
        .unit(db.key("fconst").expect("installed Classic constructor"))
        .unwrap();
    for key in ["maxShield", "maxShields", "curShield", "curShields"] {
        assert!(
            def.raw.raw(key).is_none(),
            "fixture now explicitly supplies {key}; update the installed-data check"
        );
    }
    assert!(def.hull > Fixed::ZERO);
    assert_eq!(def.shields.max, def.hull);
    assert_eq!(
        def.initial_shields.unwrap_or(def.shields.max),
        def.initial_hull.unwrap_or(def.hull)
    );
    let db = Arc::new(db);
    let sim = Sim::from_setup(&setup(db, vec![object("fconst")]));
    let view = sim.view();
    let unit = &view.units[0];
    assert_eq!(unit.shields, [unit.hull; 4]);
    eprintln!(
        "{active_mod} fconst: live hull {:?}, live shields {:?}; {} existing content warnings",
        unit.hull,
        unit.shields,
        warnings.len()
    );
}

#[test]
fn authored_quad_and_scalar_ships_keep_independent_pools_through_spawn_and_restore() {
    for profile in Profile::ALL.into_iter().filter(|p| p.is_armada2()) {
        let (db, _) = sta_content::odf::load_with(
            profile,
            &Overrides::default(),
            &["quad".into(), "plain".into()],
            &mut |name, version| {
                if version != 0 {
                    return None;
                }
                let flag = if name.starts_with("quad") { "on" } else { "off" };
                Some(format!(
                    "classLabel = \"craft\"\nmaxHealth = 100\nmaxShields = 80\ndirectionalShields = {flag}\nforwardShieldStrength = 40\naftShieldStrength = 10\n"
                ))
            },
        ).unwrap();
        let db = Arc::new(db);
        let game = setup(db.clone(), vec![object("quad")]);
        let mut sim = Sim::from_setup(&game);
        let first = sim.view().units[0].id;
        let expected = [40, 10, 15, 15].map(|cap| [n(cap); 2]);
        assert_eq!(sim.view().unit(first).unwrap().shields, expected, "{profile:?}");
        for name in ["quad", "plain"] {
            let id = sim.spawn_def(db.key(name).unwrap(), PlayerId(0), Vec3::ZERO, HEADING).unwrap();
            let shields = &sim.unit(id).unwrap().shields;
            assert_eq!(shields.directional, name == "quad");
            assert_eq!(shields.view(), if name == "quad" { expected } else { [[n(80); 2]; 4] });
        }
        let bytes = sim.snapshot();
        let restored = Sim::from_snapshot(&bytes, Some(db)).unwrap();
        assert_eq!(restored.view().unit(first).unwrap().shields, expected);
        assert_eq!(restored.digest(), sim.digest());
        assert_eq!(restored.snapshot(), bytes);
    }
}

#[test]
fn active_shield_pools_share_unallocated_capacity_and_restore_the_same_layout() {
    for profile in Profile::ALL.into_iter().filter(|p| p.is_armada2()) {
        for (mode, expected) in [
            (1, [90, 30, 60, 60]),
            (2, [90, 0, 75, 75]),
            (3, [0, 30, 105, 105]),
            (4, [90, 150, 0, 0]),
            (5, [0, 0, 120, 120]),
        ] {
            let aft = if mode == 4 { 0 } else { 30 };
            let body = format!("classLabel = \"craft\"\nmaxHealth = 500\nmaxShields = 240\ndirectionalShields = {mode}\nforwardShieldStrength = 90\naftShieldStrength = {aft}\n");
            let (db, _) = sta_content::odf::load_with(profile, &Overrides::default(), &["ship".into()],
                &mut |_, layer| (layer == 0).then(|| body.clone())).unwrap();
            let db = Arc::new(db);
            let sim = Sim::from_setup(&setup(db.clone(), vec![object("ship")]));
            let view = sim.view();
            let slots = view.units[0].shields;
            assert_eq!(slots, expected.map(|cap| [n(cap); 2]), "{profile:?} mode {mode}");
            let restored = Sim::from_snapshot(&sim.snapshot(), Some(db)).unwrap();
            assert_eq!(restored.view().units[0].shields, slots);
            assert_eq!(restored.digest(), sim.digest());
        }
    }
}
