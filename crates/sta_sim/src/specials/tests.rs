use super::*;
use crate::command::{Command, CommandKind, Order};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::view::WorldView;
use crate::{Sim, WorldSource};
use sta_core::{TeamId, Vec3};
use std::sync::Arc;

#[path = "energy_edits.rs"]
mod energy_edits;
#[path = "immediate_cloak_tests.rs"]
mod immediate_cloak_tests;
#[path = "cloak_sweep_tests.rs"]
mod cloak_sweep_tests;
#[path = "cloak_research_tests.rs"]
mod cloak_research_tests;

fn v(x: i32, z: i32) -> Vec3 {
    Vec3 {
        x: Fixed::from_int(x),
        y: Fixed::ZERO,
        z: Fixed::from_int(z),
    }
}

const AHEAD: (Fixed, Fixed) = (Fixed::ONE, Fixed::ZERO);

/// Seats 1 and 3 are allies (team 1), seat 2 the enemy (team 2).
fn world() -> (Sim, Arc<ContentDb>) {
    world_with(Arc::new(fixture::db()))
}

/// The fixture content under `profile`.
fn content_in(profile: sta_content::Profile) -> Arc<ContentDb> {
    let fake = sta_content::fake::db();
    let (units, weapons) = fixture::defs();
    let (stock_units, stock_weapons) = fixture::stock_defs();
    let mut b = sta_content::ContentDb::builder().profile(profile).features(fake.features().clone());
    for w in fake.weapons().cloned().chain(weapons).chain(stock_weapons) {
        b = b.weapon(w);
    }
    for u in fake.units().cloned().chain(units).chain(stock_units) {
        b = b.unit(u);
    }
    Arc::new(b.build().unwrap())
}

fn world_with(db: Arc<ContentDb>) -> (Sim, Arc<ContentDb>) {
    let seat = |id: u8, team: u8| PlayerSetup {
        id: PlayerId(id),
        team: TeamId(team),
        race: "fx".into(),
        control: Control::Idle,
    };
    let setup = GameSetup {
        seed: 3,
        map: Arc::new(sta_content::MapDef::empty()),
        content: Arc::clone(&db),
        players: vec![seat(1, 1), seat(2, 2), seat(3, 1)],
        options: GameOptions::default(),
    };
    (Sim::from_setup(&setup), db)
}

/// A cloaker of `odf` for seat 1 at the origin facing +x, an enemy frigate
/// of seat 2 `gap` ahead and an ally frigate of seat 3 behind. Beams reach 600.
fn scene(odf: &str, gap: i32) -> (Sim, EntityId, EntityId, EntityId) {
    scene_with(world(), odf, gap)
}

/// [`scene`] on the fixture content under `profile`.
fn scene_in(profile: sta_content::Profile, odf: &str, gap: i32) -> (Sim, EntityId, EntityId, EntityId) {
    scene_with(world_with(content_in(profile)), odf, gap)
}

fn scene_with((mut sim, db): (Sim, Arc<ContentDb>), odf: &str, gap: i32) -> (Sim, EntityId, EntityId, EntityId) {
    let k = |n: &str| db.key(n).unwrap();
    let c = sim.spawn_def(k(odf), PlayerId(1), v(0, 0), AHEAD).unwrap();
    let e = sim
        .spawn_def(
            k("fx_frigate"),
            PlayerId(2),
            v(gap, 0),
            (-Fixed::ONE, Fixed::ZERO),
        )
        .unwrap();
    let a = sim
        .spawn_def(k("fx_frigate"), PlayerId(3), v(-100, 0), AHEAD)
        .unwrap();
    (sim, c, e, a)
}

fn cloak(player: u8, id: EntityId, on: bool) -> Command {
    Command {
        player: PlayerId(player),
        seq: 0,
        kind: CommandKind::Order(Order::Cloak {
            units: vec![id],
            on,
        }),
    }
}

fn special(player: u8, id: EntityId, slot: u8) -> Command {
    Command {
        player: PlayerId(player),
        seq: 0,
        kind: CommandKind::Order(Order::Special {
            units: vec![id],
            slot,
            target: crate::command::Target::None,
        }),
    }
}

fn sees(view: &WorldView, player: u8, id: EntityId) -> bool {
    view.visibility
        .iter()
        .find(|x| x.0 == PlayerId(player))
        .is_some_and(|x| x.1.contains(&id))
}

/// Step `n` ticks (the first with `cmds`); every `(step number from 1, event)`.
fn run(sim: &mut Sim, cmds: &[Command], n: u64) -> Vec<(u64, SimEvent)> {
    let mut out = Vec::new();
    for i in 1..=n {
        let o = sim.step(if i == 1 { cmds } else { &[] });
        out.extend(o.events.into_iter().map(|e| (i, e)));
    }
    out
}

fn cloak_events(ev: &[(u64, SimEvent)]) -> Vec<(u64, bool)> {
    ev.iter()
        .filter_map(|(t, e)| match e {
            SimEvent::CloakChanged { on, .. } => Some((*t, *on)),
            _ => None,
        })
        .collect()
}

