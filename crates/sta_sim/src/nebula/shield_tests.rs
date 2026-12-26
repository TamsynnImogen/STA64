//! SIM-75 slice 2: shields after leaving a shield-disabling nebula, on authored data only.

use sta_content::Profile;
use sta_core::{EntityId, Fixed};

use super::tests::{content_in, neb, put, run, sim_with, v};
use crate::command::{Command, CommandKind, Edit, Subsystem};
use crate::{Sim, WorldSource};
use sta_core::PlayerId;

const NEAR: i32 = 1000;
const FAR: i32 = 5000;
/// STA64's own profile without a `shieldDelay`: the off-time and the default of three seconds.
const RETURN_DELAY: u64 = 4 * sta_core::TICK_HZ as u64;

fn entry() -> Fixed {
    Fixed::from_int(150)
}

/// The entry value with the recharge of the step it returns on.
fn back(s: &Sim, id: EntityId) -> Fixed {
    entry() + s.content().unwrap().unit(s.unit(id).unwrap().def).unwrap().shields.recharge
}

fn shields(s: &Sim, id: EntityId) -> Fixed {
    s.unit(id).unwrap().shields.now[0]
}

fn world_in(profile: Option<Profile>, regions: &[(&str, i32)]) -> (Sim, EntityId) {
    world_crew(profile, regions, false)
}

fn world_crew(profile: Option<Profile>, regions: &[(&str, i32)], crew_loss: bool) -> (Sim, EntityId) {
    let regions = regions.iter().map(|(odf, x)| neb(odf, v(*x, 1000), 300)).collect();
    let mut s = sim_with(regions, content_in(crew_loss, profile));
    let id = put(&mut s, "fx_cruiser", 1, v(NEAR, 1000));
    s.units.get_mut(id).unwrap().shields.now = [entry(); 4];
    (s, id)
}

fn world() -> (Sim, EntityId) {
    world_in(None, &[("fx_still", NEAR)])
}

fn teleport(s: &mut Sim, id: EntityId, x: i32) {
    s.units.get_mut(id).unwrap().pos = v(x, 1000);
}

/// Steps until the shields are above 0; returns the steps taken and the value then.
fn until_back(s: &mut Sim, id: EntityId, limit: u64) -> Option<(u64, Fixed)> {
    (1..=limit).find_map(|n| {
        s.step(&[]);
        (shields(s, id) > Fixed::ZERO).then(|| (n, shields(s, id)))
    })
}

#[test]
fn the_entry_value_returns_in_one_step_after_the_delay_and_not_before() {
    let (mut s, id) = world();
    run(&mut s, 5);
    assert_eq!(shields(&s, id), Fixed::ZERO, "held at 0 inside");
    teleport(&mut s, id, FAR);
    // The shields stay at 0 for the whole delay, not recharging.
    run(&mut s, RETURN_DELAY as u32 - 1);
    assert_eq!(shields(&s, id), Fixed::ZERO, "no restore before the delay, no recharge from 0");
    // One step later: the entry value itself, not a recharge step above 0.
    s.step(&[]);
    assert_eq!(shields(&s, id), back(&s, id));
    assert!(s.nebula_shields.is_empty(), "the state is spent");
}

#[test]
fn the_value_on_entry_is_what_returns_even_when_it_was_not_full() {
    // Entry value, not the maximum, for a craft that entered below it: measured (stock Armada II 1.1, five samples, two classes).
    let (mut s, id) = world();
    s.units.get_mut(id).unwrap().shields.now = [Fixed::from_int(37), Fixed::from_int(11), Fixed::from_int(5), Fixed::from_int(2)];
    run(&mut s, 3);
    teleport(&mut s, id, FAR);
    let (n, _) = until_back(&mut s, id, 2 * RETURN_DELAY).unwrap();
    assert_eq!(n, RETURN_DELAY);
    let gain = back(&s, id) - entry();
    assert_eq!(s.unit(id).unwrap().shields.now, [37, 11, 5, 2].map(|p| Fixed::from_int(p) + gain));
}

