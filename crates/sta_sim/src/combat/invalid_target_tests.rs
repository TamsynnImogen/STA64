//! The per-team invalid-target mark (`combat::invalid_target`): who marks, how long a mark lasts
//! per game, and who reads it. Invented names and values.

use std::sync::Arc;

use sta_content::{A2Effect, A2SpecialDef, A2Target, ContentDb, DefRef, Hardpoint, MapDef, MoveStats, Profile, UnitDef, WeaponDef, WeaponKind};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};

use super::invalid_target::{ROOTS_KEEP_TICKS, roots_gate_skips};
use crate::command::{Command, CommandKind, Order, Target};
use crate::event::{SimEvent, Target as Aim};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, WorldSource};

const ARMADA_TWO: [Profile; 4] = [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];

fn n(v: i32) -> Fixed {
    Fixed::from_int(v)
}

fn at(x: i32, z: i32) -> Vec3 {
    Vec3 { x: n(x), y: Fixed::ZERO, z: n(z) }
}

/// A holding beam special that lasts for the whole test; `flag` sets `forceInvalidateTarget`.
fn hold(flag: bool, lod_shift: Option<Fixed>) -> WeaponDef {
    hold_for(flag, lod_shift, 10_000)
}

/// [`hold`] lasting `ticks`.
fn hold_for(flag: bool, lod_shift: Option<Fixed>, ticks: u32) -> WeaponDef {
    let mut w = WeaponDef::new("fx_hold", "fx_hold", WeaponKind::Beam);
    w.base.special = Some(true);
    w.base.switch_to_attack = Some(false);
    w.base.need_target = Some(true);
    w.base.force_invalidate_target = flag.then_some(true);
    w.base.lod_shift = lod_shift;
    w.range = n(400);
    w.energy_cost = n(1);
    w.a2_special = Some(A2SpecialDef {
        effect: A2Effect::HoldingBeam { delay: 0, interval: 1_000_000, party: Fixed::ZERO },
        target: A2Target::Entity, duration: 100_000, flight: ticks.into(), max_targets: 1, hit_condition: 0, projectile: false,
    });
    w
}

fn db(profile: Profile, hold: WeaponDef, caster: &[&str]) -> ContentDb {
    db_with(profile, hold, caster, |_| {})
}

/// [`db`] with the target's class changed by `target`.
fn db_with(profile: Profile, hold: WeaponDef, caster: &[&str], target: impl Fn(&mut UnitDef)) -> ContentDb {
    let mut gun = WeaponDef::new("fx_gun", "phaser", WeaponKind::Beam);
    gun.range = n(500);
    gun.damage = n(1);
    gun.refire = 10;
    gun.duration = 2;
    let ship = |name: &str, mounts: &[&str]| {
        let mut u = UnitDef::new(name, "craft");
        u.race = "fx".into();
        u.hardpoints = mounts.iter().map(|&m| Hardpoint { weapon: DefRef::new(m), node: "hp01".into(), arc: None }).collect();
        u.movement = MoveStats::from_f32(5.0, 1.5, 1.6, 1.6, 0.3);
        u.hull = n(100_000);
        u.crew = n(40);
        u.maximum_crew = Some(n(40));
        u.special_energy_max = n(100_000);
        u.system_hit_points = [n(100); 5];
        u.sensor = n(2000);
        u
    };
    let mut other = ship("fx_other", &[]);
    target(&mut other);
    ContentDb::builder().profile(profile).features(profile.features())
        .weapon(gun).weapon(hold)
        .unit(ship("fx_caster", caster)).unit(ship("fx_gunner", &["fx_gun"])).unit(other)
        .build().unwrap()
}

struct Scene {
    sim: Sim,
    caster: EntityId,
    gunner: EntityId,
    target: EntityId,
    /// A unit of a third seat, an enemy of the target's seat, in range of the target only.
    outsider: EntityId,
}

/// Seat 0: the caster at the origin and a gunner beside it; seat 1: the target ahead of them; seat
/// 2: an outsider gunner on the far side of the target, out of the others' reach. `computer`: seat 0 is a computer seat.
fn scene(profile: Profile, hold: WeaponDef, computer: bool) -> Scene {
    scene_with(profile, hold, computer, &["fx_hold"])
}

