//! Area launchers in the automatic choice: the hologram emitter's and the micro drain's scores, and the reach asked
//! where no target is needed.

use sta_content::stock_special::StockSpecial;

use super::*;

const HOLOGRAM: A2Effect = A2Effect::Stock(StockSpecial::HoloEmitter);
const DRAIN: A2Effect = A2Effect::MicroDrain { system: 0, per_second: Fixed::ONE };

/// The games whose automatic choice runs.
const GAMES: [Profile; 5] = [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];

/// Two casters with an area missile of `effect`, aimed as `target`, before `enemies` enemies, the nearest at 224.
fn area_scene(
    profile: Profile, effect: A2Effect, target: A2Target, enemies: usize, edit: impl FnOnce(&mut WeaponDef),
) -> (Sim, Arc<ContentDb>, [EntityId; 2], EntityId) {
    let (mut sim, db, casters, foe) = scene_with_weapon(profile, Control::Ai("skirmish".into()), true, effect, target, |w| {
        w.launcher = sta_content::ClassLabel::new("areamissile");
        w.area_launcher = true;
        w.base.targets.ai_location = (target == A2Target::Point).then_some(true);
        edit(w);
    });
    for i in 1..enemies {
        let at = Vec3::from_f32([0.0, 0.0, 200.0 + 20.0 * i as f32]);
        sim.spawn_def(db.key("target").unwrap(), PlayerId(1), at, (Fixed::ZERO, Fixed::ONE)).unwrap();
    }
    (sim, db, casters, foe)
}

/// Whether `profile`'s automatic choice scores the situation for these effects.
fn scores_the_situation(profile: Profile) -> bool {
    match profile {
        Profile::Native | Profile::Sta1Classic => false,
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
    }
}

/// The hologram emitter needs three assessed enemies; then it scores a tenth of their summed `attackPower`, in Roots
/// too, plus up to a half, however the launcher is aimed. Armada I has no score for it.
#[test]
fn a_hologram_emitter_is_cast_at_three_enemies() {
    for profile in GAMES {
        for target in [A2Target::Entity, A2Target::Immediate, A2Target::Point] {
            let name = format!("{profile:?} {target:?}");
            let (sim, db, [first, _], _) = area_scene(profile, HOLOGRAM, target, 2, |_| {});
            assert_eq!(utility_of(&sim, &db, first), None, "{name}: two");
            let (sim, db, [first, _], _) = area_scene(profile, HOLOGRAM, target, 3, |_| {});
            let score = utility_of(&sim, &db, first).map(|(score, _)| score);
            if !scores_the_situation(profile) {
                assert_eq!(score, None, "{name}");
                continue;
            }
            // Every unit candidate draws anew and the best counts.
            let mut rng = sim.rng.clone();
            let draws = if target == A2Target::Entity { 3 } else { 1 };
            let draw = (0..draws).map(|_| utility::hologram_draw(&mut rng)).max().unwrap();
            assert!(draw <= Fixed::from_f64(0.5));
            assert!(close(score.unwrap() - draw, 3.0 * 0.5 * 0.1), "{name}: {score:?}");
        }
    }
}

/// The computer casts it at a crowd and leaves it alone before two enemies.
#[test]
fn a_computer_disguises_a_crowd() {
    for profile in ARMADA_TWO {
        let (mut sim, _, _, _) = area_scene(profile, HOLOGRAM, A2Target::Entity, 2, |_| {});
        assert!(casts(&sim.step(&[])).is_empty(), "{profile:?}: two");
        let (mut sim, _, casters, foe) = area_scene(profile, HOLOGRAM, A2Target::Entity, 3, |w| {
            let rule = w.a2_special.as_mut().unwrap();
            (rule.duration, rule.flight) = (60, 100);
        });
        assert_eq!(casts(&sim.step(&[])), casters, "{profile:?}: three");
        sim.step(&[]);
        assert_eq!(sim.perceived_owner(foe), Some(PlayerId(0)), "{profile:?}: the nearest wears the caster's side");
    }
}

