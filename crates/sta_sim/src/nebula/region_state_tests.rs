//! #1485: nebulae a mission moved or removed (`regions::state`), on authored data only.

use std::sync::Arc;

use sta_content::{MapDef, Profile, RegionKind, RegionShape};
use sta_core::{Fixed, PlayerId, TeamId};

use super::tests::{content, content_in, neb, nebula, put, run, sim_with, v};
use crate::{Sim, WorldSource};
use crate::command::{Command, CommandKind, Edit, RegionEdit};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};

fn edit(sim: &mut Sim, e: RegionEdit) -> bool {
    let out = sim.step(&[Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(Edit::Region(e)) }]);
    !out.events.iter().any(|ev| matches!(ev, crate::event::SimEvent::Rejected { .. }))
}

/// The hull a unit loses over a second from now.
fn loss(sim: &mut Sim, id: sta_core::EntityId) -> Fixed {
    let before = sim.unit(id).unwrap().hull[0];
    run(sim, 30);
    before - sim.unit(id).unwrap().hull[0]
}

/// A damaging nebula at (1000, 1000), radius 200, then an asteroid field.
fn world() -> Sim {
    let field = sta_content::Region { kind: RegionKind::AsteroidField, odf: "fx_moon".into(), shape: RegionShape::Sphere { centre: v(6000, 6000), radius: Fixed::from_int(100) } };
    sim_with(vec![neb("fx_burn", v(1000, 1000), 200), field], content(false))
}

#[test]
fn removing_a_nebula_never_moved_ends_its_effect() {
    let mut sim = world();
    let craft = put(&mut sim, "fx_cruiser", 1, v(1000, 1000));
    assert!(loss(&mut sim, craft) > Fixed::ZERO, "the nebula burns");
    assert!(edit(&mut sim, RegionEdit::Remove(0)));
    run(&mut sim, 1);
    assert_eq!(loss(&mut sim, craft), Fixed::ZERO, "removed: no effect left");
    assert!(sim.view().region_rows.iter().any(|(i, r)| *i == 0 && r.removed));
}

#[test]
fn a_moved_nebula_acts_where_the_map_placed_it() {
    let mut sim = world();
    let home = put(&mut sim, "fx_cruiser", 1, v(1000, 1000));
    let away = put(&mut sim, "fx_cruiser", 1, v(3000, 3000));
    assert!(edit(&mut sim, RegionEdit::Move(0, v(3000, 3000))));
    assert!(loss(&mut sim, home) > Fixed::ZERO, "the effect stays at the map position");
    assert_eq!(loss(&mut sim, away), Fixed::ZERO, "only the drawing moved");
    assert_eq!(sim.view().region_rows, [(0, crate::RegionState { removed: false, drawn: v(3000, 3000) })]);
}

#[test]
fn removing_a_moved_nebula_leaves_its_effect_at_both_places() {
    let mut sim = world();
    let home = put(&mut sim, "fx_cruiser", 1, v(1000, 1000));
    let away = put(&mut sim, "fx_cruiser", 1, v(3000, 3000));
    let clear = put(&mut sim, "fx_cruiser", 1, v(5000, 1000));
    assert!(edit(&mut sim, RegionEdit::Move(0, v(3000, 3000))));
    assert!(edit(&mut sim, RegionEdit::Remove(0)));
    let (h, a, c) = (loss(&mut sim, home), loss(&mut sim, away), loss(&mut sim, clear));
    assert!(h > Fixed::ZERO, "the map position still burns");
    assert!(a > Fixed::ZERO, "the last drawn position burns too");
    assert_eq!(c, Fixed::ZERO);
    assert_eq!(sim.view().region_rows, [(0, crate::RegionState { removed: true, drawn: v(3000, 3000) })]);
}

