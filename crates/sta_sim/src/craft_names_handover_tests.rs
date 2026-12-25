//! Names handed on from one craft to another: the replacement weapon's `replacementKeepName`, a
//! rank promotion, evolving, separating and rejoining, a combat copy, and a script's own name.
//! Class and name strings here are invented.

use std::sync::Arc;

use sta_content::{ContentDb, DefRef, Hardpoint, MapDef, Profile, UnitDef, WeaponDef, WeaponKind};

use crate::command::{Command, CommandKind, Edit, Order, Target};
use crate::craft_names::CraftName;
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{EntityId, Fixed, PlayerId, Sim, SimEvent, TeamId, Vec3, WorldSource};

const OWNER: PlayerId = PlayerId(1);
const AHEAD: (Fixed, Fixed) = (Fixed::ZERO, Fixed::ONE);
/// The profiles whose replacement weapon knows the key: the Fleet Operations hooks and STA64's own.
const KEEPS: [Profile; 4] = [Profile::Native, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];

/// `sim`'s content with the name lists of some classes set, before anything is in the world.
pub(crate) fn set_names(sim: &mut Sim, lists: &[(&str, &[&str])]) {
    assert!(sim.units.iter().next().is_none(), "an empty world");
    let db = sim.content.clone().unwrap();
    let mut b = ContentDb::builder().profile(db.profile()).features(db.features().clone());
    for w in db.weapons().cloned() {
        b = b.weapon(w);
    }
    for mut u in db.units().cloned() {
        if let Some((_, names)) = lists.iter().find(|(odf, _)| *odf == u.odf) {
            u.stats.possible_craft_names = names.iter().map(|n| (*n).to_owned()).collect();
        }
        b = b.unit(u);
    }
    let named = b.build().unwrap();
    assert!(lists.iter().all(|(odf, _)| named.key(odf).is_some() && named.key(odf) == db.key(odf)));
    sim.content = Some(Arc::new(named));
}

/// What a player reads as the craft's name; empty when it has none.
pub(crate) fn shown(sim: &Sim, id: EntityId) -> String {
    if let Some(text) = sim.switches.get(id).name {
        return text;
    }
    let def = sim.content.as_ref().unwrap().unit(sim.units.get(id).unwrap().def).unwrap();
    row(sim, id).map_or_else(String::new, |n| n.display(&def.stats.possible_craft_names[usize::from(n.row)]))
}

pub(crate) fn row(sim: &Sim, id: EntityId) -> Option<CraftName> {
    sim.craft_names.iter().find(|(i, _)| *i == id).map(|(_, n)| n)
}

fn class(odf: &str, names: &[&str], weapon: Option<&str>) -> UnitDef {
    let mut def = UnitDef::new(odf, "craft");
    def.hull = Fixed::from_int(100);
    def.special_energy_max = Fixed::from_int(100);
    def.stats.possible_craft_names = names.iter().map(|n| (*n).to_owned()).collect();
    def.hardpoints = weapon.iter().map(|w| Hardpoint { weapon: DefRef::new(*w), node: "hp01".into(), arc: None }).collect();
    def
}

/// `ho_first` turns into `ho_second` and that into `ho_third`; `odf` goes into both weapons.
fn swap_world(profile: Profile, odf: &str, first: &[&str], second: &[&str]) -> Sim {
    let mut b = ContentDb::builder().profile(profile).features(profile.features())
        .unit(class("ho_first", first, Some("ho_swap_1")))
        .unit(class("ho_second", second, Some("ho_swap_2")))
        .unit(class("ho_third", &["Fern", "Aster"], None));
    for (name, result) in [("ho_swap_1", "ho_second"), ("ho_swap_2", "ho_third")] {
        let raw = sta_odf::resolve(name, &mut |_| Some(format!("classLabel = replaceweapon\nreplacement0Class0 = {result}\n{odf}"))).unwrap();
        let mut weapon = WeaponDef::new(name, "replaceweapon", WeaponKind::Beam);
        weapon.replace = sta_content::lifecycle::replace_def(&raw);
        weapon.replacement_keeps_log = raw.bool("replacementRegisterAsNew") == Some(false);
        b = b.weapon(weapon);
    }
    Sim::from_setup(&GameSetup {
        seed: 7,
        map: Arc::new(MapDef::empty()),
        content: Arc::new(b.build().unwrap()),
        players: vec![PlayerSetup { id: OWNER, team: TeamId(1), race: "test".into(), control: Control::Human }],
        options: GameOptions::default(),
    })
}

