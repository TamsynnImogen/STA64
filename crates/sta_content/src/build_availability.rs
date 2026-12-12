//! Build buttons a producer hides by its `buildItem#Availability` and `buildItem#AvailabilityParent`
//! keys.
//!
//! Only the Dominion War hook (Fo3) reads the two keys; Armada I and stock Armada II have no reader,
//! and the Evolution (FleetOps4) and Roots (Fo4) engines have none either although their data still
//! sets them (read from the executables and hooks, static). Native content keeps the Dominion War
//! rule, as for `fleetCapFile`.
//!
//! The rule is a filter on the build page only: a hidden item has no button, its cell stays empty at
//! its own position, and its palette hotkey does nothing. Starting a build, the AI and existing queues
//! are not gated by it.

use sta_odf::Odf;

use crate::def::DefRef;
use crate::features::Profile;
use crate::techtree::{stem, Availability, TechState};
use crate::{ContentDb, Warning};

/// Build-item slots the hook reads the two keys for, `0..SLOTS` (read from the executable, static).
pub const SLOTS: usize = 57;

/// The test flags of an `Availability` value. Only the low eight bits are tests, in pairs of
/// "condition false" / "condition true"; every set flag must hold.
pub mod flag {
    /// The owning seat's race differs from the item's race.
    pub const OTHER_RACE: i64 = 0x01;
    /// The owning seat's race is the item's race.
    pub const OWN_RACE: i64 = 0x02;
    /// The item's tech-tree requirements are not met (the fleet cap left out).
    pub const TECH_LOCKED: i64 = 0x04;
    /// The item's tech-tree requirements are met (the fleet cap left out).
    pub const TECH_AVAILABLE: i64 = 0x08;
    /// The item's fleet cap refuses one more.
    pub const CAP_FULL: i64 = 0x10;
    /// The item's fleet cap allows one more (no cap file allows).
    pub const CAP_ROOM: i64 = 0x20;
    /// The item's `requiredAlliedRace` test fails.
    pub const NO_REQUIRED_ALLY: i64 = 0x40;
    /// The item's `requiredAlliedRace` test passes (no such key passes).
    pub const REQUIRED_ALLY: i64 = 0x80;
    /// The bits the hook tests; higher bits are ignored.
    pub const TESTS: i64 = 0xff;
}

/// One build-item slot as the keys describe it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AvailabilitySlot {
    /// `buildItem#`, lower-case stem; `None` for an empty, `NULL` or unknown item.
    pub item: Option<DefRef>,
    /// `buildItem#Availability`, default 0.
    pub flags: i64,
    /// `buildItem#AvailabilityParent`, default the slot's own index.
    pub parent: i64,
}

/// What the flag tests ask about the item in the parent slot, for the producer's owning seat.
pub trait AvailabilityTests {
    /// The owning seat's race is `item`'s race.
    fn same_race(&self, item: &DefRef) -> bool;
    /// `item`'s tech-tree requirements are met, the fleet cap left out.
    fn tech_available(&self, item: &DefRef) -> bool;
    /// `item`'s fleet cap allows one more.
    fn fleet_cap_allows(&self, item: &DefRef) -> bool;
    /// `item`'s `requiredAlliedRace` test passes.
    fn required_ally(&self, item: &DefRef) -> bool;
}

// The hook only reads a parent for visibility chaining or a known test.
// Unrecognised bits alone leave the button visible (Fo3, static).
fn ignores_parent(slot: &AvailabilitySlot, index: usize) -> bool {
    match slot.flags {
        0 => slot.parent == index as i64,
        -1 => false,
        flags => flags & flag::TESTS == 0,
    }
}

/// Whether the button of slot `index` is shown. `slots` is [`BuildDef::availability`]
/// (crate::BuildDef::availability): empty, or one entry per slot `0..SLOTS`. A slot outside it is
/// shown. A slot the original engine crashes on ([`fault`]) is hidden (STA64's own choice).
pub fn slot_visible(slots: &[AvailabilitySlot], index: usize, tests: &dyn AvailabilityTests) -> bool {
    if index >= slots.len() {
        return true;
    }
    visible(slots, index, tests, 0).unwrap_or(false)
}

