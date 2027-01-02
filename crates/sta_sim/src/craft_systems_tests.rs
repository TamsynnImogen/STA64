//! The Roots loader's raw craft-system fields (#2028 batch S1): two flags, the step rule that
//! brings an offline system back, and a per-craft maximum. Invented names and values.

use std::sync::Arc;

use sta_content::{ContentDb, MapDef, Profile, UnitDef};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};

use crate::command::{Command, CommandKind, Edit, Subsystem, SystemField};
use crate::craft_systems::{CraftSystems, Row};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::view::UnitFlags;
use crate::{Sim, WorldSource};

/// A Roots match with a craft whose five systems have 50 hit points each, and a moon.
fn sim() -> (Sim, EntityId, EntityId) {
    sim_on(Profile::Fo4)
}

fn sim_on(profile: Profile) -> (Sim, EntityId, EntityId) {
    let mut ship = UnitDef::new("t_ship", "craft");
    ship.hull = Fixed::from_int(100);
    ship.system_hit_points = [Fixed::from_int(50); 5];
    let db = Arc::new(ContentDb::builder().profile(profile).unit(ship).unit(UnitDef::new("t_moon", "moon")).build().unwrap());
    let seat = PlayerSetup { id: PlayerId(0), team: TeamId(0), race: "t".into(), control: Control::Idle };
    let mut sim = Sim::from_setup(&GameSetup { seed: 1, map: Arc::new(MapDef::empty()), content: db.clone(), players: vec![seat], options: GameOptions::default() });
    let mut spawn = |odf: &str| sim.spawn_def(db.key(odf).unwrap(), PlayerId(0), Vec3::ZERO, (Fixed::ONE, Fixed::ZERO)).unwrap();
    let (ship, moon) = (spawn("t_ship"), spawn("t_moon"));
    (sim, ship, moon)
}

fn cmd(edit: Edit) -> Command {
    Command { player: PlayerId::SCRIPT, seq: 1, kind: CommandKind::Edit(edit) }
}

fn write(sub: Subsystem, field: SystemField) -> impl Fn(EntityId) -> Command {
    move |id| cmd(Edit::CraftSystem(id, sub, field))
}

/// Whether the view shows `sub` (by index) switched on.
fn online(sim: &Sim, id: EntityId, n: usize) -> bool {
    sim.view().appearance.systems(id).and_then(|s| s[n]).is_some_and(|s| s.enabled)
}

fn permanent(sim: &Sim, id: EntityId) -> u8 {
    sim.view().script_reads.systems(id).map_or(0, |r| r.permanent)
}

#[test]
fn a_whole_system_switched_off_comes_back_the_next_step() {
    let (mut sim, ship, moon) = sim();
    let before = sim.digest();
    let off = write(Subsystem::Sensors, SystemField::Active(false));
    sim.step(&[off(ship)]);
    assert!(!online(&sim, ship, 4), "off for the step its command came in");
    assert_eq!(permanent(&sim, ship), 0, "coming back: not permanently disabled");
    assert_ne!(sim.digest(), before);
    sim.step(&[]);
    assert!(online(&sim, ship, 4), "back on the next step");
    assert!(sim.craft_systems.is_empty(), "nothing left to bring back");
    // Engines and weapons go raw: the switch alone, the order kept.
    sim.units.get_mut(ship).unwrap().target = Some(Vec3::from_f32([500.0, 0.0, 0.0]));
    sim.step(&[write(Subsystem::Engines, SystemField::Active(false))(ship)]);
    let u = sim.units.get(ship).unwrap();
    assert!(u.flags.contains(UnitFlags::ENGINES_OFF) && u.target.is_some());
    // Only craft and stations have systems.
    assert!(!sim.apply_edit(PlayerId::SCRIPT, &Edit::CraftSystem(moon, Subsystem::Sensors, SystemField::Active(false))));
    assert!(!sim.apply_edit(PlayerId(0), &Edit::CraftSystem(ship, Subsystem::Sensors, SystemField::Active(false))));
}

#[test]
fn a_permanently_disabled_system_stays_off_until_the_flag_is_cleared() {
    let (mut sim, ship, _) = sim();
    // The flag alone takes nothing offline.
    sim.step(&[write(Subsystem::Shields, SystemField::PermanentDisable(true))(ship)]);
    assert!(online(&sim, ship, 2));
    assert_eq!(permanent(&sim, ship), 1 << 2);
    sim.step(&[write(Subsystem::Shields, SystemField::Active(false))(ship)]);
    for _ in 0..3 {
        sim.step(&[]);
        assert!(!online(&sim, ship, 2), "held by the flag");
    }
    sim.step(&[write(Subsystem::Shields, SystemField::PermanentDisable(false))(ship)]);
    assert!(!online(&sim, ship, 2), "cleared during this step");
    sim.step(&[]);
    assert!(online(&sim, ship, 2), "brought back the step after");
}