fn fired_at(ev: &[(u64, SimEvent)], id: EntityId) -> Vec<u64> {
    ev.iter()
        .filter_map(|(t, e)| match e {
            SimEvent::Fired {
                target: crate::event::Target::Entity(t2),
                ..
            } if *t2 == id => Some(*t),
            _ => None,
        })
        .collect()
}

fn fired_by(ev: &[(u64, SimEvent)], id: EntityId) -> Vec<u64> {
    ev.iter()
        .filter_map(|(t, e)| match e {
            SimEvent::Fired { shooter, .. } if *shooter == id => Some(*t),
            _ => None,
        })
        .collect()
}

#[test]
fn engage_takes_the_timer_then_hides_from_enemies_only() {
    let (mut sim, c, _, _) = scene("fx_cloaker", 900);
    let ev = run(&mut sim, &[cloak(1, c, true)], 29);
    assert!(cloak_events(&ev).is_empty());
    assert_eq!(sim.specials.cloak_state(c), Some(CloakState::Engaging(1)));
    assert!(sees(&sim.view(), 2, c), "still visible while engaging");
    let ev = run(&mut sim, &[], 1);
    assert_eq!(cloak_events(&ev), [(1, true)]);
    let view = sim.view();
    assert!(
        view.units
            .iter()
            .find(|u| u.id == c)
            .unwrap()
            .flags
            .contains(UnitFlags::CLOAKED)
    );
    assert!(!sees(&view, 2, c), "the enemy does not see it");
    assert!(sees(&view, 1, c) && sees(&view, 3, c), "owner and ally do");
}

#[test]
fn energy_is_paid_once_and_drains_only_while_fully_cloaked() {
    for profile in sta_content::Profile::ALL {
        let (mut sim, c, _, _) = scene_in(profile, "fx_cloaker", 2000);
        run(&mut sim, &[], 1);
        assert_eq!(sim.specials.energy_of(c), Some(Fixed::from_int(600)));
        // Paid 50 at the order; no drain and no refill while engaging (30 ticks).
        run(&mut sim, &[cloak(1, c, true)], 30);
        assert_eq!(sim.specials.cloak_state(c), Some(CloakState::Cloaked), "{profile:?}");
        assert_eq!(sim.specials.energy_of(c), Some(Fixed::from_int(550)), "{profile:?}");
        // Then 0.5 a tick while cloaked, with no refill.
        run(&mut sim, &[], 100);
        let got = sim.specials.energy_of(c).unwrap().to_f32();
        assert!((got - 500.0).abs() < 0.05, "{profile:?}: {got}");
    }
}

#[test]
fn a_phase_cloak_drains_only_while_fully_cloaked_and_a_plain_one_never() {
    for profile in sta_content::Profile::ALL {
        for (odf, cloaked_loss) in [("fx_cloaker_phase", 100.0), ("fx_cloaker_plain", 0.0)] {
            let (mut sim, c, _, _) = scene_in(profile, odf, 2000);
            run(&mut sim, &[cloak(1, c, true)], 30);
            assert_eq!(sim.specials.cloak_state(c), Some(CloakState::Cloaked), "{profile:?} {odf}");
            assert_eq!(sim.specials.energy_of(c), Some(Fixed::from_int(550)), "{profile:?} {odf}: engaging drains nothing");
            run(&mut sim, &[], 200);
            let got = sim.specials.energy_of(c).unwrap().to_f32();
            assert!((got - (550.0 - cloaked_loss)).abs() < 0.05, "{profile:?} {odf}: {got}");
        }
    }
}

#[test]
fn special_energy_does_not_refill_in_any_cloak_state() {
    for profile in sta_content::Profile::ALL {
        let (mut sim, c, _, _) = scene_in(profile, "fx_cloaker_plain", 2000);
        run(&mut sim, &[cloak(1, c, true)], 40);
        run(&mut sim, &[cloak(1, c, false)], 29);
        assert!(matches!(sim.specials.cloak_state(c), Some(CloakState::Disengaging(_))), "{profile:?}");
        assert_eq!(sim.specials.energy_of(c), Some(Fixed::from_int(550)), "{profile:?}");
        // Refills again once the disengage ends (6/s = 0.2 a tick).
        run(&mut sim, &[], 11);
        assert!(sim.specials.cloak_state(c).is_none(), "{profile:?}");
        assert!(sim.specials.energy_of(c).unwrap() > Fixed::from_int(550), "{profile:?}");
    }
}

#[test]
fn cloaked_units_do_not_fire_and_are_not_targeted() {
    // Enemy 400 ahead: both are in each other's beam range and arc.
    let (mut sim, c, e, _) = scene("fx_cloaker", 400);
    let open = run(&mut sim, &[], 1);
    assert_eq!(fired_by(&open, c), [1]);
    assert_eq!(fired_by(&open, e), [1]);
    let (mut sim, c, _, _) = scene("fx_cloaker", 400);
    let ev = run(&mut sim, &[cloak(1, c, true)], 120);
    assert!(
        fired_by(&ev, c).is_empty(),
        "weapons are off from the order on"
    );
    let early = fired_at(&ev, c);
    assert!(
        !early.is_empty() && early.iter().all(|t| *t <= 30),
        "the enemy shoots it until the cloak is up: {early:?}"
    );
    assert!(
        !fired_by(&ev, e).is_empty(),
        "the enemy still shoots the visible ally"
    );
    assert!(sim.unit(c).unwrap().flags.contains(UnitFlags::WEAPONS_OFF));
}

