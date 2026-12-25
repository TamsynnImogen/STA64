//! The cloak rules of the per-game sweep (#1739, #1973): Fleet Operations requests, the energy-out
//! and research-loss decloaks, the research gate for every issuer, the recloak wait's modifiers,
//! the Armada II family's special, point-defence and enhancer gates. Invented values only.

use super::*;
use crate::command::Edit;
use sta_content::Profile;

/// [`content_in`] with each weapon and unit passed through `weapon` and `unit` first.
fn content_tweaked(profile: Profile, weapon: impl Fn(&mut WeaponDef), unit: impl Fn(&mut UnitDef)) -> Arc<ContentDb> {
    let base = content_in(profile);
    let mut b = ContentDb::builder().profile(profile).features(base.features().clone());
    for mut w in base.weapons().cloned() {
        weapon(&mut w);
        b = b.weapon(w);
    }
    for mut u in base.units().cloned() {
        unit(&mut u);
        b = b.unit(u);
    }
    Arc::new(b.build().unwrap())
}

/// The fixture's Fleet Operations cloak with a recloak wait of `seconds`.
fn quick_recloak(profile: Profile, seconds: f64) -> Arc<ContentDb> {
    content_tweaked(profile, |w| if w.odf == "fx_cloak_cool" { w.refire = sta_core::seconds_to_ticks(seconds) }, |_| {})
}

fn script_cloak(id: EntityId, on: bool) -> Command {
    Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Order(Order::Cloak { units: vec![id], on }) }
}

#[test]
fn a_fleet_operations_press_while_engaging_decloaks_on_the_tick_after_the_cloak_completes() {
    for profile in FLEET_PROFILES {
        let (mut sim, c, _, _) = scene_in(profile, "fx_cloaker_cool", 2000);
        let mut ev = run(&mut sim, &[special(1, c, 0)], 10);
        let press = run(&mut sim, &[special(1, c, 0)], 1);
        assert!(!rejected(&press), "{profile:?}: the press is kept");
        ev.extend(press.into_iter().map(|(t, e)| (t + 10, e)));
        ev.extend(run(&mut sim, &[], 30).into_iter().map(|(t, e)| (t + 11, e)));
        assert_eq!(cloak_events(&ev), [(30, true), (31, false)], "{profile:?}");
    }
}

/// [`content_in`] with the profile's own switches and a `shotDelay` of 20 s on every cloaking device.
fn slow_devices(profile: Profile) -> Arc<ContentDb> {
    let base = content_tweaked(profile, |w| if SpecialKind::of(w) == Some(SpecialKind::Cloak) { w.refire = sta_core::seconds_to_ticks(20.0) }, |_| {});
    let mut b = ContentDb::builder().profile(profile).features(profile.features());
    for w in base.weapons().cloned() {
        b = b.weapon(w);
    }
    for u in base.units().cloned() {
        b = b.unit(u);
    }
    Arc::new(b.build().unwrap())
}

/// The stock devices never wait for the weapon's `shotDelay`: not on a new ship, not before the
/// decloak, not before the next engage.
#[test]
fn a_stock_cloak_has_no_wait_for_any_press() {
    for profile in Profile::ALL {
        for odf in ["fx_cloaker_plain", "fx_cloaker_phase"] {
            let (mut sim, c, _, _) = scene_with(world_with(slow_devices(profile)), odf, 2000);
            let mut press = |ticks, after: Option<CloakState>, what: &str| {
                let ev = run(&mut sim, &[special(1, c, 0)], ticks);
                assert!(!rejected(&ev), "{profile:?} {odf}: {what}");
                assert_eq!(sim.specials.cloak_state(c), after, "{profile:?} {odf}: {what}");
            };
            press(30, Some(CloakState::Cloaked), "a new ship engages");
            press(1, Some(CloakState::Disengaging(29)), "the tick after the cloak is full");
            run(&mut sim, &[], 29);
            assert_eq!(sim.specials.cloak_state(c), None, "{profile:?} {odf}");
            let ev = run(&mut sim, &[special(1, c, 0)], 1);
            assert!(!rejected(&ev), "{profile:?} {odf}: again at once");
            assert_eq!(sim.specials.cloak_state(c), Some(CloakState::Engaging(29)), "{profile:?} {odf}");
        }
    }
}