fn spawn(sim: &mut Sim, odf: &str) -> EntityId {
    let key = sim.content.as_ref().unwrap().key(odf).unwrap();
    sim.spawn_def(key, OWNER, Vec3::ZERO, AHEAD).unwrap()
}

fn of_class(sim: &Sim, odf: &str) -> Vec<EntityId> {
    let key = sim.content.as_ref().unwrap().key(odf).unwrap();
    sim.units.iter().filter(|u| u.def == key).map(|u| u.id).collect()
}

/// Use `id`'s replacement weapon; the craft of class `result` that came of it.
fn swap(sim: &mut Sim, id: EntityId, result: &str) -> Vec<EntityId> {
    let before = of_class(sim, result);
    let kind = CommandKind::Order(Order::Special { units: vec![id], slot: 0, target: Target::None });
    sim.step(&[Command { player: OWNER, seq: 0, kind }]);
    let new: Vec<EntityId> = of_class(sim, result).into_iter().filter(|id| !before.contains(id)).collect();
    assert!(!new.is_empty(), "the replacement happened");
    new
}

fn rename(sim: &mut Sim, id: EntityId, name: &str) {
    assert_eq!(sim.apply_switch_edit(&Edit::Name(id, name.into())), Some(true));
}

const KEEP: &str = "replacementKeepName = 1\n";

#[test]
fn a_kept_name_the_new_class_lists_takes_that_row() {
    // At two places in the list, so that the new craft's own draw cannot pass for the rule.
    for (at, list) in [(0, ["ASTER", "Birch", "Cedar"]), (2, ["Birch", "Cedar", "ASTER"])] {
        for profile in KEEPS {
            let mut sim = swap_world(profile, KEEP, &["Aster"], &list);
            let old = spawn(&mut sim, "ho_first");
            let new = swap(&mut sim, old, "ho_second")[0];
            assert_eq!(row(&sim, new), Some(CraftName { row: at, repeat: 0 }), "{profile:?}: any case matches");
            assert_eq!(shown(&sim, new), "ASTER", "{profile:?}: as the new class spells it");
            assert_eq!(sim.switches.get(new).name, None, "{profile:?}");
            // The old craft's name is free in its own class again, and only once.
            let (a, b) = (spawn(&mut sim, "ho_first"), spawn(&mut sim, "ho_first"));
            assert_eq!((shown(&sim, a).as_str(), shown(&sim, b).as_str()), ("Aster", "Aster-A"), "{profile:?}");
            // The kept name stays taken, and the row the new craft drew is free.
            let others: Vec<EntityId> = (0..2).map(|_| spawn(&mut sim, "ho_second")).collect();
            let mut others: Vec<String> = others.into_iter().map(|id| shown(&sim, id)).collect();
            others.sort();
            assert_eq!(others, ["Birch", "Cedar"], "{profile:?}");
        }
    }
}