#[test]
fn a_damaged_system_or_one_without_a_maximum_stays_off() {
    let (mut sim, ship, _) = sim();
    let damage = |points: i32| cmd(Edit::SubsystemDamage(ship, Subsystem::Weapons, Fixed::from_int(points)));
    sim.step(&[damage(10), write(Subsystem::Weapons, SystemField::Active(false))(ship)]);
    for _ in 0..2 {
        sim.step(&[]);
        assert!(sim.units.get(ship).unwrap().flags.contains(UnitFlags::WEAPONS_OFF), "below its maximum");
    }
    sim.step(&[damage(-10)]);
    sim.step(&[]);
    assert!(!sim.units.get(ship).unwrap().flags.contains(UnitFlags::WEAPONS_OFF), "whole again: back on");
    // A maximum of zero keeps it off, and one above its points until repair has mended it up there; the
    // class's lets it back.
    for (max, back) in [(0, false), (60, false), (50, true)] {
        sim.step(&[write(Subsystem::Sensors, SystemField::MaxHitpoints(max))(ship), write(Subsystem::Sensors, SystemField::Active(false))(ship)]);
        assert_eq!(sim.view().script_reads.systems(ship).map(|r| r.max[4]), Some(Some(max)));
        sim.step(&[]);
        assert_eq!(online(&sim, ship, 4), back, "maximum {max}");
    }
}

#[test]
fn craft_system_rows_are_saved_checked_and_dropped_with_their_craft() {
    let (mut sim, ship, moon) = sim();
    sim.step(&[
        write(Subsystem::Sensors, SystemField::PermanentDisable(true))(ship),
        write(Subsystem::Sensors, SystemField::Active(false))(ship),
        write(Subsystem::Weapons, SystemField::MaxHitpoints(80))(ship),
    ]);
    let back = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
    assert_eq!(back.digest(), sim.digest());
    assert_eq!(back.craft_systems, sim.craft_systems);
    let row = sim.craft_systems.get(ship);
    let units = &sim.units;
    assert!(CraftSystems::restore(vec![(ship, row)], units).is_some());
    for bad in [vec![(moon, row)], vec![(ship, Row::default())], vec![(ship, row), (ship, row)], vec![(EntityId(999), row)], vec![(ship, Row { permanent: 1 << 6, ..row })]] {
        assert!(CraftSystems::restore(bad.clone(), units).is_none(), "{bad:?}");
    }
    sim.step(&[cmd(Edit::Remove(ship))]);
    assert!(sim.craft_systems.is_empty());
}

/// As a destroying hit leaves system `n` (#2122): no points left, switched off, latched.
fn destroy(sim: &mut Sim, ship: EntityId, n: usize) {
    sim.subsystems.edit(ship, |r| {
        r.damage[n] = Fixed::from_int(50).to_bits();
        r.off |= 1 << n;
        r.set_destroyed(n, true);
    });
}

#[test]
fn a_script_switches_a_destroyed_system_on_at_zero_hit_points() {
    let (mut sim, ship, _) = sim();
    destroy(&mut sim, ship, 4);
    sim.step(&[write(Subsystem::Sensors, SystemField::Active(true))(ship)]);
    sim.step(&[]);
    assert!(online(&sim, ship, 4), "the raw write switches it on");
    assert!(!sim.subsystems.get(ship).unwrap().destroyed(4), "no latch left to wait for");
}

#[test]
fn only_the_flag_reads_as_permanently_disabled() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let (mut sim, ship, _) = sim_on(profile);
        // A hit that destroys a system leaves the flag alone.
        destroy(&mut sim, ship, 0);
        sim.units.get_mut(ship).unwrap().flags = sim.units.get(ship).unwrap().flags.with(UnitFlags::ENGINES_OFF, true);
        sim.step(&[]);
        assert_eq!(permanent(&sim, ship), 0, "{profile:?}: destroyed, not permanently disabled");
        // An Armada II `Disable*` call is the engine's permanent-disable routine: it sets the
        // flag, and enabling clears it.
        sim.step(&[cmd(Edit::Subsystem(ship, Subsystem::Sensors, false)), cmd(Edit::Weapons(ship, false))]);
        assert_eq!(permanent(&sim, ship), 1 << 4 | 1 << 1, "{profile:?}");
        sim.step(&[cmd(Edit::Subsystem(ship, Subsystem::Sensors, true)), cmd(Edit::Weapons(ship, true))]);
        assert_eq!(permanent(&sim, ship), 0, "{profile:?}");
    }
}

