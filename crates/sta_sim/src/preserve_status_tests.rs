//! `preserveStatus`: the weapon state a replacement, a rank-up and `Entity:replace` carry to the
//! new class's equivalent weapons (read from the Fleet Operations hooks, static). Invented names
//! and values.

use std::sync::Arc;

use sta_content::def::StatusMatch;
use sta_content::{ContentDb, DefRef, Hardpoint, MapDef, Profile, UnitDef, WeaponDef, WeaponKind};
use sta_core::{EntityId, PlayerId, TeamId, Vec3};

use super::Mount;
use crate::Sim;
use crate::command::Edit;
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};

const OWNER: PlayerId = PlayerId(1);

fn weapon(odf: &str, preserve: bool, kind: &str, slot: i64, ordnance: Option<&str>, affector: Option<i64>) -> WeaponDef {
    let mut w = WeaponDef::new(odf, kind, WeaponKind::Beam);
    w.preserve_status = preserve;
    w.status_match = StatusMatch { weapon_type: kind.into(), button_slot: slot, ordnance: ordnance.map(str::to_owned), affector_type: affector };
    w
}

/// `w` with a first wait of 500 ticks.
fn slow(mut w: WeaponDef) -> WeaponDef {
    w.refire = 500;
    w.initial_shot_delay_modifier = Some(sta_core::Fixed::ONE);
    w
}

fn replacer(odf: &str, children: usize) -> WeaponDef {
    let raw = sta_odf::resolve(odf, &mut |_| Some(format!(
        "classLabel = replaceweapon\nreplacement0Class0 = rx_two\nconcurrentChilds = {children}\nreplacementKeepOwner = 1\n"
    ))).unwrap();
    let mut w = weapon(odf, true, "replaceweapon", 3, None, None);
    w.replace = sta_content::lifecycle::replace_def(&raw);
    w
}

/// Each class is a craft with the given weapons on hardpoints 0, 1, ...
fn content(profile: Profile, classes: &[(&str, &[&str])]) -> Arc<ContentDb> {
    let weapons = [
        weapon("rx_beam", true, "beamweapon", 0, Some("rx_ray"), None),
        weapon("rx_beam_kept", false, "beamweapon", 0, Some("rx_ray"), None),
        weapon("rx_beam_twin", true, "beamweapon", 0, Some("rx_ray"), None),
        weapon("rx_beam_slot", false, "beamweapon", 1, Some("rx_ray"), None),
        weapon("rx_beam_other", false, "beamweapon", 0, Some("rx_glow"), None),
        slow(weapon("rx_beam_slow", false, "beamweapon", 7, Some("rx_glow"), None)),
        weapon("rx_beam_bare", false, "beamweapon", 0, None, None),
        weapon("rx_field", true, "rangedobjectaffector", 0, None, Some(2)),
        weapon("rx_field_twin", false, "rangedobjectaffector", 5, Some("rx_glow"), Some(2)),
        weapon("rx_field_other", false, "rangedobjectaffector", 0, None, Some(3)),
        replacer("rx_spawner", 3),
        replacer("rx_spawner_small", 2),
    ];
    let mut b = ContentDb::builder().profile(profile).features(profile.features());
    for w in weapons {
        b = b.weapon(w);
    }
    for (odf, mounts) in classes {
        let mut u = UnitDef::new(odf, "craft");
        u.hull = sta_core::Fixed::from_int(100);
        for (i, w) in mounts.iter().enumerate() {
            u.hardpoints.push(Hardpoint { weapon: DefRef::new(*w), node: format!("hp{i:02}"), arc: None });
        }
        b = b.unit(u);
    }
    Arc::new(b.build().unwrap())
}

fn world(db: &Arc<ContentDb>) -> Sim {
    Sim::from_setup(&GameSetup {
        seed: 3, content: db.clone(), map: Arc::new(MapDef::empty()),
        players: vec![PlayerSetup { id: OWNER, team: TeamId(1), race: "rx".into(), control: Control::Idle }],
        options: GameOptions::default(),
    })
}

fn spawn(sim: &mut Sim, db: &ContentDb, odf: &str) -> EntityId {
    sim.spawn_def(db.key(odf).unwrap(), OWNER, Vec3::ZERO, (sta_core::Fixed::ZERO, sta_core::Fixed::ONE)).unwrap()
}