#[test]
fn without_the_key_or_an_engine_that_reads_it_the_new_craft_draws_its_own() {
    let off = KEEPS.map(|p| (p, ""));
    let unread = [(Profile::Sta1Classic, KEEP), (Profile::Sta2Classic, KEEP)];
    for (profile, odf) in off.into_iter().chain(unread) {
        let mut sim = swap_world(profile, odf, &["Aster"], &["Birch", "Cedar"]);
        let old = spawn(&mut sim, "ho_first");
        let new = swap(&mut sim, old, "ho_second")[0];
        assert!(["Birch", "Cedar"].contains(&shown(&sim, new).as_str()), "{profile:?}: {}", shown(&sim, new));
        // A name a script gave stays with the old craft too.
        let old = spawn(&mut sim, "ho_first");
        rename(&mut sim, old, "Larkspur");
        let new = swap(&mut sim, old, "ho_second")[0];
        assert!(["Birch", "Cedar"].contains(&shown(&sim, new).as_str()), "{profile:?}: {}", shown(&sim, new));
    }
}

#[test]
fn a_kept_name_the_new_class_does_not_list_is_kept_as_written_and_frees_the_drawn_row() {
    for profile in KEEPS {
        let mut sim = swap_world(profile, KEEP, &["Aster"], &["Birch"]);
        let first = spawn(&mut sim, "ho_first");
        let second = spawn(&mut sim, "ho_first");
        assert_eq!(shown(&sim, second), "Aster-A");
        let a = swap(&mut sim, first, "ho_second")[0];
        assert_eq!((shown(&sim, a).as_str(), row(&sim, a)), ("Aster", None), "{profile:?}");
        let b = swap(&mut sim, second, "ho_second")[0];
        assert_eq!((shown(&sim, b).as_str(), row(&sim, b)), ("Aster-A", None), "{profile:?}: the suffix is part of the text");
        let c = spawn(&mut sim, "ho_second");
        assert_eq!(shown(&sim, c), "Birch", "{profile:?}: nobody holds the rows the two drew");
    }
}

#[test]
fn a_suffixed_name_matches_no_row_and_a_carried_one_gets_a_suffix() {
    for profile in KEEPS {
        let mut sim = swap_world(profile, KEEP, &["Aster"], &["Aster"]);
        let first = spawn(&mut sim, "ho_first");
        let second = spawn(&mut sim, "ho_first");
        let carrier = spawn(&mut sim, "ho_second");
        assert_eq!(shown(&sim, carrier), "Aster");
        let a = swap(&mut sim, first, "ho_second")[0];
        assert_eq!(row(&sim, a), Some(CraftName { row: 0, repeat: 1 }), "{profile:?}: the new class counts its own carriers");
        let b = swap(&mut sim, second, "ho_second")[0];
        assert_eq!((shown(&sim, b).as_str(), row(&sim, b)), ("Aster-A", None), "{profile:?}: kept as text, uncounted");
        let next = spawn(&mut sim, "ho_second");
        assert_eq!(shown(&sim, next), "Aster-B", "{profile:?}: two craft are counted");
    }
}

#[test]
fn a_script_given_name_is_handed_on_by_the_same_rule() {
    for profile in KEEPS {
        let mut sim = swap_world(profile, KEEP, &["Aster"], &["Birch", "Cedar"]);
        for (given, want) in [("Larkspur", None), ("cedar", Some(CraftName { row: 1, repeat: 0 }))] {
            let old = spawn(&mut sim, "ho_first");
            rename(&mut sim, old, given);
            let new = swap(&mut sim, old, "ho_second")[0];
            assert!(shown(&sim, new).eq_ignore_ascii_case(given), "{profile:?}: {}", shown(&sim, new));
            assert_eq!(row(&sim, new), want, "{profile:?}");
        }
    }
}

#[test]
fn every_result_takes_the_name_and_a_kept_owner_keeps_its_own() {
    for profile in KEEPS {
        let odf = "replacementKeepName = 1\nreplacementKeepOwner = 1\nreplacement1Class0 = ho_second\n";
        let mut sim = swap_world(profile, odf, &["Aster"], &["Birch", "Cedar", "Aster"]);
        let old = spawn(&mut sim, "ho_first");
        let new = swap(&mut sim, old, "ho_second");
        assert_eq!(new.iter().map(|&id| shown(&sim, id)).collect::<Vec<_>>(), ["Aster", "Aster-A"], "{profile:?}");
        assert_eq!(shown(&sim, old), "Aster", "{profile:?}");
        let another = spawn(&mut sim, "ho_first");
        assert_eq!(shown(&sim, another), "Aster-A", "{profile:?}: the owner still counts in its class");
    }
}