#[test]
fn armada_one_and_native_keep_the_previous_system_rules() {
    for profile in [Profile::Sta1Classic, Profile::Native] {
        let (mut sim, ship, _) = sim_on(profile);
        // A destroyed system reads as permanently disabled and stays off when switched on.
        destroy(&mut sim, ship, 4);
        sim.step(&[]);
        assert_eq!(permanent(&sim, ship), 1 << 4, "{profile:?}");
        sim.step(&[write(Subsystem::Sensors, SystemField::Active(true))(ship)]);
        sim.step(&[]);
        assert!(!online(&sim, ship, 4), "{profile:?}: stays off");
        assert!(sim.subsystems.get(ship).unwrap().destroyed(4), "{profile:?}: keeps its latch");
        // The flag does not hold a repair, and an Armada II call leaves no row.
        sim.step(&[write(Subsystem::Sensors, SystemField::PermanentDisable(true))(ship)]);
        sim.yard_repair_system(ship, 4, Fixed::from_int(50));
        assert!(online(&sim, ship, 4), "{profile:?}: repaired whole and back on");
        sim.step(&[cmd(Edit::Weapons(ship, false))]);
        assert_eq!(sim.craft_systems.get(ship).permanent & 1 << 1, 0, "{profile:?}");
    }
}

#[test]
fn a_destroyed_system_written_whole_under_the_flag_comes_back_when_the_flag_is_cleared() {
    let (mut sim, ship, _) = sim();
    destroy(&mut sim, ship, 4);
    sim.step(&[write(Subsystem::Sensors, SystemField::PermanentDisable(true))(ship)]);
    sim.step(&[cmd(Edit::SubsystemDamage(ship, Subsystem::Sensors, Fixed::from_int(-50)))]);
    sim.step(&[]);
    assert!(!online(&sim, ship, 4), "held by the flag");
    assert_eq!(sim.subsystems.get(ship).map_or(0, |r| r.damage[4]), 0, "the raw write mended it");
    sim.step(&[write(Subsystem::Sensors, SystemField::PermanentDisable(false))(ship)]);
    sim.step(&[]);
    assert!(online(&sim, ship, 4), "whole and no longer held: back on");
}

#[test]
fn passive_repair_mends_a_system_a_script_switched_off_and_it_comes_back_whole() {
    let (mut sim, ship, _) = sim();
    sim.step(&[cmd(Edit::SubsystemDamage(ship, Subsystem::Sensors, Fixed::from_int(5))), write(Subsystem::Sensors, SystemField::Active(false))(ship)]);
    assert!(!online(&sim, ship, 4));
    let mut steps = 0;
    while !online(&sim, ship, 4) {
        sim.step(&[]);
        steps += 1;
        assert!(steps < 20_000, "never mended");
    }
    assert_eq!(sim.subsystems.get(ship).map_or(0, |r| r.damage[4]), 0, "back on once whole");
}

#[test]
fn no_repair_mends_or_switches_on_a_permanently_disabled_system() {
    let (mut sim, ship, _) = sim();
    destroy(&mut sim, ship, 4);
    sim.step(&[write(Subsystem::Sensors, SystemField::PermanentDisable(true))(ship)]);
    let damage = |sim: &Sim| sim.subsystems.get(ship).unwrap().damage[4];
    let before = damage(&sim);
    for _ in 0..20 {
        sim.step(&[]);
    }
    assert_eq!(damage(&sim), before, "passive repair skips it");
    sim.yard_repair_system(ship, 4, Fixed::from_int(50));
    assert_eq!(damage(&sim), before, "so does a yard");
    assert!(!online(&sim, ship, 4));
    // Cleared, the repairs take it up again.
    sim.step(&[write(Subsystem::Sensors, SystemField::PermanentDisable(false))(ship)]);
    sim.yard_repair_system(ship, 4, Fixed::from_int(50));
    sim.step(&[]);
    assert!(online(&sim, ship, 4));
}

#[test]
fn an_armada_two_enable_call_only_clears_the_flag_and_the_system_comes_back_next_update() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let (mut sim, ship, _) = sim_on(profile);
        sim.step(&[cmd(Edit::Subsystem(ship, Subsystem::Sensors, false)), cmd(Edit::Engines(ship, false))]);
        sim.step(&[cmd(Edit::Subsystem(ship, Subsystem::Sensors, true)), cmd(Edit::Engines(ship, true))]);
        assert_eq!(permanent(&sim, ship), 0, "{profile:?}: the flag is cleared");
        assert!(!online(&sim, ship, 4) && !online(&sim, ship, 0), "{profile:?}: still off for the step of the call");
        sim.step(&[]);
        assert!(online(&sim, ship, 4) && online(&sim, ship, 0), "{profile:?}: whole, back at the next update");
        // A damaged system stays off until repair makes it whole.
        sim.step(&[cmd(Edit::SubsystemDamage(ship, Subsystem::Sensors, Fixed::from_int(5))), cmd(Edit::Subsystem(ship, Subsystem::Sensors, false))]);
        sim.step(&[cmd(Edit::Subsystem(ship, Subsystem::Sensors, true))]);
        sim.step(&[]);
        assert!(!online(&sim, ship, 4), "{profile:?}: damaged, stays off");
        let mut steps = 0;
        while !online(&sim, ship, 4) {
            sim.step(&[]);
            steps += 1;
            assert!(steps < 20_000, "{profile:?}: never mended");
        }
        assert_eq!(sim.subsystems.get(ship).map_or(0, |r| r.damage[4]), 0, "{profile:?}: back on once whole");
    }
}