#[test]
fn disengage_shows_the_unit_and_returns_weapons_after_the_timer() {
    let (mut sim, c, e, _) = scene("fx_cloaker", 400);
    run(&mut sim, &[cloak(1, c, true)], 60);
    assert!(!sees(&sim.view(), 2, c));
    let ev = run(&mut sim, &[cloak(1, c, false)], 1);
    assert_eq!(cloak_events(&ev), [(1, false)], "visible at once");
    assert!(sees(&sim.view(), 2, c));
    assert!(
        sim.unit(c).unwrap().flags.contains(UnitFlags::WEAPONS_OFF),
        "weapons still off"
    );
    let ev = run(&mut sim, &[], 40);
    assert!(sim.specials.cloak_state(c).is_none());
    assert!(!sim.unit(c).unwrap().flags.contains(UnitFlags::WEAPONS_OFF));
    assert!(sim.specials.muted.is_empty());
    let shots = fired_by(&ev, c);
    assert!(
        !shots.is_empty() && shots[0] >= 29,
        "fires again once the timer ends: {shots:?}"
    );
    let _ = e;
}

#[test]
fn bench_weapons_off_survives_a_cloak_cycle() {
    let (mut sim, c, _, _) = scene("fx_cloaker", 2000);
    sim.units.get_mut(c).unwrap().flags = sim.unit(c).unwrap().flags | UnitFlags::WEAPONS_OFF;
    run(&mut sim, &[cloak(1, c, true)], 40);
    run(&mut sim, &[cloak(1, c, false)], 40);
    assert!(sim.unit(c).unwrap().flags.contains(UnitFlags::WEAPONS_OFF));
}

#[test]
fn a_decloak_order_while_engaging_is_ignored_in_armada_and_runs_a_full_disengage_in_fleet_ops() {
    use sta_content::Profile;
    for profile in Profile::ALL {
        let fleet_ops = matches!(profile, Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4);
        let (mut sim, c, _, _) = scene_in(profile, "fx_cloaker_plain", 2000);
        let mut ev = run(&mut sim, &[cloak(1, c, true)], 10);
        let out = sim.step(&[cloak(1, c, false)]);
        let rejected = out.events.iter().any(|e| matches!(e, SimEvent::Rejected { .. }));
        assert_eq!(rejected, !fleet_ops, "{profile:?}");
        if fleet_ops {
            // Never shown cloaked; the full disengage time runs (30 ticks, this one included).
            assert_eq!(sim.specials.cloak_state(c), Some(CloakState::Disengaging(29)), "{profile:?}");
            ev.extend(run(&mut sim, &[], 29));
            assert!(sim.specials.cloak_state(c).is_none(), "{profile:?}");
            assert!(!sim.unit(c).unwrap().flags.contains(UnitFlags::WEAPONS_OFF), "{profile:?}");
        } else {
            ev.extend(run(&mut sim, &[], 19));
            assert_eq!(sim.specials.cloak_state(c), Some(CloakState::Cloaked), "{profile:?}: the engage goes on");
        }
        assert!(!cloak_events(&ev).contains(&(1, false)), "{profile:?}");
    }
}

#[test]
fn the_cloak_button_is_ignored_while_a_stock_device_engages_or_disengages() {
    for profile in sta_content::Profile::ALL {
        let (mut sim, c, _, _) = scene_in(profile, "fx_cloaker_plain", 2000);
        run(&mut sim, &[special(1, c, 0)], 10);
        let out = sim.step(&[special(1, c, 0)]);
        assert!(out.events.iter().any(|e| matches!(e, SimEvent::Rejected { .. })), "{profile:?}");
        assert!(matches!(sim.specials.cloak_state(c), Some(CloakState::Engaging(_))), "{profile:?}");
        run(&mut sim, &[], 30);
        run(&mut sim, &[special(1, c, 0)], 5);
        let out = sim.step(&[special(1, c, 0)]);
        assert!(out.events.iter().any(|e| matches!(e, SimEvent::Rejected { .. })), "{profile:?}: no re-cloak while disengaging");
        assert!(matches!(sim.specials.cloak_state(c), Some(CloakState::Disengaging(_))), "{profile:?}");
    }
}

#[test]
fn running_out_of_energy_decloaks() {
    let (mut sim, c, _, _) = scene("fx_cloaker_frail", 2000);
    // 100 - 10 = 90 left, 1 a tick once cloaked: cloaked at step 30, drained to zero at step 120
    // (a pool of exactly one tick's drain still pays it), short at 121, which asks for the
    // decloak, and the disengage starts at 122.
    let ev = run(&mut sim, &[cloak(1, c, true)], 150);
    assert_eq!(cloak_events(&ev), [(30, true), (122, false)]);
    assert_eq!(sim.specials.energy_of(c), Some(Fixed::ZERO));
    // Dry, no regeneration: the next order is refused.
    let out = sim.step(&[cloak(1, c, true)]);
    assert!(
        out.events
            .iter()
            .any(|e| matches!(e, SimEvent::Rejected { .. }))
    );
}