#[test]
fn back_inside_during_the_delay_keeps_the_entry_value_and_what_is_left_of_the_countdown() {
    let (mut s, id) = world();
    run(&mut s, 3);
    teleport(&mut s, id, FAR);
    run(&mut s, RETURN_DELAY as u32 / 2);
    teleport(&mut s, id, NEAR);
    run(&mut s, RETURN_DELAY as u32);
    assert_eq!(shields(&s, id), Fixed::ZERO, "held again inside, even past the first delay");
    teleport(&mut s, id, FAR);
    // Half of the four seconds outside, one of them the off-time: 31 ticks of the countdown have run, and one
    // more on the first tick back inside, where the timers come before the nebula.
    assert_eq!(until_back(&mut s, id, RETURN_DELAY), Some((RETURN_DELAY - 32, back(&s, id))), "the value of the first entry, not 0");
}

#[test]
fn entering_with_the_shields_at_zero_gives_nothing_back() {
    let (mut s, id) = world();
    s.units.get_mut(id).unwrap().shields.now = [Fixed::ZERO; 4];
    run(&mut s, 3);
    teleport(&mut s, id, FAR);
    run(&mut s, RETURN_DELAY as u32 - 1);
    assert_eq!(shields(&s, id), Fixed::ZERO);
    s.step(&[]);
    assert!(s.nebula_shields.is_empty());
    run(&mut s, 30);
    assert!(shields(&s, id) > Fixed::ZERO, "the ordinary recharge goes on from there");
}

#[test]
fn a_switched_off_generator_or_a_derelict_gets_nothing_back() {
    for derelict in [false, true] {
        let (mut s, id) = world_crew(None, &[("fx_still", NEAR)], derelict);
        run(&mut s, 3);
        teleport(&mut s, id, FAR);
        run(&mut s, RETURN_DELAY as u32 / 2);
        if derelict {
            let mut ctx = crate::combat::casualty::Ctx { upgrades: &Default::default(), subsystems: &mut s.subsystems, rng: &mut s.rng, switches: &s.switches, colonies: &mut s.colonies, timed: None };
            crate::combat::casualty::kill_crew(s.units.get_mut(id).unwrap(), &mut ctx, Fixed::from_int(10_000));
            assert!(s.subsystems.get(id).unwrap().derelict, "the empty crew latches the derelict");
        } else {
            s.step(&[Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(Edit::Subsystem(id, Subsystem::Shields, false)) }]);
        }
        run(&mut s, RETURN_DELAY as u32);
        assert_eq!(shields(&s, id), Fixed::ZERO, "derelict {derelict}");
        assert!(!s.nebula_shields.is_empty(), "the remembered value waits (derelict {derelict})");
    }
}

#[test]
fn a_craft_destroyed_in_the_delay_takes_its_state_with_it_and_an_owner_change_keeps_it() {
    let (mut s, id) = world();
    run(&mut s, 3);
    teleport(&mut s, id, FAR);
    run(&mut s, 5);
    assert!(!s.nebula_shields.is_empty());
    assert!(s.despawn(id, None));
    assert!(s.nebula_shields.is_empty());

    let (mut s, id) = world();
    run(&mut s, 3);
    teleport(&mut s, id, FAR);
    run(&mut s, 5);
    s.units.get_mut(id).unwrap().owner = PlayerId(2);
    run(&mut s, RETURN_DELAY as u32 - 5);
    assert_eq!(shields(&s, id), back(&s, id), "restored for the new owner");
}

#[test]
fn leaving_one_of_two_overlapping_kinds_is_not_leaving() {
    let (mut s, id) = world_in(None, &[("fx_still", NEAR), ("fx_still2", NEAR + 500)]);
    // In both, then only in the second: never out.
    run(&mut s, 3);
    teleport(&mut s, id, NEAR + 500);
    run(&mut s, 2 * RETURN_DELAY as u32);
    assert_eq!(shields(&s, id), Fixed::ZERO);
    teleport(&mut s, id, FAR);
    run(&mut s, RETURN_DELAY as u32 - 1);
    assert_eq!(shields(&s, id), Fixed::ZERO);
    s.step(&[]);
    assert_eq!(shields(&s, id), back(&s, id), "the value from the first entry");
}

