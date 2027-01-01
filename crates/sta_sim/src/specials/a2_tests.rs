use std::sync::Arc;

use sta_content::{
    A2Effect, A2SpecialDef, A2Target, ContentDb, DefRef, Hardpoint, MapDef, MoveStats, Profile,
    UnitDef, WeaponDef, WeaponKind,
};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};

use crate::command::{Command, CommandKind, Edit, Order, Subsystem, Target};
use crate::event::SimEvent;
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, WorldSource};

fn fixed(n: i32) -> Fixed {
    Fixed::from_int(n)
}

fn pos(x: i32) -> Vec3 {
    Vec3 {
        x: fixed(x),
        ..Vec3::ZERO
    }
}

fn ship(name: &str, mounts: &[&str]) -> UnitDef {
    let mut u = UnitDef::new(name, "craft");
    u.hardpoints = mounts
        .iter()
        .map(|&name| Hardpoint {
            weapon: DefRef::new(name),
            node: "hp01".into(),
            arc: None,
        })
        .collect();
    u.movement = MoveStats::from_f32(100.0, 1.5, 1.6, 1.6, 0.3);
    u.hull = fixed(200);
    u.crew = fixed(40);
    u.special_energy_max = fixed(200);
    u.system_hit_points = [fixed(100); 5];
    u.sensor = fixed(210);
    u
}

/// R5: a computer override that has hit is listed for its visual (firer, target, weapon, the tick of the hit) while
/// its takeover runs, then no more.
#[test]
fn a_computer_override_hit_is_listed_for_its_visual_while_it_runs() {
    use sta_content::stock_special::StockSpecial;
    let take = special("override_fixture", A2Effect::Stock(StockSpecial::ComputerOverride), A2Target::Entity, false);
    let db = ContentDb::builder().profile(Profile::Sta2Classic)
        .unit(ship("caster", &["override_fixture"])).unit(ship("target", &[])).weapon(take)
        .build().unwrap();
    let mut sim = setup(db);
    let caster = spawn(&mut sim, "caster", 0, 0);
    let target = spawn(&mut sim, "target", 1, 50);
    let weapon = sim.content().unwrap().key("override_fixture").unwrap();
    let out = sim.step(&[cast(0, caster, 0, Target::Entity(target))]);
    // Before: the view did not say an override had hit.
    let rows = &out.view.appearance.overrides;
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!((rows[0].target, rows[0].source, rows[0].weapon), (target, caster, weapon));
    assert!(rows[0].hit <= out.view.clock);
    for _ in 0..8 {
        sim.step(&[]);
    }
    assert!(sim.view().appearance.overrides.is_empty());
}

/// While a computer override holds a unit, the view names the owner it took the unit from (the engine's true team,
/// read from the executable, static); once the takeover ends the row is gone.
#[test]
fn a_takeover_lists_the_real_owner_while_it_runs() {
    use sta_content::stock_special::StockSpecial;
    let take = special("override_fixture", A2Effect::Stock(StockSpecial::ComputerOverride), A2Target::Entity, false);
    let db = ContentDb::builder().profile(Profile::Sta2Classic)
        .unit(ship("caster", &["override_fixture"])).unit(ship("target", &[])).weapon(take)
        .build().unwrap();
    let mut sim = setup(db);
    let caster = spawn(&mut sim, "caster", 0, 0);
    let target = spawn(&mut sim, "target", 1, 50);
    let original = sim.unit(target).unwrap().owner;
    let out = sim.step(&[cast(0, caster, 0, Target::Entity(target))]);
    assert_ne!(out.view.unit(target).unwrap().owner, original, "taken over");
    assert_eq!(out.view.real_owners, vec![(target, original)]);
    assert_eq!(out.view.real_owner(target), Some(original));
    assert_eq!(out.view.real_owner(caster), out.view.unit(caster).map(|u| u.owner));
    for _ in 0..8 {
        sim.step(&[]);
    }
    let view = sim.view();
    assert!(view.real_owners.is_empty());
    assert_eq!(view.unit(target).unwrap().owner, original);
}

fn special(name: &str, effect: A2Effect, target: A2Target, projectile: bool) -> WeaponDef {
    let mut w = WeaponDef::new(
        name,
        name,
        if projectile {
            WeaponKind::Projectile
        } else {
            WeaponKind::Beam
        },
    );
    w.initial_shot_delay_modifier = Some(Fixed::ZERO); // ready at once
    w.base.special = Some(true);
    w.range = fixed(200);
    w.energy_cost = fixed(30);
    w.shot_speed = fixed(1000);
    w.refire = 4;
    w.a2_special = Some(A2SpecialDef {
        effect,
        target,
        duration: 7,
        flight: 100,
        max_targets: 1,
        hit_condition: 0,
        projectile,
    });
    w
}

fn world() -> Sim {
    let mut unknown = WeaponDef::new("unknown", "odd", WeaponKind::Beam);
    unknown.base.special = Some(true);
    unknown.damage = fixed(200);
    unknown.range = fixed(200);
    let mut caster = ship(
        "caster",
        &["inhibitor", "jammer", "recharge", "destruct", "holding"],
    );
    caster.self_destruct_blast = Some(sta_content::SelfDestructBlast {
        damage: fixed(40),
        radius_factor: Fixed::ONE,
        rate: fixed(300),
        variance: Fixed::ZERO,
        crew_loss: Default::default(), rows: None,
    });
    let profile = Profile::Sta2Classic;
    let db = ContentDb::builder()
        .profile(profile)
        .features(profile.features())
        .unit(caster)
        .unit(ship("target", &["unknown"]))
        .weapon(special(
            "inhibitor",
            A2Effect::Myotron,
            A2Target::Immediate,
            true,
        ))
        .weapon(special(
            "jammer",
            A2Effect::SensorJammer,
            A2Target::Entity,
            false,
        ))
        .weapon(special(
            "recharge",
            A2Effect::RestoreEnergy(fixed(60)),
            A2Target::Immediate,
            false,
        ))
        .weapon(special(
            "destruct",
            A2Effect::SelfDestruct(fixed(120)),
            A2Target::Immediate,
            false,
        ))
        .weapon(special(
            "holding",
            A2Effect::HoldingBeam {
                delay: 2,
                interval: 2,
                party: fixed(4),
            },
            A2Target::Entity,
            false,
        ))
        .weapon(unknown)
        .build()
        .unwrap();
    setup(db)
}

fn setup(db: ContentDb) -> Sim {
    let seat = |p| PlayerSetup {
        id: PlayerId(p),
        team: TeamId(p),
        race: "test".into(),
        control: Control::Idle,
    };
    Sim::from_setup(&GameSetup {
        seed: 3,
        content: Arc::new(db),
        map: Arc::new(MapDef::empty()),
        options: GameOptions::default(),
        players: vec![seat(0), seat(1)],
    })
}

fn spawn(sim: &mut Sim, name: &str, player: u8, x: i32) -> EntityId {
    let key = sim.content.as_ref().unwrap().key(name).unwrap();
    sim.spawn_def(key, PlayerId(player), pos(x), (Fixed::ONE, Fixed::ZERO))
        .unwrap()
}

fn cast(player: u8, id: EntityId, slot: u8, target: Target) -> Command {
    Command {
        player: PlayerId(player),
        seq: 0,
        kind: CommandKind::Order(Order::Special {
            units: vec![id],
            slot,
            target,
        }),
    }
}

#[test]
fn armada_one_containment_breach_drains_hostile_crew_and_survives_a_save() {
    let mut breach = special("breach", A2Effect::ContainmentBreach, A2Target::Immediate, false);
    let rule = breach.a2_special.as_mut().unwrap();
    rule.hit_condition = 2;
    rule.duration = 30;
    let mut target = ship("target", &[]);
    target.casualty.life_support_loss = fixed(50);
    let profile = Profile::Sta1Classic;
    let rules = sta_content::Rules::from_header("float BLACKHOLE_PATHING_SAFETY_COEFFICIENT = 2.5;").0;
    let build_db = |weapon| ContentDb::builder().profile(profile).features(profile.features())
        .unit(ship("caster", &["breach"])).unit(target.clone()).weapon(weapon)
        .build().unwrap().with_rules(rules.clone());
    let mut old_weapon = breach.clone();
    old_weapon.a2_special = None;
    let mut old = setup(build_db(old_weapon));
    let caster = spawn(&mut old, "caster", 0, 0);
    let enemy = spawn(&mut old, "target", 1, 100);
    let ally = spawn(&mut old, "target", 0, -70);
    let farther_enemy = spawn(&mut old, "target", 1, 160);
    let previous = crate::snapshot::chain::legacy(&old.snapshot(), crate::snapshot::chain::A1_ALLIED_VICTORY,
        crate::snapshot::PRE_A1_CONTAINMENT_BREACH_FORMAT);
    let db = Arc::new(build_db(breach));
    assert_ne!(old.content.as_ref().unwrap().hash(), db.hash());
    let mut sim = Sim::from_snapshot(&previous, Some(db.clone())).unwrap();

    let system = |sim: &Sim, id| sim.subsystem_state(id, Subsystem::LifeSupport).unwrap();
    let crew = |sim: &Sim, id| sim.unit(id).unwrap().crew.unwrap()[0];
    let before = crew(&sim, enemy);
    sim.step(&[cast(0, caster, 0, Target::None)]);
    assert_eq!(system(&sim, enemy), (false, Fixed::ZERO));
    assert!(system(&sim, ally).0);
    assert!(system(&sim, farther_enemy).0);
    assert!(system(&sim, caster).0);

    let mut restored = Sim::from_snapshot(&sim.snapshot(), Some(db)).unwrap();
    for _ in 0..30 {
        sim.step(&[]);
        restored.step(&[]);
    }
    assert!(system(&sim, enemy).0);
    assert!(crew(&sim, enemy) < before);
    assert_eq!(crew(&sim, ally), before);
    assert_eq!(crew(&sim, farther_enemy), before);
    assert_eq!(sim.snapshot(), restored.snapshot());
}

#[test]
fn armada_one_area_specials_use_grid_order_and_can_hit_neutral_craft() {
    use sta_content::def::{A1AreaCannon, A1AreaRelation};
    use crate::{replay::Recorder, view::Relation};

    let mut jammer = special("jammer", A2Effect::SensorJammer, A2Target::Immediate, false);
    jammer.a2_special.as_mut().unwrap().hit_condition = 2;
    let old_jammer = jammer.clone();
    jammer.a1_area_cannon = Some(A1AreaCannon { max_targets: 1, relation: A1AreaRelation::NonAllies });
    let build = |weapon| Arc::new(ContentDb::builder().profile(Profile::Sta1Classic)
        .unit(ship("caster", &["jammer"])).unit(ship("target", &[])).weapon(weapon).build().unwrap());
    let db = build(jammer);
    let mut setup = GameSetup {
        seed: 19, content: db.clone(), map: Arc::new(MapDef::empty()), options: GameOptions::default(),
        players: [0, 1].map(|n| PlayerSetup { id: PlayerId(n), team: TeamId(n),
            race: String::new(), control: Control::Human }).into(),
    };
    let edit = |seq, edit| Command { player: PlayerId::SCRIPT, seq, kind: CommandKind::Edit(edit) };
    let spawn = |seq, name, player, x| edit(seq, Edit::Spawn {
        odf: db.key(name).unwrap(), player: PlayerId(player), pos: pos(x), heading: (Fixed::ZERO, Fixed::ONE),
    });
    let caster = EntityId(1);
    let neutral = EntityId(3);
    let opening = [spawn(0, "caster", 0, 0)];
    let arrivals = [
        spawn(1, "target", 1, -190), spawn(2, "target", 1, -170),
        spawn(3, "target", 1, 40), spawn(4, "target", 0, -180),
        edit(5, Edit::SetRelation { from: PlayerId(0), to: PlayerId(1), relation: Relation::Neutral }),
    ];
    let fire = [cast(0, caster, 0, Target::None)];
    let mut current = Recorder::with_interval(&setup, 1);
    current.step(&opening);
    assert!(current.step(&fire).events.iter().any(|e| matches!(e,
        SimEvent::Fired { shooter, target: Target::None, .. } if *shooter == caster)));
    for _ in 0..4 {
        current.step(&[]);
    }
    current.step(&arrivals);
    let shot = current.step(&fire);
    assert!(shot.events.iter().any(|e| matches!(e,
        SimEvent::Fired { shooter, target: Target::Entity(id), .. } if *shooter == caster && *id == neutral)), "{:?}", shot.events);
    assert!(!current.sim().subsystem_state(neutral, Subsystem::Sensors).unwrap().0);
    for id in [EntityId(2), EntityId(4), EntityId(5)] {
        assert!(current.sim().subsystem_state(id, Subsystem::Sensors).unwrap().0);
    }

    setup.content = build(old_jammer);
    let mut old = Recorder::with_interval(&setup, 1);
    old.step(&opening);
    old.step(&arrivals);
    assert!(!old.step(&fire).events.iter().any(|e| matches!(e, SimEvent::Fired { .. })));
    let snapshot = crate::snapshot::chain::legacy(&old.sim().snapshot(), crate::snapshot::chain::A1_HERO_FLAGS,
        crate::snapshot::PRE_A1_SPECIAL_AREA_CANNON_FORMAT);
    assert!(Sim::from_snapshot(&snapshot, Some(db.clone())).is_ok());
    let expected = old.sim().view();
    assert_eq!(old.finish().play(db).unwrap().view(), expected);
}

#[test]
fn a_gravity_mine_outlives_its_layer_and_only_slows_enemies() {
    use sta_content::stock_special::StockSpecial;
    for profile in [Profile::Sta1Classic, Profile::Sta2Classic] {
        let mine = special("gravity", A2Effect::Stock(StockSpecial::GravityMine {
            fraction: Fixed::from_f64(0.5), radius: fixed(150),
        }), A2Target::Immediate, true);
        let db = ContentDb::builder().profile(profile)
            .unit(ship("layer", &["gravity"])).unit(ship("target", &[]))
            .weapon(mine).build().unwrap();
        let mut sim = setup(db);
        let layer = spawn(&mut sim, "layer", 0, 0);
        let ally = spawn(&mut sim, "target", 0, 20);
        let enemy = spawn(&mut sim, "target", 1, 400);
        assert!(sim.step(&[cast(0, layer, 0, Target::None)]).events.iter()
            .any(|e| matches!(e, SimEvent::Fired { shooter, .. } if *shooter == layer)));
        assert!(sim.despawn(layer, None));
        assert!(sim.edit_position(enemy, pos(70)));
        let mut loaded = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
        for _ in 0..8 {
            assert_eq!(sim.step(&[]).view.digest, loaded.step(&[]).view.digest);
        }
        assert_eq!(sim.specials.gravity_slow(enemy, sim.tick), Some(Fixed::from_f64(0.5)));
        assert_eq!(sim.specials.gravity_slow(ally, sim.tick), None);
    }
}

#[test]
fn romulan_spy_grants_the_targets_sight_and_loses_it_at_expiry() {
    use sta_content::stock_special::StockSpecial;
    let spy = special("spy", A2Effect::Stock(StockSpecial::RomulanSpy), A2Target::Entity, false);
    let mut caster = ship("scout", &["spy"]);
    caster.sensor = fixed(90);
    let db = ContentDb::builder().profile(Profile::Sta1Classic)
        .unit(caster).unit(ship("target", &[])).weapon(spy).build().unwrap();
    let mut sim = setup(db);
    let scout = spawn(&mut sim, "scout", 0, 0);
    let target = spawn(&mut sim, "target", 1, 70);
    let remote = spawn(&mut sim, "target", 1, 220);
    let seen = |sim: &Sim| sim.view().visible_to(PlayerId(0)).iter().any(|u| u.id == remote);
    assert!(!seen(&sim));
    sim.step(&[cast(0, scout, 0, Target::Entity(target))]);
    assert!(seen(&sim));
    assert_eq!(sim.view().a1_specials.romulan_spies, [target]);
    for _ in 0..8 { sim.step(&[]); }
    assert!(!seen(&sim));
    assert!(sim.view().a1_specials.romulan_spies.is_empty());
}

#[test]
fn a_cloaked_armada_one_shrike_can_cast_its_spy_while_other_weapon_holds_still_apply() {
    use sta_content::stock_special::StockSpecial;
    let spy = special("spy", A2Effect::Stock(StockSpecial::RomulanSpy), A2Target::Entity, false);
    let definition = |allow_cloak| {
        let mut spy = spy.clone();
        spy.base.cloak_enable = allow_cloak;
        let mut cloak = WeaponDef::new("cloak", "cloakingdevice", WeaponKind::Beam);
        cloak.disable_weapons = true;
        cloak.effect_ticks = 3;
        ContentDb::builder().profile(Profile::Sta1Classic)
            .unit(ship("scout", &["cloak", "spy"]))
            .unit(ship("target", &[])).weapon(cloak).weapon(spy).build().unwrap()
    };
    let db = Arc::new(definition(Some(true)));
    let old_db = definition(None);
    assert_ne!(db.hash(), old_db.hash());
    let legacy = db.with_legacy_a1_cloaked_specials(old_db.hash()).expect("older rules by content digest");
    let new_spy = legacy.weapon(legacy.key("spy").unwrap()).unwrap();
    assert!(!legacy.a1_cloaked_special(new_spy));

    let mut sim = setup((*db).clone());
    let scout = spawn(&mut sim, "scout", 0, 0);
    let target = spawn(&mut sim, "target", 1, 70);
    let cloak = Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(Order::Cloak { units: vec![scout], on: true }) };
    sim.step(&[cloak]);
    for _ in 0..3 { sim.step(&[]); }
    let stats = sim.view();
    assert!(stats.unit(scout).unwrap().flags.contains(crate::view::UnitFlags::CLOAKED));
    assert!(stats.unit(scout).unwrap().flags.contains(crate::view::UnitFlags::WEAPONS_OFF));
    assert!(super::a2_special_ready(&stats, &db, scout, 1));
    let switch = |on| Command { player: PlayerId::SCRIPT, seq: 2, kind: CommandKind::Edit(Edit::Weapons(scout, on)) };
    sim.step(&[switch(false)]);
    assert!(!super::a2_special_ready(&sim.view(), &db, scout, 1));
    sim.step(&[cast(0, scout, 1, Target::Entity(target))]);
    assert!(sim.view().a1_specials.romulan_spies.is_empty());
    sim.step(&[switch(true)]);
    assert!(super::a2_special_ready(&sim.view(), &db, scout, 1));
    let mut restored = Sim::from_snapshot(&sim.snapshot(), Some(db.clone())).unwrap();
    let cast = [cast(0, scout, 1, Target::Entity(target))];
    let fired = sim.step(&cast);
    assert_eq!(fired.view.digest, restored.step(&cast).view.digest);
    assert_eq!(fired.view.a1_specials.romulan_spies, [target]);
    assert!(fired.view.unit(scout).unwrap().flags.contains(crate::view::UnitFlags::CLOAKED));
}

#[test]
fn override_restores_original_ownership_after_a_save() {
    use sta_content::stock_special::StockSpecial;
    let take = special("override_fixture", A2Effect::Stock(StockSpecial::ComputerOverride), A2Target::Entity, false);
    let db = ContentDb::builder().profile(Profile::Sta2Classic)
        .unit(ship("caster", &["override_fixture"])).unit(ship("target", &[])).weapon(take)
        .build().unwrap();
    let mut sim = setup(db);
    let caster = spawn(&mut sim, "caster", 0, 0);
    let target = spawn(&mut sim, "target", 1, 50);
    sim.step(&[cast(0, caster, 0, Target::Entity(target))]);
    assert_eq!(sim.view().unit(target).unwrap().owner, PlayerId(0));
    assert!(!sim.is_eliminated(PlayerId(1)));
    let mut loaded = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
    for _ in 0..8 {
        assert_eq!(sim.step(&[]).view.digest, loaded.step(&[]).view.digest);
    }
    assert_eq!(sim.view().unit(target).unwrap().owner, PlayerId(1));
}

#[test]
fn ion_storm_spawns_its_authored_object_then_damages_and_expires() {
    use sta_content::stock_special::{FieldKind, Hazard, StockSpecial};
    let mut project = special("launch_storm", A2Effect::Stock(StockSpecial::Field {
        kind: FieldKind::IonStorm, growth: 0, shrink: 0, scale: Fixed::ONE,
    }), A2Target::Point, false);
    project.stock_object = Some("storm_fixture".into());
    let mut field = UnitDef::new("storm_fixture", "ionstorm_obj");
    field.special_hazard = Some(Hazard { radius: fixed(75), damage: fixed(60), lifetime: 5, storm: None });
    let db = ContentDb::builder().profile(Profile::Sta1Classic)
        .unit(ship("caster", &["launch_storm"])).unit(ship("target", &[])).unit(field)
        .weapon(project).build().unwrap();
    let mut sim = setup(db);
    let caster = spawn(&mut sim, "caster", 0, 0);
    let target = spawn(&mut sim, "target", 1, 100);
    let storm = sim.content().unwrap().key("storm_fixture").unwrap();
    sim.step(&[cast(0, caster, 0, Target::Point(pos(100)))]);
    for _ in 0..3 { sim.step(&[]); }
    assert!(sim.view().units.iter().any(|u| u.def == storm));
    let mut loaded = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
    for _ in 0..6 {
        assert_eq!(sim.step(&[]).view.digest, loaded.step(&[]).view.digest);
    }
    assert!(!sim.view().units.iter().any(|u| u.def == storm));
    assert!(sim.view().unit(target).unwrap().hull[0] < fixed(200));
}

/// R5: an ion storm grows one count per step to its `scalingCount`, holds for its `lifeTimer`, shrinks one count per
/// step and goes; its model is drawn at the count times `scalingStepSize`, and it does no harm while shrinking. Every
/// profile alike. Invented values.
#[test]
fn an_ion_storm_grows_holds_and_shrinks_one_count_per_step() {
    use sta_content::stock_special::{FieldKind, Hazard, StockSpecial, StormGrowth};
    for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let mut project = special("launch_storm", A2Effect::Stock(StockSpecial::Field {
            kind: FieldKind::IonStorm, growth: 0, shrink: 0, scale: Fixed::ONE,
        }), A2Target::Point, false);
        project.stock_object = Some("storm_fixture".into());
        let storm_growth = StormGrowth::new(Some(3.5), Some(0.5));
        assert_eq!(storm_growth.steps, 3);
        let mut field = UnitDef::new("storm_fixture", "ionstorm_obj");
        field.special_hazard = Some(Hazard { radius: fixed(75), damage: fixed(60), lifetime: 5, storm: Some(storm_growth) });
        let db = ContentDb::builder().profile(profile)
            .unit(ship("caster", &["launch_storm"])).unit(ship("target", &[])).unit(field)
            .weapon(project).build().unwrap();
        let mut sim = setup(db);
        let caster = spawn(&mut sim, "caster", 0, 0);
        let storm = sim.content().unwrap().key("storm_fixture").unwrap();
        sim.step(&[cast(0, caster, 0, Target::Point(pos(100)))]);
        let mut scales = Vec::new();
        for _ in 0..40 {
            let view = sim.step(&[]).view;
            if let Some(u) = view.units.iter().find(|u| u.def == storm) {
                scales.push(view.appearance.model_scale(u.id).map(|s| f64::from(s.to_f32())));
            } else if !scales.is_empty() {
                break;
            }
        }
        // The view first shows the storm one step after it appeared, and last on the step it is removed.
        let want: Vec<Option<f64>> = [2, 3, 4, 4, 4, 4, 4, 4, 3, 2, 1, 1].iter().map(|c| Some(f64::from(*c) * 0.5)).collect();
        // Before: drawn at the model's own size from the first step to the last, for `lifeTimer` steps only.
        assert_eq!(scales, want, "{profile:?}");
    }
}

/// R5: a shrinking ion storm deals no damage; a holding one does. Invented values.
#[test]
fn a_shrinking_ion_storm_does_no_harm() {
    use sta_content::stock_special::{FieldKind, Hazard, StockSpecial, StormGrowth};
    let mut project = special("launch_storm", A2Effect::Stock(StockSpecial::Field {
        kind: FieldKind::IonStorm, growth: 0, shrink: 0, scale: Fixed::ONE,
    }), A2Target::Point, false);
    project.stock_object = Some("storm_fixture".into());
    let mut field = UnitDef::new("storm_fixture", "ionstorm_obj");
    field.special_hazard = Some(Hazard { radius: fixed(75), damage: fixed(60), lifetime: 2, storm: Some(StormGrowth::new(Some(20.0), None)) });
    let db = ContentDb::builder().profile(Profile::Sta2Classic)
        .unit(ship("caster", &["launch_storm"])).unit(ship("target", &[])).unit(field)
        .weapon(project).build().unwrap();
    let mut sim = setup(db);
    let caster = spawn(&mut sim, "caster", 0, 0);
    let target = spawn(&mut sim, "target", 1, 100);
    let storm = sim.content().unwrap().key("storm_fixture").unwrap();
    sim.step(&[cast(0, caster, 0, Target::Point(pos(100)))]);
    let mut hull = Vec::new();
    for _ in 0..80 {
        let view = sim.step(&[]).view;
        if !view.units.iter().any(|u| u.def == storm) && !hull.is_empty() {
            break;
        }
        if view.units.iter().any(|u| u.def == storm) {
            hull.push(view.unit(target).unwrap().hull[0]);
        }
    }
    // 19 steps of growth, 2 of hold, 19 of shrink.
    assert!(hull.len() >= 39, "{}", hull.len());
    let shrink = &hull[hull.len() - 15..];
    assert!(shrink.windows(2).all(|w| w[0] == w[1]), "no damage while shrinking: {shrink:?}");
    assert!(hull[0] > hull[20], "damage while growing and holding");
}

/// A storm weapon and its storm: four counts, radius 75, holding for `hold` steps. Invented values.
fn storm_db(profile: Profile, hold: u64) -> ContentDb {
    use sta_content::stock_special::{FieldKind, Hazard, StockSpecial, StormGrowth};
    let mut project = special("launch_storm", A2Effect::Stock(StockSpecial::Field {
        kind: FieldKind::IonStorm, growth: 0, shrink: 0, scale: Fixed::ONE,
    }), A2Target::Point, false);
    project.stock_object = Some("storm_fixture".into());
    let mut field = UnitDef::new("storm_fixture", "ionstorm_obj");
    field.special_hazard = Some(Hazard { radius: fixed(75), damage: fixed(60), lifetime: hold, storm: Some(StormGrowth::new(Some(4.0), None)) });
    ContentDb::builder().profile(profile)
        .unit(ship("caster", &["launch_storm"])).unit(ship("target", &[])).unit(field)
        .weapon(project).build().unwrap()
}

/// A new ion storm makes the storms whose centre it covers shrink at once, whoever made them; one further away holds
/// on. Not in Armada I, whose rule is not read.
#[test]
fn a_new_ion_storm_closes_the_storms_it_covers() {
    for (profile, closes) in [(Profile::Sta2Classic, true), (Profile::Fo3, true), (Profile::FleetOps4, true), (Profile::Fo4, true), (Profile::Native, true), (Profile::Sta1Classic, false)] {
        for placed in [false, true] {
            let mut sim = setup(storm_db(profile, 600));
            let casters = [0; 3].map(|x| spawn(&mut sim, "caster", 0, x));
            let storm = sim.content().unwrap().key("storm_fixture").unwrap();
            let far = Vec3 { z: fixed(80), ..pos(50) };
            let near = pos(100);
            if placed {
                for at in [far, near] {
                    sim.spawn_def(storm, crate::world::NEUTRAL, at, (Fixed::ONE, Fixed::ZERO)).unwrap();
                }
            } else {
                sim.step(&[cast(0, casters[0], 0, Target::Point(far))]);
                sim.step(&[cast(0, casters[1], 0, Target::Point(near))]);
            }
            for _ in 0..20 { sim.step(&[]); }
            let standing = |sim: &Sim| -> Vec<Vec3> { sim.view().units.iter().filter(|u| u.def == storm).map(|u| u.pos).collect() };
            assert_eq!(standing(&sim).len(), 2, "{profile:?}: the two do not cover each other");
            sim.step(&[cast(0, casters[2], 0, Target::Point(pos(50)))]);
            for _ in 0..20 { sim.step(&[]); }
            let left = standing(&sim);
            assert!(left.contains(&far) && left.contains(&pos(50)), "{profile:?}, placed {placed}: {left:?}");
            assert_eq!(left.contains(&near), !closes, "{profile:?}, placed {placed}: {left:?}");
        }
    }
}

/// An ion storm that no weapon made grows, harms, shrinks and goes like a weapon's, also over a save. In Armada I,
/// whose rule is not read, it stands and does nothing.
#[test]
fn a_placed_ion_storm_runs_the_life_of_a_storm() {
    for (profile, lives) in [(Profile::Sta2Classic, true), (Profile::Fo3, true), (Profile::FleetOps4, true), (Profile::Fo4, true), (Profile::Native, true), (Profile::Sta1Classic, false)] {
        let mut sim = setup(storm_db(profile, 5));
        let target = spawn(&mut sim, "target", 1, 100);
        let storm = spawn(&mut sim, "storm_fixture", 0, 100);
        let full = sim.view().unit(target).unwrap().hull[0];
        let (mut scales, mut hulls) = (Vec::new(), Vec::new());
        for step in 0..30 {
            if step == 4 {
                let content = sim.content.clone();
                sim = Sim::from_snapshot(&sim.snapshot(), content).unwrap();
            }
            let view = sim.step(&[]).view;
            if view.unit(storm).is_none() {
                break;
            }
            scales.push(view.appearance.model_scale(storm).map(|s| s.to_f32() as i32));
            hulls.push(view.unit(target).unwrap().hull[0]);
        }
        if !lives {
            assert_eq!((scales, sim.view().unit(target).unwrap().hull[0]), (vec![None; 30], full), "{profile:?}");
            continue;
        }
        let want: Vec<_> = [2, 3, 4, 4, 4, 4, 4, 4, 3, 2, 1, 1].map(Some).to_vec();
        assert_eq!(scales, want, "{profile:?}");
        assert!(hulls[8] < hulls[0] && hulls[0] < full, "{profile:?}: harm while it grows and holds: {hulls:?}");
        assert!(hulls[9..].iter().all(|h| *h == hulls[9]), "{profile:?}: none while it shrinks: {hulls:?}");
    }
}

#[test]
fn a_raised_nebula_holds_the_craft_inside_it() {
    use sta_content::stock_special::{FieldKind, Hazard, StockSpecial};
    let mut raise = special("raise_gas", A2Effect::Stock(StockSpecial::Field {
        kind: FieldKind::Nebula, growth: 0, shrink: 0, scale: Fixed::ONE,
    }), A2Target::Immediate, false);
    raise.stock_object = Some("gas_fixture".into());
    let mut gas = crate::nebula::tests::nebula("gas_fixture", "craft_speed_coefficient = 1\ndisableShields = 1\n");
    gas.special_hazard = Some(Hazard { radius: fixed(75), damage: Fixed::ZERO, lifetime: 5, storm: None });
    let db = ContentDb::builder().profile(Profile::Sta2Classic)
        .unit(ship("caster", &["raise_gas"])).unit(ship("target", &[])).unit(gas)
        .weapon(raise).build().unwrap();
    let mut sim = setup(db);
    let caster = spawn(&mut sim, "caster", 0, 0);
    let near = spawn(&mut sim, "target", 1, 40);
    let far = spawn(&mut sim, "target", 1, 400);
    assert!(sim.nebula_contents().is_empty());
    sim.step(&[cast(0, caster, 0, Target::None)]);
    for _ in 0..3 { sim.step(&[]); }
    let inside = sim.nebula_contents();
    assert!(inside.contains(caster) && inside.contains(near));
    assert!(!inside.contains(far));
    // The view lists the creator at its cloud, for its light, until the cloud ends.
    let rows = sim.view().appearance.nebula_creators.clone();
    assert_eq!(rows.len(), 1);
    assert_eq!((rows[0].weapon, rows[0].owner, rows[0].at), (sim.content().unwrap().key("raise_gas").unwrap(), PlayerId(0), sim.unit(caster).unwrap().pos));
    while sim.clock < rows[0].ends { sim.step(&[]); }
    assert!(sim.view().appearance.nebula_creators.is_empty(), "gone with its cloud");
}

#[test]
fn a_nebula_creator_holds_its_casters_engines_while_the_cloud_grows() {
    use sta_content::stock_special::{FieldKind, Hazard, StockSpecial};
    let growth = 6;
    let mut raise = special("raise_gas", A2Effect::Stock(StockSpecial::Field {
        kind: FieldKind::Nebula, growth, shrink: 0, scale: Fixed::ONE,
    }), A2Target::Immediate, false);
    raise.stock_object = Some("gas_fixture".into());
    let mut gas = crate::nebula::tests::nebula("gas_fixture", "");
    gas.special_hazard = Some(Hazard { radius: fixed(75), damage: Fixed::ZERO, lifetime: 20, storm: None });
    let db = ContentDb::builder().profile(Profile::Sta2Classic)
        .unit(ship("caster", &["raise_gas"])).unit(gas)
        .weapon(raise).build().unwrap();
    let mut sim = setup(db);
    let caster = spawn(&mut sim, "caster", 0, 0);
    let protected = spawn(&mut sim, "caster", 0, 1000);
    assert!(sim.apply_edit(PlayerId::SCRIPT, &Edit::Immortal(protected, true)));
    let ordered = Command { player: PlayerId(0), seq: 1, kind: CommandKind::Order(Order::move_to(vec![protected], pos(5000), false)) };
    sim.step(&[ordered]);
    for _ in 0..10 { sim.step(&[]); }
    let before = sim.unit(protected).unwrap().pos;
    sim.step(&[cast(0, protected, 0, Target::None)]);
    assert_ne!(sim.unit(protected).unwrap().pos, before, "a caster that cannot die does not halt for a tick");
    assert!(!sim.specials.engines_held(protected, sim.clock));
    let cast_at = sim.clock;
    sim.step(&[cast(0, caster, 0, Target::None)]);
    // Before: the caster could fly away from the cloud it was raising.
    assert!(sim.specials.engines_held(caster, cast_at + growth - 1));
    assert!(!sim.specials.engines_held(caster, cast_at + growth + 1));
    let loaded = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
    assert!(loaded.specials.engines_held(caster, cast_at + growth - 1));
}

