use std::sync::Arc;

use sta_content::{A2Effect, A2SpecialDef, A2Target, ContentDb, DefRef, Hardpoint, MapDef, MoveStats, Profile, UnitDef, WeaponDef, WeaponKind};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};

use crate::command::{Command, CommandKind, Order, Target};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, WorldSource};

const PROFILES: [Profile; 5] = [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];

fn ship(name: &str, mounts: &[&str]) -> UnitDef {
    let mut u = UnitDef::new(name, "craft");
    u.hardpoints = mounts.iter().map(|&name| Hardpoint { weapon: DefRef::new(name), node: "hp01".into(), arc: None }).collect();
    u.movement = MoveStats::from_f32(100.0, 1.5, 1.6, 1.6, 0.3);
    u.hull = Fixed::from_int(200);
    u.crew = Fixed::from_int(40);
    u.maximum_crew = Some(Fixed::from_int(400));
    u.special_energy_max = Fixed::from_int(500);
    u.system_hit_points = [Fixed::from_int(100); 5];
    u.sensor = Fixed::from_int(400);
    u
}

/// A bore with weapon range 300 and the given `attackRange`.
fn sim(profile: Profile, attack_range: i32) -> (Sim, EntityId, EntityId) {
    let mut bore = WeaponDef::new("bore", "bore", WeaponKind::Beam);
    bore.initial_shot_delay_modifier = Some(Fixed::ZERO); // ready at once
    bore.base.special = Some(true);
    bore.range = Fixed::from_int(300);
    bore.energy_cost = Fixed::ONE;
    bore.a2_special = Some(A2SpecialDef {
        effect: A2Effect::AutoAssimilator { rate: Fixed::ONE, attack_range: Fixed::from_int(attack_range) },
        target: A2Target::Entity, duration: 0, flight: 10_000, max_targets: 1, hit_condition: 0, projectile: false,
    });
    let db = ContentDb::builder().profile(profile).features(profile.features())
        .unit(ship("caster", &["bore"])).unit(ship("target", &[])).weapon(bore).build().unwrap();
    let seat = |p| PlayerSetup { id: PlayerId(p), team: TeamId(p), race: "test".into(), control: Control::Idle };
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 3, content: Arc::new(db), map: Arc::new(MapDef::empty()), options: GameOptions::default(),
        players: vec![seat(0), seat(1)],
    });
    let mut spawn = |name: &str, player: u8, x: i32| {
        let key = sim.content.as_ref().unwrap().key(name).unwrap();
        sim.spawn_def(key, PlayerId(player), Vec3 { x: Fixed::from_int(x), ..Vec3::ZERO }, (Fixed::ONE, Fixed::ZERO)).unwrap()
    };
    let caster = spawn("caster", 0, 0);
    let target = spawn("target", 1, 100);
    (sim, caster, target)
}

fn fire(sim: &mut Sim, caster: EntityId, target: EntityId) {
    sim.step(&[Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(Order::Special {
        units: vec![caster], slot: 0, target: Target::Entity(target),
    }) }]);
}

fn beams(sim: &Sim) -> usize {
    sim.specials.a2.channels.len()
}

fn place(sim: &mut Sim, id: EntityId, x: i32, y: i32) {
    let u = sim.units.get_mut(id).unwrap();
    u.pos = Vec3 { x: Fixed::from_int(x), y: Fixed::from_int(y), z: Fixed::ZERO };
}

#[test]
fn the_bore_drains_while_its_beam_is_within_attack_range() {
    for profile in PROFILES {
        let (mut sim, caster, target) = sim(profile, 150);
        fire(&mut sim, caster, target);
        sim.step(&[]);
        assert_eq!(beams(&sim), 1, "{profile:?}");
        place(&mut sim, target, 150, 0);
        sim.step(&[]);
        assert_eq!(beams(&sim), 1, "{profile:?}: exactly attackRange keeps the beam");
    }
}

#[test]
fn a_bore_beam_longer_than_attack_range_is_destroyed_in_every_game() {
    for profile in PROFILES {
        let (mut sim, caster, target) = sim(profile, 150);
        fire(&mut sim, caster, target);
        sim.step(&[]);
        assert_eq!(beams(&sim), 1, "{profile:?}");
        // Still inside the weapon's range on the plane, but the beam is longer in three dimensions.
        place(&mut sim, target, 120, 100);
        sim.step(&[]);
        assert_eq!(beams(&sim), 0, "{profile:?}: the beam ends past attackRange");
    }
}

#[test]
fn a_bore_without_attack_range_ends_at_once() {
    for profile in PROFILES {
        let (mut sim, caster, target) = sim(profile, 0);
        fire(&mut sim, caster, target);
        sim.step(&[]);
        assert_eq!(beams(&sim), 0, "{profile:?}");
    }
}

/// A stock beam of weapon range 300 cast from a caster to a target, both of bounding radius 20, 100 apart.
fn stock_beam(profile: Profile, effect: sta_content::stock_special::Beam) -> (Sim, EntityId, EntityId) {
    use sta_content::stock_special::StockSpecial;
    let mut ray = WeaponDef::new("ray", "ray", WeaponKind::Beam);
    ray.initial_shot_delay_modifier = Some(Fixed::ZERO); // ready at once
    ray.base.special = Some(true);
    ray.range = Fixed::from_int(300);
    ray.energy_cost = Fixed::ONE;
    ray.a2_special = Some(A2SpecialDef {
        effect: A2Effect::Stock(StockSpecial::Beam { effect, drain: Fixed::ZERO, reach: Fixed::ZERO }),
        target: A2Target::Entity, duration: 10_000, flight: 10_000, max_targets: 1, hit_condition: 0, projectile: false,
    });
    let sized = |mut u: UnitDef| {
        u.radius = Fixed::from_int(20);
        u
    };
    let mut caster = sized(ship("caster", &["ray"]));
    caster.stats.max_extra_weapons = Some(1);
    caster.miner = true;
    caster.max_dilithium = Fixed::from_int(10_000);
    caster.max_biomatter = Some(Fixed::from_int(10_000));
    let mut target = sized(ship("target", &[]));
    target.hull = Fixed::from_int(10_000);
    // The accelerated plasma beam takes an enemy producer planet only.
    if matches!(effect, sta_content::stock_special::Beam::PlasmaCannon { .. }) {
        target.planet_role = Some(sta_content::PlanetRole::Producer);
    }
    let db = ContentDb::builder().profile(profile).features(profile.features())
        .unit(caster).unit(target).weapon(ray).build().unwrap();
    let seat = |p| PlayerSetup { id: PlayerId(p), team: TeamId(p), race: "test".into(), control: Control::Idle };
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 3, content: Arc::new(db), map: Arc::new(MapDef::empty()), options: GameOptions::default(),
        players: vec![seat(0), seat(1)],
    });
    let mut spawn = |name: &str, player: u8, x: i32| {
        let key = sim.content.as_ref().unwrap().key(name).unwrap();
        sim.spawn_def(key, PlayerId(player), Vec3 { x: Fixed::from_int(x), ..Vec3::ZERO }, (Fixed::ONE, Fixed::ZERO)).unwrap()
    };
    let caster = spawn("caster", 0, 0);
    let target = spawn("target", 1, 100);
    fire(&mut sim, caster, target);
    sim.step(&[]);
    assert_eq!(beams(&sim), 1, "{profile:?} {effect:?}: the beam holds at 100");
    (sim, caster, target)
}