/// `None`: a case the original engine crashes on (a cycle, `-1` naming its own slot, a test on an
/// empty parent slot, a parent outside the slots).
fn visible(slots: &[AvailabilitySlot], index: usize, tests: &dyn AvailabilityTests, depth: usize) -> Option<bool> {
    // The original has no depth limit; a chain longer than the slots is a cycle.
    if depth > SLOTS {
        return None;
    }
    let slot = slots.get(index)?;
    let own = slot.parent == index as i64;
    if ignores_parent(slot, index) {
        return Some(true);
    }
    let parent = usize::try_from(slot.parent).ok().filter(|p| *p < slots.len())?;
    match slot.flags {
        0 => visible(slots, parent, tests, depth + 1),
        -1 if own => None,
        -1 => visible(slots, parent, tests, depth + 1).map(|shown| !shown),
        flags => {
            let bits = flags & flag::TESTS;
            // Every test looks at the parent slot's item (the slot's own item by default).
            let item = slots[parent].item.as_ref()?;
            let pair = |off: i64, on: i64, holds: &dyn Fn() -> bool| {
                if bits & (off | on) == 0 {
                    return true;
                }
                let value = holds();
                (bits & off == 0 || !value) && (bits & on == 0 || value)
            };
            Some(pair(flag::OTHER_RACE, flag::OWN_RACE, &|| tests.same_race(item))
                && pair(flag::TECH_LOCKED, flag::TECH_AVAILABLE, &|| tests.tech_available(item))
                && pair(flag::CAP_FULL, flag::CAP_ROOM, &|| tests.fleet_cap_allows(item))
                && pair(flag::NO_REQUIRED_ALLY, flag::REQUIRED_ALLY, &|| tests.required_ally(item)))
        }
    }
}

/// Why the original engine would crash evaluating slot `index`, if it would.
pub fn fault(slots: &[AvailabilitySlot], index: usize) -> Option<String> {
    let mut seen = Vec::new();
    let mut at = index;
    loop {
        let slot = slots.get(at)?;
        if ignores_parent(slot, at) {
            return None;
        }
        let Some(parent) = usize::try_from(slot.parent).ok().filter(|p| *p < slots.len()) else {
            return Some(format!("buildItem{at}AvailabilityParent = {} names no slot 0..{}", slot.parent, slots.len() - 1));
        };
        match slot.flags {
            -1 if parent == at => return Some(format!("buildItem{at}Availability = -1 names its own slot")),
            0 | -1 => {
                seen.push(at);
                if seen.contains(&parent) {
                    return Some(format!("buildItem{at}AvailabilityParent = {parent} closes a cycle"));
                }
                at = parent;
            }
            _ => {
                if slots[parent].item.is_none() {
                    return Some(format!("buildItem{at}Availability tests the empty slot {parent}"));
                }
                return None;
            }
        }
    }
}

/// The two keys per slot as `odf` sets them, where `profile` reads them (Fo3 and Native); empty when
/// the profile does not read them or no slot sets either key. Includes (`#include`) are resolved by
/// the ODF reader; the engine's parent class does not pass the keys on (read from the executable,
/// static). Items are as written; [`settle`] resolves them once the unit names are known.
pub(crate) fn read(odf: &Odf, profile: Profile, file: &str, warnings: &mut Vec<Warning>) -> Vec<AvailabilitySlot> {
    if !matches!(profile, Profile::Fo3 | Profile::Native) {
        return Vec::new();
    }
    let mut any = false;
    let mut int = |key: String, default: i64| match odf.raw(&key) {
        None => default,
        Some(text) => {
            any = true;
            odf.i64(&key).unwrap_or_else(|| {
                warnings.push(Warning::new(file, format!("{key} = {text} is not an integer; {default} used")));
                default
            })
        }
    };
    let slots: Vec<AvailabilitySlot> = (0..SLOTS).map(|i| {
        let flags = int(format!("buildItem{i}Availability"), 0);
        let parent = int(format!("buildItem{i}AvailabilityParent"), i as i64);
        let item = odf.raw(&format!("buildItem{i}")).map(|v| v.trim().trim_matches('"').trim())
            .filter(|v| !v.is_empty() && !v.eq_ignore_ascii_case("null")).map(DefRef::new);
        AvailabilitySlot { item, flags, parent }
    }).collect();
    if any { slots } else { Vec::new() }
}