/// Armada II family: a repulsion wave pushes a craft that cannot die and leaves its engines on, whether
/// the protection came before the wave or during the push.
#[test]
fn a_repulsion_wave_pushes_a_craft_that_cannot_die_with_its_engines_on() {
    use crate::command::Subsystem;
    use sta_content::stock_special::StockSpecial;
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        for (before, during) in [(false, false), (true, false), (false, true)] {
            let mut wave = special("push", A2Effect::Stock(StockSpecial::Repulsion { force: fixed(60), cone_cos: Some(Fixed::ZERO) }),
                A2Target::Point, false);
            wave.a2_special.as_mut().unwrap().flight = 1;
            let db = ContentDb::builder().profile(profile)
                .unit(ship("caster", &["push"])).unit(ship("target", &[])).weapon(wave).build().unwrap();
            let mut sim = setup(db);
            let caster = spawn(&mut sim, "caster", 0, 0);
            let target = spawn(&mut sim, "target", 1, 50);
            assert!(sim.apply_edit(PlayerId::SCRIPT, &Edit::Immortal(target, before)));
            sim.step(&[cast(0, caster, 0, Target::Point(pos(100)))]);
            sim.step(&[]);
            let engines = |sim: &Sim| sim.subsystem_state(target, Subsystem::Engines).unwrap().0;
            assert_eq!(engines(&sim), before, "{profile:?} before {before}");
            if during {
                assert!(sim.apply_edit(PlayerId::SCRIPT, &Edit::Immortal(target, true)));
                sim.step(&[]);
            }
            let at = sim.unit(target).unwrap().pos.x;
            sim.step(&[]);
            assert!(sim.unit(target).unwrap().pos.x > at, "{profile:?}: pushed on");
            assert_eq!(engines(&sim), before || during, "{profile:?} before {before} during {during}");
        }
    }
}

#[test]
fn tech_assimilation_refuses_a_target_that_may_not_be_decommissioned() {
    use sta_content::stock_special::{Beam, StockSpecial};
    let beam = special("copy_beam", A2Effect::Stock(StockSpecial::Beam {
        effect: Beam::TechAssimilation { time: 2 }, drain: Fixed::ZERO, reach: fixed(200),
    }), A2Target::Entity, false);
    let mut sample = special("sample", A2Effect::Damage, A2Target::Entity, false);
    sample.assimilatable = Some("sample_pod".into());
    let mut cube = ship("carrier", &["copy_beam"]);
    cube.stats.max_extra_weapons = Some(1);
    let db = ContentDb::builder().profile(Profile::Sta2Classic)
        .unit(cube).unit(ship("target", &["sample"])).weapon(beam).weapon(sample)
        .build().unwrap();
    let switch = |target, allowed| Command {
        player: PlayerId::SCRIPT, seq: 9, kind: CommandKind::Edit(Edit::Decommissionable(target, allowed)),
    };
    // Switched off before the cast: it does not fire. Switched off mid-beam: nothing is taken.
    for mid_beam in [false, true] {
        let mut sim = setup(db.clone());
        let carrier = spawn(&mut sim, "carrier", 0, 0);
        let target = spawn(&mut sim, "target", 1, 50);
        if !mid_beam {
            sim.step(&[switch(target, false)]);
        }
        // What the pointer asks agrees with the order.
        let content = sim.content.clone().unwrap();
        assert_eq!(super::a2_special_target_ok(&sim.view(), &content, carrier, 0, Target::Entity(target)), mid_beam);
        let out = sim.step(&[cast(0, carrier, 0, Target::Entity(target))]);
        assert_eq!(out.events.iter().any(|e| matches!(e, SimEvent::Fired { .. })), mid_beam);
        if mid_beam {
            sim.step(&[switch(target, false)]);
        }
        for _ in 0..4 { sim.step(&[]); }
        assert!(sim.view().a1_specials.assimilated.is_empty(), "mid_beam {mid_beam}");
    }
}

#[test]
fn assimilated_weapon_uses_a_real_slot_after_loading() {
    use sta_content::stock_special::{Beam, StockSpecial};
    let beam = special("copy_beam", A2Effect::Stock(StockSpecial::Beam {
        effect: Beam::TechAssimilation { time: 2 }, drain: Fixed::ZERO, reach: fixed(200),
    }), A2Target::Entity, false);
    let mut sample = special("sample", A2Effect::Damage, A2Target::Entity, false);
    sample.damage = fixed(35);
    sample.assimilatable = Some("sample_pod".into());
    let mut cube = ship("carrier", &["copy_beam"]);
    cube.stats.max_extra_weapons = Some(1);
    let db = ContentDb::builder().profile(Profile::Sta2Classic)
        .unit(cube).unit(ship("target", &["sample"])).weapon(beam).weapon(sample)
        .build().unwrap();
    let mut sim = setup(db);
    let carrier = spawn(&mut sim, "carrier", 0, 0);
    let target = spawn(&mut sim, "target", 1, 50);
    sim.step(&[cast(0, carrier, 0, Target::Entity(target))]);
    for _ in 0..3 { sim.step(&[]); }
    let db = sim.content.clone().unwrap();
    let copied = db.key("sample").unwrap();
    assert_eq!(sim.view().a1_specials.assimilated, [(carrier, copied)]);
    let mut loaded = Sim::from_snapshot(&sim.snapshot(), Some(db)).unwrap();
    let fired = [cast(0, carrier, 1, Target::Entity(target))];
    let live = sim.step(&fired);
    assert_eq!(live.view.digest, loaded.step(&fired).view.digest);
    assert_eq!(live.view.unit(target).unwrap().hull[0], fixed(165));
}

#[test]
fn bio_pulse_needs_its_authored_frigate_and_battleship_group() {
    use sta_content::stock_special::{Beam, StockSpecial};
    let mut beam = special("pulse", A2Effect::Stock(StockSpecial::Beam {
        effect: Beam::BioPulse { charge: 2, rate: fixed(30), min: 4, max: 8 },
        drain: Fixed::ZERO, reach: fixed(200),
    }), A2Target::Entity, false);
    beam.stock_object = Some("frigate".into());
    beam.stock_secondary = Some("battle".into());
    let db = ContentDb::builder().profile(Profile::Sta2Classic)
        .unit(ship("frigate", &["pulse"])).unit(ship("battle", &["pulse"]))
        .unit(ship("target", &[])).weapon(beam).build().unwrap();
    let mut sim = setup(db);
    let frigate = spawn(&mut sim, "frigate", 0, 0);
    let enemy = spawn(&mut sim, "target", 1, 90);
    let battle = spawn(&mut sim, "battle", 0, -20);
    for x in [-40, -60] { spawn(&mut sim, "battle", 0, x); }
    spawn(&mut sim, "frigate", 0, -80);
    let fire = |sim: &mut Sim, id| sim.step(&[cast(0, id, 0, Target::Entity(enemy))])
        .events.iter().any(|e| matches!(e, SimEvent::Fired { shooter, .. } if *shooter == id));
    assert!(!fire(&mut sim, frigate));
    spawn(&mut sim, "battle", 0, -100);
    assert!(!fire(&mut sim, battle));
    assert!(fire(&mut sim, frigate));
    for _ in 0..2 { sim.step(&[]); }
    // One tick of 30 a second for each of the five ships, the frigate included.
    assert_eq!(sim.view().unit(enemy).unwrap().hull[0], fixed(195));
}

/// A frigate of the given special energy with four battleships beside it, casting the pulse
/// (no time limit, 3 ticks to the frigate's shot, 30 damage a second a ship, 60 energy a second).
fn bio_pulse_group(energy: i32) -> (Sim, EntityId, EntityId) {
    use sta_content::stock_special::{Beam, StockSpecial};
    let mut beam = special("pulse", A2Effect::Stock(StockSpecial::Beam {
        effect: Beam::BioPulse { charge: 3, rate: fixed(30), min: 4, max: 8 },
        drain: fixed(60), reach: fixed(200),
    }), A2Target::Entity, false);
    beam.a2_special.as_mut().unwrap().flight = sta_core::Tick::MAX;
    beam.stock_object = Some("frigate".into());
    beam.stock_secondary = Some("battle".into());
    let mut frigate = ship("frigate", &["pulse"]);
    frigate.special_energy_max = fixed(energy);
    let mut target = ship("target", &[]);
    target.hull = fixed(5000);
    let db = ContentDb::builder().profile(Profile::Sta2Classic)
        .unit(frigate).unit(ship("battle", &[])).unit(target).weapon(beam).build().unwrap();
    let mut sim = setup(db);
    let frigate = spawn(&mut sim, "frigate", 0, 0);
    let enemy = spawn(&mut sim, "target", 1, 90);
    for x in [-20, -40, -60, -80] { spawn(&mut sim, "battle", 0, x); }
    let out = sim.step(&[cast(0, frigate, 0, Target::Entity(enemy))]);
    assert!(out.events.iter().any(|e| matches!(e, SimEvent::Fired { shooter, .. } if *shooter == frigate)));
    (sim, frigate, enemy)
}

#[test]
fn bio_pulse_drains_from_the_main_shot_and_holds_until_the_energy_is_gone() {
    let (mut sim, frigate, enemy) = bio_pulse_group(60);
    let energy = |sim: &Sim| sim.view().unit(frigate).unwrap().energy.unwrap()[0];
    let hull = |sim: &Sim| sim.view().unit(enemy).unwrap().hull[0];
    // Charging: neither energy nor hull moves before the frigate's shot.
    for _ in 0..2 { sim.step(&[]); }
    assert_eq!((energy(&sim), hull(&sim)), (fixed(60), fixed(5000)));
    // From the shot on: 2 energy and 5 hull a tick, until the 60 energy is gone.
    for tick in 1..=30 {
        sim.step(&[]);
        assert_eq!(energy(&sim), fixed(60 - 2 * tick), "tick {tick}");
    }
    assert_eq!(hull(&sim), fixed(5000 - 5 * 30));
    for _ in 0..5 { sim.step(&[]); }
    assert_eq!(hull(&sim), fixed(5000 - 5 * 30), "the pulse ends with the energy");
}

#[test]
fn bio_pulse_has_no_time_limit_while_energy_lasts() {
    let (mut sim, _, enemy) = bio_pulse_group(10_000);
    // Well past the old fixed limit of charge plus fifteen seconds.
    for _ in 0..(20 * 30) { sim.step(&[]); }
    let dealt = fixed(5000) - sim.view().unit(enemy).unwrap().hull[0];
    assert_eq!(dealt, fixed(5 * (20 * 30 - 2)));
}

#[test]
fn resource_extraction_respects_the_biomatter_hold_and_available_hull() {
    use sta_content::stock_special::{Beam, StockSpecial};
    let beam = special("extract", A2Effect::Stock(StockSpecial::Beam {
        effect: Beam::ResourceExtraction { rate: fixed(5), conversion: fixed(2), interval: 30 },
        drain: Fixed::ZERO, reach: fixed(200),
    }), A2Target::Entity, false);
    let mut collector = ship("collector", &["extract"]);
    collector.miner = true;
    collector.max_dilithium = fixed(40);
    collector.max_biomatter = Some(fixed(6));
    let db = ContentDb::builder().profile(Profile::Sta2Classic).unit(collector)
        .unit(ship("target", &[])).weapon(beam).build().unwrap();
    let mut sim = setup(db);
    let collector = spawn(&mut sim, "collector", 0, 0);
    let enemy = spawn(&mut sim, "target", 1, 90);
    sim.step(&[cast(0, collector, 0, Target::Entity(enemy))]);
    assert_eq!(sim.economy.cargo(collector), Some(fixed(6)));
    assert_eq!(sim.view().unit(enemy).unwrap().hull[0], fixed(197));
}

#[test]
fn a_mine_order_on_an_enemy_ship_fires_the_freighters_weapon_for_ships() {
    use sta_content::stock_special::{Beam, StockSpecial};
    let beam = special("extract", A2Effect::Stock(StockSpecial::Beam {
        effect: Beam::ResourceExtraction { rate: fixed(30), conversion: fixed(1), interval: 1 },
        drain: Fixed::ZERO, reach: fixed(200),
    }), A2Target::Entity, false);
    let harvester = |name: &str, ships: bool| {
        let mut u = ship(name, &["extract"]);
        u.miner = true;
        u.max_dilithium = fixed(40);
        u.max_biomatter = Some(fixed(100));
        u.weapon_for_ships = ships.then(|| "extract".to_owned());
        u
    };
    let db = ContentDb::builder().profile(Profile::Sta2Classic)
        .unit(harvester("harvester", true)).unit(harvester("plain", false))
        .unit(ship("target", &[])).weapon(beam).build().unwrap();
    let mut sim = setup(db);
    let with = spawn(&mut sim, "harvester", 0, 0);
    let without = spawn(&mut sim, "plain", 0, 10);
    let own = spawn(&mut sim, "target", 0, -90);
    let enemy = spawn(&mut sim, "target", 1, 90);
    let mine = |units: Vec<EntityId>, node| Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(Order::Mine { units, node }) };
    let fired = |out: &crate::view::TickOutput, id| out.events.iter().any(|e| matches!(e, SimEvent::Fired { shooter, .. } if *shooter == id));
    // Without the key, or on an own ship, nothing fires.
    let out = sim.step(&[mine(vec![without], enemy), mine(vec![with], own)]);
    assert!(!fired(&out, without) && !fired(&out, with));
    // With it, the mine order on the enemy is an attack with that weapon.
    let out = sim.step(&[mine(vec![with], enemy)]);
    assert!(fired(&out, with));
    sim.step(&[]);
    assert!(sim.view().unit(enemy).unwrap().hull[0] < fixed(200));
}

/// A Mine order on an enemy transfer station only makes the freighter remember it, even with a
/// weapon for ships: the engine tests for a transfer station first (read from the executables,
/// static).
#[test]
fn a_mine_order_on_an_enemy_transfer_station_is_remembered_not_attacked() {
    use sta_content::stock_special::{Beam, StockSpecial};
    let beam = special("extract", A2Effect::Stock(StockSpecial::Beam {
        effect: Beam::ResourceExtraction { rate: fixed(30), conversion: fixed(1), interval: 1 },
        drain: Fixed::ZERO, reach: fixed(200),
    }), A2Target::Entity, false);
    let mut harvester = ship("harvester", &["extract"]);
    harvester.miner = true;
    harvester.max_dilithium = fixed(40);
    harvester.max_biomatter = Some(fixed(100));
    harvester.weapon_for_ships = Some("extract".to_owned());
    let mut depot = UnitDef::new("depot", "starbase");
    depot.movement = sta_content::fake::db().units().find(|u| u.odf == "fx_station").unwrap().movement;
    depot.hull = fixed(200);
    for profile in [Profile::Sta2Classic, Profile::Fo3] {
        let db = ContentDb::builder().profile(profile)
            .unit(harvester.clone()).unit(depot.clone()).weapon(beam.clone()).build().unwrap();
        let mut sim = setup(db);
        let with = spawn(&mut sim, "harvester", 0, 0);
        let station = spawn(&mut sim, "depot", 1, 90);
        let order = Order::Mine { units: vec![with], node: station };
        let out = sim.step(&[Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(order) }]);
        assert!(!out.events.iter().any(|e| matches!(e, SimEvent::Fired { shooter, .. } if *shooter == with)));
        // Taken as the Mine order (an empty hold forgets the station at its first step).
        assert!(out.events.iter().any(|e| matches!(e, SimEvent::Ordered { units, kind: crate::event::OrderedKind::Mine, .. } if units == &vec![with])));
        for _ in 0..5 {
            sim.step(&[]);
        }
        assert_eq!(sim.view().unit(station).unwrap().hull[0], fixed(200), "{profile:?}");
    }
}

#[test]
fn plasma_overload_delays_only_the_selected_caster_mount_at_launch() {
    let mut gun = WeaponDef::new("gun", "phaser", WeaponKind::Beam);
    gun.range = fixed(200);
    gun.refire = 1;
    let mut plasma = special(
        "overload", A2Effect::PlasmaOverload { mount: 1, delay: 5 }, A2Target::Entity, true,
    );
    plasma.damage = fixed(60);
    let db = ContentDb::builder().profile(Profile::Sta2Classic)
        .unit(ship("caster", &["gun", "gun", "overload"]))
        .unit(ship("target", &["gun"]))
        .weapon(gun).weapon(plasma).build().unwrap();
    let mut sim = setup(db);
    let caster = spawn(&mut sim, "caster", 0, 0);
    let target = spawn(&mut sim, "target", 1, 100);
    let fire = sim.step(&[cast(0, caster, 0, Target::Entity(target))]);
    let fired = |events: &[SimEvent], ship, mount| events.iter().any(|e| matches!(e,
        SimEvent::Fired { shooter, hardpoint, .. } if *shooter == ship && *hardpoint == mount));
    assert!(fired(&fire.events, caster, 2));
    assert!(fired(&fire.events, caster, 0));
    assert!(!fired(&fire.events, caster, 1));
    assert!(fired(&fire.events, target, 0));
    assert!(sim.subsystem_state(target, Subsystem::Weapons).unwrap().0);

    let mut restored = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
    for tick in 1..=5 {
        let a = sim.step(&[]);
        let b = restored.step(&[]);
        assert_eq!(a.events, b.events);
        assert_eq!(a.view.digest, b.view.digest);
        assert_eq!(fired(&a.events, caster, 1), tick == 5);
    }
}

#[test]
fn transwarp_drive_jumps_to_its_point_after_its_delay_in_both_games() {
    for profile in [Profile::Sta1Classic, Profile::Sta2Classic] {
        let mut drive = special("drive", A2Effect::TranswarpDrive { initial: Fixed::ZERO }, A2Target::Point, false);
        drive.a2_special.as_mut().unwrap().flight = 3;
        let db = ContentDb::builder().profile(profile)
            .unit(ship("caster", &["drive"]))
            .weapon(drive).build().unwrap();
        let mut sim = setup(db);
        let caster = spawn(&mut sim, "caster", 0, 0);
        let at = pos(150);
        let fire = sim.step(&[cast(0, caster, 0, Target::Point(at))]);
        assert!(fire.events.iter().any(|e| matches!(e,
            SimEvent::Fired { shooter, target: Target::Point(p), .. } if *shooter == caster && *p == at)));
        assert_eq!(fire.view.unit(caster).unwrap().pos, Vec3::ZERO);
        assert_eq!(fire.view.unit(caster).unwrap().energy.unwrap()[0], fixed(170));

        let mut restored = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
        for tick in 1..=3 {
            let a = sim.step(&[]);
            let b = restored.step(&[]);
            assert_eq!(a.view.digest, b.view.digest);
            assert_eq!(a.view.unit(caster).unwrap().pos, if tick == 3 { at } else { Vec3::ZERO });
        }
    }
}

/// `initialDistance` (Armada II family, read from the executables, static): at launch the caster is ordered to the
/// point that far ahead of its nose; the jump at the drive's expiry stops it at the drive's target point. With
/// `switchToAttack` off nothing follows the cast (`orders::flow`), so the move holds until the jump.
#[test]
fn transwarp_drive_orders_its_caster_initial_distance_ahead_until_the_jump() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let mut drive = special("drive", A2Effect::TranswarpDrive { initial: fixed(400) }, A2Target::Point, false);
        drive.a2_special.as_mut().unwrap().flight = 3;
        drive.base.switch_to_attack = Some(false);
        let db = ContentDb::builder().profile(profile)
            .unit(ship("caster", &["drive"]))
            .weapon(drive).build().unwrap();
        let mut sim = setup(db);
        let caster = spawn(&mut sim, "caster", 0, 0);
        let at = pos(150);
        sim.step(&[cast(0, caster, 0, Target::Point(at))]);
        assert_eq!(sim.unit(caster).unwrap().target, Some(pos(400)), "{profile:?}: ordered ahead of its nose");
        for tick in 1..=3 {
            let step = sim.step(&[]);
            let unit = step.view.unit(caster).unwrap();
            if tick == 3 {
                assert_eq!(unit.pos, at, "{profile:?}");
                assert_eq!(sim.unit(caster).unwrap().target, None, "{profile:?}: the jump stops it");
            } else {
                assert!(unit.pos.x >= Fixed::ZERO && unit.pos.x < pos(400).x, "{profile:?}: tick {tick}");
                assert_eq!(sim.unit(caster).unwrap().target, Some(pos(400)), "{profile:?}: still ordered ahead, tick {tick}");
            }
        }
    }
}

/// `initialDistance` goes along the caster's 3-D front (Armada II family, read from the executables, static): a
/// craft pitched nose up is ordered to a point above its height, not level ahead of it.
#[test]
fn transwarp_drive_orders_a_pitched_caster_along_its_nose() {
    use crate::kinematics::attitude::{cos_sin, Attitude};
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let mut drive = special("drive", A2Effect::TranswarpDrive { initial: fixed(400) }, A2Target::Point, false);
        drive.a2_special.as_mut().unwrap().flight = 3;
        drive.base.switch_to_attack = Some(false);
        let db = ContentDb::builder().profile(profile)
            .unit(ship("caster", &["drive"]))
            .weapon(drive).build().unwrap();
        let mut sim = setup(db);
        let caster = spawn(&mut sim, "caster", 0, 0);
        let pitch = Fixed::ONE / fixed(4);
        sim.units.get_mut(caster).unwrap().attitude = Some(Attitude { pitch, ..Attitude::default() });
        sim.step(&[cast(0, caster, 0, Target::Point(pos(150)))]);
        let (cos, sin) = cos_sin(pitch);
        let ahead = sim.unit(caster).unwrap().target.expect("ordered ahead");
        assert_eq!((ahead.x, ahead.y, ahead.z), (cos * fixed(400), sin * fixed(400), Fixed::ZERO), "{profile:?}");
        assert!(ahead.y > Fixed::ZERO, "{profile:?}: up along the nose");
    }
}

/// A drive whose launcher clears `targetLocation`, fired at an enemy craft, as `profile` reads it.
fn drive_at_object(profile: Profile) -> (Sim, EntityId, EntityId) {
    let mut drive = special("drive", A2Effect::TranswarpDrive { initial: Fixed::ZERO }, A2Target::Entity, false);
    drive.a2_special.as_mut().unwrap().flight = 3;
    let db = ContentDb::builder().profile(profile)
        .unit(ship("caster", &["drive"])).unit(ship("target", &[]))
        .weapon(drive).build().unwrap();
    let mut sim = setup(db);
    let caster = spawn(&mut sim, "caster", 0, 100);
    let target = spawn(&mut sim, "target", 1, 250);
    (sim, caster, target)
}

fn fired_at(out: &crate::TickOutput, caster: EntityId, target: EntityId) -> bool {
    out.events.iter().any(|e| matches!(e, SimEvent::Fired { shooter, target: Target::Entity(t), .. } if *shooter == caster && *t == target))
}

/// Fleet Operations hooks (read from the hooks, static) and Native (ours): a drive launched at an object jumps the
/// caster to that object's place at the jump, re-read then, so a moving object is followed; a snapshot in flight
/// carries the object.
#[test]
fn fo_transwarp_at_unit_jumps_to_its_place_at_the_jump() {
    for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4, Profile::Native] {
        let (mut sim, caster, target) = drive_at_object(profile);
        let fire = sim.step(&[cast(0, caster, 0, Target::Entity(target))]);
        assert!(fired_at(&fire, caster, target), "{profile:?}");
        let moved = Vec3 { x: fixed(180), y: fixed(5), z: fixed(-40) };
        assert!(sim.edit_position(target, moved));
        let mut restored = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
        for tick in 1..=3 {
            let a = sim.step(&[]);
            let b = restored.step(&[]);
            assert_eq!(a.view.digest, b.view.digest, "{profile:?}");
            assert_eq!(a.view.unit(caster).unwrap().pos, if tick == 3 { moved } else { pos(100) }, "{profile:?}: tick {tick}");
        }
        assert_eq!(sim.unit(caster).unwrap().target, None, "{profile:?}: the jump stops it");
    }
}

/// Fleet Operations hooks: with the object gone before the jump the caster does not jump and is stopped.
#[test]
fn fo_transwarp_at_a_vanished_unit_stops_without_a_jump() {
    let (mut sim, caster, target) = drive_at_object(Profile::Fo4);
    let fire = sim.step(&[cast(0, caster, 0, Target::Entity(target))]);
    assert!(fired_at(&fire, caster, target));
    sim.units.get_mut(target).unwrap().hull[0] = Fixed::ZERO;
    for _ in 1..=3 {
        sim.step(&[]);
    }
    assert_eq!(sim.unit(caster).unwrap().pos, pos(100));
    assert_eq!(sim.unit(caster).unwrap().target, None);
}

/// Stock Armada II (read from the executable, static; bug-compatible): a drive launched at an object jumps the
/// caster to the world origin, forced onto the map, wherever the object is.
#[test]
fn stock_transwarp_at_unit_jumps_toward_the_world_origin() {
    let (mut sim, caster, target) = drive_at_object(Profile::Sta2Classic);
    sim.bounds = Some((Vec3 { x: fixed(50), y: fixed(-500), z: fixed(-1000) }, Vec3 { x: fixed(2000), y: fixed(500), z: fixed(1000) }));
    let fire = sim.step(&[cast(0, caster, 0, Target::Entity(target))]);
    assert!(fired_at(&fire, caster, target));
    for _ in 1..=3 {
        sim.step(&[]);
    }
    assert_eq!(sim.unit(caster).unwrap().pos, pos(50), "the map point nearest the origin");
    assert_eq!(sim.unit(target).unwrap().pos, pos(250));
    assert_eq!(sim.unit(caster).unwrap().target, None);
}

/// Armada I is not measured for an object launch: the drive keeps refusing one. A launcher that sets
/// `targetLocation` refuses a unit in every profile.
#[test]
fn transwarp_location_weapon_still_refuses_units() {
    let (mut sim, caster, target) = drive_at_object(Profile::Sta1Classic);
    let out = sim.step(&[cast(0, caster, 0, Target::Entity(target))]);
    assert!(!out.events.iter().any(|e| matches!(e, SimEvent::Fired { .. })));
    for profile in Profile::ALL {
        let drive = special("drive", A2Effect::TranswarpDrive { initial: Fixed::ZERO }, A2Target::Point, false);
        let db = ContentDb::builder().profile(profile)
            .unit(ship("caster", &["drive"])).unit(ship("target", &[]))
            .weapon(drive).build().unwrap();
        let mut sim = setup(db);
        let caster = spawn(&mut sim, "caster", 0, 100);
        let target = spawn(&mut sim, "target", 1, 250);
        let out = sim.step(&[cast(0, caster, 0, Target::Entity(target))]);
        assert!(!out.events.iter().any(|e| matches!(e, SimEvent::Fired { .. })), "{profile:?}");
    }
}

#[test]
fn targeted_special_phaser_fires_only_on_a_valid_cast() {
    let mut beam = special("special_beam", A2Effect::Damage, A2Target::Entity, false);
    beam.damage = fixed(25);
    let db = ContentDb::builder().profile(Profile::Sta2Classic)
        .unit(ship("caster", &["special_beam"]))
        .unit(ship("target", &[]))
        .weapon(beam).build().unwrap();
    let mut sim = setup(db);
    let caster = spawn(&mut sim, "caster", 0, 0);
    let ally = spawn(&mut sim, "target", 0, -100);
    let enemy = spawn(&mut sim, "target", 1, 100);
    let rejected = sim.step(&[cast(0, caster, 0, Target::Entity(ally))]);
    assert!(!rejected.events.iter().any(|e| matches!(e, SimEvent::Fired { .. })));
    assert_eq!(rejected.view.unit(caster).unwrap().energy.unwrap()[0], fixed(200));
    assert_eq!(rejected.view.unit(enemy).unwrap().hull[0], fixed(200));

    let accepted = sim.step(&[cast(0, caster, 0, Target::Entity(enemy))]);
    assert_eq!(accepted.view.unit(caster).unwrap().energy.unwrap()[0], fixed(170));
    assert_eq!(accepted.view.unit(enemy).unwrap().hull[0], fixed(175));
}

#[test]
fn a2_area_projectile_charges_once_hits_nearest_and_round_trips() {
    let mut sim = world();
    let caster = spawn(&mut sim, "caster", 0, 0);
    let near = spawn(&mut sim, "target", 1, 60);
    let far = spawn(&mut sim, "target", 1, 140);
    let ally = spawn(&mut sim, "target", 0, -55);
    let out = sim.step(&[cast(0, caster, 0, Target::None)]);
    assert!(
        out.events.iter().any(
            |e| matches!(e, SimEvent::Fired { target: Target::Entity(id), .. } if *id == near)
        )
    );
    assert_eq!(
        out.view.unit(caster).unwrap().energy.unwrap()[0],
        fixed(170)
    );
    assert!(
        sim.subsystem_state(near, Subsystem::Weapons).unwrap().0,
        "projectile still in flight"
    );
    let bytes = sim.snapshot();
    let mut restored = Sim::from_snapshot(&bytes, sim.content.clone()).unwrap();
    let mut held = false;
    for _ in 0..20 {
        let a = sim.step(&[]);
        let b = restored.step(&[]);
        assert_eq!(a.view.digest, b.view.digest);
        assert_eq!(a.events, b.events);
        held |= !sim.subsystem_state(near, Subsystem::Weapons).unwrap().0;
        assert!(sim.subsystem_state(far, Subsystem::Weapons).unwrap().0);
        assert!(sim.subsystem_state(ally, Subsystem::Weapons).unwrap().0);
    }
    assert!(held, "the arriving shot disables only the nearest enemy");
    assert!(sim.subsystem_state(near, Subsystem::Weapons).unwrap().0);
}

#[test]
fn a2_targeted_sensor_jammer_checks_orders_and_expires() {
    let mut sim = world();
    let db = sim.content.clone().unwrap();
    let caster = spawn(&mut sim, "caster", 0, 0);
    let target = spawn(&mut sim, "target", 1, 75);
    let distant = spawn(&mut sim, "target", 1, -500);
    sim.step(&[]);
    let invalid = sim.step(&[
        cast(0, caster, 1, Target::Entity(distant)),
        cast(1, caster, 1, Target::Entity(target)),
    ]);
    // The foreign player's order is refused; out of reach, the owner's is kept under
    // `special_order_approach` (the craft closes in) and refused without it.
    let kept = db.features().special_order_approach;
    assert_eq!(
        invalid
            .events
            .iter()
            .filter(|e| matches!(e, SimEvent::Rejected { .. }))
            .count(),
        if kept { 1 } else { 2 }
    );
    assert_eq!(sim.scripted.a1_special_pending(caster), kept);
    assert_eq!(
        invalid.view.unit(caster).unwrap().energy.unwrap()[0],
        fixed(200)
    );
    assert!(super::a2_special_target_ok(
        &invalid.view,
        &db,
        caster,
        1,
        Target::Entity(target)
    ));
    let first = sim.step(&[cast(0, caster, 1, Target::Entity(target))]);
    assert!(
        first
            .view
            .visible_to(PlayerId(1))
            .iter()
            .all(|u| u.id != caster)
    );
    assert!(!sim.subsystem_state(target, Subsystem::Sensors).unwrap().0);
    assert!(first.view.unit(target).unwrap().hull[0] == fixed(200));
    for _ in 0..8 {
        sim.step(&[]);
    }
    assert!(sim.subsystem_state(target, Subsystem::Sensors).unwrap().0);
    assert!(
        sim.view()
            .visible_to(PlayerId(1))
            .iter()
            .any(|u| u.id == caster)
    );
}

#[test]
fn a2_energy_recharge_caps_the_target_and_self_destruct_can_cancel() {
    let mut sim = world();
    let db = sim.content.clone().unwrap();
    let caster = spawn(&mut sim, "caster", 0, 0);
    let target = spawn(&mut sim, "target", 0, 75);
    assert!(sim.specials.set_energy(&sim.units, &db, target, fixed(170)));
    let out = sim.step(&[cast(0, caster, 2, Target::None)]);
    assert_eq!(
        out.view.unit(target).unwrap().energy.unwrap()[0],
        fixed(200)
    );
    assert_eq!(
        out.view.unit(caster).unwrap().energy.unwrap()[0],
        fixed(170)
    );
    let out = sim.step(&[cast(0, caster, 3, Target::None)]);
    assert!(super::a1_special_active(&out.view, caster, 3));
    sim.step(&[cast(0, caster, 3, Target::None)]);
    for _ in 0..8 {
        sim.step(&[]);
    }
    assert!(sim.view().unit(caster).is_some());
    sim.step(&[cast(0, caster, 3, Target::None)]);
    let bytes = sim.snapshot();
    let mut restored = Sim::from_snapshot(&bytes, sim.content.clone()).unwrap();
    let mut destroyed = 0;
    let mut dying = 0;
    for _ in 0..(8 + crate::combat::dying::DYING_STANDING_TICKS + crate::combat::dying::DYING_LATE_TICKS) {
        let a = sim.step(&[]);
        let b = restored.step(&[]);
        assert_eq!(a.events, b.events);
        assert_eq!(a.view.digest, b.view.digest);
        dying += a.events.iter().filter(|event| matches!(event, SimEvent::Dying { id, .. } if *id == caster)).count();
        destroyed += a
            .events
            .iter()
            .filter(|e| matches!(e, SimEvent::Destroyed { id, cause: crate::Removal::Exploded, .. } if *id == caster))
            .count();
    }
    assert_eq!(dying, 1);
    assert_eq!(destroyed, 1);
    assert!(sim.view().unit(caster).is_none());
}