const A2_PROFILES: [Profile; 4] = [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];

/// The tech assimilation, shield disruptor, resource extraction and accelerated plasma beams end once the gap
/// between the two bounding spheres passes their class's multiple of the weapon range, and hold inside it
/// (before: they ended at the weapon range, centre to centre).
#[test]
fn stock_beams_break_past_their_class_multiple_of_the_weapon_range_edge_to_edge() {
    use sta_content::stock_special::Beam;
    let z = Fixed::ZERO;
    // Centre distances: (holds, breaks). Radii 20 + 20; range 300 gives 399 (1.33) or 450 (1.5) edge to edge.
    for (effect, holds, breaks) in [
        (Beam::TechAssimilation { time: 10_000 }, 430, 450),
        (Beam::ShieldDisruptor, 430, 450),
        (Beam::ResourceExtraction { rate: Fixed::ONE, conversion: Fixed::ONE, interval: 1 }, 430, 450),
        (Beam::PlasmaCannon { crew: z, civilians: z }, 480, 500),
    ] {
        for profile in A2_PROFILES {
            let (mut sim, _, target) = stock_beam(profile, effect);
            place(&mut sim, target, holds, 0);
            sim.step(&[]);
            assert_eq!(beams(&sim), 1, "{profile:?} {effect:?}: holds at {holds}");
            place(&mut sim, target, breaks, 0);
            sim.step(&[]);
            assert_eq!(beams(&sim), 0, "{profile:?} {effect:?}: ends at {breaks}");
        }
    }
}

/// The gap is three-dimensional: height counts towards the break.
#[test]
fn a_stock_beam_break_counts_height() {
    for profile in A2_PROFILES {
        let (mut sim, _, target) = stock_beam(profile, sta_content::stock_special::Beam::ShieldDisruptor);
        // 400 apart flat (360 edge to edge) holds; 200 higher it is about 447 apart (407 edge to edge).
        place(&mut sim, target, 400, 0);
        sim.step(&[]);
        assert_eq!(beams(&sim), 1, "{profile:?}");
        place(&mut sim, target, 400, 200);
        sim.step(&[]);
        assert_eq!(beams(&sim), 0, "{profile:?}");
    }
}

/// The psionic and clairvoyant beams have no distance break (nor has the colony beam, which needs a
/// populated planet this fixture does not build).
#[test]
fn psionic_and_clairvoyant_beams_never_end_on_distance() {
    use sta_content::stock_special::Beam;
    for effect in [Beam::PsionicDisruption, Beam::ClairvoyantLink] {
        for profile in A2_PROFILES {
            let (mut sim, _, target) = stock_beam(profile, effect);
            place(&mut sim, target, 5_000, 0);
            for _ in 0..3 {
                sim.step(&[]);
            }
            assert_eq!(beams(&sim), 1, "{profile:?} {effect:?}");
        }
    }
}

/// A clairvoyant link's target carries a view row while the link runs, for its shield bubble; none once it ends.
#[test]
fn a_clairvoyant_links_target_has_a_view_row_while_the_link_runs() {
    use crate::specials::StatusKind;
    use sta_content::stock_special::Beam;
    for profile in A2_PROFILES {
        let (mut sim, caster, target) = stock_beam(profile, Beam::ClairvoyantLink);
        let rows = |out: &crate::TickOutput| -> Vec<(EntityId, StatusKind)> {
            out.view.a1_specials.statuses.iter().filter(|s| s.kind == StatusKind::ClairvoyantLink).map(|s| (s.unit, s.kind)).collect()
        };
        assert_eq!(rows(&sim.step(&[])), [(target, StatusKind::ClairvoyantLink)], "{profile:?}: on the target only");
        assert!(!rows(&sim.step(&[])).iter().any(|r| r.0 == caster), "{profile:?}");
        sim.specials.a2.channels.clear();
        assert!(rows(&sim.step(&[])).is_empty(), "{profile:?}: the link ended");
    }
    // Another stock beam draws no link bubble.
    let (mut sim, _, _) = stock_beam(Profile::Fo4, Beam::PsionicDisruption);
    assert!(sim.step(&[]).view.a1_specials.statuses.iter().all(|s| s.kind != StatusKind::ClairvoyantLink));
}

/// A psionic disruption's target carries a view row while the beam works on it, for its model; none once it ends.
#[test]
fn a_psionic_disruptions_target_has_a_view_row_while_it_runs() {
    use crate::specials::StatusKind;
    use sta_content::stock_special::Beam;
    for profile in A2_PROFILES {
        let (mut sim, caster, target) = stock_beam(profile, Beam::PsionicDisruption);
        let weapon = sim.content().unwrap().key("ray").unwrap();
        let rows = |out: &crate::TickOutput| -> Vec<(EntityId, StatusKind)> {
            out.view.a1_specials.statuses.iter().filter(|s| matches!(s.kind, StatusKind::Held { .. })).map(|s| (s.unit, s.kind)).collect()
        };
        assert_eq!(rows(&sim.step(&[])), [(target, StatusKind::Held { weapon, source: caster })], "{profile:?}");
        sim.specials.a2.channels.clear();
        assert!(rows(&sim.step(&[])).is_empty(), "{profile:?}: the beam ended");
    }
    let (mut sim, _, _) = stock_beam(Profile::Fo4, Beam::ClairvoyantLink);
    assert!(!sim.step(&[]).view.a1_specials.statuses.iter().any(|s| matches!(s.kind, StatusKind::Held { .. })), "another beam has none");
}

