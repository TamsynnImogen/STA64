//! `Edit::ImmediateCloak`: a mission's immediate cloak.

use super::*;
use crate::command::AlertState;
use crate::command::Edit;
use crate::replay::{Recorder, Replay};

fn immediate(player: PlayerId, seq: u32, id: EntityId) -> Command {
    Command { player, seq, kind: CommandKind::Edit(Edit::ImmediateCloak(id)) }
}

fn started(ev: &[(u64, SimEvent)]) -> usize {
    ev.iter().filter(|(_, e)| matches!(e, SimEvent::CloakStarted { .. })).count()
}

/// Every cloak class of the fixture: the stock device, the phase device, the Fleet Operations
/// device.
const CLOAKERS: [&str; 3] = ["fx_cloaker_plain", "fx_cloaker_phase", "fx_cloaker_cool"];

#[test]
fn an_immediate_cloak_is_fully_cloaked_at_once_and_costs_nothing_in_every_profile() {
    for profile in sta_content::Profile::ALL {
        for odf in CLOAKERS {
            let (mut sim, c, _, _) = scene_in(profile, odf, 2000);
            run(&mut sim, &[], 1);
            let full = sim.specials.energy_of(c).unwrap();
            let ev = run(&mut sim, &[immediate(PlayerId::SCRIPT, 0, c)], 1);
            assert!(!rejected(&ev), "{profile:?} {odf}");
            assert_eq!(sim.specials.cloak_state(c), Some(CloakState::Cloaked), "{profile:?} {odf}");
            assert_eq!(cloak_events(&ev), [(1, true)], "{profile:?} {odf}");
            assert_eq!(started(&ev), 0, "no engage sound or voice: {profile:?} {odf}");
            // Nothing paid; a phase cloak drains from the first cloaked tick, as after an engage.
            let left = sim.specials.energy_of(c).unwrap();
            let drain = if odf == "fx_cloaker_phase" { Fixed::from_int(15) / Fixed::from_int(TICK_HZ as i32) } else { Fixed::ZERO };
            assert_eq!(left, full - drain, "{profile:?} {odf}");
            let view = sim.view();
            assert!(view.units.iter().find(|u| u.id == c).unwrap().flags.contains(UnitFlags::CLOAKED));
            assert!(!sees(&view, 2, c), "the enemy does not see it: {profile:?} {odf}");
            assert!(sees(&view, 1, c) && sees(&view, 3, c), "owner and ally do: {profile:?} {odf}");
        }
    }
}

#[test]
fn an_immediate_cloak_finishes_an_engage_or_a_disengage_at_once() {
    let (mut sim, c, _, _) = scene("fx_cloaker", 2000);
    run(&mut sim, &[cloak(1, c, true)], 5);
    let paid = sim.specials.energy_of(c).unwrap();
    assert!(matches!(sim.specials.cloak_state(c), Some(CloakState::Engaging(_))));
    let ev = run(&mut sim, &[immediate(PlayerId::SCRIPT, 0, c)], 1);
    assert_eq!(sim.specials.cloak_state(c), Some(CloakState::Cloaked));
    assert_eq!(cloak_events(&ev), [(1, true)]);
    assert!(sim.specials.energy_of(c).unwrap() <= paid, "nothing paid again");

    run(&mut sim, &[cloak(1, c, false)], 5);
    assert!(matches!(sim.specials.cloak_state(c), Some(CloakState::Disengaging(_))));
    let ev = run(&mut sim, &[immediate(PlayerId::SCRIPT, 0, c)], 1);
    assert_eq!(sim.specials.cloak_state(c), Some(CloakState::Cloaked));
    assert_eq!(cloak_events(&ev), [(1, true)]);
    assert!(!sees(&sim.view(), 2, c));

    // Already cloaked: nothing changes and nothing is said.
    let ev = run(&mut sim, &[immediate(PlayerId::SCRIPT, 0, c)], 1);
    assert!(!rejected(&ev));
    assert!(cloak_events(&ev).is_empty());
}

#[test]
fn an_immediate_cloak_keeps_the_alert_and_holds_the_weapons_as_a_cloak_does() {
    let (mut sim, c, e, _) = scene_in(sta_content::Profile::Sta2Classic, "fx_cloaker_plain", 400);
    let red = Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(Order::Alert { units: vec![c], level: AlertState::Red }) };
    run(&mut sim, &[red], 1);
    assert_eq!(sim.alerts.state(c), AlertState::Red);
    let ev = run(&mut sim, &[immediate(PlayerId::SCRIPT, 0, c)], 60);
    assert_eq!(sim.alerts.state(c), AlertState::Red, "no alert change, unlike an engage");
    assert!(fired_by(&ev, c).is_empty(), "a stock cloak holds the weapons");
    assert!(fired_at(&ev, c).is_empty(), "nobody targets it");
    assert!(sim.unit(e).is_some());
}

