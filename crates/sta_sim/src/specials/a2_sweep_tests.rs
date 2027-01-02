//! Special-weapon rules from the per-game sweep (Roots first): area launcher relations, the centred black
//! hole's planet test and `autoExpireTime`.

use std::sync::Arc;

use sta_content::stock_special::{ModelScale, StockSpecial};
use sta_content::{A2Effect, A2SpecialDef, A2Target, ContentDb, DefRef, Hardpoint, MapDef, MoveStats, PlanetRole, Profile, UnitDef, WeaponDef, WeaponKind};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};

use crate::command::{Command, CommandKind, Order, Subsystem, Target};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, WorldSource};

const A2_FAMILY: [Profile; 4] = [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];

fn ship(name: &str, mounts: &[&str]) -> UnitDef {
    let mut u = UnitDef::new(name, "craft");
    u.hardpoints = mounts.iter().map(|&name| Hardpoint { weapon: DefRef::new(name), node: "hp01".into(), arc: None }).collect();
    u.movement = MoveStats::from_f32(100.0, 1.5, 1.6, 1.6, 0.3);
    u.hull = Fixed::from_int(200);
    u.crew = Fixed::from_int(40);
    u.special_energy_max = Fixed::from_int(500);
    u.system_hit_points = [Fixed::from_int(100); 5];
    u.sensor = Fixed::from_int(400);
    u
}

fn special(effect: A2Effect, target: A2Target) -> WeaponDef {
    let mut w = WeaponDef::new("fixture_special", "fixture_special", WeaponKind::Beam);
    w.base.special = Some(true);
    w.range = Fixed::from_int(300);
    w.a2_special = Some(A2SpecialDef { effect, target, duration: 60, flight: 100, max_targets: 20, hit_condition: 0, projectile: false });
    w
}

/// Seats 0 and 1 (enemies) and 2 (ally of 0); owner 7 is no seat, so neutral to all.
fn sim(profile: Profile, weapon: WeaponDef, units: Vec<UnitDef>) -> Sim {
    let mut builder = ContentDb::builder().profile(profile).features(profile.features())
        .unit(ship("caster", &["fixture_special"])).weapon(weapon);
    for unit in units {
        builder = builder.unit(unit);
    }
    let seat = |p, team| PlayerSetup { id: PlayerId(p), team: TeamId(team), race: "test".into(), control: Control::Idle };
    Sim::from_setup(&GameSetup {
        seed: 3, content: Arc::new(builder.build().unwrap()), map: Arc::new(MapDef::empty()),
        options: GameOptions::default(), players: vec![seat(0, 0), seat(1, 1), seat(2, 0)],
    })
}

fn spawn(sim: &mut Sim, name: &str, owner: u8, x: i32) -> EntityId {
    let key = sim.content().unwrap().key(name).unwrap();
    sim.spawn_def(key, PlayerId(owner), Vec3 { x: Fixed::from_int(x), ..Vec3::ZERO }, (Fixed::ONE, Fixed::ZERO)).unwrap()
}

fn cast(caster: EntityId, target: Target) -> Command {
    Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(Order::Special { units: vec![caster], slot: 0, target }) }
}

/// An area launcher's `hitCondition` skips one relation only (2 allies, 1 enemies, other values none) and lets
/// neutrals through (before: 1 took allies only and 2 enemies only, and neutrals were never hit).
#[test]
fn an_area_launchers_hit_condition_skips_one_relation_and_neutrals_pass() {
    for profile in A2_FAMILY {
        for (condition, enemy_hit, ally_hit) in [(0, true, true), (1, false, true), (2, true, false)] {
            let mut weapon = special(A2Effect::Myotron, A2Target::Immediate);
            weapon.area_launcher = true;
            weapon.a2_special.as_mut().unwrap().hit_condition = condition;
            let mut sim = sim(profile, weapon, vec![ship("target", &[])]);
            let caster = spawn(&mut sim, "caster", 0, 0);
            let enemy = spawn(&mut sim, "target", 1, 100);
            let ally = spawn(&mut sim, "target", 2, -100);
            let neutral = spawn(&mut sim, "target", 7, 150);
            sim.step(&[cast(caster, Target::None)]);
            let held = |id| sim.specials.a2_held(id, Subsystem::Weapons, sim.clock);
            assert_eq!(held(enemy), enemy_hit, "{profile:?} {condition}: enemy");
            assert!(held(neutral), "{profile:?} {condition}: neutral");
            assert_eq!(held(ally), ally_hit, "{profile:?} {condition}: ally");
        }
    }
}