#[test]
fn a_chain_of_replacements_keeps_the_name_across_a_save() {
    for profile in KEEPS {
        for (names, middle) in [(&["Birch"][..], None), (&["Birch", "Aster"][..], Some(CraftName { row: 1, repeat: 0 }))] {
            let mut sim = swap_world(profile, KEEP, &["Aster"], names);
            let old = spawn(&mut sim, "ho_first");
            let mid = swap(&mut sim, old, "ho_second")[0];
            assert_eq!((shown(&sim, mid).as_str(), row(&sim, mid)), ("Aster", middle), "{profile:?}");
            let mut loaded = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
            assert_eq!(loaded.digest(), sim.digest());
            for sim in [&mut sim, &mut loaded] {
                let last = swap(sim, mid, "ho_third")[0];
                assert_eq!((shown(sim, last).as_str(), row(sim, last)), ("Aster", Some(CraftName { row: 1, repeat: 0 })), "{profile:?}");
                let fresh = spawn(sim, "ho_second");
                assert_eq!(row(sim, fresh).unwrap().repeat, 0, "{profile:?}: the middle craft holds nothing");
            }
            assert_eq!(loaded.digest(), sim.digest(), "{profile:?}");
        }
    }
}

#[test]
fn keeping_the_name_leaves_the_random_sequence_where_a_draw_does() {
    for profile in KEEPS {
        let after = |odf: &str| {
            let mut sim = swap_world(profile, odf, &["Aster"], &["Birch", "Cedar"]);
            let old = spawn(&mut sim, "ho_first");
            swap(&mut sim, old, "ho_second");
            sim.rng.clone().next_u64()
        };
        assert_eq!(after(KEEP), after(""), "{profile:?}: the new craft draws first, then takes the name");
    }
}

#[test]
fn the_log_entry_key_does_not_touch_the_name() {
    for profile in KEEPS {
        for register in [0, 1] {
            for (keep, want) in [(1, "Aster"), (0, "Birch")] {
                let odf = format!("replacementKeepName = {keep}\nreplacementRegisterAsNew = {register}\n");
                let mut sim = swap_world(profile, &odf, &["Aster"], &["Birch"]);
                let old = spawn(&mut sim, "ho_first");
                let new = swap(&mut sim, old, "ho_second")[0];
                assert_eq!(shown(&sim, new), want, "{profile:?} {register}");
            }
        }
    }
}

#[test]
fn a_craft_whose_class_lists_no_names_has_none_to_hand_on() {
    for profile in KEEPS {
        let mut sim = swap_world(profile, KEEP, &[], &["Birch"]);
        let old = spawn(&mut sim, "ho_first");
        let new = swap(&mut sim, old, "ho_second")[0];
        assert_eq!(shown(&sim, new), "Birch", "{profile:?}: the new craft keeps its draw");
        // One a script emptied has a name, the empty one.
        let mut sim = swap_world(profile, KEEP, &["Aster"], &["Birch"]);
        let old = spawn(&mut sim, "ho_first");
        rename(&mut sim, old, "");
        let new = swap(&mut sim, old, "ho_second")[0];
        assert_eq!((shown(&sim, new).as_str(), row(&sim, new)), ("", None), "{profile:?}");
    }
}

