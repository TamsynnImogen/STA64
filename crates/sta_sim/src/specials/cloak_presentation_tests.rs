//! The cloak's state changes as events for the client (voice, sound, look), the stock alert step
//! and Roots' spawn-cloaked switch (#1739).

use super::*;
use crate::command::{AlertState, Edit};
use crate::view::CloakPhase;
use sta_content::Profile;

fn started(ev: &[(u64, SimEvent)]) -> Vec<(u64, bool, u32)> {
    ev.iter()
        .filter_map(|(t, e)| match e {
            SimEvent::CloakStarted { on, ticks, .. } => Some((*t, *on, *ticks as u32)),
            _ => None,
        })
        .collect()
}

#[test]
fn a_state_change_is_said_once_each_with_the_transition_length() {
    for profile in Profile::ALL {
        for odf in ["fx_cloaker", "fx_cloaker_plain", "fx_cloaker_phase"] {
            let (mut sim, c, _, _) = scene_in(profile, odf, 2000);
            // Engage: said at the order's tick, not again when the cloak completes.
            let ev = run(&mut sim, &[cloak(1, c, true)], 40);
            assert_eq!(started(&ev), [(1, true, 30)], "{profile:?} {odf}");
            assert_eq!(cloak_events(&ev), [(30, true)], "{profile:?} {odf}: the completion keeps its own event");
            // Decloak order: said once when the disengage starts, not when it ends.
            let ev = run(&mut sim, &[cloak(1, c, false)], 40);
            assert_eq!(started(&ev), [(1, false, 30)], "{profile:?} {odf}");
            // A refused order says nothing.
            let ev = run(&mut sim, &[cloak(1, c, false)], 2);
            assert!(started(&ev).is_empty(), "{profile:?} {odf}");
        }
    }
}

#[test]
fn the_event_names_the_device_and_a_forced_decloak_says_itself_too() {
    let (mut sim, c, _, _) = scene_in(Profile::Sta2Classic, "fx_cloaker_phase", 2000);
    let ev = run(&mut sim, &[cloak(1, c, true)], 1);
    let weapon = ev.iter().find_map(|(_, e)| match e { SimEvent::CloakStarted { weapon, .. } => Some(*weapon), _ => None }).unwrap();
    assert_eq!(sim.content.as_deref().unwrap().weapon(weapon).unwrap().odf, "fx_cloak_phase");
    // The phase cloak runs dry while cloaked: the decloak it asks for is said.
    run(&mut sim, &[], 40);
    assert!(sim.apply_edit(PlayerId::SCRIPT, &Edit::SetEnergy(c, Fixed::from_int(1))));
    // Two ticks of drain, the short tick's request, then the disengage.
    let ev = run(&mut sim, &[], 4);
    assert_eq!(started(&ev).iter().map(|s| s.1).collect::<Vec<_>>(), [false]);
}

#[test]
fn the_view_ramps_over_the_device_timer() {
    let (mut sim, c, _, _) = scene_in(Profile::Sta2Classic, "fx_cloaker_plain", 2000);
    assert!(sim.view().cloak_of(c).is_none());
    let row = |sim: &Sim| sim.view().cloak_of(c).map(|r| (r.phase, r.left, r.total));
    run(&mut sim, &[cloak(1, c, true)], 1);
    assert_eq!(row(&sim), Some((CloakPhase::Engaging, 29, 30)));
    run(&mut sim, &[], 14);
    assert_eq!(row(&sim), Some((CloakPhase::Engaging, 15, 30)));
    run(&mut sim, &[], 14);
    assert_eq!(row(&sim), Some((CloakPhase::Engaging, 1, 30)));
    run(&mut sim, &[], 1);
    assert_eq!(row(&sim), Some((CloakPhase::Cloaked, 0, 30)));
    run(&mut sim, &[cloak(1, c, false)], 1);
    assert_eq!(row(&sim), Some((CloakPhase::Disengaging, 29, 30)));
    run(&mut sim, &[], 29);
    assert_eq!(row(&sim), None);
}

fn set_alert(sim: &mut Sim, id: EntityId, level: AlertState) {
    assert!(sim.apply_edit(PlayerId::SCRIPT, &Edit::Alert(id, level)));
}

#[test]
fn engaging_a_stock_device_raises_a_humans_red_alert_to_yellow_only_where_the_engine_does() {
    for profile in Profile::ALL {
        let raises = matches!(profile, Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4);
        for (odf, stock) in [("fx_cloaker_plain", true), ("fx_cloaker_phase", true), ("fx_cloaker", false)] {
            let (mut sim, c, _, _) = scene_in(profile, odf, 2000);
            assert_eq!(sim.alerts.state(c), AlertState::Red);
            run(&mut sim, &[cloak(1, c, true)], 1);
            let want = if raises && stock { AlertState::Yellow } else { AlertState::Red };
            assert_eq!(sim.alerts.state(c), want, "{profile:?} {odf}");
            // Decloaking changes nothing again.
            run(&mut sim, &[], 40);
            run(&mut sim, &[cloak(1, c, false)], 1);
            assert_eq!(sim.alerts.state(c), want, "{profile:?} {odf}");
        }
    }
}