/// The micro drain scores a quarter for each assessed enemy, at most 1, however its launcher is aimed. Armada I
/// scores it only without a target.
#[test]
fn a_micro_drain_scores_the_enemies_in_view() {
    for profile in GAMES {
        for target in [A2Target::Entity, A2Target::Immediate, A2Target::Point] {
            let scored = scores_the_situation(profile) || target == A2Target::Immediate;
            for (enemies, expected) in [(1, 0.25), (3, 0.75), (6, 1.0)] {
                let (sim, db, [first, _], _) = area_scene(profile, DRAIN, target, enemies, |_| {});
                let score = utility_of(&sim, &db, first).map(|(score, _)| score);
                assert_eq!(score, scored.then(|| Fixed::from_f64(expected)), "{profile:?} {target:?} {enemies}");
            }
        }
        if scores_the_situation(profile) {
            let (mut sim, _, casters, _) = area_scene(profile, DRAIN, A2Target::Entity, 1, |_| {});
            assert_eq!(casts(&sim.step(&[])), casters, "{profile:?}: cast");
        }
    }
}

/// An area launcher that needs no target is scored only with an enemy within its range, so that the computer does not
/// pay for a launch at nobody; one that targets allied craft does not ask. Armada I does not ask here either.
#[test]
fn an_untargeted_area_launcher_waits_for_an_enemy_in_reach() {
    for profile in GAMES {
        let score = |range: i32, allied: Option<bool>| {
            let (sim, db, [first, _], _) = area_scene(profile, DRAIN, A2Target::Immediate, 1, |w| {
                w.range = Fixed::from_int(range);
                w.base.targets.allied_craft = allied;
            });
            utility_of(&sim, &db, first).is_some()
        };
        assert!(score(300, None), "{profile:?}: in reach");
        assert_eq!(score(150, None), !scores_the_situation(profile), "{profile:?}: out of reach");
        assert!(score(150, Some(true)), "{profile:?}: for allied craft");
    }
    for profile in ARMADA_TWO {
        let (mut sim, _, _, _) = area_scene(profile, DRAIN, A2Target::Immediate, 1, |w| w.range = Fixed::from_int(150));
        assert!(casts(&sim.step(&[])).is_empty(), "{profile:?}: not paid");
    }
}

/// Armada II family: a mine layer waits for an enemy in its range as well, a player's or a computer player's, standing
/// or attacking, so that no craft spends its energy on mines with nobody near. Before: it laid them all the time.
#[test]
fn a_mine_layer_waits_for_an_enemy_in_reach() {
    let mine = A2Effect::Stock(StockSpecial::GravityMine { fraction: Fixed::from_f64(0.5), radius: Fixed::from_int(100) });
    for profile in ARMADA_TWO {
        for control in [Control::Human, Control::Ai("skirmish".into())] {
            for (enemy_at, attacking, lays) in [
                (Some(250), false, true), (Some(250), true, true), (Some(546), false, false), (Some(546), true, false), (None, false, false),
            ] {
                let (mut sim, _, [craft, other], foe) = scene_with_weapon(
                    profile, control.clone(), true, mine, A2Target::Immediate, |w| w.range = Fixed::from_int(400),
                );
                sim.autonomy.set_for_test(craft, [0, 2]);
                sim.autonomy.set_for_test(other, [0, 0]);
                let from = sim.units.get(craft).unwrap().pos;
                match enemy_at {
                    Some(z) => sim.units.get_mut(foe).unwrap().pos = Vec3 { z: from.z + Fixed::from_int(z), ..from },
                    None => { sim.units.remove(foe); }
                }
                sim.units.get_mut(other).unwrap().pos = Vec3 { z: from.z - Fixed::from_int(5000), ..from };
                if attacking {
                    sim.weapons.set_attack(craft, foe);
                }
                let laid = casts(&sim.step(&[])).contains(&craft);
                assert_eq!(laid, lays, "{profile:?} {control:?}, enemy at {enemy_at:?}, attacking {attacking}");
            }
        }
    }
}

/// Armada II family: an enemy marked invalid for the caster's team does not count as the enemy in reach.
#[test]
fn a_marked_enemy_does_not_open_the_reach() {
    for profile in ARMADA_TWO {
        let (mut sim, db, [first, _], foe) = area_scene(profile, DRAIN, A2Target::Immediate, 1, |_| {});
        assert!(utility_of(&sim, &db, first).is_some(), "{profile:?}");
        sim.invalid_targets.mark_now(foe, PlayerId(0));
        assert_eq!(utility_of(&sim, &db, first), None, "{profile:?}: marked");
    }
}