/// Values of `hitCondition` from 3 up: the cannon goes by relation, the missile by damage of own and allied craft,
/// whatever the weapon's target masks say (measured in Roots; the cannon in the Fleet Operations builds read from the
/// hooks, static). Elsewhere they filter nothing. Invented hull and shields.
#[test]
fn hit_condition_from_three_up_follows_the_launchers_own_table() {
    // Name, owner, hull of 200, shields of 100.
    const CRAFT: [(&str, u8, i32, i32); 9] = [
        ("own whole", 0, 200, 100), ("own shields worn", 0, 200, 50), ("own both worn", 0, 100, 50), ("own hull worn", 0, 100, 100),
        ("own shields down", 0, 100, 0), ("ally whole", 2, 200, 100), ("ally both worn", 2, 100, 50),
        ("enemy both worn", 1, 100, 50), ("neutral both worn", 7, 100, 50),
    ];
    let own = &CRAFT.map(|c| c.0)[..5];
    let hits = |profile: Profile, class: &str, mode: u32| -> Vec<&str> {
        let mut weapon = special(A2Effect::Myotron, A2Target::Immediate);
        weapon.launcher = sta_content::ClassLabel::new(class);
        weapon.area_launcher = true;
        weapon.a2_special.as_mut().unwrap().hit_condition = mode;
        let mut target = ship("target", &[]);
        target.shields.max = Fixed::from_int(100);
        let mut sim = sim(profile, weapon, vec![target]);
        let caster = spawn(&mut sim, "caster", 0, 0);
        let ids = CRAFT.map(|(_, owner, hull, shields)| {
            let id = spawn(&mut sim, "target", owner, 100);
            let unit = sim.units.get_mut(id).unwrap();
            unit.hull[0] = Fixed::from_int(hull);
            unit.shields.now[0] = Fixed::from_int(shields);
            id
        });
        sim.step(&[cast(caster, Target::None)]);
        CRAFT.iter().zip(ids).filter(|(_, id)| sim.specials.a2_held(*id, Subsystem::Weapons, sim.clock)).map(|(c, _)| c.0).collect()
    };
    let friends = [own, &["ally whole", "ally both worn"]].concat();
    let sides = [&friends[..], &["enemy both worn"]].concat();
    let enemies = vec!["enemy both worn"];
    for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        for (mode, expected) in [(3, &sides), (4, &friends), (5, &enemies), (6, &sides), (7, &friends), (8, &enemies), (9, &vec![])] {
            assert_eq!(&hits(profile, "areacannon", mode), expected, "{profile:?} cannon {mode}");
        }
    }
    let hull = vec!["own both worn", "own hull worn", "own shields down", "ally both worn"];
    for (mode, expected) in [
        (3, &vec!["own shields worn", "own both worn", "ally both worn"]), (4, &vec!["own both worn", "ally both worn"]),
        (5, &hull), (6, &hull), (9, &hull),
    ] {
        assert_eq!(&hits(Profile::Fo4, "areamissile", mode), expected, "missile {mode}");
    }
    // No table: everyone.
    let all = CRAFT.map(|c| c.0).to_vec();
    assert_eq!(hits(Profile::Sta2Classic, "areacannon", 7), all);
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4] {
        assert_eq!(hits(profile, "areamissile", 5), all, "{profile:?}");
    }
}

/// In the Armada II family neither launcher's search asks the weapon's side masks or a cloak at 0 to 2 (the masks
/// measured in Roots with both; the rest read from the executables, static). Native keeps both tests.
#[test]
fn an_area_launchers_search_asks_no_target_mask_and_no_cloak() {
    for profile in [Profile::Native, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        for class in ["areacannon", "areamissile"] {
            // Own ship, ally, enemy, neutral, own station, enemy station.
            for (mode, wanted) in [(0, [true; 6]), (1, [true, true, false, true, true, false]), (2, [false, false, true, true, false, true])] {
                for (masks, cloaked) in [(false, false), (false, true), (true, true)] {
                    let (mut sim, caster) = area_cannon(profile, mode, |w| {
                        w.launcher = sta_content::ClassLabel::new(class);
                        let m = &mut w.base.targets;
                        for key in [&mut m.allied_craft, &mut m.allied_buildings, &mut m.enemy_craft, &mut m.enemy_buildings] {
                            *key = Some(masks);
                        }
                    });
                    let ids = [("target", 0), ("target", 2), ("target", 1), ("target", 7), ("station", 0), ("station", 1)]
                        .map(|(name, owner)| spawn(&mut sim, name, owner, 100));
                    for &id in ids[..4].iter().filter(|_| cloaked) {
                        let unit = sim.units.get_mut(id).unwrap();
                        unit.flags = unit.flags.with(crate::view::UnitFlags::CLOAKED, true);
                        sim.specials.cloak.insert(id, crate::specials::CloakState::Cloaked);
                    }
                    sim.step(&[cast(caster, Target::None)]);
                    let hit = ids.map(|id| sim.specials.a2_held(id, Subsystem::Weapons, sim.clock));
                    let name = format!("{profile:?} {class} {mode}, masks {masks}, cloaked {cloaked}");
                    if profile == Profile::Native {
                        assert!(!(hit[2] && (cloaked || !masks)), "{name}: {hit:?}");
                    } else {
                        assert_eq!(hit, wanted, "{name}");
                    }
                }
            }
        }
    }
}