#[test]
fn armada_one_and_native_enable_calls_switch_on_at_once() {
    for profile in [Profile::Sta1Classic, Profile::Native] {
        let (mut sim, ship, _) = sim_on(profile);
        sim.step(&[cmd(Edit::Subsystem(ship, Subsystem::Sensors, false))]);
        sim.step(&[cmd(Edit::Subsystem(ship, Subsystem::Sensors, true))]);
        assert!(online(&sim, ship, 4), "{profile:?}");
    }
}

#[test]
fn an_armada_two_script_damage_to_zero_takes_the_system_out() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let (mut sim, ship, _) = sim_on(profile);
        sim.step(&[cmd(Edit::SubsystemDamage(ship, Subsystem::Sensors, Fixed::from_int(80)))]);
        assert!(!online(&sim, ship, 4), "{profile:?}: switched off");
        assert!(sim.subsystems.get(ship).unwrap().destroyed(4), "{profile:?}: latched until whole");
        assert_eq!(permanent(&sim, ship), 0, "{profile:?}: not permanently disabled");
    }
    for profile in [Profile::Sta1Classic, Profile::Native] {
        let (mut sim, ship, _) = sim_on(profile);
        sim.step(&[cmd(Edit::SubsystemDamage(ship, Subsystem::Sensors, Fixed::from_int(80)))]);
        assert!(online(&sim, ship, 4), "{profile:?}: stays on");
    }
}

#[test]
fn passive_repair_mends_a_system_switched_on_at_zero_hit_points() {
    let (mut sim, ship, _) = sim();
    destroy(&mut sim, ship, 4);
    sim.step(&[write(Subsystem::Sensors, SystemField::Active(true))(ship)]);
    let damage = |sim: &Sim| sim.subsystems.get(ship).unwrap().damage[4];
    let before = damage(&sim);
    let mut steps = 0;
    while damage(&sim) == before {
        sim.step(&[]);
        steps += 1;
        assert!(steps < 20_000, "never mended while on");
    }
    assert!(online(&sim, ship, 4));
}

#[test]
fn an_armada_two_script_damage_beyond_the_system_goes_to_the_hull_past_the_shields() {
    for profile in [Profile::Sta2Classic, Profile::Fo4] {
        let (mut sim, ship, _) = sim_on(profile);
        let shields = sim.units.get(ship).unwrap().shields.now;
        sim.step(&[cmd(Edit::SubsystemDamage(ship, Subsystem::Sensors, Fixed::from_int(80)))]);
        let u = sim.units.get(ship).unwrap();
        assert_eq!(u.hull[0], Fixed::from_int(70), "{profile:?}: 30 points beyond the system's 50");
        assert_eq!(u.shields.now, shields, "{profile:?}: past the shields");
        // An immortal craft keeps its hull floor, as with a script's hull damage.
        let (mut sim, ship, _) = sim_on(profile);
        sim.step(&[cmd(Edit::Immortal(ship, true)), cmd(Edit::SubsystemDamage(ship, Subsystem::Sensors, Fixed::from_int(1_000)))]);
        assert!(sim.units.get(ship).is_some_and(|u| u.hull[0] > Fixed::ZERO), "{profile:?}: immortal");
        assert!(!online(&sim, ship, 4), "{profile:?}");
        // Lethal otherwise.
        let (mut sim, ship, _) = sim_on(profile);
        sim.step(&[cmd(Edit::SubsystemDamage(ship, Subsystem::Sensors, Fixed::from_int(1_000)))]);
        assert!(sim.units.get(ship).is_none_or(|u| u.hull[0] <= Fixed::ZERO || u.flags.contains(UnitFlags::DYING)), "{profile:?}: lethal");
    }
    let (mut sim, ship, _) = sim_on(Profile::Native);
    sim.step(&[cmd(Edit::SubsystemDamage(ship, Subsystem::Sensors, Fixed::from_int(80)))]);
    assert_eq!(sim.units.get(ship).unwrap().hull[0], Fixed::from_int(100), "Native: the rest is dropped");
}