#[test]
fn the_cloak_button_is_ignored_while_a_fleet_ops_cloak_engages() {
    for profile in sta_content::Profile::ALL {
        let (mut sim, c, _, _) = scene_in(profile, "fx_cloaker", 2000);
        run(&mut sim, &[special(1, c, 0)], 10);
        let out = sim.step(&[special(1, c, 0)]);
        assert!(out.events.iter().any(|e| matches!(e, SimEvent::Rejected { .. })), "{profile:?}");
        assert!(matches!(sim.specials.cloak_state(c), Some(CloakState::Engaging(_))), "{profile:?}");
        let ev = run(&mut sim, &[], 30);
        assert_eq!(sim.specials.cloak_state(c), Some(CloakState::Cloaked), "{profile:?}: the engage goes on");
        assert!(!cloak_events(&ev).contains(&(1, false)), "{profile:?}");
    }
}

#[test]
fn a_hit_decloaks_only_when_the_data_says_so() {
    let hit = |target| SimEvent::Hit {
        target,
        by: EntityId(99),
        weapon: sta_core::ContentKey(0),
        facing: 0,
        shield: Fixed::ZERO,
        hull: Fixed::ONE,
        at: v(0, 0),
    };
    for (odf, decloaks) in [("fx_cloaker_loud", true), ("fx_cloaker", false)] {
        let (mut sim, c, _, _) = scene(odf, 3000);
        run(&mut sim, &[cloak(1, c, true)], 40);
        assert_eq!(sim.specials.cloak_state(c), Some(CloakState::Cloaked));
        let db = sim.content().unwrap().clone();
        let mut events = vec![hit(c)];
        sim.specials.react(&mut sim.units, &db, &mut events, 0);
        assert_eq!(
            sim.unit(c).unwrap().flags.contains(UnitFlags::CLOAKED),
            !decloaks,
            "{odf}"
        );
        assert_eq!(
            events.contains(&SimEvent::CloakChanged { id: c, on: false }),
            decloaks,
            "{odf}"
        );
    }
}

#[test]
fn firing_from_a_cloak_never_decloaks() {
    for profile in sta_content::Profile::ALL {
        // Enemy out of the cloaker's reach at first; the loud cloaker (weapons left on) is
        // cloaked, then the enemy closes in and the cloaker fires on its own.
        let (mut sim, c, e, _) = scene_in(profile, "fx_cloaker_loud", 3000);
        run(&mut sim, &[cloak(1, c, true)], 2);
        assert_eq!(sim.specials.cloak_state(c), Some(CloakState::Cloaked), "{profile:?}");
        sim.units.get_mut(e).unwrap().pos = v(300, 0);
        let ev = run(&mut sim, &[], 2);
        // Armada I's fire gate holds regular weapons from a full cloak (combat, not this module).
        let fires = profile != sta_content::Profile::Sta1Classic;
        assert_eq!(!fired_by(&ev, c).is_empty(), fires, "{profile:?}: {ev:?}");
        assert!(cloak_events(&ev).is_empty(), "{profile:?}: {ev:?}");
        assert!(sim.unit(c).unwrap().flags.contains(UnitFlags::CLOAKED), "{profile:?}");
        assert!(!sees(&sim.view(), 2, c), "{profile:?}");
    }
}

#[test]
fn only_the_owner_orders_and_only_cloak_capable_units() {
    let (mut sim, c, e, _) = scene("fx_cloaker", 2000);
    let out = sim.step(&[cloak(2, c, true), cloak(2, e, true), cloak(1, c, false)]);
    let rejected = out
        .events
        .iter()
        .filter(|e| matches!(e, SimEvent::Rejected { .. }))
        .count();
    assert_eq!(rejected, 3, "foreign, no cloak, nothing to disengage");
    assert!(sim.specials.cloak_state(c).is_none());
}

#[test]
fn special_slot_zero_toggles_the_cloak() {
    let (mut sim, c, _, _) = scene("fx_cloaker", 2000);
    let ev = run(&mut sim, &[special(1, c, 0)], 30);
    assert_eq!(cloak_events(&ev), [(30, true)]);
    let ev = run(&mut sim, &[special(1, c, 0)], 1);
    assert_eq!(cloak_events(&ev), [(1, false)]);
    let out = sim.step(&[special(1, c, 1)]);
    assert!(
        out.events
            .iter()
            .any(|e| matches!(e, SimEvent::Rejected { .. })),
        "no second special"
    );
}

#[test]
fn destroyed_units_leave_no_rows() {
    let (mut sim, c, _, _) = scene("fx_cloaker", 2000);
    run(&mut sim, &[cloak(1, c, true)], 5);
    sim.despawn(c, None);
    run(&mut sim, &[], 1);
    assert!(sim.specials.is_empty());
}