/// A tractor of weapon range 300 and tow distance 50, cast at a target 200 away whose engines are off.
fn tractor(profile: Profile) -> (Sim, EntityId, EntityId) {
    tractor_with_life(profile, 10_000)
}

fn tractor_with_life(profile: Profile, life: sta_core::Tick) -> (Sim, EntityId, EntityId) {
    tractor_beside(profile, life, &[], &[])
}

/// [`tractor_with_life`] on a map with `regions` of the classes `fields`.
fn tractor_beside(profile: Profile, life: sta_core::Tick, fields: &[UnitDef], regions: &[sta_content::Region]) -> (Sim, EntityId, EntityId) {
    let mut beam = WeaponDef::new("tractor", "tractor_bm", WeaponKind::Beam);
    beam.initial_shot_delay_modifier = Some(Fixed::ZERO); // ready at once
    beam.base.special = Some(true);
    beam.range = Fixed::from_int(300);
    beam.a2_special = Some(A2SpecialDef {
        effect: A2Effect::TractorBeam(Fixed::from_int(50)),
        target: A2Target::Entity, duration: 0, flight: life, max_targets: 1, hit_condition: 0, projectile: false,
    });
    let db = fields.iter().cloned().fold(ContentDb::builder().profile(profile).features(profile.features()), |db, field| db.unit(field))
        .unit(ship("caster", &["tractor"])).unit(ship("target", &[])).weapon(beam).build().unwrap();
    let mut map = MapDef::empty();
    map.regions = regions.to_vec();
    let seat = |p| PlayerSetup { id: PlayerId(p), team: TeamId(p), race: "test".into(), control: Control::Idle };
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 3, content: Arc::new(db), map: Arc::new(map), options: GameOptions::default(),
        players: vec![seat(0), seat(1)],
    });
    let mut spawn = |name: &str, player: u8, x: i32| {
        let key = sim.content.as_ref().unwrap().key(name).unwrap();
        sim.spawn_def(key, PlayerId(player), Vec3 { x: Fixed::from_int(x), ..Vec3::ZERO }, (Fixed::ONE, Fixed::ZERO)).unwrap()
    };
    let caster = spawn("caster", 0, 0);
    let target = spawn("target", 1, 200);
    sim.step(&[Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(
        crate::command::Edit::Subsystem(target, crate::command::Subsystem::Engines, false)) }]);
    fire(&mut sim, caster, target);
    sim.step(&[]);
    assert_eq!(beams(&sim), 1, "{profile:?}: the tow holds");
    (sim, caster, target)
}

/// A nebula that switches weapons off ends a running tow in the whole Armada II family: switching the weapons off
/// triggers every weapon that is on, and a tractor's trigger switches it off (read from the executables, static; measured on stock Armada II).
/// Once out of the nebula the tow does not start again by itself.
#[test]
fn a_weapons_nebula_ends_a_tow_for_good() {
    let nebula = crate::nebula::tests::nebula("no_weapons", "craft_speed_coefficient = 1\ndisableWeapons = 1\n");
    let harmless = crate::nebula::tests::nebula("calm", "craft_speed_coefficient = 1\n");
    for profile in PROFILES.into_iter().filter(|p| p.is_armada2()) {
        for (kind, held) in [("no_weapons", false), ("calm", true)] {
            let (mut sim, caster, target) = tractor_beside(profile, 10_000, &[nebula.clone(), harmless.clone()], &[
                crate::nebula::tests::neb(kind, Vec3 { x: Fixed::ZERO, y: Fixed::ZERO, z: Fixed::from_int(1000) }, 100),
            ]);
            let enter = |sim: &mut Sim, z: i32| for (id, x) in [(caster, 0), (target, 200)] {
                sim.units.get_mut(id).unwrap().pos = Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::from_int(z) };
            };
            enter(&mut sim, 1000);
            for _ in 0..3 {
                sim.step(&[]);
            }
            assert_eq!(beams(&sim), usize::from(held), "{profile:?}: inside {kind}");
            enter(&mut sim, 0);
            for _ in 0..3 * sta_core::TICK_HZ {
                sim.step(&[]);
            }
            assert_eq!(beams(&sim), usize::from(held), "{profile:?}: out of {kind}");
        }
    }
}

/// Every game tows in three dimensions at the distance beyond `targetRange` per second (before: the Armada II
/// family snapped the target on the plane to the tow distance at once).
#[test]
fn a_tractor_tows_in_three_dimensions_at_the_excess_distance_per_second_in_every_game() {
    use crate::combat::ordnance_motion::{difference, length};
    for profile in PROFILES {
        let (mut sim, caster, target) = tractor(profile);
        place(&mut sim, target, 300, 400);
        let from = sim.units.get(caster).unwrap().pos;
        sim.step(&[]);
        let pos = sim.units.get(target).unwrap().pos;
        // 500 apart, 450 beyond the tow distance: a tick's share of 450 toward the caster.
        let gone = Fixed::from_int(500) - length(difference(pos, from));
        let step = Fixed::from_int(450) / Fixed::from_int(sta_core::TICK_HZ as i32);
        assert!((gone - step).abs() < Fixed::from_f64(0.01), "{profile:?}: moved {gone:?}, not {step:?}");
        assert!(pos.y < Fixed::from_int(400), "{profile:?}: height counts");
        assert_eq!(beams(&sim), 1, "{profile:?}");
    }
}

