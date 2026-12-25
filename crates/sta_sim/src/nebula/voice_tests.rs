//! #1740: `nebulaType` entry voices and `percentNebulaWarn` warnings, on invented values.

use sta_content::Profile;

use super::tests::{content_in, f, neb, put, run, sim_with, v};
use super::*;

const FAMILY: [Profile; 5] = [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4, Profile::Native];

fn entries(events: &[SimEvent], id: EntityId) -> usize {
    events.iter().filter(|e| matches!(e, SimEvent::NebulaEntered { id: i } if *i == id)).count()
}

fn warnings(events: &[SimEvent], id: EntityId) -> usize {
    events.iter().filter(|e| matches!(e, SimEvent::NebulaWarning { id: i } if *i == id)).count()
}

fn sim_in(profile: Profile, regions: Vec<Region>) -> Sim {
    sim_with(regions, content_in(false, Some(profile)))
}

/// Moves the craft to `x` (the nebula is centred on 1000, radius 300).
fn go(sim: &mut Sim, id: EntityId, x: i32) {
    assert!(sim.edit_position(id, v(x, 1000)));
}

#[test]
fn the_entry_voice_is_said_once_per_entry_for_types_one_and_two() {
    for odf in ["fx_danger", "fx_danger2"] {
        let mut s = sim_in(Profile::Sta2Classic, vec![neb(odf, v(1000, 1000), 300)]);
        let id = put(&mut s, "fx_cruiser", 1, v(3000, 3000));
        assert_eq!(entries(&run(&mut s, 5), id), 0, "{odf}: outside");
        go(&mut s, id, 1000);
        assert_eq!(entries(&run(&mut s, 60), id), 1, "{odf}: once while it stays");
        go(&mut s, id, 3000);
        assert_eq!(entries(&run(&mut s, 5), id), 0, "{odf}: leaving says nothing");
        go(&mut s, id, 1000);
        assert_eq!(entries(&run(&mut s, 60), id), 1, "{odf}: a second entry says it again");
    }
}

#[test]
fn a_match_loaded_inside_the_nebula_does_not_say_it_again() {
    let mut s = sim_in(Profile::Sta2Classic, vec![neb("fx_danger", v(1000, 1000), 300)]);
    let id = put(&mut s, "fx_cruiser", 1, v(1000, 1000));
    assert_eq!(entries(&run(&mut s, 5), id), 1);
    let mut loaded = Sim::from_snapshot(&s.snapshot(), s.content().cloned()).unwrap();
    assert_eq!(entries(&run(&mut loaded, 5), id), 0);
}

#[test]
fn a_craft_that_starts_inside_says_it_on_its_first_tick() {
    let mut s = sim_in(Profile::Sta2Classic, vec![neb("fx_danger", v(1000, 1000), 300)]);
    let id = put(&mut s, "fx_cruiser", 1, v(1000, 1000));
    assert_eq!(entries(&run(&mut s, 30), id), 1);
}

#[test]
fn other_types_and_neutral_craft_say_nothing_and_so_does_armada_one() {
    for odf in ["fx_still", "fx_hide", "fx_sap"] {
        let mut s = sim_in(Profile::Sta2Classic, vec![neb(odf, v(1000, 1000), 300)]);
        let id = put(&mut s, "fx_cruiser", 1, v(1000, 1000));
        assert_eq!(entries(&run(&mut s, 30), id), 0, "{odf}");
    }
    let mut s = sim_in(Profile::Sta2Classic, vec![neb("fx_danger", v(1000, 1000), 300)]);
    let rock = put(&mut s, "fx_cruiser", crate::world::NEUTRAL.0, v(1000, 1000));
    assert_eq!(entries(&run(&mut s, 30), rock), 0, "no team, no voice");
    let mut s = sim_in(Profile::Sta1Classic, vec![neb("fx_danger", v(1000, 1000), 300)]);
    let id = put(&mut s, "fx_cruiser", 1, v(1000, 1000));
    assert_eq!(entries(&run(&mut s, 30), id), 0, "Armada I has no nebulaType");
}

#[test]
fn the_entry_voice_is_the_same_in_every_armada_two_profile() {
    for profile in FAMILY {
        let mut s = sim_in(profile, vec![neb("fx_danger", v(1000, 1000), 300)]);
        let id = put(&mut s, "fx_cruiser", 1, v(1000, 1000));
        assert_eq!(entries(&run(&mut s, 30), id), 1, "{profile:?}");
    }
}

