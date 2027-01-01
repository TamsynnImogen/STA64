//! The victory rules on their own: seats and numbers in, winners out. No match is built.

use super::*;
use crate::relations::Relations;

const fn p(id: u8) -> PlayerId {
    PlayerId(id)
}

/// Seats 0 and 1 on team 0, 2 and 3 on team 1.
const SEATS: [(PlayerId, TeamId); 4] = [(p(0), TeamId(0)), (p(1), TeamId(0)), (p(2), TeamId(1)), (p(3), TeamId(1))];

fn out(objectives: &mut Objectives, seats: &[u8]) {
    for &seat in seats {
        objectives.eliminate(p(seat), &mut Vec::new());
    }
}

fn winners(objectives: &Objectives) -> Option<Vec<PlayerId>> {
    objectives.winners(Diplomacy::new(&SEATS, &Relations::new()))
}

/// The map modes count, each alone (Capture the Flag: `capture_flag`). Elimination and Armada I's diplomacy
/// do not.
#[test]
fn only_a_victory_mode_of_the_map_is_a_special_mode() {
    let none = Objectives::default();
    let mut plain = none.clone();
    out(&mut plain, &[1]);
    plain.seats.armada_one = Some(ArmadaOneVictory::new(ArmadaOneDiplomacy::Alliances));
    assert!(!none.special_mode_on() && !plain.special_mode_on());
    for mode in [
        Objectives { collect_latinum: CollectLatinum::new(Fixed::ONE), ..none.clone() },
        Objectives { planet_majority: Some(PlanetMajority { planets: vec![], winners: None }), ..none.clone() },
        Objectives { defended_planets: vec![(p(0), None)], ..none.clone() },
        Objectives { assault: Some(Assault { duration: Fixed::ZERO, winners: None }), ..none.clone() },
    ] {
        assert!(mode.special_mode_on(), "{mode:?}");
    }
}

#[test]
fn latinum_of_an_eliminated_or_idle_seat_does_not_count() {
    let stock = |player: PlayerId| Fixed::from_int([600, 500, 600, 400][usize::from(player.0)]);
    let start = Objectives { collect_latinum: CollectLatinum::new(Fixed::from_int(1000)), ..Default::default() };

    let mut both = start.clone();
    both.check_collect_latinum(&SEATS, &[], stock);
    assert_eq!(winners(&both), Some(SEATS.map(|(p, _)| p).to_vec()), "both teams reach it on one tick");

    let mut one = start.clone();
    out(&mut one, &[1]);
    one.check_collect_latinum(&SEATS, &[], stock);
    assert_eq!(winners(&one), Some(vec![p(2), p(3)]));

    let mut nobody = start;
    out(&mut nobody, &[1]);
    nobody.check_collect_latinum(&SEATS, &[p(3)], stock);
    assert_eq!(winners(&nobody), None);
}

/// More than half of the planets at the start, allies together; what is gone or held by a seat that is out
/// does not count, and the number needed stays.
#[test]
fn a_team_needs_more_than_half_of_the_first_planets() {
    let planets: Vec<_> = (1..=4).map(EntityId).collect();
    let check = |owners: [Option<u8>; 4], eliminated: &[u8]| {
        let mut objectives = Objectives { planet_majority: Some(PlanetMajority { planets: planets.clone(), winners: None }), ..Default::default() };
        out(&mut objectives, eliminated);
        objectives.check_planet_majority(&SEATS, |id| owners[id.0 as usize - 1].map(PlayerId));
        let first = winners(&objectives);
        objectives.check_planet_majority(&SEATS, |_| Some(p(2)));
        (first.clone(), first.is_none() || winners(&objectives) == first)
    };
    assert_eq!(check([Some(0), Some(0), Some(2), Some(3)], &[]), (None, true), "half is not enough");
    assert_eq!(check([Some(0), Some(0), None, None], &[]), (None, true), "the lost planets still count as wanted");
    assert_eq!(check([Some(0), Some(1), Some(1), Some(3)], &[]), (Some(vec![p(0), p(1)]), true), "allies together, for good");
    assert_eq!(check([Some(0), Some(0), Some(1), Some(3)], &[1]), (None, true), "a seat that is out");
    assert_eq!(check([Some(0), Some(0), Some(0), Some(3)], &[1]), (Some(vec![p(0)]), true));
}

#[test]
fn assault_ends_after_its_deadline_for_what_is_left_of_team_0() {
    let relations = Relations::new();
    let check = |duration: i32, clock: Tick, idle: &[PlayerId], eliminated: &[u8]| {
        let mut objectives = Objectives { assault: Some(Assault { duration: Fixed::from_int(duration), winners: None }), ..Default::default() };
        out(&mut objectives, eliminated);
        objectives.check_assault(clock, Diplomacy::new(&SEATS, &relations), idle);
        objectives.assault.unwrap().winners
    };
    let last = Tick::from(10 * TICK_HZ) - 1;
    assert_eq!(check(10, last, &[], &[]), None, "the deadline itself is still play");
    assert_eq!(check(10, last + 1, &[], &[]), Some(vec![p(0), p(1)]));
    assert_eq!(check(10, last + 1, &[p(1)], &[]), Some(vec![p(0)]), "an idle seat wins nothing");
    assert_eq!(check(10, last + 1, &[], &[0]), Some(vec![p(1)]));
    assert_eq!(check(10, last + 1, &[], &[2, 3]), None, "won by elimination before");
    assert_eq!(check(0, 1_000_000, &[], &[]), None, "no deadline on the map");
}
