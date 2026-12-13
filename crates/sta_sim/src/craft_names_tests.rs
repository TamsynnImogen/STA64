//! `possibleCraftNames` drawn by the simulation: the draw, the first-unused rule, heroes, the
//! suffix and its counter, snapshots and replays. Class and name strings here are invented.

use std::sync::Arc;

use sta_content::{ContentDb, MapDef, UnitDef};

use crate::command::{Command, CommandKind, Edit};
use crate::craft_names::CraftName;
use crate::setup::{GameOptions, GameSetup};
use crate::{ContentKey, EntityId, Fixed, PlayerId, Sim, Vec3, WorldSource};

const AHEAD: (Fixed, Fixed) = (Fixed::ZERO, Fixed::ONE);

fn class(name: &str, names: &[&str], hero: bool) -> UnitDef {
    let mut def = UnitDef::new(name, "craft");
    def.race = "fx".into();
    def.hull = Fixed::from_int(100);
    def.stats.possible_craft_names = names.iter().map(|n| (*n).to_owned()).collect();
    def.stats.is_hero = hero.then_some(true);
    def
}

fn db() -> Arc<ContentDb> {
    let fake = sta_content::fake::db();
    let extra = [
        class("nm_pair", &["Aster", "Birch"], false),
        class("nm_solo", &["Cedar"], false),
        class("nm_hero", &["Dune", "Ember"], true),
        class("nm_solo_hero", &["Fern"], true),
        class("nm_gappy", &["", "Gale", "", "Heath"], false),
        class("nm_plain", &[], false),
    ];
    let mut b = ContentDb::builder().profile(fake.profile()).features(fake.features().clone());
    for w in fake.weapons().cloned() {
        b = b.weapon(w);
    }
    for u in fake.units().cloned().chain(extra) {
        b = b.unit(u);
    }
    Arc::new(b.build().expect("fixture is consistent"))
}

fn sim_with(seed: u64, db: &Arc<ContentDb>) -> Sim {
    Sim::from_setup(&GameSetup {
        seed,
        map: Arc::new(MapDef::empty()),
        content: Arc::clone(db),
        players: Vec::new(),
        options: GameOptions::default(),
    })
}

fn spawn(sim: &mut Sim, db: &ContentDb, class: &str, player: u8) -> EntityId {
    sim.spawn_def(db.key(class).unwrap(), PlayerId(player), Vec3::ZERO, AHEAD).unwrap()
}

fn drawn(sim: &mut Sim, db: &ContentDb, class: &str, player: u8) -> CraftName {
    let id = spawn(sim, db, class, player);
    name_of(sim, id).unwrap()
}

fn name_of(sim: &Sim, id: EntityId) -> Option<CraftName> {
    sim.craft_names.iter().find(|(i, _)| *i == id).map(|(_, n)| n)
}

#[test]
fn the_draw_comes_from_the_sim_random_sequence() {
    let db = db();
    let mut sim = sim_with(5, &db);
    let before = sim.rng.clone().next_u64();
    spawn(&mut sim, &db, "nm_plain", 0);
    assert_eq!(sim.rng.clone().next_u64(), before, "a class without names draws nothing");
    let id = spawn(&mut sim, &db, "nm_pair", 0);
    assert_ne!(sim.rng.clone().next_u64(), before, "a class with names consumes the sequence");
    let again = {
        let mut sim = sim_with(5, &db);
        spawn(&mut sim, &db, "nm_plain", 0);
        let id = spawn(&mut sim, &db, "nm_pair", 0);
        name_of(&sim, id)
    };
    assert_eq!(name_of(&sim, id), again, "the same seed draws the same name");
    assert!((0..16).map(|seed| {
        let mut sim = sim_with(seed, &db);
        let id = spawn(&mut sim, &db, "nm_pair", 0);
        name_of(&sim, id).unwrap().row
    }).collect::<std::collections::BTreeSet<_>>().len() == 2, "the seed picks among the rows");
}

#[test]
fn a_drawn_name_in_use_gives_way_to_the_first_unused_one() {
    let db = db();
    for seed in 0..64 {
        let mut sim = sim_with(seed, &db);
        let a = drawn(&mut sim, &db, "nm_pair", 0);
        let b = drawn(&mut sim, &db, "nm_pair", 0);
        assert_ne!(a.row, b.row, "seed {seed}: two craft of a two-name class carry both names");
        assert_eq!((a.repeat, b.repeat), (0, 0), "seed {seed}: no suffix while a name is free");
    }
}

#[test]
fn a_hero_keeps_the_draw_even_when_the_name_is_in_use() {
    let db = db();
    let shared = (0..64).filter(|&seed| {
        let mut sim = sim_with(seed, &db);
        let a = drawn(&mut sim, &db, "nm_hero", 0);
        let b = drawn(&mut sim, &db, "nm_hero", 0);
        a.row == b.row && b.repeat == 1
    }).count();
    assert!(shared > 0, "some seed draws the same name twice and the hero keeps it, with a suffix");
}