#[test]
fn low_crew_warns_every_tick_in_a_nebula_that_switches_life_support_off() {
    let warn = |odf: &str, class: &str, crew: i32, profile: Profile| {
        let mut s = sim_in(profile, vec![neb(odf, v(1000, 1000), 300)]);
        let id = put(&mut s, class, 1, v(1000, 1000));
        s.units.get_mut(id).unwrap().crew = Some([Fixed::from_int(crew), Fixed::from_int(300)]);
        warnings(&run(&mut s, 10), id)
    };
    let cruiser = "fx_cruiser";
    assert_eq!(warn("fx_sap", cruiser, 50, Profile::Sta2Classic), 10, "a sixth of the crew, under the default threshold");
    assert_eq!(warn("fx_sap", cruiser, 100, Profile::Sta2Classic), 0, "a third is above it");
    assert_eq!(warn("fx_sap", "fx_nervous", 100, Profile::Sta2Classic), 10, "the craft's own threshold counts");
    assert_eq!(warn("fx_sap", cruiser, 0, Profile::Sta2Classic), 0, "nobody left to warn");
    assert_eq!(warn("fx_danger", cruiser, 50, Profile::Sta2Classic), 0, "life support stays on");
    assert_eq!(warn("fx_sap", cruiser, 50, Profile::Sta1Classic), 0, "Armada I does not read the key");
    for profile in FAMILY {
        assert_eq!(warn("fx_sap", cruiser, 50, profile), 10, "{profile:?}");
    }
}

#[test]
fn damage_warns_when_shields_and_hull_are_both_under_the_threshold() {
    let warn = |odf: &str, hull: i32, profile: Profile| {
        let mut s = sim_in(profile, vec![neb(odf, v(1000, 1000), 300)]);
        let id = put(&mut s, "fx_cruiser", 1, v(1000, 1000));
        s.units.get_mut(id).unwrap().hull[0] = Fixed::from_int(hull);
        warnings(&run(&mut s, 10), id)
    };
    // `fx_burn` holds the shields at 0 and deals 2 hull points a tick; the hull is 800 at most.
    assert_eq!(warn("fx_burn", 100, Profile::Sta2Classic), 10, "hull an eighth, shields empty");
    assert_eq!(warn("fx_burn", 400, Profile::Sta2Classic), 0, "hull half");
    assert_eq!(warn("fx_still", 100, Profile::Sta2Classic), 0, "no damage from this nebula");
    assert_eq!(warn("fx_burn", 100, Profile::Sta1Classic), 0, "Armada I does not read the key");
    for profile in FAMILY {
        assert_eq!(warn("fx_burn", 100, profile), 10, "{profile:?}");
    }
}

#[test]
fn charged_shields_do_not_warn_however_low_the_hull() {
    let warn = |shields: i32| {
        let mut s = sim_in(Profile::Sta2Classic, vec![neb("fx_hurt", v(1000, 1000), 300)]);
        let id = put(&mut s, "fx_cruiser", 1, v(1000, 1000));
        let u = s.units.get_mut(id).unwrap();
        u.hull[0] = Fixed::from_int(100);
        u.shields.now[0] = u.shields.caps()[0] * f(f64::from(shields) / 100.0);
        warnings(&run(&mut s, 5), id)
    };
    assert_eq!(warn(100), 0);
    assert_eq!(warn(10), 5, "shields at a tenth of their strength count as low");
}

#[test]
fn the_latch_is_set_by_a_dangerous_nebula_and_kept_by_any_nebula() {
    // A plain nebula on 1000 and a dangerous one on 1500, both radius 300: they overlap around 1250.
    let mut s = sim_in(Profile::Sta2Classic, vec![neb("fx_still", v(1000, 1000), 300), neb("fx_danger", v(1500, 1000), 300)]);
    let id = put(&mut s, "fx_cruiser", 1, v(900, 1000));
    assert_eq!(entries(&run(&mut s, 5), id), 0, "a plain nebula sets no latch");
    go(&mut s, id, 1250);
    assert_eq!(entries(&run(&mut s, 5), id), 1, "crossing from a plain nebula into a dangerous one says it");
    go(&mut s, id, 900);
    run(&mut s, 5);
    go(&mut s, id, 1700);
    assert_eq!(entries(&run(&mut s, 5), id), 0, "still under nebula cover: the latch holds");
    go(&mut s, id, 3000);
    run(&mut s, 1);
    go(&mut s, id, 1700);
    assert_eq!(entries(&run(&mut s, 5), id), 1, "out of every nebula clears it");
}

#[test]
fn the_damage_warning_is_said_on_the_tick_the_hit_destroys_the_craft() {
    let mut s = sim_in(Profile::Sta2Classic, vec![neb("fx_burn", v(1000, 1000), 300)]);
    let id = put(&mut s, "fx_cruiser", 1, v(1000, 1000));
    // `fx_burn` deals 2 hull points a tick with the shields held at 0.
    s.units.get_mut(id).unwrap().hull[0] = f(1.0);
    let events = run(&mut s, 1);
    assert!(s.unit(id).is_none_or(|u| u.hull[0] <= Fixed::ZERO), "destroyed");
    assert_eq!(warnings(&events, id), 1);
}