/// A craft of the Armada II family whose class gives engines and sensors no hit points
/// (`systems_absent`, set by the loader): both start offline, the class's other systems on.
fn sim_absent(profile: Profile) -> (Sim, EntityId) {
    let mut ship = UnitDef::new("t_hulk", "craft");
    ship.hull = Fixed::from_int(100);
    ship.system_hit_points = [Fixed::ZERO, Fixed::from_int(50), Fixed::from_int(50), Fixed::from_int(50), Fixed::ZERO];
    ship.systems_absent = 0b1_0001;
    let db = Arc::new(ContentDb::builder().profile(profile).unit(ship).build().unwrap());
    let seat = PlayerSetup { id: PlayerId(0), team: TeamId(0), race: "t".into(), control: Control::Idle };
    let mut sim = Sim::from_setup(&GameSetup { seed: 1, map: Arc::new(MapDef::empty()), content: db.clone(), players: vec![seat], options: GameOptions::default() });
    let ship = sim.spawn_def(db.key("t_hulk").unwrap(), PlayerId(0), Vec3::ZERO, (Fixed::ONE, Fixed::ZERO)).unwrap();
    (sim, ship)
}

#[test]
fn a_system_the_class_gives_no_hit_points_starts_offline_and_an_enable_call_leaves_it_off() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let (mut sim, ship) = sim_absent(profile);
        assert!(sim.system_switched_off(ship, 0) && sim.system_switched_off(ship, 4), "{profile:?}: no hit points, offline at spawn");
        assert!((1..4).all(|n| !sim.system_switched_off(ship, n)), "{profile:?}: the others start on");
        assert!(sim.units.get(ship).unwrap().flags.contains(UnitFlags::ENGINES_OFF), "{profile:?}: it cannot move");
        sim.step(&[cmd(Edit::Engines(ship, true)), cmd(Edit::Subsystem(ship, Subsystem::Sensors, true))]);
        for _ in 0..5 {
            sim.step(&[]);
        }
        assert!(sim.system_switched_off(ship, 0) && sim.system_switched_off(ship, 4), "{profile:?}: the enable call only clears the flag; nothing brings it on");
        assert_eq!(permanent(&sim, ship), 0, "{profile:?}");
        // A script's raw `active = true` writes the online state as the loader does.
        sim.step(&[write(Subsystem::Engines, SystemField::Active(true))(ship)]);
        assert!(!sim.system_switched_off(ship, 0), "{profile:?}: the raw write switches it on");
    }
}

/// The permanent flag says disabled whatever else is true of the system, and nobody mends it: a yard does not wait.
#[test]
fn a_permanently_disabled_system_reads_as_disabled_and_needs_no_repair() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let (mut sim, ship) = sim_absent(profile);
        let damage = sta_core::Fixed::ONE.to_bits();
        assert!(sim.system_needs_repair(ship, 1, damage) && !sim.system_needs_repair(ship, 1, 0), "{profile:?}");
        sim.craft_systems.edit(ship, |r| r.permanent |= 1 << 1);
        assert_eq!(sim.held_system_rows(), vec![(ship, 1 << 1)], "{profile:?}: still on");
        sim.subsystems.edit(ship, |r| {
            r.damage[1] = damage;
            r.set_destroyed(1, true);
        });
        assert_eq!(sim.held_system_rows(), vec![(ship, 1 << 1)], "{profile:?}: destroyed");
        assert!(!sim.system_needs_repair(ship, 1, damage), "{profile:?}");
    }
}

/// `<System>Disabled` asks for a switch or a timed effect. A system the class never had is off, not disabled, until a
/// script disables it.
#[test]
fn a_system_the_class_gives_no_hit_points_is_not_reported_as_disabled() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let (mut sim, ship) = sim_absent(profile);
        assert_eq!(sim.held_system_rows(), Vec::new(), "{profile:?}");
        sim.step(&[cmd(Edit::Subsystem(ship, Subsystem::Sensors, false))]);
        assert_eq!(sim.held_system_rows(), vec![(ship, 1 << 4)], "{profile:?}: a script disabled it");
    }
}

/// The view tells the client which systems without hit points are off (their model nodes are drawn), not
/// while a station is still being built.
#[test]
fn the_view_lists_the_switched_off_systems_the_class_gives_no_hit_points() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let (mut sim, ship) = sim_absent(profile);
        assert_eq!(sim.view().appearance.absent_off(ship), 0b1_0001, "{profile:?}");
        assert!(sim.view().appearance.systems(ship).unwrap()[0].is_none(), "{profile:?}: still no health to show");
        sim.units.get_mut(ship).unwrap().progress = Some(Fixed::ONE / Fixed::from_int(2));
        assert_eq!(sim.view().appearance.absent_off(ship), 0, "{profile:?}: under construction");
        sim.units.get_mut(ship).unwrap().progress = None;
        sim.step(&[write(Subsystem::Engines, SystemField::Active(true))(ship)]);
        assert_eq!(sim.view().appearance.absent_off(ship), 0b1_0000, "{profile:?}: a script switched the engines on");
    }
    for profile in [Profile::Sta1Classic, Profile::Native] {
        let (sim, ship) = sim_absent(profile);
        assert_eq!(sim.view().appearance.absent_off(ship), 0, "{profile:?}");
    }
}

