//! The computer's choice to switch point defence on.

use sta_content::{A1SpecialDef, A1SpecialKind};

use super::*;

const GAMES: [Profile; 5] = [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];

/// A point defence laser that costs 20 a second, on craft with 100 points of energy.
fn laser(w: &mut WeaponDef) {
    w.kind = WeaponKind::PointDefence;
    w.class.0 = "pointdefenselaser".into();
    w.a2_special = None;
    w.a1_special = Some(A1SpecialDef::new(A1SpecialKind::PointDefense));
    w.base.special = Some(true);
    w.toggle = true;
    w.energy_cost = Fixed::from_int(20);
}

/// Four craft of one seat, or three, so that each has three allies near, or two; an enemy with `power` stands by.
fn squad(profile: Profile, control: Control, bypass: bool, four: bool, power: f64, edit: impl FnOnce(&mut WeaponDef)) -> (Sim, Vec<EntityId>) {
    let (mut sim, db, casters, _) = scene_on(
        profile, control, bypass, A2Effect::Polaron, A2Target::Entity, edit, |_, _| {},
        |enemy, _| enemy.attack_power = Some(Fixed::from_f64(power)), MapDef::empty(),
    );
    let mut squad = casters.to_vec();
    for x in [-200.0, 200.0].into_iter().take(if four { 2 } else { 1 }) {
        squad.push(sim.spawn_def(db.key("caster").unwrap(), PlayerId(0), Vec3::from_f32([x, 0.0, 0.0]), (Fixed::ZERO, Fixed::ONE)).unwrap());
    }
    (sim, squad)
}

fn switched(out: &TickOutput) -> Vec<(EntityId, bool)> {
    out.events.iter().filter_map(|event| match event {
        SimEvent::PointDefenceChanged { id, on } => Some((*id, *on)),
        _ => None,
    }).collect()
}

/// On after an enemy hit of the last second with three allies near, not with two; and never off by the computer, only
/// when the energy is empty.
#[test]
fn a_hit_among_three_allies_switches_point_defence_on_until_the_energy_is_empty() {
    for profile in GAMES {
        for four in [false, true] {
            let (mut sim, squad) = squad(profile, Control::Ai("skirmish".into()), true, four, 0.0, laser);
            assert!(switched(&sim.step(&[])).is_empty(), "{profile:?}: quiet");
            sim.alerts.stamp(squad[0], sim.clock);
            let on = switched(&sim.step(&[]));
            assert_eq!(on, if four { vec![(squad[0], true)] } else { vec![] }, "{profile:?}");
            if !four {
                continue;
            }
            let quiet: Vec<_> = (0..60).flat_map(|_| switched(&sim.step(&[]))).collect();
            assert_eq!(quiet, [], "{profile:?}: two quiet seconds leave it on");
            let empty: Vec<_> = (0..120).flat_map(|_| switched(&sim.step(&[]))).collect();
            assert_eq!(empty, [(squad[0], false)], "{profile:?}: the energy is empty");
        }
    }
}

#[test]
fn a_hit_of_more_than_a_second_ago_is_forgotten() {
    for profile in GAMES {
        let (mut sim, squad) = squad(profile, Control::Ai("skirmish".into()), true, true, 0.0, laser);
        for _ in 0..TICK_HZ * 2 {
            assert!(switched(&sim.step(&[])).is_empty(), "{profile:?}: quiet");
        }
        sim.alerts.stamp(squad[0], sim.clock - Tick::from(TICK_HZ));
        assert!(switched(&sim.step(&[])).is_empty(), "{profile:?}");
    }
}

/// Armada I also switches it on without a hit, by half the attack power of the enemies near.
#[test]
fn armada_one_also_goes_by_the_enemies_near() {
    for profile in GAMES {
        let (mut sim, squad) = squad(profile, Control::Ai("skirmish".into()), true, true, 0.4, laser);
        let on = switched(&sim.step(&[]));
        let all: Vec<_> = squad.iter().map(|&id| (id, true)).collect();
        assert_eq!(on, if profile == Profile::Sta1Classic { all } else { vec![] }, "{profile:?}");
    }
}

/// The choice is that of all specials: one craft of the team at a time, and it leaves a point defence that is on alone.
#[test]
fn one_craft_of_a_team_switches_at_a_time() {
    for profile in GAMES {
        let (mut sim, squad) = squad(profile, Control::Ai("skirmish".into()), false, true, 0.0, laser);
        let mut on = Vec::new();
        for _ in 0..DEFAULT_READY + 5 {
            for &id in &squad {
                sim.alerts.stamp(id, sim.clock);
            }
            on.extend(switched(&sim.step(&[])));
        }
        assert_eq!(on.len(), 1, "{profile:?}: {on:?}");
        assert!(on[0].1, "{profile:?}");
    }
}

/// A player's craft with full special weapon autonomy chooses by the same routine (read from the executable, static).
#[test]
fn a_players_craft_with_high_autonomy_switches_it_on_too() {
    for profile in ARMADA_TWO {
        let (mut sim, squad) = squad(profile, Control::Human, false, true, 0.0, laser);
        assert!(switched(&sim.step(&[raise_autonomy(&squad)])).is_empty());
        sim.alerts.stamp(squad[0], sim.clock);
        assert_eq!(switched(&sim.step(&[])), [(squad[0], true)], "{profile:?}");
    }
}

/// The hooks' ordnance defence scores only with a target, and such a weapon needs none: the computer leaves it off.
/// Roots switches on one that costs nothing, without a hit or an ally.
#[test]
fn only_roots_chooses_an_ordnance_defence_and_only_a_free_one() {
    for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        for cost in [0, 40] {
            let (mut sim, squad) = squad(profile, Control::Human, false, true, 0.4, |w| {
                laser(w);
                w.class.0 = "ordnancedefenseweapon".into();
                w.ordnance_defence = true;
                w.a1_special = None;
                w.toggle = false;
                w.energy_cost = Fixed::from_int(cost);
            });
            sim.alerts.stamp(squad[1], sim.clock);
            let chosen = profile == Profile::Fo4 && cost == 0;
            assert_eq!(switched(&sim.step(&[raise_autonomy(&squad[..1])])), if chosen { vec![(squad[0], true)] } else { vec![] }, "{profile:?}, cost {cost}");
            let order = Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(Order::Special { units: vec![squad[0]], slot: 0, target: Target::None }) };
            assert_eq!(switched(&sim.step(&[order])), if chosen { vec![] } else { vec![(squad[0], true)] }, "{profile:?}, cost {cost}: an order");
        }
    }
}