#[test]
fn a2_holding_beam_boards_and_releases_a_live_target() {
    let mut sim = world();
    let caster = spawn(&mut sim, "caster", 0, 0);
    let target = spawn(&mut sim, "target", 1, 75);
    let out = sim.step(&[cast(0, caster, 4, Target::Entity(target))]);
    assert!(super::a1_special_active(&out.view, caster, 4));
    assert!(!sim.subsystem_state(target, Subsystem::Engines).unwrap().0);
    // #2028 R3 part 2: scripts count the holding beams on a unit.
    assert_eq!((out.view.mission_objects.holding_beams(target), out.view.mission_objects.holding_beams(caster)), (1, 0));

    let mut restored = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
    for _ in 0..4 {
        let a = sim.step(&[]);
        let b = restored.step(&[]);
        assert_eq!(a.view.digest, b.view.digest);
        assert_eq!(a.events, b.events);
    }
    assert!(sim.view().unit(caster).unwrap().crew.unwrap()[0] < fixed(40));
    assert!(sim.view().unit(target).unwrap().crew.unwrap()[0] < fixed(40));
    let out = sim.step(&[cast(0, caster, 4, Target::None)]);
    assert!(!super::a1_special_active(&out.view, caster, 4));
    assert!(sim.subsystem_state(target, Subsystem::Engines).unwrap().0);
    assert_eq!(out.view.mission_objects.holding_beams(target), 0, "released");
}

#[test]
fn a2_self_destruct_blast_survives_save() {
    let mut sim = world();
    let caster = spawn(&mut sim, "caster", 0, 0);
    let near = spawn(&mut sim, "target", 1, 75);
    let far = spawn(&mut sim, "target", 1, 175);
    sim.step(&[cast(0, caster, 3, Target::None)]);
    let limit = 8 + crate::combat::dying::DYING_STANDING_TICKS + crate::combat::dying::DYING_LATE_TICKS;
    while sim.view().unit(caster).is_some() {
        sim.step(&[]);
        assert!(sim.view().tick <= limit);
    }
    let mut restored = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
    assert_eq!(sim.view().unit(near).unwrap().hull[0], fixed(200));
    for _ in 0..25 {
        let a = sim.step(&[]);
        let b = restored.step(&[]);
        assert_eq!(a.view.digest, b.view.digest);
        assert_eq!(a.events, b.events);
    }
    assert!(sim.view().unit(near).unwrap().hull[0] < fixed(200));
    assert_eq!(sim.view().unit(far).unwrap().hull[0], fixed(200));
}

/// The hull each tick of a self-destruct shockwave takes off one enemy craft.
fn shockwave_hits(profile: Profile, variance: Fixed) -> Vec<Fixed> {
    let mut caster = ship("caster", &["destruct"]);
    caster.self_destruct_blast = Some(sta_content::SelfDestructBlast {
        damage: fixed(40),
        radius_factor: fixed(2),
        rate: fixed(10),
        variance,
        crew_loss: Default::default(), rows: None,
    });
    let mut target = ship("target", &[]);
    target.hull = fixed(1000);
    let mut destruct = special("destruct", A2Effect::SelfDestruct(fixed(200)), A2Target::Immediate, false);
    destruct.energy_cost = Fixed::ZERO;
    destruct.a2_special.as_mut().unwrap().duration = 1;
    let db = ContentDb::builder().profile(profile).features(profile.features())
        .unit(caster).unit(target).weapon(destruct).build().unwrap();
    let mut sim = setup(db);
    let caster = spawn(&mut sim, "caster", 0, 0);
    let enemy = spawn(&mut sim, "target", 1, 120);
    sim.step(&[cast(0, caster, 0, Target::None)]);
    let mut hits = Vec::new();
    for _ in 0..(30 * sta_core::TICK_HZ) {
        for event in sim.step(&[]).events {
            if let SimEvent::Hit { target, by, hull, .. } = event && target == enemy {
                assert_eq!(by, EntityId::NONE, "{profile:?}: the ring names no shooter");
                hits.push(hull);
            }
        }
    }
    hits
}

/// The crew and hull an enemy craft has left after a self-destruct shockwave with the crew law
/// `law`. Every point that reaches the craft lands on its crew location (Armada I: the location
/// that costs only crew), so the hull keeps what the crew law does not touch.
fn shockwave_crew(profile: Profile, law: sta_content::OrdnanceCrewLoss) -> (Fixed, Fixed) {
    let mut caster = ship("caster", &["destruct"]);
    caster.self_destruct_blast = Some(sta_content::SelfDestructBlast {
        damage: fixed(40),
        radius_factor: fixed(2),
        rate: fixed(10),
        variance: Fixed::ZERO,
        crew_loss: law, rows: None,
    });
    let mut target = ship("target", &[]);
    target.hull = fixed(1000);
    target.crew = fixed(1000);
    target.maximum_crew = Some(fixed(1000));
    target.casualty.system_hit_percent = [Fixed::ZERO; 5];
    if profile == Profile::Sta1Classic {
        target.casualty.hull_hit_percent = Some(fixed(100));
    } else {
        target.casualty.crew_hit_percent = fixed(100);
        target.casualty.hull_hit_percent = Some(Fixed::ZERO);
    }
    let mut destruct = special("destruct", A2Effect::SelfDestruct(fixed(200)), A2Target::Immediate, false);
    destruct.energy_cost = Fixed::ZERO;
    destruct.a2_special.as_mut().unwrap().duration = 1;
    let db = ContentDb::builder().profile(profile).features(profile.features())
        .unit(caster).unit(target).weapon(destruct).build().unwrap();
    let mut sim = setup(db);
    let caster = spawn(&mut sim, "caster", 0, 0);
    let enemy = spawn(&mut sim, "target", 1, 120);
    sim.step(&[cast(0, caster, 0, Target::None)]);
    for _ in 0..(30 * sta_core::TICK_HZ) {
        sim.step(&[]);
    }
    let view = sim.view();
    let unit = view.unit(enemy).expect("the craft outlives the blast");
    (unit.crew.expect("a crewed craft")[0], unit.hull[0])
}

/// A shockwave's hit goes through the crew laws with the shockwave's own `damageThreshold`,
/// `shieldCrewModifier` and `hullCrewModifier`, in Armada I and the Armada II family alike.
#[test]
fn self_destruct_shockwave_kills_crew_by_its_own_crew_keys() {
    let law = sta_content::OrdnanceCrewLoss { threshold: Fixed::from_f64(0.01), shield: Fixed::from_f64(0.05), hull: Fixed::from_f64(0.05) };
    for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let (plain_crew, plain_hull) = shockwave_crew(profile, sta_content::OrdnanceCrewLoss::default());
        let (crew, hull) = shockwave_crew(profile, law);
        // Before: the blast used the crew rule of the weapon that started it, so the shockwave's
        // own keys changed nothing.
        assert!(crew < plain_crew, "{profile:?}: {crew:?} vs {plain_crew:?}");
        if profile != Profile::Sta1Classic {
            // The crew location takes no hull damage.
            assert_eq!((hull, plain_hull), (fixed(1000), fixed(1000)), "{profile:?}: crew {crew:?} vs {plain_crew:?}");
        }
    }
}

/// Every engine adds the shockwave's `damageVariance` times a uniform draw in [-1, 1] to each
/// frame's damage.
#[test]
fn self_destruct_shockwave_varies_each_ticks_damage() {
    for profile in Profile::ALL {
        let steady = shockwave_hits(profile, Fixed::ZERO);
        let varied = shockwave_hits(profile, fixed(30));
        assert!(!steady.is_empty(), "{profile:?}");
        assert_eq!(steady.len(), varied.len(), "{profile:?}");
        // Before: the variance was not applied and both runs took the same damage.
        assert_ne!(steady, varied, "{profile:?}");
        for (plain, hit) in steady.iter().zip(&varied) {
            // Never further from the plain hit than the variance's share of it.
            let reach = *plain * fixed(30) / fixed(40);
            assert!((*hit - *plain).abs() <= reach + Fixed::from_f64(0.01), "{profile:?}: {hit:?} vs {plain:?}");
        }
    }
}

/// A slow shockwave in both games: its ring grows at twice `rate` and every tick hurts each craft
/// it has reached by `damageBase x (1 - d / ring) / TICK_HZ`, own units included, so a unit's
/// whole loss is the integral `D x [(T - d/v) - (d/v) ln(T v / d)]` (v = 2 rate, T = max / v).
#[test]
fn self_destruct_shockwave_falls_off_with_distance_and_hurts_friends() {
    for profile in [Profile::Sta1Classic, Profile::Sta2Classic] {
        let mut caster = ship("caster", &["destruct"]);
        caster.self_destruct_blast = Some(sta_content::SelfDestructBlast {
            damage: fixed(40),
            radius_factor: fixed(2),
            rate: fixed(10),
            variance: Fixed::ZERO,
            crew_loss: Default::default(), rows: None,
        });
        let mut target = ship("target", &[]);
        target.hull = fixed(1000);
        let mut destruct = special("destruct", A2Effect::SelfDestruct(fixed(200)), A2Target::Immediate, false);
        destruct.energy_cost = Fixed::ZERO;
        destruct.a2_special.as_mut().unwrap().duration = 1;
        let db = ContentDb::builder().profile(profile).features(profile.features())
            .unit(caster).unit(target).weapon(destruct).build().unwrap();
        let mut sim = setup(db);
        let caster = spawn(&mut sim, "caster", 0, 0);
        // Max radius 400, so these sit at 0.3, 0.6, 0.9 and 1.1 of it.
        let at = [120, 240, 360, 440];
        let enemies = at.map(|x| spawn(&mut sim, "target", 1, x));
        let friend = spawn(&mut sim, "target", 0, -120);
        sim.step(&[cast(0, caster, 0, Target::None)]);
        let dying = sim.step(&[]);
        assert!(dying.events.iter().any(|e| matches!(e, SimEvent::Dying { id, by: Some(by) } if *id == caster && *by == caster)));
        let end = sim.dying_ends(caster).expect("the countdown begins the death phase");
        assert_eq!(end, 1 + crate::combat::dying::DYING_STANDING_TICKS + crate::combat::dying::DYING_LATE_TICKS);
        let mut restored = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
        while sim.view().unit(caster).is_some() {
            let original = sim.step(&[]);
            let loaded = restored.step(&[]);
            assert_eq!(original.events, loaded.events);
            assert_eq!(original.view.digest, loaded.view.digest);
            assert!(original.view.tick <= end + 1);
            assert!(original.events.iter().all(|e| !matches!(e, SimEvent::Hit { .. })));
        }
        let start = sim.view().tick;
        assert_eq!(start, end + 1);
        let mut first_hit = None;
        for _ in 0..(21 * sta_core::TICK_HZ) {
            let out = sim.step(&[]);
            if first_hit.is_none() && out.events.iter().any(|e| matches!(e, SimEvent::Hit { target, .. } if *target == enemies[0])) {
                first_hit = Some(out.view.tick - start);
            }
        }
        let lost = |id| (fixed(1000) - sim.view().unit(id).unwrap().hull[0]).to_f32() as f64;
        let losses = enemies.map(lost);
        // The integral `40 x [(T - d/v) - (d/v) ln(T v / d)]` with v = 20 and T = 20, worked out
        // for the three distances inside the radius.
        let expected = [271.05, 74.80, 4.14];
        for (i, &d) in at.iter().enumerate().take(3) {
            let want = expected[i];
            assert!((losses[i] - want).abs() <= want * 0.03 + 0.5, "{profile:?}: at {d} lost {} not {want}", losses[i]);
        }
        assert!(losses[0] > losses[1] && losses[1] > losses[2] && losses[2] > 0.0, "{profile:?}: {losses:?}");
        assert_eq!(losses[3], 0.0, "{profile:?}: beyond the max radius");
        assert!((lost(friend) - losses[0]).abs() < 1e-6, "{profile:?}: own units take the same");
        // The ring reaches 120 after 6 s at 20 units per second.
        let first = first_hit.unwrap();
        let six = 6 * u64::from(sta_core::TICK_HZ);
        assert!((six - 1..=six + 1).contains(&first), "{profile:?}: first hit after {first} ticks");
    }
}

/// A finished countdown is a death like any other: in every original game the craft goes through its dying phase, and
/// its blast starts when it is removed. Its owner pays the destroyed cost once, when the phase starts. A save taken
/// during the phase plays on alike. Native has no dying phase.
#[test]
fn a_self_destruct_ends_in_the_dying_phase_where_the_game_has_one() {
    let resources = [fixed(10), Fixed::ZERO, Fixed::ZERO, Fixed::ZERO];
    for profile in Profile::ALL {
        let mut caster = ship("caster", &["destruct"]);
        caster.destroyed_cost = Some(sta_content::DestroyedCost { resources, crew: Fixed::ZERO });
        caster.self_destruct_blast = Some(sta_content::SelfDestructBlast {
            damage: fixed(40), radius_factor: Fixed::ONE, rate: fixed(300), variance: Fixed::ZERO, crew_loss: Default::default(), rows: None,
        });
        let mut destruct = special("destruct", A2Effect::SelfDestruct(fixed(200)), A2Target::Immediate, false);
        destruct.energy_cost = Fixed::ZERO;
        let db = ContentDb::builder().profile(profile).features(profile.features())
            .unit(caster).unit(ship("target", &[])).weapon(destruct).build().unwrap();
        let mut sim = setup(db);
        let caster = spawn(&mut sim, "caster", 0, 0);
        let enemy = spawn(&mut sim, "target", 1, 60);
        sim.economy.set_stock(PlayerId(0), [fixed(100), Fixed::ZERO, Fixed::ZERO, Fixed::ZERO]);
        sim.step(&[cast(0, caster, 0, Target::None)]);
        let mut started = None;
        for _ in 0..8 {
            let out = sim.step(&[]);
            if out.events.iter().any(|e| matches!(e, SimEvent::Dying { id, by: Some(by) } if *id == caster && *by == caster)) {
                started = Some(out.view.tick);
                break;
            }
        }
        if profile == Profile::Native {
            assert_eq!(started, None);
            assert!(sim.unit(caster).is_none(), "Native: removed as the countdown ends");
            continue;
        }
        assert!(started.is_some(), "{profile:?}: the dying phase starts");
        assert_eq!(sim.economy.stock_of(PlayerId(0))[0], fixed(90), "{profile:?}: paid as the phase starts");
        let ends = sim.dying_ends(caster).unwrap();
        assert!(ends > sim.clock + sta_core::TICK_HZ as u64, "{profile:?}: a phase of seconds");
        for _ in 0..10 {
            sim.step(&[]);
        }
        let mut loaded = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
        while sim.unit(caster).is_some() {
            assert!(sim.clock <= ends, "{profile:?}");
            assert_eq!(sim.unit(enemy).unwrap().hull[0], fixed(200), "{profile:?}: no blast before the removal");
            let (a, b) = (sim.step(&[]), loaded.step(&[]));
            assert_eq!((a.events, a.view.digest), (b.events, b.view.digest), "{profile:?}");
        }
        for _ in 0..25 {
            let (a, b) = (sim.step(&[]), loaded.step(&[]));
            assert_eq!((a.events, a.view.digest), (b.events, b.view.digest), "{profile:?}");
        }
        assert!(sim.unit(enemy).unwrap().hull[0] < fixed(200), "{profile:?}: the blast follows");
        assert_eq!(sim.economy.stock_of(PlayerId(0))[0], fixed(90), "{profile:?}: paid once");
    }
}

#[test]
fn self_destruct_toggles_per_unit_at_each_units_own_slot() {
    let db = ContentDb::builder().profile(Profile::Sta1Classic).features(Profile::Sta1Classic.features())
        .unit(ship("first", &["destruct"]))
        .unit(ship("second", &["inhibitor", "destruct"]))
        .weapon(special("destruct", A2Effect::SelfDestruct(fixed(120)), A2Target::Immediate, false))
        .weapon(special("inhibitor", A2Effect::Myotron, A2Target::Immediate, true))
        .build().unwrap();
    let mut sim = setup(db);
    let first = spawn(&mut sim, "first", 0, 0);
    let second = spawn(&mut sim, "second", 0, 300);
    // One press of a mixed selection: one order per slot, each unit at its own.
    let out = sim.step(&[cast(0, first, 0, Target::None), cast(0, second, 1, Target::None)]);
    assert!(super::a1_special_active(&out.view, first, 0));
    assert!(super::a1_special_active(&out.view, second, 1));
    // The next press cancels each running countdown on its own unit.
    let out = sim.step(&[cast(0, first, 0, Target::None)]);
    assert!(!super::a1_special_active(&out.view, first, 0));
    assert!(super::a1_special_active(&out.view, second, 1));
}

/// The sensor memo (#1017) is exact only while its inputs hold everything the sensor pass reads.
/// The stock special weapons added two things the pass reads (#1471): a seat's intel on
/// another seat's craft and a jammed sensor system's override range. Each is changed here with
/// nothing else the pass reads changing (no craft moves), so a memo filled before the effect
/// would answer with the old sight if its inputs left the effect out.
#[test]
fn the_sensor_memo_follows_intel_and_jamming() {
    use crate::sensors::{Memo, Passes, compute, compute_memo};
    use sta_content::stock_special::StockSpecial;
    let fresh = |sim: &Sim| -> Passes {
        compute(&sim.units, sim.content.as_deref(), sim.diplomacy(), &sim.specials, &sim.subsystems, sim.tick, sim.bounds)
    };
    let memoised = |memo: &mut Memo, sim: &Sim| -> Passes {
        compute_memo(memo, &sim.units, sim.content.as_deref(), sim.diplomacy(), &sim.specials, &sim.subsystems, sim.tick, sim.bounds)
    };
    let check = |sim: &mut Sim, cast: Command, what: &str| {
        let mut memo = Memo::default();
        let before = memoised(&mut memo, sim);
        sim.step(&[cast]);
        let after = fresh(sim);
        assert_ne!(after, before, "{what}: the effect changes what a seat sees");
        assert_eq!(memoised(&mut memo, sim), after, "{what}: the memo answers as a fresh pass");
    };

    // Intel: a spy on one enemy craft lends its sensors to the caster's seat.
    let spy = special("spy", A2Effect::Stock(StockSpecial::RomulanSpy), A2Target::Entity, false);
    let mut scout = ship("scout", &["spy"]);
    scout.sensor = fixed(90);
    let db = ContentDb::builder().profile(Profile::Sta1Classic)
        .unit(scout).unit(ship("target", &[])).weapon(spy).build().unwrap();
    let mut sim = setup(db);
    let scout = spawn(&mut sim, "scout", 0, 0);
    let target = spawn(&mut sim, "target", 1, 70);
    spawn(&mut sim, "target", 1, 220);
    check(&mut sim, cast(0, scout, 0, Target::Entity(target)), "intel");

    // A jammed sensor system: the target's seat no longer sees the caster.
    let mut sim = world();
    let caster = spawn(&mut sim, "caster", 0, 0);
    let target = spawn(&mut sim, "target", 1, 75);
    sim.step(&[]);
    check(&mut sim, cast(0, caster, 1, Target::Entity(target)), "jamming");
}

/// The cloak aura acts only on allied craft that are already cloaked: inside it, a cloaked
/// craft whose device holds its weapons off fires, and firing does not end its cloak. It hides
/// no craft. Read from the executable, static.
#[test]
fn a_cloak_aura_lets_cloaked_allies_fire_and_hides_no_one() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        cloaked_ally_fires_inside_the_aura_only(profile);
    }
}

/// The gun does not set `cloakEnable`: no game asks it for an ordinary weapon.
fn cloaked_ally_fires_inside_the_aura_only(profile: Profile) {
    use sta_content::stock_special::{Aura, StockSpecial};
    let mut gun = WeaponDef::new("gun", "phaser", WeaponKind::Beam);
    gun.range = fixed(200);
    gun.refire = 1;
    gun.initial_shot_delay_modifier = Some(Fixed::ZERO);
    let mut device = WeaponDef::new("cloak", "cloakingdeviceimp", WeaponKind::Beam);
    device.effect_ticks = 1;
    device.disable_weapons = true;
    let mut aura = special("aura", A2Effect::Stock(StockSpecial::Aura { effect: Aura::Cloak, interval: 1 }), A2Target::Immediate, false);
    aura.energy_cost = Fixed::ZERO;
    aura.range = fixed(300);
    // The area-effect class forces `toggle` on when its ODF is read.
    aura.toggle = true;
    let mut features = profile.features();
    features.start_fire_hold = false;
    let db = ContentDb::builder().profile(profile).features(features)
        .unit(ship("cloaker", &["gun", "cloak"])).unit(ship("booster", &["aura"])).unit(ship("target", &[]))
        .weapon(gun).weapon(device).weapon(aura).build().unwrap();
    let mut sim = setup(db);
    let cloaker = spawn(&mut sim, "cloaker", 0, 0);
    let booster = spawn(&mut sim, "booster", 0, -50);
    spawn(&mut sim, "target", 1, 150);
    let cloak = Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(Order::Cloak { units: vec![cloaker], on: true }) };
    let fired = |sim: &mut Sim, first: &[Command], ticks: u32| {
        let mut shots = 0;
        for tick in 0..ticks {
            let out = sim.step(if tick == 0 { first } else { &[] });
            shots += out.events.iter().filter(|e| matches!(e, SimEvent::Fired { shooter, .. } if *shooter == cloaker)).count();
        }
        shots
    };
    let seen_by_enemy = |sim: &Sim, id| sim.view().visible_to(PlayerId(1)).iter().any(|u| u.id == id);

    assert_eq!(fired(&mut sim, &[cloak], 6), 0, "cloaked, its device holds its weapons off");
    assert_eq!(sim.specials.cloak_state(cloaker), Some(crate::specials::CloakState::Cloaked));
    assert!(fired(&mut sim, &[cast(0, booster, 0, Target::None)], 6) > 0, "inside the aura it fires");
    assert_eq!(sim.specials.cloak_state(cloaker), Some(crate::specials::CloakState::Cloaked), "and stays cloaked");
    assert!(seen_by_enemy(&sim, booster), "the aura hides no craft");
    assert!(!seen_by_enemy(&sim, cloaker));

    let mut restored = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
    for _ in 0..4 {
        assert_eq!(sim.step(&[]).view.digest, restored.step(&[]).view.digest);
    }
    assert_eq!(fired(&mut sim, &[cast(0, booster, 0, Target::None)], 6), 0, "the aura switched off: weapons held off again");
}

/// A toggled point defence without `cloakEnable` is switched on from a full cloak only inside an
/// allied cloak aura (read from the executable, static).
#[test]
fn a_cloak_aura_lets_a_cloaked_ally_switch_its_point_defence_on() {
    use sta_content::stock_special::{Aura, StockSpecial};
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let mut device = WeaponDef::new("cloak", "cloakingdevice", WeaponKind::Beam);
        device.effect_ticks = 1;
        device.disable_weapons = true;
        let mut laser = WeaponDef::new("laser", "pointdefenselaser", WeaponKind::PointDefence);
        laser.toggle = true;
        laser.range = fixed(100);
        let mut aura = special("aura", A2Effect::Stock(StockSpecial::Aura { effect: Aura::Cloak, interval: 1 }), A2Target::Immediate, false);
        aura.energy_cost = Fixed::ZERO;
        aura.range = fixed(300);
        aura.toggle = true;
        let mut features = profile.features();
        features.pd_energy = true;
        let db = ContentDb::builder().profile(profile).features(features)
            .unit(ship("cloaker", &["cloak", "laser"])).unit(ship("booster", &["aura"]))
            .weapon(device).weapon(laser).weapon(aura).build().unwrap();
        let mut sim = setup(db);
        let cloaker = spawn(&mut sim, "cloaker", 0, 0);
        let booster = spawn(&mut sim, "booster", 0, -50);
        let cloak = Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(Order::Cloak { units: vec![cloaker], on: true }) };
        sim.step(&[cloak]);
        sim.step(&[]);
        assert_eq!(sim.specials.cloak_state(cloaker), Some(crate::specials::CloakState::Cloaked), "{profile:?}");
        sim.step(&[cast(0, cloaker, 1, Target::None)]);
        assert!(!sim.weapons.pd_is_on(cloaker, 1), "{profile:?}: outside an aura");
        sim.step(&[cast(0, booster, 0, Target::None)]);
        // The aura reaches a loaded game's first orders too.
        let mut sim = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
        sim.step(&[cast(0, cloaker, 1, Target::None)]);
        assert!(sim.weapons.pd_is_on(cloaker, 1), "{profile:?}: inside it");
    }
}

/// A weapon-enhancer aura multiplies the damage of an allied craft's phaser and torpedo
/// classes only; other ordnance classes keep theirs. Read from the executable, static.
#[test]
fn a_weapon_aura_multiplies_only_its_ordnance_classes() {
    use sta_content::stock_special::{Aura, StockSpecial};
    let hull_lost = |class: &str, aura_on: bool| {
        let mut gun = WeaponDef::new("gun", class, WeaponKind::Beam);
        gun.range = fixed(200);
        gun.refire = 10_000;
        gun.damage = fixed(10);
        let mut aura = special("aura", A2Effect::Stock(StockSpecial::Aura {
            effect: Aura::Weapons { damage: fixed(2), range: Fixed::ONE }, interval: 1,
        }), A2Target::Immediate, false);
        aura.energy_cost = Fixed::ZERO;
        aura.range = fixed(300);
        let db = ContentDb::builder().profile(Profile::Sta2Classic)
            .unit(ship("shooter", &["gun"])).unit(ship("booster", &["aura"])).unit(ship("target", &[]))
            .weapon(gun).weapon(aura).build().unwrap();
        let mut sim = setup(db);
        let booster = spawn(&mut sim, "booster", 0, -350);
        if aura_on {
            sim.step(&[cast(0, booster, 0, Target::None)]);
            sim.units.get_mut(booster).unwrap().pos = pos(-50);
        }
        spawn(&mut sim, "shooter", 0, 0);
        let target = spawn(&mut sim, "target", 1, 150);
        for _ in 0..30 {
            sim.step(&[]);
        }
        fixed(200) - sim.view().unit(target).unwrap().hull[0]
    };
    for class in ["phaser", "photontorpedo", "shieldremovingtorpedo"] {
        let plain = hull_lost(class, false);
        assert!(plain > Fixed::ZERO, "{class}");
        assert_eq!(hull_lost(class, true), plain * fixed(2), "{class}");
    }
    let plain = hull_lost("pulse", false);
    assert!(plain > Fixed::ZERO);
    assert_eq!(hull_lost("pulse", true), plain, "another class keeps its damage");
}

/// The view names the craft an enhancer or scrambler aura reaches (allies in range, not enemies), for the renderer's
/// wave lights.
#[test]
fn the_view_names_the_craft_each_aura_reaches() {
    use crate::view::{AuraKind, AuraRow};
    use sta_content::stock_special::{Aura, StockSpecial};
    let aura = |name: &str, effect| {
        let mut w = special(name, A2Effect::Stock(StockSpecial::Aura { effect, interval: 1 }), A2Target::Immediate, false);
        w.energy_cost = Fixed::ZERO;
        w.range = fixed(300);
        w
    };
    let boost = aura("boost", Aura::Weapons { damage: fixed(2), range: Fixed::ONE });
    let jam = aura("jam", Aura::Sensors { fraction: Fixed::ONE });
    let db = ContentDb::builder().profile(Profile::Sta2Classic)
        .unit(ship("booster", &["boost", "jam"])).unit(ship("plain", &[]))
        .weapon(boost).weapon(jam).build().unwrap();
    let (kb, kj) = (db.key("boost").unwrap(), db.key("jam").unwrap());
    let mut sim = setup(db);
    let booster = spawn(&mut sim, "booster", 0, 0);
    let friend = spawn(&mut sim, "plain", 0, 100);
    let far = spawn(&mut sim, "plain", 0, 900);
    let enemy = spawn(&mut sim, "plain", 1, 50);
    assert!(sim.view().aura_rows.is_empty(), "no aura cast: no rows");
    sim.step(&[cast(0, booster, 0, Target::None)]);
    sim.step(&[cast(0, booster, 1, Target::None)]);
    let rows = sim.view().aura_rows.clone();
    let has = |u, kind, weapon| rows.contains(&AuraRow { unit: u, kind, weapon });
    assert!(has(booster, AuraKind::Weapons, kb) && has(booster, AuraKind::Sensors, kj), "{rows:?}");
    assert!(has(friend, AuraKind::Weapons, kb) && has(friend, AuraKind::Sensors, kj), "{rows:?}");
    assert!(rows.iter().all(|r| r.unit != far && r.unit != enemy), "out of reach or not allied: {rows:?}");
    assert!(rows.windows(2).all(|w| (w[0].unit, w[0].kind) < (w[1].unit, w[1].kind)), "sorted, one row per craft and kind");
}

/// The view names the object whose own speed boost runs, a station too, and the craft a psionic insanity holds, for as
/// long as each runs; a computer override gets no row (the renderer's wave lights).
#[test]
fn the_view_names_boosted_objects_and_craft_held_by_an_insanity() {
    use crate::view::{AuraKind, AuraRow};
    use sta_content::stock_special::StockSpecial;
    let mut boost = special("boost", A2Effect::Stock(StockSpecial::SpeedBoost { multiplier: fixed(2) }), A2Target::Immediate, false);
    (boost.energy_cost, boost.toggle) = (Fixed::ZERO, true);
    let held = |name: &str, effect| {
        let mut w = special(name, A2Effect::Stock(effect), A2Target::Entity, false);
        w.energy_cost = Fixed::ZERO;
        w.a2_special.as_mut().unwrap().duration = 5;
        w
    };
    let mut yard = UnitDef::new("yard", "shipyard");
    let racer = ship("racer", &["boost", "mad", "take"]);
    (yard.hardpoints, yard.hull, yard.crew, yard.special_energy_max) = (racer.hardpoints[..1].to_vec(), fixed(200), fixed(40), fixed(200));
    let db = ContentDb::builder().profile(Profile::Sta2Classic).features(Profile::Sta2Classic.features())
        .unit(racer).unit(yard).unit(ship("target", &[]))
        .weapon(boost).weapon(held("mad", StockSpecial::Insanity)).weapon(held("take", StockSpecial::ComputerOverride))
        .build().unwrap();
    let (kb, km) = (db.key("boost").unwrap(), db.key("mad").unwrap());
    let mut sim = setup(db);
    let racer = spawn(&mut sim, "racer", 0, 0);
    let yard = spawn(&mut sim, "yard", 0, 900);
    let (mad, taken) = (spawn(&mut sim, "target", 1, 50), spawn(&mut sim, "target", 1, -50));
    assert!(sim.view().aura_rows.is_empty(), "nothing cast: no rows");
    sim.step(&[cast(0, racer, 0, Target::None), cast(0, yard, 0, Target::None)]);
    let rows = sim.view().aura_rows.clone();
    assert!(rows.contains(&AuraRow { unit: racer, kind: AuraKind::Speed, weapon: kb }), "{rows:?}");
    assert!(rows.contains(&AuraRow { unit: yard, kind: AuraKind::Speed, weapon: kb }), "a station too: {rows:?}");
    sim.step(&[cast(0, racer, 1, Target::Entity(mad))]);
    sim.step(&[cast(0, racer, 2, Target::Entity(taken))]);
    let rows = sim.view().aura_rows.clone();
    assert_eq!(sim.view().unit(taken).unwrap().owner, PlayerId(0), "the override took its target");
    assert!(rows.contains(&AuraRow { unit: mad, kind: AuraKind::Insanity, weapon: km }), "{rows:?}");
    assert!(rows.iter().all(|r| r.unit != taken), "a computer override lights nothing: {rows:?}");
    assert!(rows.windows(2).all(|w| (w[0].unit, w[0].kind) < (w[1].unit, w[1].kind)), "sorted");
    // The boost switched off, the takeover run out.
    sim.step(&[cast(0, racer, 0, Target::None), cast(0, yard, 0, Target::None)]);
    for _ in 0..8 { sim.step(&[]); }
    assert!(sim.view().aura_rows.is_empty(), "{:?}", sim.view().aura_rows);
}

/// Of two scramblers over a craft the one switched on first counts, whichever is stronger.
#[test]
fn the_first_of_two_scramblers_counts() {
    use sta_content::stock_special::{Aura, StockSpecial};
    let jam = |name: &str, fraction| {
        let mut w = special(name, A2Effect::Stock(StockSpecial::Aura { effect: Aura::Sensors { fraction }, interval: 1 }), A2Target::Immediate, false);
        (w.energy_cost, w.range) = (Fixed::ZERO, fixed(300));
        w
    };
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        for strong_first in [false, true] {
            let db = ContentDb::builder().profile(profile).features(profile.features())
                .unit(ship("jammer", &["weak", "strong"])).unit(ship("target", &[])).unit(ship("shooter", &["gun"]))
                .weapon(jam("weak", Fixed::ZERO)).weapon(jam("strong", Fixed::ONE))
                .weapon(WeaponDef::new("gun", "phaser", WeaponKind::Beam)).build().unwrap();
            let gun = db.weapon(db.key("gun").unwrap()).unwrap().clone();
            let mut sim = setup(db);
            let (jammer, target) = (spawn(&mut sim, "jammer", 1, 0), spawn(&mut sim, "target", 1, 50));
            let shooter = spawn(&mut sim, "shooter", 0, 900);
            for slot in if strong_first { [1, 0] } else { [0, 1] } {
                sim.step(&[cast(1, jammer, slot, Target::None)]);
            }
            let content = sim.content.clone().unwrap();
            let teams = sim.diplomacy();
            let mut rng = sim.rng.clone();
            let missed = (0..20).filter(|_| crate::combat::hit_roll::shot_misses(&content, &sim.specials, &sim.units, teams, &sim.subsystems, sim.clock,
                sim.units.get(shooter).unwrap(), &gun, sim.units.get(target).unwrap(), Fixed::ONE, &mut rng)).count();
            assert_eq!(missed, if strong_first { 20 } else { 0 }, "{profile:?}, strong first {strong_first}");
        }
    }
}