/// A tow runs past its ordnance's `lifeSpan` in every game and ends when the target's engines work
/// again or when the player switches the weapon off (before: at the `lifeSpan`).
#[test]
fn a_tow_has_no_time_limit_and_ends_with_the_targets_engines_or_the_weapon() {
    for profile in PROFILES {
        let (mut sim, caster, target) = tractor_with_life(profile, 5);
        for _ in 0..100 {
            sim.step(&[]);
        }
        assert_eq!(beams(&sim), 1, "{profile:?}: past its life");
        let mut off = sim.clone();
        off.step(&[Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(Order::Special {
            units: vec![caster], slot: 0, target: Target::None,
        }) }]);
        assert_eq!(beams(&off), 0, "{profile:?}: switched off");
        sim.step(&[Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(
            crate::command::Edit::Subsystem(target, crate::command::Subsystem::Engines, true)) }]);
        sim.step(&[]);
        assert_eq!(beams(&sim), 0, "{profile:?}: engines back");
    }
}

#[test]
fn armada_one_tractor_replaces_unpowered_drift_without_accelerating_the_wreck() {
    let (mut sim, _, target) = tractor(Profile::Sta1Classic);
    // An engine-disabled craft can coast opposite its heading. Cancelling only
    // the scalar speed leaves the residual vector to double on each new pull.
    let wreck = sim.units.get_mut(target).unwrap();
    sim.black_hole_drift.set_velocity(wreck, Vec3 { x: -Fixed::ONE, ..Vec3::ZERO });
    for _ in 0..60 {
        sim.step(&[]);
        let wreck = sim.units.get(target).unwrap();
        assert_eq!(sim.black_hole_drift.velocity(wreck), Vec3::ZERO);
        assert!(wreck.pos.x >= Fixed::from_int(50));
        assert_eq!(beams(&sim), 1);
    }
}

/// A tractor beam ends once the centres are more than two and a half weapon ranges apart, in three dimensions
/// (before: the Armada II family ended it at the weapon range on the plane).
#[test]
fn a_tractor_beam_breaks_past_its_multiple_of_the_weapon_range() {
    for profile in PROFILES {
        let (mut sim, _, target) = tractor(profile);
        place(&mut sim, target, 600, 300);
        sim.step(&[]);
        assert_eq!(beams(&sim), 1, "{profile:?}: about 670 apart holds");
        place(&mut sim, target, 700, 400);
        sim.step(&[]);
        assert_eq!(beams(&sim), 0, "{profile:?}: about 806 apart ends");
    }
}

/// Armada II family (read from the executable, static): a stock cloak's engage ends the craft's
/// sustained beam, also inside an allied cloak enhancer, whose open gates would otherwise let it
/// run on. Invented values.
#[test]
fn a_cloak_engage_ends_the_casters_sustained_beam() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::Fo4] {
        let mut bore = WeaponDef::new("bore", "bore", WeaponKind::Beam);
        bore.initial_shot_delay_modifier = Some(Fixed::ZERO); // ready at once
        bore.base.special = Some(true);
        bore.range = Fixed::from_int(300);
        bore.energy_cost = Fixed::ONE;
        bore.a2_special = Some(A2SpecialDef {
            effect: A2Effect::AutoAssimilator { rate: Fixed::ONE, attack_range: Fixed::from_int(300) },
            target: A2Target::Entity, duration: 0, flight: 10_000, max_targets: 1, hit_condition: 0, projectile: false,
        });
        let mut device = WeaponDef::new("cloak", "cloakingdevice", WeaponKind::Beam);
        device.effect_ticks = 30;
        device.disable_weapons = true;
        let mut aura = WeaponDef::new("aura", "aura", WeaponKind::Beam);
        aura.initial_shot_delay_modifier = Some(Fixed::ZERO); // ready at once
        aura.base.special = Some(true);
        aura.range = Fixed::from_int(300);
        aura.a2_special = Some(A2SpecialDef {
            effect: A2Effect::Stock(sta_content::stock_special::StockSpecial::Aura { effect: sta_content::stock_special::Aura::Cloak, interval: 1 }),
            target: A2Target::Immediate, duration: 1000, flight: 100, max_targets: 1, hit_condition: 0, projectile: false,
        });
        let db = ContentDb::builder().profile(profile).features(profile.features())
            .unit(ship("caster", &["bore", "cloak"])).unit(ship("booster", &["aura"])).unit(ship("target", &[]))
            .weapon(bore).weapon(device).weapon(aura).build().unwrap();
        let seat = |p| PlayerSetup { id: PlayerId(p), team: TeamId(p), race: "test".into(), control: Control::Idle };
        let mut sim = Sim::from_setup(&GameSetup {
            seed: 3, content: Arc::new(db), map: Arc::new(MapDef::empty()), options: GameOptions::default(),
            players: vec![seat(0), seat(1)],
        });
        let mut spawn = |name: &str, player: u8, x: i32| {
            let key = sim.content.as_ref().unwrap().key(name).unwrap();
            sim.spawn_def(key, PlayerId(player), Vec3 { x: Fixed::from_int(x), ..Vec3::ZERO }, (Fixed::ONE, Fixed::ZERO)).unwrap()
        };
        let caster = spawn("caster", 0, 0);
        let target = spawn("target", 1, 100);
        let booster = spawn("booster", 0, -50);
        sim.step(&[Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(Order::Special { units: vec![booster], slot: 0, target: Target::None }) }]);
        assert_eq!(sim.view().a1_specials.cloak_enhanced, [caster], "{profile:?}: inside the enhancer");
        fire(&mut sim, caster, target);
        sim.step(&[]);
        assert_eq!(beams(&sim), 1, "{profile:?}");
        sim.step(&[Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(Order::Cloak { units: vec![caster], on: true }) }]);
        assert_eq!(beams(&sim), 0, "{profile:?}: the engage ended it");
    }
}

/// A bore that may take two targets in turn: `toggle` as asked, targets at 100 and at `far`.
fn refire_sim(profile: Profile, toggle: bool, far: i32) -> (Sim, EntityId, EntityId, EntityId) {
    refire_sim_with(profile, toggle, far, false)
}