/// [`scene`] with the caster's weapons `mounts`.
fn scene_with(profile: Profile, hold: WeaponDef, computer: bool, mounts: &[&str]) -> Scene {
    scene_of(db(profile, hold, mounts), computer)
}

/// [`scene`] with the content `db`.
fn scene_of(db: ContentDb, computer: bool) -> Scene {
    let seat = |p: u8, control| PlayerSetup { id: PlayerId(p), team: TeamId(p), race: "fx".into(), control };
    let first = if computer { Control::Ai("test".into()) } else { Control::Idle };
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 7,
        content: Arc::new(db),
        map: Arc::new(MapDef::empty()),
        options: GameOptions::default(),
        players: vec![seat(0, first), seat(1, Control::Idle), seat(2, Control::Idle)],
    });
    let db = Arc::clone(sim.content.as_ref().unwrap());
    let key = |name: &str| db.key(name).unwrap();
    // Every gunner faces the target (their engines are off, so they cannot turn).
    let caster = sim.spawn_def(key("fx_caster"), PlayerId(0), at(0, 0), (Fixed::ZERO, Fixed::ONE)).unwrap();
    let gunner = sim.spawn_def(key("fx_gunner"), PlayerId(0), at(50, 0), (Fixed::ZERO, Fixed::ONE)).unwrap();
    let target = sim.spawn_def(key("fx_other"), PlayerId(1), at(0, 300), (Fixed::ZERO, Fixed::ONE)).unwrap();
    let outsider = sim.spawn_def(key("fx_gunner"), PlayerId(2), at(0, 700), (Fixed::ZERO, -Fixed::ONE)).unwrap();
    for id in [caster, gunner, target, outsider] {
        let u = sim.units.get_mut(id).unwrap();
        u.flags = u.flags.with(crate::view::UnitFlags::ENGINES_OFF, true);
    }
    Scene { sim, caster, gunner, target, outsider }
}

/// The gunners hold their weapons, so nothing in the scene hits the target.
fn quiet(s: &mut Scene) {
    for id in [s.gunner, s.outsider] {
        let u = s.sim.units.get_mut(id).unwrap();
        u.flags = u.flags.with(crate::view::UnitFlags::WEAPONS_OFF, true);
    }
}

fn order(player: u8, order: Order) -> Command {
    Command { player: PlayerId(player), seq: 0, kind: CommandKind::Order(order) }
}

fn cast(s: &Scene) -> Command {
    order(0, Order::Special { units: vec![s.caster], slot: 0, target: Target::Entity(s.target) })
}

/// The ticks (counted from 0) on which `shooter` fired at `target` while the scene ran `ticks`
/// ticks, `commands` given on the tick they are keyed by.
fn shots_at(s: &mut Scene, shooter: EntityId, target: EntityId, ticks: u32, commands: &[(u32, Command)]) -> Vec<u32> {
    let mut out = Vec::new();
    for i in 0..ticks {
        let cmds: Vec<Command> = commands.iter().filter(|(t, _)| *t == i).map(|(_, c)| c.clone()).collect();
        for e in WorldSource::step(&mut s.sim, &cmds).events {
            if let SimEvent::Fired { shooter: by, target: Aim::Entity(t), .. } = e
                && by == shooter
                && t == target
            {
                out.push(i);
            }
        }
    }
    out
}

#[test]
fn the_view_carries_what_the_target_tests_read() {
    // Stock Armada II has no combat situation to read them: its view stays empty.
    let mut s = scene(Profile::Sta2Classic, hold(true, None), false);
    let target = s.target;
    s.sim.subsystems.edit(target, |r| r.derelict = true);
    assert_eq!(s.sim.view().target_tests, crate::view::TargetTestsView::default(), "stock Armada II");
    for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let mut s = scene(profile, hold(true, None), false);
        let target = s.target;
        let empty = s.sim.view().target_tests.clone();
        assert_eq!(empty, crate::view::TargetTestsView::default(), "{profile:?}: nothing to list");
        s.sim.subsystems.edit(target, |r| r.derelict = true);
        s.sim.invalid_targets.mark_now(target, PlayerId(1));
        assert_eq!(s.sim.apply_switch_edit(&crate::command::Edit::AllowAsTarget { id: target, player: PlayerId(2), allowed: false }), Some(true));
        let tests = s.sim.view().target_tests.clone();
        assert!(tests.is_derelict(target), "{profile:?}: derelict");
        assert!(tests.marked_for(target, PlayerId(1)) && !tests.marked_for(target, PlayerId(2)), "{profile:?}: marked for seat 1 only");
        assert!(tests.barred_for(target, PlayerId(2)) && !tests.barred_for(target, PlayerId(1)), "{profile:?}: barred for seat 2 only");
    }
}