/// Roots: the weapon enhancer skips an allied craft tagged with one of two `avoidanceClass` values, the sensor scrambler
/// one of two others (one value is shared); the other profiles skip nobody. Invented ODF names; the tags are the rule's.
#[test]
fn roots_auras_skip_allies_by_their_avoidance_class() {
    use crate::view::{AuraKind, AuraRow};
    use sta_content::stock_special::{Aura, StockSpecial};
    let aura = |name: &str, effect| {
        let mut w = special(name, A2Effect::Stock(StockSpecial::Aura { effect, interval: 1 }), A2Target::Immediate, false);
        w.energy_cost = Fixed::ZERO;
        w.range = fixed(300);
        w
    };
    for profile in [Profile::Fo4, Profile::Sta2Classic, Profile::FleetOps4] {
        let mut b = ContentDb::builder().profile(profile)
            .unit(ship("booster", &["boost", "jam"]))
            .weapon(aura("boost", Aura::Weapons { damage: fixed(2), range: Fixed::ONE }))
            .weapon(aura("jam", Aura::Sensors { fraction: Fixed::ONE }));
        for (name, class) in [("plain", None), ("tag_enhancer", Some(125)), ("tag_scrambler", Some(123)), ("tag_both", Some(124)), ("tag_other", Some(5))] {
            let mut u = ship(name, &[]);
            u.stats.avoidance_class = class;
            b = b.unit(u);
        }
        let db = b.build().unwrap();
        let (kb, kj) = (db.key("boost").unwrap(), db.key("jam").unwrap());
        let mut sim = setup(db);
        let booster = spawn(&mut sim, "booster", 0, 0);
        let ids: Vec<(&str, EntityId)> = ["plain", "tag_enhancer", "tag_scrambler", "tag_both", "tag_other"]
            .into_iter().enumerate().map(|(i, n)| (n, spawn(&mut sim, n, 0, 50 + 10 * i as i32))).collect();
        sim.step(&[cast(0, booster, 0, Target::None)]);
        sim.step(&[cast(0, booster, 1, Target::None)]);
        let rows = sim.view().aura_rows.clone();
        let roots = profile == Profile::Fo4;
        for (name, id) in ids {
            let weapons = rows.contains(&AuraRow { unit: id, kind: AuraKind::Weapons, weapon: kb });
            let sensors = rows.contains(&AuraRow { unit: id, kind: AuraKind::Sensors, weapon: kj });
            let (skip_weapons, skip_sensors) = match name {
                "tag_enhancer" => (true, false),
                "tag_scrambler" => (false, true),
                "tag_both" => (true, true),
                _ => (false, false),
            };
            assert_eq!(weapons, !(roots && skip_weapons), "{profile:?} {name} weapons {rows:?}");
            assert_eq!(sensors, !(roots && skip_sensors), "{profile:?} {name} sensors {rows:?}");
        }
        assert!(rows.iter().any(|r| r.unit == booster), "{profile:?}: the caster itself is untagged");
    }
}

fn insanity_owner(profile: Profile, rows: Vec<(String, sta_content::RaceBoarding)>, target_crew: Fixed) -> PlayerId {
    use sta_content::stock_special::StockSpecial;
    let mad = special("insanity_fixture", A2Effect::Stock(StockSpecial::Insanity), A2Target::Entity, false);
    let mut target = ship("target", &[]);
    target.race = "beta".into();
    target.crew = target_crew;
    let db = ContentDb::builder().profile(profile).features(profile.features())
        .unit(ship("caster", &["insanity_fixture"])).unit(target).weapon(mad)
        .build().unwrap();
    let db = db.with_rules(sta_content::Rules::default().with_race_boarding(rows));
    let mut sim = setup(db);
    let caster = spawn(&mut sim, "caster", 0, 0);
    let target = spawn(&mut sim, "target", 1, 50);
    sim.step(&[cast(0, caster, 0, Target::Entity(target))]);
    sim.view().unit(target).unwrap().owner
}

/// Psionic insanity follows the race's `affectedByPsionicInsanity` and needs a crew of one or more;
/// `canBeCommandeered` does not gate it (Armada II and the Fleet Operations engines).
#[test]
fn psionic_insanity_follows_the_race_flag_and_needs_crew_aboard() {
    use sta_content::RaceBoarding;
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let row = |b: RaceBoarding| vec![("beta".to_owned(), b)];
        assert_ne!(insanity_owner(profile, Vec::new(), fixed(40)), PlayerId(1), "{profile:?}: default race is affected");
        let immune = RaceBoarding { affected_by_psionic_insanity: false, ..RaceBoarding::default() };
        assert_eq!(insanity_owner(profile, row(immune), fixed(40)), PlayerId(1), "{profile:?}: flag 0 is immune");
        let not_capturable = RaceBoarding { can_be_commandeered: false, ..RaceBoarding::default() };
        assert_ne!(insanity_owner(profile, row(not_capturable), fixed(40)), PlayerId(1), "{profile:?}: canBeCommandeered does not gate");
        assert_eq!(insanity_owner(profile, Vec::new(), Fixed::from_f64(0.5)), PlayerId(1), "{profile:?}: under one crew is immune");
    }
}

/// The computer override keeps `canBeCommandeered` as its gate.
#[test]
fn computer_override_still_follows_can_be_commandeered() {
    use sta_content::RaceBoarding;
    use sta_content::stock_special::StockSpecial;
    let take = special("override_fixture", A2Effect::Stock(StockSpecial::ComputerOverride), A2Target::Entity, false);
    let mut target = ship("target", &[]);
    target.race = "beta".into();
    let rows = vec![("beta".to_owned(), RaceBoarding { can_be_commandeered: false, ..RaceBoarding::default() })];
    let db = ContentDb::builder().profile(Profile::Sta2Classic)
        .unit(ship("caster", &["override_fixture"])).unit(target).weapon(take)
        .build().unwrap()
        .with_rules(sta_content::Rules::default().with_race_boarding(rows));
    let mut sim = setup(db);
    let caster = spawn(&mut sim, "caster", 0, 0);
    let target = spawn(&mut sim, "target", 1, 50);
    sim.step(&[cast(0, caster, 0, Target::Entity(target))]);
    assert_eq!(sim.view().unit(target).unwrap().owner, PlayerId(1));
}

fn commando_world(profile: Profile, delay: u64) -> (Sim, EntityId) {
    let mut team = special("commando_fixture", A2Effect::Commando(fixed(10)), A2Target::Entity, false);
    team.a2_special.as_mut().unwrap().duration = delay;
    let db = ContentDb::builder().profile(profile).features(profile.features())
        .unit(ship("caster", &["commando_fixture"])).unit(ship("target", &[])).weapon(team)
        .build().unwrap();
    let mut sim = setup(db);
    let caster = spawn(&mut sim, "caster", 0, 0);
    let target = spawn(&mut sim, "target", 1, 50);
    sim.step(&[cast(0, caster, 0, Target::Entity(target))]);
    (sim, target)
}

fn crew_of(sim: &Sim, id: EntityId) -> Fixed {
    sim.view().unit(id).unwrap().crew.unwrap()[0]
}

/// A commando team boards `timeDelay` after the hit, not at once (Armada I and II alike).
#[test]
fn a_commando_team_boards_after_the_time_delay() {
    for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo4] {
        let (mut sim, target) = commando_world(profile, 6);
        let full = fixed(40);
        assert_eq!(crew_of(&sim, target), full, "{profile:?}: nobody aboard at the hit");
        for _ in 0..4 {
            sim.step(&[]);
            assert_eq!(crew_of(&sim, target), full, "{profile:?}: nobody aboard before the delay");
        }
        // A save while the team is on its way keeps it.
        let mut loaded = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
        for _ in 0..4 {
            assert_eq!(sim.step(&[]).view.digest, loaded.step(&[]).view.digest);
        }
        assert!(crew_of(&sim, target) < full, "{profile:?}: the team fought aboard after the delay");
        assert_eq!(crew_of(&loaded, target), crew_of(&sim, target));
        // No delay: the team boards at the hit, as before.
        let (sim, target) = commando_world(profile, 0);
        assert!(crew_of(&sim, target) < full, "{profile:?}: no delay boards at once");
    }
}

/// A commando team on its way is lost with its target.
#[test]
fn a_commando_team_on_its_way_is_lost_with_its_target() {
    let (mut sim, target) = commando_world(Profile::Sta2Classic, 6);
    sim.step(&[Command { player: PlayerId::SCRIPT, seq: 1, kind: CommandKind::Edit(Edit::Remove(target)) }]);
    assert!(sim.view().unit(target).is_none());
    // Past the caster's reload and the team's delay nothing of the cast is left.
    for _ in 0..8 {
        sim.step(&[]);
    }
    assert!(sim.specials.a2.is_empty(), "the team is lost with its target");
}

/// The nebula flux hits each craft in the square box of +-`damage_range` around its point once
/// per kind of nebula it is in.
#[test]
fn a_nebula_flux_hits_its_square_box_once_per_kind_of_nebula() {
    use sta_content::stock_special::StockSpecial;
    let mut flux = special("flux", A2Effect::Stock(StockSpecial::NebulaFlux { radius: fixed(100), damage: fixed(25) }), A2Target::Point, false);
    flux.energy_cost = Fixed::ZERO;
    let calm = "craft_speed_coefficient = 1\n";
    let db = ContentDb::builder().profile(Profile::Sta2Classic)
        .unit(ship("caster", &["flux"])).unit(ship("target", &[]))
        .unit(crate::nebula::tests::nebula("gas_one", calm)).unit(crate::nebula::tests::nebula("gas_two", calm))
        .weapon(flux).build().unwrap();
    let at = Vec3 { x: fixed(100), ..Vec3::ZERO };
    let mut map = MapDef::empty();
    // Both kinds cover the box; the second only its +Z half.
    map.regions = vec![
        crate::nebula::tests::neb("gas_one", at, 400),
        crate::nebula::tests::neb("gas_two", Vec3 { z: fixed(300), ..at }, 300),
    ];
    let seat = |p| PlayerSetup { id: PlayerId(p), team: TeamId(p), race: "test".into(), control: Control::Idle };
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 3, content: Arc::new(db), map: Arc::new(map), options: GameOptions::default(), players: vec![seat(0), seat(1)],
    });
    let caster = spawn(&mut sim, "caster", 0, -50);
    let key = sim.content().unwrap().key("target").unwrap();
    let mut put = |x: i32, z: i32| sim.spawn_def(key, PlayerId(1), Vec3 { x: fixed(x), y: Fixed::ZERO, z: fixed(z) }, (Fixed::ONE, Fixed::ZERO)).unwrap();
    // A corner of the box, 127 from its centre: outside the circle, inside the square.
    let corner = put(190, -90);
    let both = put(100, 90);
    let beyond = put(210, 0);
    let mut hits = std::collections::BTreeMap::<EntityId, Vec<Fixed>>::new();
    let mut events = sim.step(&[cast(0, caster, 0, Target::Point(at))]).events;
    for _ in 0..30 {
        events.extend(sim.step(&[]).events);
    }
    for e in events {
        if let SimEvent::Hit { target, by, hull, .. } = e && by == caster {
            hits.entry(target).or_default().push(hull);
        }
    }
    assert_eq!(hits.get(&corner), Some(&vec![fixed(25)]), "the box corner is hit once");
    assert_eq!(hits.get(&both), Some(&vec![fixed(25), fixed(25)]), "two kinds, two hits");
    assert!(!hits.contains_key(&beyond) && !hits.contains_key(&caster), "{hits:?}");
}

/// A sim on an open 1000 x 1000 map with one ship at (`x`, 500) facing `heading`.
fn singularity_world(x: i32, heading: (Fixed, Fixed)) -> (Sim, crate::world::Entity) {
    let db = ContentDb::builder().profile(Profile::Sta2Classic).unit(ship("caster", &[])).build().unwrap();
    let mut map = MapDef::empty();
    map.bounds = (Vec3 { x: Fixed::ZERO, y: fixed(-100), z: Fixed::ZERO }, Vec3 { x: fixed(1000), y: fixed(100), z: fixed(1000) });
    let seat = |p| PlayerSetup { id: PlayerId(p), team: TeamId(p), race: "test".into(), control: Control::Idle };
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 3, content: Arc::new(db), map: Arc::new(map), options: GameOptions::default(), players: vec![seat(0)],
    });
    let key = sim.content().unwrap().key("caster").unwrap();
    let id = sim.spawn_def(key, PlayerId(0), Vec3 { x: fixed(x), y: Fixed::ZERO, z: fixed(500) }, heading).unwrap();
    let caster = sim.units.get(id).unwrap().clone();
    (sim, caster)
}

#[test]
fn a_quantum_singularity_searches_from_a_random_start_inside_the_map_margin() {
    let flat = |a: Vec3, b: Vec3| ((a.x - b.x) * (a.x - b.x) + (a.z - b.z) * (a.z - b.z)).sqrt();
    let (mut sim, caster) = singularity_world(500, (Fixed::ONE, Fixed::ZERO));
    let mut seen = Vec::new();
    for _ in 0..12 {
        let p = sim.singularity_exit(&caster, fixed(200), fixed(300), fixed(40), fixed(16)).expect("open space");
        let r = flat(p, caster.pos);
        assert!(r >= fixed(199) && r <= fixed(221), "the first ring starts within half a step past the minimum: {r:?}");
        seen.push((p.x.to_bits() >> 32, p.z.to_bits() >> 32));
    }
    seen.sort();
    seen.dedup();
    assert!(seen.len() > 6, "the start angle is random, not the caster's heading: {seen:?}");
    // The radius must stay below the maximum.
    assert_eq!(sim.singularity_exit(&caster, fixed(200), fixed(200), fixed(40), fixed(16)), None);
    // A caster 50 from the west edge, facing out of the map: only points 100 inside count.
    let (mut sim, caster) = singularity_world(50, (-Fixed::ONE, Fixed::ZERO));
    for _ in 0..12 {
        let p = sim.singularity_exit(&caster, fixed(100), fixed(101), Fixed::ZERO, fixed(16)).expect("a point east of the caster");
        assert!(p.x >= fixed(100), "{p:?}");
    }
}

/// #1740: a `nebulaType` 3 nebula ends the drones' damage over time on the craft inside it, every
/// tick; another type leaves it running. Armada I has no `nebulaType`.
#[test]
fn a_hiding_nebula_ends_the_drones_damage_over_time_on_a_craft_inside() {
    use crate::nebula::tests::{neb, nebula};
    use sta_content::stock_special::StockSpecial;
    let drones = |profile, odf: &str| {
        let mut drones = special("swarm", A2Effect::Stock(StockSpecial::Drones), A2Target::Entity, false);
        drones.drones = Some(Box::new(sta_content::def::ClassDamage { damage: fixed(3), ..Default::default() }));
        drones.a2_special.as_mut().unwrap().duration = 100;
        let db = ContentDb::builder().profile(profile)
            .unit(ship("caster", &["swarm"])).unit(ship("target", &[]))
            .unit(nebula("cloud_hide", "nebulaType = 3\n")).unit(nebula("cloud_plain", "nebulaType = 0\n"))
            .weapon(drones).build().unwrap();
        let mut map = MapDef::empty();
        map.regions = vec![neb(odf, pos(300), 100)];
        let seat = |p| PlayerSetup { id: PlayerId(p), team: TeamId(p), race: "test".into(), control: Control::Idle };
        let mut sim = Sim::from_setup(&GameSetup {
            seed: 3, content: Arc::new(db), map: Arc::new(map), options: GameOptions::default(), players: vec![seat(0), seat(1)],
        });
        let caster = spawn(&mut sim, "caster", 0, 0);
        let target = spawn(&mut sim, "target", 1, 40);
        sim.step(&[cast(0, caster, 0, Target::Entity(target))]);
        let hits = |sim: &mut Sim, ticks| (0..ticks).flat_map(|_| sim.step(&[]).events)
            .filter(|e| matches!(e, SimEvent::Hit { target: t, .. } if *t == target)).count();
        let before = hits(&mut sim, 5);
        assert!(before > 0, "the drones hit before the target is in the cloud");
        assert!(sim.edit_position(target, pos(300)));
        hits(&mut sim, 1);
        (before, hits(&mut sim, 20))
    };
    assert_eq!(drones(Profile::Sta2Classic, "cloud_hide").1, 0, "ended inside a type 3 nebula");
    assert!(drones(Profile::Sta2Classic, "cloud_plain").1 > 0, "type 0 leaves them running");
    assert!(drones(Profile::Sta1Classic, "cloud_hide").1 > 0, "Armada I has no nebulaType");
}

/// Drones hurt their target every tick by its class's `damageBase` and a share of its `damageVariance`, without a
/// draw. The hull takes it, never a system; the hit names nobody, and drones sent later hurt beside the first.
#[test]
fn drones_hurt_by_the_targets_class_every_tick_and_each_flight_on_its_own() {
    use super::a2::stock::{DRONE_HITS_PER_SECOND, DRONE_VARIANCE_DIVISOR};
    use crate::specials::StatusKind;
    use sta_content::def::{BlastRows, ClassDamage};
    use sta_content::stock_special::StockSpecial;
    use sta_core::{ContentKey, TICK_HZ};
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        for (class, base) in [("soft", 3), ("hard", 12)] {
            let mut drones = special("swarm", A2Effect::Stock(StockSpecial::Drones), A2Target::Entity, false);
            drones.a2_special.as_mut().unwrap().duration = 40;
            drones.drones = Some(Box::new(ClassDamage {
                damage: fixed(3), variance: fixed(2), crew_loss: Default::default(),
                rows: Some(Arc::new(BlastRows {
                    damage: sta_content::Lookup { base: fixed(3), rows: vec![("hard".into(), fixed(12))].into() },
                    ..BlastRows::default()
                })),
            }));
            let mut target = ship(class, &[]);
            target.casualty.system_hit_percent = [fixed(20); 5];
            let db = ContentDb::builder().profile(profile).features(profile.features())
                .unit(ship("caster", &["swarm"])).unit(target).weapon(drones).build().unwrap();
            let mut sim = setup(db);
            let caster = spawn(&mut sim, "caster", 0, 0);
            let target = spawn(&mut sim, class, 1, 40);
            let per_tick = (fixed(base) + fixed(2) / fixed(DRONE_VARIANCE_DIVISOR)) / fixed(TICK_HZ as i32) * fixed(DRONE_HITS_PER_SECOND);
            let hits = |events: &[SimEvent]| events.iter().filter_map(|e| match *e {
                SimEvent::Hit { target: t, by, weapon, hull, .. } if t == target => Some((by, weapon, hull)),
                _ => None,
            }).collect::<Vec<_>>();
            let one = (EntityId::NONE, ContentKey::NONE, per_tick);
            sim.step(&[cast(0, caster, 0, Target::Entity(target))]);
            let before = sim.unit(target).unwrap().hull[0];
            let mut out = sim.step(&[]);
            for _ in 0..9 {
                assert_eq!(hits(&out.events), [one], "{profile:?} {class}");
                out = sim.step(&[]);
            }
            assert_eq!(sim.unit(target).unwrap().hull[0], before - per_tick * fixed(10), "{profile:?}: all of it on the hull");
            sim.step(&[cast(0, caster, 0, Target::Entity(target))]);
            let out = sim.step(&[]);
            assert_eq!(hits(&out.events), [one, one], "{profile:?} {class}: two flights");
            let rows: Vec<_> = out.view.a1_specials.statuses.iter().filter_map(|s| match s.kind {
                StatusKind::Drones { source, .. } => Some((s.unit, source, s.until)),
                _ => None,
            }).collect();
            assert_eq!(rows.iter().map(|r| (r.0, r.1)).collect::<Vec<_>>(), [(target, caster); 2], "{profile:?}");
            assert!(rows[0].2 < rows[1].2, "the first sent first: {rows:?}");
        }
    }
}

/// Drones hurt on as many ticks as their `duration` has: none is lost to the tick they arrive on.
#[test]
fn drones_hurt_for_the_whole_of_their_time() {
    use sta_content::stock_special::StockSpecial;
    use sta_core::ContentKey;
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let mut drones = special("swarm", A2Effect::Stock(StockSpecial::Drones), A2Target::Entity, false);
        drones.a2_special.as_mut().unwrap().duration = 40;
        drones.drones = Some(Box::new(sta_content::def::ClassDamage { damage: fixed(3), ..Default::default() }));
        let db = ContentDb::builder().profile(profile).features(profile.features())
            .unit(ship("caster", &["swarm"])).unit(ship("target", &[])).weapon(drones).build().unwrap();
        let mut sim = setup(db);
        let caster = spawn(&mut sim, "caster", 0, 0);
        let target = spawn(&mut sim, "target", 1, 40);
        let mut events = sim.step(&[cast(0, caster, 0, Target::Entity(target))]).events;
        for _ in 0..60 {
            events.extend(sim.step(&[]).events);
        }
        let hurt = events.iter().filter(|e| matches!(e, SimEvent::Hit { target: t, by: EntityId::NONE, weapon: ContentKey::NONE, .. } if *t == target)).count();
        assert_eq!(hurt, 40, "{profile:?}");
    }
}

#[test]
fn the_tech_beam_is_offered_only_below_max_extra_weapons() {
    use sta_content::stock_special::{Beam, StockSpecial};
    let beam = special("copy_beam", A2Effect::Stock(StockSpecial::Beam {
        effect: Beam::TechAssimilation { time: 2 }, drain: Fixed::ZERO, reach: fixed(200),
    }), A2Target::Entity, false);
    let mut sample = special("sample", A2Effect::Damage, A2Target::Entity, false);
    sample.assimilatable = Some("sample_pod".into());
    let mut other = special("other", A2Effect::Damage, A2Target::Entity, false);
    other.assimilatable = Some("other_pod".into());
    // (cap, casts that fire in a row): cap 0 never, cap 1 once, cap 2 twice.
    for (cap, fires) in [(None, 0), (Some(0), 0), (Some(1), 1), (Some(2), 2)] {
        let mut cube = ship("carrier", &["copy_beam"]);
        cube.stats.max_extra_weapons = cap;
        let db = ContentDb::builder().profile(Profile::Sta2Classic)
            .unit(cube).unit(ship("target", &["sample", "other"])).weapon(beam.clone()).weapon(sample.clone()).weapon(other.clone())
            .build().unwrap();
        let mut sim = setup(db);
        let carrier = spawn(&mut sim, "carrier", 0, 0);
        let target = spawn(&mut sim, "target", 1, 50);
        let mut fired = 0;
        for _ in 0..4 {
            let out = sim.step(&[cast(0, carrier, 0, Target::Entity(target))]);
            fired += out.events.iter().filter(|e| matches!(e, SimEvent::Fired { shooter, .. } if *shooter == carrier)).count();
            for _ in 0..400 { sim.step(&[]); }
            let view = sim.view();
            let ready = crate::specials::a2_special_ready(&view, sim.content.as_deref().unwrap(), carrier, 0);
            let extras = view.a1_specials.assimilated.iter().filter(|(id, _)| *id == carrier).count();
            assert!(extras <= cap.unwrap_or(0) as usize, "cap {cap:?}");
            if extras >= cap.unwrap_or(0) as usize {
                assert!(!ready, "cap {cap:?}: not offered at the cap");
            }
        }
        assert_eq!(fired, fires, "cap {cap:?}");
    }
}

/// Sweep M2 review: unlike the chant's factor, the speed boost's `speedModifier` is not a hover-control rule. Its class
/// sets the craft's impulse whatever its control class, so a smooth craft goes faster in every profile.
#[test]
fn the_speed_boost_factor_reaches_smooth_and_hover_craft_in_every_profile() {
    use sta_content::stock_special::StockSpecial;
    use sta_content::FlightControl;
    let top = |profile: Profile, control: FlightControl| {
        let boost = special("boost", A2Effect::Stock(StockSpecial::SpeedBoost { multiplier: fixed(2) }), A2Target::Immediate, false);
        let mut craft = ship("racer", &["boost"]);
        craft.movement.control = control;
        let db = ContentDb::builder().profile(profile).features(profile.features()).unit(craft).weapon(boost).build().unwrap();
        let mut sim = setup(db);
        let racer = spawn(&mut sim, "racer", 0, 0);
        sim.step(&[cast(0, racer, 0, Target::None)]);
        let go = Command { player: PlayerId(0), seq: 1, kind: CommandKind::Order(Order::Move { units: vec![racer], to: pos(100_000), queue: false, mode: None }) };
        sim.step(&[go]);
        (0..200).map(|_| sim.step(&[]).view.unit(racer).unwrap().speed).max().unwrap()
    };
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        assert!(top(profile, FlightControl::Smooth) > fixed(150), "{profile:?}");
        assert!(top(profile, FlightControl::Hover) > fixed(150), "{profile:?}");
    }
    assert!(top(Profile::Native, FlightControl::Smooth) > fixed(150));
}

/// Sweep M2: in the Armada II family only the hover control reads the chant's speed factor, so a smooth craft under
/// the chant keeps its impulse; a hover craft there and any craft under Native go faster.
#[test]
fn the_chant_speed_factor_reaches_only_hover_craft_in_the_armada_two_family() {
    use sta_content::FlightControl;
    let top = |profile: Profile, control: FlightControl| {
        let mut chant = special("chant", A2Effect::DeathChant { fire: Fixed::ONE, repair: Fixed::ONE, damage: Fixed::ONE, speed: fixed(2) }, A2Target::Entity, false);
        chant.a2_special.as_mut().unwrap().duration = 10_000;
        let mut craft = ship("racer", &[]);
        craft.movement.control = control;
        let db = ContentDb::builder().profile(profile).features(profile.features())
            .unit(ship("caster", &["chant"])).unit(craft).weapon(chant).build().unwrap();
        let mut sim = setup(db);
        let caster = spawn(&mut sim, "caster", 0, 0);
        let racer = spawn(&mut sim, "racer", 0, 50);
        for _ in 0..4 {
            sim.step(&[cast(0, caster, 0, Target::Entity(racer))]);
        }
        assert!(sim.specials.a2_chant(sim.content().unwrap(), racer, sim.tick).is_some(), "{profile:?}: the chant holds");
        let go = Command { player: PlayerId(0), seq: 1, kind: CommandKind::Order(Order::Move { units: vec![racer], to: pos(100_000), queue: false, mode: None }) };
        sim.step(&[go]);
        (0..200).map(|_| sim.step(&[]).view.unit(racer).unwrap().speed).max().unwrap()
    };
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        assert!(top(profile, FlightControl::Smooth) <= fixed(101), "{profile:?}");
        assert!(top(profile, FlightControl::Hover) > fixed(150), "{profile:?}");
    }
    assert!(top(Profile::Native, FlightControl::Smooth) > fixed(150));
}

#[test]
fn regular_weapon_delay_holds_the_other_weapons_after_a_special_fires() {
    // Six ticks: 0.2 s at 30 Hz.
    let hold = Fixed::from_f64(0.2);
    for (profile, with_key, held) in [
        (Profile::Sta2Classic, true, true),
        (Profile::Fo4, true, true),
        (Profile::Sta2Classic, false, false),
        // Armada I holds them too (measured on the original, bench batch 5).
        (Profile::Sta1Classic, true, true),
        (Profile::Sta1Classic, false, false),
    ] {
        let mut gun = WeaponDef::new("gun", "phaser", WeaponKind::Beam);
        gun.range = fixed(200);
        gun.refire = 1;
        let mut zap = special("zap", A2Effect::Damage, A2Target::Entity, false);
        zap.base.regular_weapon_delay = with_key.then_some(hold);
        let db = ContentDb::builder().profile(profile)
            .unit(ship("caster", &["gun", "zap"]))
            .unit(ship("target", &[]))
            .weapon(gun).weapon(zap).build().unwrap();
        let mut sim = setup(db);
        let caster = spawn(&mut sim, "caster", 0, 0);
        let target = spawn(&mut sim, "target", 1, 100);
        let gun_fired = |events: &[SimEvent]| events.iter().any(|e| matches!(e,
            SimEvent::Fired { shooter, hardpoint: 0, .. } if *shooter == caster));
        let first = sim.step(&[cast(0, caster, 0, Target::Entity(target))]);
        assert!(first.events.iter().any(|e| matches!(e, SimEvent::Fired { shooter, hardpoint: 1, .. } if *shooter == caster)),
            "{profile:?}: the special fires");
        // The gun reloads in one tick: without a hold it fires on each of the next ticks.
        let shots: Vec<bool> = (1..=8).map(|_| gun_fired(&sim.step(&[]).events)).collect();
        assert_eq!(shots[..5].iter().any(|s| *s), !held, "{profile:?} key {with_key}: {shots:?}");
        assert!(shots[6..].iter().any(|s| *s), "{profile:?} key {with_key}: fires again after the hold, {shots:?}");
    }
}

/// Only Roots' point defence has a reload the hold can grow; a point defence that is itself special is left out.
#[test]
fn regular_weapon_delay_grows_the_reload_of_roots_point_defence() {
    for profile in A2_FAMILY {
        for own_special in [None, Some(true)] {
            let mut screen = WeaponDef::new("screen", "pointdefenselaser", WeaponKind::PointDefence);
            screen.base.special = own_special;
            let mut zap = special("zap", A2Effect::Damage, A2Target::Entity, false);
            zap.base.regular_weapon_delay = Some(fixed(2));
            let db = ContentDb::builder().profile(profile).features(profile.features())
                .unit(ship("caster", &["zap", "screen"])).unit(ship("target", &[]))
                .weapon(screen).weapon(zap).build().unwrap();
            let mut sim = setup(db);
            let caster = spawn(&mut sim, "caster", 0, 0);
            let target = spawn(&mut sim, "target", 1, 100);
            sim.step(&[cast(0, caster, 0, Target::Entity(target))]);
            let held = profile == Profile::Fo4 && own_special.is_none();
            assert_eq!(sim.weapons.pd_reload(caster, 1), if held { fixed(60) } else { Fixed::ZERO }, "{profile:?} {own_special:?}");
        }
    }
}

/// A black hole creator or flux wave weapon (#1989): reach 40 at its initial scale, 400 at full size.
fn scaled_special(name: &str, flux: bool, centred: bool) -> WeaponDef {
    use sta_content::stock_special::{ModelScale, StockSpecial};
    let model = ModelScale { initial: Fixed::ONE, max: fixed(10), visual: Fixed::ONE };
    let (radius, start, growth, shrink) = (fixed(400), fixed(40), 50, 10);
    let effect = if flux {
        StockSpecial::FluxWave { radius, start, growth, shrink, disable: 30, model }
    } else {
        StockSpecial::Singularity { radius, start, growth, shrink, centred, model }
    };
    let mut w = special(name, A2Effect::Stock(effect), A2Target::Entity, false);
    w.damage = fixed(100);
    w.energy_cost = Fixed::ZERO;
    w.a2_special.as_mut().unwrap().duration = 70;
    w.base.targets.enemy_planets = Some(true);
    w
}

fn scaled_world() -> Sim {
    let mut world = UnitDef::new("world", "planet");
    world.planet_role = Some(sta_content::PlanetRole::Producer);
    world.hull = fixed(1000);
    setup(ContentDb::builder().profile(Profile::Sta2Classic)
        .unit(ship("hole_caster", &["hole"])).unit(ship("centring_caster", &["centring"]))
        .unit(ship("flux_caster", &["flux"])).unit(ship("target", &[])).unit(world)
        .weapon(scaled_special("hole", false, false))
        .weapon(scaled_special("flux", true, false)).weapon(scaled_special("centring", false, true))
        .build().unwrap())
}

/// #1989: a black hole reaches `Radius` x `initialScale` when it opens, not nothing: a craft 30 from it is hit on
/// the first steps, long before a reach grown from zero (8 a step) would get there.
#[test]
fn a_black_hole_reaches_its_initial_scale_when_it_opens() {
    let mut sim = scaled_world();
    let caster = spawn(&mut sim, "hole_caster", 0, 0);
    let near = spawn(&mut sim, "target", 1, 30);
    let mut events = sim.step(&[cast(0, caster, 0, Target::Entity(near))]).events;
    events.extend(sim.step(&[]).events);
    assert!(events.iter().any(|e| matches!(e, SimEvent::Hit { target, .. } if *target == near)), "{events:?}");
}

/// #1989: where each opens, as the sim lists it for its model. A black hole without `centerEffectOnTarget` and a flux
/// wave open at the shooter; a centring black hole opens on its target, but not on a planet.
#[test]
fn black_holes_open_on_their_target_only_when_centred_and_flux_waves_at_the_shooter() {
    let opened_at = |caster_name: &str, target_name: &str| {
        let mut sim = scaled_world();
        let caster = spawn(&mut sim, caster_name, 0, 0);
        let target = spawn(&mut sim, target_name, 1, 150);
        let caster_at = sim.units.get(caster).unwrap().pos;
        let target_at = sim.units.get(target).unwrap().pos;
        let out = sim.step(&[cast(0, caster, 0, Target::Entity(target))]);
        let rows = &out.view.appearance.scaled_shots;
        assert_eq!(rows.len(), 1, "{caster_name}: {rows:?}");
        assert_eq!(rows[0].ends - rows[0].opened, 70);
        if rows[0].at == caster_at { "shooter" } else if rows[0].at == target_at { "target" } else { "elsewhere" }
    };
    assert_eq!(opened_at("hole_caster", "target"), "shooter");
    assert_eq!(opened_at("flux_caster", "target"), "shooter");
    assert_eq!(opened_at("centring_caster", "target"), "target");
    assert_eq!(opened_at("centring_caster", "world"), "shooter");
}

/// #1769 `special_order_approach` (measured on stock Armada II through the order path): a special
/// ordered at a unit beyond its reach is kept; it replaces the craft's move, the craft closes in
/// and fires once in reach. Without the switch the order is refused and the move goes on.
#[test]
fn a_special_ordered_out_of_reach_is_kept_and_the_craft_closes_in_to_fire() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4, Profile::Native] {
        let db = ContentDb::builder().profile(profile).features(profile.features())
            .unit(ship("caster", &["jammer"])).unit(ship("target", &[]))
            .weapon(special("jammer", A2Effect::SensorJammer, A2Target::Entity, false))
            .build().unwrap();
        let mut sim = setup(db);
        let caster = spawn(&mut sim, "caster", 0, 0);
        let target = spawn(&mut sim, "target", 1, 700);
        let away = Order::Move { units: vec![caster], to: pos(-3000), queue: false, mode: None };
        sim.step(&[Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(away) }]);
        let out = sim.step(&[cast(0, caster, 0, Target::Entity(target))]);
        let kept = profile.features().special_order_approach;
        let rejected = out.events.iter().any(|e| matches!(e, SimEvent::Rejected { .. }));
        assert_eq!(rejected, !kept, "{profile:?}");
        assert_eq!(sim.scripted.a1_special_pending(caster), kept, "{profile:?}");
        let full = fixed(200);
        let mut fired = false;
        for _ in 0..600 {
            sim.step(&[]);
            if sim.specials.energy_of(caster).unwrap_or(full) < full {
                fired = true;
                break;
            }
        }
        assert_eq!(fired, kept, "{profile:?}");
        let x = sim.unit(caster).unwrap().pos.x;
        if kept {
            assert!(!sim.scripted.a1_special_pending(caster), "{profile:?}: the order is done");
            assert!(x >= fixed(500) - fixed(1), "{profile:?}: closed in to fire, at {x:?}");
        } else {
            assert!(x < Fixed::ZERO, "{profile:?}: the move went on, at {x:?}");
        }
    }
}

