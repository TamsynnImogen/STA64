//! The AI-team flags a mission script writes (`ai_team`), over the fake content.

use std::sync::Arc;

use sta_content::{ContentDb, MapDef, Profile};
use sta_core::TeamId;

use crate::command::Edit;
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{PlayerId, Sim};

/// Seat 1 human, seat 2 a mission's computer side (idle), seat 3 a skirmish computer player.
fn game(profile: Profile) -> Sim {
    let base = sta_content::fake::db();
    let mut b = ContentDb::builder().profile(profile).features(profile.features());
    for w in base.weapons() {
        b = b.weapon(w.clone());
    }
    for u in base.units() {
        b = b.unit(u.clone());
    }
    let mut map = MapDef::empty();
    map.mission = Some("fx_mission.lua".into());
    let seat = |id, control| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control };
    Sim::from_setup(&GameSetup {
        seed: 2,
        map: Arc::new(map),
        content: Arc::new(b.build().unwrap()),
        players: vec![seat(1, Control::Human), seat(2, Control::Idle), seat(3, Control::Ai("skirmish".into()))],
        options: GameOptions::default(),
    })
}

fn set(seat: u8, ai: bool, lobby: bool) -> Edit {
    Edit::AiTeam { seat: PlayerId(seat), ai, lobby }
}

#[test]
fn set_is_ai_team_lasts_on_a_human_seat_and_is_forced_back_on_a_computer_seat() {
    let mut sim = game(Profile::Fo4);
    assert!(!sim.computer_seat(PlayerId(1)));
    assert!(sim.apply_edit(PlayerId::SCRIPT, &set(1, true, false)));
    assert!(sim.computer_seat(PlayerId(1)));
    assert!(sim.apply_edit(PlayerId::SCRIPT, &set(1, false, false)));
    assert!(!sim.computer_seat(PlayerId(1)));
    for seat in [2, 3] {
        assert!(sim.apply_edit(PlayerId::SCRIPT, &set(seat, false, false)), "accepted, without effect");
        assert!(sim.computer_seat(PlayerId(seat)), "seat {seat}");
        assert_eq!(sim.script_ai_team(PlayerId(seat)), None);
    }
}

#[test]
fn a_computer_seat_made_human_keeps_what_set_is_ai_team_gives_it() {
    let mut sim = game(Profile::Sta2Classic);
    assert!(sim.apply_edit(PlayerId::SCRIPT, &set(2, false, true)));
    assert!(!sim.computer_seat(PlayerId(2)));
    assert!(sim.apply_edit(PlayerId::SCRIPT, &set(2, true, false)));
    assert!(sim.computer_seat(PlayerId(2)));
    assert!(sim.apply_edit(PlayerId::SCRIPT, &set(2, false, false)));
    assert!(!sim.computer_seat(PlayerId(2)));
    // Made a computer seat again: forced back once more.
    assert!(sim.apply_edit(PlayerId::SCRIPT, &set(2, true, true)));
    assert!(sim.apply_edit(PlayerId::SCRIPT, &set(2, false, false)));
    assert!(sim.computer_seat(PlayerId(2)));
}

#[test]
fn the_edit_is_refused_outside_the_armada_two_family_for_unknown_seats_and_for_is_ai_on_a_human_seat() {
    for profile in [Profile::Sta1Classic, Profile::Native] {
        let mut sim = game(profile);
        assert!(!sim.apply_edit(PlayerId::SCRIPT, &set(1, true, false)), "{profile:?}");
        assert!(!sim.computer_seat(PlayerId(1)), "{profile:?}");
    }
    let mut sim = game(Profile::Fo3);
    assert!(!sim.apply_edit(PlayerId::SCRIPT, &set(7, true, false)));
    assert!(!sim.apply_edit(PlayerId::SCRIPT, &set(1, true, true)));
    assert!(!sim.computer_seat(PlayerId(1)));
}

#[test]
fn the_flags_are_saved_and_hashed() {
    let mut sim = game(Profile::Fo4);
    let before = sim.digest();
    let blank = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).expect("loads");
    assert_eq!(blank.digest(), before, "no flag, no change");
    assert!(sim.apply_edit(PlayerId::SCRIPT, &set(1, true, false)));
    assert!(sim.apply_edit(PlayerId::SCRIPT, &set(2, false, true)));
    assert_ne!(sim.digest(), before);
    let back = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).expect("loads");
    assert_eq!(back.ai_team_rows(), [(PlayerId(1), true, false), (PlayerId(2), false, true)]);
    assert_eq!((back.digest(), back.snapshot()), (sim.digest(), sim.snapshot()));
}

