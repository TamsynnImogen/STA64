//! Passive system repair: Armada I (bench batch 5, measured on the original) and the Armada II
//! family (read from the executables, static).

use std::sync::Arc;

use sta_content::{ContentDb, Profile, RaceRepair, UnitDef};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3, TICK_HZ};

use crate::command::Subsystem;
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, WorldSource};

/// A craft whose weapons have 10 hit points and whose shield generator has 40, both with a
/// whole-system `RepairTime` of 40; race strength 1.25, `repairYellow` 2 (invented values).
fn game(profile: Profile) -> (Sim, EntityId) {
    game_with(profile, Fixed::from_int(40))
}

/// As [`game`], with the weapons' `RepairTime` at `weapons_time`.
fn game_with(profile: Profile, weapons_time: Fixed) -> (Sim, EntityId) {
    let fake = sta_content::fake::db();
    let mut b = ContentDb::builder().profile(profile).features(profile.features());
    for w in fake.weapons() {
        b = b.weapon(w.clone());
    }
    let mut craft = UnitDef::new("fx_mender", "craft");
    craft.race = "fx".into();
    craft.hull = Fixed::from_int(1000);
    craft.crew = Fixed::from_int(100);
    craft.maximum_crew = Some(Fixed::from_int(100));
    craft.system_hit_points[1] = Fixed::from_int(10);
    craft.system_hit_points[2] = Fixed::from_int(40);
    craft.repair.system_times[1] = Some(weapons_time);
    craft.repair.system_times[2] = Some(Fixed::from_int(40));
    // Life support has two points and no `RepairTime`.
    craft.system_hit_points[3] = Fixed::from_int(2);
    let race = RaceRepair { strength: Some(Fixed::from_f64(1.25)), yellow: Some(Fixed::from_int(2)), ..Default::default() };
    let db = b.unit(craft).build().unwrap();
    let rules = db.rules().clone().with_race_repairs(vec![("fx".into(), race)]);
    let db = Arc::new(db.with_rules(rules));
    let seat = PlayerSetup { id: PlayerId(1), team: TeamId(1), race: "fx".into(), control: Control::Idle };
    let mut sim = Sim::from_setup(&GameSetup { seed: 3, map: Arc::new(sta_content::MapDef::empty()), content: Arc::clone(&db), players: vec![seat], options: GameOptions::default() });
    let id = sim.spawn_def(db.key("fx_mender").unwrap(), PlayerId(1), Vec3::ZERO, (Fixed::ZERO, Fixed::ONE)).unwrap();
    (sim, id)
}

fn on(sim: &Sim, id: EntityId, sub: Subsystem) -> bool {
    sim.subsystem_state(id, sub).unwrap().0
}

fn run(sim: &mut Sim, seconds: u32) {
    for _ in 0..seconds * TICK_HZ {
        sim.step(&[]);
    }
}

/// Both destroyed systems come back together after 40 x 1.25 = 50 s, whatever their hit points.
#[test]
fn destroyed_systems_come_back_together_after_the_race_scaled_time() {
    let (mut sim, id) = game(Profile::Sta1Classic);
    assert!(sim.a1_script_destroy(id, Some(Subsystem::Weapons)));
    assert!(sim.a1_script_destroy(id, Some(Subsystem::Shields)));
    assert!(!on(&sim, id, Subsystem::Weapons) && !on(&sim, id, Subsystem::Shields));
    run(&mut sim, 49);
    assert!(!on(&sim, id, Subsystem::Weapons), "weapons still down at 49 s");
    assert!(!on(&sim, id, Subsystem::Shields), "shield generator still down at 49 s");
    run(&mut sim, 2);
    assert!(on(&sim, id, Subsystem::Weapons), "weapons back at 51 s");
    assert!(on(&sim, id, Subsystem::Shields), "shield generator back at 51 s");
    assert_eq!(sim.subsystem_state(id, Subsystem::Shields).unwrap().1, Fixed::ZERO);
}

/// At yellow crew the race's `repairYellow` scales the time too: 40 x 1.25 x 2 = 100 s.
#[test]
fn yellow_crew_slows_the_passive_repair_by_the_race_factor() {
    let (mut sim, id) = game(Profile::Sta1Classic);
    sim.units.get_mut(id).unwrap().crew = Some([Fixed::from_int(30), Fixed::from_int(100)]);
    assert!(sim.a1_script_destroy(id, Some(Subsystem::Weapons)));
    run(&mut sim, 99);
    assert!(!on(&sim, id, Subsystem::Weapons), "still down at 99 s");
    run(&mut sim, 2);
    assert!(on(&sim, id, Subsystem::Weapons), "back at 101 s");
}