/// [`refire_sim`], the bore with `forceInvalidateTarget` as asked.
fn refire_sim_with(profile: Profile, toggle: bool, far: i32, invalidate: bool) -> (Sim, EntityId, EntityId, EntityId) {
    let mut bore = WeaponDef::new("bore", "bore", WeaponKind::Beam);
    bore.initial_shot_delay_modifier = Some(Fixed::ZERO); // ready at once
    bore.base.special = Some(true);
    bore.range = Fixed::from_int(300);
    bore.energy_cost = Fixed::ONE;
    bore.toggle = toggle;
    bore.base.force_invalidate_target = invalidate.then_some(true);
    bore.a2_special = Some(A2SpecialDef {
        effect: A2Effect::AutoAssimilator { rate: Fixed::ONE, attack_range: Fixed::from_int(1000) },
        target: A2Target::Entity, duration: 0, flight: 10_000, max_targets: 1, hit_condition: 0, projectile: false,
    });
    let db = ContentDb::builder().profile(profile).features(profile.features())
        .unit(ship("caster", &["bore"])).unit(ship("target", &[])).weapon(bore).build().unwrap();
    let seat = |p| PlayerSetup { id: PlayerId(p), team: TeamId(p), race: "test".into(), control: Control::Idle };
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 3, content: Arc::new(db), map: Arc::new(MapDef::empty()), options: GameOptions::default(),
        players: vec![seat(0), seat(1)],
    });
    let mut spawn = |name: &str, player: u8, x: i32, z: i32| {
        let key = sim.content.as_ref().unwrap().key(name).unwrap();
        sim.spawn_def(key, PlayerId(player), Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::from_int(z) }, (Fixed::ONE, Fixed::ZERO)).unwrap()
    };
    let caster = spawn("caster", 0, 0, 0);
    let first = spawn("target", 1, 100, 0);
    let second = spawn("target", 1, 0, far);
    (sim, caster, first, second)
}

fn beam_targets(sim: &Sim) -> Vec<EntityId> {
    sim.specials.a2.channels.iter().map(|c| c.target).collect()
}

/// Armada II family: an active `toggle` special that needs a target, ordered at a target in
/// reach again, is switched off: the switch-off and the new shot cancel out (read from the
/// executable, static). Without `toggle`, and in Native, the running beam keeps its target and
/// the order is refused.
#[test]
fn an_active_toggle_beam_ordered_at_a_target_in_reach_is_switched_off() {
    for profile in PROFILES.into_iter().filter(|p| p.is_armada2()) {
        for again in [false, true] {
            let (mut sim, caster, first, second) = refire_sim(profile, true, 120);
            fire(&mut sim, caster, first);
            sim.step(&[]);
            assert_eq!(beam_targets(&sim), [first], "{profile:?}");
            fire(&mut sim, caster, if again { first } else { second });
            sim.step(&[]);
            assert_eq!(beam_targets(&sim), [], "{profile:?}, same target {again}: switched off");
        }
    }
    for (profile, toggle) in [(Profile::Fo4, false), (Profile::Native, true)] {
        let (mut sim, caster, first, second) = refire_sim(profile, toggle, 120);
        fire(&mut sim, caster, first);
        sim.step(&[]);
        assert_eq!(beam_targets(&sim), [first], "{profile:?}");
        fire(&mut sim, caster, second);
        assert_eq!(beam_targets(&sim), [first], "{profile:?} toggle {toggle}: the running beam keeps its target");
    }
}

/// Out of reach, the switched-off special is fired anew at the new target once the craft has
/// closed in (read from the executable, static).
#[test]
fn an_active_toggle_beam_ordered_at_a_target_out_of_reach_closes_in_and_fires_at_it() {
    for profile in PROFILES.into_iter().filter(|p| p.is_armada2()) {
        let (mut sim, caster, first, second) = refire_sim(profile, true, 450);
        fire(&mut sim, caster, first);
        sim.step(&[]);
        assert_eq!(beam_targets(&sim), [first], "{profile:?}");
        fire(&mut sim, caster, second);
        assert_eq!(beam_targets(&sim), [], "{profile:?}: switched off at the order");
        assert!(sim.scripted.a1_special_pending(caster), "{profile:?}: held, cooling {:?}", sim.specials.a2.cooling);
        let mut ticks = 0;
        while beam_targets(&sim).is_empty() && ticks < 30 * 30 {
            sim.step(&[]);
            ticks += 1;
        }
        assert_eq!(beam_targets(&sim), [second], "{profile:?}: fires at the new target on arrival");
    }
}

/// A commanded special of `forceInvalidateTarget` ordnance marks its target for the caster's team as soon as the
/// cast was tried: also when the order only switched the running beam off, and when it was spent on a weapon that is
/// not ready (read from the executable, static). The mark lasts for the update of the order.
#[test]
fn a_tried_cast_marks_its_target_invalid_whether_a_shot_leaves_or_not() {
    for profile in PROFILES.into_iter().filter(|p| p.is_armada2()) {
        let (mut sim, caster, first, _) = refire_sim_with(profile, true, 120, true);
        let db = sim.content.clone().unwrap();
        fire(&mut sim, caster, first);
        assert!(sim.invalid_targets.marked(first, PlayerId(0)), "{profile:?}: the cast marks its target");
        sim.invalid_targets.clear_team(first, PlayerId(0));
        sim.after_toggle_switch_off(&db, (PlayerId(0), 0), caster, 0, Target::Entity(first));
        assert!(sim.invalid_targets.marked(first, PlayerId(0)), "{profile:?}: so does the switch-off");
        sim.invalid_targets.clear_team(first, PlayerId(0));
        sim.after_unfired_special(&db, (PlayerId(0), 0), caster, 0, Target::Entity(first));
        assert!(sim.invalid_targets.marked(first, PlayerId(0)), "{profile:?}: and the order spent without a shot");
        assert!(!sim.invalid_targets.marked(first, PlayerId(1)), "{profile:?}: for the caster's team only");
    }
}