#[test]
fn armada_one_and_native_never_start_a_system_offline() {
    for profile in [Profile::Sta1Classic, Profile::Native] {
        let (sim, ship) = sim_absent(profile);
        assert!((0..5).all(|n| !sim.system_switched_off(ship, n)), "{profile:?}");
    }
}

/// The per-object invincible flag (the Roots `invincible` field) stops a script's system
/// `Damage*` before the system takes it; `CraftCannotDie` does not. It is its own state: saved,
/// and the other flag stays clear.
#[test]
fn a_script_system_damage_returns_for_an_invincible_craft_but_not_for_one_that_cannot_die() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let (mut sim, ship, _) = sim_on(profile);
        sim.step(&[cmd(Edit::Invincible(ship, true))]);
        assert!(sim.view().script_reads.is_invincible(ship), "{profile:?}");
        assert!(!sim.units.get(ship).unwrap().flags.contains(UnitFlags::IMMORTAL), "{profile:?}: not CraftCannotDie");
        sim.step(&[cmd(Edit::SubsystemDamage(ship, Subsystem::Sensors, Fixed::from_int(1_000))), cmd(Edit::Damage(ship, Fixed::from_int(30)))]);
        assert_eq!(sim.subsystems.get(ship).map_or(0, |r| r.damage[4]), 0, "{profile:?}: the system takes nothing");
        assert!(!sim.system_switched_off(ship, 4), "{profile:?}");
        assert_eq!(sim.units.get(ship).unwrap().hull[0], Fixed::from_int(100), "{profile:?}: nor the hull");
        let back = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
        assert!(back.view().script_reads.is_invincible(ship) && back.digest() == sim.digest(), "{profile:?}: saved");
        // CraftCannotDie alone: the system takes the points and goes off.
        sim.step(&[cmd(Edit::Invincible(ship, false)), cmd(Edit::Immortal(ship, true))]);
        sim.step(&[cmd(Edit::SubsystemDamage(ship, Subsystem::Sensors, Fixed::from_int(10)))]);
        assert!(sim.subsystems.get(ship).map_or(0, |r| r.damage[4]) > Fixed::from_int(9).to_bits(), "{profile:?}: CraftCannotDie does not block it (less what repair mended)");
        assert!(!sim.view().script_reads.is_invincible(ship), "{profile:?}");
    }
}

/// Re-crewing a derelict switches its systems back on, but not one the class gives no hit
/// points: no re-enable brings back a system whose maximum is zero.
#[test]
fn recrewing_a_derelict_leaves_a_system_with_no_hit_points_offline() {
    let (mut sim, ship) = sim_absent(Profile::Fo4);
    let db = sim.content.clone().unwrap();
    let def = db.unit(sim.units.get(ship).unwrap().def).unwrap().clone();
    sim.subsystems.edit(ship, |r| r.derelict = true);
    let mut t = sim.units.get(ship).unwrap().clone();
    let mut ctx = crate::combat::casualty::Ctx {
        upgrades: &Default::default(), subsystems: &mut sim.subsystems, rng: &mut sim.rng,
        switches: &sim.switches, colonies: &mut sim.colonies, holds: None,
    };
    crate::combat::casualty::clear_derelict(&mut t, &def, &mut ctx);
    *sim.units.get_mut(ship).unwrap() = t;
    assert!(sim.system_switched_off(ship, 0) && sim.system_switched_off(ship, 4), "absent systems stay offline");
    assert!((1..4).all(|n| !sim.system_switched_off(ship, n)), "the others come back");
}

/// The cloak's weapons hold lifts onto the weapons' own state: a class with no weapons hit
/// points keeps them off, as a destroyed system does.
#[test]
fn the_cloak_hold_lifts_without_switching_on_weapons_with_no_hit_points() {
    let (sim, ship) = sim_absent(Profile::Fo4);
    let mut def = sim.content.as_deref().unwrap().unit(sim.units.get(ship).unwrap().def).unwrap().clone();
    assert!(!crate::specials::Specials::weapons_destroyed(ship, &def, &sim.subsystems), "weapons with hit points are whole");
    def.systems_absent |= 0b10;
    assert!(crate::specials::Specials::weapons_destroyed(ship, &def, &sim.subsystems), "weapons with no hit points count as out");
}

