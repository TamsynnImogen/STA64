//! Specials that only do damage: scored by damage per point of special energy.

use super::*;

fn n(v: i32) -> Fixed {
    Fixed::from_int(v)
}

/// Two casters with one damage special of `damage` for `energy`, 200 from an enemy, and the weapon edited by `edit`.
fn damage_scene(profile: Profile, damage: i32, energy: i32, edit: impl FnOnce(&mut WeaponDef)) -> (Sim, Arc<ContentDb>, [EntityId; 2], EntityId) {
    scene_with_weapon(profile, Control::Ai("skirmish".into()), true, A2Effect::Damage, A2Target::Entity, |w| {
        w.damage = n(damage);
        w.energy_cost = n(energy);
        edit(w);
    })
}

/// A Fleet Operations placeholder must not consume energy or a recharge through automatic fire.
#[test]
fn an_ordinary_damage_special_needs_a_positive_button_slot_to_cast_automatically() {
    for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        for slot in [-1, 0, 1, 3] {
            let (mut sim, _, casters, _) = damage_scene(profile, 50, 20, |weapon| {
                weapon.base.special = Some(true);
                weapon.status_match.weapon_type = "cannon".into();
                weapon.status_match.button_slot = slot;
            });
            let fired = casts(&sim.step(&[]));
            if slot > 0 {
                assert_eq!(fired, casters, "{profile:?}, slot {slot}");
            } else {
                assert!(fired.is_empty(), "{profile:?}, slot {slot}: {fired:?}");
            }
        }
    }
}

/// A special's effect, base damage and energy cost.
type Mount = (A2Effect, i32, i32);

/// The weapons the first step's shots came from, for casters that carry the special `first` ("automatic") and the
/// special `second` ("other").
fn chosen(profile: Profile, first: Mount, second: Mount) -> Vec<String> {
    let set = |w: &mut WeaponDef, (_, damage, energy): Mount| {
        w.damage = n(damage);
        w.energy_cost = n(energy);
    };
    let (mut sim, db, _, _) = scene_with(
        profile, Control::Ai("skirmish".into()), true, first.0, A2Target::Entity, |w| set(w, first),
        |user, extra| {
            let mut other = WeaponDef::new("other", "cannon", WeaponKind::Projectile);
            other.initial_shot_delay_modifier = Some(Fixed::ZERO);
            other.range = n(360);
            other.refire = Tick::from(TICK_HZ) * 20;
            other.a2_special = Some(A2SpecialDef {
                target: A2Target::Entity, effect: second.0, duration: 1, flight: 1, max_targets: 1, hit_condition: 2, projectile: false,
            });
            set(&mut other, second);
            extra.push(other);
            user.hardpoints.push(Hardpoint { weapon: DefRef::new("other"), node: "hp02".into(), arc: None });
        },
    );
    sim.step(&[]).events.iter().filter_map(|event| match event {
        SimEvent::Fired { weapon, .. } => Some(db.weapon(*weapon).unwrap().odf.clone()),
        _ => None,
    }).collect()
}

/// Whether the automatic choice takes a special that only does damage: in the Armada II family it does, by damage per energy;
/// Armada I and the native rules do not.
#[test]
fn the_armada_two_family_scores_a_damage_special_by_damage_per_energy() {
    for profile in Profile::ALL {
        let expected = match profile {
            Profile::Native | Profile::Sta1Classic => None,
            Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => Some(2.5),
        };
        let (mut sim, db, casters, foe) = damage_scene(profile, 50, 20, |_| {});
        let score = utility_of(&sim, &db, casters[0]);
        match expected {
            Some(expected) => {
                let (score, target) = score.unwrap();
                assert!(close(score, expected), "{profile:?} {score:?}");
                assert_eq!(target, Target::Entity(foe), "{profile:?}");
                assert_eq!(casts(&sim.step(&[])), casters, "{profile:?}");
            }
            None => {
                assert_eq!(score, None, "{profile:?}");
                assert!(casts(&sim.step(&[])).is_empty(), "{profile:?}");
            }
        }
    }
}