#[test]
fn the_alert_step_leaves_yellow_and_green_and_an_ai_seats_craft_alone() {
    for level in [AlertState::Yellow, AlertState::Green] {
        let (mut sim, c, _, _) = scene_in(Profile::Sta2Classic, "fx_cloaker_plain", 2000);
        set_alert(&mut sim, c, level);
        run(&mut sim, &[cloak(1, c, true)], 1);
        assert_eq!(sim.alerts.state(c), level, "{level:?} stays");
    }
    let (mut sim, c, _, _) = scene_in(Profile::Sta2Classic, "fx_cloaker_plain", 2000);
    sim.ai_seats.push(PlayerId(1));
    run(&mut sim, &[cloak(1, c, true)], 1);
    assert_eq!(sim.alerts.state(c), AlertState::Red, "an AI-controlled craft is not raised");
}

/// The fixture's stock cloakers with the plain and phase devices' `cloak_when_built` set to `built` (the loader sets
/// it for Roots content whose `stepSize` reads zero).
fn content_with_step(profile: Profile, built: bool) -> Arc<ContentDb> {
    let fake = sta_content::fake::db();
    let (units, weapons) = fixture::defs();
    let (stock_units, stock_weapons) = fixture::stock_defs();
    let mut b = sta_content::ContentDb::builder().profile(profile).features(fake.features().clone());
    for mut w in fake.weapons().cloned().chain(weapons).chain(stock_weapons) {
        w.cloak_when_built = built && (w.odf == "fx_cloak_plain" || w.odf == "fx_cloak_phase");
        b = b.weapon(w);
    }
    for u in fake.units().cloned().chain(units).chain(stock_units) {
        b = b.unit(u);
    }
    Arc::new(b.build().unwrap())
}

/// A unit the sim saw built: its `Spawned` event after `from`, as the production step leaves it.
fn finish_build(sim: &mut Sim, odf: &str, db: &ContentDb) -> EntityId {
    let id = sim.spawn_def(db.key(odf).unwrap(), PlayerId(1), v(0, 0), AHEAD).unwrap();
    let from = sim.events.len();
    sim.events.push(SimEvent::Spawned { id });
    sim.cloak_built_units(from);
    id
}

#[test]
fn roots_builds_a_craft_cloaked_when_step_size_reads_zero() {
    for profile in Profile::ALL {
        for built in [true, false] {
            for odf in ["fx_cloaker_plain", "fx_cloaker_phase", "fx_cloaker"] {
                let db = content_with_step(profile, built);
                let (mut sim, db) = world_with(db);
                let id = finish_build(&mut sim, odf, &db);
                let engages = profile == Profile::Fo4 && built && odf != "fx_cloaker";
                assert_eq!(sim.specials.cloak_state(id).is_some(), engages, "{profile:?} {built} {odf}");
                if engages {
                    // A normal engage: the cost is paid, the timer runs, the cloak completes.
                    assert_eq!(sim.specials.energy_of(id), Some(Fixed::from_int(550)));
                    let ev = run(&mut sim, &[], 31);
                    assert_eq!(cloak_events(&ev), [(30, true)]);
                    assert_eq!(started(&ev).len(), 1);
                    // Roots never raises the alert.
                    assert_eq!(sim.alerts.state(id), AlertState::Red);
                }
            }
        }
    }
}

#[test]
fn roots_spawn_cloak_needs_the_energy_and_leaves_alert_alone() {
    let db = content_with_step(Profile::Fo4, true);
    let (mut sim, db) = world_with(db);
    let id = sim.spawn_def(db.key("fx_cloaker_plain").unwrap(), PlayerId(1), v(0, 0), AHEAD).unwrap();
    build(&mut sim, id);
    assert_eq!(sim.alerts.state(id), AlertState::Red, "no alert change on engage in Roots");
    assert!(sim.specials.cloak_state(id).is_some());
}

fn build(sim: &mut Sim, id: EntityId) {
    let from = sim.events.len();
    sim.events.push(SimEvent::Spawned { id });
    sim.cloak_built_units(from);
    run(sim, &[], 1);
}

/// A script's `buildFreighter` makes its unit through the same constructor as every other spawn,
/// so it comes into being cloaked where a built one does.
#[test]
fn a_script_built_free_unit_takes_the_spawn_cloak() {
    for built in [true, false] {
        let base = content_with_step(Profile::Fo4, built);
        let mut den = sta_content::UnitDef::new("fx_den", "mining");
        den.hull = Fixed::from_int(100);
        den.free_unit = Some("fx_cloaker_plain".into());
        let mut b = sta_content::ContentDb::builder().profile(Profile::Fo4).features(base.features().clone()).unit(den);
        for w in base.weapons() {
            b = b.weapon(w.clone());
        }
        for u in base.units() {
            b = b.unit(u.clone());
        }
        let (mut sim, db) = world_with(Arc::new(b.build().unwrap()));
        let den = sim.spawn_def(db.key("fx_den").unwrap(), PlayerId(1), v(0, 0), AHEAD).unwrap();
        let before = sim.events.len();
        assert!(sim.script_build_freighter(1, den));
        let made = sim.events[before..].iter().find_map(|e| match e { SimEvent::ScriptSpawned { id, .. } => Some(*id), _ => None }).unwrap();
        run(&mut sim, &[], 1);
        assert_eq!(sim.specials.cloak_state(made).is_some(), built);
    }
}