#[test]
fn sims_without_specials_keep_their_digest() {
    let mut a = Sim::new(1);
    let mut b = Sim::new(1);
    a.step(&[]);
    b.step(&[]);
    assert!(a.specials.is_empty());
    assert_eq!(a.digest(), b.digest());
    let (mut sim, c, _, _) = scene("fx_cloaker", 2000);
    let before = sim.digest();
    run(&mut sim, &[cloak(1, c, true)], 1);
    assert_ne!(before, sim.digest());
}

#[test]
fn mid_cloak_snapshot_continues_identically() {
    let (mut live, _) = {
        let (sim, c, _, _) = scene("fx_cloaker", 400);
        (sim, c)
    };
    let c = EntityId(1);
    run(&mut live, &[cloak(1, c, true)], 15);
    assert_eq!(live.specials.cloak_state(c), Some(CloakState::Engaging(15)));
    let db = live.content().unwrap().clone();
    let mut loaded = Sim::from_snapshot(&live.snapshot(), Some(Arc::clone(&db))).unwrap();
    assert_eq!(loaded.digest(), live.digest());
    assert_eq!(loaded.specials.to_rec(), live.specials.to_rec());
    let mut saw_cloak = false;
    for tick in 0..120 {
        // Disengage part way through so both halves of the state are walked.
        let cmds = if tick == 60 {
            vec![cloak(1, c, false)]
        } else {
            vec![]
        };
        let a = live.step(&cmds);
        let b = loaded.step(&cmds);
        assert_eq!(a.view.digest, b.view.digest, "tick {tick}");
        assert_eq!(a.events, b.events, "tick {tick}");
        saw_cloak |= a
            .events
            .iter()
            .any(|e| matches!(e, SimEvent::CloakChanged { .. }));
    }
    assert!(saw_cloak);
    assert_eq!(loaded.snapshot(), live.snapshot());
    // And at the cloaked stage, with the state read back.
    let (mut live, _, _, _) = scene("fx_cloaker", 400);
    run(&mut live, &[cloak(1, c, true)], 50);
    assert_eq!(live.specials.cloak_state(c), Some(CloakState::Cloaked));
    let loaded = Sim::from_snapshot(&live.snapshot(), Some(db)).unwrap();
    assert_eq!(loaded.specials.cloak_state(c), Some(CloakState::Cloaked));
    assert_eq!(loaded.specials.energy_of(c), live.specials.energy_of(c));
    assert!(loaded.unit(c).unwrap().flags.contains(UnitFlags::CLOAKED));
}

/// SIM-73 `weapon_cloak_fire`: the loud cloaker's scene on content with that
/// switch, its beam's `cloakEnable` as given. Returns the cloaker's shots
/// once it is cloaked and an enemy is within reach.
fn shots_from_cloak(switch: bool, cloak_enable: Option<bool>) -> usize {
    let fake = sta_content::fake::db();
    let (units, weapons) = fixture::defs();
    let mut features = fake.features().clone();
    features.weapon_cloak_fire = switch;
    let mut b = sta_content::ContentDb::builder().profile(fake.profile()).features(features);
    for mut w in fake.weapons().cloned().chain(weapons) {
        w.base.cloak_enable = cloak_enable;
        b = b.weapon(w);
    }
    for u in fake.units().cloned().chain(units) {
        b = b.unit(u);
    }
    let db = Arc::new(b.build().unwrap());
    let seat = |id: u8, team: u8| PlayerSetup { id: PlayerId(id), team: TeamId(team), race: "fx".into(), control: Control::Idle };
    let setup = GameSetup {
        seed: 3,
        map: Arc::new(sta_content::MapDef::empty()),
        content: Arc::clone(&db),
        players: vec![seat(1, 1), seat(2, 2)],
        options: GameOptions::default(),
    };
    let mut sim = Sim::from_setup(&setup);
    let c = sim.spawn_def(db.key("fx_cloaker_loud").unwrap(), PlayerId(1), v(0, 0), AHEAD).unwrap();
    let e = sim.spawn_def(db.key("fx_frigate").unwrap(), PlayerId(2), v(3000, 0), (-Fixed::ONE, Fixed::ZERO)).unwrap();
    run(&mut sim, &[cloak(1, c, true)], 2);
    assert_eq!(sim.specials.cloak_state(c), Some(CloakState::Cloaked));
    sim.units.get_mut(e).unwrap().pos = v(300, 0);
    fired_by(&run(&mut sim, &[], 2), c).len()
}

#[test]
fn with_the_cloak_fire_switch_only_cloak_enabled_weapons_fire_from_a_cloak() {
    assert!(shots_from_cloak(false, None) > 0, "switch off: `disableWeapons = 0` alone decides");
    assert!(shots_from_cloak(false, Some(false)) > 0, "switch off: the key is not read");
    assert_eq!(shots_from_cloak(true, None), 0, "switch on: no `cloakEnable`, no shot");
    assert_eq!(shots_from_cloak(true, Some(false)), 0);
    assert!(shots_from_cloak(true, Some(true)) > 0, "`cloakEnable = 1` fires from the cloak");
}