/// Hardpoint `index` of `id` may fire again `delay` ticks from now.
fn reload(sim: &mut Sim, db: &ContentDb, id: EntityId, index: usize, delay: u64) {
    let count = db.unit(sim.units.get(id).unwrap().def).unwrap().hardpoints.len();
    sim.weapons.delay_mount(sim.clock, id, count, index, delay);
}

/// `Entity:replace` of `old` by `odf`; the new unit.
fn script_replace(sim: &mut Sim, db: &ContentDb, old: EntityId, odf: &str) -> EntityId {
    assert!(sim.apply_edit(PlayerId::SCRIPT, &Edit::ScriptReplace { request: 4, old, odf: db.key(odf).unwrap() }));
    sim.units.iter().map(|u| u.id).max().unwrap()
}

/// The new class's ready ticks per hardpoint after replacing an old class whose hardpoints wait
/// 100, 200, ... ticks.
fn carried(profile: Profile, old: &[&str], new: &[&str]) -> Vec<Option<u64>> {
    let db = content(profile, &[("rx_one", old), ("rx_two", new)]);
    let mut sim = world(&db);
    let id = spawn(&mut sim, &db, "rx_one");
    for i in 0..old.len() {
        reload(&mut sim, &db, id, i, 100 * (i as u64 + 1));
    }
    let base = sim.clock;
    let new_id = script_replace(&mut sim, &db, id, "rx_two");
    (0..new.len()).map(|i| sim.weapons.mount_ready(new_id, i).filter(|&t| t > base).map(|t| t - base)).collect()
}

#[test]
fn an_equivalent_weapon_takes_the_old_shot_timer() {
    // Another ODF with the same weapon type, buttonSlot and ordnance is equivalent.
    assert_eq!(carried(Profile::Fo4, &["rx_beam"], &["rx_beam_kept"]), [Some(100)]);
    assert_eq!(carried(Profile::Fo4, &["rx_beam"], &["rx_beam"]), [Some(100)]);
}

#[test]
fn a_different_button_slot_or_ordnance_is_no_equivalent() {
    assert_eq!(carried(Profile::Fo4, &["rx_beam"], &["rx_beam_slot", "rx_beam_other", "rx_beam_bare"]), [None, None, None]);
}

#[test]
fn ranged_object_affectors_match_on_affector_type_alone() {
    assert_eq!(carried(Profile::Fo4, &["rx_field"], &["rx_field_twin", "rx_field_other", "rx_beam_bare"]), [Some(100), None, None]);
}

#[test]
fn only_the_old_weapons_flag_counts() {
    // The old weapon does not preserve, the new one does: nothing is carried.
    assert_eq!(carried(Profile::Fo4, &["rx_beam_kept"], &["rx_beam"]), [None]);
}

#[test]
fn one_old_weapon_reaches_every_equivalent_and_the_last_old_one_wins() {
    assert_eq!(carried(Profile::Fo4, &["rx_beam"], &["rx_beam_kept", "rx_beam_bare", "rx_beam_twin"]), [Some(100), None, Some(100)]);
    assert_eq!(carried(Profile::Fo4, &["rx_beam", "rx_beam_twin"], &["rx_beam_kept"]), [Some(200)]);
}

#[test]
fn the_three_x_and_evolution_hooks_share_the_rule_and_others_have_none() {
    for profile in [Profile::Fo3, Profile::FleetOps4] {
        assert_eq!(carried(profile, &["rx_beam"], &["rx_beam_kept"]), [Some(100)], "{profile:?}");
    }
    // Stock Armada II and Native: no `Entity:replace`, and no copy on a rank-up either.
    for profile in [Profile::Sta2Classic, Profile::Native] {
        let db = content(profile, &[("rx_one", &["rx_beam"]), ("rx_two", &["rx_beam_kept"])]);
        let mut sim = world(&db);
        let id = spawn(&mut sim, &db, "rx_one");
        reload(&mut sim, &db, id, 0, 100);
        assert!(!sim.apply_edit(PlayerId::SCRIPT, &Edit::ScriptReplace { request: 4, old: id, odf: db.key("rx_two").unwrap() }), "{profile:?}");
        let base = sim.clock;
        let new = sim.promote_vessel(&db, id, db.key("rx_two").unwrap()).unwrap();
        assert!(sim.weapons.mount_ready(new, 0).is_none_or(|t| t <= base), "{profile:?}");
    }
}