#[test]
fn a_region_edit_needs_a_nebula_still_there() {
    let mut sim = world();
    assert!(!edit(&mut sim, RegionEdit::Remove(1)), "an asteroid field");
    assert!(!edit(&mut sim, RegionEdit::Move(1, v(0, 0))), "an asteroid field");
    assert!(!edit(&mut sim, RegionEdit::Remove(2)), "no such region");
    assert!(edit(&mut sim, RegionEdit::Remove(0)));
    assert!(!edit(&mut sim, RegionEdit::Remove(0)), "already removed");
    assert!(!edit(&mut sim, RegionEdit::Move(0, v(0, 0))), "removed");
}

#[test]
fn region_state_is_saved_hashed_and_replayed() {
    let mut sim = world();
    let before = sim.digest();
    let untouched = Sim::from_snapshot(&sim.snapshot(), Some(content(false))).unwrap();
    assert_eq!(untouched.digest(), before, "no rows: the digest is as before");
    assert!(edit(&mut sim, RegionEdit::Move(0, v(3000, 3000))));
    let moved = sim.digest();
    assert_ne!(moved, before);
    assert!(edit(&mut sim, RegionEdit::Remove(0)));
    assert_ne!(sim.digest(), moved);
    let restored = Sim::from_snapshot(&sim.snapshot(), Some(content(false))).unwrap();
    assert_eq!(restored.region_states, sim.region_states);
    assert_eq!(restored.digest(), sim.digest());
    // Format 65 has no record: it loads with no rows.
    let old = Sim::from_snapshot(&crate::snapshot::without_region_states(&sim.snapshot()), Some(content(false))).unwrap();
    assert!(old.region_states.is_empty());

    // A replay carries the edits and the map's nebula labels.
    let mut map = MapDef::empty();
    map.regions = vec![neb("fx_burn", v(1000, 1000), 200)];
    map.region_labels = vec![sta_content::RegionLabel { region: 0, label: "Cloud".into() }];
    let setup = GameSetup {
        seed: 3,
        map: Arc::new(map),
        content: content(false),
        players: vec![PlayerSetup { id: PlayerId(1), team: TeamId(1), race: "fx".into(), control: Control::Idle }],
        options: GameOptions::default(),
    };
    let mut rec = crate::replay::Recorder::new(&setup);
    let cmd = |e| Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(Edit::Region(e)) };
    rec.step(&[cmd(RegionEdit::Move(0, v(2000, 2000)))]);
    rec.step(&[cmd(RegionEdit::Remove(0))]);
    for _ in 0..30 {
        rec.step(&[]);
    }
    let digest = rec.sim().digest();
    let replay = crate::replay::Replay::decode(&rec.finish().encode()).unwrap();
    assert_eq!(replay.map.region_labels, [sta_content::RegionLabel { region: 0, label: "Cloud".into() }]);
    let played = replay.play(content(false)).unwrap();
    assert_eq!(played.digest(), digest);
    assert!(played.region_states.is_removed(0));
}

/// A map nebula whose class sets `lifeTimer` goes when it runs out: two seconds of updates take the
/// timer to zero, the next below it, and the one after deletes the nebula; 0 or no key stays (read
/// from the executables, static).
#[test]
fn a_map_nebula_goes_when_its_life_timer_runs_out() {
    let mut sim = sim_with(vec![neb("fx_fading", v(1000, 1000), 200), neb("fx_burn", v(3000, 3000), 200)], content(false));
    let inside = put(&mut sim, "fx_cruiser", 1, v(1000, 1000));
    run(&mut sim, 61);
    assert!(sim.view().region_rows.is_empty(), "still there after 61 updates");
    run(&mut sim, 1);
    assert_eq!(sim.view().region_rows, [(0, crate::RegionState { removed: true, drawn: v(1000, 1000) })], "gone in the 62nd");
    run(&mut sim, 1);
    assert_eq!(loss(&mut sim, inside), Fixed::ZERO, "no effect left");
    run(&mut sim, 300);
    assert_eq!(sim.view().region_rows.len(), 1, "a nebula without lifeTimer stays");
}