/// Armada II family: more damage per energy wins, not more damage, whichever hardpoint it sits on. A damage special
/// that costs nothing beats every other special, also one of another kind, which beats a poor damage special.
#[test]
fn the_better_damage_per_energy_is_cast() {
    let damage = |damage, energy| (A2Effect::Damage, damage, energy);
    let polaron = (A2Effect::Polaron, 0, 10);
    for profile in ARMADA_TWO {
        for (better, worse) in [
            (damage(60, 20), damage(90, 45)), (damage(1, 0), damage(90, 30)), (damage(1, 0), polaron), (polaron, damage(1, 50)),
        ] {
            assert_eq!(chosen(profile, better, worse), ["automatic"; 2], "{profile:?} {better:?} {worse:?}");
            assert_eq!(chosen(profile, worse, better), ["other"; 2], "{profile:?} {better:?} {worse:?}");
        }
    }
}

/// Armada II family: a free special's score is the original's infinity, which the team's multipliers for a wounded
/// or attacking caster leave equal, so the first caster keeps the team's slot. A costly special's score does grow.
#[test]
fn multipliers_do_not_lift_one_free_special_over_another() {
    for profile in ARMADA_TWO {
        for (energy, first_wins) in [(0, true), (20, false)] {
            for wounded in [true, false] {
                let (mut sim, _, [first, second], foe) = scene_with_weapon(
                    profile, Control::Ai("skirmish".into()), false, A2Effect::Damage, A2Target::Entity,
                    |w| (w.damage, w.energy_cost) = (n(50), n(energy)),
                );
                if wounded {
                    sim.units.get_mut(second).unwrap().hull[0] = n(150);
                } else {
                    sim.weapons.set_attack(second, foe);
                }
                while sim.automatic_specials.get(PlayerId(0)).queued.is_none() {
                    assert!(sim.clock <= DEFAULT_READY + 1, "{profile:?}: nothing chosen");
                    sim.step(&[]);
                }
                let expected = if first_wins { first } else { second };
                assert_eq!(sim.automatic_specials.get(PlayerId(0)).queued.unwrap().caster, expected, "{profile:?} cost {energy} wounded {wounded}");
            }
        }
    }
}

/// Armada II family: a human player's craft cast it on their own too, at high special-weapon autonomy, at medium
/// with more than half of their energy, never at low; both on the same tick, without the team's interval.
#[test]
fn a_human_players_craft_cast_it_by_their_autonomy() {
    for profile in ARMADA_TWO {
        for (level, energy, expected) in [(2, 30.0, true), (1, 51.0, true), (1, 50.0, false), (0, 100.0, false)] {
            let (mut sim, db, casters, _) = scene_with_weapon(
                profile, Control::Human, false, A2Effect::Damage, A2Target::Entity, |w| (w.damage, w.energy_cost) = (n(50), n(20)),
            );
            for unit in casters {
                sim.autonomy.set_for_test(unit, [1, level]);
                set_energy(&mut sim, &db, unit, energy);
            }
            let expected = if expected { casters.to_vec() } else { vec![] };
            assert_eq!(casts(&sim.step(&[])), expected, "{profile:?} level {level} energy {energy}");
        }
    }
}

/// Armada II family: no score for a special without damage, and no cast beyond the weapon's `range` or without
/// the special energy.
#[test]
fn a_damage_special_needs_damage_range_and_energy() {
    for profile in ARMADA_TWO {
        let (sim, db, [caster, _], _) = damage_scene(profile, 0, 0, |_| {});
        assert_eq!(utility_of(&sim, &db, caster), None, "{profile:?} no damage");

        let (mut sim, _, _, _) = damage_scene(profile, 50, 20, |w| w.range = n(100));
        assert!(casts(&sim.step(&[])).is_empty(), "{profile:?} out of range");

        let (mut sim, db, [short, ready], _) = damage_scene(profile, 50, 20, |_| {});
        set_energy(&mut sim, &db, short, 19.0);
        assert_eq!(casts(&sim.step(&[])), [ready], "{profile:?} energy");
    }
}