/// A shield inversion of 10 points a tick on a target with 25 shield points: two whole ticks drain, then the
/// 5 left do not cover a tick, so nothing more is taken and the beam ends (before: the last 5 were drained).
/// Armada II family, read from the executables, static. Invented values.
#[test]
fn shield_inversion_drains_only_while_the_targets_shields_cover_the_whole_tick() {
    use sta_core::TICK_HZ;
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let mut beam = WeaponDef::new("invert", "inversion_bm", WeaponKind::Beam);
        beam.initial_shot_delay_modifier = Some(Fixed::ZERO); // ready at once
        beam.base.special = Some(true);
        beam.range = Fixed::from_int(300);
        beam.a2_special = Some(A2SpecialDef {
            effect: A2Effect::ShieldInversion(Fixed::from_int(10 * TICK_HZ as i32)),
            target: A2Target::Entity, duration: 0, flight: 10_000, max_targets: 1, hit_condition: 0, projectile: false,
        });
        let mut shielded = ship("target", &[]);
        shielded.shields.max = Fixed::from_int(100);
        let mut owner = ship("caster", &["invert"]);
        owner.shields.max = Fixed::from_int(100);
        let db = ContentDb::builder().profile(profile).features(profile.features())
            .unit(owner).unit(shielded).weapon(beam).build().unwrap();
        let seat = |p| PlayerSetup { id: PlayerId(p), team: TeamId(p), race: "test".into(), control: Control::Idle };
        let mut sim = Sim::from_setup(&GameSetup {
            seed: 3, content: Arc::new(db), map: Arc::new(MapDef::empty()), options: GameOptions::default(),
            players: vec![seat(0), seat(1)],
        });
        let mut spawn = |name: &str, player: u8, x: i32| {
            let key = sim.content.as_ref().unwrap().key(name).unwrap();
            sim.spawn_def(key, PlayerId(player), Vec3 { x: Fixed::from_int(x), ..Vec3::ZERO }, (Fixed::ONE, Fixed::ZERO)).unwrap()
        };
        let caster = spawn("caster", 0, 0);
        let target = spawn("target", 1, 100);
        sim.units.get_mut(caster).unwrap().shields.now[0] = Fixed::ZERO;
        sim.units.get_mut(target).unwrap().shields.now[0] = Fixed::from_int(25);
        fire(&mut sim, caster, target);
        let target_shields = |sim: &Sim| sim.units.get(target).unwrap().shields.now[0];
        for _ in 0..4 {
            if beams(&sim) == 0 {
                break;
            }
            sim.step(&[]);
        }
        assert_eq!(beams(&sim), 0, "{profile:?}: the beam ends once a tick is not covered");
        let left = target_shields(&sim);
        assert!(left == Fixed::from_int(5), "{profile:?}: whole ticks only, 5 stay, not {left:?}");
        let taken = sim.units.get(caster).unwrap().shields.now[0];
        assert_eq!(taken, Fixed::from_int(20), "{profile:?}: the owner gains what was drained");
    }
}

/// [`refire_sim`] with the bore of the sustained-beam weapon class (`toggleweapon`), `toggle` on,
/// and a shot timer of `refire` ticks.
fn guarded_sim(profile: Profile, refire: u32) -> (Sim, EntityId, EntityId) {
    let (sim, caster, first, _) = refire_sim(profile, true, 120);
    let mut db = (**sim.content.as_ref().unwrap()).clone();
    let mut bore = db.weapons().find(|w| w.odf == "bore").unwrap().clone();
    // As the parser leaves a launcher with an ordnance: `class` is the ordnance's.
    (bore.launcher, bore.class) = (sta_content::ClassLabel::new("toggleweapon"), sta_content::ClassLabel::new("phaser"));
    bore.refire = refire.into();
    let mut b = ContentDb::builder().profile(profile).features(profile.features());
    for u in db.units().cloned() {
        b = b.unit(u);
    }
    db = b.weapon(bore).build().unwrap();
    let seat = |p| PlayerSetup { id: PlayerId(p), team: TeamId(p), race: "test".into(), control: Control::Idle };
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 3, content: Arc::new(db), map: Arc::new(MapDef::empty()), options: GameOptions::default(),
        players: vec![seat(0), seat(1)],
    });
    let mut spawn = |name: &str, player: u8, x: i32| {
        let key = sim.content.as_ref().unwrap().key(name).unwrap();
        sim.spawn_def(key, PlayerId(player), Vec3 { x: Fixed::from_int(x), ..Vec3::ZERO }, (Fixed::ONE, Fixed::ZERO)).unwrap()
    };
    let (c, f) = (spawn("caster", 0, 0), spawn("target", 1, 100));
    assert_eq!((c, f), (caster, first));
    // A full crew: a weakened one would stretch the shot timer (crew factor).
    let crew = sim.units.get(caster).unwrap().crew.unwrap()[1];
    sim.units.get_mut(caster).unwrap().crew = Some([crew, crew]);
    (sim, caster, first)
}

fn switch_off(sim: &mut Sim, caster: EntityId) {
    sim.step(&[Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(Order::Special {
        units: vec![caster], slot: 0, target: Target::None,
    }) }]);
}

/// Armada II family: a sustained beam ignores a switch-off order, untargeted or a targeted
/// repeat in reach, while the shot timer its switch-on reloaded still runs (read from the
/// executable, static).
#[test]
fn beam_switch_off_is_ignored_while_its_reload_runs() {
    for profile in PROFILES.into_iter().filter(|p| p.is_armada2()) {
        let (mut sim, caster, target) = guarded_sim(profile, 60);
        fire(&mut sim, caster, target);
        sim.step(&[]);
        assert_eq!(beam_targets(&sim), [target], "{profile:?}");
        switch_off(&mut sim, caster);
        assert_eq!(beam_targets(&sim), [target], "{profile:?}: untargeted switch-off dropped");
        fire(&mut sim, caster, target);
        assert_eq!(beam_targets(&sim), [target], "{profile:?}: targeted repeat dropped");
        assert!(!sim.scripted.a1_special_pending(caster), "{profile:?}: the order is spent, not held");
    }
}

/// Once the shot timer has run out, a switch-off ends the beam; switching off does not reload
/// it (read from the executable, static).
#[test]
fn beam_switch_off_after_reload_ends_it() {
    for profile in PROFILES.into_iter().filter(|p| p.is_armada2()) {
        let (mut sim, caster, target) = guarded_sim(profile, 60);
        fire(&mut sim, caster, target);
        for _ in 0..61 {
            sim.step(&[]);
        }
        assert_eq!(beam_targets(&sim), [target], "{profile:?}");
        switch_off(&mut sim, caster);
        assert_eq!(beam_targets(&sim), [], "{profile:?}: switched off once the reload ran out");
    }
}