/// A system a script switched off keeps its switch: the passive repair mends its points but never
/// switches it on; a destroyed one beside it comes back.
#[test]
fn a_damaged_system_a_script_switched_off_stays_off() {
    let (mut sim, id) = game(Profile::Sta1Classic);
    assert!(sim.edit_subsystem_damage(id, Subsystem::Shields, Fixed::from_int(10)));
    assert!(sim.edit_subsystem_switch(id, Subsystem::Shields, false));
    assert!(sim.a1_script_destroy(id, Some(Subsystem::Weapons)));
    run(&mut sim, 60);
    assert!(on(&sim, id, Subsystem::Weapons), "the destroyed system is back");
    let (switched_on, damage) = sim.subsystem_state(id, Subsystem::Shields).unwrap();
    assert!(!switched_on && damage == Fixed::ZERO, "mended but still off: {damage:?}");
    assert_eq!(sim.held_system_rows(), vec![(id, 1 << 2)], "and still reported as switched off");
}

fn damage(sim: &Sim, id: EntityId, sub: Subsystem) -> Fixed {
    sim.subsystem_state(id, sub).unwrap().1
}

/// The Armada II family mends point by point at the key's time per point times the race strength:
/// 40 x 1.25 = 50 s a point, in every Armada II family profile.
#[test]
fn the_armada_ii_family_mends_a_point_per_modified_time() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let (mut sim, id) = game(profile);
        assert!(sim.edit_subsystem_damage(id, Subsystem::Weapons, Fixed::from_int(5)));
        run(&mut sim, 49);
        assert!(damage(&sim, id, Subsystem::Weapons) > Fixed::from_int(4), "{profile:?}: not a point yet at 49 s");
        run(&mut sim, 2);
        assert!(damage(&sim, id, Subsystem::Weapons) <= Fixed::from_int(4), "{profile:?}: a point mended at 51 s");
    }
}

/// A system whose ODF leaves `RepairTime` out takes the built-in second a point (times the race
/// strength), not an instant repair; Native keeps the damage.
#[test]
fn an_absent_repair_time_is_the_built_in_time_per_point() {
    let (mut sim, id) = game(Profile::Fo4);
    assert!(sim.edit_subsystem_damage(id, Subsystem::LifeSupport, Fixed::ONE));
    sim.step(&[]);
    assert!(damage(&sim, id, Subsystem::LifeSupport) > Fixed::ZERO, "not instant");
    run(&mut sim, 2);
    assert_eq!(damage(&sim, id, Subsystem::LifeSupport), Fixed::ZERO, "whole after 1.25 s");
    let (mut sim, id) = game(Profile::Native);
    assert!(sim.edit_subsystem_damage(id, Subsystem::Weapons, Fixed::from_int(5)));
    run(&mut sim, 20);
    assert_eq!(damage(&sim, id, Subsystem::Weapons), Fixed::from_int(5), "Native has no passive repair");
}

/// A script's switch-off holds a damaged system, and so does `CraftCanRepair(false)`; a system a
/// hit destroyed mends and comes back on only once whole.
#[test]
fn the_armada_ii_family_holds_script_switched_off_systems_and_brings_destroyed_ones_back_whole() {
    let (mut sim, id) = game(Profile::Sta2Classic);
    assert!(sim.edit_subsystem_damage(id, Subsystem::Shields, Fixed::from_int(10)));
    assert!(sim.edit_subsystem_switch(id, Subsystem::Shields, false));
    // What a hit that destroys the weapons leaves (the casualty tests cover the hit itself).
    assert!(sim.edit_subsystem_damage(id, Subsystem::Weapons, Fixed::from_int(10)));
    let unit = sim.units.get_mut(id).unwrap();
    unit.flags = unit.flags.with(crate::view::UnitFlags::WEAPONS_OFF, true);
    sim.subsystems.set_destroyed_for_test(id, 1);
    run(&mut sim, 60);
    assert_eq!(damage(&sim, id, Subsystem::Shields), Fixed::from_int(10), "held by the script");
    assert!(!on(&sim, id, Subsystem::Weapons), "mending, still off");
    assert!(damage(&sim, id, Subsystem::Weapons) < Fixed::from_int(9));
    run(&mut sim, 460);
    assert_eq!(damage(&sim, id, Subsystem::Weapons), Fixed::ZERO);
    assert!(on(&sim, id, Subsystem::Weapons), "whole and back on");
    // Switched off directly (no latch, not coming back under the step rule, no permanent flag):
    // still held.
    let (mut sim, id) = game(Profile::Sta2Classic);
    assert!(sim.edit_subsystem_damage(id, Subsystem::Shields, Fixed::from_int(10)));
    sim.subsystems.set_off_for_test(id);
    run(&mut sim, 60);
    assert_eq!(sim.craft_systems.get(id).permanent, 0);
    assert_eq!(damage(&sim, id, Subsystem::Shields), Fixed::from_int(10), "held by the plain switch");
    let (mut sim, id) = game(Profile::Sta2Classic);
    sim.switches.edit(id, |s| s.no_repair = true);
    assert!(sim.edit_subsystem_damage(id, Subsystem::Weapons, Fixed::from_int(5)));
    run(&mut sim, 60);
    assert_eq!(damage(&sim, id, Subsystem::Weapons), Fixed::from_int(5), "repair held");
}