/// The Fleet Operations cloak waits its `shotDelay` once, from the start of a decloak to the next
/// engage. The view says how long is left, for the button's sweep.
#[test]
fn a_fleet_operations_cloak_waits_only_before_it_engages_again() {
    for profile in FLEET_PROFILES {
        let (mut sim, c, _, _) = scene_with(world_with(slow_devices(profile)), "fx_cloaker_cool", 2000);
        let left = |sim: &Sim| a2_special_wait_left(&sim.view(), c, 0);
        assert!(!rejected(&run(&mut sim, &[special(1, c, 0)], 30)), "{profile:?}: a new ship engages");
        assert_eq!((sim.specials.cloak_state(c), left(&sim)), (Some(CloakState::Cloaked), 0), "{profile:?}");
        assert!(!rejected(&run(&mut sim, &[special(1, c, 0)], 1)), "{profile:?}: decloaks at once");
        assert_eq!(sim.specials.cloak_state(c), Some(CloakState::Disengaging(29)), "{profile:?}");
        // 20 s, up to 5 % more by the shot jitter.
        let wait = left(&sim);
        assert!((599..=630).contains(&wait), "{profile:?}: {wait}");
        run(&mut sim, &[], 40);
        assert_eq!(left(&sim), wait - 40, "{profile:?}");
        assert!(rejected(&run(&mut sim, &[special(1, c, 0)], 1)), "{profile:?}: waits");
        run(&mut sim, &[], wait - 41);
        assert_eq!((sim.specials.cloak_state(c), left(&sim)), (None, 0), "{profile:?}: the refused press is forgotten");
        assert!(!rejected(&run(&mut sim, &[special(1, c, 0)], 1)), "{profile:?}");
        assert_eq!(sim.specials.cloak_state(c), Some(CloakState::Engaging(29)), "{profile:?}");
    }
}

/// A press while a stock device engages is kept and decloaks the full cloak; one while it
/// disengages engages again once the ship is visible. Two presses are one request.
#[test]
fn a_stock_cloak_keeps_a_press_made_while_it_changes() {
    for profile in Profile::ALL {
        for odf in ["fx_cloaker_plain", "fx_cloaker_phase"] {
            let (mut sim, c, _, _) = scene_in(profile, odf, 2000);
            let mut ev = run(&mut sim, &[special(1, c, 0)], 10);
            for from in [10, 11] {
                let press = run(&mut sim, &[special(1, c, 0)], 1);
                assert!(!rejected(&press), "{profile:?} {odf}");
                ev.extend(press.into_iter().map(|(t, e)| (t + from, e)));
            }
            let mut loaded = Sim::from_snapshot(&sim.snapshot(), Some(sim.content().unwrap().clone())).unwrap();
            for tick in 0..60 {
                assert_eq!(sim.step(&[]).view.digest, loaded.step(&[]).view.digest, "{profile:?} {odf}: tick {tick}");
            }
            assert_eq!(sim.specials.cloak_state(c), None, "{profile:?} {odf}: one decloak, nothing after it");
            run(&mut sim, &[special(1, c, 0)], 30);
            run(&mut sim, &[special(1, c, 0)], 5);
            assert!(!rejected(&run(&mut sim, &[special(1, c, 0)], 1)), "{profile:?} {odf}");
            assert!(matches!(sim.specials.cloak_state(c), Some(CloakState::Disengaging(_))), "{profile:?} {odf}");
            run(&mut sim, &[], 25);
            assert!(matches!(sim.specials.cloak_state(c), Some(CloakState::Engaging(_))), "{profile:?} {odf}: engages once visible");
        }
    }
}

/// A decloak from elsewhere uses the kept press up: the ship does not cloak again after it.
#[test]
fn a_decloak_uses_up_a_kept_press() {
    for profile in Profile::ALL {
        let (mut sim, c, _, _) = scene_in(profile, "fx_cloaker_plain", 2000);
        run(&mut sim, &[special(1, c, 0)], 10);
        run(&mut sim, &[special(1, c, 0)], 20);
        assert_eq!(sim.specials.cloak_state(c), Some(CloakState::Cloaked), "{profile:?}");
        assert!(!rejected(&run(&mut sim, &[script_cloak(c, false)], 1)), "{profile:?}");
        run(&mut sim, &[], 60);
        assert_eq!(sim.specials.cloak_state(c), None, "{profile:?}");
    }
}

#[test]
fn a_fleet_operations_press_while_disengaging_waits_for_the_recloak_wait_and_engages_once_visible() {
    for profile in FLEET_PROFILES {
        // A wait shorter than the disengage: the press after it is kept and engages when visible.
        let (mut sim, c, _, _) = scene_with(world_with(quick_recloak(profile, 0.2)), "fx_cloaker_cool", 2000);
        run(&mut sim, &[special(1, c, 0)], 40);
        run(&mut sim, &[special(1, c, 0)], 15);
        assert!(matches!(sim.specials.cloak_state(c), Some(CloakState::Disengaging(_))), "{profile:?}");
        run(&mut sim, &[special(1, c, 0)], 15);
        assert_eq!(sim.specials.cloak_state(c), None, "{profile:?}: the disengage ends first");
        run(&mut sim, &[], 1);
        assert!(matches!(sim.specials.cloak_state(c), Some(CloakState::Engaging(_))), "{profile:?}: engages once visible");
        // The fixture's own wait outlasts the disengage: a press during it is dropped.
        let (mut sim, c, _, _) = scene_in(profile, "fx_cloaker_cool", 2000);
        run(&mut sim, &[special(1, c, 0)], 40);
        run(&mut sim, &[special(1, c, 0)], 15);
        let ev = run(&mut sim, &[special(1, c, 0)], 40);
        assert!(rejected(&ev), "{profile:?}");
        assert_eq!(sim.specials.cloak_state(c), None, "{profile:?}");
    }
}