/// `validTargets` counts for every unit an area launcher finds, on both launchers and for the engine overload (the
/// missile measured in Roots; the rest read from the hooks, static).
#[test]
fn an_area_launcher_takes_only_the_classes_its_table_names() {
    for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        for (class, overload) in [("areacannon", false), ("areamissile", false), ("areacannon", true)] {
            let (mut sim, caster) = area_cannon(profile, 0, |w| {
                w.launcher = sta_content::ClassLabel::new(class);
                w.valid_targets = Some(sta_content::Lookup { base: Fixed::ZERO, rows: vec![("station".into(), Fixed::ONE)].into() });
                if overload {
                    w.a2_special = None;
                    let mut data = sta_content::A1SpecialDef::new(sta_content::A1SpecialKind::EngineOverload);
                    (data.duration_ticks, data.limit) = (30, 20);
                    w.a1_special = Some(data);
                }
            });
            let [other, named] = ["target", "station"].map(|name| spawn(&mut sim, name, 1, 100));
            sim.step(&[cast(caster, Target::None)]);
            let hit = |id| if overload {
                !sim.subsystem_state(id, Subsystem::Engines).unwrap().0
            } else {
                sim.specials.a2_held(id, Subsystem::Weapons, sim.clock)
            };
            assert_eq!([other, named].map(hit), [false, true], "{profile:?} {class} overload {overload}");
        }
    }
}

/// A planet: the area cannon takes it only with both planet keys, and then no ship; the missile takes ships whatever
/// the planet keys say (read from the executables, static).
#[test]
fn an_area_cannon_with_both_planet_keys_takes_planets_only() {
    for profile in A2_FAMILY {
        for (class, keys, planet_hit, ship_hit) in [
            ("areacannon", [false, false], false, true), ("areacannon", [true, false], false, true), ("areacannon", [false, true], false, false),
            ("areacannon", [true, true], true, false), ("areamissile", [false, true], true, true),
        ] {
            let mut weapon = special(A2Effect::Myotron, A2Target::Immediate);
            (weapon.launcher, weapon.area_launcher) = (sta_content::ClassLabel::new(class), true);
            (weapon.base.targets.enemy_planets, weapon.base.targets.enemy_planets_only) = (Some(keys[0]), Some(keys[1]));
            let mut planet = ship("planet", &[]);
            planet.planet_role = Some(PlanetRole::Producer);
            let mut sim = sim(profile, weapon, vec![ship("target", &[]), planet]);
            let caster = spawn(&mut sim, "caster", 0, 0);
            let ids = ["planet", "target"].map(|name| spawn(&mut sim, name, 1, 100));
            sim.step(&[cast(caster, Target::None)]);
            let hit = ids.map(|id| sim.specials.a2_held(id, Subsystem::Weapons, sim.clock));
            assert_eq!(hit, [planet_hit, ship_hit], "{profile:?} {class} {keys:?}");
        }
    }
}