/// An authored time too large for the fixed-point range is the slowest repair, never an instant one.
#[test]
fn an_out_of_range_time_never_repairs_at_once() {
    let mut def = UnitDef::new("fx_slow", "craft");
    def.system_hit_points[1] = Fixed::from_int(2);
    def.repair.system_times[1] = Some(Fixed::from_int(1 << 30));
    let huge = super::RepairTimeFactors { strength: Fixed::from_int(1 << 20), yellow: Fixed::ONE, red: Fixed::ONE, crew_yellow_status: Fixed::ZERO, crew_red_status: Fixed::ZERO };
    for profile in [Profile::Sta1Classic, Profile::Sta2Classic] {
        let t = super::passive::modified_seconds_per_point(&def, 1, profile, huge, Fixed::ONE, true, None);
        assert_eq!(t, Some(Fixed::from_bits(i64::MAX)), "{profile:?}");
        assert!(super::passive::points_mended(Fixed::ONE, t) < Fixed::ONE);
    }
}

/// A yard's or repair ship's repair with a time beyond the fixed-point range is the slowest one,
/// never an instant one (Armada I and the Armada II family).
#[test]
fn a_huge_repair_time_is_not_instant_at_a_yard() {
    for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo4] {
        let (mut sim, id) = game_with(profile, Fixed::from_int(i32::MAX));
        assert!(sim.edit_subsystem_damage(id, Subsystem::Weapons, Fixed::from_int(5)));
        let db = sim.content.clone().unwrap();
        for _ in 0..TICK_HZ {
            sim.repair_systems_and_hull(&db, id, Fixed::ONE);
        }
        assert!(damage(&sim, id, Subsystem::Weapons) > Fixed::from_int(4), "{profile:?}");
    }
}

/// A system a script disabled for good is never mended, so a ship with no other damage needs neither a yard nor a
/// repair ship (the Armada II family; read from the executable, static).
#[test]
fn a_ship_with_only_a_permanently_disabled_system_damaged_needs_no_yard() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let (mut sim, id) = game(profile);
        let db = sim.content.clone().unwrap();
        let needs = |sim: &Sim| [sim.needs_repair(&db, id), sim.beam_needed(&db, id, true)];
        assert_eq!(needs(&sim), [false; 2], "{profile:?}: whole");
        assert!(sim.edit_subsystem_damage(id, Subsystem::Weapons, Fixed::from_int(5)));
        assert_eq!(needs(&sim), [true; 2], "{profile:?}: damaged");
        assert!(sim.edit_subsystem_switch(id, Subsystem::Weapons, false));
        assert!(sim.permanently_disabled(id, 1), "{profile:?}");
        assert_eq!(needs(&sim), [false; 2], "{profile:?}: disabled for good");
    }
}

/// The view lists the systems the crew mends: none under `CraftCanRepair(false)`, on a derelict or in Native, which has
/// no repair by the crew. A class without crew is no derelict.
#[test]
fn the_view_lists_the_systems_the_crew_mends() {
    let shown = |sim: &Sim| sim.view().attrs.mending_systems.clone();
    for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let (mut sim, id) = game(profile);
        assert!(shown(&sim).is_empty(), "{profile:?}: whole");
        assert!(sim.edit_subsystem_damage(id, Subsystem::Weapons, Fixed::from_int(5)));
        assert_eq!(shown(&sim), [(id, 1 << 1)], "{profile:?}: damaged weapons");
        sim.units.get_mut(id).unwrap().crew = None;
        sim.step(&[]);
        assert_eq!(shown(&sim), [(id, 1 << 1)], "{profile:?}: without crew places");
        sim.switches.edit(id, |s| s.no_repair = true);
        assert!(shown(&sim).is_empty(), "{profile:?}: the script's switch");
        sim.switches.edit(id, |s| s.no_repair = false);
        sim.subsystems.edit(id, |r| r.derelict = true);
        assert!(shown(&sim).is_empty(), "{profile:?}: derelict");
    }
    let (mut sim, id) = game(Profile::Native);
    assert!(sim.edit_subsystem_damage(id, Subsystem::Weapons, Fixed::from_int(5)));
    assert!(shown(&sim).is_empty(), "Native has no passive repair");
}