#[test]
fn a_promotion_and_a_change_of_owner_class_always_keep_the_name() {
    for profile in Profile::ALL {
        let mut sim = swap_world(profile, "", &["Aster"], &["Birch", "Aster"]);
        let db = sim.content.clone().unwrap();
        let next = db.key("ho_second").unwrap();
        let old = spawn(&mut sim, "ho_first");
        let new = sim.promote_vessel(&db, old, next).unwrap();
        assert_eq!((shown(&sim, new).as_str(), row(&sim, new).map(|n| n.row)), ("Aster", Some(1)), "{profile:?}");
        let old = spawn(&mut sim, "ho_first");
        rename(&mut sim, old, "Larkspur");
        let new = sim.swap_owner_class(&db, old, next).unwrap();
        assert_eq!((shown(&sim, new).as_str(), row(&sim, new)), ("Larkspur", None), "{profile:?}");
        sim.step(&[]);
        assert_eq!(shown(&sim, new), "Larkspur", "{profile:?}: the end of the tick draws nothing over it");
    }
}

/// The camera's cue: only with the name, to the first result, and always for a promotion.
#[test]
fn the_hand_over_of_a_name_is_reported_for_the_first_result() {
    let cues = |events: &[SimEvent]| events.iter().filter_map(|e| match *e {
        SimEvent::NameHandedOn { old, new } => Some((old, new)),
        _ => None,
    }).collect::<Vec<_>>();
    for profile in KEEPS {
        for keeps in [false, true] {
            let odf = format!("replacementKeepName = {}\nreplacement1Class0 = ho_second\n", u8::from(keeps));
            let mut sim = swap_world(profile, &odf, &["Aster"], &["Birch", "Cedar"]);
            let old = spawn(&mut sim, "ho_first");
            let kind = CommandKind::Order(Order::Special { units: vec![old], slot: 0, target: Target::None });
            let events = sim.step(&[Command { player: OWNER, seq: 0, kind }]).events;
            let first = of_class(&sim, "ho_second")[0];
            let expected = if keeps { vec![(old, first)] } else { Vec::new() };
            assert_eq!(cues(&events), expected, "{profile:?}");
        }
        let mut sim = swap_world(profile, "", &["Aster"], &["Birch"]);
        let db = sim.content.clone().unwrap();
        let old = spawn(&mut sim, "ho_first");
        let new = sim.promote_vessel(&db, old, db.key("ho_second").unwrap()).unwrap();
        assert_eq!(cues(&sim.step(&[]).events), [(old, new)], "{profile:?}: a promotion");
    }
}

/// A craft made earlier in the same tick draws its name before it hands it on.
#[test]
fn a_craft_replaced_in_the_tick_it_was_made_has_a_name_to_hand_on() {
    for profile in KEEPS {
        for weapon in [false, true] {
            let mut sim = swap_world(profile, KEEP, &["Aster"], &["Birch"]);
            let db = sim.content.clone().unwrap();
            let old = sim.spawn_unqueued_def(db.key("ho_first").unwrap(), OWNER, Vec3::ZERO, AHEAD).unwrap();
            assert_eq!(row(&sim, old), None, "not drawn yet");
            let new = if weapon {
                let swap = db.weapon(db.key("ho_swap_1").unwrap()).unwrap().clone();
                assert!(sim.execute_replacement(&db, old, 0, &swap, Target::None, true));
                of_class(&sim, "ho_second")[0]
            } else {
                sim.promote_vessel(&db, old, db.key("ho_second").unwrap()).unwrap()
            };
            assert_eq!(shown(&sim, new), "Aster", "{profile:?}");
        }
    }
}

/// A repeated blank entry is the letter alone, and that is what is handed on.
#[test]
fn a_blank_entry_hands_on_its_letter() {
    for profile in KEEPS {
        let mut sim = swap_world(profile, KEEP, &[""], &["Birch"]);
        let (plain, lettered) = (spawn(&mut sim, "ho_first"), spawn(&mut sim, "ho_first"));
        let new = swap(&mut sim, lettered, "ho_second")[0];
        assert_eq!((shown(&sim, new).as_str(), row(&sim, new)), ("-A", None), "{profile:?}");
        let new = swap(&mut sim, plain, "ho_second")[0];
        assert_eq!((shown(&sim, new).as_str(), row(&sim, new)), ("", None), "{profile:?}: without a letter");
    }
}