#[test]
fn an_immediate_cloak_keeps_a_fleet_operations_request_which_then_decloaks() {
    for profile in FLEET_PROFILES {
        let (mut sim, c, _, _) = scene_in(profile, "fx_cloaker_poor", 2000);
        let db = sim.content().unwrap().clone();
        sim.specials.set_energy(&sim.units, &db, c, Fixed::from_int(10));
        run(&mut sim, &[cloak(1, c, true)], 1);
        assert_eq!(sim.specials.to_rec().pending, [c], "{profile:?}: waiting for energy");
        let immediate = Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(Edit::ImmediateCloak(c)) };
        let ev = run(&mut sim, &[immediate], 3);
        // The device's step that follows the jump, in the same tick, takes the kept request.
        assert_eq!(cloak_events(&ev), [(1, true), (1, false)], "{profile:?}: the kept request decloaks on the next step");
        assert!(sim.specials.to_rec().recloak.len() == 1, "{profile:?}: a normal decloak");
    }
    // A stock device without a request: nothing follows the jump. With a kept press it decloaks.
    let (mut sim, c, _, _) = scene_in(Profile::Sta2Classic, "fx_cloaker_plain", 2000);
    let immediate = Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(Edit::ImmediateCloak(c)) };
    let ev = run(&mut sim, std::slice::from_ref(&immediate), 3);
    assert_eq!(cloak_events(&ev), [(1, true)]);
    let (mut sim, c, _, _) = scene_in(Profile::Sta2Classic, "fx_cloaker_plain", 2000);
    run(&mut sim, &[special(1, c, 0)], 5);
    run(&mut sim, &[special(1, c, 0)], 1);
    assert_eq!(cloak_events(&run(&mut sim, &[immediate], 3)), [(1, true), (1, false)]);
}

#[test]
fn a_short_pool_asks_for_the_decloak_and_keeps_its_remainder() {
    // The phase device (stock) and the Fleet Operations cloak drain half a unit a tick here.
    for (profile, odf) in [(Profile::Sta2Classic, "fx_cloaker_phase"), (Profile::Fo4, "fx_cloaker_cool_drain")] {
        let (mut sim, c, _, _) = scene_in(profile, odf, 2000);
        run(&mut sim, &[cloak(1, c, true)], 40);
        assert_eq!(sim.specials.cloak_state(c), Some(CloakState::Cloaked), "{profile:?}");
        let db = sim.content().unwrap().clone();
        sim.specials.set_energy(&sim.units, &db, c, Fixed::from_f64(0.75));
        let ev = run(&mut sim, &[], 1);
        assert!(cloak_events(&ev).is_empty(), "{profile:?}: one tick paid");
        assert_eq!(sim.specials.energy_of(c), Some(Fixed::from_f64(0.25)), "{profile:?}");
        let ev = run(&mut sim, &[], 1);
        assert!(cloak_events(&ev).is_empty(), "{profile:?}: short: nothing taken, the decloak asked for");
        assert_eq!(sim.specials.energy_of(c), Some(Fixed::from_f64(0.25)), "{profile:?}");
        let ev = run(&mut sim, &[], 1);
        assert_eq!(cloak_events(&ev), [(1, false)], "{profile:?}: the disengage starts on the next step");
        assert_eq!(sim.specials.energy_of(c), Some(Fixed::from_f64(0.25)), "{profile:?}: the remainder stays");
    }
}

/// [`content_in`] with a tech tree in which every cloaking device needs `fx_lab`.
fn gated(profile: Profile) -> Arc<ContentDb> {
    let fake = sta_content::fake::db();
    let (units, weapons) = fixture::defs();
    let (stock_units, stock_weapons) = fixture::stock_defs();
    let tree = "fx_cloak_plain.odf 1 fx_lab.odf\nfx_cloak_phase.odf 1 fx_lab.odf\nfx_cloak_cool.odf 1 fx_lab.odf\n";
    let mut lab = UnitDef::new("fx_lab", "craft");
    lab.hull = Fixed::from_int(100);
    let mut b = ContentDb::builder().profile(profile).features(fake.features().clone())
        .tech_tree(sta_content::TechTree::parse("test", tree).0).unit(lab);
    for w in fake.weapons().cloned().chain(weapons).chain(stock_weapons) {
        b = b.weapon(w);
    }
    for u in fake.units().cloned().chain(units).chain(stock_units) {
        b = b.unit(u);
    }
    Arc::new(b.build().unwrap())
}

