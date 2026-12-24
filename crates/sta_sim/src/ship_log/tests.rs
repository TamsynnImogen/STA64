//! Class names here are invented.

use std::sync::Arc;

use sta_content::{ContentDb, DefRef, Hardpoint, MapDef, Profile, UnitDef, WeaponDef, WeaponKind, def::LogOrigin};

use super::rules::{ShipLogRules, Successor};
use crate::command::{Command, CommandKind, Edit, Order, Target};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::view::RefitRecord;
use crate::{EntityId, Fixed, PlayerId, Sim, SimEvent, TeamId, Vec3, WorldSource};

const OWNER: PlayerId = PlayerId(1);
const HOOKS: [Profile; 3] = [Profile::Fo3, Profile::FleetOps4, Profile::Fo4];

fn class(odf: &str, label: &str, weapon: Option<&str>) -> UnitDef {
    let mut def = UnitDef::new(odf, label);
    def.hull = Fixed::from_int(100);
    def.special_energy_max = Fixed::from_int(100);
    def.hardpoints = weapon.iter().map(|w| Hardpoint { weapon: DefRef::new(*w), node: "hp01".into(), arc: None }).collect();
    def
}

/// `sl_first` turns into `results[0]`, and `sl_second` into `sl_third`; both weapons have `odf`.
fn world(profile: Profile, odf: &str, results: &[&str], keeps_entry: bool, origin: LogOrigin) -> (Arc<ContentDb>, Sim) {
    let mut b = ContentDb::builder().profile(profile).features(profile.features())
        .unit(class("sl_first", "craft", Some("sl_swap_1")))
        .unit(class("sl_second", "craft", Some("sl_swap_2")))
        .unit(class("sl_third", "craft", None))
        .unit(class("sl_yard", "shipyard", None))
        .unit(class("sl_cloud", "nebula", None));
    for (name, results) in [("sl_swap_1", results), ("sl_swap_2", &["sl_third"])] {
        let classes: String = results.iter().enumerate().map(|(i, r)| format!("replacement0Class{i} = {r}\n")).collect();
        let raw = sta_odf::resolve(name, &mut |_| Some(format!("classLabel = replaceweapon\n{classes}{odf}"))).unwrap();
        let mut weapon = WeaponDef::new(name, "replaceweapon", WeaponKind::Beam);
        weapon.replace = sta_content::lifecycle::replace_def(&raw);
        weapon.replacement_keeps_log = keeps_entry;
        weapon.replacement_log_creation = origin;
        b = b.weapon(weapon);
    }
    let db = Arc::new(b.build().unwrap());
    let sim = Sim::from_setup(&GameSetup {
        seed: 7,
        map: Arc::new(MapDef::empty()),
        content: db.clone(),
        players: vec![PlayerSetup { id: OWNER, team: TeamId(1), race: "test".into(), control: Control::Human }],
        options: GameOptions::default(),
    });
    (db, sim)
}

fn swap(sim: &mut Sim, id: EntityId) -> Vec<RefitRecord> {
    let before = sim.view().refit_log.len();
    let kind = CommandKind::Order(Order::Special { units: vec![id], slot: 0, target: Target::None });
    sim.step(&[Command { player: OWNER, seq: 0, kind }]);
    sim.view().refit_log[before..].to_vec()
}

fn spawn(db: &ContentDb, sim: &mut Sim, odf: &str) -> EntityId {
    sim.spawn_def(db.key(odf).unwrap(), OWNER, Vec3::ZERO, (Fixed::ZERO, Fixed::ONE)).unwrap()
}

#[test]
fn the_fleet_operations_hooks_keep_the_log_links() {
    let recorded: Vec<_> = Profile::ALL.into_iter().filter(|&p| ShipLogRules::of(p).successor == Successor::Recorded).collect();
    assert_eq!(recorded.len(), HOOKS.len());
    assert!(HOOKS.iter().all(|p| recorded.contains(p)));
}

#[test]
fn an_entry_goes_on_through_two_swaps_with_its_first_class_and_no_origin() {
    for profile in HOOKS {
        let (db, mut sim) = world(profile, "", &["sl_second"], true, LogOrigin::Fused);
        let first = spawn(&db, &mut sim, "sl_first");
        let second = swap(&mut sim, first)[0];
        let third = swap(&mut sim, second.vessel)[0];
        for (row, class) in [(second, "sl_second"), (third, "sl_third")] {
            assert_eq!((row.log_id, db.name(row.entry)), (first, Some("sl_first")), "{profile:?}");
            assert_eq!((db.name(row.definition), row.origin), (Some(class), LogOrigin::Built), "{profile:?}: the type is not used");
        }
        assert_eq!(third.source, second.vessel);
    }
}

#[test]
fn only_the_first_result_goes_on_and_the_others_open_entries_with_their_origin() {
    for profile in HOOKS {
        let (db, mut sim) = world(profile, "", &["sl_second", "sl_third"], true, LogOrigin::Fused);
        let first = spawn(&db, &mut sim, "sl_first");
        let rows = swap(&mut sim, first);
        assert_eq!(rows.iter().map(|r| (r.log_id == first, r.origin)).collect::<Vec<_>>(),
            [(true, LogOrigin::Built), (false, LogOrigin::Fused)], "{profile:?}");
        assert_eq!((rows[1].log_id, rows[1].entry), (rows[1].vessel, rows[1].definition));
    }
}