#[test]
fn a_rank_up_carries_by_the_same_rule() {
    let db = content(Profile::Fo4, &[("rx_one", &["rx_beam", "rx_beam_kept"]), ("rx_two", &["rx_beam_kept", "rx_beam_slot"])]);
    let mut sim = world(&db);
    let id = spawn(&mut sim, &db, "rx_one");
    reload(&mut sim, &db, id, 0, 100);
    reload(&mut sim, &db, id, 1, 300);
    let base = sim.clock;
    let new = sim.promote_vessel(&db, id, db.key("rx_two").unwrap()).unwrap();
    // The new hardpoint 0 matches by type, slot and ordnance (not by ODF); the old hardpoint 1 does not preserve.
    assert_eq!(sim.weapons.mount_ready(new, 0), Some(base + 100));
    assert!(sim.weapons.mount_ready(new, 1).is_none_or(|t| t <= base));
}

#[test]
fn a_cannon_carries_its_timer_but_restarts_its_delay_cycle() {
    let db = content(Profile::Fo4, &[("rx_one", &["rx_beam"]), ("rx_two", &["rx_beam"])]);
    let mut sim = world(&db);
    let id = spawn(&mut sim, &db, "rx_one");
    reload(&mut sim, &db, id, 0, 100);
    sim.weapons.set_cannon_progress(id, 0, 2);
    let base = sim.clock;
    let new = script_replace(&mut sim, &db, id, "rx_two");
    assert_eq!(sim.weapons.mount_ready(new, 0), Some(base + 100));
    assert!(sim.weapons.cannon_progress_rec().iter().all(|&((unit, _), _)| unit != new), "the cycle starts at its first delay");
}

#[test]
fn a_replacement_weapon_carries_its_timer_and_child_slots_up_to_the_smaller_cap() {
    let db = content(Profile::Fo4, &[("rx_one", &["rx_spawner"]), ("rx_two", &["rx_spawner_small"]), ("rx_child", &[])]);
    let mut sim = world(&db);
    let id = spawn(&mut sim, &db, "rx_one");
    let children: Vec<EntityId> = (0..3).map(|_| spawn(&mut sim, &db, "rx_child")).collect();
    let ready = sim.clock + 50;
    // Slot 0 is free: the slots keep their places, so only the child in slot 1 fits the new cap of 2.
    sim.replacements.set_mount(id, 0, Mount { ready, children: vec![None, Some(children[0]), Some(children[1])], ..Default::default() });
    let new = script_replace(&mut sim, &db, id, "rx_two");
    let mount = sim.replacements.mount(new, 0).expect("the carried mount");
    assert_eq!((mount.ready, mount.children.as_slice()), (ready, &[None, Some(children[0])][..]));
    // The replacement link keeps the carried mount.
    assert_eq!(sim.replacements.actors.get(new).and_then(|a| a.parent), db.key("rx_one"));
    // A child that is gone frees its slot in place.
    sim.replacements.remove(children[0]);
    assert_eq!(sim.replacements.mount(new, 0).unwrap().children, [None, None]);
}

#[test]
fn a_child_that_changed_owner_frees_its_slot_before_the_copy() {
    let db = content(Profile::Fo4, &[("rx_one", &["rx_spawner"]), ("rx_two", &["rx_spawner"]), ("rx_child", &[])]);
    let mut sim = world(&db);
    let id = spawn(&mut sim, &db, "rx_one");
    let kept = spawn(&mut sim, &db, "rx_child");
    let lost = spawn(&mut sim, &db, "rx_child");
    sim.units.get_mut(lost).unwrap().owner = PlayerId(2);
    sim.replacements.set_mount(id, 0, Mount { ready: 0, children: vec![Some(lost), Some(kept)], ..Default::default() });
    let new = script_replace(&mut sim, &db, id, "rx_two");
    assert_eq!(sim.replacements.mount(new, 0).unwrap().children, [None, Some(kept), None]);
}