#[test]
fn a_long_name_is_cut_at_a_character_boundary() {
    let long = format!("{}é tail", "x".repeat(crate::switches::MAX_NAME_BYTES - 1));
    let mut sim = swap_world(Profile::Fo4, KEEP, &[&long], &["Birch"]);
    let old = spawn(&mut sim, "ho_first");
    let new = swap(&mut sim, old, "ho_second")[0];
    assert_eq!(shown(&sim, new), "x".repeat(crate::switches::MAX_NAME_BYTES - 1));
    assert!(Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).is_ok());
}

#[test]
fn a_script_name_goes_through_the_name_list_in_the_armada_two_family() {
    for profile in Profile::ALL.into_iter().filter(|&p| p != Profile::Sta1Classic) {
        let mut sim = swap_world(profile, "", &["Aster", "Birch"], &["Cedar"]);
        let (a, b) = (spawn(&mut sim, "ho_first"), spawn(&mut sim, "ho_first"));
        // A listed name is that entry, counted and suffixed like a drawn one.
        let (taken, other) = (shown(&sim, a), row(&sim, b).unwrap().row);
        rename(&mut sim, b, &taken.to_ascii_uppercase());
        assert_eq!(shown(&sim, b), format!("{taken}-A"), "{profile:?}");
        assert_eq!(row(&sim, b), Some(CraftName { row: row(&sim, a).unwrap().row, repeat: 1 }), "{profile:?}");
        assert_eq!(sim.switches.get(b).name, None, "{profile:?}: an entry, not a text");
        // The entry it drew is free, and its own again without a suffix after a rename to it.
        let c = spawn(&mut sim, "ho_first");
        assert_eq!(row(&sim, c), Some(CraftName { row: other, repeat: 0 }), "{profile:?}");
        rename(&mut sim, a, &taken);
        assert_eq!(row(&sim, a).unwrap().repeat, 1, "{profile:?}: the craft itself is not counted, the other is");
        // Any other text is shown as written and holds no entry.
        rename(&mut sim, a, "Larkspur");
        rename(&mut sim, b, "");
        assert_eq!((shown(&sim, a).as_str(), row(&sim, a)), ("Larkspur", None), "{profile:?}");
        assert_eq!((shown(&sim, b).as_str(), row(&sim, b)), ("", None), "{profile:?}: an empty name is no name");
        let d = spawn(&mut sim, "ho_first");
        assert_eq!(shown(&sim, d), taken, "{profile:?}: free again");
        let loaded = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
        assert_eq!(loaded.digest(), sim.digest(), "{profile:?}");
    }
    // Armada I has no such setter: the script's name lies over the drawn one.
    let mut sim = swap_world(Profile::Sta1Classic, "", &["Aster"], &["Cedar"]);
    let a = spawn(&mut sim, "ho_first");
    rename(&mut sim, a, "Larkspur");
    assert_eq!((shown(&sim, a).as_str(), row(&sim, a).map(|n| n.row)), ("Larkspur", Some(0)));
    rename(&mut sim, a, "");
    assert_eq!(shown(&sim, a), "Aster");
}