/// The cannon's values 3 to 5 pass over a craft in any cloak state in Fleet Operations 3.x and 4, and only over a full
/// cloak in Roots; 6 to 8 take them all, a fully cloaked ally and enemy too (own craft measured in Roots; the rest
/// read from the hooks, static).
#[test]
fn the_area_cannons_uncloaked_values_follow_each_games_cloak_test() {
    use crate::specials::CloakState;
    let hit_of = |profile: Profile, mode: u32, owner: u8, state: Option<CloakState>| {
        let mut weapon = special(A2Effect::Myotron, A2Target::Immediate);
        weapon.launcher = sta_content::ClassLabel::new("areacannon");
        weapon.area_launcher = true;
        weapon.a2_special.as_mut().unwrap().hit_condition = mode;
        let mut sim = sim(profile, weapon, vec![ship("target", &[])]);
        let caster = spawn(&mut sim, "caster", 0, 0);
        let target = spawn(&mut sim, "target", owner, 100);
        if let Some(state) = state {
            sim.specials.cloak.insert(target, state);
            if state == CloakState::Cloaked {
                let unit = sim.units.get_mut(target).unwrap();
                unit.flags = unit.flags.with(crate::view::UnitFlags::CLOAKED, true);
            }
        }
        sim.step(&[cast(caster, Target::None)]);
        sim.specials.a2_held(target, Subsystem::Weapons, sim.clock)
    };
    let hit = |profile, mode, state| hit_of(profile, mode, 0, state);
    for (profile, half) in [(Profile::Fo3, false), (Profile::FleetOps4, false), (Profile::Fo4, true)] {
        assert!(hit(profile, 4, None), "{profile:?}");
        assert!(!hit(profile, 4, Some(CloakState::Cloaked)), "{profile:?}: full cloak");
        for state in [CloakState::Engaging(50), CloakState::Disengaging(50)] {
            assert_eq!(hit(profile, 4, Some(state)), half, "{profile:?} {state:?}");
            assert!(hit(profile, 7, Some(state)), "{profile:?} {state:?}");
        }
        for (owner, wanted) in [(0, [3, 4, 6, 7]), (2, [3, 4, 6, 7]), (1, [3, 5, 6, 8])] {
            for mode in wanted {
                assert_eq!(hit_of(profile, mode, owner, Some(CloakState::Cloaked)), mode >= 6, "{profile:?} {mode}: seat {owner}, full cloak");
            }
        }
    }
}

/// An area cannon in the Fleet Operations builds and Roots, its `hitCondition` `mode`, beside its caster.
fn area_cannon(profile: Profile, mode: u32, edit: impl FnOnce(&mut WeaponDef)) -> (Sim, EntityId) {
    let mut weapon = special(A2Effect::Myotron, A2Target::Immediate);
    weapon.launcher = sta_content::ClassLabel::new("areacannon");
    weapon.area_launcher = true;
    weapon.a2_special.as_mut().unwrap().hit_condition = mode;
    edit(&mut weapon);
    let mut station = ship("station", &[]);
    station.class = sta_content::ClassLabel::new("starbase");
    let mut sim = sim(profile, weapon, vec![ship("target", &[]), station]);
    let caster = spawn(&mut sim, "caster", 0, 0);
    (sim, caster)
}

/// The cannon's own values take stations as they take ships (a station is a craft to the engine), and no enemy marked
/// invalid for its team; 0 asks no mark (read from the executable and the hooks, static).
#[test]
fn the_area_cannons_own_values_take_stations_and_pass_over_marked_enemies() {
    for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        for mode in [0, 3, 4, 5, 6, 7, 8] {
            let (mut sim, caster) = area_cannon(profile, mode, |_| {});
            let [own, enemy] = [0, 1].map(|owner| spawn(&mut sim, "station", owner, 100));
            let marked = spawn(&mut sim, "target", 1, 120);
            sim.invalid_targets.mark_now(marked, PlayerId(0));
            sim.step(&[cast(caster, Target::None)]);
            for (name, id, wanted) in [
                ("own station", own, ![5, 8].contains(&mode)), ("enemy station", enemy, ![4, 7].contains(&mode)), ("marked enemy", marked, mode == 0),
            ] {
                assert_eq!(sim.specials.a2_held(id, Subsystem::Weapons, sim.clock), wanted, "{profile:?} {mode}: {name}");
            }
        }
    }
}