/// Items as lower-case stems, an item `known` does not accept emptied (no definition: the engine has
/// no class for it), and a load warning per item slot the original engine would crash on.
pub(crate) fn settle(slots: &mut [AvailabilitySlot], known: impl Fn(&str) -> bool, file: &str, warnings: &mut Vec<Warning>) {
    for slot in slots.iter_mut() {
        slot.item = slot.item.take().map(|item| stem(&item.odf)).filter(|name| known(name)).map(DefRef::new);
    }
    // Only a slot with an item gets a button to evaluate.
    for index in (0..slots.len()).filter(|&index| slots[index].item.is_some()) {
        if let Some(why) = fault(slots, index) {
            warnings.push(Warning::new(file, format!("{why}; the original engine crashes here, STA64 hides buildItem{index}")));
        }
    }
}

/// The build-list entries (`BuildDef::list`, in order) matched to their slots: the list keeps the
/// slots' non-empty items in slot order, so each entry is the next slot holding that item. `None`
/// for an entry with no slot here (no keys read, or added after loading); such an entry is shown.
pub fn list_slots(slots: &[AvailabilitySlot], list: &[DefRef]) -> Vec<Option<usize>> {
    let mut next = 0;
    list.iter().map(|entry| {
        let found = slots.iter().enumerate().skip(next)
            .find(|(_, slot)| slot.item.as_ref().is_some_and(|item| item.odf.eq_ignore_ascii_case(&entry.odf)))
            .map(|(index, _)| index);
        if let Some(index) = found {
            next = index + 1;
        }
        found
    }).collect()
}

/// One team as the `requiredAlliedRace` test sees it.
#[derive(Debug, Clone, Copy)]
pub struct AllyTeam<'a> {
    pub race: Option<&'a str>,
    /// The asking team itself, or an alliance both sides have confirmed.
    pub confirmed_ally: bool,
    pub eliminated: bool,
}

/// The Dominion War `requiredAlliedRace` test (read from the executable, static): some team of
/// `race` is a confirmed ally, the asking team itself included; in a to-the-death match it must also
/// be alive (in other matches an eliminated team still counts). Shared by the build-page filter and
/// the build gate of the same key.
pub fn required_ally_present<'a>(race: &str, to_the_death: bool, teams: impl IntoIterator<Item = AllyTeam<'a>>) -> bool {
    teams.into_iter().any(|team| {
        team.confirmed_ally && !(to_the_death && team.eliminated)
            && team.race.is_some_and(|r| r.eq_ignore_ascii_case(race))
    })
}

/// [`AvailabilityTests`] answered from the content, the tech tree and the owning seat.
pub struct SeatTests<'a> {
    pub db: &'a ContentDb,
    /// The producer's ODF stem.
    pub builder: &'a str,
    /// What the owning seat has, with the seat's race.
    pub state: &'a dyn TechState,
    /// The owning seat's race (not the producer's own: a captured station keeps its class race).
    pub seat_race: &'a str,
    /// The seat is AI-controlled (a cap file's `affectsAI = 0` refuses it).
    pub ai: bool,
    /// Whether a confirmed ally of this race counts ([`required_ally_present`]).
    pub allied_race: &'a dyn Fn(&str) -> bool,
}