/// The original's life-support drain looks only at whether the system is online: a class with
/// no life-support hit points (never online) loses crew from the start when `lifeSupportLoss`
/// is positive, and none when it is zero (read from the executable, static).
#[test]
fn a_class_with_no_life_support_hit_points_drains_crew_from_the_start() {
    for (loss, drains) in [(2.0, true), (0.0, false)] {
        let mut ship = UnitDef::new("t_hulk", "craft");
        ship.hull = Fixed::from_int(100);
        ship.crew = Fixed::from_int(100);
        ship.maximum_crew = Some(Fixed::from_int(100));
        ship.system_hit_points = [Fixed::from_int(50), Fixed::from_int(50), Fixed::from_int(50), Fixed::ZERO, Fixed::from_int(50)];
        ship.systems_absent = 0b0_1000;
        ship.casualty.life_support_loss = Fixed::from_f64(loss);
        let db = Arc::new(ContentDb::builder().profile(Profile::Sta2Classic).features({ let mut f = Profile::Sta2Classic.features(); f.crew_loss_on_hit = true; f }).unit(ship).build().unwrap());
        let seat = PlayerSetup { id: PlayerId(0), team: TeamId(0), race: "t".into(), control: Control::Idle };
        let mut sim = Sim::from_setup(&GameSetup { seed: 1, map: Arc::new(MapDef::empty()), content: db.clone(), players: vec![seat], options: GameOptions::default() });
        let id = sim.spawn_def(db.key("t_hulk").unwrap(), PlayerId(0), Vec3::ZERO, (Fixed::ONE, Fixed::ZERO)).unwrap();
        assert!(sim.system_switched_off(id, 3), "never online");
        for _ in 0..30 {
            sim.step(&[]);
        }
        let crew = sim.units.get(id).unwrap().crew.unwrap()[0];
        assert_eq!(crew < Fixed::from_int(100), drains, "loss {loss}");
    }
}

/// The mission switches of a craft reach a station in the Armada II family; in Armada I only the
/// special-forces flag does, in Native none.
#[test]
fn a_stations_mission_switches_by_game() {
    for profile in Profile::ALL {
        let mut station = UnitDef::new("t_station", "research");
        station.hull = Fixed::from_int(100);
        let db = Arc::new(ContentDb::builder().profile(profile).unit(station).build().unwrap());
        let seat = PlayerSetup { id: PlayerId(0), team: TeamId(0), race: "t".into(), control: Control::Idle };
        let mut sim = Sim::from_setup(&GameSetup { seed: 1, map: Arc::new(MapDef::empty()), content: db.clone(), players: vec![seat], options: GameOptions::default() });
        let id = sim.spawn_def(db.key("t_station").unwrap(), PlayerId(0), Vec3::ZERO, (Fixed::ONE, Fixed::ZERO)).unwrap();
        for edit in [Edit::CraftCanRepair(id, false), Edit::DerelictAllowed(id, true), Edit::SpecialForces(id, true)] {
            sim.apply_edit(PlayerId::SCRIPT, &edit);
        }
        let s = sim.switches(id).unwrap();
        let family = profile.is_armada2();
        assert_eq!((s.no_repair, s.derelict_ok, s.special_forces), (family, family, family || profile == Profile::Sta1Classic), "{profile:?}");
    }
}

/// A system that is off without a hit having destroyed it, and without a script's flag.
#[test]
fn a_repaired_system_nothing_holds_comes_back_when_it_is_whole_and_not_before() {
    for profile in [Profile::Fo4, Profile::FleetOps4, Profile::Fo3, Profile::Sta2Classic] {
        let (mut sim, ship, _) = sim_on(profile);
        sim.subsystems.edit(ship, |r| {
            r.damage[4] = Fixed::from_int(50).to_bits();
            r.off |= 1 << 4;
        });
        sim.yard_repair_system(ship, 4, Fixed::from_int(20));
        sim.step(&[]);
        assert!(!online(&sim, ship, 4), "{profile:?}: the first mended points do not bring it back");
        sim.yard_repair_system(ship, 4, Fixed::from_int(50));
        sim.step(&[]);
        assert!(online(&sim, ship, 4), "{profile:?}: whole");
    }
    let (mut sim, ship, _) = sim_on(Profile::Sta1Classic);
    sim.subsystems.edit(ship, |r| {
        r.damage[4] = Fixed::from_int(50).to_bits();
        r.off |= 1 << 4;
    });
    sim.yard_repair_system(ship, 4, Fixed::from_int(50));
    sim.step(&[]);
    assert!(!online(&sim, ship, 4), "Armada I: stays off");
}