#[test]
fn a_script_cloak_order_also_needs_the_research() {
    for profile in [Profile::Sta2Classic, Profile::Fo4] {
        let db = gated(profile);
        let (mut sim, c, _, _) = scene_with(world_with(Arc::clone(&db)), "fx_cloaker_plain", 2000);
        run(&mut sim, &[script_cloak(c, true)], 3);
        assert_eq!(sim.specials.cloak_state(c), None, "{profile:?}: not researched");
        // The immediate cloak skips the check.
        let immediate = Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(Edit::ImmediateCloak(c)) };
        run(&mut sim, &[immediate], 1);
        assert_eq!(sim.specials.cloak_state(c), Some(CloakState::Cloaked), "{profile:?}");
        let (mut sim, c, _, _) = scene_with(world_with(Arc::clone(&db)), "fx_cloaker_plain", 2000);
        sim.spawn_def(db.key("fx_lab").unwrap(), PlayerId(1), v(-300, 0), AHEAD).unwrap();
        run(&mut sim, &[script_cloak(c, true)], 1);
        assert!(sim.specials.cloak_state(c).is_some(), "{profile:?}: researched");
    }
}

#[test]
fn a_fleet_operations_cloak_whose_research_is_gone_decloaks_on_the_next_tick() {
    for profile in FLEET_PROFILES {
        let db = gated(profile);
        let (mut sim, c, _, _) = scene_with(world_with(Arc::clone(&db)), "fx_cloaker_cool", 2000);
        let lab = sim.spawn_def(db.key("fx_lab").unwrap(), PlayerId(1), v(-300, 0), AHEAD).unwrap();
        run(&mut sim, &[cloak(1, c, true)], 40);
        assert_eq!(sim.specials.cloak_state(c), Some(CloakState::Cloaked), "{profile:?}");
        sim.retire(lab);
        let ev = run(&mut sim, &[], 3);
        assert_eq!(cloak_events(&ev), [(2, false)], "{profile:?}: asked on the first tick, decloaked on the next");
    }
    // The stock device does not check its research while cloaked.
    let db = gated(Profile::Sta2Classic);
    let (mut sim, c, _, _) = scene_with(world_with(Arc::clone(&db)), "fx_cloaker_plain", 2000);
    let lab = sim.spawn_def(db.key("fx_lab").unwrap(), PlayerId(1), v(-300, 0), AHEAD).unwrap();
    run(&mut sim, &[cloak(1, c, true)], 40);
    sim.retire(lab);
    run(&mut sim, &[], 3);
    assert_eq!(sim.specials.cloak_state(c), Some(CloakState::Cloaked));
}

#[test]
fn the_recloak_wait_takes_the_shot_jitter() {
    // The fixture's 5 s `shotDelay` is 150 ticks; the jitter adds up to 5 %.
    let mut waits = std::collections::BTreeSet::new();
    for seed in 0..8u64 {
        let base = content_in(Profile::FleetOps4);
        let mut features = base.features().clone();
        features.weapon_shot_timing = true;
        let mut b = ContentDb::builder().profile(Profile::FleetOps4).features(features);
        for w in base.weapons().cloned() {
            b = b.weapon(w);
        }
        for u in base.units().cloned() {
            b = b.unit(u);
        }
        let (mut sim, c, _, _) = scene_with(world_with(Arc::new(b.build().unwrap())), "fx_cloaker_cool", 2000);
        sim.rng = crate::Rng::new(seed);
        run(&mut sim, &[cloak(1, c, true)], 40);
        run(&mut sim, &[cloak(1, c, false)], 1);
        let wait = sim.specials.to_rec().recloak.first().map(|r| r.1).expect("a timer runs") + 1;
        assert!((150..=158).contains(&wait), "{wait}");
        waits.insert(wait);
    }
    assert!(waits.len() > 1, "the draw moves it: {waits:?}");
}