#[test]
fn a_held_target_is_left_alone_by_the_holders_team_only() {
    for profile in ARMADA_TWO {
        let mut s = scene(profile, hold(true, None), false);
        let c = cast(&s);
        let (gunner, outsider, target) = (s.gunner, s.outsider, s.target);
        assert!(shots_at(&mut s, gunner, target, 90, &[(0, c.clone())]).is_empty(), "{profile:?}: the holder's teammate holds fire");
        assert_eq!(s.sim.specials.holding_beam_counts(&s.sim.units).len(), 1, "{profile:?}: the hold lasts");
        assert!(!shots_at(&mut s, outsider, target, 30, &[]).is_empty(), "{profile:?}: another team still fires");
        // Without the key the teammate fires at the held target.
        let mut s = scene(profile, hold(false, None), false);
        let c = cast(&s);
        let (gunner, target) = (s.gunner, s.target);
        assert!(!shots_at(&mut s, gunner, target, 90, &[(0, c)]).is_empty(), "{profile:?}: no key, no mark");
    }
}

#[test]
fn armada_one_and_native_keep_no_mark() {
    for profile in [Profile::Sta1Classic, Profile::Native] {
        let mut s = scene(profile, hold(true, None), false);
        let c = cast(&s);
        let (gunner, target) = (s.gunner, s.target);
        shots_at(&mut s, gunner, target, 10, &[(0, c)]);
        assert!(s.sim.invalid_targets.is_empty(), "{profile:?}");
    }
}

#[test]
fn an_explicit_attack_fires_on_the_tick_of_the_order_only() {
    for profile in ARMADA_TWO {
        let mut s = scene(profile, hold(true, None), false);
        let c = cast(&s);
        let attack = order(0, Order::Attack { units: vec![s.gunner], target: s.target });
        let (gunner, target) = (s.gunner, s.target);
        // The order comes once the gunner's weapon is long ready.
        let shots = shots_at(&mut s, gunner, target, 240, &[(0, c), (150, attack)]);
        assert_eq!(shots, [150], "{profile:?}: the order clears the mark for its own tick");
        assert_eq!(s.sim.weapons.attack_of(gunner), Some(target), "{profile:?}: the order is kept");
    }
}

#[test]
fn a_projectile_or_beam_hit_marks_for_one_update_in_the_armada_two_family() {
    for profile in ARMADA_TWO {
        let mut s = scene(profile, hold(true, None), false);
        let db = Arc::clone(s.sim.content.as_ref().unwrap());
        let w = db.weapon(db.key("fx_hold").unwrap()).unwrap();
        // The ordnance phase marks for the next update; the update after it clears the mark.
        s.sim.begin_invalid_marks(&db, &[]);
        s.sim.mark_from_ordnance(&db, w, s.caster, s.target);
        assert!(!s.sim.invalid_targets.marked(s.target, PlayerId(0)), "{profile:?}: not before the phase closes");
        s.sim.finish_invalid_marks(&db, s.sim.events.len());
        assert!(s.sim.invalid_targets.marked(s.target, PlayerId(0)), "{profile:?}");
        assert!(!s.sim.invalid_targets.marked(s.target, PlayerId(1)), "{profile:?}: one team's bit");
        WorldSource::step(&mut s.sim, &[]);
        assert!(s.sim.invalid_targets.is_empty(), "{profile:?}: cleared at the next update");
    }
}