/// A name from the map file is set after the class's own draw, by the same setter, so a replacement
/// hands it on and a save holds it.
#[test]
fn a_name_from_the_map_file_goes_through_the_name_list_and_is_handed_on() {
    for profile in KEEPS {
        let content = swap_world(profile, KEEP, &["Aster", "Birch"], &["Cedar"]).content.unwrap();
        let mut map = MapDef::empty();
        map.objects = (0..4).map(|x| sta_content::MapObject {
            odf: if x == 0 { "ho_unknown" } else { "ho_first" }.into(), owner: Some(OWNER.0),
            pos: Vec3 { x: Fixed::from_int(500 * x), ..Vec3::ZERO }, heading: AHEAD, label: None, initial: None,
        }).collect();
        // The first object is not placed: the names go by the place in the map, not in the world.
        map.object_names = [(1, "Larkspur"), (3, "birch")].map(|(object, name)| sta_content::ObjectName { object, name: name.into() }).to_vec();
        let sim = Sim::from_setup(&GameSetup {
            seed: 7, map: Arc::new(map), content: content.clone(),
            players: vec![PlayerSetup { id: OWNER, team: TeamId(1), race: "test".into(), control: Control::Human }],
            options: GameOptions::default(),
        });
        let ids = of_class(&sim, "ho_first");
        assert_eq!((shown(&sim, ids[0]).as_str(), row(&sim, ids[0])), ("Larkspur", None), "{profile:?}: as written, no entry");
        assert_eq!(row(&sim, ids[2]).map(|name| name.row), Some(1), "{profile:?}: the entry it matches");
        assert!(row(&sim, ids[1]).is_some(), "{profile:?}: the one the map does not name draws");
        let mut sim = Sim::from_snapshot(&sim.snapshot(), Some(content)).unwrap();
        let new = swap(&mut sim, ids[0], "ho_second")[0];
        assert_eq!(shown(&sim, new), "Larkspur", "{profile:?}");
    }
}

#[test]
fn a_script_names_a_station_in_the_armada_two_family() {
    for profile in Profile::ALL {
        let mut station = UnitDef::new("ho_station", "research");
        station.hull = Fixed::from_int(100);
        station.is_starbase = true;
        let mut sim = swap_world(profile, "", &["Aster"], &["Cedar"]);
        let mut b = ContentDb::builder().profile(profile).features(profile.features()).unit(station);
        for w in sim.content.as_ref().unwrap().weapons().cloned() {
            b = b.weapon(w);
        }
        for u in sim.content.as_ref().unwrap().units().cloned() {
            b = b.unit(u);
        }
        sim.content = Some(Arc::new(b.build().unwrap()));
        let id = spawn(&mut sim, "ho_station");
        assert_eq!(sim.units.get(id).unwrap().kind, crate::world::EntityKind::Station);
        assert_eq!(sim.apply_switch_edit(&Edit::Name(id, "Larkspur".into())), Some(profile.is_armada2()), "{profile:?}");
        assert_eq!(shown(&sim, id), if profile.is_armada2() { "Larkspur" } else { "" }, "{profile:?}");
    }
}

#[test]
fn armada_one_adds_the_letter_only_when_every_name_is_taken() {
    let world = |profile, hero: bool| {
        let mut sim = swap_world(profile, "", &["Aster", "Birch"], &["Cedar"]);
        let db = sim.content.clone().unwrap();
        let mut b = ContentDb::builder().profile(profile).features(profile.features());
        for w in db.weapons().cloned() {
            b = b.weapon(w);
        }
        for mut u in db.units().cloned() {
            u.stats.is_hero = hero.then_some(true);
            b = b.unit(u);
        }
        sim.content = Some(Arc::new(b.build().unwrap()));
        sim
    };
    for profile in Profile::ALL {
        let a1 = profile == Profile::Sta1Classic;
        let mut sim = world(profile, false);
        let ids: Vec<EntityId> = (0..4).map(|_| spawn(&mut sim, "ho_first")).collect();
        let repeats: Vec<u32> = ids.iter().map(|&id| row(&sim, id).unwrap().repeat).collect();
        assert_eq!(repeats[..3], [0, 0, 1], "{profile:?}: a letter once both names are taken");
        assert!(repeats[3] >= 1, "{profile:?}");
        // Heroes keep their draw: six draws of two names repeat one for certain.
        let mut sim = world(profile, true);
        let ids: Vec<EntityId> = (0..6).map(|_| spawn(&mut sim, "ho_first")).collect();
        let plain = ids.iter().all(|&id| row(&sim, id).unwrap().repeat == 0);
        assert_eq!(plain, a1, "{profile:?}: only Armada I leaves a hero's repeated name plain");
        let loaded = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
        assert_eq!(loaded.digest(), sim.digest(), "{profile:?}");
    }
}