#[test]
fn armada_one_keeps_recharging_from_zero_and_keeps_no_state() {
    let (mut s, id) = world_in(Some(Profile::Sta1Classic), &[("fx_still", NEAR)]);
    run(&mut s, 3);
    assert!(s.nebula_shields.is_empty());
    teleport(&mut s, id, FAR);
    let (n, now) = until_back(&mut s, id, 10).unwrap();
    assert_eq!(n, 1, "recharging at once");
    assert!(now < entry(), "from 0 in small steps");
}

/// Bench batch 5 (Armada I, measured): the single health pool reads zero inside and is back at
/// its earlier value on the first tick outside, with no wait and no recharge from zero.
#[test]
fn armada_one_holds_its_health_pool_at_zero_inside_and_returns_it_on_leaving() {
    let (mut s, id) = world_in(Some(Profile::Sta1Classic), &[("fx_still", NEAR)]);
    {
        let u = s.units.get_mut(id).unwrap();
        u.shields.max = Fixed::ZERO;
        u.shields.now = [Fixed::ZERO; 4];
        u.hull[0] = Fixed::from_int(120);
    }
    let pool = |s: &Sim| s.unit(id).unwrap().hull[0];
    run(&mut s, 5);
    assert_eq!(pool(&s), crate::combat::casualty::A1_HEALTH_ZERO, "held at zero inside, alive");
    teleport(&mut s, id, FAR);
    s.step(&[]);
    assert_eq!(pool(&s), Fixed::from_int(120), "the earlier value on the first tick outside");
    assert!(s.nebula_shields.is_empty(), "the state is spent");
}

#[test]
fn a_craft_in_no_such_nebula_has_no_state() {
    let mut s = sim_with(vec![], content_in(false, None));
    put(&mut s, "fx_cruiser", 1, v(NEAR, 1000));
    run(&mut s, 5);
    assert!(s.nebula_shields.is_empty());
}

#[test]
fn a_save_in_the_middle_of_the_delay_loads_exactly_and_finishes_the_same() {
    let (mut s, id) = world();
    run(&mut s, 3);
    teleport(&mut s, id, FAR);
    run(&mut s, RETURN_DELAY as u32 / 2);
    let bytes = s.snapshot();
    let mut back = Sim::from_snapshot(&bytes, s.content().cloned()).unwrap();
    assert_eq!(back.snapshot(), bytes, "save, load, save");
    assert_eq!(back.digest(), s.digest());
    assert!(!back.nebula_shields.is_empty());
    for _ in 0..RETURN_DELAY + 2 {
        s.step(&[]);
        back.step(&[]);
        assert_eq!(back.digest(), s.digest());
    }
    assert_eq!(shields(&back, id), shields(&s, id));
    assert!(shields(&s, id) >= entry(), "back at the entry value, recharging from there");
}

#[test]
fn a_save_inside_the_nebula_round_trips_and_the_record_is_in_the_combat_digest() {
    let (mut s, _) = world();
    run(&mut s, 3);
    let bytes = s.snapshot();
    let back = Sim::from_snapshot(&bytes, s.content().cloned()).unwrap();
    assert_eq!(back.snapshot(), bytes);
    assert_eq!(back.digest(), s.digest());
    // The same tick, differing only in the record.
    let mut bare = s.clone();
    bare.nebula_shields = Default::default();
    assert_eq!(s.section_digests().differing(&bare.section_digests()), ["combat"]);
}

fn leave_with_delay(profile: Profile, seconds: Option<Fixed>) -> (Sim, EntityId) {
    let db = super::tests::content_with_delay(false, Some(profile), seconds);
    let mut s = sim_with(vec![neb("fx_still", v(NEAR, 1000), 300)], db);
    let id = put(&mut s, "fx_cruiser", 1, v(NEAR, 1000));
    s.units.get_mut(id).unwrap().shields.now = [entry(); 4];
    run(&mut s, 3);
    assert_eq!(shields(&s, id), Fixed::ZERO);
    teleport(&mut s, id, FAR);
    (s, id)
}