/// A caster with a jammer, a target and a laboratory, in a match with the text tech tree `tree`.
fn jammer_in_tree(profile: Profile, tree: &str) -> Sim {
    let (tree, warnings) = sta_content::TechTree::parse("fixture.tt", tree);
    assert!(warnings.is_empty(), "{warnings:?}");
    setup(ContentDb::builder().profile(profile).features(profile.features())
        .unit(ship("caster", &["jammer"])).unit(ship("target", &[])).unit(ship("laboratory", &[]))
        .weapon(special("jammer", A2Effect::SensorJammer, A2Target::Entity, false))
        .build().unwrap().with_tech_tree(tree))
}

fn jams(out: &crate::TickOutput, caster: EntityId) -> bool {
    out.events.iter().any(|e| matches!(e, SimEvent::Fired { shooter, .. } if *shooter == caster))
}

/// Armada II family: a mission script's special order does not ask the tech tree, a player's does (read from the
/// executables, static). Native asks for both.
#[test]
fn a_script_orders_a_special_the_tech_tree_does_not_list() {
    let unlisted = "target.odf 0\n";
    let fires = |profile, by| {
        let mut sim = jammer_in_tree(profile, unlisted);
        let caster = spawn(&mut sim, "caster", 0, 0);
        let target = spawn(&mut sim, "target", 1, 100);
        let order = Command { player: by, ..cast(0, caster, 0, Target::Entity(target)) };
        jams(&sim.step(&[order]), caster) || (0..20).any(|_| jams(&sim.step(&[]), caster))
    };
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        assert!(fires(profile, PlayerId::SCRIPT), "{profile:?}: a script");
        assert!(!fires(profile, PlayerId(0)), "{profile:?}: a player");
    }
    assert!(!fires(Profile::Native, PlayerId::SCRIPT), "Native");
}

/// The same for the kinds that work the same way in Armada I. There a script's order asks too.
#[test]
fn a_script_orders_every_kind_of_special_the_tech_tree_does_not_list() {
    use sta_content::{A1SpecialDef, A1SpecialKind as Kind};
    let works = |profile: Profile, kind, by, tree: &str| {
        let mut w = WeaponDef::new("kind", "kind", if kind == Kind::PointDefense { WeaponKind::PointDefence } else { WeaponKind::Projectile });
        w.range = fixed(400);
        w.toggle = kind == Kind::PointDefense;
        w.base.special = Some(true);
        w.initial_shot_delay_modifier = Some(Fixed::ZERO); // ready at once
        w.a1_special = Some(A1SpecialDef { duration_ticks: 8, flight_ticks: 1, radius: fixed(100), limit: 5, ..A1SpecialDef::new(kind) });
        let (tree, warnings) = sta_content::TechTree::parse("fixture.tt", tree);
        assert!(warnings.is_empty(), "{warnings:?}");
        let mut sim = setup(ContentDb::builder().profile(profile).features(profile.features())
            .unit(ship("caster", &["kind"])).unit(ship("target", &[])).weapon(w).build().unwrap().with_tech_tree(tree));
        let caster = spawn(&mut sim, "caster", 0, 0);
        let friend = spawn(&mut sim, "target", 0, 100);
        let target = match kind {
            Kind::Gemini | Kind::EngineeringTeam => Target::Entity(friend),
            Kind::Stasis => Target::Point(pos(100)),
            _ => Target::None,
        };
        let out = sim.step(&[Command { player: by, ..cast(0, caster, 0, target) }]);
        jams(&out, caster) || sim.weapons.pd_is_on(caster, 0)
    };
    let (unlisted, listed) = ("target.odf 0\n", "target.odf 0\nkind.odf 0\n");
    for kind in [
        Kind::Mines, Kind::ChainPulsar, Kind::EngineOverload, Kind::Reflector, Kind::Gemini, Kind::ShieldDisruptor,
        Kind::EngineeringTeam, Kind::PointDefense, Kind::Stasis,
    ] {
        for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            assert!(works(profile, kind, PlayerId(0), listed), "{profile:?} {kind:?}: a player, listed");
            assert!(!works(profile, kind, PlayerId(0), unlisted), "{profile:?} {kind:?}: a player, unlisted");
            assert!(works(profile, kind, PlayerId::SCRIPT, unlisted), "{profile:?} {kind:?}: a script, unlisted");
        }
        assert!(!works(Profile::Sta1Classic, kind, PlayerId::SCRIPT, unlisted), "Armada I {kind:?}: a script, unlisted");
    }
}

/// Armada II family: a player's order asks for the research when it is given, not when the craft arrives: a
/// technology lost on the way does not stop the shot, and refuses the next order (read from the executables, static).
#[test]
fn a_held_special_fires_when_its_technology_is_lost_on_the_way() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let mut sim = jammer_in_tree(profile, "target.odf 0\nlaboratory.odf 0\njammer.odf 1 laboratory.odf\n");
        let caster = spawn(&mut sim, "caster", 0, 0);
        let target = spawn(&mut sim, "target", 1, 700);
        let laboratory = spawn(&mut sim, "laboratory", 0, -300);
        sim.step(&[cast(0, caster, 0, Target::Entity(target))]);
        assert!(sim.scripted.a1_special_pending(caster), "{profile:?}: held");
        assert!(sim.apply_edit(PlayerId::SCRIPT, &Edit::Remove(laboratory)));
        assert!((0..600).any(|_| jams(&sim.step(&[]), caster)), "{profile:?}: fired on arrival");
        let near = spawn(&mut sim, "target", 1, 800);
        let out = sim.step(&[cast(0, caster, 0, Target::Entity(near))]);
        assert!(!jams(&out, caster) && !sim.scripted.a1_special_pending(caster), "{profile:?}: the next order");
    }
}

/// Armada II family: a mission script's special order out of reach closes in and fires like a player's, whoever owns the
/// craft, also with a weapon the tech tree does not list; a script reads "special attack" until the order is spent
/// (the engine's script call gives the same command; read from the executables, static).
#[test]
fn a_scripts_special_ordered_out_of_reach_closes_in_and_fires() {
    let run = |profile, owner: PlayerId, computer: bool| {
        let mut sim = jammer_in_tree(profile, "target.odf 0\n");
        let caster = spawn(&mut sim, "caster", 0, 0);
        let target = spawn(&mut sim, "target", 1, 700);
        if computer {
            sim.ai_seats.push(owner);
        }
        sim.units.get_mut(caster).unwrap().owner = owner;
        let special = |sim: &Sim| sim.a1_order_modes().contains(&(caster, crate::orders::A1OrderMode::SpecialAttack));
        let order = Command { player: PlayerId::SCRIPT, ..cast(0, caster, 0, Target::Entity(target)) };
        assert!(!jams(&sim.step(&[order]), caster), "{profile:?} {owner:?}: out of reach");
        if !special(&sim) {
            return false;
        }
        for _ in 0..600 {
            if jams(&sim.step(&[]), caster) {
                assert!(!special(&sim), "{profile:?} {owner:?}: the order is spent");
                return true;
            }
            assert!(special(&sim), "{profile:?} {owner:?}: closing in");
        }
        false
    };
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        assert!(run(profile, PlayerId(0), false), "{profile:?}: a player's craft");
        assert!(run(profile, PlayerId(0), true), "{profile:?}: a computer player's craft");
    }
    assert!(!run(Profile::Native, PlayerId(0), false), "Native");
}

/// Any later special order of a script ends the one closing in and its course: one without a target, and one at a target
/// the weapon does not take.
#[test]
fn a_scripts_next_special_order_ends_the_course_to_the_old_target() {
    for profile in A2_FAMILY {
        for refused in [false, true] {
            let mut sim = jammer_in_tree(profile, "target.odf 0\n");
            let caster = spawn(&mut sim, "caster", 0, 0);
            let far = spawn(&mut sim, "target", 1, 700);
            let friend = spawn(&mut sim, "target", 0, -100);
            let order = |target| Command { player: PlayerId::SCRIPT, ..cast(0, caster, 0, target) };
            sim.step(&[order(Target::Entity(far))]);
            sim.step(&[]);
            assert!(sim.scripted.a1_special_pending(caster) && sim.units.get(caster).unwrap().target.is_some(), "{profile:?}: closing in");
            let out = sim.step(&[order(if refused { Target::Entity(friend) } else { Target::None })]);
            assert!(!jams(&out, caster), "{profile:?}, refused {refused}: no shot");
            assert!(!sim.scripted.a1_special_pending(caster), "{profile:?}, refused {refused}: dropped");
            assert_eq!(sim.units.get(caster).unwrap().target, None, "{profile:?}, refused {refused}: the course ends");
        }
    }
}

/// A script's order to a computer player's craft that cannot move waits for the target to come into reach.
#[test]
fn a_scripts_special_order_waits_on_a_computer_players_craft_that_cannot_move() {
    for profile in A2_FAMILY {
        let mut sim = jammer_in_tree(profile, "target.odf 0\n");
        let caster = spawn(&mut sim, "caster", 0, 0);
        let target = spawn(&mut sim, "target", 1, 700);
        sim.ai_seats.push(PlayerId(0));
        sim.units.get_mut(caster).unwrap().stats.max_speed = Fixed::ZERO;
        assert!(!sim.units.get(caster).unwrap().mobile());
        sim.step(&[Command { player: PlayerId::SCRIPT, ..cast(0, caster, 0, Target::Entity(target)) }]);
        for _ in 0..20 {
            assert!(!jams(&sim.step(&[]), caster), "{profile:?}: out of reach");
        }
        assert!(sim.scripted.a1_special_pending(caster), "{profile:?}: waits");
        sim.units.get_mut(target).unwrap().pos = pos(100);
        assert!((0..5).any(|_| jams(&sim.step(&[]), caster)), "{profile:?}: fires");
    }
}

/// The same for an unowned craft, with a special aimed at a point: it sees every owner as neutral, which most specials
/// do not take as a target.
#[test]
fn a_scripts_special_order_moves_an_unowned_craft_into_reach_too() {
    for profile in A2_FAMILY {
        let mut drive = special("drive", A2Effect::TranswarpDrive { initial: Fixed::ZERO }, A2Target::Point, false);
        drive.base.switch_to_attack = Some(false);
        let mut sim = setup(ContentDb::builder().profile(profile).features(profile.features())
            .unit(ship("caster", &["drive"])).weapon(drive).build().unwrap());
        let caster = spawn(&mut sim, "caster", 0, 0);
        sim.units.get_mut(caster).unwrap().owner = crate::world::NEUTRAL;
        sim.step(&[Command { player: PlayerId::SCRIPT, ..cast(0, caster, 0, Target::Point(pos(700))) }]);
        assert!(sim.scripted.a1_special_pending(caster), "{profile:?}: held");
        assert!((0..900).any(|_| { sim.step(&[]); sim.unit(caster).unwrap().pos == pos(700) }), "{profile:?}: jumped");
    }
}

/// A script's later special order replaces one still closing in, as a player's does.
#[test]
fn a_scripts_next_special_order_replaces_the_one_closing_in() {
    let mut sim = jammer_in_tree(Profile::Sta2Classic, "target.odf 0\n");
    let caster = spawn(&mut sim, "caster", 0, 0);
    let far = spawn(&mut sim, "target", 1, 700);
    let near = spawn(&mut sim, "target", 1, 100);
    let order = |target| Command { player: PlayerId::SCRIPT, ..cast(0, caster, 0, Target::Entity(target)) };
    sim.step(&[order(far)]);
    assert!(sim.scripted.a1_special_pending(caster));
    assert!(jams(&sim.step(&[order(near)]), caster));
    assert!(!sim.scripted.a1_special_pending(caster), "the first order is gone");
}

/// A special ordered to a whole formation ends its move for every caster: none is handed the old
/// destination as the next leader, so none flies there when the special's target is lost.
#[test]
fn a_special_held_by_a_whole_formation_ends_its_move_for_every_caster() {
    use crate::command::MoveMode;
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let db = ContentDb::builder().profile(profile).features(profile.features())
            .unit(ship("caster", &["jammer"])).unit(ship("target", &[]))
            .weapon(special("jammer", A2Effect::SensorJammer, A2Target::Entity, false))
            .build().unwrap();
        let mut sim = setup(db);
        let casters: Vec<EntityId> = (0..4).map(|i| spawn(&mut sim, "caster", 0, i * 60)).collect();
        let target = spawn(&mut sim, "target", 1, 1500);
        let order = |order| Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(order) };
        sim.step(&[order(Order::Move { units: casters.clone(), to: pos(-6000), queue: false, mode: Some(MoveMode::Formation) })]);
        let group = sim.groups().of_entity(casters[0]).expect("one group");
        assert_eq!(group.members.len(), 4, "{profile:?}");
        assert_ne!(group.leader, casters[3], "{profile:?}: others come after the leader");
        sim.step(&[order(Order::Special { units: casters.clone(), slot: 0, target: Target::Entity(target) })]);
        for &id in &casters {
            assert!(sim.scripted.a1_special_pending(id), "{profile:?}: held");
            assert!(sim.groups().of_entity(id).is_none(), "{profile:?}: out of the group");
        }
        for _ in 0..30 {
            sim.step(&[]);
        }
        assert!(sim.despawn(target, None));
        sim.step(&[]);
        for &id in &casters {
            assert!(!sim.scripted.a1_special_pending(id), "{profile:?}: the order is over");
            assert_eq!(sim.unit(id).unwrap().target, None, "{profile:?}: nowhere to go");
        }
    }
}

/// A held special that comes in reach while it is not ready is spent: the engine triggers the
/// weapon once and its own update drops the shot (read from the executable, static). Here its
/// cooldown runs on arrival: nothing fires, the order ends, and the special does not fire later
/// when the cooldown is over. Before this, STA64 kept the order and fired once ready.
#[test]
fn held_special_unready_on_arrival_is_spent() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let db = ContentDb::builder().profile(profile).features(profile.features())
            .unit(ship("caster", &["jammer"])).unit(ship("target", &[]))
            .weapon(special("jammer", A2Effect::SensorJammer, A2Target::Entity, false))
            .build().unwrap();
        let mut sim = setup(db);
        let caster = spawn(&mut sim, "caster", 0, 0);
        let target = spawn(&mut sim, "target", 1, 700);
        sim.step(&[cast(0, caster, 0, Target::Entity(target))]);
        assert!(sim.scripted.a1_special_pending(caster), "{profile:?}: held");
        // The cooldown is set to run well past the arrival.
        let until = sim.clock + 2000;
        sim.specials.a2.set_cooldown_for_test(caster, 0, until);
        let full = fixed(200);
        let mut steps = 0;
        while sim.scripted.a1_special_pending(caster) && steps < 600 {
            sim.step(&[]);
            steps += 1;
        }
        assert!(!sim.scripted.a1_special_pending(caster), "{profile:?}: the order is spent");
        let x = sim.unit(caster).unwrap().pos.x;
        assert!(x >= fixed(500) - fixed(1), "{profile:?}: spent on arrival, at {x:?}");
        assert_eq!(sim.specials.energy_of(caster).unwrap_or(full), full, "{profile:?}: nothing fired");
        while sim.clock <= until {
            sim.step(&[]);
        }
        for _ in 0..30 {
            sim.step(&[]);
        }
        assert_eq!(sim.specials.energy_of(caster).unwrap_or(full), full, "{profile:?}: not fired once ready");
    }
}

/// A special ordered out of reach replaces the caster's work like any other order, with or without `warpEnable`: a
/// caster that was being recycled is not recycled on the way. Before: the order's own stop ran none of the hooks
/// that end such work, and both went on.
#[test]
fn a_held_special_ends_the_casters_recycling() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        for warp in [false, true] {
            let mut caster = ship("caster", &["jammer"]);
            caster.repair.recycles_in_place = Some(true);
            caster.build.ticks = 3000;
            let mut jammer = special("jammer", A2Effect::SensorJammer, A2Target::Entity, false);
            jammer.base.warp_enable = Some(warp);
            let db = ContentDb::builder().profile(profile).features(profile.features())
                .unit(caster).unit(ship("target", &[]))
                .weapon(jammer)
                .build().unwrap();
            let mut sim = setup(db);
            let caster = spawn(&mut sim, "caster", 0, 0);
            let target = spawn(&mut sim, "target", 1, 700);
            let recycle = Order::Decommission { units: vec![caster], yard: None };
            sim.step(&[Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(recycle) }]);
            assert!(sim.recycles.job_of(caster).is_some(), "{profile:?}: being recycled");
            sim.step(&[cast(0, caster, 0, Target::Entity(target))]);
            assert!(sim.scripted.a1_special_pending(caster), "{profile:?}, warp {warp}: held");
            assert!(sim.recycles.job_of(caster).is_none(), "{profile:?}, warp {warp}: no longer recycled");
        }
    }
}

/// A held special whose trigger itself refuses (weapons switched off) is not spent on arrival:
/// the engine's trigger returns false and the order is retried (read from the executable,
/// static). Unreadiness alone (a running cooldown) spends it.
#[test]
fn a_trigger_refusal_keeps_a_held_special_unready_or_not() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let db = ContentDb::builder().profile(profile).features(profile.features())
            .unit(ship("caster", &["jammer"])).unit(ship("target", &[]))
            .weapon(special("jammer", A2Effect::SensorJammer, A2Target::Entity, false))
            .build().unwrap();
        let mut sim = setup(db);
        let caster = spawn(&mut sim, "caster", 0, 0);
        let db = sim.content.clone().unwrap();
        let until = sim.clock + 2000;
        sim.specials.a2.set_cooldown_for_test(caster, 0, until);
        assert!(sim.a2_special_unready(&db, caster, 0), "{profile:?}: cooling, trigger open");
        // Weapons switched off (the craft's weapons system; index 1 of the switch table).
        sim.set_system_switch(caster, 1, true);
        assert!(!sim.a2_special_unready(&db, caster, 0), "{profile:?}: the trigger refuses, the order stays");
    }
}

const A2_FAMILY: [Profile; 4] = [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];

/// A caster with an aimed special (slot 0), an untargeted one (slot 1) and a craft in reach, none
/// of whose specials turns into an attack afterwards. Both specials hold the craft's regular
/// weapon (mount 2) for 100 seconds.
fn unready_scene(profile: Profile) -> (Sim, EntityId, EntityId) {
    let mut aimed = special("jammer", A2Effect::SensorJammer, A2Target::Entity, false);
    aimed.base.switch_to_attack = Some(false);
    aimed.base.need_target = Some(true);
    aimed.base.regular_weapon_delay = Some(fixed(100));
    let mut own = special("breach", A2Effect::ContainmentBreach, A2Target::Immediate, false);
    own.base.switch_to_attack = Some(false);
    own.base.regular_weapon_delay = Some(fixed(100));
    let gun = WeaponDef::new("gun", "gun", WeaponKind::Beam);
    let db = ContentDb::builder().profile(profile).features(profile.features())
        .unit(ship("caster", &["jammer", "breach", "gun"])).unit(ship("target", &[]))
        .weapon(aimed).weapon(own).weapon(gun)
        .build().unwrap();
    let mut sim = setup(db);
    let caster = spawn(&mut sim, "caster", 0, 0);
    let target = spawn(&mut sim, "target", 1, 100);
    (sim, caster, target)
}

/// Whether the craft's regular weapon is held by a special's `regularWeaponDelay`.
fn regular_weapon_held(sim: &Sim, id: EntityId) -> bool {
    sim.weapons.mount_ready(id, 2).is_some_and(|ready| ready > sim.clock + crate::combat::boarding::ticks(fixed(50)))
}

fn rejected(out: &crate::TickOutput) -> bool {
    out.events.iter().any(|e| matches!(e, SimEvent::Rejected { .. }))
}

/// buttonSlot: a targeted special ordered in reach while it recharges or lacks energy is taken:
/// it replaces the craft's move, is spent without a shot, and does not fire later (read from the
/// executables, static). A computer player's is refused and its craft flies on. Native too.
#[test]
fn a_targeted_special_ordered_unready_in_reach_is_spent() {
    for profile in A2_FAMILY.into_iter().chain([Profile::Native]) {
        for (short, computer) in [(false, false), (true, false), (false, true)] {
            let (mut sim, caster, target) = unready_scene(profile);
            let label = format!("{profile:?} short {short} computer {computer}");
            if computer {
                sim.ai_seats.push(PlayerId(0));
            }
            let taken = profile.is_armada2() && !computer;
            let away = Order::Move { units: vec![caster], to: pos(3000), queue: false, mode: None };
            sim.step(&[Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(away) }]);
            let db = sim.content.clone().unwrap();
            if short {
                sim.specials.set_energy(&sim.units, &db, caster, fixed(1));
            } else {
                let until = sim.clock + 20;
                sim.specials.a2.set_cooldown_for_test(caster, 0, until);
            }
            let out = sim.step(&[cast(0, caster, 0, Target::Entity(target))]);
            assert_eq!(rejected(&out), !taken, "{label}");
            assert!(!sim.scripted.a1_special_pending(caster), "{label}: nothing waits");
            assert_eq!(sim.unit(caster).unwrap().target.is_none(), taken, "{label}: the move was replaced");
            assert_eq!(regular_weapon_held(&sim, caster), taken, "{label}: regularWeaponDelay");
            sim.specials.set_energy(&sim.units, &db, caster, fixed(200));
            for _ in 0..40 {
                sim.step(&[]);
            }
            assert_eq!(sim.specials.energy_of(caster), Some(fixed(200)), "{label}: it does not fire later");
        }
    }
}

/// buttonSlot: ordered out of reach while it recharges, the craft closes in and fires when the
/// recharge ends on the way.
#[test]
fn a_special_ordered_while_recharging_out_of_reach_fires_when_ready_on_arrival() {
    for profile in A2_FAMILY {
        let (mut sim, caster, target) = unready_scene(profile);
        sim.units.get_mut(target).unwrap().pos.x = fixed(700);
        let until = sim.clock + 5;
        sim.specials.a2.set_cooldown_for_test(caster, 0, until);
        assert!(!rejected(&sim.step(&[cast(0, caster, 0, Target::Entity(target))])), "{profile:?}");
        assert!(sim.scripted.a1_special_pending(caster), "{profile:?}: held");
        let fired = (0..600).any(|_| {
            sim.step(&[]);
            sim.specials.energy_of(caster).is_some_and(|e| e < fixed(200))
        });
        assert!(fired, "{profile:?}");
    }
}

/// buttonSlot: with its weapons off the craft keeps the order, through a save, and fires when
/// they are back; a stop, a new order and the target's loss end it.
#[test]
fn a_special_ordered_with_the_weapons_off_waits_until_they_are_back() {
    for profile in A2_FAMILY {
        for end in ["none", "stop", "move", "loss"] {
            let (mut sim, caster, target) = unready_scene(profile);
            sim.set_system_switch(caster, 1, true);
            sim.step(&[]);
            assert!(!rejected(&sim.step(&[cast(0, caster, 0, Target::Entity(target))])), "{profile:?}");
            for _ in 0..20 {
                sim.step(&[]);
            }
            assert!(sim.scripted.a1_special_pending(caster), "{profile:?} {end}: waits");
            let mut back = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
            assert!(back.scripted.a1_special_pending(caster), "{profile:?} {end}: saved");
            let order = match end {
                "stop" => vec![Order::Stop { units: vec![caster] }],
                "move" => vec![Order::Move { units: vec![caster], to: pos(50), queue: false, mode: None }],
                _ => vec![],
            };
            let commands: Vec<_> = order.into_iter()
                .map(|o| Command { player: PlayerId(0), seq: 1, kind: CommandKind::Order(o) }).collect();
            for sim in [&mut sim, &mut back] {
                if end == "loss" {
                    sim.units.get_mut(target).unwrap().hull[0] = Fixed::ZERO;
                }
                sim.step(&commands);
                sim.step(&[]);
                assert_eq!(sim.scripted.a1_special_pending(caster), end == "none", "{profile:?} {end}");
                sim.set_system_switch(caster, 1, false);
                for _ in 0..20 {
                    sim.step(&[]);
                }
                let fired = sim.specials.energy_of(caster).is_some_and(|e| e < fixed(200));
                assert_eq!(fired, end == "none", "{profile:?} {end}");
            }
            assert_eq!(sim.digest(), back.digest(), "{profile:?} {end}");
        }
    }
}

/// buttonSlot: a special without a target is tried once. Unready, it is taken but fires nothing,
/// then or later; the craft keeps its move; the trigger's `regularWeaponDelay` applies unless the
/// weapons are off. A mission script's order is the same press.
#[test]
fn an_untargeted_special_ordered_unready_is_tried_once() {
    for (profile, by) in A2_FAMILY.into_iter().flat_map(|p| [(p, PlayerId(0)), (p, PlayerId::SCRIPT)]) {
        for state in ["cooling", "short", "off"] {
            let (mut sim, caster, _) = unready_scene(profile);
            let label = format!("{profile:?} {by:?} {state}");
            let away = Order::Move { units: vec![caster], to: pos(3000), queue: false, mode: None };
            sim.step(&[Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(away) }]);
            let db = sim.content.clone().unwrap();
            match state {
                "cooling" => { let until = sim.clock + 20; sim.specials.a2.set_cooldown_for_test(caster, 1, until); }
                "short" => { sim.specials.set_energy(&sim.units, &db, caster, fixed(1)); }
                _ => { sim.set_system_switch(caster, 1, true); sim.step(&[]); }
            }
            assert!(!rejected(&sim.step(&[cast(by.0, caster, 1, Target::None)])), "{label}");
            assert!(!sim.scripted.a1_special_pending(caster), "{label}: nothing waits");
            assert!(sim.unit(caster).unwrap().target.is_some(), "{label}: the move goes on");
            assert_eq!(regular_weapon_held(&sim, caster), state != "off", "{label}: regularWeaponDelay");
            sim.set_system_switch(caster, 1, false);
            sim.specials.set_energy(&sim.units, &db, caster, fixed(200));
            for _ in 0..40 {
                sim.step(&[]);
            }
            assert_eq!(sim.specials.energy_of(caster), Some(fixed(200)), "{label}: it does not fire later");
        }
    }
}

/// buttonSlot: a held special at a unit in reach decloaks its craft and then fires.
#[test]
fn a_special_ordered_under_a_cloak_decloaks_the_craft_to_fire() {
    for profile in A2_FAMILY {
        let mut aimed = special("jammer", A2Effect::SensorJammer, A2Target::Entity, false);
        aimed.base.switch_to_attack = Some(false);
        aimed.base.need_target = Some(true);
        let mut cloak = WeaponDef::new("veil", "cloakingdevice", WeaponKind::Beam);
        cloak.base.special = Some(true);
        let db = ContentDb::builder().profile(profile).features(profile.features())
            .unit(ship("caster", &["jammer", "veil"])).unit(ship("target", &[]))
            .weapon(aimed).weapon(cloak)
            .build().unwrap();
        let mut sim = setup(db);
        let caster = spawn(&mut sim, "caster", 0, 0);
        let target = spawn(&mut sim, "target", 1, 100);
        sim.step(&[Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(Order::Cloak { units: vec![caster], on: true }) }]);
        for _ in 0..200 {
            sim.step(&[]);
        }
        assert_eq!(sim.specials.cloak_state(caster), Some(crate::specials::CloakState::Cloaked), "{profile:?}");
        let db = sim.content.clone().unwrap();
        sim.specials.set_energy(&sim.units, &db, caster, fixed(200));
        assert!(!rejected(&sim.step(&[cast(0, caster, 0, Target::Entity(target))])), "{profile:?}");
        for _ in 0..200 {
            sim.step(&[]);
        }
        assert_eq!(sim.specials.cloak_state(caster), None, "{profile:?}: decloaked");
        assert!(!sim.scripted.a1_special_pending(caster), "{profile:?}: done");
        assert!(sim.specials.energy_of(caster) < Some(fixed(200)), "{profile:?}: fired");
    }
}

/// The aimed specials Armada II shares with Armada I.
const SHARED_AIMED: [sta_content::A1SpecialKind; 3] =
    [sta_content::A1SpecialKind::EngineeringTeam, sta_content::A1SpecialKind::Gemini, sta_content::A1SpecialKind::Stasis];

/// [`unready_scene`] with an aimed special of `kind` in slot 0 and an own craft with a cloak at `x`, ready to order: the
/// first waits have run out. Also what the special is aimed at.
fn shared_scene(profile: Profile, kind: sta_content::A1SpecialKind, x: i32) -> (Sim, EntityId, EntityId, Target) {
    shared_scene_with(profile, kind, x, 0, "")
}

/// [`shared_scene`] with ships of class `radius` and, unless it is empty, a tech `tree`; it may name the class `laboratory`.
fn shared_scene_with(profile: Profile, kind: sta_content::A1SpecialKind, x: i32, radius: i32, tree: &str) -> (Sim, EntityId, EntityId, Target) {
    let mut aimed = WeaponDef::new("helper", "launcher", WeaponKind::Projectile);
    aimed.initial_shot_delay_modifier = Some(Fixed::ZERO);
    aimed.base.special = Some(true);
    aimed.base.switch_to_attack = Some(false);
    aimed.base.need_target = Some(true);
    aimed.base.regular_weapon_delay = Some(fixed(100));
    aimed.range = fixed(200);
    aimed.energy_cost = fixed(30);
    aimed.a1_special = Some(sta_content::A1SpecialDef {
        duration_ticks: 8, flight_ticks: 1, radius: fixed(100), limit: 5, ..sta_content::A1SpecialDef::new(kind)
    });
    let breach = special("breach", A2Effect::ContainmentBreach, A2Target::Immediate, false);
    let gun = WeaponDef::new("gun", "gun", WeaponKind::Beam);
    let mut cloak = WeaponDef::new("veil", "cloakingdevice", WeaponKind::Beam);
    cloak.base.special = Some(true);
    let sized = |name: &str, mounts: &[&str]| {
        let mut u = ship(name, mounts);
        u.radius = fixed(radius);
        u
    };
    let mut db = ContentDb::builder().profile(profile).features(profile.features())
        .unit(sized("caster", &["helper", "breach", "gun"])).unit(sized("target", &["veil"])).unit(ship("laboratory", &[]))
        .weapon(aimed).weapon(breach).weapon(gun).weapon(cloak)
        .build().unwrap();
    if !tree.is_empty() {
        let (tree, warnings) = sta_content::TechTree::parse("fixture.tt", tree);
        assert!(warnings.is_empty(), "{warnings:?}");
        db = db.with_tech_tree(tree);
    }
    let mut sim = setup(db);
    let caster = spawn(&mut sim, "caster", 0, 0);
    let target = spawn(&mut sim, "target", 0, x);
    for _ in 0..3 {
        sim.step(&[]);
    }
    let at = if kind == sta_content::A1SpecialKind::Stasis { Target::Point(pos(x)) } else { Target::Entity(target) };
    (sim, caster, target, at)
}

/// Whether `caster` fired its special in slot 0 of [`shared_scene`].
fn helped(sim: &Sim, out: &crate::TickOutput, caster: EntityId) -> bool {
    let helper = sim.content().unwrap().key("helper").unwrap();
    out.events.iter().any(|e| matches!(e, SimEvent::Fired { shooter, weapon, .. } if *shooter == caster && *weapon == helper))
}

fn helps_within(sim: &mut Sim, caster: EntityId, ticks: u32) -> bool {
    (0..ticks).any(|_| {
        let out = sim.step(&[]);
        helped(sim, &out, caster)
    })
}

/// An aimed special shared with Armada I ordered in reach while it recharges or lacks energy is taken as the family's own
/// are: it replaces the craft's move, is spent without a shot, and does not fire later (read from the executables,
/// static). A computer player's is refused and its craft flies on; so is any in Native and Armada I.
#[test]
fn a_shared_special_ordered_unready_in_reach_is_spent() {
    for profile in Profile::ALL {
        for kind in SHARED_AIMED {
            for (short, computer) in [(false, false), (true, false), (false, true)] {
                let (mut sim, caster, _, at) = shared_scene(profile, kind, 100);
                let label = format!("{profile:?} {kind:?} short {short} computer {computer}");
                if computer {
                    sim.ai_seats.push(PlayerId(0));
                }
                let taken = profile.is_armada2() && !computer;
                let away = Order::Move { units: vec![caster], to: pos(3000), queue: false, mode: None };
                sim.step(&[Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(away) }]);
                let db = sim.content.clone().unwrap();
                if short {
                    sim.specials.set_energy(&sim.units, &db, caster, fixed(1));
                } else {
                    let until = sim.clock + 20;
                    sim.specials.a1.seed_wait(caster, 0, until);
                }
                let out = sim.step(&[cast(0, caster, 0, at)]);
                assert_eq!(rejected(&out), !taken, "{label}");
                assert!(!helped(&sim, &out, caster), "{label}: no shot");
                assert!(!sim.scripted.a1_special_pending(caster), "{label}: nothing waits");
                assert_eq!(sim.unit(caster).unwrap().target.is_none(), taken, "{label}: the move was replaced");
                assert_eq!(regular_weapon_held(&sim, caster), taken, "{label}: regularWeaponDelay");
                sim.specials.set_energy(&sim.units, &db, caster, fixed(200));
                assert!(!helps_within(&mut sim, caster, 40), "{label}: it does not fire later");
            }
        }
    }
}