#[test]
fn roots_keeps_the_marks_of_a_held_unit_for_its_window_after_the_hold() {
    assert_eq!(ROOTS_KEEP_TICKS * 5, 8 * u64::from(sta_core::TICK_HZ), "the window in ticks");
    for profile in ARMADA_TWO {
        let mut s = scene(profile, hold_for(true, None, 60), false);
        quiet(&mut s);
        let c = cast(&s);
        let (gunner, target) = (s.gunner, s.target);
        shots_at(&mut s, gunner, target, 1, &[(0, c)]);
        let mut held = 0;
        while !s.sim.specials.holding_beam_counts(&s.sim.units).is_empty() && held < 200 {
            assert!(s.sim.invalid_targets.marked(target, PlayerId(0)), "{profile:?}: marked while held");
            WorldSource::step(&mut s.sim, &[]);
            held += 1;
        }
        assert!(held > 30, "{profile:?}: the hold ran");
        // The hold counted as an enemy hit on every update it lasted, up to its last one (the
        // update before the one that found it over).
        assert_eq!(s.sim.alerts.since_hit(target, s.sim.clock), Some(2), "{profile:?}");
        let mut kept = 0;
        while s.sim.invalid_targets.marked(target, PlayerId(0)) && kept < 200 {
            WorldSource::step(&mut s.sim, &[]);
            kept += 1;
        }
        // Elsewhere the mark is gone on the update the hold ends; Roots keeps it until the last
        // enemy hit, the hold's last update, is a full window old.
        let age = s.sim.alerts.since_hit(target, s.sim.clock).unwrap();
        if profile == Profile::Fo4 {
            assert!(kept > 0, "{profile:?}");
            assert_eq!(age, ROOTS_KEEP_TICKS + 1, "{profile:?}: age of the last hit when the mark goes");
        } else {
            assert_eq!((kept, age), (0, 2), "{profile:?}");
        }
    }
}

#[test]
fn roots_computer_seats_do_not_mark_a_target_with_more_crew_than_lod_shift() {
    // Crew 40 on every unit of the scene.
    for (profile, computer, lod, marks) in [
        (Profile::Fo4, true, 39, false),
        (Profile::Fo4, true, 40, true),
        (Profile::Fo4, true, -1, false),
        (Profile::Fo4, true, 0, true),
        (Profile::Fo4, false, 39, true),
        (Profile::Sta2Classic, true, 39, true),
    ] {
        let mut s = scene(profile, hold(true, Some(n(lod))), computer);
        quiet(&mut s);
        let c = cast(&s);
        let (gunner, target) = (s.gunner, s.target);
        shots_at(&mut s, gunner, target, 3, &[(0, c)]);
        assert_eq!(s.sim.specials.holding_beam_counts(&s.sim.units).len(), 1, "{profile:?}");
        assert_eq!(s.sim.invalid_targets.marked(target, PlayerId(0)), marks, "{profile:?} computer {computer} lodShift {lod}");
    }
    assert!(roots_gate_skips(n(-1), Fixed::ZERO), "a negative value never marks");
    assert!(!roots_gate_skips(Fixed::ZERO, n(1000)), "zero is no gate");
}

#[test]
fn an_attack_without_a_target_passes_over_a_marked_enemy() {
    for profile in ARMADA_TWO {
        let mut s = scene(profile, hold(true, None), false);
        let db = Arc::clone(s.sim.content.as_ref().unwrap());
        // A second enemy of seat 1, farther and better shielded: the worse pick of the two.
        let other = s.sim.spawn_def(db.key("fx_other").unwrap(), PlayerId(1), at(0, -350), (Fixed::ZERO, Fixed::ONE)).unwrap();
        s.sim.units.get_mut(other).unwrap().shields.now[0] = n(500);
        s.sim.units.get_mut(other).unwrap().flags = s.sim.units.get(other).unwrap().flags.with(crate::view::UnitFlags::ENGINES_OFF, true);
        s.sim.units.get_mut(s.outsider).unwrap().shields.now[0] = n(1000);
        let attack_any = order(0, Order::AttackAny { units: vec![s.gunner] });
        WorldSource::step(&mut s.sim, std::slice::from_ref(&attack_any));
        assert_eq!(s.sim.weapons.attack_of(s.gunner), Some(s.target), "{profile:?}: unmarked, the target is the pick");
        let mut s = scene(profile, hold(true, None), false);
        let other = s.sim.spawn_def(db.key("fx_other").unwrap(), PlayerId(1), at(0, -350), (Fixed::ZERO, Fixed::ONE)).unwrap();
        s.sim.units.get_mut(other).unwrap().shields.now[0] = n(500);
        s.sim.units.get_mut(s.outsider).unwrap().shields.now[0] = n(1000);
        let c = cast(&s);
        WorldSource::step(&mut s.sim, &[c]);
        WorldSource::step(&mut s.sim, &[attack_any]);
        assert_eq!(s.sim.weapons.attack_of(s.gunner), Some(other), "{profile:?}: the marked target is passed over");
    }
}