#[test]
fn a_bad_record_is_refused() {
    let sim = game(Profile::Fo4);
    let computer = |p: PlayerId| sim.setup_computer_seat(p);
    let ok = super::restore(vec![(PlayerId(1), true, false), (PlayerId(2), false, true)], &sim.players, computer, true);
    assert!(ok.is_some());
    for rows in [
        vec![(PlayerId(2), true, false), (PlayerId(1), true, false)],
        vec![(PlayerId(9), true, false)],
        vec![(PlayerId(1), false, true)],
    ] {
        assert!(super::restore(rows.clone(), &sim.players, computer, true).is_none(), "{rows:?}");
    }
    assert!(super::restore(vec![(PlayerId(1), true, false)], &sim.players, computer, false).is_none());
}

/// The setup's own state is no script flag: a write that gives it leaves no row and no digest change.
#[test]
fn a_write_of_the_setups_own_state_stores_nothing() {
    let mut sim = game(Profile::Fo4);
    let before = sim.digest();
    for edit in [set(2, true, true), set(3, true, true), set(1, false, false)] {
        assert!(sim.apply_edit(PlayerId::SCRIPT, &edit));
        assert!(sim.ai_team_rows().is_empty(), "{edit:?}");
    }
    for edit in [set(1, true, false), set(1, false, false), set(2, false, true), set(2, true, true)] {
        assert!(sim.apply_edit(PlayerId::SCRIPT, &edit));
    }
    assert!(sim.ai_team_rows().is_empty(), "taken back");
    assert_eq!(sim.digest(), before);
}

/// A player left for good: the seat is a computer's on every peer from the command's tick, in
/// every game, and stays one in a snapshot.
#[test]
fn a_computer_takes_over_a_human_seat_once_and_it_is_saved_and_hashed() {
    use crate::command::{Command, CommandKind};
    let takeover = |seat: PlayerId| Command { player: seat, seq: 1, kind: CommandKind::ComputerTakesOver };
    for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4, Profile::Native] {
        let mut sim = game(profile);
        let before = sim.digest();
        assert_eq!(sim.ai_seats, [PlayerId(3)], "{profile:?}");
        assert!(!sim.computer_seat(PlayerId(1)), "{profile:?}");
        // Only a computer seat may send a scouting plan.
        let scouting = Command { player: PlayerId(1), seq: 2, kind: CommandKind::ScoutPlan(crate::command::ScoutPlan { roam: crate::Fixed::ONE }) };
        assert!(!sim.apply(&scouting), "{profile:?}: a human seat's plan is refused");
        // The script's seat, a seat the match lacks, an idle seat and a computer's seat are refused.
        for seat in [PlayerId::SCRIPT, PlayerId(7), PlayerId(2), PlayerId(3)] {
            assert!(!sim.apply(&takeover(seat)), "{profile:?}: seat {seat:?}");
        }
        assert_eq!(sim.digest(), before, "{profile:?}: a refused takeover changes nothing");
        assert!(sim.apply(&takeover(PlayerId(1))), "{profile:?}");
        assert_eq!(sim.ai_seats, [PlayerId(1), PlayerId(3)], "{profile:?}: ascending, as the lookups need");
        assert!(sim.computer_seat(PlayerId(1)) && sim.setup_computer_seat(PlayerId(1)), "{profile:?}");
        assert_ne!(sim.digest(), before, "{profile:?}: peers that differ in it are out of step");
        assert!(!sim.apply(&takeover(PlayerId(1))), "{profile:?}: once");
        assert!(sim.apply(&scouting), "{profile:?}: the computer's plan for the seat is taken now");
        // The level only where a computer's craft cloak by it.
        let level = sim.ai_levels.iter().find(|row| row.0 == PlayerId(1)).map(|row| row.1);
        let by_level = crate::specials::cloak_rules::computer_cloak(profile).is_some();
        assert_eq!(level, by_level.then_some(sta_content::AiDifficulty::Medium), "{profile:?}");
        let back = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).expect("loads");
        assert_eq!(back.ai_seats, sim.ai_seats, "{profile:?}");
        assert_eq!((back.digest(), back.snapshot()), (sim.digest(), sim.snapshot()), "{profile:?}");
    }
}