/// A negative `lifeTimer` is below zero at once: the nebula goes in its first update.
#[test]
fn a_map_nebula_with_a_negative_life_timer_goes_at_once() {
    let mut sim = sim_with(vec![neb("fx_spent", v(1000, 1000), 200)], content(false));
    let inside = put(&mut sim, "fx_cruiser", 1, v(1000, 1000));
    run(&mut sim, 1);
    assert!(sim.view().region_rows.iter().any(|(i, r)| *i == 0 && r.removed));
    assert_eq!(loss(&mut sim, inside), Fixed::ZERO);
}

/// The timer counts game time: a script pause holds it.
#[test]
fn a_paused_game_holds_the_nebula_timer() {
    let mut sim = sim_with(vec![neb("fx_fading", v(1000, 1000), 200)], content(false));
    sim.script_paused = true;
    run(&mut sim, 200);
    assert!(sim.view().region_rows.is_empty(), "the clock did not move");
    sim.script_paused = false;
    run(&mut sim, 62);
    assert_eq!(sim.view().region_rows.len(), 1);
}

/// A nebula a mission moved runs out too, and its effect leaves as a removal's does.
#[test]
fn a_moved_nebula_runs_out_like_a_removed_one() {
    let mut sim = sim_with(vec![neb("fx_fading", v(1000, 1000), 200)], content(false));
    assert!(edit(&mut sim, RegionEdit::Move(0, v(3000, 3000))));
    run(&mut sim, 61);
    assert_eq!(sim.view().region_rows, [(0, crate::RegionState { removed: true, drawn: v(3000, 3000) })]);
}

/// The removal is a region row, so a snapshot taken before the timer ran out runs it out on time.
#[test]
fn a_snapshot_keeps_the_nebula_timer() {
    let mut sim = sim_with(vec![neb("fx_fading", v(1000, 1000), 200)], content(false));
    run(&mut sim, 30);
    let mut loaded = Sim::from_snapshot(&sim.snapshot(), Some(Arc::clone(sim.content().unwrap()))).unwrap();
    run(&mut loaded, 31);
    assert!(loaded.view().region_rows.is_empty());
    run(&mut loaded, 1);
    assert_eq!(loaded.view().region_rows.len(), 1);
    run(&mut sim, 32);
    assert_eq!(sim.digest(), loaded.digest());
}

/// A nebula's grid covers the cells whose centre lies within its `effectRadius` (distance squared
/// at most the radius squared), so one of radius 0 placed exactly on a cell centre still covers that
/// one cell and no other.
#[test]
fn a_nebula_of_radius_zero_covers_only_the_cell_on_its_centre() {
    let mut sim = sim_with(vec![neb("fx_burn", v(1025, 1025), 0)], content(false));
    let same_cell = put(&mut sim, "fx_cruiser", 1, v(1010, 1040));
    let next_cell = put(&mut sim, "fx_cruiser", 1, v(1075, 1025));
    assert!(loss(&mut sim, same_cell) > Fixed::ZERO);
    assert_eq!(loss(&mut sim, next_cell), Fixed::ZERO);
}

/// The nebula's last update still acts: its effects come from the grid at the start of the update
/// and the timer deletes it at the end (read from the executables, static).
#[test]
fn a_running_out_nebula_still_acts_in_its_last_update() {
    let mut sim = sim_with(vec![neb("fx_fading", v(1000, 1000), 200)], content(false));
    let inside = put(&mut sim, "fx_cruiser", 1, v(1000, 1000));
    // Shields take the damage first: count both.
    let left = |sim: &Sim| sim.unit(inside).map(|u| u.hull[0] + u.shields.now[0]).unwrap();
    run(&mut sim, 61);
    let before = left(&sim);
    run(&mut sim, 1);
    assert!(left(&sim) < before, "the 62nd update still burns");
    assert!(sim.view().region_rows.iter().any(|(i, r)| *i == 0 && r.removed), "and ends with the nebula gone");
    let after = left(&sim);
    run(&mut sim, 1);
    assert!(left(&sim) >= after, "nothing taken in the 63rd");
}