#[path = "cloak_presentation_tests.rs"]
mod cloak_presentation_tests;

#[path = "roots_cloak_tests.rs"]
mod roots_cloak_tests;

const FLEET_PROFILES: [sta_content::Profile; 3] = [sta_content::Profile::Fo3, sta_content::Profile::FleetOps4, sta_content::Profile::Fo4];

fn rejected(ev: &[(u64, SimEvent)]) -> bool {
    ev.iter().any(|(_, e)| matches!(e, SimEvent::Rejected { .. }))
}

#[test]
fn a_fleet_operations_cloak_short_of_energy_stays_pending_and_engages_when_it_can_pay() {
    for profile in FLEET_PROFILES {
        // 40 energy against a cost of 50, 10 a second.
        let (mut sim, c, _, _) = scene_in(profile, "fx_cloaker_poor", 2000);
        let db = sim.content().unwrap().clone();
        sim.specials.set_energy(&sim.units, &db, c, Fixed::from_int(40));
        let ev = run(&mut sim, &[cloak(1, c, true)], 20);
        assert!(!rejected(&ev), "{profile:?}: the request is kept, not refused");
        assert_eq!(sim.specials.cloak_state(c), None, "{profile:?}: nothing to pay with yet");
        assert!(sim.specials.energy_of(c).unwrap() < Fixed::from_int(50), "{profile:?}");
        let ev = run(&mut sim, &[], 20);
        assert!(!rejected(&ev), "{profile:?}");
        assert!(matches!(sim.specials.cloak_state(c), Some(CloakState::Engaging(_))), "{profile:?}: engaged once the pool held the cost");
        assert!(sim.specials.energy_of(c).unwrap() < Fixed::from_int(5), "{profile:?}: the cost was paid");
        run(&mut sim, &[], 40);
        assert_eq!(sim.specials.cloak_state(c), Some(CloakState::Cloaked), "{profile:?}");
    }
}

#[test]
fn a_stock_cloak_short_of_energy_still_refuses_the_request() {
    for profile in sta_content::Profile::ALL {
        let (mut sim, c, _, _) = scene_in(profile, "fx_cloaker_frail", 2000);
        run(&mut sim, &[cloak(1, c, true)], 30);
        run(&mut sim, &[cloak(1, c, false)], 1);
        run(&mut sim, &[], 40);
        // Frail: 100 energy, cost 10, no regeneration, drains dry; the next request is refused.
        let (mut sim, c, _, _) = scene_in(profile, "fx_cloaker_plain", 2000);
        sim.specials.set_energy(&sim.units, &sim.content().unwrap().clone(), c, Fixed::from_int(10));
        let ev = run(&mut sim, &[cloak(1, c, true)], 1);
        assert!(rejected(&ev), "{profile:?}: stock devices drop a request they cannot pay");
        assert_eq!(sim.specials.cloak_state(c), None, "{profile:?}");
    }
}

#[test]
fn a_fleet_operations_cloak_waits_its_shot_delay_after_a_decloak() {
    for profile in FLEET_PROFILES {
        let (mut sim, c, _, _) = scene_in(profile, "fx_cloaker_cool", 2000);
        run(&mut sim, &[cloak(1, c, true)], 40);
        assert_eq!(sim.specials.cloak_state(c), Some(CloakState::Cloaked), "{profile:?}");
        run(&mut sim, &[cloak(1, c, false)], 40);
        assert_eq!(sim.specials.cloak_state(c), None, "{profile:?}: fully visible again");
        let paid = sim.specials.energy_of(c).unwrap();
        // 5 s of delay from the decloak order (150 ticks); 40 are gone.
        let ev = run(&mut sim, &[cloak(1, c, true)], 1);
        assert!(rejected(&ev), "{profile:?}: the request is dropped while the timer runs");
        assert_eq!(sim.specials.cloak_state(c), None, "{profile:?}");
        run(&mut sim, &[], 70);
        let ev = run(&mut sim, &[cloak(1, c, true)], 1);
        assert!(rejected(&ev), "{profile:?}: still running");
        assert!(sim.specials.energy_of(c).unwrap() >= paid, "{profile:?}: nothing was paid for the dropped requests");
        run(&mut sim, &[], 50);
        let ev = run(&mut sim, &[cloak(1, c, true)], 1);
        assert!(!rejected(&ev), "{profile:?}: the timer has run out");
        assert!(matches!(sim.specials.cloak_state(c), Some(CloakState::Engaging(_))), "{profile:?}");
    }
}

#[test]
fn a_request_pending_when_the_shot_delay_starts_is_dropped() {
    for profile in FLEET_PROFILES {
        let (mut sim, c, _, _) = scene_in(profile, "fx_cloaker_cool", 2000);
        run(&mut sim, &[cloak(1, c, true)], 40);
        run(&mut sim, &[cloak(1, c, false)], 40);
        sim.specials.set_energy(&sim.units, &sim.content().unwrap().clone(), c, Fixed::ZERO);
        // Nothing pending is created while the timer runs; and later, with energy, nothing engages alone.
        let ev = run(&mut sim, &[cloak(1, c, true)], 1);
        assert!(rejected(&ev), "{profile:?}");
        sim.specials.set_energy(&sim.units, &sim.content().unwrap().clone(), c, Fixed::from_int(600));
        run(&mut sim, &[], 200);
        assert_eq!(sim.specials.cloak_state(c), None, "{profile:?}");
    }
}