#[test]
fn the_recloak_wait_takes_the_team_reload_modifier() {
    // A finished weapons pod of the owner doubles the team's reload (invented values); the wait
    // takes it, `ignoreShotDelayEffects` or not.
    let wait = |pod: bool, ignore: bool| {
        let db = content_tweaked(Profile::FleetOps4, |w| if w.odf == "fx_cloak_cool" { w.ignore_shot_delay_effects = ignore }, |_| {});
        let mut b = ContentDb::builder().profile(Profile::FleetOps4).features(db.features().clone());
        for w in db.weapons().cloned() {
            b = b.weapon(w);
        }
        for u in db.units().cloned() {
            b = b.unit(u);
        }
        let mut pod_def = UnitDef::new("fx_reload_pod", "craft");
        pod_def.hull = Fixed::from_int(100);
        pod_def.system_upgrade = Some(sta_content::def::SystemUpgrade { system: sta_content::UpgradeSystem::Weapons, tier: 1, multiplier: Fixed::from_int(2) });
        let db = Arc::new(b.unit(pod_def).build().unwrap());
        let (mut sim, c, _, _) = scene_with(world_with(Arc::clone(&db)), "fx_cloaker_cool", 2000);
        if pod {
            sim.spawn_def(db.key("fx_reload_pod").unwrap(), PlayerId(1), v(-500, 0), AHEAD).unwrap();
        }
        sim.rng = crate::Rng::new(1);
        run(&mut sim, &[cloak(1, c, true)], 40);
        sim.rng = crate::Rng::new(1);
        run(&mut sim, &[cloak(1, c, false)], 1);
        sim.specials.to_rec().recloak.first().map(|r| r.1).expect("a timer runs")
    };
    for ignore in [false, true] {
        let plain = wait(false, ignore);
        let slow = wait(true, ignore);
        assert!(slow > plain * 19 / 10, "{ignore}: {slow} against {plain}");
    }
}

#[test]
fn a_destroyed_weapons_system_stays_off_when_the_cloak_hold_lifts() {
    use crate::command::Subsystem;
    for profile in [Profile::Sta2Classic, Profile::Fo4] {
        let db = content_tweaked(profile, |_| {}, |u| if u.odf == "fx_cloaker_plain" {
            u.system_hit_points[crate::combat::damage::system(Subsystem::Weapons)] = Fixed::from_int(40);
        });
        let (mut sim, c, _, _) = scene_with(world_with(db), "fx_cloaker_plain", 3000);
        run(&mut sim, &[cloak(1, c, true)], 40);
        assert!(sim.apply_edit(PlayerId::SCRIPT, &Edit::SubsystemDamage(c, Subsystem::Weapons, Fixed::from_int(100))));
        run(&mut sim, &[cloak(1, c, false)], 40);
        assert_eq!(sim.specials.cloak_state(c), None, "{profile:?}");
        assert!(sim.unit(c).unwrap().flags.contains(UnitFlags::WEAPONS_OFF), "{profile:?}: still off after the cloak");
    }
}

/// Weapons that were off when the cloak engaged and come back on under it do not fire: the cloak holds them until
/// the ship is visible again.
#[test]
fn weapons_that_come_back_on_under_a_cloak_stay_held() {
    use crate::command::Subsystem;
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        for repaired in [true, false] {
            let what = format!("{profile:?}, repaired {repaired}");
            let db = content_tweaked(profile, |_| {}, |u| if u.odf == "fx_cloaker_plain" {
                u.system_hit_points[crate::combat::damage::system(Subsystem::Weapons)] = Fixed::from_int(40);
            });
            let (mut sim, c, _, _) = scene_with(world_with(db), "fx_cloaker_plain", 300);
            let off = if repaired {
                Edit::SubsystemDamage(c, Subsystem::Weapons, Fixed::from_int(40))
            } else {
                Edit::Subsystem(c, Subsystem::Weapons, false)
            };
            assert!(sim.apply_edit(PlayerId::SCRIPT, &off), "{what}");
            run(&mut sim, &[cloak(1, c, true)], 40);
            assert_eq!(sim.specials.cloak_state(c), Some(CloakState::Cloaked), "{what}");
            assert!(sim.specials.muted.is_empty(), "{what}: the engage had nothing to hold");
            if repaired {
                sim.yard_repair_system(c, crate::combat::damage::system(Subsystem::Weapons), Fixed::from_int(40));
            } else {
                assert!(sim.apply_edit(PlayerId::SCRIPT, &Edit::Subsystem(c, Subsystem::Weapons, true)), "{what}");
            }
            // The engage took the alert down; on red the ship fires at the enemy beside it whenever it may.
            let red = Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(Order::Alert { units: vec![c], level: crate::command::AlertState::Red }) };
            assert!(fired_by(&run(&mut sim, &[red], 200), c).is_empty(), "{what}: held");
            assert_eq!(sim.specials.cloak_state(c), Some(CloakState::Cloaked), "{what}");
            assert!(sim.specials.muted.get(c).is_some(), "{what}: by the cloak");
            assert!(!fired_by(&run(&mut sim, &[cloak(1, c, false)], 300), c).is_empty(), "{what}: fires once visible");
        }
    }
}