/// Ordered out of reach the craft closes in, ready or not, and fires on arrival if the weapon can by then; one still
/// recharging or short of energy in reach spends the order without a shot.
#[test]
fn a_shared_special_ordered_out_of_reach_closes_in() {
    for profile in A2_FAMILY {
        for kind in SHARED_AIMED {
            for (state, fires) in [("ready", true), ("cooling", true), ("cooling long", false), ("short", false), ("refilled", true)] {
                let (mut sim, caster, _, at) = shared_scene(profile, kind, 700);
                let label = format!("{profile:?} {kind:?} {state}");
                let db = sim.content.clone().unwrap();
                match state {
                    "cooling" => { let until = sim.clock + 5; sim.specials.a1.seed_wait(caster, 0, until); }
                    "cooling long" => { let until = sim.clock + 2000; sim.specials.a1.seed_wait(caster, 0, until); }
                    "short" | "refilled" => { sim.specials.set_energy(&sim.units, &db, caster, fixed(1)); }
                    _ => {}
                }
                assert!(!rejected(&sim.step(&[cast(0, caster, 0, at)])), "{label}");
                assert!(sim.scripted.a1_special_pending(caster), "{label}: held");
                if state == "refilled" {
                    sim.specials.set_energy(&sim.units, &db, caster, fixed(200));
                }
                assert_eq!(helps_within(&mut sim, caster, 600), fires, "{label}");
                assert!(!sim.scripted.a1_special_pending(caster), "{label}: over");
                assert!(sim.unit(caster).unwrap().pos.x > fixed(400), "{label}: it closed in");
            }
        }
    }
}

/// A shared special at a unit reaches as far as the family's own: both class radii count, and so does the height. The shot
/// and the held order ask the same reach, so a ready one never hangs in it.
#[test]
fn a_shared_specials_shot_and_order_ask_the_same_reach() {
    for profile in A2_FAMILY {
        for kind in [sta_content::A1SpecialKind::EngineeringTeam, sta_content::A1SpecialKind::Gemini] {
            let label = format!("{profile:?} {kind:?}");
            // Beyond the range alone, within it and the radii: fired at once.
            let (mut sim, caster, _, at) = shared_scene_with(profile, kind, 250, 40, "");
            let out = sim.step(&[cast(0, caster, 0, at)]);
            assert!(helped(&sim, &out, caster), "{label}: the radii count");
            assert!(!sim.scripted.a1_special_pending(caster), "{label}: nothing waits");
            // Within the range on the map plane, beyond it in height: closes in first.
            let (mut sim, caster, target, at) = shared_scene(profile, kind, 150);
            sim.units.get_mut(target).unwrap().pos.y = fixed(180);
            let out = sim.step(&[cast(0, caster, 0, at)]);
            assert!(!helped(&sim, &out, caster) && sim.scripted.a1_special_pending(caster), "{label}: the height counts");
            assert!(helps_within(&mut sim, caster, 600), "{label}: closed in");
            assert!(!sim.scripted.a1_special_pending(caster), "{label}: over");
        }
    }
}

/// The research is asked when the order is given: lost on the way, the shot still leaves, and the next order is refused.
#[test]
fn a_held_shared_special_fires_when_its_technology_is_lost_on_the_way() {
    for profile in A2_FAMILY {
        for kind in SHARED_AIMED {
            let label = format!("{profile:?} {kind:?}");
            let tree = "target.odf 0\nlaboratory.odf 0\nhelper.odf 1 laboratory.odf\n";
            let (mut sim, caster, _, at) = shared_scene_with(profile, kind, 700, 0, tree);
            let laboratory = spawn(&mut sim, "laboratory", 0, -300);
            sim.step(&[cast(0, caster, 0, at)]);
            assert!(sim.scripted.a1_special_pending(caster), "{label}: held");
            assert!(sim.apply_edit(PlayerId::SCRIPT, &Edit::Remove(laboratory)));
            assert!(helps_within(&mut sim, caster, 600), "{label}: fired on arrival");
            assert!(rejected(&sim.step(&[cast(0, caster, 0, at)])), "{label}: the next order");
        }
    }
}

/// With its weapons off the craft keeps the order, through a save, and fires when they are back; a stop, a move and the
/// target's loss end it. A second order takes the place of the first: one shot, at the second target.
#[test]
fn a_waiting_shared_special_is_saved_and_ends_with_the_next_order() {
    for profile in A2_FAMILY {
        for kind in SHARED_AIMED {
            for end in ["none", "stop", "move", "loss", "again"] {
                if end == "loss" && kind == sta_content::A1SpecialKind::Stasis {
                    continue; // aimed at a place
                }
                let (mut sim, caster, target, at) = shared_scene(profile, kind, 100);
                let label = format!("{profile:?} {kind:?} {end}");
                let other = spawn(&mut sim, "target", 0, -100);
                sim.set_system_switch(caster, 1, true);
                sim.step(&[]);
                assert!(!rejected(&sim.step(&[cast(0, caster, 0, at)])), "{label}");
                for _ in 0..20 {
                    sim.step(&[]);
                }
                assert!(sim.scripted.a1_special_pending(caster), "{label}: waits");
                let mut back = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
                assert!(back.scripted.a1_special_pending(caster), "{label}: saved");
                let second = if matches!(at, Target::Point(_)) { Target::Point(pos(-100)) } else { Target::Entity(other) };
                let order = |o| Command { player: PlayerId(0), seq: 1, kind: CommandKind::Order(o) };
                let commands = match end {
                    "stop" => vec![order(Order::Stop { units: vec![caster] })],
                    "move" => vec![order(Order::Move { units: vec![caster], to: pos(50), queue: false, mode: None })],
                    "again" => vec![cast(0, caster, 0, second)],
                    _ => vec![],
                };
                let stays = matches!(end, "none" | "again");
                for sim in [&mut sim, &mut back] {
                    if end == "loss" {
                        sim.units.get_mut(target).unwrap().hull[0] = Fixed::ZERO;
                    }
                    sim.step(&commands);
                    sim.step(&[]);
                    assert_eq!(sim.scripted.a1_special_pending(caster), stays, "{label}");
                    sim.set_system_switch(caster, 1, false);
                    let mut aims = Vec::new();
                    for _ in 0..40 {
                        let out = sim.step(&[]);
                        aims.extend(out.events.iter().filter_map(|e| match e {
                            SimEvent::Fired { shooter, target, .. } if *shooter == caster => Some(*target),
                            _ => None,
                        }));
                    }
                    let expected = match end { "none" => vec![at], "again" => vec![second], _ => vec![] };
                    assert_eq!(aims, expected, "{label}");
                }
                assert_eq!(sim.digest(), back.digest(), "{label}");
            }
        }
    }
}

/// A craft closing in goes on when its target, an own craft, cloaks, and gives up when the target is no longer one it may
/// help.
#[test]
fn a_shared_special_closing_in_follows_a_cloaking_friend_and_drops_a_lost_one() {
    for profile in A2_FAMILY {
        for kind in [sta_content::A1SpecialKind::EngineeringTeam, sta_content::A1SpecialKind::Gemini] {
            let label = format!("{profile:?} {kind:?}");
            let (mut sim, caster, target, at) = shared_scene(profile, kind, 700);
            let veil = Order::Cloak { units: vec![target], on: true };
            sim.step(&[cast(0, caster, 0, at), Command { player: PlayerId(0), seq: 1, kind: CommandKind::Order(veil) }]);
            assert!(helps_within(&mut sim, caster, 600), "{label}: a cloaked friend");
            assert!(sim.specials.cloak_state(target).is_some(), "{label}: it had cloaked");

            let (mut sim, caster, target, at) = shared_scene(profile, kind, 700);
            sim.step(&[cast(0, caster, 0, at)]);
            assert!(sim.scripted.a1_special_pending(caster), "{label}: held");
            sim.units.get_mut(target).unwrap().owner = PlayerId(1);
            sim.step(&[]);
            assert!(!sim.scripted.a1_special_pending(caster), "{label}: an enemy now");
            assert!(!helps_within(&mut sim, caster, 300), "{label}");
        }
    }
}

/// A ready one fired in reach replaces the craft's orders as the family's own do (`needTarget` without `switchToAttack`: a
/// stop). Native and Armada I leave the move alone. `regularWeaponDelay` holds the regular weapons in every game.
#[test]
fn a_fired_shared_special_takes_the_follow_up_of_its_keys() {
    for profile in Profile::ALL {
        for kind in SHARED_AIMED {
            let (mut sim, caster, _, at) = shared_scene(profile, kind, 100);
            let away = Order::Move { units: vec![caster], to: pos(3000), queue: false, mode: None };
            sim.step(&[Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(away) }]);
            let out = sim.step(&[cast(0, caster, 0, at)]);
            assert!(helped(&sim, &out, caster), "{profile:?} {kind:?}: fired");
            assert_eq!(sim.unit(caster).unwrap().target.is_none(), profile.is_armada2(), "{profile:?} {kind:?}");
            assert!(regular_weapon_held(&sim, caster), "{profile:?} {kind:?}: regularWeaponDelay");
        }
    }
}

/// The pick takes a target out of reach where the craft closes in on it.
#[test]
fn a_shared_special_may_be_aimed_out_of_reach_in_the_armada_two_family() {
    for profile in Profile::ALL {
        for kind in SHARED_AIMED {
            for (x, near) in [(100, true), (700, false)] {
                let (sim, caster, _, at) = shared_scene(profile, kind, x);
                let taken = crate::specials::a1_special_target_ok(&sim.view(), sim.content().unwrap(), caster, 0, at);
                assert_eq!(taken, near || profile.is_armada2(), "{profile:?} {kind:?} at {x}");
            }
        }
    }
}

/// #1769: a held special closes in until the target is in reach in 3D (here above the caster's
/// plane) and then fires; a snapshot taken while it closes in plays on to the same digest.
#[test]
fn a_held_special_closes_in_three_dimensions_and_survives_a_save() {
    let profile = Profile::Sta2Classic;
    let db = ContentDb::builder().profile(profile).features(profile.features())
        .unit(ship("caster", &["jammer"])).unit(ship("target", &[]))
        .weapon(special("jammer", A2Effect::SensorJammer, A2Target::Entity, false))
        .build().unwrap();
    let mut sim = setup(db);
    let caster = spawn(&mut sim, "caster", 0, 0);
    let target = spawn(&mut sim, "target", 1, 700);
    sim.units.get_mut(target).unwrap().pos.y = fixed(150);
    sim.step(&[cast(0, caster, 0, Target::Entity(target))]);
    for _ in 0..10 {
        sim.step(&[]);
    }
    assert!(sim.scripted.a1_special_pending(caster), "still closing in");
    let mut back = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
    assert!(back.scripted.a1_special_pending(caster), "the held order is saved");
    let full = fixed(200);
    let mut fired = false;
    for _ in 0..600 {
        let (a, b) = (sim.step(&[]), back.step(&[]));
        assert_eq!(a.view.digest, b.view.digest);
        if sim.specials.energy_of(caster).unwrap_or(full) < full {
            fired = true;
            break;
        }
    }
    assert!(fired, "fired once in reach in 3D");
    assert!(!sim.scripted.a1_special_pending(caster) && !back.scripted.a1_special_pending(caster));
}

/// #2028 R3 part 2: a storm's phase and the seconds left of its hold, as mission scripts read
/// them (Opening 3, Open 2, Closing 1), and a write of the seconds left while it holds: the hold
/// is that long from now and the storm then shrinks as before. Invented values.
#[test]
fn a_script_reads_and_extends_an_ion_storms_hold() {
    use sta_content::stock_special::{FieldKind, Hazard, StockSpecial, StormGrowth};
    let mut project = special("launch_storm", A2Effect::Stock(StockSpecial::Field {
        kind: FieldKind::IonStorm, growth: 0, shrink: 0, scale: Fixed::ONE,
    }), A2Target::Point, false);
    project.stock_object = Some("storm_fixture".into());
    let mut field = UnitDef::new("storm_fixture", "ionstorm_obj");
    field.special_hazard = Some(Hazard { radius: fixed(75), damage: fixed(60), lifetime: 6, storm: Some(StormGrowth::new(Some(3.5), Some(0.5))) });
    let db = ContentDb::builder().profile(Profile::Fo4)
        .unit(ship("caster", &["launch_storm"])).unit(field)
        .weapon(project).build().unwrap();
    let mut sim = setup(db);
    let caster = spawn(&mut sim, "caster", 0, 0);
    let storm = sim.content().unwrap().key("storm_fixture").unwrap();
    sim.step(&[cast(0, caster, 0, Target::Point(pos(100)))]);
    let id = (0..10).find_map(|_| sim.step(&[]).view.units.iter().find(|u| u.def == storm).map(|u| u.id)).unwrap();
    let row = |sim: &Sim| sim.view().mission_objects.field(id).copied();
    let secs = |steps: i32| Fixed::from_int(steps) / Fixed::from_int(30);
    let first = row(&sim).unwrap();
    assert_eq!((first.kind, first.state, first.time_left), (crate::mission_objects::FieldKind::IonStorm, 3, secs(6)), "growing: the whole hold is left");
    while row(&sim).unwrap().state == 3 {
        sim.step(&[]);
    }
    let open = row(&sim).unwrap();
    assert_eq!(open.state, 2);
    assert!(open.time_left < secs(6));
    sim.step(&[]);
    assert_eq!(row(&sim).unwrap().time_left, open.time_left - secs(1), "the hold runs down one step a step");
    let script = |e| Command { player: PlayerId::SCRIPT, seq: 1, kind: CommandKind::Edit(e) };
    sim.step(&[script(Edit::FieldTimeLeft(id, Fixed::ONE))]);
    assert_eq!(row(&sim).unwrap().time_left, secs(29), "a second from the write, one step of it gone");
    let mut loaded = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
    let mut holding = 0;
    while row(&sim).is_some_and(|r| r.state == 2) {
        assert_eq!(sim.step(&[]).view.digest, loaded.step(&[]).view.digest);
        holding += 1;
    }
    assert_eq!(holding, 30, "it holds the written second out");
    assert_eq!(row(&sim).map(|r| (r.state, r.time_left)), Some((1, Fixed::ZERO)), "then shrinks");
    assert!(!sim.apply_edit(PlayerId::SCRIPT, &Edit::FieldTimeLeft(id, Fixed::ONE)), "a shrinking storm no longer reads it");
    assert!(!sim.apply_edit(PlayerId::SCRIPT, &Edit::FieldTimeLeft(caster, Fixed::ONE)), "no field");
}

/// #2028 R3 part 2: a utritium ball's life left as scripts read it, and a write of it: at or
/// below zero the ball goes at the next step. Invented values.
#[test]
fn a_script_reads_and_ends_a_utritium_balls_life() {
    use sta_content::stock_special::{FieldKind, Hazard, StockSpecial};
    let mut project = special("launch_ball", A2Effect::Stock(StockSpecial::Field {
        kind: FieldKind::Ultritium, growth: 0, shrink: 0, scale: Fixed::ONE,
    }), A2Target::Point, false);
    project.stock_object = Some("ball_fixture".into());
    let mut field = UnitDef::new("ball_fixture", "u_ball_obj");
    field.special_hazard = Some(Hazard { radius: fixed(75), damage: fixed(1), lifetime: 300, storm: None });
    let db = ContentDb::builder().profile(Profile::Fo4)
        .unit(ship("caster", &["launch_ball"])).unit(field)
        .weapon(project).build().unwrap();
    let mut sim = setup(db);
    let caster = spawn(&mut sim, "caster", 0, 0);
    let ball = sim.content().unwrap().key("ball_fixture").unwrap();
    sim.step(&[cast(0, caster, 0, Target::Point(pos(100)))]);
    let id = (0..10).find_map(|_| sim.step(&[]).view.units.iter().find(|u| u.def == ball).map(|u| u.id)).unwrap();
    let left = |sim: &Sim| sim.view().mission_objects.field(id).map(|r| (r.kind, r.time_left));
    let (kind, before) = left(&sim).unwrap();
    assert_eq!(kind, crate::mission_objects::FieldKind::UtritiumBall);
    assert!(before > Fixed::from_int(9) && before <= Fixed::from_int(10), "{before:?}");
    sim.step(&[]);
    assert_eq!(left(&sim).unwrap().1, before - Fixed::ONE / Fixed::from_int(30));
    assert!(sim.apply_edit(PlayerId::SCRIPT, &Edit::FieldTimeLeft(id, Fixed::from_int(2))));
    assert_eq!(left(&sim).unwrap().1, Fixed::from_int(2));
    assert!(sim.apply_edit(PlayerId::SCRIPT, &Edit::FieldTimeLeft(id, -Fixed::ONE)));
    for _ in 0..2 {
        sim.step(&[]);
    }
    assert!(sim.unit(id).is_none_or(|u| u.flags.contains(crate::view::UnitFlags::DYING)), "gone at the next step");
}

/// #2028 S1: a utritium ball's owner as scripts read it is the ship whose weapon made it, and none
/// once that ship is gone. Invented values.
#[test]
fn a_utritium_balls_owner_is_the_ship_that_made_it() {
    use sta_content::stock_special::{FieldKind, Hazard, StockSpecial};
    let mut project = special("launch_ball", A2Effect::Stock(StockSpecial::Field {
        kind: FieldKind::Ultritium, growth: 0, shrink: 0, scale: Fixed::ONE,
    }), A2Target::Point, false);
    project.stock_object = Some("ball_fixture".into());
    let mut field = UnitDef::new("ball_fixture", "u_ball_obj");
    field.special_hazard = Some(Hazard { radius: fixed(75), damage: fixed(1), lifetime: 300, storm: None });
    let db = ContentDb::builder().profile(Profile::Fo4)
        .unit(ship("caster", &["launch_ball"])).unit(field)
        .weapon(project).build().unwrap();
    let mut sim = setup(db);
    let caster = spawn(&mut sim, "caster", 0, 0);
    let ball = sim.content().unwrap().key("ball_fixture").unwrap();
    sim.step(&[cast(0, caster, 0, Target::Point(pos(100)))]);
    let id = (0..10).find_map(|_| sim.step(&[]).view.units.iter().find(|u| u.def == ball).map(|u| u.id)).unwrap();
    let owner = |sim: &Sim| sim.view().mission_objects.field(id).map(|r| r.owner);
    assert_eq!(owner(&sim), Some(Some(caster)));
    assert!(sim.apply_edit(PlayerId::SCRIPT, &Edit::Remove(caster)));
    sim.step(&[]);
    assert_eq!(owner(&sim), Some(None), "the ship is gone; the ball stays");
}

/// A scout with a stock cloak of 30 ticks and a spy special (`cloakEnable` as given), and a target
/// (invented values), under `profile`.
fn cloak_and_spy(profile: Profile, cloak_enable: Option<bool>) -> (Sim, Arc<ContentDb>, EntityId, EntityId) {
    use sta_content::stock_special::StockSpecial;
    let mut spy = special("spy", A2Effect::Stock(StockSpecial::RomulanSpy), A2Target::Entity, false);
    spy.base.cloak_enable = cloak_enable;
    let mut cloak = WeaponDef::new("cloak", "cloakingdevice", WeaponKind::Beam);
    cloak.disable_weapons = true;
    cloak.effect_ticks = 30;
    let db = Arc::new(ContentDb::builder().profile(profile)
        .unit(ship("scout", &["cloak", "spy"])).unit(ship("target", &[])).weapon(cloak).weapon(spy).build().unwrap());
    let mut sim = setup((*db).clone());
    let scout = spawn(&mut sim, "scout", 0, 0);
    let target = spawn(&mut sim, "target", 1, 70);
    (sim, db, scout, target)
}

/// Armada II family (read from the executable, static): a human-ordered special passes the
/// cloak's weapon hold while the cloak engages or disengages; from a full cloak only a
/// `cloakEnable` one does.
#[test]
fn a_special_may_be_ordered_while_the_cloak_engages_and_only_a_cloak_enabled_one_from_a_full_cloak() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::Fo4] {
        for cloak_enable in [None, Some(true)] {
            let (mut sim, db, scout, _) = cloak_and_spy(profile, cloak_enable);
            let cloak = Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(Order::Cloak { units: vec![scout], on: true }) };
            sim.step(&[cloak]);
            let view = sim.view();
            // Roots' cloak holds the weapons only once it is full.
            assert_eq!(view.unit(scout).unwrap().flags.contains(crate::view::UnitFlags::WEAPONS_OFF), profile != Profile::Fo4, "{profile:?}: the hold");
            assert!(super::a2_special_ready(&view, &db, scout, 1), "{profile:?} {cloak_enable:?}: while engaging");
            for _ in 0..31 { sim.step(&[]); }
            let view = sim.view();
            let flags = view.unit(scout).unwrap().flags;
            assert!(flags.contains(crate::view::UnitFlags::CLOAKED) && flags.contains(crate::view::UnitFlags::WEAPONS_OFF), "{profile:?}: the full cloak's hold");
            assert_eq!(super::a2_special_ready(&view, &db, scout, 1), cloak_enable == Some(true), "{profile:?} {cloak_enable:?}: fully cloaked");
        }
    }
}

/// The computer player's own special choice goes through the craft's ability to fire, which in
/// every cloak state lets only `cloakEnable` weapons through (read from the executable and the
/// hook patch lists, static).
#[test]
fn the_computer_choice_takes_only_cloak_enabled_specials_in_every_cloak_state() {
    for (profile, cloak_enable) in [(Profile::Sta2Classic, None), (Profile::Sta2Classic, Some(true)), (Profile::Fo4, None), (Profile::Fo4, Some(true))] {
        let (mut sim, db, scout, _) = cloak_and_spy(profile, cloak_enable);
        let def = db.unit(db.key("scout").unwrap()).unwrap();
        let spy = db.weapon(db.key("spy").unwrap()).unwrap();
        sim.step(&[]);
        assert!(sim.ready_automatic_a2(&db, sim.unit(scout).unwrap(), def, spy, 1), "{profile:?}: uncloaked");
        let cloak = Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(Order::Cloak { units: vec![scout], on: true }) };
        sim.step(&[cloak]);
        assert_eq!(sim.ready_automatic_a2(&db, sim.unit(scout).unwrap(), def, spy, 1), cloak_enable == Some(true), "{profile:?}: engaging, {cloak_enable:?}");
    }
}

/// The cloak enhancer starts its timer on every allied craft in range that is able to cloak,
/// cloaked or not; while it runs the cloak's weapon hold is open in every cloak state (read from
/// the executable, static).
#[test]
fn a_cloak_aura_lists_able_craft_in_any_cloak_state_and_opens_their_hold_while_engaging() {
    use sta_content::stock_special::{Aura, StockSpecial};
    let mut gun = WeaponDef::new("gun", "phaser", WeaponKind::Beam);
    gun.range = fixed(200);
    gun.refire = 1;
    let mut device = WeaponDef::new("cloak", "cloakingdevice", WeaponKind::Beam);
    device.effect_ticks = 30;
    device.disable_weapons = true;
    let mut aura = special("aura", A2Effect::Stock(StockSpecial::Aura { effect: Aura::Cloak, interval: 1 }), A2Target::Immediate, false);
    aura.energy_cost = Fixed::ZERO;
    aura.range = fixed(300);
    // The area-effect class forces `toggle` on when its ODF is read.
    aura.toggle = true;
    let db = ContentDb::builder().profile(Profile::Sta2Classic)
        .unit(ship("cloaker", &["gun", "cloak"])).unit(ship("booster", &["aura"])).unit(ship("target", &[]))
        .weapon(gun).weapon(device).weapon(aura).build().unwrap();
    let mut sim = setup(db);
    let cloaker = spawn(&mut sim, "cloaker", 0, 0);
    let booster = spawn(&mut sim, "booster", 0, -50);
    spawn(&mut sim, "target", 1, 150);
    sim.step(&[cast(0, booster, 0, Target::None)]);
    let view = sim.view();
    assert_eq!(view.a1_specials.cloak_enhanced, [cloaker], "uncloaked and able: lit");
    let cloak = Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(Order::Cloak { units: vec![cloaker], on: true }) };
    sim.step(&[cloak]);
    for _ in 0..5 {
        sim.step(&[]);
    }
    assert!(matches!(sim.specials.cloak_state(cloaker), Some(crate::specials::CloakState::Engaging(_))));
    assert!(!sim.unit(cloaker).unwrap().flags.contains(crate::view::UnitFlags::WEAPONS_OFF), "the engage's hold is open inside the aura");
    assert_eq!(sim.view().a1_specials.cloak_enhanced, [cloaker], "engaging: still lit");
    // Out of range, the hold is back.
    sim.units.get_mut(cloaker).unwrap().pos = pos(2000);
    sim.step(&[]);
    assert!(sim.unit(cloaker).unwrap().flags.contains(crate::view::UnitFlags::WEAPONS_OFF));
    assert!(sim.view().a1_specials.cloak_enhanced.is_empty());
}

/// Armada II family (read from the executable, static): a stock cloak's engage switches off the
/// craft's switched-on auras and boosts. Invented values.
#[test]
fn the_engage_ends_switched_on_auras_and_boosts() {
    use sta_content::stock_special::{Aura, StockSpecial};
    for profile in [Profile::Sta2Classic, Profile::Fo4] {
        let mut device = WeaponDef::new("cloak", "cloakingdevice", WeaponKind::Beam);
        device.effect_ticks = 30;
        device.disable_weapons = true;
        let mut aura = special("aura", A2Effect::Stock(StockSpecial::Aura { effect: Aura::Cloak, interval: 1 }), A2Target::Immediate, false);
        aura.energy_cost = Fixed::ZERO;
        aura.range = fixed(300);
        let mut boost = special("boost", A2Effect::Stock(StockSpecial::SpeedBoost { multiplier: fixed(2) }), A2Target::Immediate, false);
        boost.energy_cost = Fixed::ZERO;
        let db = ContentDb::builder().profile(profile)
            .unit(ship("caster", &["cloak", "aura", "boost"])).weapon(device).weapon(aura).weapon(boost).build().unwrap();
        let mut sim = setup(db);
        let caster = spawn(&mut sim, "caster", 0, 0);
        sim.step(&[cast(0, caster, 1, Target::None)]);
        sim.step(&[cast(0, caster, 2, Target::None)]);
        let toggles = |sim: &Sim| sim.specials.a2.toggles_of(caster);
        assert_eq!(toggles(&sim), 2, "{profile:?}: both on");
        let cloak = Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(Order::Cloak { units: vec![caster], on: true }) };
        sim.step(&[cloak]);
        assert_eq!(toggles(&sim), 0, "{profile:?}: the engage switched them off");
    }
}

/// A harvester whose weapon for ships is an extraction beam (`needTarget` as given), a plain
/// ship class and a planet without resources, in `profile`.
fn harvester_game(profile: Profile, need_target: bool) -> Sim {
    use sta_content::stock_special::{Beam, StockSpecial};
    let mut beam = special("extract", A2Effect::Stock(StockSpecial::Beam {
        effect: Beam::ResourceExtraction { rate: fixed(30), conversion: fixed(1), interval: 1 },
        drain: Fixed::ZERO, reach: fixed(200),
    }), A2Target::Entity, false);
    beam.base.need_target = Some(need_target);
    let mut harvester = ship("harvester", &["extract"]);
    harvester.miner = true;
    harvester.max_dilithium = fixed(40);
    harvester.max_biomatter = Some(fixed(1000));
    harvester.weapon_for_ships = Some("extract".to_owned());
    let mut rock = UnitDef::new("rock", "planet");
    rock.planet_role = Some(sta_content::PlanetRole::Background);
    rock.hull = fixed(200);
    let db = ContentDb::builder().profile(profile).unit(harvester).unit(ship("target", &[])).unit(rock)
        .weapon(beam).build().unwrap();
    setup(db)
}

fn mine_on(id: EntityId, node: EntityId) -> Command {
    Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(Order::Mine { units: vec![id], node }) }
}

fn fired_by(out: &crate::view::TickOutput, id: EntityId) -> bool {
    out.events.iter().any(|e| matches!(e, SimEvent::Fired { shooter, .. } if *shooter == id))
}

/// A Mine order turned attack fires the extraction beam at a neutral ship in the Armada II
/// family: the engine's generic fire test passes a target that is neither ally nor enemy, and the
/// beam's own test takes any craft that is no planet and no ally (read from the executables,
/// static). A plain special order on that ship is still refused (the general rule is unchanged),
/// and Armada I and Native keep the enemy-only rule.
#[test]
fn a_converted_mine_order_fires_the_beam_at_a_neutral_ship() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4, Profile::Sta1Classic, Profile::Native] {
        let mut sim = harvester_game(profile, true);
        let h = spawn(&mut sim, "harvester", 0, 0);
        let other = spawn(&mut sim, "harvester", 0, 20);
        let neutral = spawn(&mut sim, "target", 7, 90);
        let out = sim.step(&[cast(0, other, 0, Target::Entity(neutral))]);
        assert!(!fired_by(&out, other), "{profile:?}: a plain special order refuses a neutral");
        let out = sim.step(&[mine_on(h, neutral)]);
        let a2 = profile.is_armada2();
        assert_eq!(fired_by(&out, h), a2, "{profile:?}");
        // The command ends with the first shot: no row stays to fire again (static).
        assert_eq!(sim.economy.ship_attack(h), None, "{profile:?}");
        for _ in 0..3 {
            sim.step(&[]);
        }
        assert_eq!(sim.view().unit(neutral).unwrap().hull[0] < fixed(200), a2, "{profile:?}: the beam runs on");
    }
}

/// A Mine order turned attack judges its target by the owner it shows, as the click that gave it does: an own ship
/// that shows an enemy is mined, an enemy that shows our colours is not (read from the executable, static).
#[test]
fn a_converted_mine_order_asks_the_owner_the_target_shows() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        for (owner, shows, mined) in [(0, 1, true), (1, 0, false)] {
            let mut sim = harvester_game(profile, true);
            let h = spawn(&mut sim, "harvester", 0, 0);
            let ship = spawn(&mut sim, "target", owner, 90);
            assert!(sim.set_perceived_owner(ship, PlayerId(shows)));
            assert_eq!(fired_by(&sim.step(&[mine_on(h, ship)]), h), mined, "{profile:?}: owner {owner}");
            for _ in 0..3 {
                sim.step(&[]);
            }
            assert_eq!(sim.view().unit(ship).unwrap().hull[0] < fixed(200), mined, "{profile:?}: owner {owner}, the beam runs on");
        }
    }
}

/// A Mine order turned attack on a ship the beam may not fire at (here an ally's): the engine's
/// freighter keeps the target, closes on it and waits without firing; when its view of the owner
/// changes, the target is dropped and the freighter stops where it is. A planet without resources
/// is no craft and is dropped at once (read from the executables, static).
#[test]
fn a_converted_mine_order_closes_on_a_ship_it_may_not_fire_at_and_drops_it_on_a_new_relation() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let mut sim = harvester_game(profile, true);
        let h = spawn(&mut sim, "harvester", 0, 0);
        let friend = spawn(&mut sim, "target", 1, 1500);
        assert!(sim.set_relation(PlayerId(0), PlayerId(1), crate::view::Relation::Ally));
        let out = sim.step(&[mine_on(h, friend)]);
        assert!(!fired_by(&out, h), "{profile:?}");
        assert_eq!(sim.economy.ship_attack(h), Some(friend), "{profile:?}");
        let mut fired = false;
        for _ in 0..600 {
            fired |= fired_by(&sim.step(&[]), h);
        }
        let x = sim.view().unit(h).unwrap().pos.x;
        assert!(!fired, "{profile:?}");
        assert!(x > fixed(1000) && x < fixed(1500), "{profile:?}: waits within reach, {x:?}");
        assert!(sim.set_relation(PlayerId(0), PlayerId(1), crate::view::Relation::Enemy));
        sim.step(&[]);
        assert_eq!(sim.economy.ship_attack(h), None, "{profile:?}: dropped on the new relation");
        let rock = spawn(&mut sim, "rock", 1, 400);
        sim.step(&[mine_on(h, rock)]);
        assert_eq!(sim.economy.ship_attack(h), None, "{profile:?}: a planet is dropped at once");
    }
}

/// A capture and a converted Mine attack: a captured freighter is stopped by the capture itself
/// (its order goes with the old owner), so the attack ends at once; a captured target changes
/// only the freighter's view of the owner, which the attack's next step reads and drops the
/// target on (read from the executable, static).
#[test]
fn a_captured_freighter_ends_the_converted_attack_at_once_and_a_captured_target_at_the_next_step() {
    for profile in [Profile::Sta2Classic, Profile::Fo4] {
        for freighter_taken in [true, false] {
            let mut sim = harvester_game(profile, true);
            let h = spawn(&mut sim, "harvester", 0, 0);
            let friend = spawn(&mut sim, "target", 1, 1500);
            assert!(sim.set_relation(PlayerId(0), PlayerId(1), crate::view::Relation::Ally));
            sim.step(&[mine_on(h, friend)]);
            assert_eq!(sim.economy.ship_attack(h), Some(friend), "{profile:?}");
            if freighter_taken {
                assert!(sim.transfer_owner(PlayerId::SCRIPT, h, PlayerId(1)));
                assert_eq!(sim.economy.ship_attack(h), None, "{profile:?}: ends with the capture");
            } else {
                // Taken by a side the freighter sees otherwise (its own side counts as allied).
                assert!(sim.transfer_owner(PlayerId::SCRIPT, friend, crate::world::NEUTRAL));
                sim.step(&[]);
                assert_eq!(sim.economy.ship_attack(h), Some(friend), "{profile:?}: kept while it shows the old owner");
                // A capture shows the new owner too.
                assert!(sim.set_perceived_owner(friend, crate::world::NEUTRAL));
                assert_eq!(sim.economy.ship_attack(h), Some(friend), "{profile:?}: kept until the next step");
                sim.step(&[]);
                assert_eq!(sim.economy.ship_attack(h), None, "{profile:?}: dropped at the next step");
            }
        }
    }
}

/// A Mine order turned attack while the freighter's extraction beam runs: a beam that needs a
/// target is switched off and fired at the new target; one that does not keeps running and the
/// order changes nothing else (read from the executable, static). Native: a running beam keeps
/// running and the new order's cast is refused, as before.
#[test]
fn a_converted_mine_order_ends_a_running_beam_only_when_it_needs_a_target() {
    for (profile, need_target, moved) in [
        (Profile::Sta2Classic, true, true), (Profile::Fo4, true, true),
        (Profile::Sta2Classic, false, false), (Profile::Native, true, false),
    ] {
        let mut sim = harvester_game(profile, need_target);
        let h = spawn(&mut sim, "harvester", 0, 0);
        let first = spawn(&mut sim, "target", 1, 90);
        let second = spawn(&mut sim, "target", 1, -90);
        sim.step(&[mine_on(h, first)]);
        sim.step(&[]);
        sim.step(&[mine_on(h, second)]);
        let before = sim.view().unit(second).unwrap().hull[0];
        for _ in 0..3 {
            sim.step(&[]);
        }
        let hit = sim.view().unit(second).unwrap().hull[0] < before;
        assert_eq!(hit, moved, "{profile:?} needTarget {need_target}");
    }
}