#[test]
fn the_authored_delay_follows_one_second_off() {
    let second = u64::from(sta_core::TICK_HZ);
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4, Profile::Native] {
        for seconds in [None, Some(0), Some(1), Some(6)] {
            let (mut s, id) = leave_with_delay(profile, seconds.map(Fixed::from_int));
            // #1775: with a zero delay the shields are back on the first step outside (measured on stock Armada II),
            // where the generator is still off and adds nothing; an absent key is zero in the Armada II family (read
            // from the executables, static) and three seconds in STA64's own profile.
            let seconds = seconds.unwrap_or(if profile == Profile::Native { 3 } else { 0 }) as u64;
            let (wait, value) = if seconds == 0 { (1, entry()) } else { ((1 + seconds) * second, back(&s, id)) };
            assert_eq!(until_back(&mut s, id, wait), Some((wait, value)), "{profile:?} {seconds:?}");
        }
    }
}

#[test]
fn damaged_generator_waits_for_full_repair_before_the_authored_delay_even_across_a_save() {
    let (mut s, id) = leave_with_delay(Profile::Fo4, Some(Fixed::ONE));
    let damage = |points| Command {
        player: PlayerId::SCRIPT, seq: 0,
        kind: CommandKind::Edit(Edit::SubsystemDamage(id, Subsystem::Shields, Fixed::from_int(points))),
    };
    s.step(&[damage(12)]);
    run(&mut s, RETURN_DELAY as u32);
    assert_eq!(shields(&s, id), Fixed::ZERO);
    let mut loaded = Sim::from_snapshot(&s.snapshot(), s.content().cloned()).unwrap();
    for sim in [&mut s, &mut loaded] {
        sim.step(&[damage(-12)]);
        assert_eq!(until_back(sim, id, RETURN_DELAY), Some((u64::from(sta_core::TICK_HZ), back(sim, id))));
    }
    assert_eq!(loaded.snapshot(), s.snapshot());
}

const A2_FAMILY: [Profile; 4] = [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];

/// One hit of `damage` on `id`, through the damage pass, at the sim's tick.
pub(crate) fn hit(s: &mut Sim, id: EntityId, damage: i32) {
    let db = s.content().cloned().unwrap();
    let mut events = vec![crate::event::SimEvent::Hit {
        target: id, by: id, weapon: sta_content::ContentKey::NONE, facing: 0,
        shield: Fixed::ZERO, hull: Fixed::from_int(damage), at: sta_core::Vec3::ZERO,
    }];
    let mut ctx = crate::combat::casualty::Ctx { upgrades: &Default::default(), subsystems: &mut s.subsystems, rng: &mut s.rng, switches: &s.switches, colonies: &mut s.colonies, timed: None };
    crate::combat::damage::apply(&mut s.units, &db, &mut events, 0, &mut ctx, &mut s.zero_shield_holds, s.clock, &s.specials, &[]);
}

/// The return is the craft's one shield countdown (read from the executables, static): a hit at zero during it
/// restarts it at the craft's `shieldDelay`.
#[test]
fn a_hit_at_zero_during_the_return_restarts_the_wait() {
    let second = u64::from(sta_core::TICK_HZ);
    for profile in A2_FAMILY {
        let (mut s, id) = leave_with_delay(profile, Some(Fixed::from_int(2)));
        run(&mut s, 2 * second as u32);
        // The hit falls on the step to come.
        hit(&mut s, id, 1);
        assert_eq!(until_back(&mut s, id, 4 * second), Some((2 * second + 2, back(&s, id))), "{profile:?}");
    }
}