#[test]
fn a_name_used_again_takes_a_letter_suffix_that_wraps_after_z() {
    let db = db();
    let mut sim = sim_with(1, &db);
    let ids: Vec<_> = (0..29).map(|_| spawn(&mut sim, &db, "nm_solo", 0)).collect();
    let names: Vec<_> = ids.iter().map(|&id| name_of(&sim, id).unwrap()).collect();
    assert!(names.iter().all(|n| n.row == 0));
    assert_eq!(names.iter().map(|n| n.repeat).collect::<Vec<_>>(), (0..29).collect::<Vec<_>>());
    let shown: Vec<_> = names.iter().map(|n| n.display("Cedar")).collect();
    assert_eq!(&shown[..3], ["Cedar", "Cedar-A", "Cedar-B"]);
    assert_eq!((shown[26].as_str(), shown[27].as_str(), shown[28].as_str()), ("Cedar-Z", "Cedar-A", "Cedar-B"));
}

#[test]
fn the_counter_counts_live_craft_of_the_class_across_every_seat() {
    let db = db();
    let mut sim = sim_with(2, &db);
    let first = spawn(&mut sim, &db, "nm_solo", 0);
    let second = spawn(&mut sim, &db, "nm_solo", 1);
    assert_eq!(name_of(&sim, second).unwrap().repeat, 1, "another seat's craft counts");
    assert!(sim.despawn(first, None));
    assert!(name_of(&sim, first).is_none(), "a removed craft keeps no name");
    let third = spawn(&mut sim, &db, "nm_solo", 0);
    assert_eq!(name_of(&sim, third).unwrap().repeat, 1, "one live carrier remains");
    assert!(sim.despawn(second, None) && sim.despawn(third, None));
    let fourth = spawn(&mut sim, &db, "nm_solo", 0);
    assert_eq!(name_of(&sim, fourth).unwrap().repeat, 0, "a name nobody carries is unused again");
    let other_class = spawn(&mut sim, &db, "nm_solo_hero", 0);
    assert_eq!(name_of(&sim, other_class).unwrap().repeat, 0, "counters belong to the class");
}

#[test]
fn blank_rows_are_drawn_and_searched_like_any_other_row() {
    let db = db();
    let rows: std::collections::BTreeSet<_> = (0..64).map(|seed| {
        let mut sim = sim_with(seed, &db);
        drawn(&mut sim, &db, "nm_gappy", 0).row
    }).collect();
    assert_eq!(rows, [0, 1, 2, 3].into(), "the draw is over every row, the blank ones included");
    for seed in 0..16 {
        let mut sim = sim_with(seed, &db);
        let mut taken: Vec<_> = (0..4).map(|_| drawn(&mut sim, &db, "nm_gappy", 0)).collect();
        assert!(taken.iter().all(|n| n.repeat == 0), "seed {seed}: four craft take the four rows");
        taken.sort_by_key(|n| n.row);
        assert_eq!(taken.iter().map(|n| n.row).collect::<Vec<_>>(), [0, 1, 2, 3], "seed {seed}");
    }
}

#[test]
fn a_craft_made_during_a_tick_is_named_by_the_end_of_it_in_id_order() {
    let db = db();
    let mut sim = sim_with(3, &db);
    let spawn_cmd = |seq, odf: &str| Command {
        player: PlayerId::BENCH,
        seq,
        kind: CommandKind::Edit(Edit::Spawn { odf: db.key(odf).unwrap(), player: PlayerId(0), pos: Vec3::ZERO, heading: AHEAD }),
    };
    let out = sim.step(&[spawn_cmd(1, "nm_pair"), spawn_cmd(2, "nm_pair")]);
    let named: Vec<_> = out.view.craft_names.iter().map(|(id, n)| (*id, n.row)).collect();
    assert_eq!(named.len(), 2);
    assert!(named[0].0 < named[1].0);
    assert_ne!(named[0].1, named[1].1, "the second craft took the unused name");
}

#[test]
fn names_survive_a_snapshot_and_the_counters_come_back_with_them() {
    let db = db();
    let mut sim = sim_with(4, &db);
    for _ in 0..3 {
        spawn(&mut sim, &db, "nm_solo", 0);
        spawn(&mut sim, &db, "nm_pair", 1);
    }
    let mut loaded = Sim::from_snapshot(&sim.snapshot(), Some(Arc::clone(&db))).unwrap();
    assert_eq!(loaded.craft_names.rows(), sim.craft_names.rows());
    assert_eq!(loaded.digest(), sim.digest());
    let a = spawn(&mut sim, &db, "nm_solo", 0);
    let b = spawn(&mut loaded, &db, "nm_solo", 0);
    assert_eq!(name_of(&sim, a), name_of(&loaded, b));
    assert_eq!(name_of(&loaded, b).unwrap().repeat, 3, "the loaded counter counted the three live craft");
    assert_eq!(loaded.digest(), sim.digest());
}