/// Steps until `caster` holds no special order (at most 30 seconds); returns the ticks taken.
fn until_spent(sim: &mut Sim, caster: EntityId) -> u64 {
    let mut ticks = 0;
    while sim.scripted.a1_special_pending(caster) && ticks < 30 * 30 {
        sim.step(&[]);
        ticks += 1;
    }
    assert!(!sim.scripted.a1_special_pending(caster), "the held order is spent on arrival");
    ticks
}

/// Out of reach, a targeted repeat whose switch-off the shot timer dropped keeps the order: the
/// craft closes in and, in reach, triggers the running beam once more. That trigger switches it
/// off when the timer has run out by then and is dropped otherwise; either way the order is spent
/// and the new target is not fired at (read from the executable, static).
#[test]
fn a_dropped_switch_off_out_of_reach_closes_in_and_tries_again_on_arrival() {
    for profile in PROFILES.into_iter().filter(|p| p.is_armada2()) {
        for refire in [20, 600] {
            let (mut sim, caster, first) = guarded_sim(profile, refire);
            let key = sim.content.as_ref().unwrap().key("target").unwrap();
            let far = sim.spawn_def(key, PlayerId(1), Vec3 { z: Fixed::from_int(450), ..Vec3::ZERO }, (Fixed::ONE, Fixed::ZERO)).unwrap();
            fire(&mut sim, caster, first);
            sim.step(&[]);
            let reloaded = sim.specials.a2.cooling.iter().find(|r| (r.0, r.1) == (caster, 0)).unwrap().2;
            fire(&mut sim, caster, far);
            assert_eq!(beam_targets(&sim), [first], "{profile:?}: switch-off dropped");
            assert!(sim.scripted.a1_special_pending(caster), "{profile:?}: held");
            until_spent(&mut sim, caster);
            let expected: &[EntityId] = if sim.clock > reloaded { &[] } else { &[first] };
            assert_eq!(beam_targets(&sim), expected, "{profile:?}, reload {refire}: tried once on arrival");
            assert!(refire == 20 || !expected.is_empty(), "{profile:?}: a long reload still runs on arrival");
            assert!(refire == 600 || expected.is_empty(), "{profile:?}: a short reload has run out on arrival");
        }
    }
}

/// Out of reach, an order that switched the beam off is held even when the special cannot fire
/// now (here: no special energy left); on arrival it is spent without a shot (read from the
/// executable, static).
#[test]
fn an_unready_switch_off_out_of_reach_is_held_and_spent_on_arrival() {
    for profile in PROFILES.into_iter().filter(|p| p.is_armada2()) {
        let (mut sim, caster, first, second) = refire_sim(profile, true, 450);
        fire(&mut sim, caster, first);
        sim.step(&[]);
        let db = sim.content.clone().unwrap();
        assert!(sim.specials.set_energy(&sim.units, &db, caster, Fixed::ZERO), "{profile:?}");
        fire(&mut sim, caster, second);
        assert_eq!(beam_targets(&sim), [], "{profile:?}: switched off at the order");
        assert!(sim.scripted.a1_special_pending(caster), "{profile:?}: held although not ready");
        until_spent(&mut sim, caster);
        assert_eq!(beam_targets(&sim), [], "{profile:?}: nothing fires on arrival");
    }
}

/// A beam with no shot delay has no guard, and Native keeps STA64's own rule: the switch-off
/// acts at once.
#[test]
fn zero_shot_delay_beam_switches_off_at_once() {
    for profile in PROFILES.into_iter().filter(|p| p.is_armada2()) {
        let (mut sim, caster, target) = guarded_sim(profile, 0);
        fire(&mut sim, caster, target);
        sim.step(&[]);
        assert_eq!(beam_targets(&sim), [target], "{profile:?}");
        switch_off(&mut sim, caster);
        assert_eq!(beam_targets(&sim), [], "{profile:?}");
    }
    let (mut sim, caster, target) = guarded_sim(Profile::Native, 60);
    fire(&mut sim, caster, target);
    sim.step(&[]);
    assert_eq!(beam_targets(&sim), [target]);
    switch_off(&mut sim, caster);
    assert_eq!(beam_targets(&sim), [], "Native: at once");
}

/// Armada II family: a targeted repeat in reach goes through the weapon's trigger first. With the
/// craft's weapons switched off on the same tick, the trigger refuses it and the order is kept
/// (read from the executable, static). The switch then ends the beam on its own, and once the
/// weapons are on again the kept order switches the beam on at its target and is spent.
#[test]
fn a_toggle_repeat_in_reach_refused_by_the_trigger_is_kept() {
    for profile in A2_PROFILES {
        let (mut sim, caster, first, _) = refire_sim(profile, true, 120);
        fire(&mut sim, caster, first);
        sim.step(&[]);
        assert_eq!(beam_targets(&sim), [first], "{profile:?}");
        // Weapons switched off (the craft's weapons system; index 1 of the switch table).
        sim.set_system_switch(caster, 1, true);
        fire(&mut sim, caster, first);
        assert!(sim.scripted.a1_special_pending(caster), "{profile:?}: the trigger refuses, the order is kept");
        assert_eq!(beam_targets(&sim), [], "{profile:?}: weapons off end the beam");
        sim.step(&[]);
        assert!(sim.scripted.a1_special_pending(caster), "{profile:?}: kept while the weapons are off");
        sim.set_system_switch(caster, 1, false);
        until_spent(&mut sim, caster);
        assert_eq!(beam_targets(&sim), [first], "{profile:?}: the kept order fires once the trigger lets it");
    }
}

