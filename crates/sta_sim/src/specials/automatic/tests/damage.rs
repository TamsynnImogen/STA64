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

/// The weapons the first step's shots came from, for casters that carry a special of (damage, energy) `first`
/// and one of `second`.
fn chosen(profile: Profile, first: (i32, i32), second: (i32, i32)) -> Vec<String> {
    let set = |w: &mut WeaponDef, (damage, energy): (i32, i32)| {
        w.damage = n(damage);
        w.energy_cost = n(energy);
    };
    let (mut sim, db, _, _) = scene_with(
        profile, Control::Ai("skirmish".into()), true, A2Effect::Damage, A2Target::Entity, |w| set(w, first),
        |user, extra| {
            let mut other = WeaponDef::new("other", "cannon", WeaponKind::Projectile);
            other.initial_shot_delay_modifier = Some(Fixed::ZERO);
            other.range = n(360);
            other.refire = Tick::from(TICK_HZ) * 20;
            other.a2_special = Some(A2SpecialDef {
                target: A2Target::Entity, effect: A2Effect::Damage, duration: 1, flight: 1, max_targets: 1, hit_condition: 2, projectile: false,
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

/// Whether the computer uses a special that only does damage: the Armada II family does, by damage per energy;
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

/// Armada II family: more damage per energy wins, not more damage, whichever hardpoint it sits on; a special that
/// costs nothing beats every other.
#[test]
fn the_better_damage_per_energy_is_cast() {
    for profile in ARMADA_TWO {
        for (better, worse) in [((60, 20), (90, 45)), ((1, 0), (90, 30))] {
            assert_eq!(chosen(profile, better, worse), ["automatic"; 2], "{profile:?} {better:?}");
            assert_eq!(chosen(profile, worse, better), ["other"; 2], "{profile:?} {better:?}");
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