/// A shot in flight asks for the side again when it arrives: a craft that changed sides is not hit. An own craft the
/// condition took is, and so is a damaged one that was repaired on the way.
#[test]
fn an_area_launchers_shot_asks_for_the_side_again_on_arrival() {
    let arrives = |class: &str, mode: u32, owner: u8, turned: u8| {
        let (mut sim, caster) = area_cannon(Profile::Fo4, mode, |w| {
            w.launcher = sta_content::ClassLabel::new(class);
            w.a2_special.as_mut().unwrap().projectile = true;
            w.shot_speed = Fixed::from_int(100);
        });
        let target = spawn(&mut sim, "target", owner, 200);
        sim.units.get_mut(target).unwrap().hull[0] = Fixed::from_int(100);
        sim.step(&[cast(caster, Target::None)]);
        assert!(!sim.specials.a2.shots.is_empty(), "{class} {mode} {owner}: under way");
        let unit = sim.units.get_mut(target).unwrap();
        unit.owner = PlayerId(turned);
        unit.hull[0] = Fixed::from_int(200);
        (0..90).any(|_| {
            sim.step(&[]);
            sim.specials.a2_held(target, Subsystem::Weapons, sim.clock)
        })
    };
    for (class, mode, owner, turned, hit) in [
        ("areacannon", 0, 1, 1, true), ("areacannon", 0, 1, 0, true), ("areacannon", 2, 1, 0, false),
        ("areacannon", 1, 0, 0, true), ("areacannon", 1, 0, 1, false),
        ("areacannon", 5, 1, 1, true), ("areacannon", 5, 1, 0, false), ("areacannon", 4, 0, 0, true),
        ("areacannon", 4, 0, 1, false), ("areamissile", 5, 0, 0, true), ("areamissile", 5, 0, 1, false),
    ] {
        assert_eq!(arrives(class, mode, owner, turned), hit, "{class} {mode}: seat {owner} to {turned}");
    }
}

/// The engine overload on an area cannon goes by the same table (read from the hooks, static).
#[test]
fn an_engine_overload_reads_the_area_cannons_own_values() {
    for (profile, hooked) in [(Profile::Sta2Classic, false), (Profile::Fo3, true), (Profile::FleetOps4, true), (Profile::Fo4, true)] {
        for (mode, wanted) in [(0, [true, true, true]), (4, [true, false, false]), (5, [false, true, false]), (6, [true, true, false]), (9, [false; 3])] {
            let (mut sim, caster) = area_cannon(profile, mode, |w| {
                w.a2_special = None;
                let mut data = sta_content::A1SpecialDef::new(sta_content::A1SpecialKind::EngineOverload);
                (data.duration_ticks, data.limit, data.hit_condition) = (30, 20, mode);
                w.a1_special = Some(data);
            });
            let ids = [0, 1, 7].map(|owner| spawn(&mut sim, "target", owner, 100));
            let hidden = spawn(&mut sim, "target", 1, 120);
            let unit = sim.units.get_mut(hidden).unwrap();
            unit.flags = unit.flags.with(crate::view::UnitFlags::CLOAKED, true);
            sim.specials.cloak.insert(hidden, crate::specials::CloakState::Cloaked);
            sim.step(&[cast(caster, Target::None)]);
            let held = |id| !sim.subsystem_state(id, Subsystem::Engines).unwrap().0;
            assert_eq!(ids.map(held), if hooked { wanted } else { [true; 3] }, "{profile:?} {mode}");
            assert_eq!(held(hidden), !hooked || [0, 6].contains(&mode), "{profile:?} {mode}: cloaked enemy");
        }
    }
}

/// An area launcher that needs a target searches around its own craft: the clicked enemy only starts it. It takes the
/// damaged friend in range and not the enemy, and with nobody there it pays and reloads without a shot (measured in
/// Roots). Elsewhere in the family the value filters nobody and it takes the nearest (read from the executables, static).
#[test]
fn a_clicked_area_launcher_searches_around_its_own_craft() {
    for (profile, own_values) in [(Profile::Sta2Classic, false), (Profile::Fo3, false), (Profile::FleetOps4, false), (Profile::Fo4, true)] {
        for friend in [None, Some(0), Some(2)] {
            let (mut sim, caster) = area_cannon(profile, 8, |w| {
                w.launcher = sta_content::ClassLabel::new("areamissile");
                w.energy_cost = Fixed::from_int(90);
                w.refire = 300;
                let rule = w.a2_special.as_mut().unwrap();
                (rule.target, rule.max_targets) = (A2Target::Entity, 1);
            });
            // Nearer than the clicked one, so that the search shows where the values filter nothing.
            let near = spawn(&mut sim, "target", 1, 60);
            let clicked = spawn(&mut sim, "target", 1, 200);
            let friend = friend.map(|owner| spawn(&mut sim, "target", owner, 150));
            for id in [Some(near), Some(clicked), friend].into_iter().flatten() {
                sim.units.get_mut(id).unwrap().hull[0] = Fixed::from_int(100);
            }
            let before = sim.specials.energy_of(caster).unwrap_or(Fixed::from_int(500));
            let shots = |out: crate::TickOutput| out.events.iter().filter(|e| matches!(e, crate::SimEvent::Fired { .. })).count();
            let refused = shots(sim.step(&[cast(caster, Target::None)]));
            assert_eq!(refused, 0, "{profile:?}: it still wants a target");
            assert!(sim.specials.energy_of(caster).unwrap_or(before) >= before, "{profile:?}: and is not paid for");
            // Past the first reload, which that step gave the new craft.
            sim.specials.a2.cooling.clear();
            let fired = shots(sim.step(&[cast(caster, Target::Entity(clicked))]));
            let held = |id| sim.specials.a2_held(id, Subsystem::Weapons, sim.clock);
            let name = format!("{profile:?} friend {friend:?}");
            assert!(!held(clicked), "{name}: the clicked one");
            assert_eq!(held(near), !own_values, "{name}: the near enemy");
            assert_eq!(friend.map(held), friend.map(|_| own_values), "{name}: the friend");
            assert_eq!(fired, usize::from(!own_values || friend.is_some()), "{name}: shots");
            assert!(sim.specials.energy_of(caster).unwrap() < before - Fixed::from_int(80), "{name}: paid");
            assert!(sim.specials.a2.cooling.iter().any(|row| row.0 == caster), "{name}: reloading");
        }
    }
}