#[test]
fn the_marks_survive_a_snapshot() {
    let mut s = scene(Profile::Fo4, hold(true, None), false);
    let c = cast(&s);
    WorldSource::step(&mut s.sim, &[c]);
    WorldSource::step(&mut s.sim, &[]);
    assert!(s.sim.invalid_targets.marked(s.target, PlayerId(0)));
    let db = Arc::clone(s.sim.content.as_ref().unwrap());
    let bytes = s.sim.snapshot();
    let mut back = Sim::from_snapshot(&bytes, Some(db)).unwrap();
    assert_eq!(back.invalid_targets.rows(), s.sim.invalid_targets.rows());
    assert_eq!(back.digest(), s.sim.digest());
    for _ in 0..5 {
        WorldSource::step(&mut s.sim, &[]);
        WorldSource::step(&mut back, &[]);
    }
    assert_eq!(back.digest(), s.sim.digest());
}

#[test]
fn the_marks_are_in_the_digest() {
    let s = scene(Profile::Sta2Classic, hold(true, None), false);
    let mut marked = scene(Profile::Sta2Classic, hold(true, None), false);
    marked.sim.invalid_targets.mark_now(marked.target, PlayerId(0));
    assert_ne!(s.sim.digest(), marked.sim.digest());
    assert_ne!(s.sim.section_digests().differing(&marked.sim.section_digests()), Vec::<&str>::new());
}

#[test]
fn roots_lod_shift_multiplies_a_hit_on_a_target_with_less_shield_than_the_base_damage() {
    let mut s = scene(Profile::Fo4, hold(true, None), false);
    let db = Arc::clone(s.sim.content.as_ref().unwrap());
    let mut w = db.weapon(db.key("fx_gun").unwrap()).unwrap().clone();
    w.damage = n(100);
    let d = n(90);
    let multiply = |sim: &Sim, w: &WeaponDef, id| super::casualty::roots_lod_shift(sim.units.get(id).unwrap(), w, &db, d);
    s.sim.units.get_mut(s.target).unwrap().shields.now[0] = n(99);
    assert_eq!(multiply(&s.sim, &w, s.target), d, "no lodShift, no change");
    w.base.lod_shift = Some(n(3));
    assert_eq!(multiply(&s.sim, &w, s.target), n(270), "shields below the base damage");
    s.sim.units.get_mut(s.target).unwrap().shields.now[0] = n(100);
    assert_eq!(multiply(&s.sim, &w, s.target), d, "shields at the base damage");
}

#[test]
fn an_attack_without_a_target_waits_for_the_mark_on_the_only_enemy_to_go() {
    for profile in ARMADA_TWO {
        // The caster has a regular weapon too; `switchToAttack` (absent: on) follows the cast with
        // an attack without a target.
        let mut h = hold_for(true, None, 60);
        h.base.switch_to_attack = None;
        h.base.need_target = None;
        let mut s = scene_with(profile, h, false, &["fx_hold", "fx_gun"]);
        quiet(&mut s);
        // The target is the caster's only enemy.
        assert!(s.sim.despawn(s.outsider, None));
        let c = cast(&s);
        let (caster, target) = (s.caster, s.target);
        assert_eq!(shots_at(&mut s, caster, target, 30, &[(0, c)]), vec![0], "{profile:?}: the cast only");
        assert!(matches!(s.sim.scripted.job(caster), Some(crate::orders::Job::AttackAny)), "{profile:?}: the order waits");
        assert_eq!(s.sim.weapons.attack_of(caster), None, "{profile:?}");
        let shots = shots_at(&mut s, caster, target, 200, &[]);
        assert!(!shots.is_empty(), "{profile:?}: the caster attacks once the hold and its mark are gone");
        assert_eq!(s.sim.weapons.attack_of(caster), Some(target), "{profile:?}");
    }
}