/// What follows the first shot of a converted Mine attack (stock Armada II; read from the
/// executable, static): the attack command ends there. `switchToAttack` (absent: on) turns it
/// into an attack on an enemy target, or one without a target when the ordnance sets
/// `forceInvalidateTarget`; with the key off, `needTarget` stops the freighter, and without
/// either it returns to its previous command: one that was mining goes on mining.
#[test]
fn the_first_shot_of_a_converted_mine_attack_hands_over_as_the_engine_does() {
    use sta_content::stock_special::{Beam, StockSpecial};
    // (switchToAttack, needTarget, forceInvalidateTarget) -> (attacks the target, attack without
    // a target, mining again). With `forceInvalidateTarget` the beam marks its target invalid for
    // the freighter's team (`combat::invalid_target`): the attack without a target does not take it
    // and waits for the mark to go.
    let cases = [
        (None, false, false, (true, false, false)),
        (Some(true), false, true, (false, true, false)),
        (Some(false), true, false, (false, false, false)),
        (Some(false), false, false, (false, false, true)),
    ];
    for (switch, need, invalid, expected) in cases {
        let mut beam = special("extract", A2Effect::Stock(StockSpecial::Beam {
            effect: Beam::ResourceExtraction { rate: fixed(30), conversion: fixed(1), interval: 1 },
            drain: Fixed::ZERO, reach: fixed(200),
        }), A2Target::Entity, false);
        beam.base.switch_to_attack = switch;
        beam.base.need_target = Some(need);
        beam.base.force_invalidate_target = Some(invalid);
        let mut gun = WeaponDef::new("gun", "gun", WeaponKind::Beam);
        gun.range = fixed(300);
        let mut harvester = ship("harvester", &["extract", "gun"]);
        harvester.miner = true;
        harvester.max_dilithium = fixed(40);
        harvester.max_biomatter = Some(fixed(1000));
        harvester.weapon_for_ships = Some("extract".to_owned());
        let db = ContentDb::builder().profile(Profile::Sta2Classic).unit(harvester).unit(ship("target", &[]))
            .unit(UnitDef::new("moon", "planet")).weapon(beam).weapon(gun).build().unwrap();
        let mut sim = setup(db);
        let h = spawn(&mut sim, "harvester", 0, 0);
        let moon = spawn(&mut sim, "moon", 7, -150);
        let enemy = spawn(&mut sim, "target", 1, 90);
        sim.step(&[mine_on(h, moon)]);
        assert!(sim.economy.is_mining(h), "{switch:?} {need} {invalid}");
        let out = sim.step(&[mine_on(h, enemy)]);
        assert!(fired_by(&out, h), "{switch:?} {need} {invalid}");
        let any = matches!(sim.scripted.job(h), Some(crate::orders::Job::AttackAny));
        let got = (
            sim.weapons.attack_of(h) == Some(enemy) && !any,
            any,
            sim.economy.is_mining(h),
        );
        assert_eq!(got, expected, "{switch:?} {need} {invalid}");
    }
}

fn script_edit(edit: Edit) -> Command {
    Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(edit) }
}

/// The per-object invincible flag is read by the damage routine and the health setter only
/// (read from the executable, static): a self-destruct still ends an invincible craft, and only
/// `CraftCannotDie` refuses it.
#[test]
fn an_invincible_craft_can_self_destruct_but_one_that_cannot_die_cannot() {
    let mut sim = world();
    let invincible = spawn(&mut sim, "caster", 0, 0);
    let immortal = spawn(&mut sim, "caster", 0, 0);
    sim.step(&[script_edit(Edit::Invincible(invincible, true)), script_edit(Edit::Immortal(immortal, true))]);
    sim.step(&[cast(0, invincible, 3, Target::None), cast(0, immortal, 3, Target::None)]);
    for _ in 0..(8 + crate::combat::dying::DYING_STANDING_TICKS + crate::combat::dying::DYING_LATE_TICKS) {
        sim.step(&[]);
    }
    assert!(sim.view().unit(invincible).is_none(), "the countdown ended it");
    assert!(sim.view().unit(immortal).is_some(), "CraftCannotDie refuses it");
}

/// A timed drain on crew (type 7) reaches an invincible craft; one on the hull (type 10) does
/// not (read from the executable, static: `TimedDrain` takes hull through the health setter).
#[test]
fn an_invincible_craft_loses_crew_to_a_crew_drain_but_no_hull_to_a_hull_drain() {
    for (system, crew_falls) in [(7, true), (10, false)] {
        let drain = special("drain", A2Effect::MicroDrain { system, per_second: fixed(40) }, A2Target::Entity, false);
        let db = ContentDb::builder().profile(Profile::Sta2Classic)
            .unit(ship("caster", &["drain"])).unit(ship("target", &[])).weapon(drain)
            .build().unwrap();
        let mut sim = setup(db);
        let caster = spawn(&mut sim, "caster", 0, 0);
        let target = spawn(&mut sim, "target", 1, 50);
        sim.step(&[script_edit(Edit::Invincible(target, true))]);
        let (crew, hull) = {
            let u = sim.units.get(target).unwrap();
            (u.crew.unwrap()[0], u.hull[0])
        };
        sim.step(&[cast(0, caster, 0, Target::Entity(target))]);
        for _ in 0..6 {
            sim.step(&[]);
        }
        let u = sim.units.get(target).unwrap();
        assert_eq!(u.crew.unwrap()[0] < crew, crew_falls, "type {system}: crew");
        assert_eq!(u.hull[0], hull, "type {system}: hull");
    }
}

/// A micro drain's target carries a view row while the drain runs, for its model; none once it is over.
#[test]
fn a_micro_drains_target_has_a_view_row_while_it_runs() {
    use crate::specials::StatusKind;
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let mut drain = special("drain", A2Effect::MicroDrain { system: 7, per_second: fixed(1) }, A2Target::Entity, false);
        drain.a2_special.as_mut().unwrap().duration = 20;
        let db = ContentDb::builder().profile(profile)
            .unit(ship("caster", &["drain"])).unit(ship("target", &[])).weapon(drain)
            .build().unwrap();
        let weapon = db.key("drain").unwrap();
        let mut sim = setup(db);
        let caster = spawn(&mut sim, "caster", 0, 0);
        let target = spawn(&mut sim, "target", 1, 50);
        let rows = |sim: &Sim| -> Vec<(EntityId, StatusKind)> {
            sim.view().a1_specials.statuses.iter().filter(|s| matches!(s.kind, StatusKind::Held { .. })).map(|s| (s.unit, s.kind)).collect()
        };
        assert!(rows(&sim).is_empty(), "{profile:?}");
        sim.step(&[cast(0, caster, 0, Target::Entity(target))]);
        let mut listed = 0;
        for _ in 0..60 {
            sim.step(&[]);
            let now = rows(&sim);
            if !now.is_empty() {
                assert_eq!(now, [(target, StatusKind::Held { weapon, source: caster })], "{profile:?}");
                listed += 1;
            }
        }
        assert!((10..=20).contains(&listed), "{profile:?}: {listed} ticks");
        assert!(rows(&sim).is_empty(), "{profile:?}: the drain is over");
    }
}

/// The hull a micro drain on the hull (system 0) leaves its target after `steps` updates, in `profile`, with the
/// shot's `flight` (ticks of `lifeSpan`, `Tick::MAX`: the key absent) and `shot_speed` units a second.
fn micro_drain_hull_after(profile: Profile, flight: sta_core::Tick, shot_speed: i32, x: i32, steps: usize) -> (Fixed, Fixed) {
    let mut drain = special("drain", A2Effect::MicroDrain { system: 0, per_second: fixed(40) }, A2Target::Entity, true);
    drain.shot_speed = fixed(shot_speed);
    drain.range = fixed(2000);
    drain.a2_special.as_mut().unwrap().flight = flight;
    let db = ContentDb::builder().profile(profile)
        .unit(ship("caster", &["drain"])).unit(ship("target", &[])).weapon(drain)
        .build().unwrap();
    let mut sim = setup(db);
    let caster = spawn(&mut sim, "caster", 0, 0);
    let target = spawn(&mut sim, "target", 1, x);
    sim.step(&[]);
    let before = sim.units.get(target).unwrap().hull[0];
    sim.step(&[cast(0, caster, 0, Target::Entity(target))]);
    for _ in 0..steps {
        sim.step(&[]);
    }
    (before, sim.units.get(target).unwrap().hull[0])
}

/// Armada II family: a micro drain whose `lifeSpan` gives no tick expires at its first update, before it moves or
/// hits, even next to its target (read from the executable, static).
#[test]
fn micro_with_zero_life_span_never_drains() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let (before, after) = micro_drain_hull_after(profile, 0, 1000, 10, 30);
        assert_eq!(after, before, "{profile:?}");
        // The same shot with a life of a second drains.
        let (before, after) = micro_drain_hull_after(profile, 60, 1000, 10, 30);
        assert!(after < before, "{profile:?}: a living shot drains");
    }
}

/// Armada II family: a micro drain without `lifeSpan` (`flight` at `Tick::MAX`, read so by the content) flies until it
/// hits, however long the flight takes.
#[test]
fn micro_without_life_span_flies_until_the_hit() {
    // 600 units at 60 units a second: ten seconds of flight.
    let (before, after) = micro_drain_hull_after(Profile::Fo4, sta_core::Tick::MAX, 60, 600, 11 * sta_core::TICK_HZ as usize);
    assert!(after < before, "the drain landed after a long flight");
}

/// A micro drain on the hull (system 0) cast by seat 0's `caster` at the origin at seat 1's `target` at `x`, with no
/// `lifeSpan` and `shot_speed` units a second: the sim after the cast, the caster, the target and its hull before.
fn micro_drain_cast(profile: Profile, shot_speed: i32, x: i32) -> (Sim, EntityId, EntityId, Fixed) {
    let mut drain = special("drain", A2Effect::MicroDrain { system: 0, per_second: fixed(40) }, A2Target::Entity, true);
    drain.shot_speed = fixed(shot_speed);
    drain.range = fixed(2000);
    drain.a2_special.as_mut().unwrap().flight = sta_core::Tick::MAX;
    let db = ContentDb::builder().profile(profile)
        .unit(ship("caster", &["drain"])).unit(ship("target", &[])).weapon(drain)
        .build().unwrap();
    let mut sim = setup(db);
    let caster = spawn(&mut sim, "caster", 0, 0);
    let target = spawn(&mut sim, "target", 1, x);
    sim.step(&[]);
    let before = sim.units.get(target).unwrap().hull[0];
    sim.step(&[cast(0, caster, 0, Target::Entity(target))]);
    (sim, caster, target, before)
}

/// Armada II family: a micro drain whose target is hidden in a hiding nebula while its live shooter is not loses it
/// for good and drains nothing, even once the target is out again; with the shooter inside too it holds the target
/// (read from the executable, static).
#[test]
fn a_micro_drain_loses_a_target_hidden_from_its_shooter_for_good() {
    for profile in [Profile::Sta2Classic, Profile::Fo4] {
        for shooter_inside in [false, true] {
            // 300 units at 60 units a second: five seconds of flight.
            let (mut sim, caster, target, before) = micro_drain_cast(profile, 60, 300);
            let db = sim.content().unwrap().clone();
            let mut hidden = vec![target];
            if shooter_inside {
                hidden.push(caster);
            }
            hidden.sort();
            sim.clock += 1;
            sim.tick += 1;
            sim.step_a2_specials(&db, &hidden);
            for _ in 0..7 * sta_core::TICK_HZ {
                sim.step(&[]);
            }
            let after = sim.units.get(target).unwrap().hull[0];
            assert_eq!(after < before, shooter_inside, "{profile:?}, shooter inside: {shooter_inside}");
        }
    }
}

/// Armada II family: the micro drain's hit drains the craft it reaches without testing the relation again, so a
/// target that became an ally while the shot flew is drained; Native keeps the test at the hit.
#[test]
fn a_micro_drain_drains_its_target_whatever_the_relation_at_the_hit() {
    for (profile, drains) in [(Profile::Sta2Classic, true), (Profile::Fo4, true), (Profile::Native, false)] {
        let (mut sim, _, target, before) = micro_drain_cast(profile, 60, 300);
        for _ in 0..10 {
            sim.step(&[]);
        }
        assert!(sim.set_relation(PlayerId(0), PlayerId(1), crate::view::Relation::Ally));
        for _ in 0..7 * sta_core::TICK_HZ {
            sim.step(&[]);
        }
        let after = sim.units.get(target).unwrap().hull[0];
        assert_eq!(after < before, drains, "{profile:?}");
    }
}

/// Armada II family: the micro drain turns to its target led by the target's velocity every tick (read from the
/// executable, static), so it reaches a target crossing its path sooner than Native's plain chase does.
#[test]
fn a_micro_drain_leads_a_target_crossing_its_path() {
    let ticks_to_drain = |profile: Profile| {
        let mut drain = special("drain", A2Effect::MicroDrain { system: 0, per_second: fixed(40) }, A2Target::Entity, true);
        drain.shot_speed = fixed(150);
        drain.range = fixed(2000);
        drain.a2_special.as_mut().unwrap().flight = sta_core::Tick::MAX;
        let db = ContentDb::builder().profile(profile)
            .unit(ship("caster", &["drain"])).unit(ship("target", &[])).weapon(drain)
            .build().unwrap();
        let mut sim = setup(db);
        let caster = spawn(&mut sim, "caster", 0, 0);
        let target = spawn(&mut sim, "target", 1, 400);
        let across = Vec3 { x: fixed(400), z: fixed(100_000), ..Vec3::ZERO };
        let go = Command { player: PlayerId(1), seq: 1, kind: CommandKind::Order(Order::Move { units: vec![target], to: across, queue: false, mode: None }) };
        sim.step(&[go]);
        for _ in 0..90 {
            sim.step(&[]);
        }
        assert!(sim.units.get(target).unwrap().speed > fixed(50), "{profile:?}: the target is under way");
        let before = sim.units.get(target).unwrap().hull[0];
        sim.step(&[cast(0, caster, 0, Target::Entity(target))]);
        (1..=30 * sta_core::TICK_HZ).find(|_| {
            sim.step(&[]);
            sim.units.get(target).unwrap().hull[0] < before
        }).unwrap_or_else(|| panic!("{profile:?}: never drained"))
    };
    let led = ticks_to_drain(Profile::Fo4);
    let chased = ticks_to_drain(Profile::Native);
    assert!(led < chased, "led {led} ticks, chased {chased} ticks");
}

/// The points of engine damage a craft under a timed hyper effect (`repair` factor, `None`: no
/// effect) mends in 60 ticks of passive repair, plus those a yard's pass (`repair_systems_and_hull`)
/// mends in 60 ticks, plus whether the effect holds. Invented values: engines 10 seconds a point.
fn repair_under_chant(profile: Profile, repair: Option<Fixed>) -> (Fixed, Fixed, bool) {
    let mut chant = special("chant", A2Effect::DeathChant { fire: Fixed::ONE, repair: repair.unwrap_or(Fixed::ONE), damage: Fixed::ONE, speed: Fixed::ONE }, A2Target::Entity, false);
    chant.a2_special.as_mut().unwrap().duration = 10_000;
    let mut craft = ship("patient", &[]);
    craft.repair.system_times[0] = Some(fixed(10));
    let db = ContentDb::builder().profile(profile).features(profile.features())
        .unit(ship("caster", &["chant"])).unit(craft).weapon(chant).build().unwrap();
    let mut sim = setup(db);
    let caster = spawn(&mut sim, "caster", 0, 0);
    let patient = spawn(&mut sim, "patient", 0, 50);
    if repair.is_some() {
        for _ in 0..4 {
            sim.step(&[cast(0, caster, 0, Target::Entity(patient))]);
        }
    }
    let held = sim.specials.a2_chant(sim.content().unwrap(), patient, sim.tick).is_some();
    let db = sim.content().unwrap().clone();
    let damage = |sim: &Sim| sim.subsystem_state(patient, Subsystem::Engines).unwrap().1;
    assert!(sim.edit_subsystem_damage(patient, Subsystem::Engines, fixed(50)));
    for _ in 0..60 {
        sim.step(&[]);
    }
    let passive = fixed(50) - damage(&sim);
    assert!(sim.edit_subsystem_damage(patient, Subsystem::Engines, passive));
    sim.repair_systems_and_hull(&db, patient, Fixed::ONE);
    let yard = fixed(50) - damage(&sim);
    (passive, yard, held)
}

/// Roots keys, subsystem repair times: the timed hyper effect's repair factor divides the modified
/// time in passive repair too (read from the executable, static; the routine serves passive, yard
/// and repair ship alike), so factor 2 mends twice the points.
#[test]
fn the_timed_hyper_effect_speeds_up_passive_repair_in_the_armada_two_family() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let (plain, _, held) = repair_under_chant(profile, None);
        let (fast, _, held_fast) = repair_under_chant(profile, Some(fixed(2)));
        assert!(!held && held_fast, "{profile:?}");
        assert!(plain > Fixed::ZERO, "{profile:?}");
        let ratio = fast.to_bits() as f64 / plain.to_bits() as f64;
        assert!((ratio - 2.0).abs() < 0.05, "{profile:?}: {plain:?} against {fast:?}");
    }
}

/// A yard's pass speeds up by the same factor as before the passive path shared the rule: the
/// systems' share of the pass is the same as the passive repair's, per second.
#[test]
fn the_timed_hyper_effect_still_speeds_up_a_yard_pass_by_its_factor() {
    let (_, plain, _) = repair_under_chant(Profile::Fo4, None);
    let (_, fast, _) = repair_under_chant(Profile::Fo4, Some(fixed(2)));
    assert!(plain > Fixed::ZERO);
    let ratio = fast.to_bits() as f64 / plain.to_bits() as f64;
    assert!((ratio - 2.0).abs() < 0.05, "{plain:?} against {fast:?}");
}

/// Armada I keeps its own rule: the hyper effect does not enter its passive repair. A factor of
/// zero or less is ignored (STA64's own guard; the original divides without one).
#[test]
fn passive_repair_ignores_the_hyper_effect_in_armada_one_and_for_a_non_positive_factor() {
    let (plain, _, _) = repair_under_chant(Profile::Sta1Classic, None);
    let (with, _, _) = repair_under_chant(Profile::Sta1Classic, Some(fixed(2)));
    assert_eq!(plain, with);
    for factor in [Fixed::ZERO, fixed(-1)] {
        let (plain, plain_yard, _) = repair_under_chant(Profile::Fo4, None);
        let (with, with_yard, held) = repair_under_chant(Profile::Fo4, Some(factor));
        assert!(held);
        assert_eq!((plain, plain_yard), (with, with_yard));
    }
}

/// A shield remodulation sets the per-object invincible flag on every update while it lasts and
/// clears it when it ends (read from the executable, static): a script's hull decrease and
/// damage call are dropped while it runs, and an object a mission made invincible before takes
/// them again once it has ended. Every Armada II family profile.
#[test]
fn a_remodulation_holds_the_invincible_flag_and_clears_it_when_it_ends() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let mut remodulate = special("remod", A2Effect::Remodulate, A2Target::Entity, false);
        remodulate.a2_special.as_mut().unwrap().duration = 20;
        let db = ContentDb::builder().profile(profile).features(profile.features())
            .unit(ship("caster", &["remod"])).unit(ship("target", &[])).weapon(remodulate)
            .build().unwrap();
        let mut sim = setup(db);
        let caster = spawn(&mut sim, "caster", 0, 0);
        let target = spawn(&mut sim, "target", 0, 50);
        sim.step(&[script_edit(Edit::Invincible(target, true))]);
        for _ in 0..4 {
            sim.step(&[cast(0, caster, 0, Target::Entity(target))]);
        }
        assert!(sim.specials.a2_invulnerable(target, sim.tick), "{profile:?}: remodulated");
        // The mission clears its own flag; the remodulation still holds it.
        sim.step(&[script_edit(Edit::Invincible(target, false))]);
        let hull = sim.units.get(target).unwrap().hull[0];
        sim.step(&[script_edit(Edit::Damage(target, fixed(5))), script_edit(Edit::Hull(target, hull - fixed(5)))]);
        assert_eq!(sim.units.get(target).unwrap().hull[0], hull, "{profile:?}: no hull decrease while remodulated");
        assert!(sim.script_reads_view().is_invincible(target), "{profile:?}: the script reads the flag set");
        // Set it again by script: the remodulation's end clears it.
        sim.step(&[script_edit(Edit::Invincible(target, true))]);
        for _ in 0..40 {
            sim.step(&[]);
        }
        assert!(!sim.specials.a2_invulnerable(target, sim.tick), "{profile:?}: ended");
        assert!(!sim.script_reads_view().is_invincible(target), "{profile:?}: cleared at the end");
        sim.step(&[script_edit(Edit::Damage(target, fixed(5)))]);
        assert_eq!(sim.units.get(target).unwrap().hull[0], hull - fixed(5), "{profile:?}: damage lands again");
    }
}

/// The view carries one remodulation row per target, for its shield bubble: the oldest running remodulation's end
/// while it runs (a second one started meanwhile does not replace it), then the later one's, then none. Every Armada II
/// family profile.
#[test]
fn a_remodulated_unit_has_one_view_row_for_its_oldest_remodulation() {
    use crate::specials::StatusKind;
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let mut short = special("remod", A2Effect::Remodulate, A2Target::Entity, false);
        short.a2_special.as_mut().unwrap().duration = 20;
        let mut long = special("remod2", A2Effect::Remodulate, A2Target::Entity, false);
        long.a2_special.as_mut().unwrap().duration = 60;
        let db = ContentDb::builder().profile(profile).features(profile.features())
            .unit(ship("caster", &["remod", "remod2"])).unit(ship("target", &[])).weapon(short).weapon(long)
            .build().unwrap();
        let mut sim = setup(db);
        let caster = spawn(&mut sim, "caster", 0, 0);
        let target = spawn(&mut sim, "target", 0, 50);
        let rows = |out: &crate::TickOutput| -> Vec<Option<u64>> {
            out.view.a1_specials.statuses.iter().filter(|s| s.unit == target && s.kind == StatusKind::Remodulated).map(|s| s.until).collect()
        };
        let mut first = None;
        for _ in 0..8 {
            let out = sim.step(&[cast(0, caster, 0, Target::Entity(target))]);
            if let [until] = rows(&out)[..] {
                first = until;
                break;
            }
        }
        let first = first.unwrap_or_else(|| panic!("{profile:?}: a remodulation row with its end"));
        let mut second = None;
        while sim.tick < first {
            let out = sim.step(&[cast(0, caster, 1, Target::Entity(target))]);
            if out.view.tick < first {
                assert_eq!(rows(&out), [Some(first)], "{profile:?} tick {}: the oldest one's row only", out.view.tick);
            } else {
                second = Some(rows(&out));
            }
        }
        let mut later = second.unwrap_or_else(|| rows(&sim.step(&[])));
        assert!(matches!(later[..], [Some(until)] if until > first), "{profile:?}: the later one's row once the first ended: {later:?}");
        for _ in 0..80 {
            later = rows(&sim.step(&[]));
        }
        assert!(later.is_empty(), "{profile:?}: none once both ended");
    }
}

/// A repeated untargeted order switches a running effect off by the weapon's `toggle` (classes such as the speed
/// boost force it on when their ODF is read); a self-destruct countdown is cancelled either way (measured).
#[test]
fn a_repeated_order_switches_off_by_the_toggle_key() {
    use sta_content::stock_special::StockSpecial;
    let run = |toggle: bool| {
        let mut boost = special("boost", A2Effect::Stock(StockSpecial::SpeedBoost { multiplier: fixed(2) }), A2Target::Immediate, false);
        boost.toggle = toggle;
        boost.energy_cost = Fixed::ZERO;
        let db = ContentDb::builder().profile(Profile::Fo4).features(Profile::Fo4.features())
            .unit(ship("racer", &["boost"])).weapon(boost).build().unwrap();
        let mut sim = setup(db);
        let racer = spawn(&mut sim, "racer", 0, 0);
        let on = super::a1_special_active(&sim.step(&[cast(0, racer, 0, Target::None)]).view, racer, 0);
        let still = super::a1_special_active(&sim.step(&[cast(0, racer, 0, Target::None)]).view, racer, 0);
        (on, still)
    };
    assert_eq!(run(true), (true, false), "toggle set: the second order switches it off");
    assert!(run(false).1, "toggle off: the second order leaves it running");
}

/// #2387: Roots' ranged affector with the auto-off `hitChanceMod` switches itself off at the end of a pulse
/// interval when neither its owner nor an ally in its scanner range was attacked within the quiet time; a recent
/// attack on either keeps it on. Stock Armada II, and Roots with another mode, keep it on.
#[test]
fn a_roots_auto_off_aura_switches_off_when_nobody_near_is_attacked() {
    use sta_content::stock_special::{Aura, StockSpecial};
    use super::weapon_rules::AURA_AUTO_OFF_MODE as MODE;
    const INTERVAL: u64 = 30;
    // Whether the aura is still on after a few intervals, with `hit` stamped at the cast.
    let on_after = |profile: Profile, mode: i32, hit: Option<i32>| {
        let mut aura = special("aura", A2Effect::Stock(StockSpecial::Aura {
            effect: Aura::Weapons { damage: fixed(2), range: Fixed::ONE }, interval: INTERVAL,
        }), A2Target::Immediate, false);
        aura.energy_cost = Fixed::ZERO;
        aura.range = fixed(300);
        aura.base.hit_chance_mode = mode;
        let db = ContentDb::builder().profile(profile)
            .unit(ship("booster", &["aura"])).unit(ship("plain", &[])).weapon(aura).build().unwrap();
        let mut sim = setup(db);
        let booster = spawn(&mut sim, "booster", 0, 0);
        let near = spawn(&mut sim, "plain", 0, 150);
        let far = spawn(&mut sim, "plain", 0, 900);
        let enemy = spawn(&mut sim, "plain", 1, -150);
        sim.step(&[cast(0, booster, 0, Target::None)]);
        assert_eq!(sim.specials.a2.toggles_of(booster), 1, "{profile:?} {mode}: switched on");
        match hit {
            Some(0) => sim.alerts.stamp(booster, sim.clock),
            Some(150) => sim.alerts.stamp(near, sim.clock),
            Some(-150) => sim.alerts.stamp(enemy, sim.clock),
            Some(_) => sim.alerts.stamp(far, sim.clock),
            None => {}
        }
        for _ in 0..3 * INTERVAL {
            sim.step(&[]);
        }
        sim.specials.a2.toggles_of(booster) == 1
    };
    assert!(!on_after(Profile::Fo4, MODE, None), "quiet: off");
    assert!(on_after(Profile::Fo4, MODE, Some(0)), "owner attacked: on");
    assert!(on_after(Profile::Fo4, MODE, Some(150)), "ally in scanner range attacked: on");
    assert!(!on_after(Profile::Fo4, MODE, Some(900)), "ally beyond scanner range attacked: off");
    assert!(!on_after(Profile::Fo4, MODE, Some(-150)), "only an enemy in the scanner square attacked: off");
    assert!(on_after(Profile::Fo4, 0, None), "another mode: on");
    assert!(on_after(Profile::Sta2Classic, MODE, None), "stock: on");
    assert!(on_after(Profile::FleetOps4, MODE, None), "Fleet Operations 4.0: on");
}

/// #2387: the off comes in the first check window before the second pulse, not before, and survives a save.
#[test]
fn a_roots_auto_off_aura_runs_one_interval_and_saves_its_timer() {
    use sta_content::stock_special::{Aura, StockSpecial};
    let mut aura = special("aura", A2Effect::Stock(StockSpecial::Aura { effect: Aura::Cloak, interval: 30 }), A2Target::Immediate, false);
    aura.energy_cost = Fixed::ZERO;
    aura.base.hit_chance_mode = super::weapon_rules::AURA_AUTO_OFF_MODE;
    let db = ContentDb::builder().profile(Profile::Fo4).unit(ship("booster", &["aura"])).weapon(aura).build().unwrap();
    let mut sim = setup(db);
    let booster = spawn(&mut sim, "booster", 0, 0);
    sim.step(&[cast(0, booster, 0, Target::None)]);
    let cast_at = sim.clock;
    let mut restored = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
    let mut off_at = None;
    for _ in 0..40 {
        let (a, b) = (sim.step(&[]), restored.step(&[]));
        assert_eq!(a.view.digest, b.view.digest);
        if off_at.is_none() && sim.specials.a2.toggles_of(booster) == 0 {
            off_at = Some(sim.clock);
        }
    }
    // The timer runs out a half window early and the check runs through that last half window: the
    // first quiet check is a full window before the interval ends.
    let window = sta_core::seconds_to_ticks(super::a2::AURA_AUTO_OFF_WINDOW_SECONDS) / 2;
    assert_eq!(off_at.map(|t| t - cast_at), Some(30 - 2 * window), "off in the first check window");
}

/// #2387: Roots' holding beam party travels a fixed time before it boards; the other games board on the pulse.
#[test]
fn a_roots_holding_beam_party_arrives_after_its_flight() {
    // Ticks from the cast to the first crew loss on the target.
    let boards_after = |profile: Profile| {
        let holding = special("holding", A2Effect::HoldingBeam { delay: 0, interval: 1_000_000, party: fixed(4) }, A2Target::Entity, false);
        let db = ContentDb::builder().profile(profile)
            .unit(ship("caster", &["holding"])).unit(ship("target", &[])).weapon(holding).build().unwrap();
        let mut sim = setup(db);
        let caster = spawn(&mut sim, "caster", 0, 0);
        let target = spawn(&mut sim, "target", 1, 75);
        sim.step(&[cast(0, caster, 0, Target::Entity(target))]);
        let cast_at = sim.clock;
        if sim.view().unit(target).unwrap().crew.unwrap()[0] < fixed(40) {
            return 0;
        }
        assert_eq!(sim.transports().incoming(target), 1, "{profile:?}: the party is in flight when saved");
        let mut restored = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
        for _ in 0..60 {
            let (a, b) = (sim.step(&[]), restored.step(&[]));
            assert_eq!(a.view.digest, b.view.digest, "{profile:?}: the party in flight is saved");
            if sim.view().unit(target).unwrap().crew.unwrap()[0] < fixed(40) {
                return sim.clock - cast_at;
            }
        }
        panic!("{profile:?}: never boarded");
    };
    let stock = boards_after(Profile::Sta2Classic);
    assert_eq!(boards_after(Profile::FleetOps4), stock);
    let flight = sta_core::seconds_to_ticks(super::weapon_rules::ROOTS_HOLDING_BEAM_PARTY_FLIGHT_SECONDS);
    assert!(flight > 0);
    assert_eq!(boards_after(Profile::Fo4), stock + flight, "the party's flight");
}

/// The view carries when a used special is ready again, for the Fleet Operations hooks' recharge fill.
#[test]
fn the_view_counts_down_a_used_specials_wait() {
    let mut sim = world();
    let db = sim.content.clone().unwrap();
    let caster = spawn(&mut sim, "caster", 0, 0);
    let target = spawn(&mut sim, "target", 0, 75);
    assert!(sim.specials.set_energy(&sim.units, &db, target, fixed(170)));
    assert_eq!(super::a2_special_wait_left(&sim.view(), caster, 2), 0);
    sim.step(&[cast(0, caster, 2, Target::None)]);
    let left = super::a2_special_wait_left(&sim.view(), caster, 2);
    assert!((1..=4).contains(&left), "{left}");
    sim.step(&[]);
    assert_eq!(super::a2_special_wait_left(&sim.view(), caster, 2), left - 1);
    for _ in 0..4 {
        sim.step(&[]);
    }
    assert_eq!(super::a2_special_wait_left(&sim.view(), caster, 2), 0);
}

/// Roots (read from the executable, static): every ranged affector's pulse timer runs at twice its rate through
/// its last quarter second, so a period is the interval less an eighth of a second; the other games keep the
/// interval. An interval shorter than the window loses half of itself, never to zero.
#[test]
fn a_roots_affector_pulses_half_its_window_early_and_the_other_games_on_the_interval() {
    use sta_core::{TICK_HZ, seconds_to_ticks};
    let interval = seconds_to_ticks(2.0);
    let early = seconds_to_ticks(0.25) / 2;
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Sta1Classic] {
        assert_eq!(super::affector_pulse_period(profile, interval), interval, "{profile:?}");
    }
    assert_eq!(super::affector_pulse_period(Profile::Fo4, interval), interval - early);
    assert!(early > 0 && early < TICK_HZ as sta_core::Tick);
    assert_eq!(super::affector_pulse_period(Profile::Fo4, 4), 2);
    assert_eq!(super::affector_pulse_period(Profile::Fo4, 1), 1);
}

/// Commando-team and holding-beam boarders run the stock party in every Armada II family profile, Fleet Operations
/// hooks included: a craft they take by fighting gets no invulnerability and no remodulation bubble (read from the
/// executable and the hooks, static).
#[test]
fn commando_and_holding_beam_captures_give_no_invulnerability() {
    use crate::specials::StatusKind;
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let commando = special("commando_fixture", A2Effect::Commando(fixed(10)), A2Target::Entity, false);
        let holding = special("holding", A2Effect::HoldingBeam { delay: 0, interval: 2, party: fixed(4) }, A2Target::Entity, false);
        for slot in [0, 1] {
            let db = ContentDb::builder().profile(profile).features(profile.features())
                .unit(ship("caster", &["commando_fixture", "holding"])).unit(ship("target", &[]))
                .weapon(commando.clone()).weapon(holding.clone()).build().unwrap();
            let mut sim = setup(db);
            let caster = spawn(&mut sim, "caster", 0, 0);
            let target = spawn(&mut sim, "target", 1, 75);
            sim.units.get_mut(target).unwrap().crew = Some([fixed(1), fixed(40)]);
            let mut out = sim.step(&[cast(0, caster, slot, Target::Entity(target))]);
            for _ in 0..90 {
                if sim.view().unit(target).unwrap().owner == PlayerId(0) {
                    break;
                }
                out = sim.step(&[]);
            }
            assert_eq!(sim.view().unit(target).unwrap().owner, PlayerId(0), "{profile:?} slot {slot}: taken");
            for _ in 0..3 {
                assert!(!sim.specials.a2_invulnerable(target, sim.tick), "{profile:?} slot {slot}");
                assert!(!out.view.a1_specials.statuses.iter().any(|s| s.unit == target && s.kind == StatusKind::Remodulated),
                    "{profile:?} slot {slot}: no bubble");
                out = sim.step(&[]);
            }
        }
    }
}