#[test]
fn a_fleet_operations_cloak_drains_only_while_fully_cloaked_and_by_default_not_at_all() {
    for profile in FLEET_PROFILES {
        let (mut sim, c, _, _) = scene_in(profile, "fx_cloaker_cool", 2000);
        run(&mut sim, &[cloak(1, c, true)], 40);
        let before = sim.specials.energy_of(c).unwrap();
        run(&mut sim, &[], 100);
        assert_eq!(sim.specials.energy_of(c), Some(before), "{profile:?}: no `energyDrainRate`, no drain");
        let (mut sim, c, _, _) = scene_in(profile, "fx_cloaker_cool_drain", 2000);
        run(&mut sim, &[cloak(1, c, true)], 29);
        assert_eq!(sim.specials.energy_of(c), Some(Fixed::from_int(550)), "{profile:?}: engaging costs the cloak, not the drain");
        run(&mut sim, &[], 101);
        let got = sim.specials.energy_of(c).unwrap().to_f32();
        assert!((got - 500.0).abs() < 0.5, "{profile:?}: {got}");
    }
}

#[test]
fn with_disable_weapons_off_a_fleet_operations_cloak_fires_everything_without_decloaking() {
    for profile in FLEET_PROFILES {
        for (odf, fires) in [("fx_cloaker_cool_open", true), ("fx_cloaker_cool", false)] {
            let (mut sim, c, e, _) = scene_in(profile, odf, 3000);
            run(&mut sim, &[cloak(1, c, true)], 40);
            assert_eq!(sim.specials.cloak_state(c), Some(CloakState::Cloaked), "{profile:?}");
            sim.units.get_mut(e).unwrap().pos = v(300, 0);
            let ev = run(&mut sim, &[], 3);
            assert_eq!(!fired_by(&ev, c).is_empty(), fires, "{profile:?} {odf}: {ev:?}");
            assert!(cloak_events(&ev).is_empty(), "{profile:?} {odf}: firing does not decloak");
            assert_eq!(sim.specials.cloak_state(c), Some(CloakState::Cloaked), "{profile:?} {odf}");
        }
    }
}

#[test]
fn a_pending_request_and_the_shot_delay_survive_a_snapshot() {
    for profile in FLEET_PROFILES {
        let (mut live, c, _, _) = scene_in(profile, "fx_cloaker_poor", 2000);
        let db = live.content().unwrap().clone();
        live.specials.set_energy(&live.units, &db, c, Fixed::from_int(40));
        run(&mut live, &[cloak(1, c, true)], 10);
        assert_eq!(live.specials.to_rec().pending, [c], "{profile:?}: waiting for energy");
        let mut loaded = Sim::from_snapshot(&live.snapshot(), Some(Arc::clone(&db))).unwrap();
        assert_eq!(loaded.digest(), live.digest(), "{profile:?}");
        assert_eq!(loaded.specials.to_rec(), live.specials.to_rec(), "{profile:?}");
        for tick in 0..120 {
            let cmds = if tick == 70 { vec![cloak(1, c, false)] } else { vec![] };
            let (a, b) = (live.step(&cmds), loaded.step(&cmds));
            assert_eq!(a.view.digest, b.view.digest, "{profile:?} tick {tick}");
        }
        assert_eq!(loaded.snapshot(), live.snapshot(), "{profile:?}");
        assert!(live.specials.to_rec().recloak.len() == 1 && live.specials.to_rec().pending.is_empty(), "{profile:?}: the timer runs, nothing waits");
    }
}

#[test]
fn a_red_crew_stretches_the_recloak_wait_only_under_the_crew_delay_switch() {
    // The engine's shot-timer reset scales `shotDelay` by the crew factor; the hook decloak uses it.
    let wait = |switch: bool, crew_fraction: i32| {
        let fake = sta_content::fake::db();
        let (units, weapons) = fixture::stock_defs();
        let mut features = fake.features().clone();
        features.crew_weapon_delay = switch;
        let mut b = ContentDb::builder().profile(sta_content::Profile::FleetOps4).features(features);
        for w in fake.weapons().cloned().chain(weapons) {
            b = b.weapon(w);
        }
        for u in fake.units().cloned().chain(units) {
            b = b.unit(u);
        }
        let (mut sim, c, _, _) = scene_with(world_with(Arc::new(b.build().unwrap())), "fx_cloaker_cool", 2000);
        let u = sim.units.get_mut(c).unwrap();
        let max = u.crew.map_or(Fixed::from_int(100), |c| c[1]).max(Fixed::ONE);
        u.crew = Some([max * Fixed::from_int(crew_fraction) / Fixed::from_int(100), max]);
        run(&mut sim, &[cloak(1, c, true)], 40);
        run(&mut sim, &[cloak(1, c, false)], 1);
        sim.specials.to_rec().recloak.first().map(|r| r.1)
    };
    // 5 s of `shotDelay`; the timer has run one tick since the decloak.
    let plain = wait(true, 100).expect("a timer runs");
    assert_eq!(wait(false, 10), Some(plain), "switch off: crew does not matter");
    let red = wait(true, 10).expect("a timer runs");
    assert!(red > plain * 8, "red crew: {red} ticks against {plain}");
}