#[test]
fn a_search_and_destroy_roams_on_past_an_enemy_its_side_holds() {
    for profile in ARMADA_TWO {
        let mut s = scene(profile, hold(true, None), false);
        s.sim.bounds = Some((at(-2000, -2000), at(2000, 2000)));
        // The held target is the only enemy.
        assert!(s.sim.despawn(s.outsider, None));
        let (gunner, target) = (s.gunner, s.target);
        let c = cast(&s);
        WorldSource::step(&mut s.sim, &[c]);
        WorldSource::step(&mut s.sim, &[]);
        let hunt = order(0, Order::SearchAndDestroy { units: vec![gunner] });
        assert!(shots_at(&mut s, gunner, target, 30, &[(0, hunt)]).is_empty(), "{profile:?}: holds fire");
        assert_eq!(s.sim.specials.holding_beam_counts(&s.sim.units).len(), 1, "{profile:?}: the hold lasts");
        assert!(matches!(s.sim.scripted.job(gunner), Some(crate::orders::Job::SearchAndDestroy)), "{profile:?}");
        assert!(s.sim.unit(gunner).unwrap().target.is_some(), "{profile:?}: it roams to a map point");
    }
}

#[test]
fn a_unit_of_no_seat_marks_nothing_and_the_snapshot_loads() {
    let mut s = scene(Profile::Sta2Classic, hold(true, None), false);
    let db = Arc::clone(s.sim.content.as_ref().unwrap());
    let stray = s.sim.spawn_def(db.key("fx_caster").unwrap(), PlayerId(5), at(-300, 0), (Fixed::ZERO, Fixed::ONE)).unwrap();
    let w = db.weapon(db.key("fx_hold").unwrap()).unwrap();
    let target = s.target;
    s.sim.mark_on_commanded_special(&db, w, stray, target);
    assert!(s.sim.invalid_targets.is_empty(), "no cast mark for a side that is no seat");
    s.sim.begin_invalid_marks(&db, &[]);
    s.sim.mark_from_ordnance(&db, w, stray, target);
    let from = s.sim.events.len();
    s.sim.finish_invalid_marks(&db, from);
    assert!(s.sim.invalid_targets.is_empty(), "no ordnance mark for a side that is no seat");
    // A seat's unit marks in the same way.
    s.sim.mark_on_commanded_special(&db, w, s.caster, target);
    assert!(s.sim.invalid_targets.marked(target, PlayerId(0)));
    let back = Sim::from_snapshot(&s.sim.snapshot(), Some(db)).unwrap();
    assert_eq!(back.invalid_targets.rows(), s.sim.invalid_targets.rows());
}

#[test]
fn marks_of_a_team_that_is_no_seat_are_refused() {
    let exists = |_| true;
    let seats = |p: PlayerId| p.0 < 2;
    assert!(super::invalid_target::InvalidTargets::from_rows(vec![(EntityId(1), 0b11)], exists, seats).is_some());
    assert!(super::invalid_target::InvalidTargets::from_rows(vec![(EntityId(1), 0b100)], exists, seats).is_none());
    assert!(super::invalid_target::InvalidTargets::from_rows(vec![(EntityId(1), 0)], exists, seats).is_none());
}

/// The games whose idle craft help an ally whatever their autonomy.
const HELPS_AT_ANY_AUTONOMY: [Profile; 3] = [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4];

/// An idle craft's own pick goes over to another enemy once its side's beam marks it; an ordered attack and the answer
/// to an attacker stay on the enemy they name.
#[test]
fn only_an_own_pick_leaves_an_enemy_that_gets_marked() {
    #[derive(Debug, Clone, Copy, PartialEq)]
    enum By {
        OwnPick,
        Answer,
        Order,
    }
    for profile in ARMADA_TWO {
        for by in [By::OwnPick, By::Answer, By::Order] {
            let mut s = scene(profile, hold(true, None), false);
            quiet(&mut s);
            let (gunner, target) = (s.gunner, s.target);
            let other = s.sim.content.as_ref().unwrap().key("fx_other").unwrap();
            let other = s.sim.spawn_def(other, PlayerId(1), at(0, -350), (Fixed::ZERO, Fixed::ONE)).unwrap();
            match by {
                By::OwnPick => s.sim.attack_own_pick(gunner, crate::watchdog::OwnPick { enemy: target, named: false }),
                By::Answer => s.sim.attack_own_pick(gunner, crate::watchdog::OwnPick { enemy: target, named: true }),
                By::Order => {
                    WorldSource::step(&mut s.sim, &[order(0, Order::Attack { units: vec![gunner], target })]);
                }
            }
            let mut back = Sim::from_snapshot(&s.sim.snapshot(), s.sim.content.clone()).unwrap();
            let c = cast(&s);
            for sim in [&mut s.sim, &mut back] {
                WorldSource::step(sim, std::slice::from_ref(&c));
                for _ in 0..5 {
                    WorldSource::step(sim, &[]);
                }
                assert!(sim.invalid_targets.marked(target, PlayerId(0)), "{profile:?} {by:?}: held");
                let expected = if by == By::OwnPick { other } else { target };
                assert_eq!(sim.weapons.attack_of(gunner), Some(expected), "{profile:?} {by:?}");
            }
        }
    }
}