/// A nebula unit (a script's) runs out by the same rule as a map nebula, counted from its first
/// update.
#[test]
fn a_nebula_unit_goes_when_its_life_timer_runs_out() {
    let mut sim = sim_with(Vec::new(), content(false));
    run(&mut sim, 5);
    let haze = put(&mut sim, "fx_fading", 1, v(1000, 1000));
    let lasting = put(&mut sim, "fx_burn", 1, v(3000, 3000));
    run(&mut sim, 62);
    assert!(sim.unit(haze).is_some(), "still there through its 62nd update, which still acts");
    run(&mut sim, 1);
    assert!(sim.unit(haze).is_none(), "gone before its 63rd acts");
    run(&mut sim, 300);
    assert!(sim.unit(lasting).is_some(), "no lifeTimer: stays");
}

/// A nebula a script built acts on the craft inside it until it is gone. Not in Armada I, whose rule is not read.
#[test]
fn a_nebula_unit_acts_like_a_map_nebula() {
    for (profile, acts) in [(Profile::Sta2Classic, true), (Profile::Fo3, true), (Profile::FleetOps4, true), (Profile::Fo4, true), (Profile::Native, true), (Profile::Sta1Classic, false)] {
        let base = content_in(false, Some(profile));
        let mut b = sta_content::ContentDb::builder().profile(profile).features(base.features().clone());
        for w in base.weapons() {
            b = b.weapon(w.clone());
        }
        for u in base.units() {
            b = b.unit(u.clone());
        }
        let db = b.unit(nebula("t_haze", "effectRadius = 150\ndisableWeapons = 1\n")).build().unwrap();
        let mut sim = sim_with(Vec::new(), Arc::new(db));
        let haze = put(&mut sim, "t_haze", 1, v(1000, 1000));
        let inside = put(&mut sim, "fx_cruiser", 1, v(1050, 1000));
        let outside = put(&mut sim, "fx_cruiser", 1, v(1000, 1250));
        let kinds = |sim: &mut Sim, id| sim.nebula_contents().kinds(id);
        assert_eq!([kinds(&mut sim, inside), kinds(&mut sim, outside)], [usize::from(acts), 0], "{profile:?}");
        let mut loaded = Sim::from_snapshot(&sim.snapshot(), Some(Arc::clone(sim.content().unwrap()))).unwrap();
        assert_eq!(kinds(&mut loaded, inside), usize::from(acts), "{profile:?}: over a save");
        assert!(sim.retire(haze));
        assert_eq!(kinds(&mut sim, inside), 0, "{profile:?}: gone with it");
    }
}

/// What a nebula hides follows the same places as its effects: a moved one goes on hiding at its map position, a
/// removed one hides nothing (read from the executable, static, Armada I).
#[test]
fn hiding_follows_a_moved_and_a_removed_nebula() {
    let base = content_in(false, Some(Profile::Sta1Classic));
    let mut b = sta_content::ContentDb::builder().profile(Profile::Sta1Classic).features(base.features().clone());
    for w in base.weapons() {
        b = b.weapon(w.clone());
    }
    for u in base.units() {
        b = b.unit(u.clone());
    }
    let db = Arc::new(b.unit(nebula("t_cover", "hideContents = 1\n")).build().unwrap());
    let hidden = |moved: bool, removed: bool| {
        let mut sim = sim_with(vec![neb("t_cover", v(1000, 1000), 200)], Arc::clone(&db));
        let home = put(&mut sim, "fx_cruiser", 1, v(1000, 1000));
        let away = put(&mut sim, "fx_cruiser", 1, v(3000, 3000));
        if moved {
            assert!(edit(&mut sim, RegionEdit::Move(0, v(3000, 3000))));
        }
        if removed {
            assert!(edit(&mut sim, RegionEdit::Remove(0)));
        }
        let list = sim.nebula_hidden_now();
        [home, away].map(|id| list.contains(&id))
    };
    assert_eq!(hidden(false, false), [true, false]);
    assert_eq!(hidden(true, false), [true, false], "only the drawing moved");
    assert_eq!(hidden(false, true), [false, false]);
    assert_eq!(hidden(true, true), [true, true], "the removal counts at the drawn place");
}