/// Armada II family: a cloaking craft casts it only with `cloakEnable`.
#[test]
fn a_cloaking_craft_needs_the_key_for_a_damage_special() {
    for profile in ARMADA_TWO {
        for cloak_enable in [None, Some(true)] {
            let (mut sim, db, [cloaking, open], _) = scene_with(
                profile, Control::Ai("skirmish".into()), true, A2Effect::Damage, A2Target::Entity,
                |w| {
                    (w.damage, w.energy_cost, w.base.cloak_enable) = (n(50), n(20), cloak_enable);
                },
                |user, extra| {
                    let mut cloak = WeaponDef::new("fx_cloak", "cloakingdevice", WeaponKind::Beam);
                    cloak.effect_ticks = 300;
                    extra.push(cloak);
                    user.hardpoints.push(Hardpoint { weapon: DefRef::new("fx_cloak"), node: "hp02".into(), arc: None });
                },
            );
            // Out of energy until one of them is cloaking.
            for unit in [cloaking, open] {
                set_energy(&mut sim, &db, unit, 0.0);
            }
            let order = CommandKind::Order(Order::Cloak { units: vec![cloaking], on: true });
            assert!(casts(&sim.step(&[Command { player: PlayerId(0), seq: 0, kind: order }])).is_empty(), "{profile:?}");
            assert!(sim.specials.cloak_state(cloaking).is_some(), "{profile:?}");
            for unit in [cloaking, open] {
                set_energy(&mut sim, &db, unit, 100.0);
            }
            let expected = if cloak_enable.is_some() { vec![cloaking, open] } else { vec![open] };
            assert_eq!(casts(&sim.step(&[])), expected, "{profile:?} cloakEnable {cloak_enable:?}");
        }
    }
}

/// Special forces cast on their own only while they attack: the engines' attack routine does not ask for the flag,
/// the others do, also with an enemy taken on a search and destroy.
#[test]
fn a_special_forces_craft_casts_only_while_it_attacks() {
    use crate::command::{Command, CommandKind, Order};
    #[derive(Debug, Clone, Copy, PartialEq)]
    enum Task { Idle, Search, Attack }
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        for task in [Task::Idle, Task::Search, Task::Attack] {
            let (mut sim, db, casters, foe) = scene_with(
                profile, Control::Ai("skirmish".into()), true, A2Effect::Damage, A2Target::Entity,
                |w| (w.damage, w.energy_cost) = (n(50), n(20)),
                |user, extra| {
                    // Only a craft with a regular weapon attacks, and an idle one would pick its enemy itself.
                    if task == Task::Idle {
                        return;
                    }
                    // Only one that can move takes the search order.
                    user.movement = sta_content::MoveStats::from_f32(100.0, 1.5, 1.6, 1.6, 0.3);
                    let mut gun = WeaponDef::new("gun", "phaser", WeaponKind::Beam);
                    gun.range = n(360);
                    extra.push(gun);
                    user.hardpoints.push(Hardpoint { weapon: DefRef::new("gun"), node: "hp02".into(), arc: None });
                },
            );
            for id in casters {
                sim.switches.edit(id, |s| s.special_forces = true);
            }
            let units = casters.to_vec();
            let order = match task {
                Task::Idle => Order::Stop { units },
                Task::Search => Order::SearchAndDestroy { units },
                Task::Attack => Order::Attack { units, target: foe },
            };
            let mut commands = vec![Command { player: PlayerId(0), seq: 1, kind: CommandKind::Order(order) }];
            let special = db.key("automatic").unwrap();
            let mut cast = std::collections::BTreeSet::new();
            for _ in 0..10 {
                cast.extend(sim.step(&std::mem::take(&mut commands)).events.iter().filter_map(|event| match event {
                    SimEvent::Fired { shooter, weapon, .. } if *weapon == special => Some(*shooter),
                    _ => None,
                }));
            }
            assert_eq!(casters.iter().all(|&id| sim.weapons.attack_of(id) == Some(foe)), task != Task::Idle, "{profile:?} {task:?}");
            let searches = casters.iter().all(|&id| matches!(sim.scripted.job(id), Some(crate::orders::Job::SearchAndDestroy)));
            assert_eq!(searches, task == Task::Search, "{profile:?} {task:?}");
            let expected = if task == Task::Attack { casters.to_vec() } else { Vec::new() };
            assert_eq!(cast.into_iter().collect::<Vec<_>>(), expected, "{profile:?} {task:?}");
        }
    }
}