/// The answer to an attacker is an attack order in the engine: it clears the side's mark on the attacker for a volley.
#[test]
fn an_idle_craft_that_answers_an_attacker_clears_its_sides_mark_on_it() {
    for profile in HELPS_AT_ANY_AUTONOMY {
        let mut s = scene(profile, hold(true, None), false);
        let (gunner, target) = (s.gunner, s.target);
        s.sim.invalid_targets.mark_now(target, PlayerId(0));
        s.sim.invalid_targets.mark_now(target, PlayerId(2));
        let now = s.sim.clock;
        s.sim.engagement.note_hit(gunner, now, target);
        s.sim.assist_idle();
        assert_eq!(s.sim.weapons.attack_of(gunner), Some(target), "{profile:?}: answers");
        assert!(!s.sim.invalid_targets.marked(target, PlayerId(0)), "{profile:?}: cleared for its side");
        assert!(s.sim.invalid_targets.marked(target, PlayerId(2)), "{profile:?}: and for no other");
    }
}

/// A held beam names its owner as the attacker on every update, so an idle ally of the held craft comes to help.
#[test]
fn an_idle_ally_answers_the_beam_that_holds_a_craft() {
    for profile in HELPS_AT_ANY_AUTONOMY {
        let mut s = scene(profile, hold(false, None), false);
        quiet(&mut s);
        let (caster, target) = (s.caster, s.target);
        // In sight of the held craft, with no enemy in its own weapons' reach.
        let key = s.sim.content.as_ref().unwrap().key("fx_gunner").unwrap();
        let helper = s.sim.spawn_def(key, PlayerId(1), at(-600, 300), (Fixed::ZERO, Fixed::ONE)).unwrap();
        WorldSource::step(&mut s.sim, &[]);
        assert_eq!(s.sim.weapons.attack_of(helper), None, "{profile:?}: nothing to answer yet");
        let c = cast(&s);
        WorldSource::step(&mut s.sim, &[c]);
        for _ in 0..60 {
            WorldSource::step(&mut s.sim, &[]);
        }
        assert_eq!(s.sim.engagement.hit_of(target).map(|(_, by)| by), Some(caster), "{profile:?}: still noted long after the cast");
        assert_eq!(s.sim.weapons.attack_of(helper), Some(caster), "{profile:?}: helps");
    }
}

/// Under the Fleet Operations hooks a class with `invalidAsTarget` is marked for every side again and again: an ordered
/// attack fires on the tick of the order only. Roots clears no marks of a craft under enemy fire, so an attack ordered
/// again while the first volley is fresh goes on.
#[test]
fn an_ordered_attack_on_a_class_that_is_no_valid_target_fires_once() {
    for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let mut s = scene_of(db_with(profile, hold(false, None), &["fx_hold"], |u| u.invalid_as_target = true), false);
        let (gunner, target) = (s.gunner, s.target);
        let attack = order(0, Order::Attack { units: vec![gunner], target });
        let shots = shots_at(&mut s, gunner, target, 200, &[(100, attack.clone())]);
        assert_eq!(shots, [100], "{profile:?}: the first order");
        for seat in 0..3 {
            assert!(s.sim.invalid_targets.marked(target, PlayerId(seat)), "{profile:?}: marked for seat {seat}");
        }
        let shots = shots_at(&mut s, gunner, target, 90, &[(0, attack.clone()), (20, attack)]);
        if profile == Profile::Fo4 {
            assert!(shots.len() > 3 && shots.last() > Some(&70), "{profile:?}: goes on under fire: {shots:?}");
        } else {
            assert_eq!(shots, [0, 20], "{profile:?}: a volley for each order");
        }
    }
}