/// A clicked hologram emitter disguises the nearest `maxTargets` units its launcher's search finds as the caster's side,
/// whichever was clicked, ships and stations alike, for its duration. The launcher here skips no side, so it is the
/// emitter that spares the caster's own team and `is_starbase` classes (read from the executables, static).
#[test]
fn a_hologram_emitter_disguises_whom_its_launcher_finds() {
    for profile in A2_FAMILY {
        for class in ["areacannon", "areamissile"] {
            let mut weapon = special(A2Effect::Stock(StockSpecial::HoloEmitter), A2Target::Entity);
            (weapon.launcher, weapon.area_launcher) = (sta_content::ClassLabel::new(class), true);
            weapon.a2_special.as_mut().unwrap().max_targets = 6;
            let mut station = ship("station", &[]);
            station.class = sta_content::ClassLabel::new("starbase");
            let mut base = station.clone();
            (base.odf, base.is_starbase) = ("base".into(), true);
            let mut sim = sim(profile, weapon, vec![ship("target", &[]), station, base]);
            let caster = spawn(&mut sim, "caster", 0, 0);
            let near = spawn(&mut sim, "target", 1, 80);
            let own = spawn(&mut sim, "target", 0, 100);
            let friend = spawn(&mut sim, "target", 2, 120);
            let post = spawn(&mut sim, "station", 1, 140);
            let home = spawn(&mut sim, "base", 1, 160);
            let neutral = spawn(&mut sim, "target", crate::world::NEUTRAL.0, 180);
            let clicked = spawn(&mut sim, "target", 1, 260);
            sim.step(&[]);
            sim.specials.a2.cooling.clear();
            sim.step(&[cast(caster, Target::Entity(clicked))]);
            sim.step(&[]);
            let shown = |sim: &Sim| [near, own, friend, post, home, neutral, clicked].map(|id| sim.perceived_owner(id).unwrap().0);
            let disguised = |sim: &Sim, id| sim.specials.holographic_team(id, sim.clock).is_some();
            let name = format!("{profile:?} {class}");
            assert_eq!(shown(&sim), [0, 0, 0, 0, 1, 0, 1], "{name}");
            assert!(!disguised(&sim, own) && !disguised(&sim, home), "{name}: spared");
            assert!(disguised(&sim, near) && disguised(&sim, post), "{name}: disguised");
            for _ in 0..70 {
                sim.step(&[]);
            }
            assert_eq!(shown(&sim), [1, 0, 2, 1, 1, crate::world::NEUTRAL.0, 1], "{name}: over");
        }
    }
}