/// buttonSlot: a ram, a transwarp drive and a terrain artillery weapon follow the common rule for a
/// craft that cannot fire (read from the executables and the hooks, static): ordered short of energy
/// they take the craft's orders and are spent in reach; out of reach the craft closes in; with the
/// weapons off the order is kept and fires when they are back.
#[test]
fn rams_drives_and_artillery_ordered_unready_follow_the_common_rule() {
    use sta_content::def::{FleetSpecial, FleetSpecialKind};
    let fleet = |kind| A2Effect::FleetOps(FleetSpecial { kind, cost: [Fixed::ZERO; 4], crew_cost: Fixed::ZERO });
    let weapons = [
        ("ram", fleet(FleetSpecialKind::Ram { probability: Fixed::ONE }), A2Target::Entity),
        ("drive", A2Effect::TranswarpDrive { initial: Fixed::ZERO }, A2Target::Point),
        ("barrage", fleet(FleetSpecialKind::TerrainArtillery), A2Target::Point),
    ];
    for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        for (name, effect, kind) in weapons {
            let scene = |at: i32| {
                let mut w = special(name, effect, kind, true);
                w.fleet_policy.terrain_only = name == "barrage";
                w.base.switch_to_attack = Some(false);
                w.base.need_target = Some(true);
                let db = ContentDb::builder().profile(profile).features(profile.features())
                    .unit(ship("caster", &[name])).unit(ship("target", &[])).weapon(w).build().unwrap();
                let mut sim = setup(db);
                let caster = spawn(&mut sim, "caster", 0, 0);
                let target = spawn(&mut sim, "target", 1, at);
                let away = Order::Move { units: vec![caster], to: pos(-3000), queue: false, mode: None };
                sim.step(&[Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(away) }]);
                let aim = if name == "drive" { Target::Point(pos(at)) } else { Target::Entity(target) };
                (sim, caster, aim)
            };
            let label = format!("{profile:?} {name}");
            // A ram that strikes takes its craft with it.
            let fired = |sim: &Sim, id| sim.unit(id).is_none() || sim.specials.has_fleet_ram() || sim.specials.energy_of(id).is_some_and(|e| e < fixed(200));
            let refill = |sim: &mut Sim, id, energy| { let db = sim.content.clone().unwrap(); sim.specials.set_energy(&sim.units, &db, id, fixed(energy)); };

            let (mut sim, caster, aim) = scene(100);
            refill(&mut sim, caster, 1);
            assert!(!rejected(&sim.step(&[cast(0, caster, 0, aim)])), "{label}");
            assert!(!sim.scripted.a1_special_pending(caster), "{label}: spent in reach");
            assert_eq!(sim.unit(caster).unwrap().target, None, "{label}: the move was replaced");
            refill(&mut sim, caster, 200);
            for _ in 0..40 { sim.step(&[]); }
            assert!(!fired(&sim, caster), "{label}: nothing fires later");

            let (mut sim, caster, aim) = scene(900);
            refill(&mut sim, caster, 1);
            assert!(!rejected(&sim.step(&[cast(0, caster, 0, aim)])), "{label}");
            assert!(sim.scripted.a1_special_pending(caster), "{label}: held out of reach");
            assert!(!sim.flies_a_move(caster), "{label}: the special aims it");
            assert!(sim.unit(caster).unwrap().target.is_some_and(|at| at.x > Fixed::ZERO), "{label}: closes in");

            let (mut sim, caster, aim) = scene(100);
            sim.set_system_switch(caster, 1, true);
            sim.step(&[]);
            assert!(!rejected(&sim.step(&[cast(0, caster, 0, aim)])), "{label}");
            for _ in 0..20 { sim.step(&[]); }
            assert!(sim.scripted.a1_special_pending(caster) && !fired(&sim, caster), "{label}: waits");
            sim.set_system_switch(caster, 1, false);
            for _ in 0..20 { sim.step(&[]); }
            assert!(!sim.scripted.a1_special_pending(caster) && fired(&sim, caster), "{label}: fires");
        }
    }
}

/// An alert order drops a special that still waits for its target, in a computer player's craft too (read from the
/// executable, static).
#[test]
fn an_alert_order_drops_a_waiting_special() {
    for (profile, computer) in A2_FAMILY.into_iter().flat_map(|p| [(p, false), (p, true)]) {
        let (mut sim, caster, _) = unready_scene(profile);
        if computer {
            sim.ai_seats = vec![PlayerId(0)];
        }
        let far = spawn(&mut sim, "target", 1, 900);
        sim.step(&[cast(PlayerId::SCRIPT.0, caster, 0, Target::Entity(far))]);
        assert!(sim.scripted.a1_special_pending(caster), "{profile:?}: held out of reach");
        let order = Order::Alert { units: vec![caster], level: crate::command::AlertState::Red };
        sim.step(&[Command { player: PlayerId(0), seq: 1, kind: CommandKind::ScriptOrder(order) }]);
        assert!(!sim.scripted.a1_special_pending(caster), "{profile:?}, computer {computer}");
    }
}

/// A commanded shot asks no sight (read from the executable, static): ordered out of reach at a unit its owner does
/// not see, a terrain artillery craft closes in and fires as soon as it is in reach, as one ordered in reach does.
/// The owner's own press still asks.
#[test]
fn a_scripts_artillery_order_fires_at_a_unit_its_owner_does_not_see() {
    use sta_content::def::{FleetSpecial, FleetSpecialKind};
    for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        for (at, by_script) in [(100, true), (900, true), (100, false)] {
            let effect = A2Effect::FleetOps(FleetSpecial { kind: FleetSpecialKind::TerrainArtillery, cost: [Fixed::ZERO; 4], crew_cost: Fixed::ZERO });
            let mut w = special("barrage", effect, A2Target::Point, true);
            w.fleet_policy.terrain_only = true;
            let mut blind = ship("caster", &["barrage"]);
            blind.sensor = fixed(10);
            let db = ContentDb::builder().profile(profile).features(profile.features())
                .unit(blind).unit(ship("target", &[])).weapon(w).build().unwrap();
            let mut sim = setup(db);
            let caster = spawn(&mut sim, "caster", 0, 0);
            let target = spawn(&mut sim, "target", 1, at);
            sim.step(&[]);
            assert!(!sim.view().visible_to(PlayerId(0)).iter().any(|u| u.id == target), "{profile:?} {at}");
            let order = Order::Special { units: vec![caster], slot: 0, target: Target::Entity(target) };
            let (player, kind) = if by_script { (PlayerId::SCRIPT, CommandKind::ScriptOrder(order)) } else { (PlayerId(0), CommandKind::Order(order)) };
            sim.step(&[Command { player, seq: 0, kind }]);
            let mut fired = false;
            for _ in 0..600 {
                fired |= sim.specials.energy_of(caster).is_some_and(|e| e < fixed(200));
                if fired { break; }
                sim.step(&[]);
            }
            assert_eq!(fired, by_script, "{profile:?} at {at}, script {by_script}");
        }
    }
}

/// A Fleet Operations hook weapon its team cannot pay for names the first lack and does not fire; a paid one fires
/// without a word of the sort.
#[test]
fn a_hook_weapon_the_team_cannot_pay_names_its_lack() {
    use crate::production::afford::Shortfall;
    use sta_content::def::{FleetSpecial, FleetSpecialKind};
    for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let ability = FleetSpecial { kind: FleetSpecialKind::Repair, cost: [fixed(5), Fixed::ZERO, fixed(7), Fixed::ZERO], crew_cost: Fixed::ZERO };
        let db = ContentDb::builder().profile(profile).features(profile.features()).unit(ship("caster", &["mend"]))
            .weapon(special("mend", A2Effect::FleetOps(ability), A2Target::Immediate, false)).build().unwrap();
        for (stock, lack) in [([0, 0, 0, 0], Some(Shortfall::Resource(0))), ([5, 0, 6, 0], Some(Shortfall::Resource(2))), ([5, 0, 7, 0], None)] {
            let mut sim = setup(db.clone());
            let caster = spawn(&mut sim, "caster", 0, 0);
            sim.economy.set_stock(PlayerId(0), stock.map(fixed));
            let events = sim.step(&[cast(0, caster, 0, Target::None)]).events;
            let named = events.iter().find_map(|e| match e { SimEvent::StartRefused { by, shortage } if *by == caster => Some(*shortage), _ => None });
            assert_eq!(named, lack, "{profile:?} {stock:?}");
            assert_eq!(events.iter().any(|e| matches!(e, SimEvent::Fired { .. })), lack.is_none(), "{profile:?} {stock:?}");
        }
        // A craft that tries of its own accord does not say so.
        let mut sim = setup(db.clone());
        let caster = spawn(&mut sim, "caster", 0, 0);
        sim.economy.set_stock(PlayerId(0), [0, 0, 0, 0].map(fixed));
        assert_eq!(sim.order_a2_special(&db, PlayerId(0), caster, 0, Target::None), Some(false), "{profile:?}");
        assert!(!sim.events.iter().any(|e| matches!(e, SimEvent::StartRefused { .. })), "{profile:?}");
    }
}

/// A hook weapon costs its team the authored resources times the team's cost factor, not truncated, and asks for no more
/// than that.
#[test]
fn a_hook_weapon_costs_its_team_the_cost_factor() {
    use sta_content::def::{FleetSpecial, FleetSpecialKind};
    for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let ability = FleetSpecial { kind: FleetSpecialKind::Repair, cost: [fixed(5), Fixed::ZERO, fixed(8), Fixed::ZERO], crew_cost: fixed(3) };
        let db = ContentDb::builder().profile(profile).features(profile.features()).unit(ship("caster", &["mend"]))
            .weapon(special("mend", A2Effect::FleetOps(ability), A2Target::Immediate, false)).build().unwrap();
        // The price is 2.5 dilithium and 4 metal. Half a unit of dilithium may miss in the 4.x hooks
        // ([`crate::production::rules::PriceTest::of_weapon`]); paying then leaves none.
        let cases: &[(i32, Option<f64>)] = match profile {
            Profile::Fo3 => &[(2, None), (3, Some(0.5))],
            _ => &[(1, None), (2, Some(0.0)), (3, Some(0.5))],
        };
        for &(dilithium, left) in cases {
            let paid = left.is_some();
            let mut sim = setup(db.clone());
            sim.economy.set_ai_cost(vec![(PlayerId(0), 0.5f32.to_bits())]);
            let caster = spawn(&mut sim, "caster", 0, 0);
            sim.economy.set_stock(PlayerId(0), [dilithium, 0, 4, 0].map(fixed));
            sim.economy.edit_team_crew(PlayerId(0), fixed(10));
            sim.step(&[cast(0, caster, 0, Target::None)]);
            let left = left.map_or([f64::from(dilithium), 0.0, 4.0, 0.0], |d| [d, 0.0, 0.0, 0.0]);
            assert_eq!(sim.economy.stock_of(PlayerId(0)), left.map(Fixed::from_f64), "{profile:?} {dilithium}");
            assert_eq!(sim.economy.crew_of(PlayerId(0)), Some(fixed(if paid { 7 } else { 10 })), "{profile:?}: the crew is not scaled");
        }
    }
}

/// A ram strikes as soon as its target is in the weapon's reach, the `range` and both class radii, as any other
/// special does (read from the hooks, static): not when the hulls touch.
#[test]
fn a_ram_strikes_at_its_weapons_reach() {
    use sta_content::def::{FleetSpecial, FleetSpecialKind};
    for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let kind = FleetSpecialKind::Ram { probability: Fixed::ONE };
        let mut ram = special("ram", A2Effect::FleetOps(FleetSpecial { kind, cost: [Fixed::ZERO; 4], crew_cost: Fixed::ZERO }), A2Target::Entity, true);
        ram.range = fixed(70);
        let (mut caster, mut target) = (ship("caster", &["ram"]), ship("target", &[]));
        (caster.radius, target.radius) = (fixed(10), fixed(10));
        (caster.build_radius, target.build_radius) = (fixed(30), fixed(100));
        let db = ContentDb::builder().profile(profile).features(profile.features())
            .unit(caster).unit(target).weapon(ram).build().unwrap();
        let mut sim = setup(db);
        let caster = spawn(&mut sim, "caster", 0, 0);
        let target = spawn(&mut sim, "target", 1, 900);
        assert!(!rejected(&sim.step(&[cast(0, caster, 0, Target::Entity(target))])), "{profile:?}");
        let mut last = Fixed::ZERO;
        for _ in 0..1200 {
            let Some(unit) = sim.unit(caster) else { break };
            last = sim.unit(target).unwrap().pos.x - unit.pos.x;
            sim.step(&[]);
        }
        assert!(sim.unit(caster).is_none(), "{profile:?}: the ram struck");
        assert!(last > fixed(190) && last < fixed(210), "{profile:?}: struck from {last:?}, the reach is 200");
    }
}

/// A ram whose target is in reach but outside the weapon's fire arc keeps running, and strikes once it has turned.
#[test]
fn a_ram_runs_on_while_its_target_is_outside_the_fire_arc() {
    use sta_content::def::{FleetSpecial, FleetSpecialKind};
    for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let kind = FleetSpecialKind::Ram { probability: Fixed::ONE };
        let mut ram = special("ram", A2Effect::FleetOps(FleetSpecial { kind, cost: [Fixed::ZERO; 4], crew_cost: Fixed::ZERO }), A2Target::Entity, true);
        ram.custom_arc = Some(sta_content::fire_arcs::CustomArc::new(0.0, 0.0, 40.0, 180.0, false));
        let db = ContentDb::builder().profile(profile).features(profile.features())
            .unit(ship("caster", &["ram"])).unit(ship("target", &[])).weapon(ram).build().unwrap();
        let mut sim = setup(db);
        let caster = spawn(&mut sim, "caster", 0, 0);
        let target = spawn(&mut sim, "target", 1, 900);
        assert!(!rejected(&sim.step(&[cast(0, caster, 0, Target::Entity(target))])), "{profile:?}");
        // The target jumps to the ship's side, well within the reach of 200.
        let at = sim.unit(caster).unwrap().pos;
        sim.unit_mut(target).unwrap().pos = Vec3 { z: at.z + fixed(170), ..at };
        sim.step(&[]);
        assert!(sim.unit(caster).is_some() && sim.specials.has_fleet_ram(), "{profile:?}: the run goes on");
        for _ in 0..600 {
            sim.step(&[]);
        }
        assert!(sim.unit(caster).is_none(), "{profile:?}: the ram struck once it had turned");
    }
}

/// A transwarp drive that is ready but out of reach closes in too, then jumps; a ready ram starts its
/// run at once from any distance.
#[test]
fn a_ready_drive_out_of_reach_closes_in_and_jumps() {
    for profile in A2_FAMILY {
        let mut drive = special("drive", A2Effect::TranswarpDrive { initial: Fixed::ZERO }, A2Target::Point, false);
        drive.base.switch_to_attack = Some(false);
        let db = ContentDb::builder().profile(profile).features(profile.features())
            .unit(ship("caster", &["drive"])).weapon(drive).build().unwrap();
        let mut sim = setup(db);
        let caster = spawn(&mut sim, "caster", 0, 0);
        assert!(!rejected(&sim.step(&[cast(0, caster, 0, Target::Point(pos(700)))])), "{profile:?}");
        assert!(sim.scripted.a1_special_pending(caster), "{profile:?}: held");
        let jumped = (0..900).any(|_| { sim.step(&[]); sim.unit(caster).unwrap().pos == pos(700) });
        assert!(jumped, "{profile:?}");
    }
}

/// A timed hull drain on a craft that cannot die stops at a tenth of its maximum, and lifts a lower hull there, in the
/// whole Armada II family.
#[test]
fn a_hull_drain_leaves_a_craft_that_cannot_die_a_tenth_of_its_hull() {
    for (profile, below) in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4].into_iter().flat_map(|p| [(p, false), (p, true)]) {
        let drain = special("drain", A2Effect::MicroDrain { system: 10, per_second: fixed(40) }, A2Target::Entity, false);
        let db = ContentDb::builder().profile(profile)
            .unit(ship("caster", &["drain"])).unit(ship("target", &[])).weapon(drain)
            .build().unwrap();
        let mut sim = setup(db);
        let caster = spawn(&mut sim, "caster", 0, 0);
        let target = spawn(&mut sim, "target", 1, 50);
        sim.step(&[script_edit(Edit::Immortal(target, true))]);
        let hull = &mut sim.units.get_mut(target).unwrap().hull;
        let floor = hull[1] / fixed(10);
        hull[0] = if below { floor / fixed(2) } else { floor + Fixed::ONE };
        sim.step(&[cast(0, caster, 0, Target::Entity(target))]);
        for _ in 0..6 {
            sim.step(&[]);
        }
        let left = sim.units.get(target).unwrap().hull[0];
        assert!(left >= floor && left < floor + Fixed::ONE, "{profile:?}, below {below}: {left:?} of {floor:?}");
    }
}

/// The four Armada II family games and their hit chance keys on a special weapon: a computer override of launcher class
/// `class` and base chance `chance`, cast at an enemy 50 away. `jammed`: the enemy's sensor scrambler covers it.
/// Returns whether it took hold, the caster's energy, whether the shot flew past the target and whether a second cast at once was refused,
/// and the match's next random number after the cast.
fn rolled_cast(profile: Profile, class: &str, chance: Fixed, jammed: bool) -> (bool, Fixed, [bool; 2], u64) {
    use sta_content::stock_special::{Aura, StockSpecial};
    let mut take = special("take", A2Effect::Stock(StockSpecial::ComputerOverride), A2Target::Entity, false);
    take.launcher = sta_content::ClassLabel::new(class);
    take.refire = 100;
    take.ignore_shot_delay_effects = true;
    take.base.hit_chance = Some(sta_content::Lookup { base: chance, rows: std::iter::empty::<(Arc<str>, Fixed)>().collect() });
    let mut jam = special("jam", A2Effect::Stock(StockSpecial::Aura { effect: Aura::Sensors { fraction: Fixed::ONE }, interval: 1 }), A2Target::Immediate, false);
    (jam.energy_cost, jam.range) = (Fixed::ZERO, fixed(300));
    let mut caster = ship("caster", &["take"]);
    caster.special_energy_rate = Fixed::ZERO;
    let mut wide = ship("target", &["jam"]);
    wide.radius = fixed(20);
    let db = ContentDb::builder().profile(profile).features(profile.features())
        .unit(caster).unit(wide).weapon(take).weapon(jam).build().unwrap();
    let mut sim = setup(db);
    let caster = spawn(&mut sim, "caster", 0, 0);
    let target = spawn(&mut sim, "target", 1, 50);
    if jammed {
        sim.step(&[cast(1, target, 0, Target::None)]);
    } else {
        sim.step(&[]);
    }
    let db = sim.content().unwrap().clone();
    assert_eq!(sim.order_a2_special(&db, PlayerId(0), caster, 0, Target::Entity(target)), Some(true), "{profile:?} {class}: accepted");
    // A hit is told at the target, a miss at the end of the weapon's reach on a line that leaves the target's centre at
    // its radius: 200 long and 20 to the side for every 50 forward.
    let fired = sim.events.iter().find_map(|e| match e {
        SimEvent::Fired { shooter, target, .. } if *shooter == caster => Some(*target),
        _ => None,
    });
    let past = matches!(fired, Some(Target::Point(at)) if (at.x - fixed(185)).abs() < fixed(1));
    assert!(past || fired == Some(Target::Entity(target)), "{profile:?} {class}: {fired:?}");
    let next = sim.rng.clone().next_u64();
    let refused = sim.order_a2_special(&db, PlayerId(0), caster, 0, Target::Entity(target)) == Some(false);
    let took = (0..5).any(|_| !sim.step(&[]).view.appearance.overrides.is_empty());
    (took, sim.specials.energy_of(caster).unwrap(), [past, refused], next)
}

/// A special of the classes that share the weapons' common update can miss: it fires, pays and reloads, and nothing takes
/// hold. The classes with an update of their own always hit.
#[test]
fn an_ordered_special_asks_the_hit_roll_by_its_launcher() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        for (class, rolls) in [("cannon", true), ("launcher", true), ("cannonimp", profile.has_fo_hook()), ("toggleweapon", false)] {
            for (chance, jammed) in [(Fixed::ZERO, false), (Fixed::ONE, true), (Fixed::ONE, false)] {
                let misses = rolls && (chance == Fixed::ZERO || jammed);
                let (took, energy, seen, _) = rolled_cast(profile, class, chance, jammed);
                assert_eq!(took, !misses, "{profile:?} {class}, chance {chance:?}, scrambler {jammed}");
                assert_eq!((energy, seen), (fixed(170), [misses, true]), "{profile:?} {class}: paid and reloading, hit or miss");
            }
        }
    }
}

/// The repair team and the ship copier come through the first game's specials and roll like the others.
#[test]
fn a_repair_team_and_a_ship_copier_can_miss() {
    use sta_content::{A1SpecialDef, A1SpecialKind as Kind};
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        for kind in [Kind::EngineeringTeam, Kind::Gemini] {
            for chance in [Fixed::ZERO, Fixed::ONE] {
                let mut weapon = WeaponDef::new("helper", "cannon", WeaponKind::Projectile);
                weapon.range = fixed(400);
                weapon.energy_cost = fixed(30);
                weapon.refire = 20;
                weapon.initial_shot_delay_modifier = Some(Fixed::ZERO); // ready at once
                weapon.base.hit_chance = Some(sta_content::Lookup { base: chance, rows: std::iter::empty::<(Arc<str>, Fixed)>().collect() });
                weapon.a1_special = Some(A1SpecialDef { duration_ticks: 8, flight_ticks: 1, ..A1SpecialDef::new(kind) });
                let mut sim = setup(ContentDb::builder().profile(profile).features(profile.features())
                    .unit(ship("caster", &["helper"])).unit(ship("target", &[])).weapon(weapon).build().unwrap());
                let caster = spawn(&mut sim, "caster", 0, 0);
                let target = spawn(&mut sim, "target", 0, 150);
                // Not the engines: a target without them is always hit.
                sim.edit_subsystem_damage(target, Subsystem::Sensors, fixed(100));
                let mut events = sim.step(&[cast(0, caster, 0, Target::Entity(target))]).events.to_vec();
                for _ in 0..3 {
                    events.extend(sim.step(&[]).events.iter().cloned());
                }
                let hits = chance == Fixed::ONE;
                let case = format!("{profile:?} {kind:?}, chance {chance:?}");
                let took = match kind {
                    Kind::Gemini => sim.units.iter().count() > 2,
                    _ => sim.subsystem_state(target, Subsystem::Sensors) == Some((true, Fixed::ZERO)),
                };
                assert_eq!(took, hits, "{case}");
                let at = events.iter().find_map(|event| match event {
                    SimEvent::Fired { shooter, target, .. } if *shooter == caster => Some(*target),
                    _ => None,
                });
                assert_eq!(at == Some(Target::Entity(target)), hits, "{case}: {at:?}");
                assert!(at.is_some(), "{case}: fired");
                assert_eq!(sim.specials.energy_of(caster), Some(fixed(170)), "{case}: paid");
                assert_eq!(sim.order_a1_special(&sim.content.clone().unwrap(), PlayerId(0), caster, 0, Target::Entity(target)), Some(false), "{case}: reloading");
            }
        }
    }
}

/// A shot that misses flies past the middle of its target's shape at the class radius: neither the model's circle nor
/// its origin counts.
#[test]
fn a_missed_special_flies_past_at_the_class_radius() {
    for offset in [0, 40] {
        let mut target = ship("target", &[]);
        (target.radius, target.build_radius) = (fixed(90), fixed(30));
        let centre = Vec3 { x: fixed(offset), y: Fixed::ZERO, z: fixed(offset) };
        target.shield_geometry = Some(sta_content::def::ShieldGeometry { centre, axes: Vec3 { x: fixed(30), y: fixed(30), z: fixed(30) } });
        let mut weapon = WeaponDef::new("helper", "cannon", WeaponKind::Projectile);
        weapon.range = fixed(400);
        let db = ContentDb::builder().profile(Profile::Sta2Classic).unit(ship("caster", &["helper"])).unit(target).weapon(weapon.clone()).build().unwrap();
        let mut sim = setup(db);
        let caster = spawn(&mut sim, "caster", 0, 0);
        let target = spawn(&mut sim, "target", 1, 150);
        let caster = sim.units.get(caster).unwrap().clone();
        let at = sim.units.get(target).unwrap();
        let middle = crate::avoid::object_centre(sim.content.as_deref().unwrap(), at);
        assert_eq!(middle != at.pos, offset != 0);
        let m = middle.to_f32();
        let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        for _ in 0..20 {
            let end = sim.past(&caster, &weapon, target).unwrap().to_f32();
            // Seen from the shooter at the origin: how far the flight passes from the middle, level with it.
            let along = dot(end, m);
            let side = (dot(end, end) * dot(m, m) - along * along) * dot(m, m) / (along * along);
            assert!((side - 900.0).abs() < 10.0, "{offset}: {side} {end:?}");
        }
    }
}

/// A centring black hole whose shot misses has no target and opens at its shooter; the shooter is gone either way.
#[test]
fn a_black_hole_that_misses_opens_at_its_shooter() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        for chance in [Fixed::ZERO, Fixed::ONE] {
            let mut hole = scaled_special("centring", false, true);
            hole.launcher = sta_content::ClassLabel::new("cannon");
            hole.base.hit_chance = Some(sta_content::Lookup { base: chance, rows: std::iter::empty::<(Arc<str>, Fixed)>().collect() });
            let mut sim = setup(ContentDb::builder().profile(profile).features(profile.features())
                .unit(ship("caster", &["centring"])).unit(ship("target", &[])).weapon(hole).build().unwrap());
            let caster = spawn(&mut sim, "caster", 0, 0);
            let target = spawn(&mut sim, "target", 1, 150);
            let out = sim.step(&[cast(0, caster, 0, Target::Entity(target))]);
            let rows = &out.view.appearance.scaled_shots;
            assert_eq!(rows.iter().map(|row| row.at.x).collect::<Vec<_>>(), [if chance == Fixed::ZERO { Fixed::ZERO } else { fixed(150) }], "{profile:?} {chance:?}");
            sim.step(&[]);
            assert!(!sim.units.contains(caster), "{profile:?} {chance:?}");
        }
    }
}

/// The engines draw on every roll, also at a chance of one; Roots only below it.
#[test]
fn an_ordered_special_draws_as_its_game_does() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let next = |class, chance| rolled_cast(profile, class, chance, false).3;
        let none = next("toggleweapon", Fixed::ONE);
        assert_eq!(next("cannon", Fixed::ONE) == none, profile == Profile::Fo4, "{profile:?}: a sure hit");
        assert_ne!(next("cannon", Fixed::from_f64(0.5)), none, "{profile:?}: an even chance");
    }
}

/// A special cast at a point asks no roll: the drive with a chance of zero jumps all the same.
#[test]
fn a_special_cast_at_a_point_never_misses() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let mut drive = special("drive", A2Effect::TranswarpDrive { initial: Fixed::ZERO }, A2Target::Point, false);
        drive.launcher = sta_content::ClassLabel::new("launcher");
        drive.base.hit_chance = Some(sta_content::Lookup { base: Fixed::ZERO, rows: std::iter::empty::<(Arc<str>, Fixed)>().collect() });
        drive.a2_special.as_mut().unwrap().flight = 3;
        let mut sim = setup(ContentDb::builder().profile(profile).features(profile.features()).unit(ship("caster", &["drive"])).weapon(drive).build().unwrap());
        let caster = spawn(&mut sim, "caster", 0, 0);
        sim.step(&[cast(0, caster, 0, Target::Point(pos(150)))]);
        for _ in 0..10 {
            sim.step(&[]);
        }
        assert!(sim.units.get(caster).unwrap().pos.x > fixed(100), "{profile:?}");
    }
}

/// A technology assimilation beam takes the first `assimilatable` special in mount order, one that is available to the
/// target and the caster lacks, as a computer player's score for it reckons (Armada II family).
#[test]
fn the_tech_beam_takes_the_first_weapon_available_to_its_target() {
    use sta_content::stock_special::{Beam, StockSpecial};
    let pods = ["pod_a", "pod_b", "pod_c", "pod_d"];
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        for first in 0..pods.len() {
            for listed in [true, false] {
                let mounts: Vec<&str> = (0..pods.len()).map(|i| pods[(first + i) % pods.len()]).collect();
                let beam = special("copy_beam", A2Effect::Stock(StockSpecial::Beam {
                    effect: Beam::TechAssimilation { time: 2 }, drain: Fixed::ZERO, reach: fixed(200),
                }), A2Target::Entity, false);
                let mut cube = ship("carrier", &["copy_beam"]);
                cube.stats.max_extra_weapons = Some(1);
                let mut builder = ContentDb::builder().profile(profile).unit(cube).unit(ship("target", &mounts)).weapon(beam);
                for name in pods {
                    let mut pod = special(name, A2Effect::Damage, A2Target::Entity, false);
                    pod.assimilatable = Some("pod".into());
                    builder = builder.weapon(pod);
                }
                // The first mount waits for a laboratory nobody has, unless `listed`.
                let tree: String = std::iter::once("copy_beam.odf 0\n".to_owned())
                    .chain(mounts.iter().enumerate().map(|(i, name)| {
                        if i == 0 && !listed { format!("{name}.odf 1 laboratory.odf\n") } else { format!("{name}.odf 0\n") }
                    })).collect();
                let db = builder.unit(ship("laboratory", &[])).build().unwrap().with_tech_tree(sta_content::TechTree::parse("fixture.tt", &tree).0);
                let mut sim = setup(db);
                let carrier = spawn(&mut sim, "carrier", 0, 0);
                let target = spawn(&mut sim, "target", 1, 50);
                sim.step(&[cast(0, carrier, 0, Target::Entity(target))]);
                for _ in 0..4 { sim.step(&[]); }
                let taken = sim.content.as_ref().unwrap().key(mounts[usize::from(!listed)]).unwrap();
                assert_eq!(sim.view().a1_specials.assimilated, [(carrier, taken)], "{profile:?} {mounts:?} listed {listed}");
            }
        }
    }
}

/// A shield-sharing technology weapon has something to hand on only while an own craft with room lacks a weapon the
/// donor took.
#[test]
fn technology_is_shared_only_with_a_craft_that_lacks_it() {
    use sta_content::stock_special::{Beam, StockSpecial};
    let beam = special("copy_beam", A2Effect::Stock(StockSpecial::Beam {
        effect: Beam::TechAssimilation { time: 2 }, drain: Fixed::ZERO, reach: fixed(200),
    }), A2Target::Entity, false);
    let mut pod = special("pod", A2Effect::Damage, A2Target::Entity, false);
    pod.assimilatable = Some("pod".into());
    let mut cube = ship("carrier", &["copy_beam"]);
    cube.stats.max_extra_weapons = Some(1);
    let db = ContentDb::builder().profile(Profile::Sta2Classic)
        .unit(cube).unit(ship("target", &["pod"])).weapon(beam).weapon(pod).build().unwrap();
    let mut sim = setup(db);
    let donor = spawn(&mut sim, "carrier", 0, 0);
    let target = spawn(&mut sim, "target", 1, 50);
    let shares = |sim: &Sim| sim.shares_technology(sim.content.as_deref().unwrap(), PlayerId(0), donor);
    spawn(&mut sim, "target", 0, -100);
    assert!(!shares(&sim), "nothing taken yet");
    sim.step(&[cast(0, donor, 0, Target::Entity(target))]);
    for _ in 0..4 { sim.step(&[]); }
    assert!(!shares(&sim), "no other craft has room");
    let other = spawn(&mut sim, "carrier", 0, -50);
    assert!(shares(&sim));
    sim.step(&[cast(0, other, 0, Target::Entity(target))]);
    for _ in 0..4 { sim.step(&[]); }
    assert!(!shares(&sim), "the other one has it by now");
}

/// A repulsion field pushes a craft and hurts it; in the Armada II family it does nothing at all to a station. Before:
/// it did its damage there. Armada I and Native keep that.
#[test]
fn a_repulsion_field_leaves_a_station_alone() {
    use sta_content::stock_special::StockSpecial;
    for profile in Profile::ALL {
        let mut field = special("field", A2Effect::Stock(StockSpecial::Repulsion { force: fixed(60), cone_cos: None }), A2Target::Entity, true);
        field.damage = fixed(20);
        let mut station = ship("station", &[]);
        station.class = sta_content::ClassLabel("starbase".into());
        let db = ContentDb::builder().profile(profile)
            .unit(ship("caster", &["field"])).unit(ship("target", &[])).unit(station).weapon(field).build().unwrap();
        for (name, reached) in [("target", true), ("station", !A2_FAMILY.contains(&profile))] {
            let mut sim = setup(db.clone());
            let caster = spawn(&mut sim, "caster", 0, 0);
            let target = spawn(&mut sim, name, 1, 100);
            let mut hits = 0;
            for tick in 0..30 {
                let order = cast(0, caster, 0, Target::Entity(target));
                let out = sim.step(if tick == 0 { std::slice::from_ref(&order) } else { &[] });
                hits += out.events.iter().filter(|e| matches!(e, SimEvent::Hit { target: hit, .. } if *hit == target)).count();
            }
            assert_eq!(hits, usize::from(reached), "{profile:?} {name}");
            assert_eq!(sim.unit(target).unwrap().pos.x > fixed(100), name == "target", "{profile:?} {name}: pushed");
        }
    }
}