#[test]
fn a_name_row_its_class_cannot_carry_is_refused() {
    use crate::craft_names::CraftNames;
    let class = |_| Some((ContentKey(1), vec!["only".to_owned(), String::new()]));
    let rows = |row| vec![(EntityId(1), CraftName { row, repeat: 0 })];
    assert!(CraftNames::from_rows(rows(0), 2, class).is_some());
    assert!(CraftNames::from_rows(rows(1), 2, class).is_some(), "a blank row is a row");
    assert!(CraftNames::from_rows(rows(2), 2, class).is_none(), "past the end of the list");
    assert!(CraftNames::from_rows(rows(0), 2, |_| None).is_none(), "no such unit or class");
}

#[test]
fn identical_games_assign_identical_names_and_digests() {
    let db = db();
    let play = || {
        let mut sim = sim_with(9, &db);
        for class in ["nm_pair", "nm_hero", "nm_solo", "nm_pair", "nm_solo"] {
            spawn(&mut sim, &db, class, 0);
            sim.step(&[]);
        }
        (sim.craft_names.rows(), sim.digest())
    };
    assert_eq!(play(), play());
}

#[test]
fn the_digest_follows_the_names() {
    let db = db();
    let mut sim = sim_with(6, &db);
    let id = spawn(&mut sim, &db, "nm_pair", 0);
    let digest = sim.digest();
    sim.craft_names.forget(id, db.key("nm_pair").unwrap());
    assert_ne!(sim.digest(), digest, "dropping the name changes the state");
}

#[test]
fn a_snapshot_from_before_the_names_loads_with_none_and_draws_nothing_at_load() {
    let db = db();
    let mut sim = sim_with(8, &db);
    spawn(&mut sim, &db, "nm_pair", 0);
    let old = crate::snapshot::chain::legacy(&sim.snapshot(), crate::snapshot::chain::CRAFT_NAMES, 120);
    let mut loaded = Sim::from_snapshot(&old, Some(Arc::clone(&db))).unwrap();
    assert!(loaded.craft_names.is_empty());
    let rng = loaded.rng.clone().next_u64();
    loaded.step(&[]);
    assert!(loaded.craft_names.is_empty(), "the craft of an old save stay unnamed");
    assert_eq!(rng, sim.rng.clone().next_u64(), "loading drew nothing");
}

#[test]
fn the_content_hash_tracks_draw_bounds_and_hero_reuse_but_not_captions() {
    let hash = |names: &[&str], hero| {
        ContentDb::builder().unit(class("trial", names, hero)).build().unwrap().hash()
    };
    assert_ne!(hash(&[], false), hash(&[""], false));
    assert_ne!(hash(&["A"], false), hash(&["A", ""], false));
    assert_ne!(hash(&["A", "B"], false), hash(&["A", "B"], true));
    assert_eq!(hash(&["A", "B"], false), hash(&["", "C"], false));
}

#[test]
fn the_same_old_content_hash_can_have_pre_draw_or_current_journal_rules() {
    use crate::replay::{Replay, FORMAT_VERSION, PRE_REPEAT_FORMAT};

    for profile in sta_content::Profile::ALL {
        let content = |names: &[&str]| {
            Arc::new(ContentDb::builder().profile(profile).features(profile.features())
                .unit(class("trial", names, false)).build().unwrap())
        };
        let named = content(&["A", "B"]);
        // Before the digest included name rules, a class with names and one
        // without had the same content hash. The journal distinguishes them.
        let old = content(&[]);
        let early_39 = Arc::new(named.with_legacy_feature_rules(old.hash()).unwrap());
        for (version, recorded) in [(PRE_REPEAT_FORMAT, &old), (FORMAT_VERSION, &early_39)] {
            let setup = GameSetup {
                seed: 3, map: Arc::new(MapDef::empty()), content: recorded.clone(),
                players: Vec::new(), options: GameOptions::default(),
            };
            let mut replay = Replay::new(&setup);
            replay.recording_format = version;
            let mut sim = Sim::from_setup(&setup);
            let spawn = Command {
                player: PlayerId::BENCH,
                seq: 1,
                kind: CommandKind::Edit(Edit::Spawn {
                    odf: named.key("trial").unwrap(), player: PlayerId(0), pos: Vec3::ZERO, heading: AHEAD,
                }),
            };
            let out = sim.step(std::slice::from_ref(&spawn));
            assert_eq!(out.view.units.len(), 1);
            replay.log_step(0, &[spawn], 1, out.view.digest, 1);
            let journal = Replay::decode(&replay.encode()).unwrap();
            let mut played = journal.play(named.clone()).unwrap();
            assert_eq!(played.view().craft_names.len(), usize::from(version == FORMAT_VERSION));
            assert_eq!(played.rng.next_u64(), sim.rng.next_u64(), "{profile:?} {version}");
        }
    }
}