/// A disguised unit gets a stop order: its attack, its course and its waypoints go. A unit the emitter reaches but does
/// not disguise keeps its orders and does not count as hit (read from the executables, static).
#[test]
fn a_hologram_emitter_stops_whom_it_disguises_and_hits_nobody_else() {
    for profile in A2_FAMILY {
        let mut weapon = special(A2Effect::Stock(StockSpecial::HoloEmitter), A2Target::Immediate);
        (weapon.launcher, weapon.area_launcher) = (sta_content::ClassLabel::new("areamissile"), true);
        // Two casts: the second finds the first one's disguises still on.
        weapon.a2_special.as_mut().unwrap().duration = 600;
        let mut base = ship("base", &[]);
        base.class = sta_content::ClassLabel::new("starbase");
        base.is_starbase = true;
        let mut sim = sim(profile, weapon, vec![ship("target", &[]), base]);
        let caster = spawn(&mut sim, "caster", 0, 0);
        let enemy = spawn(&mut sim, "target", 1, 80);
        let traveller = spawn(&mut sim, "target", 1, 100);
        let own = spawn(&mut sim, "target", 0, 120);
        let home = spawn(&mut sim, "base", 1, 160);
        let prey = spawn(&mut sim, "target", 0, 3000);
        sim.step(&[]);
        let far = |x: i32| Vec3 { x: Fixed::from_int(x), ..Vec3::ZERO };
        let go = |player, unit, x, queue| Command {
            player: PlayerId(player), seq: 0,
            kind: CommandKind::Order(Order::Move { units: vec![unit], to: far(x), queue, mode: None }),
        };
        sim.step(&[go(1, traveller, 4000, false), go(1, traveller, 5000, true), go(0, own, 4000, false), go(0, own, 5000, true)]);
        sim.weapons.set_attack(enemy, prey);
        sim.specials.a2.cooling.clear();
        let hits = |out: &crate::TickOutput| -> Vec<EntityId> {
            let mut ids: Vec<_> = out.events.iter().filter_map(|e| match e {
                crate::SimEvent::Hit { target, by, .. } if *by == caster => Some(*target),
                _ => None,
            }).collect();
            ids.sort();
            ids
        };
        let mut first = hits(&sim.step(&[cast(caster, Target::None)]));
        first.extend(hits(&sim.step(&[])));
        let name = format!("{profile:?}");
        assert!([enemy, traveller].iter().all(|&id| sim.specials.holographic_team(id, sim.clock).is_some()), "{name}: disguised");
        assert_eq!(first, [enemy, traveller], "{name}: hits");
        assert_eq!(sim.weapons.attack_of(enemy), None, "{name}: the attack ends");
        let legs = |sim: &Sim, id| sim.course(id).map_or(0, |c| c.waypoints.len());
        assert!(sim.units.get(traveller).unwrap().target.is_none() && legs(&sim, traveller) == 0, "{name}: the course ends");
        assert!(sim.units.get(own).unwrap().target.is_some() && legs(&sim, own) == 1, "{name}: its own ship goes on");
        assert!(sim.units.contains(home));

        // The disguised keep new orders, and are not hit again.
        sim.step(&[go(1, traveller, 4000, false)]);
        sim.specials.a2.cooling.clear();
        let mut again = hits(&sim.step(&[cast(caster, Target::None)]));
        again.extend(hits(&sim.step(&[])));
        assert!(again.is_empty(), "{name}: nobody new: {again:?}");
        assert!(sim.units.get(traveller).unwrap().target.is_some(), "{name}: the new order stays");
    }
}

/// Armada I's emitter keeps to ships (not compared with the original).
#[test]
fn armada_ones_hologram_emitter_keeps_to_ships() {
    let mut station = ship("station", &[]);
    station.class = sta_content::ClassLabel::new("starbase");
    let mut weapon = special(A2Effect::Stock(StockSpecial::HoloEmitter), A2Target::Immediate);
    (weapon.launcher, weapon.area_launcher) = (sta_content::ClassLabel::new("areacannon"), true);
    let mut sim = sim(Profile::Sta1Classic, weapon, vec![ship("target", &[]), station]);
    let caster = spawn(&mut sim, "caster", 0, 0);
    let enemy = spawn(&mut sim, "target", 1, 80);
    let post = spawn(&mut sim, "station", 1, 140);
    sim.step(&[cast(caster, Target::None)]);
    sim.step(&[]);
    assert_eq!([enemy, post].map(|id| sim.perceived_owner(id).unwrap().0), [0, 1]);
}

/// Without a target to click, an area launcher of the family pays for nobody too (read from the executables, static).
#[test]
fn an_area_launcher_pays_with_nobody_in_range() {
    for profile in A2_FAMILY {
        let (mut sim, caster) = area_cannon(profile, 0, |w| w.energy_cost = Fixed::from_int(90));
        let before = sim.specials.energy_of(caster).unwrap_or(Fixed::from_int(500));
        let out = sim.step(&[cast(caster, Target::None)]);
        assert!(!out.events.iter().any(|e| matches!(e, crate::SimEvent::Fired { .. })), "{profile:?}");
        assert!(sim.specials.energy_of(caster).unwrap() < before - Fixed::from_int(80), "{profile:?}");
    }
}