#[test]
fn a_ready_old_weapon_makes_the_new_one_ready_over_its_initial_delay() {
    let db = content(Profile::Fo4, &[("rx_one", &["rx_beam"]), ("rx_two", &["rx_beam_kept"])]);
    let mut sim = world(&db);
    let old = spawn(&mut sim, &db, "rx_one");
    let new = spawn(&mut sim, &db, "rx_two");
    // The new weapon's own initial delay, and an old weapon with no timer at all.
    reload(&mut sim, &db, new, 0, 80);
    let source = sim.units.get(old).unwrap().clone();
    sim.copy_preserved_weapons(&db, &source, new);
    assert_eq!(sim.weapons.mount_ready(new, 0), Some(0));
}

#[test]
fn a_carried_timer_survives_save_and_load() {
    let db = content(Profile::Fo4, &[("rx_one", &["rx_beam"]), ("rx_two", &["rx_beam_kept"])]);
    let mut sim = world(&db);
    let id = spawn(&mut sim, &db, "rx_one");
    reload(&mut sim, &db, id, 0, 100);
    let new = script_replace(&mut sim, &db, id, "rx_two");
    let loaded = Sim::from_snapshot(&sim.snapshot(), Some(db.clone())).unwrap();
    assert_eq!(loaded.weapons.mount_ready(new, 0), sim.weapons.mount_ready(new, 0));
    assert_eq!(loaded.digest(), sim.digest());
}

#[test]
fn an_unmatched_weapon_keeps_its_own_state() {
    let db = content(Profile::Fo4, &[("rx_one", &["rx_beam"]), ("rx_two", &["rx_beam_other"])]);
    let mut sim = world(&db);
    let id = spawn(&mut sim, &db, "rx_one");
    reload(&mut sim, &db, id, 0, 100);
    let new = script_replace(&mut sim, &db, id, "rx_two");
    reload(&mut sim, &db, new, 0, 7);
    assert_eq!(sim.weapons.mount_ready(new, 0), Some(sim.clock + 7));
}

#[test]
fn a_ready_old_special_clears_the_new_specials_recharge() {
    let mut specials = crate::specials::Specials::default();
    let (old, new) = (EntityId(1), EntityId(2));
    specials.a2_cooling_rows().push((new, 0, 90));
    specials.copy_preserved_a2(old, new, 0, 0);
    assert!(specials.a2_cooling_rows().is_empty(), "the ready old special clears the new row");
    specials.a2_cooling_rows().push((old, 0, 40));
    specials.copy_preserved_a2(old, new, 0, 0);
    assert_eq!(specials.a2_cooling_rows().as_slice(), [(old, 0, 40), (new, 0, 40)]);
}

#[test]
fn a_restored_mount_with_more_child_slots_than_its_cap_is_refused() {
    let db = content(Profile::Fo4, &[("rx_one", &["rx_spawner_small"])]);
    let mut sim = world(&db);
    let id = spawn(&mut sim, &db, "rx_one");
    sim.replacements.set_mount(id, 0, Mount { ready: 0, children: vec![None; 2], ..Default::default() });
    assert!(super::Replacements::restore(sim.replacements.record(), &sim.units, Some(&db)).is_some());
    sim.replacements.set_mount(id, 0, Mount { ready: 0, children: vec![None; 3], ..Default::default() });
    assert!(super::Replacements::restore(sim.replacements.record(), &sim.units, Some(&db)).is_none());
}

/// The new craft's weapons are built, on their own first waits, before the old ones' state is copied: a weapon with
/// no equivalent on the old craft keeps its own.
#[test]
fn an_unmatched_weapon_beside_a_matched_one_keeps_its_first_wait() {
    for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let db = content(profile, &[("rx_one", &["rx_beam"]), ("rx_two", &["rx_beam_kept", "rx_beam_slow"])]);
        let mut sim = world(&db);
        let id = spawn(&mut sim, &db, "rx_one");
        reload(&mut sim, &db, id, 0, 100);
        let (carried, now) = (sim.weapons.mount_ready(id, 0), sim.clock);
        let new = script_replace(&mut sim, &db, id, "rx_two");
        assert_eq!(sim.weapons.mount_ready(new, 0), carried, "{profile:?}: carried");
        assert!(sim.weapons.mount_ready(new, 1).unwrap() >= now + 500, "{profile:?}: its own first wait");
    }
}