#[test]
fn the_roots_spawn_engage_runs_only_when_the_craft_can_cloak() {
    let roots = |gate: bool| {
        let base = if gate { gated(Profile::Fo4) } else { content_in(Profile::Fo4) };
        let mut b = ContentDb::builder().profile(Profile::Fo4).features(base.features().clone());
        if gate {
            b = b.tech_tree(base.tech_tree().unwrap().clone());
        }
        for mut w in base.weapons().cloned() {
            w.cloak_when_built = matches!(w.odf.as_str(), "fx_cloak_plain" | "fx_cloak_cool");
            b = b.weapon(w);
        }
        for u in base.units().cloned() {
            b = b.unit(u);
        }
        Arc::new(b.build().unwrap())
    };
    // The Fleet Operations class engages too, by its own rules.
    for odf in ["fx_cloaker_plain", "fx_cloaker_cool"] {
        let db = roots(false);
        let (sim, c, _, _) = scene_with(world_with(Arc::clone(&db)), odf, 2000);
        assert!(matches!(sim.specials.cloak_state(c), Some(CloakState::Engaging(_))), "{odf}");
        // Not researched: no engage.
        let db = roots(true);
        let (sim, c, _, _) = scene_with(world_with(Arc::clone(&db)), odf, 2000);
        assert_eq!(sim.specials.cloak_state(c), None, "{odf}: not researched");
    }
}

/// Roots: a replacement weapon whose result spawns cloaked (`stepSize` zero), with or without
/// `replacementResetSpecialEnergy` (invented values: the old craft's pool 100, the cost 20; the
/// new one's 200, its cloak's cost 50).
fn replaced_energy(reset: bool) -> (Fixed, Option<CloakState>) {
    let mut base = UnitDef::new("fx_old", "craft");
    base.hull = Fixed::from_int(100);
    base.special_energy_max = Fixed::from_int(100);
    base.hardpoints.push(sta_content::Hardpoint { weapon: sta_content::DefRef::new("fx_swap"), node: "hp01".into(), arc: None });
    let mut result = UnitDef::new("fx_new", "craft");
    result.hull = Fixed::from_int(200);
    result.special_energy_max = Fixed::from_int(200);
    result.hardpoints.push(sta_content::Hardpoint { weapon: sta_content::DefRef::new("fx_veil"), node: "hp01".into(), arc: None });
    let mut swap = WeaponDef::new("fx_swap", "replaceweapon", sta_content::WeaponKind::Beam);
    let text = format!("classLabel = replaceweapon\nreplacement0Class0 = fx_new\n{}", if reset { "replacementResetSpecialEnergy = 1\n" } else { "" });
    let raw = sta_odf::resolve("fx_swap", &mut |_| Some(text.clone())).unwrap();
    swap.replace = sta_content::lifecycle::replace_def(&raw);
    swap.energy_cost = Fixed::from_int(20);
    let mut veil = WeaponDef::new("fx_veil", "cloakingdevice", sta_content::WeaponKind::Beam);
    veil.energy_cost = Fixed::from_int(50);
    veil.effect_ticks = 30;
    veil.cloak_when_built = true;
    let db = Arc::new(ContentDb::builder().profile(Profile::Fo4).features(Profile::Fo4.features())
        .unit(base).unit(result).weapon(swap).weapon(veil).build().unwrap());
    let (mut sim, _) = world_with(Arc::clone(&db));
    let old = sim.spawn_def(db.key("fx_old").unwrap(), PlayerId(1), v(0, 0), AHEAD).unwrap();
    run(&mut sim, &[special(1, old, 0)], 1);
    let new = sim.units.iter().find(|u| u.def == db.key("fx_new").unwrap()).expect("replaced").id;
    (sim.specials.energy_of(new).unwrap(), sim.specials.cloak_state(new))
}

#[test]
fn a_replacement_that_resets_special_energy_does_not_keep_the_spawn_engage_cost() {
    let (energy, state) = replaced_energy(true);
    assert!(matches!(state, Some(CloakState::Engaging(_))), "the spawn engage runs: {state:?}");
    assert_eq!(energy, Fixed::from_int(200), "the pool is filled after the engage");
    // Without the key the stat transfer's fill share (80 of 100) overwrites the pool, as before.
    let (energy, _) = replaced_energy(false);
    assert!((energy.to_f32() - 160.0).abs() < 0.01, "{energy:?}");
}

#[test]
fn a_stock_nebula_decloak_waits_for_the_full_cloak_and_the_fleet_operations_one_does_not() {
    for (profile, aborts) in [(Profile::Sta2Classic, false), (Profile::Fo3, true), (Profile::Fo4, true)] {
        let (mut sim, c, _, _) = scene_in(profile, "fx_cloaker_plain", 2000);
        let db = sim.content().unwrap().clone();
        run(&mut sim, &[cloak(1, c, true)], 10);
        let mut events = Vec::new();
        sim.specials.force_decloak(&mut sim.units, &db, &mut events, vec![c]);
        let state = sim.specials.cloak_state(c);
        if aborts {
            assert!(matches!(state, Some(CloakState::Disengaging(_))), "{profile:?}: {state:?}");
        } else {
            assert!(matches!(state, Some(CloakState::Engaging(_))), "{profile:?}: the engage goes on");
            run(&mut sim, &[], 25);
            sim.specials.force_decloak(&mut sim.units, &db, &mut events, vec![c]);
            assert!(matches!(sim.specials.cloak_state(c), Some(CloakState::Disengaging(_))), "{profile:?}: fully cloaked, decloaked");
        }
    }
}