#[test]
fn a_registered_successor_has_an_entry_of_its_own_through_a_save() {
    for profile in HOOKS {
        for origin in [LogOrigin::Built, LogOrigin::Evolved, LogOrigin::Fused, LogOrigin::Separated, LogOrigin::Taken, LogOrigin::Assimilated] {
            let (db, mut sim) = world(profile, "", &["sl_second"], false, origin);
            let first = spawn(&db, &mut sim, "sl_first");
            let row = swap(&mut sim, first)[0];
            assert_eq!((row.log_id, row.origin), (row.vessel, origin), "{profile:?}");
            let back = Sim::from_snapshot(&sim.snapshot(), Some(db)).unwrap();
            assert_eq!(back.view().refit_log, [row]);
            assert_eq!(back.digest(), sim.digest());
        }
    }
}

#[test]
fn two_origins_give_two_digests() {
    let digest = |origin| {
        let (db, mut sim) = world(Profile::Fo4, "", &["sl_second"], false, LogOrigin::Built);
        let first = spawn(&db, &mut sim, "sl_first");
        swap(&mut sim, first);
        sim.fleet_ops4.rules.refit_log.values_mut().for_each(|row| row.origin = origin);
        sim.digest()
    };
    assert_ne!(digest(LogOrigin::Fused), digest(LogOrigin::Separated));
}

#[test]
fn a_station_goes_on_and_an_object_without_an_entry_is_not_recorded() {
    for profile in HOOKS {
        let (db, mut sim) = world(profile, "", &["sl_yard"], true, LogOrigin::Built);
        let first = spawn(&db, &mut sim, "sl_first");
        assert_eq!(swap(&mut sim, first)[0].log_id, first, "{profile:?}: a station is craft in the engine");
        let (db, mut sim) = world(profile, "", &["sl_cloud"], true, LogOrigin::Built);
        let first = spawn(&db, &mut sim, "sl_first");
        assert!(swap(&mut sim, first).is_empty(), "{profile:?}");
        assert!(!sim.units.contains(first), "{profile:?}: replaced all the same");
    }
}

#[test]
fn a_kept_owner_and_its_offspring_share_the_entry() {
    for profile in HOOKS {
        let (db, mut sim) = world(profile, "replacementKeepOwner = 1\n", &["sl_third"], true, LogOrigin::Built);
        let first = spawn(&db, &mut sim, "sl_first");
        assert_eq!(swap(&mut sim, first)[0].log_id, first, "{profile:?}");
        assert!(sim.units.contains(first));
    }
}

#[test]
fn a_promoted_ship_and_a_scripted_swap_go_on() {
    for profile in HOOKS {
        let (db, mut sim) = world(profile, "", &["sl_second"], false, LogOrigin::Built);
        let first = spawn(&db, &mut sim, "sl_first");
        let promoted = sim.promote_vessel(&db, first, db.key("sl_second").unwrap()).unwrap();
        assert!(sim.script_replace(1, promoted, db.key("sl_third").unwrap()));
        let rows = sim.view().refit_log.clone();
        assert_eq!(rows.iter().map(|r| r.log_id).collect::<Vec<_>>(), [first, first], "{profile:?}");
    }
    // Stock Armada II has neither; a class change on capture leaves no row in its saves.
    let (db, mut sim) = world(Profile::Sta2Classic, "", &["sl_second"], false, LogOrigin::Built);
    let first = spawn(&db, &mut sim, "sl_first");
    assert!(sim.swap_owner_class(&db, first, db.key("sl_second").unwrap()).is_some());
    assert!(sim.view().refit_log.is_empty());
}

#[test]
fn a_scripted_swap_goes_on_from_and_to_a_station_but_not_from_an_object_without_an_entry() {
    for profile in HOOKS {
        for (old, new, goes_on) in [("sl_yard", "sl_yard", true), ("sl_yard", "sl_third", true), ("sl_third", "sl_yard", true), ("sl_cloud", "sl_third", false)] {
            let (db, mut sim) = world(profile, "", &["sl_second"], false, LogOrigin::Built);
            let first = spawn(&db, &mut sim, old);
            assert!(sim.script_replace(1, first, db.key(new).unwrap()));
            let [row] = sim.view().refit_log[..] else { panic!("{profile:?}: {old} to {new}") };
            assert_eq!(row.log_id, if goes_on { first } else { row.vessel }, "{profile:?}: {old} to {new}");
        }
    }
}

#[test]
fn a_ship_that_dies_in_the_tick_of_the_swap_leaves_no_row() {
    let (db, mut sim) = world(Profile::Fo4, "", &["sl_second"], true, LogOrigin::Built);
    let first = spawn(&db, &mut sim, "sl_first");
    let order = CommandKind::Order(Order::Special { units: vec![first], slot: 0, target: Target::None });
    let out = sim.step(&[
        Command { player: PlayerId::BENCH, seq: 0, kind: CommandKind::Edit(Edit::Kill(first)) },
        Command { player: OWNER, seq: 1, kind: order },
    ]);
    assert!(out.events.iter().any(|e| matches!(e, SimEvent::Destroyed { id, .. } | SimEvent::Dying { id, .. } if *id == first)));
    assert!(sim.view().refit_log.is_empty(), "it was lost, not replaced");
}