#[test]
fn a_snapshot_of_the_format_before_the_fleet_cloak_rows_loads_with_none() {
    let (mut live, c, _, _) = scene_in(sta_content::Profile::Sta2Classic, "fx_cloaker_plain", 2000);
    run(&mut live, &[cloak(1, c, true)], 40);
    let mut bytes = live.snapshot();
    bytes.truncate(bytes.len() - crate::fingerprint::LEN);
    // The development format's mining shots, mining difficulty, invalid-target marks, probe torpedoes,
    // enemy-of-all flags, last-special beneficial flags, kept replacement weapon orders and flights
    // of warping-in replacement results are last (eight empty lists), after the build-time modifier
    // (one byte, 100), then the match's map depth (one byte, the normal one), the computer
    // players' build-time and cost handicaps (two empty lists), the unset unit cost modifier, the
    // gates' last emptied queues (an empty map), the computer players' scouting plans (an
    // empty list), the computer seats whose plan skips the replacement tech test, the fly-by
    // runs and the `warpIn` weapons' last points (three empty lists), the scripted-mission mark
    // (false), the unowned scavengers' homes and pursuits (two empty lists), the script AI-team
    // flags, the unowned scavengers on their way home with a tow, the computer players' base
    // sites, the teams' peak threats, the seats out once the match is decided, the flights of
    // Roots' artillery rounds, the craft whose weapons went down, the downed shields and the
    // orders replacements hand on (nine empty lists) are the very last.
    assert_eq!(bytes.pop(), Some(0));
    assert_eq!(bytes.pop(), Some(0));
    assert_eq!(bytes.pop(), Some(0));
    assert_eq!(bytes.pop(), Some(0));
    assert_eq!(bytes.pop(), Some(0));
    assert_eq!(bytes.pop(), Some(0));
    assert_eq!(bytes.pop(), Some(0));
    assert_eq!(bytes.pop(), Some(0));
    assert_eq!(bytes.pop(), Some(0));
    assert_eq!(bytes.pop(), Some(0));
    assert_eq!(bytes.pop(), Some(0));
    assert_eq!(bytes.pop(), Some(0));
    assert_eq!(bytes.pop(), Some(0));
    assert_eq!(bytes.pop(), Some(0));
    assert_eq!(bytes.pop(), Some(0));
    assert_eq!(bytes.pop(), Some(0));
    assert_eq!(bytes.pop(), Some(0));
    assert_eq!(bytes.pop(), Some(0));
    assert_eq!(bytes.pop(), Some(0));
    assert_eq!(bytes.pop(), Some(0));
    assert_eq!(bytes.pop(), Some(1));
    assert_eq!(bytes.pop(), Some(0));
    assert_eq!(bytes.pop(), Some(0));
    assert_eq!(bytes.pop(), Some(0));
    assert_eq!(bytes.pop(), Some(0));
    assert_eq!(bytes.pop(), Some(0));
    assert_eq!(bytes.pop(), Some(0));
    assert_eq!(bytes.pop(), Some(0));
    assert_eq!(bytes.pop(), Some(0));
    assert_eq!(bytes.pop(), Some(100));
    // The development format's special energy maximums, resource node flags and script-written
    // objects, the crew trade tally, the craft-system fields, the seen nodes and the draw scales and seat
    // colours, the remembered drop-off stations, the resource plans, the script's game speed, the invincible flags, the converted Mine attacks, freight motions and `HardpointShift` nodes come before it (seventeen empty records), the format-127 mine arrays before them (an empty list), the format-126
    // attitudes before those (an empty list), the format-125 aim nodes before those (an empty
    // list), the format-123 hit locations before those (two empty lists), the format-122 section
    // before those: no pending request and no timer, two empty lists.
    assert_eq!(bytes[bytes.len() - 24..], [0; 24]);
    bytes.truncate(bytes.len() - 24);
    bytes[4..6].copy_from_slice(&121u16.to_le_bytes());
    let (restored, recorded) =
        Sim::from_snapshot_with_digest(&bytes, live.content().cloned()).unwrap();
    assert_ne!(recorded, live.digest(), "format 121 omitted both lengths");
    assert_eq!(
        restored.digest(),
        live.digest(),
        "the old check does not change the live rules"
    );
    let (_, current) =
        Sim::from_snapshot_with_digest(&live.snapshot(), live.content().cloned()).unwrap();
    assert_eq!(current, live.digest());
    let loaded = Sim::from_snapshot(&bytes, live.content().cloned()).unwrap();
    assert_eq!(loaded.digest(), live.digest());
    assert_eq!(loaded.specials.to_rec(), live.specials.to_rec());
}