#[test]
fn only_scripts_and_the_bench_cloak_immediately_and_only_units_with_a_device() {
    let (mut sim, c, e, _) = scene("fx_cloaker", 2000);
    let ev = run(&mut sim, &[immediate(PlayerId(1), 0, c)], 1);
    assert!(rejected(&ev), "a player may not");
    assert_eq!(sim.specials.cloak_state(c), None);
    let ev = run(&mut sim, &[immediate(PlayerId::SCRIPT, 0, e)], 1);
    assert!(rejected(&ev), "no cloaking device");
    assert_eq!(sim.specials.cloak_state(e), None);
    let ev = run(&mut sim, &[immediate(PlayerId::BENCH, 0, c)], 1);
    assert!(!rejected(&ev));
    assert_eq!(sim.specials.cloak_state(c), Some(CloakState::Cloaked));
}

#[test]
fn an_immediate_cloak_records_and_replays_to_the_same_state() {
    let db = std::sync::Arc::new(fixture::db());
    let mut map = sta_content::MapDef::empty();
    map.objects.push(sta_content::MapObject {
        odf: "fx_cloaker".into(),
        owner: Some(1),
        pos: v(0, 0),
        heading: AHEAD,
        label: None,
        initial: None,
    });
    let setup = GameSetup {
        seed: 3,
        map: std::sync::Arc::new(map),
        content: std::sync::Arc::clone(&db),
        players: vec![PlayerSetup { id: PlayerId(1), team: TeamId(1), race: "fx".into(), control: Control::Idle }],
        options: GameOptions::default(),
    };
    let mut recorder = Recorder::with_interval(&setup, 1);
    let id = recorder.sim().view().units[0].id;
    recorder.step(&[immediate(PlayerId::SCRIPT, 0, id)]);
    assert_eq!(recorder.sim().specials.cloak_state(id), Some(CloakState::Cloaked));
    let snapshot = Sim::from_snapshot(&recorder.sim().snapshot(), Some(std::sync::Arc::clone(&db))).unwrap();
    assert_eq!(snapshot.digest(), recorder.sim().digest());
    assert_eq!(snapshot.specials.cloak_state(id), Some(CloakState::Cloaked));
    for _ in 0..20 {
        recorder.step(&[]);
    }
    let expected = recorder.sim().digest();
    let replay = Replay::decode(&recorder.finish().encode()).unwrap();
    assert!(replay.commands.iter().any(|l| matches!(l.command.kind, CommandKind::Edit(Edit::ImmediateCloak(i)) if i == id)));
    let replayed = replay.play(db).unwrap();
    assert_eq!(replayed.digest(), expected);
    assert_eq!(replayed.specials.cloak_state(id), Some(CloakState::Cloaked));
}

/// Bench batch 5 (Armada I, measured): under the stock cloak the single health pool reads zero
/// for the whole cloak and is back at its earlier value on the tick after the decloak ends, with
/// no recharge from zero.
#[test]
fn armada_one_holds_the_health_pool_at_zero_under_the_cloak() {
    let mut features = sta_content::fake::db().features().clone();
    features.a1_compat = true;
    let base = content_in(sta_content::Profile::Sta1Classic);
    let mut b = sta_content::ContentDb::builder().profile(sta_content::Profile::Sta1Classic).features(features);
    for w in base.weapons().cloned() {
        b = b.weapon(w);
    }
    for u in base.units().cloned() {
        b = b.unit(u);
    }
    let (mut sim, c, _, _) = scene_with(world_with(Arc::new(b.build().unwrap())), "fx_cloaker_plain", 2000);
    {
        let u = sim.units.get_mut(c).unwrap();
        u.shields.max = Fixed::ZERO;
        u.shields.now = [Fixed::ZERO; 4];
        u.hull[0] = u.hull[1] / Fixed::from_int(2);
    }
    let pool = |sim: &Sim| sim.unit(c).unwrap().hull[0];
    let before = pool(&sim);
    run(&mut sim, &[immediate(PlayerId::SCRIPT, 0, c)], 3);
    assert_eq!(pool(&sim), crate::combat::casualty::A1_HEALTH_ZERO, "no pool while cloaked");
    run(&mut sim, &[cloak(1, c, false)], 1);
    let mut n = 0;
    while sim.specials.cloak_state(c).is_some() {
        assert_eq!(pool(&sim), crate::combat::casualty::A1_HEALTH_ZERO, "none while decloaking");
        run(&mut sim, &[], 1);
        n += 1;
        assert!(n < 600, "the decloak ends");
    }
    run(&mut sim, &[], 1);
    assert!(pool(&sim) >= before, "back in one step: {:?} vs {before:?}", pool(&sim));
}