#[test]
fn every_cloak_state_keeps_a_craft_out_of_a_mine_search_in_the_armada_ii_family() {
    for (profile, engaging_hidden) in [(Profile::Sta2Classic, true), (Profile::Fo4, true), (Profile::Native, false)] {
        let (mut sim, c, _, _) = scene_in(profile, "fx_cloaker_plain", 2000);
        let db = sim.content().unwrap().clone();
        run(&mut sim, &[cloak(1, c, true)], 5);
        assert!(matches!(sim.specials.cloak_state(c), Some(CloakState::Engaging(_))), "{profile:?}");
        assert!(!sim.unit(c).unwrap().flags.contains(UnitFlags::CLOAKED), "{profile:?}: still visible");
        assert_eq!(sim.specials.hidden_from_mines(&db, sim.unit(c).unwrap()), engaging_hidden, "{profile:?}");
    }
}

#[test]
fn the_engage_switches_a_toggled_point_defence_off() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::Fo4] {
        assert!(!point_defence_on_after_engage(profile, "fx_cloaker_plain"), "{profile:?}: a stock device always does");
    }
    // Stock Armada II's toggled point defence: switched on again while engaging; from a full
    // cloak only with `cloakEnable`.
    let mut features = sta_content::fake::db().features().clone();
    features.pd_energy = true;
    let base = content_tweaked(Profile::Sta2Classic, |_| {}, |u| if u.odf == "fx_cloaker_plain" {
        u.hardpoints.push(sta_content::Hardpoint { weapon: sta_content::DefRef::new("fx_pd"), node: "hp03".into(), arc: None });
    });
    let mut b = ContentDb::builder().profile(Profile::Sta2Classic).features(features);
    for w in base.weapons().cloned() {
        b = b.weapon(w);
    }
    for u in base.units().cloned() {
        b = b.unit(u);
    }
    let db = Arc::new(b.build().unwrap());
    let (mut sim, c, _, _) = scene_with(world_with(Arc::clone(&db)), "fx_cloaker_plain", 2000);
    let def = db.unit(db.key("fx_cloaker_plain").unwrap()).unwrap();
    let slot = point_defence_slot(&db, def).expect("a toggled point defence");
    let pd = def.hardpoints.len() - 1;
    run(&mut sim, &[special(1, c, slot)], 1);
    let ev = run(&mut sim, &[cloak(1, c, true)], 1);
    assert!(ev.iter().any(|(_, e)| matches!(e, SimEvent::PointDefenceChanged { id, on: false } if *id == c)));
    run(&mut sim, &[special(1, c, slot)], 1);
    assert!(sim.weapons.pd_is_on(c, pd), "on again while engaging");
    run(&mut sim, &[special(1, c, slot)], 40);
    assert_eq!(sim.specials.cloak_state(c), Some(CloakState::Cloaked));
    assert!(!sim.weapons.pd_is_on(c, pd), "switched off by the toggle");
    run(&mut sim, &[special(1, c, slot)], 1);
    assert!(!sim.weapons.pd_is_on(c, pd), "not from a full cloak without `cloakEnable`");
}

/// Whether a toggled point defence switched on before the engage is still on one tick after it,
/// for a `cloaker` under `profile`.
fn point_defence_on_after_engage(profile: Profile, cloaker: &str) -> bool {
    let mut features = sta_content::fake::db().features().clone();
    features.pd_energy = true;
    let base = content_tweaked(profile, |_| {}, |u| if u.odf == cloaker {
        u.hardpoints.push(sta_content::Hardpoint { weapon: sta_content::DefRef::new("fx_pd"), node: "hp03".into(), arc: None });
    });
    let mut b = ContentDb::builder().profile(profile).features(features);
    for w in base.weapons().cloned() {
        b = b.weapon(w);
    }
    for u in base.units().cloned() {
        b = b.unit(u);
    }
    let db = Arc::new(b.build().unwrap());
    let (mut sim, c, _, _) = scene_with(world_with(Arc::clone(&db)), cloaker, 2000);
    let def = db.unit(db.key(cloaker).unwrap()).unwrap();
    let slot = point_defence_slot(&db, def).expect("a toggled point defence");
    let pd = def.hardpoints.len() - 1;
    run(&mut sim, &[special(1, c, slot)], 1);
    assert!(sim.weapons.pd_is_on(c, pd), "{profile:?} {cloaker}: switched on");
    run(&mut sim, &[cloak(1, c, true)], 1);
    assert!(sim.specials.cloak_state(c).is_some(), "{profile:?} {cloaker}: engaging");
    sim.weapons.pd_is_on(c, pd)
}