/// A caster with a sustained-beam bore (`toggleweapon`, shot timer `refire` ticks, `edit` applied),
/// its crew at `crew` of 100, a target in reach, and, with `pod`, a team weapons upgrade that
/// halves reloads.
fn timed_sim(profile: Profile, seed: u64, refire: u32, crew: i32, pod: bool, edit: impl Fn(&mut WeaponDef)) -> (Sim, EntityId, EntityId) {
    let mut bore = WeaponDef::new("bore", "toggleweapon", WeaponKind::Beam);
    bore.initial_shot_delay_modifier = Some(Fixed::ZERO); // ready at once
    bore.base.special = Some(true);
    bore.range = Fixed::from_int(300);
    bore.energy_cost = Fixed::ONE;
    bore.toggle = true;
    bore.refire = refire.into();
    bore.a2_special = Some(A2SpecialDef {
        effect: A2Effect::AutoAssimilator { rate: Fixed::ONE, attack_range: Fixed::from_int(1000) },
        target: A2Target::Entity, duration: 0, flight: 10_000, max_targets: 1, hit_condition: 0, projectile: false,
    });
    edit(&mut bore);
    let mut upgrade = UnitDef::new("upgrade", "pod");
    upgrade.hull = Fixed::from_int(10);
    upgrade.system_upgrade = Some(sta_content::SystemUpgrade {
        system: sta_content::UpgradeSystem::Weapons, tier: 3, multiplier: Fixed::from_f64(0.5),
    });
    let db = ContentDb::builder().profile(profile).features(profile.features())
        .unit(ship("caster", &["bore"])).unit(ship("target", &[])).unit(upgrade).weapon(bore).build().unwrap();
    let seat = |p| PlayerSetup { id: PlayerId(p), team: TeamId(p), race: "test".into(), control: Control::Idle };
    let mut sim = Sim::from_setup(&GameSetup {
        seed, content: Arc::new(db), map: Arc::new(MapDef::empty()), options: GameOptions::default(),
        players: vec![seat(0), seat(1)],
    });
    let mut spawn = |name: &str, player: u8, x: i32| {
        let key = sim.content.as_ref().unwrap().key(name).unwrap();
        sim.spawn_def(key, PlayerId(player), Vec3 { x: Fixed::from_int(x), ..Vec3::ZERO }, (Fixed::ONE, Fixed::ZERO)).unwrap()
    };
    let caster = spawn("caster", 0, 0);
    let target = spawn("target", 1, 100);
    if pod {
        spawn("upgrade", 0, -200);
    }
    sim.units.get_mut(caster).unwrap().crew = Some([Fixed::from_int(crew), Fixed::from_int(100)]);
    (sim, caster, target)
}

/// Ticks of the shot timer the bore's switch-on starts.
fn switch_on_timer(sim: &mut Sim, caster: EntityId, target: EntityId) -> u64 {
    let before = sim.clock;
    fire(sim, caster, target);
    assert_eq!(beam_targets(sim), [target]);
    sim.specials.a2.cooling.iter().find(|r| (r.0, r.1) == (caster, 0)).unwrap().2 - before
}

/// Armada II family: a toggled beam's switch-on resets its shot timer as regular weapons do, so
/// the crew factor scales it (here crew below the yellow threshold: three times as long) unless
/// the weapon clears `crewAffectsWeaponDelay`; the jitter adds up to 5 % (read from the
/// executable, static). Native keeps the bare shot delay.
#[test]
fn a_toggled_beams_shot_timer_takes_the_crew_factor() {
    for profile in A2_PROFILES {
        let (mut sim, caster, target) = timed_sim(profile, 3, 60, 100, false, |_| {});
        let full = switch_on_timer(&mut sim, caster, target);
        assert!((60..=63).contains(&full), "{profile:?}: full crew, {full}");
        let (mut sim, caster, target) = timed_sim(profile, 3, 60, 30, false, |_| {});
        let short = switch_on_timer(&mut sim, caster, target);
        assert!((180..=189).contains(&short), "{profile:?}: crew short, {short}");
        let (mut sim, caster, target) = timed_sim(profile, 3, 60, 30, false, |w| w.base.crew_affects_weapon_delay = Some(false));
        let unaffected = switch_on_timer(&mut sim, caster, target);
        assert!((60..=63).contains(&unaffected), "{profile:?}: crewAffectsWeaponDelay off, {unaffected}");
    }
    let (mut sim, caster, target) = timed_sim(Profile::Native, 3, 60, 30, true, |_| {});
    assert_eq!(switch_on_timer(&mut sim, caster, target), 60, "Native");
}

/// The team's weapons upgrade shortens the shot timer, except for a weapon with
/// `ignoreShotDelayEffects` (Evolution and Roots), which also has no jitter and keeps the crew
/// factor (read from the hooks, static).
#[test]
fn ignore_shot_delay_effects_drops_the_team_modifier_and_the_jitter_of_a_toggled_beam() {
    // Fleet Operations 3.x turns a weapons upgrade into a damage upgrade (`ship_upgrades`).
    for profile in [Profile::Sta2Classic, Profile::FleetOps4, Profile::Fo4] {
        let (mut sim, caster, target) = timed_sim(profile, 3, 60, 100, true, |_| {});
        let upgraded = switch_on_timer(&mut sim, caster, target);
        assert!((30..=32).contains(&upgraded), "{profile:?}: halved by the team upgrade, {upgraded}");
    }
    for profile in [Profile::FleetOps4, Profile::Fo4] {
        for seed in 1..=6 {
            let (mut sim, caster, target) = timed_sim(profile, seed, 600, 100, true, |w| w.ignore_shot_delay_effects = true);
            assert_eq!(switch_on_timer(&mut sim, caster, target), 600, "{profile:?}, seed {seed}: no modifier, no jitter");
        }
        let (mut sim, caster, target) = timed_sim(profile, 3, 60, 30, true, |w| w.ignore_shot_delay_effects = true);
        assert_eq!(switch_on_timer(&mut sim, caster, target), 180, "{profile:?}: the crew factor stays");
    }
}

/// Without `ignoreShotDelayEffects` the shot timer is jittered whether or not a team upgrade
/// applies (read from the executable, static).
#[test]
fn a_toggled_beams_shot_timer_is_jittered_without_the_key() {
    for profile in A2_PROFILES {
        let timers: std::collections::BTreeSet<u64> = (1..=6).map(|seed| {
            let (mut sim, caster, target) = timed_sim(profile, seed, 600, 100, false, |_| {});
            switch_on_timer(&mut sim, caster, target)
        }).collect();
        assert!(timers.iter().all(|t| (600..=630).contains(t)), "{profile:?}: {timers:?}");
        assert!(timers.len() > 1, "{profile:?}: jittered, {timers:?}");
    }
}