/// Every repair of a craft whose maximum a script wrote ends at that maximum, past the class's points or short of them,
/// and the system counts as whole there (read from the executable, static).
#[test]
fn repair_mends_a_system_up_to_the_maximum_a_script_wrote() {
    // The class gives 50 points.
    for (max, damage_when_whole) in [(80, -30), (20, 30)] {
        let (mut sim, ship, _) = sim();
        destroy(&mut sim, ship, 4);
        sim.step(&[write(Subsystem::Sensors, SystemField::MaxHitpoints(max))(ship)]);
        let points = |sim: &Sim| sim.view().appearance.systems(ship).unwrap()[4].unwrap().health[0];
        let mut last = points(&sim);
        let mut steps = 0;
        while !online(&sim, ship, 4) {
            assert!(points(&sim) < Fixed::from_int(max), "maximum {max}: still short of it while off");
            sim.step(&[]);
            assert!(points(&sim) >= last);
            last = points(&sim);
            steps += 1;
            assert!(steps < 20_000, "maximum {max}: never mended");
        }
        assert_eq!(points(&sim), Fixed::from_int(max), "back on at its maximum");
        assert!(!sim.subsystems.get(ship).unwrap().destroyed(4));
        for _ in 0..60 {
            sim.step(&[]);
        }
        // Neither the craft's own repair nor a yard takes it further.
        sim.yard_repair_system(ship, 4, Fixed::from_int(500));
        assert_eq!(sim.subsystems.get(ship).unwrap().damage[4], Fixed::from_int(damage_when_whole).to_bits());
        let row = sim.subsystems.get(ship).unwrap();
        assert!(!sim.system_needs_repair(ship, 4, row.damage[4]), "a yard has nothing to do");
        let shown = sim.system_view().into_iter().find(|v| v.entity == ship).unwrap();
        assert_eq!((shown.health[4], shown.on[4]), (Fixed::ONE, true), "shown whole");
        // Saved with the match.
        let back = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
        assert_eq!(back.digest(), sim.digest());
        assert_eq!(back.subsystems.get(ship), sim.subsystems.get(ship));
    }
}

/// An undamaged craft given a higher maximum has points to gain, and a hit takes them first.
#[test]
fn a_whole_system_with_a_raised_maximum_mends_up_to_it() {
    let (mut sim, ship, _) = sim();
    sim.step(&[write(Subsystem::Weapons, SystemField::MaxHitpoints(52))(ship)]);
    assert!(sim.system_needs_repair(ship, 1, 0), "a yard has something to do");
    let damage = |sim: &Sim| sim.subsystems.get(ship).map_or(0, |r| r.damage[1]);
    let mut steps = 0;
    while damage(&sim) != Fixed::from_int(-2).to_bits() {
        sim.step(&[]);
        steps += 1;
        assert!(steps < 20_000, "never mended");
    }
    sim.step(&[cmd(Edit::SubsystemDamage(ship, Subsystem::Weapons, Fixed::from_int(2)))]);
    assert!(damage(&sim) <= 0 && damage(&sim) > Fixed::from_int(-2).to_bits(), "back near the class's points");
}

/// A system a hit destroyed whose maximum a script then writes down to what it has is whole: the next update brings it
/// back. A maximum of zero brings nothing back.
#[test]
fn a_maximum_written_down_to_the_points_left_brings_a_destroyed_system_back() {
    for (max, back) in [(10, true), (0, false)] {
        let (mut sim, ship, _) = sim();
        destroy(&mut sim, ship, 4);
        sim.subsystems.edit(ship, |r| r.damage[4] = Fixed::from_int(30).to_bits());
        sim.step(&[write(Subsystem::Sensors, SystemField::MaxHitpoints(max))(ship)]);
        for _ in 0..2 {
            sim.step(&[]);
        }
        assert_eq!(online(&sim, ship, 4), back, "maximum {max}");
        assert_eq!(sim.subsystems.get(ship).unwrap().damage[4], Fixed::from_int(30).to_bits(), "maximum {max}: keeps its points");
    }
}

/// A system the class gives no points gets them from a written maximum: repairs mend it and it comes online.
#[test]
fn a_maximum_written_on_a_system_without_class_points_is_mended_up_to() {
    let mut ship = UnitDef::new("t_bare", "craft");
    ship.hull = Fixed::from_int(100);
    ship.system_hit_points = [50, 50, 50, 50, 0].map(Fixed::from_int);
    ship.systems_absent = 1 << 4;
    let db = Arc::new(ContentDb::builder().profile(Profile::Fo4).unit(ship).build().unwrap());
    let seat = PlayerSetup { id: PlayerId(0), team: TeamId(0), race: "t".into(), control: Control::Idle };
    let mut sim = Sim::from_setup(&GameSetup { seed: 1, map: Arc::new(MapDef::empty()), content: db.clone(), players: vec![seat], options: GameOptions::default() });
    let ship = sim.spawn_def(db.key("t_bare").unwrap(), PlayerId(0), Vec3::ZERO, (Fixed::ONE, Fixed::ZERO)).unwrap();
    assert!(sim.system_switched_off(ship, 4));
    sim.step(&[write(Subsystem::Sensors, SystemField::MaxHitpoints(5))(ship)]);
    let mut steps = 0;
    while sim.system_switched_off(ship, 4) {
        sim.step(&[]);
        steps += 1;
        assert!(steps < 20_000, "never mended");
    }
    assert_eq!(sim.system_points(ship, 4).map(|p| p[0]), Some(Fixed::from_int(5)));
}