/// The Fleet Operations cloak switches the toggled weapons off at the engage only with
/// `disableWeapons` on (read from the hook DLLs, static).
#[test]
fn the_fleet_operations_engage_switches_toggled_weapons_off_only_with_disable_weapons() {
    for profile in FLEET_PROFILES {
        assert!(!point_defence_on_after_engage(profile, "fx_cloaker_cool"), "{profile:?}: disableWeapons = 1");
        assert!(point_defence_on_after_engage(profile, "fx_cloaker_cool_open"), "{profile:?}: disableWeapons = 0");
    }
}

/// A decloak and a script replace of the craft in the same step: the new craft takes the recloak
/// wait the decloak started, as it takes the rest of the cloak.
#[test]
fn a_replacement_in_the_decloak_step_keeps_the_recloak_wait() {
    for profile in FLEET_PROFILES {
        let db = quick_recloak(profile, 5.0);
        let (mut sim, c, _, _) = scene_with(world_with(Arc::clone(&db)), "fx_cloaker_cool", 2000);
        run(&mut sim, &[cloak(1, c, true)], 40);
        assert_eq!(sim.specials.cloak_state(c), Some(CloakState::Cloaked), "{profile:?}");
        let odf = db.key("fx_cloaker_cool").unwrap();
        let replace = Command { player: PlayerId::SCRIPT, seq: 1, kind: CommandKind::Edit(Edit::ScriptReplace { request: 7, old: c, odf }) };
        let out = sim.step(&[cloak(1, c, false), replace]);
        let new = out.events.iter().find_map(|e| match *e {
            SimEvent::ScriptSpawned { request: 7, id } => Some(id),
            _ => None,
        }).expect("replaced");
        let recloak = sim.specials.to_rec().recloak;
        assert!(recloak.iter().any(|r| r.0 == new), "{profile:?}: the new craft waits: {recloak:?}");
        assert!(!recloak.iter().any(|r| r.0 == c), "{profile:?}: nothing left on the old id");
    }
}

#[test]
fn a_latched_weapons_system_being_mended_stays_off_after_the_cloak_in_the_armada_two_family_only() {
    use crate::command::Subsystem;
    let n = crate::combat::damage::system(Subsystem::Weapons);
    for (profile, off) in [(Profile::Sta2Classic, true), (Profile::Fo4, true), (Profile::Sta1Classic, false)] {
        let db = content_tweaked(profile, |_| {}, |u| if u.odf == "fx_cloaker_plain" {
            u.system_hit_points[n] = Fixed::from_int(40);
        });
        let (mut sim, c, _, _) = scene_with(world_with(db), "fx_cloaker_plain", 3000);
        run(&mut sim, &[cloak(1, c, true)], 40);
        // Destroyed by a hit and partly mended: latched, below full damage.
        sim.subsystems.edit(c, |r| {
            r.damage[n] = Fixed::from_int(20).to_bits();
            r.set_destroyed(n, true);
        });
        run(&mut sim, &[cloak(1, c, false)], 40);
        assert_eq!(sim.specials.cloak_state(c), None, "{profile:?}");
        assert_eq!(sim.unit(c).unwrap().flags.contains(UnitFlags::WEAPONS_OFF), off, "{profile:?}");
    }
}

#[test]
fn a_phased_craft_takes_no_script_system_damage_in_the_armada_two_family() {
    use crate::command::Subsystem;
    let n = crate::combat::damage::system(Subsystem::Sensors);
    for (odf, taken) in [("fx_cloaker_phase", false), ("fx_cloaker_plain", true)] {
        let db = content_tweaked(Profile::Sta2Classic, |_| {}, |u| if u.odf == odf {
            u.system_hit_points[n] = Fixed::from_int(40);
        });
        let (mut sim, c, _, _) = scene_with(world_with(db), odf, 3000);
        run(&mut sim, &[cloak(1, c, true)], 40);
        let hull = sim.unit(c).unwrap().hull[0];
        assert!(sim.apply_edit(PlayerId::SCRIPT, &Edit::SubsystemDamage(c, Subsystem::Sensors, Fixed::from_int(60))));
        assert_eq!(sim.subsystems.get(c).is_some_and(|r| r.damage[n] > 0), taken, "{odf}: system damage");
        assert_eq!(sim.unit(c).unwrap().hull[0] < hull, taken, "{odf}: the rest on the hull");
    }
}