/// Only an area launcher lets neutrals through; another immediate special keeps them out.
#[test]
fn a_plain_immediate_special_still_skips_neutrals() {
    let mut sim = sim(Profile::Fo4, special(A2Effect::Myotron, A2Target::Immediate), vec![ship("target", &[])]);
    let caster = spawn(&mut sim, "caster", 0, 0);
    let neutral = spawn(&mut sim, "target", 7, 150);
    let enemy = spawn(&mut sim, "target", 1, 100);
    sim.step(&[cast(caster, Target::None)]);
    assert!(sim.specials.a2_held(enemy, Subsystem::Weapons, sim.clock));
    assert!(!sim.specials.a2_held(neutral, Subsystem::Weapons, sim.clock));
}

/// A centred black hole opens at the caster only for a target of the planet type; a moon (or any other type)
/// that carries a planet role takes the target's position (before: keyed on the planet role).
#[test]
fn a_centred_black_hole_tests_the_planet_type_not_the_planet_role() {
    let model = ModelScale { initial: Fixed::ONE, max: Fixed::from_int(2), visual: Fixed::ONE };
    let hole = StockSpecial::Singularity {
        radius: Fixed::from_int(50), start: Fixed::from_int(10), growth: 30, shrink: 30, centred: true, model,
    };
    let body = |name: &str, class: &str| {
        let mut u = UnitDef::new(name, class);
        u.hull = Fixed::from_int(500);
        u.planet_role = Some(PlanetRole::Producer);
        u
    };
    for profile in A2_FAMILY {
        for (class, opens_at_target) in [("moon", true), ("planet", false)] {
            let mut weapon = special(A2Effect::Stock(hole), A2Target::Entity);
            weapon.base.targets.enemy_planets = Some(true);
            let mut bomber = ship("bomber", &["fixture_special"]);
            bomber.stats.can_attack_planets = Some(true);
            let mut sim = sim(profile, weapon, vec![body("body", class), bomber]);
            let caster = spawn(&mut sim, "bomber", 0, 0);
            let target = spawn(&mut sim, "body", 1, 200);
            sim.step(&[cast(caster, Target::Entity(target))]);
            let at = sim.specials.a2.shots.iter().find(|s| s.source == caster).map(|s| s.at.x);
            let wanted = Fixed::from_int(if opens_at_target { 200 } else { 0 });
            assert_eq!(at, Some(wanted), "{profile:?} {class}");
        }
    }
}

/// Under the Fleet Operations hooks a unit with a non-zero `autoExpireTime` expires when it runs out, visible
/// or not (before: only hidden helpers did).
#[test]
fn a_visible_unit_with_auto_expire_time_expires_under_the_hooks() {
    for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let mut timed = ship("timed", &[]);
        timed.life = Some(5);
        timed.auto_expire = true;
        let mut lasting = ship("lasting", &[]);
        lasting.life = Some(5);
        let mut sim = sim(profile, special(A2Effect::Myotron, A2Target::Immediate), vec![timed, lasting]);
        let timed = spawn(&mut sim, "timed", 1, 100);
        let lasting = spawn(&mut sim, "lasting", 1, 200);
        for _ in 0..4 {
            sim.step(&[]);
        }
        assert!(sim.units.contains(timed), "{profile:?}");
        for _ in 0..2 {
            sim.step(&[]);
        }
        assert!(!sim.units.contains(timed), "{profile:?}: expired");
        assert!(sim.units.contains(lasting), "{profile:?}: a lifeTimer alone does not expire a visible unit");
    }
}

/// The Armada II-family containment breach switches life support off on its first update with a target, and
/// the casualty model's life-support drain then takes crew while it is off.
#[test]
fn a_containment_breach_switches_life_support_off_and_the_crew_drains() {
    for profile in A2_FAMILY {
        let mut weapon = special(A2Effect::ContainmentBreach, A2Target::Immediate);
        weapon.area_launcher = true;
        let mut target = ship("target", &[]);
        target.casualty.life_support_loss = Fixed::from_int(10);
        let mut sim = sim(profile, weapon, vec![target]);
        let caster = spawn(&mut sim, "caster", 0, 0);
        let enemy = spawn(&mut sim, "target", 1, 100);
        let crew = |sim: &Sim| sim.unit(enemy).unwrap().crew.unwrap()[0];
        let before = crew(&sim);
        sim.step(&[cast(caster, Target::None)]);
        assert!(sim.specials.a2_held(enemy, Subsystem::LifeSupport, sim.clock), "{profile:?}: life support off at once");
        for _ in 0..30 {
            sim.step(&[]);
        }
        assert!(crew(&sim) < before, "{profile:?}: the crew drains while life support is off");
    }
}