impl AvailabilityTests for SeatTests<'_> {
    fn same_race(&self, item: &DefRef) -> bool {
        self.db.key(&stem(&item.odf)).and_then(|key| self.db.unit(key)).is_some_and(|def| def.race.eq_ignore_ascii_case(self.seat_race))
    }

    fn tech_available(&self, item: &DefRef) -> bool {
        self.db.tech_tree().is_none_or(|tree| {
            tree.availability_for_builder_without_capacity(self.db, &item.odf, self.builder, self.state, self.ai) == Availability::Available
        })
    }

    fn fleet_cap_allows(&self, item: &DefRef) -> bool {
        let name = stem(&item.odf);
        self.db.key(&name).and_then(|key| self.db.unit(key)).and_then(|def| def.fleet_cap.as_deref())
            .is_none_or(|cap| cap.fleet_cap_allows(self.state, &name, self.ai))
    }

    fn required_ally(&self, item: &DefRef) -> bool {
        self.db.key(&stem(&item.odf)).and_then(|key| self.db.unit(key)).and_then(|def| def.required_allied_race.as_deref())
            .is_none_or(|race| (self.allied_race)(race))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Invented answers per item name.
    #[derive(Default)]
    struct Answers {
        race: Vec<&'static str>,
        tech: Vec<&'static str>,
        cap: Vec<&'static str>,
        ally: Vec<&'static str>,
    }

    impl AvailabilityTests for Answers {
        fn same_race(&self, item: &DefRef) -> bool { self.race.contains(&item.odf.as_str()) }
        fn tech_available(&self, item: &DefRef) -> bool { self.tech.contains(&item.odf.as_str()) }
        fn fleet_cap_allows(&self, item: &DefRef) -> bool { self.cap.contains(&item.odf.as_str()) }
        fn required_ally(&self, item: &DefRef) -> bool { self.ally.contains(&item.odf.as_str()) }
    }

    fn table(items: &[Option<&str>]) -> Vec<AvailabilitySlot> {
        (0..SLOTS).map(|i| AvailabilitySlot {
            item: items.get(i).copied().flatten().map(DefRef::new),
            flags: 0,
            parent: i as i64,
        }).collect()
    }

    fn set(slots: &mut [AvailabilitySlot], index: usize, flags: i64, parent: usize) {
        slots[index].flags = flags;
        slots[index].parent = parent as i64;
    }

    #[test]
    fn defaults_show_every_slot() {
        let slots = table(&[Some("zapper"), None, Some("hauler")]);
        let none = Answers::default();
        assert!((0..SLOTS).all(|i| slot_visible(&slots, i, &none)));
        assert!(slot_visible(&[], 4, &none), "no table: shown");
        assert!(slot_visible(&slots, SLOTS + 3, &none), "past the slots: shown");
    }

    #[test]
    fn each_flag_pair_tests_its_condition() {
        type Pair = (i64, i64, fn(&mut Answers));
        let pairs: [Pair; 4] = [
            (flag::OTHER_RACE, flag::OWN_RACE, |a| a.race.push("zapper")),
            (flag::TECH_LOCKED, flag::TECH_AVAILABLE, |a| a.tech.push("zapper")),
            (flag::CAP_FULL, flag::CAP_ROOM, |a| a.cap.push("zapper")),
            (flag::NO_REQUIRED_ALLY, flag::REQUIRED_ALLY, |a| a.ally.push("zapper")),
        ];
        for (off, on, holds) in pairs {
            let mut slots = table(&[Some("zapper")]);
            let mut yes = Answers::default();
            holds(&mut yes);
            let no = Answers::default();
            set(&mut slots, 0, on, 0);
            assert!(slot_visible(&slots, 0, &yes) && !slot_visible(&slots, 0, &no), "flag {on:#x}");
            set(&mut slots, 0, off, 0);
            assert!(!slot_visible(&slots, 0, &yes) && slot_visible(&slots, 0, &no), "flag {off:#x}");
            set(&mut slots, 0, off | on, 0);
            assert!(!slot_visible(&slots, 0, &yes) && !slot_visible(&slots, 0, &no), "both {off:#x}|{on:#x}");
        }
    }

    #[test]
    fn all_set_flags_must_hold_and_high_bits_are_ignored() {
        let mut slots = table(&[Some("zapper")]);
        set(&mut slots, 0, flag::OWN_RACE | flag::CAP_ROOM, 0);
        let race_only = Answers { race: vec!["zapper"], ..Default::default() };
        let both = Answers { race: vec!["zapper"], cap: vec!["zapper"], ..Default::default() };
        assert!(!slot_visible(&slots, 0, &race_only));
        assert!(slot_visible(&slots, 0, &both));
        set(&mut slots, 0, 0x300 | flag::OWN_RACE, 0);
        assert!(slot_visible(&slots, 0, &race_only), "bits above the low eight are not tests");
        set(&mut slots, 0, 0x400, 0);
        assert!(slot_visible(&slots, 0, &Answers::default()));
    }

    #[test]
    fn only_a_parent_that_is_read_must_be_in_range() {
        let mut slots = table(&[Some("yard"), Some("probe")]);
        let tests = Answers::default();
        set(&mut slots, 1, -1, 0);
        for parent in [-1, SLOTS as i64, i64::MAX] {
            slots[0].parent = parent;
            for flags in [0x100, 0x300, -256, i64::MIN] {
                slots[0].flags = flags;
                assert!(slot_visible(&slots, 0, &tests));
                assert!(!slot_visible(&slots, 1, &tests));
                assert_eq!(fault(&slots, 0), None);
                assert_eq!(fault(&slots, 1), None);
            }
            for flags in [0, -1, 0x80, 0x101, -255] {
                slots[0].flags = flags;
                for i in 0..2 {
                    assert!(!slot_visible(&slots, i, &tests));
                    assert!(fault(&slots, i).is_some());
                }
            }
        }
    }

    #[test]
    fn tests_look_at_the_parent_slots_item() {
        let mut slots = table(&[Some("old_turret"), Some("new_turret")]);
        // Shown while the owner is the parent item's race and the parent item is not yet available.
        set(&mut slots, 0, flag::OWN_RACE | flag::TECH_LOCKED, 1);
        let before = Answers { race: vec!["new_turret"], ..Default::default() };
        let after = Answers { race: vec!["new_turret"], tech: vec!["new_turret"], ..Default::default() };
        let own_item_only = Answers { race: vec!["old_turret"], ..Default::default() };
        assert!(slot_visible(&slots, 0, &before));
        assert!(!slot_visible(&slots, 0, &after));
        assert!(!slot_visible(&slots, 0, &own_item_only), "the slot's own item is not tested");
    }

    #[test]
    fn zero_follows_the_parent_and_minus_one_inverts_it_recursively() {
        let mut slots = table(&[Some("a"), Some("b"), Some("c"), Some("d")]);
        set(&mut slots, 0, flag::TECH_AVAILABLE, 0);
        set(&mut slots, 1, 0, 0);
        set(&mut slots, 2, 0, 1);
        set(&mut slots, 3, -1, 2);
        let on = Answers { tech: vec!["a"], ..Default::default() };
        let off = Answers::default();
        assert!(slot_visible(&slots, 1, &on) && slot_visible(&slots, 2, &on) && !slot_visible(&slots, 3, &on));
        assert!(!slot_visible(&slots, 1, &off) && !slot_visible(&slots, 2, &off) && slot_visible(&slots, 3, &off));
        // A parent that is shown by default.
        set(&mut slots, 0, 0, 0);
        assert!(!slot_visible(&slots, 3, &off));
    }

    #[test]
    fn crash_cases_are_hidden_and_reported() {
        let none = Answers::default();
        let mut slots = table(&[Some("a"), Some("b"), None, Some("d"), Some("e")]);
        set(&mut slots, 0, 0, 1);
        set(&mut slots, 1, -1, 0);
        set(&mut slots, 3, -1, 3);
        set(&mut slots, 4, flag::OWN_RACE, 2);
        slots[2].flags = 0;
        slots[2].parent = SLOTS as i64 + 5;
        for index in [0, 1, 2, 3, 4] {
            assert!(!slot_visible(&slots, index, &none), "slot {index}");
            assert!(fault(&slots, index).is_some(), "slot {index}");
        }
        // A flag with no test bits on an empty parent slot reads no item: no crash.
        set(&mut slots, 4, 0x100, 2);
        assert!(slot_visible(&slots, 4, &none));
        assert!(fault(&slots, 4).is_none());
        // A negative parent names no slot.
        set(&mut slots, 4, 0, 0);
        slots[4].parent = -3;
        assert!(!slot_visible(&slots, 4, &none) && fault(&slots, 4).is_some());
    }

    #[test]
    fn list_entries_find_their_slots_past_empty_ones() {
        let slots = table(&[Some("a"), None, Some("b"), Some("a"), None, Some("c")]);
        let list = ["a", "b", "a", "c", "extra"].map(DefRef::new);
        assert_eq!(list_slots(&slots, &list), vec![Some(0), Some(2), Some(3), Some(5), None]);
        assert_eq!(list_slots(&[], &list), vec![None; 5]);
    }

    #[test]
    fn required_ally_counts_own_team_and_the_dead_only_outside_to_the_death() {
        let me = AllyTeam { race: Some("hivefolk"), confirmed_ally: true, eliminated: false };
        let friend = AllyTeam { race: Some("starfarers"), confirmed_ally: true, eliminated: false };
        let unconfirmed = AllyTeam { race: Some("starfarers"), confirmed_ally: false, eliminated: false };
        let fallen = AllyTeam { race: Some("starfarers"), confirmed_ally: true, eliminated: true };
        assert!(required_ally_present("hivefolk", true, [me]), "own team counts");
        assert!(required_ally_present("Starfarers", true, [me, friend]));
        assert!(!required_ally_present("starfarers", true, [me, unconfirmed]));
        assert!(!required_ally_present("starfarers", true, [me, fallen]));
        assert!(required_ally_present("starfarers", false, [me, fallen]));
    }
}