/// With the points back and the generator still off, as a replacement may start, the wait after a hit on empty shields
/// begins only once the generator is on.
#[test]
fn a_hit_while_only_the_generator_is_off_waits_for_the_generator() {
    let second = u64::from(sta_core::TICK_HZ);
    for profile in A2_FAMILY {
        let mut s = sim_with(Vec::new(), super::tests::content_with_delay(false, Some(profile), Some(Fixed::from_int(2))));
        let id = put(&mut s, "fx_cruiser", 1, v(FAR, 1000));
        run(&mut s, 1);
        let off_until = s.clock + second;
        s.nebula_shields.hand_over(id, None, Some(off_until), s.clock);
        s.units.get_mut(id).unwrap().shields.now = [Fixed::ZERO; 4];
        hit(&mut s, id, 1);
        let (wait, _) = until_back(&mut s, id, 4 * second).expect("the shields recharge again");
        assert!(wait.abs_diff(3 * second) <= 2, "{profile:?}: {wait}");
    }
}

/// The countdown stands still while the craft may not repair (read from the executables, static).
#[test]
fn the_wait_stands_still_while_the_craft_may_not_repair() {
    let second = u64::from(sta_core::TICK_HZ);
    for profile in A2_FAMILY {
        let (mut s, id) = leave_with_delay(profile, Some(Fixed::from_int(2)));
        let edit = |on| Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(Edit::CraftCanRepair(id, on)) };
        run(&mut s, 2 * second as u32);
        s.step(&[edit(false)]);
        run(&mut s, 19);
        s.step(&[edit(true)]);
        // Three seconds after leaving would be nine steps on; the twenty ticks come on top.
        assert_eq!(until_back(&mut s, id, 4 * second), Some((29, back(&s, id))), "{profile:?}");
    }
}

/// A derelict keeps the recorded value (read from the executables, static).
#[test]
fn a_derelict_keeps_the_record_in_the_armada_two_family() {
    for profile in A2_FAMILY {
        let (mut s, id) = world_crew(Some(profile), &[("fx_still", NEAR)], true);
        run(&mut s, 3);
        teleport(&mut s, id, FAR);
        let mut ctx = crate::combat::casualty::Ctx { upgrades: &Default::default(), subsystems: &mut s.subsystems, rng: &mut s.rng, switches: &s.switches, colonies: &mut s.colonies, timed: None };
        crate::combat::casualty::kill_crew(s.units.get_mut(id).unwrap(), &mut ctx, Fixed::from_int(10_000));
        run(&mut s, 3 * RETURN_DELAY as u32);
        assert_eq!(shields(&s, id), Fixed::ZERO, "{profile:?}");
        assert!(!s.nebula_shields.is_empty(), "{profile:?}");
    }
}

/// A yard's repair runs the countdown at its pace (read from the executables, static).
#[test]
fn a_repair_shortens_the_return() {
    let second = u64::from(sta_core::TICK_HZ);
    for profile in A2_FAMILY {
        let (mut s, id) = leave_with_delay(profile, Some(Fixed::from_int(2)));
        run(&mut s, 2 * second as u32);
        // One second of the countdown left: one repair tick spends it.
        assert_eq!(s.dock_shield_countdown(id, Fixed::from_int(50)), Fixed::ZERO, "{profile:?}");
        assert_eq!(until_back(&mut s, id, 2), Some((1, back(&s, id))), "{profile:?}: back on the next step");
        let (mut s, id) = leave_with_delay(profile, Some(Fixed::from_int(4)));
        run(&mut s, 2 * second as u32);
        // One repair tick runs fifty of the ticks left, the rest waits.
        s.dock_shield_countdown(id, Fixed::from_int(50));
        assert_eq!(until_back(&mut s, id, 4 * second), Some((5 * second - 2 * second - 50, back(&s, id))), "{profile:?}");
        // The countdown runs for a repair inside the off-time and inside the nebula too.
        let (mut s, id) = leave_with_delay(profile, Some(Fixed::from_int(4)));
        s.dock_shield_countdown(id, Fixed::from_int(50));
        assert_eq!(until_back(&mut s, id, 5 * second), Some((5 * second - 50, back(&s, id))), "{profile:?}");
    }
}
