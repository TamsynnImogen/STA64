//! The special weapons of the selected ships: which buttons they give, and whom a press orders.

use sta_content::ContentDb;
use sta_sim::command::{CommandKind, Order};
use sta_sim::specials::{SpecialKind, specials_in_view};
use sta_sim::{EntityId, UnitView};

use super::rules::{MergedLists, TreeGate};
use super::shared;
use super::super::model::{HudFeed, finished};

/// A unit's specials that may have a palette button, each with its `Order::Special` slot and, in the Armada II
/// family, its entry in the unit's special-weapon list (in entry order there; in slot order elsewhere).
pub(super) fn button_specials(db: &ContentDb, def: &sta_content::UnitDef, view: &sta_sim::WorldView, u: &UnitView) -> Vec<(u8, SpecialKind, Option<usize>)> {
    let entries = special_list(db, def, view, u.id);
    let mut specials: Vec<(u8, SpecialKind, Option<usize>)> = specials_in_view(db, def, view, u.id)
        .enumerate()
        .filter_map(|(slot, (kind, weapon))| {
            // A1's speed rail has five authored places. In the Armada II family a special
            // weapon has a button only when it holds an entry of the special-weapon list
            // (`special_list`); Native hides slot -1, and resource weapons that are no button.
            (slot <= u8::MAX as usize
                && (kind != SpecialKind::A1(sta_content::A1SpecialKind::DetectCloak))
                && entries.as_ref().map_or(weapon.raw.i64("buttonSlot") != Some(-1), |e| e.get(slot).is_some_and(Option::is_some))
                // Native: a resource weapon has a button only when it is one (not always active for the
                // player, a slot above zero).
                && (entries.is_some() || kind != SpecialKind::Resource || weapon.resource.is_some_and(|r| !r.always_player) && button_slot(weapon) > 0)
                && (!matches!(kind, SpecialKind::A1(_))
                    || db.profile() != sta_content::Profile::Sta1Classic
                        && !db.weapon_features(weapon).a1_compat
                    || weapon.raw.i64("buttonSlot").is_some_and(|n| (1..=5).contains(&n)))
                && !super::super::avatar::choice_weapon(db, def, view, u.id, slot))
                .then_some((slot as u8, kind, entries.as_ref().and_then(|e| e.get(slot).copied().flatten())))
        })
        .collect();
    if entries.is_some() {
        specials.sort_by_key(|(_, _, entry)| *entry);
    }
    specials
}

/// A weapon's `buttonSlot` in the Armada II family: absent inherits the parent class, and the root weapon
/// template sets 1 (read from the executable, static).
pub(crate) fn button_slot(weapon: &sta_content::WeaponDef) -> i64 {
    weapon.raw.i64("buttonSlot").unwrap_or(1)
}

/// The entry a special weapon with `buttonSlot` `slot` takes in a craft's special-weapon list whose entries `taken`
/// marks, as the Armada II family engine places it: a slot of zero or below gets no entry; otherwise the entry the
/// slot names when it lies in the list and is still free, else the highest free entry; with every entry taken,
/// none (read from the executable, static).
fn place_special(taken: &mut [bool], slot: i64) -> Option<usize> {
    if slot <= 0 {
        return None;
    }
    let entry = usize::try_from(slot)
        .ok()
        .filter(|&e| e < taken.len() && !taken[e])
        .or_else(|| taken.iter().rposition(|&used| !used))?;
    taken[entry] = true;
    Some(entry)
}

/// Whether the owner's technology tree lets a special weapon have a button ([`TreeGate`]). A weapon the craft was
/// granted at run time (`granted`, an assimilated technology) skips the test. No tree, or no merged lists: no gate
/// (read from the executables and the hooks, static).
pub(crate) fn possible(db: &ContentDb, weapon: &sta_content::WeaponDef, granted: bool, view: &sta_sim::WorldView, def: &sta_content::UnitDef, id: EntityId) -> bool {
    let (Some(rules), Some(tree)) = (MergedLists::of(db.profile()), db.tech_tree().filter(|_| !granted)) else { return true };
    match rules.tree {
        TreeGate::Possible => tree.possible(&weapon.odf),
        TreeGate::ListedAndMet => {
            let Some(entry) = tree.entry(&weapon.odf).filter(|e| !e.withheld) else { return false };
            if !entry.requirements.iter().any(|r| r.hide_unavailable) {
                return true;
            }
            // The hook's tree belongs to the owning team: its race is the seat's (STA64 reading; the unit's
            // own race where the view names no seat race).
            let owner = view.unit(id).map(|u| u.owner);
            owner.is_none_or(|player| {
                let race = view.attrs.seats.iter().find(|seat| seat.player == player)
                    .and_then(|seat| seat.race.as_deref()).unwrap_or(&def.race);
                !tree.hidden_by_unmet_requirement(&weapon.odf, &super::super::model::tech_state_in_view(view, db, race, player))
            })
        }
    }
}

/// The special-weapon list entry of each of a unit's specials (in [`specials_in_view`] order); `None` where the
/// game has no such lists ([`MergedLists`]). The engine fills the list in
/// weapon (hardpoint) order and skips a weapon whose `special` key is not set (absent reads as off), whatever kind of special it is (read
/// from the executable and the hooks, static).
pub(crate) fn special_list(db: &ContentDb, def: &sta_content::UnitDef, view: &sta_sim::WorldView, id: EntityId) -> Option<Vec<Option<usize>>> {
    let rules = MergedLists::of(db.profile())?;
    let specials: Vec<(usize, &sta_content::WeaponDef)> = sta_sim::specials::specials_indexed_in_view(db, def, view, id)
        .map(|(index, _, weapon)| (index, weapon))
        .collect();
    let mut order: Vec<usize> = (0..specials.len()).collect();
    order.sort_by_key(|&n| specials[n].0);
    // A weapon of the same mode as one already in the list only joins that one's entry (read from the executable
    // and the hooks, static; [`same_mode`]).
    let mut taken = vec![false; rules.ship_places];
    let mut listed: Vec<&sta_content::WeaponDef> = Vec::new();
    let placed: Vec<Option<usize>> = order.iter().map(|&n| {
        let weapon = specials[n].1;
        if weapon.base.special != Some(true) || !possible(db, weapon, specials[n].0 >= def.hardpoints.len(), view, def, id)
            || listed.iter().any(|w| same_mode(db, w, weapon))
        {
            return None;
        }
        let entry = place_special(&mut taken, button_slot(weapon))?;
        listed.push(weapon);
        Some(entry)
    }).collect();
    let mut entries = vec![None; specials.len()];
    for (&n, entry) in order.iter().zip(placed) {
        entries[n] = entry;
    }
    Some(entries)
}

/// The first palette list place that gets a button in the Armada II family: the palette (the stock engine's and
/// the hooks' alike) walks its list from the second place on, so a weapon merged into the first place has none
/// (read from the executables and the hooks, static).
pub(crate) const PALETTE_FIRST_SHOWN: usize = 1;

/// One special-weapon button of the selection's palette.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PaletteSpecial {
    /// The key `Act::Special` carries: the sim slot in Native and Armada I (where every unit shares it), the
    /// palette list place in the Armada II family.
    pub key: u8,
    pub kind: SpecialKind,
    /// The weapon whose button this is: the first merged unit's.
    pub weapon: sta_content::ContentKey,
    /// Each own selected unit that carries the weapon, with the `Order::Special` slot of its own one (in the
    /// Armada II family its first weapon of the same mode, [`same_mode`]).
    pub members: Vec<(EntityId, u8)>,
}

/// Whether two special weapons are one mode of the Armada II family palette: the same weapon class and the same
/// ordnance (or neither has one); the Fleet Operations hooks also compare the `buttonSlot` value (read from the
/// executable and the hooks, static). The engine compares its class types; STA64 compares the class labels.
pub(crate) fn same_mode(db: &ContentDb, a: &sta_content::WeaponDef, b: &sta_content::WeaponDef) -> bool {
    let ordnance = |w: &sta_content::WeaponDef| w.ordnance_name.as_deref().map(str::to_ascii_lowercase);
    a.class == b.class
        && ordnance(a) == ordnance(b)
        && (MergedLists::of(db.profile()).is_none_or(|rules| !rules.same_slot) || button_slot(a) == button_slot(b))
}

/// The special-weapon buttons of the own selection. Native and Armada I: the specials every unit has at the same
/// sim slot. Armada II family (read from the executables and the hooks, static): the palette unites the selected
/// craft's lists in selection order: each craft's entries, in list order, join an entry of the same mode when one
/// is there; otherwise they take the same place when it is free, else the highest free one, else none. Only places
/// from [`PALETTE_FIRST_SHOWN`] on get a button. A press orders every selected craft that carries a weapon of the
/// button's mode, each at its own first one, whether or not that weapon won a place in its own list.
pub(crate) fn palette_specials(feed: &HudFeed) -> Vec<PaletteSpecial> {
    let Some(db) = feed.content.as_deref() else { return Vec::new() };
    let own: Vec<&UnitView> = feed.selected_units().into_iter().filter(|u| u.owner == feed.player && finished(u)).collect();
    let weapon_at = |u: &UnitView, slot: u8| db.unit(u.def)
        .and_then(|def| specials_in_view(db, def, &feed.view, u.id).nth(usize::from(slot)))
        .map(|(_, weapon)| weapon);
    let Some(rules) = MergedLists::of(db.profile()) else {
        return shared(feed).specials.into_iter().filter_map(|(slot, kind)| Some(PaletteSpecial {
            key: slot,
            kind,
            weapon: weapon_at(own.first()?, slot)?.key,
            members: own.iter().map(|u| (u.id, slot)).collect(),
        })).collect();
    };
    let len = rules.palette_places;
    let mut list: Vec<Option<(SpecialKind, &sta_content::WeaponDef)>> = vec![None; len];
    for u in &own {
        let Some(def) = db.unit(u.def) else { continue };
        for (slot, kind, entry) in button_specials(db, def, &feed.view, u) {
            let (Some(entry), Some(weapon)) = (entry, weapon_at(u, slot)) else { continue };
            if list.iter().flatten().any(|(_, w)| same_mode(db, w, weapon)) {
                continue;
            }
            let place = (entry < len && list[entry].is_none()).then_some(entry)
                .or_else(|| (0..len).rev().find(|&p| list[p].is_none()));
            if let Some(place) = place {
                list[place] = Some((kind, weapon));
            }
        }
    }
    list.into_iter().enumerate().skip(PALETTE_FIRST_SHOWN).filter_map(|(place, entry)| {
        let (kind, weapon) = entry?;
        let members = own.iter().filter_map(|u| {
            let def = db.unit(u.def)?;
            let (_, slot, _) = sta_sim::specials::specials_indexed_in_view(db, def, &feed.view, u.id)
                .enumerate()
                .filter(|(_, (_, _, w))| same_mode(db, w, weapon))
                .map(|(slot, (index, _, _))| (index, slot, ()))
                .min()?;
            Some((u.id, u8::try_from(slot).ok()?))
        }).collect();
        Some(PaletteSpecial { key: u8::try_from(place).ok()?, kind, weapon: weapon.key, members })
    }).collect()
}

/// Whether a unit has its special at `slot` switched on ([`sta_sim::specials::special_on`]). The palette's lit state and
/// its press read the same state.
pub(crate) fn special_on(feed: &HudFeed, id: EntityId, slot: u8) -> bool {
    feed.content.as_deref().is_some_and(|db| sta_sim::specials::special_on(&feed.view, db, id, slot))
}

/// How a special button is pressed, for [`special_givers`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SpecialPress {
    /// A plain press: switches the weapon on, or off where any of its craft has it on.
    Plain,
    /// A press with Shift held: always switches on.
    SwitchOn,
    /// The target pick of an aimed special.
    Aimed,
}

/// Whether a craft may fire its special of `kind` at `slot` now. A weapon that is on counts as able to fire (the sim's
/// ready tests answer yes for an active special).
fn special_ready(feed: &HudFeed, kind: SpecialKind, id: EntityId, slot: u8) -> bool {
    let Some(db) = feed.content.as_deref() else { return false };
    match kind {
        SpecialKind::A2(_) => sta_sim::specials::a2_special_ready(&feed.view, db, id, slot),
        SpecialKind::A1(_) => sta_sim::specials::a1_special_ready(&feed.view, db, id, slot),
        SpecialKind::PointDefence => point_defence_ready(feed, db, id, slot),
        _ => true,
    }
}

/// Whether a craft may switch its point defence at `slot`: off at any time, on with the energy for it. The sim starts
/// an absent energy row at the unit's authored pool before it handles a special order, so the same value counts here.
fn point_defence_ready(feed: &HudFeed, db: &ContentDb, id: EntityId, slot: u8) -> bool {
    let Some((unit, def)) = feed.view.unit(id).and_then(|u| Some((u, db.unit(u.def)?))) else { return false };
    let Some((_, weapon)) = sta_sim::specials::specials_of(db, def).nth(usize::from(slot)) else { return false };
    let energy = unit.energy.map(|pool| pool[0]).or_else(|| sta_sim::specials::energy_def(def).map(|pool| pool.max));
    feed.view.point_defence_on(id, slot) || if weapon.a1_special.is_some() {
        sta_sim::specials::a1_special_ready(&feed.view, db, id, slot)
    } else {
        sta_sim::specials::point_defence_has_energy(db, weapon, energy)
    }
}

/// Whether a press may count on the craft's special of `kind` at `slot`, which enables its button. Armada II family: the
/// weapon's technology is there and the craft is no copy that may not use it; recharge, special energy, switched-off
/// weapons and a cloak are not asked (read from the executables, static), and what such an order does is the sim's rule.
/// A fusing weapon asks for enough selected ships as well. Elsewhere the weapon has to be ready.
pub(crate) fn special_usable(feed: &HudFeed, kind: SpecialKind, id: EntityId, slot: u8) -> bool {
    feed.content.as_deref().is_some_and(|db| if MergedLists::of(db.profile()).is_some() {
        sta_sim::specials::special_takes_press(&feed.view, db, id, slot)
            && sta_sim::specials::ships_to_fuse(&feed.view, db, id, slot, &feed.own_selection()).is_none_or(|ships| !ships.is_empty())
    } else {
        special_ready(feed, kind, id, slot)
    })
}

/// The givers of `special`: Armada II family, the members a press orders and the button's light counts
/// ([`special_usable`]). Native and Armada I: every member.
pub(crate) fn special_giver_members(feed: &HudFeed, special: &PaletteSpecial) -> Vec<(EntityId, u8)> {
    let mut members = special.members.clone();
    if MergedLists::of_feed(feed).is_some() {
        members.retain(|&(id, slot)| special_usable(feed, special.kind, id, slot));
    }
    members
}

/// The units a press of `special` orders. Armada II family (read from the executables and the hooks, static): a
/// press goes to the givers, the selected craft that may use the weapon of the button's mode, ready or not
/// ([`special_giver_members`]). A plain press while any giver has it on switches it off: STA64 orders only those
/// that have it on; for the others the press only counts as a command
/// ([`special_press_orders`]). With Shift held, or at the pick of an aimed special, the press
/// switches it on: givers that have it on already keep it. Native and Armada I: every member, each toggling on its
/// own.
pub(crate) fn special_givers(feed: &HudFeed, special: &PaletteSpecial, press: SpecialPress) -> Vec<(EntityId, u8)> {
    let Some(profile) = feed.profile() else { return Vec::new() };
    if MergedLists::of(profile).is_none() {
        return special.members.clone();
    }
    let mut givers = special_giver_members(feed, special);
    let on = |&(id, slot): &(EntityId, u8)| special_on(feed, id, slot);
    match press {
        SpecialPress::Plain if givers.iter().any(on) => givers.retain(on),
        SpecialPress::SwitchOn => givers.retain(|m| !on(m)),
        SpecialPress::Plain | SpecialPress::Aimed => {}
    }
    givers
}

/// The orders a press of `special` without a target gives, each with the units it names: `Order::Special` for the
/// units it switches or fires ([`special_givers`]), then, in the Armada II family, `Order::SpecialPressed` for the
/// givers whose weapon it leaves as it is. The press is a command to them too (read from the executable, static).
pub(crate) fn special_press_orders(feed: &HudFeed, special: &PaletteSpecial, press: SpecialPress) -> Vec<(CommandKind, Vec<EntityId>)> {
    let givers = special_givers(feed, special, press);
    let rest: Vec<_> = if feed.content.as_deref().is_some_and(|db| sta_sim::specials::a_special_press_is_a_command(db.profile())) {
        special_giver_members(feed, special).into_iter().filter(|m| !givers.contains(m)).collect()
    } else {
        Vec::new()
    };
    let left_alone = |order| match order {
        Order::Special { units, slot, .. } => Order::SpecialPressed { units, slot },
        order => order,
    };
    let none = sta_sim::command::Target::None;
    // The ships of a fusing weapon make their groups together, wherever each mounts it.
    let fusing: std::collections::BTreeSet<EntityId> = feed.content.as_deref().into_iter()
        .flat_map(|db| givers.iter().filter_map(|&(id, slot)| sta_sim::specials::ships_to_fuse(&feed.view, db, id, slot, &feed.own_selection())))
        .flatten().collect();
    let orders = match givers.first() {
        Some(&(_, slot)) if !fusing.is_empty() => vec![Order::Special { units: fusing.into_iter().collect(), slot, target: none }],
        _ => super::super::model::special_orders(&givers, none),
    };
    orders.into_iter()
        .chain(super::super::model::special_orders(&rest, none).into_iter().map(left_alone))
        .map(|order| {
            let units = match &order { Order::Special { units, .. } | Order::SpecialPressed { units, .. } => units.clone(), _ => Vec::new() };
            (CommandKind::Order(order), units)
        }).collect()
}

/// The units a palette special's press orders, each with its own `Order::Special` slot (see [`palette_specials`]).
pub(crate) fn special_members(feed: &HudFeed, key: u8) -> Vec<(EntityId, u8)> {
    if MergedLists::of_feed(feed).is_none() {
        // Native and Armada I: the key is the slot every selected unit shares.
        return feed.own_selection().into_iter().map(|id| (id, key)).collect();
    }
    palette_specials(feed).into_iter().find(|s| s.key == key).map(|s| s.members).unwrap_or_default()
}

#[cfg(test)]
pub(in crate::ui::hud) mod tests {
    use super::*;
    use sta_sim::Fixed;
    use sta_sim::view::UnitFlags;
    use crate::ui::hud::model::{Act, Page, command, grid};
    use sta_content::{DefRef, Hardpoint, UnitDef, WeaponDef, WeaponKind};
    use sta_sim::command::{CommandKind, Order, Target};
    use sta_sim::{EntityId, PlayerId, Vec3, WorldView};
    use std::sync::Arc;

/// Places specials with the given `buttonSlot`s, in weapon order, into an empty list ([`place_special`]); each one's entry.
fn place_specials(slots: impl IntoIterator<Item = i64>) -> Vec<Option<usize>> {
    let mut taken = [false; 7];
    slots.into_iter().map(|slot| place_special(&mut taken, slot)).collect()
}

/// The entry of the first own selected unit's special `slot` in that unit's own special-weapon list. `None`
/// outside the Armada II family or without an entry.
fn selected_special_entry(feed: &HudFeed, slot: u8) -> Option<usize> {
    let db = feed.content.as_deref()?;
    let u = feed.selected_units().into_iter().find(|u| u.owner == feed.player)?;
    special_list(db, feed.def(u)?, &feed.view, u.id)?.get(slot as usize).copied().flatten()
}

    #[test]
    fn the_special_list_takes_the_named_entry_else_the_highest_free_one() {
        // Slot 0 and below: none; in range and free: that entry; taken or out of range: the highest free one.
        assert_eq!(place_specials([0, -1, 1, 3, 3, 312]), vec![None, None, Some(1), Some(3), Some(6), Some(5)]);
        // Seven entries: an eighth weapon gets no button, and entry 0 fills last.
        assert_eq!(place_specials([1; 8]), vec![Some(1), Some(6), Some(5), Some(4), Some(3), Some(2), Some(0), None]);
        assert_eq!(place_specials([7, 6]), vec![Some(6), Some(5)]);
    }

    /// A craft whose specials carry the given `buttonSlot`s (`None`: no key). Invented names.
    fn special_slots_feed(profile: sta_content::Profile, slots: &[Option<i64>]) -> HudFeed {
        use sta_content::{A2Effect, A2SpecialDef, A2Target};
        let mut build = ContentDb::builder().profile(profile).features(profile.features());
        let mut ship = UnitDef::new("slot_ship", "craft");
        ship.special_energy_max = Fixed::from_int(10);
        for (index, slot) in slots.iter().enumerate() {
            let name = format!("slot_special_{index}");
            let mut weapon = WeaponDef::new(&name, "myotron", WeaponKind::Projectile);
            // Each its own ordnance: no two are one palette mode.
            weapon.ordnance_name = Some(format!("{name}_shot"));
            weapon.a2_special = Some(A2SpecialDef {
                target: A2Target::Immediate, effect: A2Effect::RestoreShields(Fixed::ONE),
                duration: 0, flight: 0, max_targets: 1, hit_condition: 0, projectile: false,
            });
            weapon.raw = Arc::new(sta_odf::resolve(&name, &mut |_| Some(slot.map_or(String::new(), |n| format!("buttonSlot = {n}\n")))).unwrap());
            weapon.base.special = Some(true);
            ship.hardpoints.push(Hardpoint { weapon: DefRef::new(&name), node: String::new(), arc: None });
            build = build.weapon(weapon);
        }
        let db = Arc::new(build.unit(ship).build().unwrap());
        let unit = UnitView {
            id: EntityId(1), def: db.key("slot_ship").unwrap(), owner: PlayerId(1),
            pos: Vec3::ZERO, heading: (Fixed::ZERO, Fixed::ONE), speed: Fixed::ZERO,
            hull: [Fixed::ONE; 2], shields: [[Fixed::ZERO; 2]; 4],
            crew: None, energy: None, autonomy: None,
            flags: UnitFlags::SELECTABLE, progress: None,
        };
        HudFeed {
            view: Arc::new(WorldView { units: vec![unit], ..Default::default() }),
            player: PlayerId(1), selected: vec![EntityId(1)], content: Some(db), ..Default::default()
        }
    }

    #[test]
    fn the_special_list_is_filled_in_hardpoint_order_and_holds_button_resource_weapons() {
        use sta_content::Profile;
        // A button resource weapon on the first hardpoint, a special on the second, both slot 3: the sim counts
        // resource weapons after the other specials, the list is filled in weapon order.
        let mut feed = special_slots_feed(Profile::Fo4, &[Some(3)]);
        let db = feed.content.clone().unwrap();
        let mut build = ContentDb::builder().profile(Profile::Fo4).features(Profile::Fo4.features());
        let mut convert = WeaponDef::new("slot_convert", "resourceweapon", WeaponKind::Projectile);
        convert.resource = Some(sta_content::ResourceWeaponDef { add: [Fixed::ONE; 4], crew: Fixed::ZERO, one_time: false, always_player: false, always_ai: false });
        convert.raw = Arc::new(sta_odf::resolve("slot_convert", &mut |_| Some("buttonSlot = 3\n".into())).unwrap());
        convert.base.special = Some(true);
        build = build.weapon(convert);
        for w in db.weapons().cloned() {
            build = build.weapon(w);
        }
        let mut ship = db.unit(db.key("slot_ship").unwrap()).unwrap().clone();
        ship.hardpoints.insert(0, Hardpoint { weapon: DefRef::new("slot_convert"), node: String::new(), arc: None });
        let db = Arc::new(build.unit(ship).build().unwrap());
        let mut view = (*feed.view).clone();
        view.units[0].def = db.key("slot_ship").unwrap();
        feed.view = Arc::new(view);
        feed.content = Some(db);
        let entries: Vec<_> = (0..2).map(|slot| selected_special_entry(&feed, slot)).collect();
        assert_eq!(entries, vec![Some(9), Some(3)]);
        // Keys are palette places in the Armada II family.
        assert_eq!(shared(&feed).specials, vec![(3, SpecialKind::Resource), (9, SpecialKind::A2(sta_content::A2Target::Immediate))]);
    }

    #[test]
    fn native_shows_a_resource_weapon_only_when_it_is_a_button() {
        use sta_content::Profile;
        let feed = |always: bool, slot: i64| {
            let mut build = ContentDb::builder().profile(Profile::Native).features(Profile::Native.features());
            let mut w = WeaponDef::new("supply", "resourceweapon", WeaponKind::Projectile);
            w.resource = Some(sta_content::ResourceWeaponDef { add: [Fixed::ONE; 4], crew: Fixed::ZERO, one_time: false, always_player: always, always_ai: always });
            w.raw = Arc::new(sta_odf::resolve("supply", &mut |_| Some(format!("buttonSlot = {slot}\n"))).unwrap());
            build = build.weapon(w);
            let mut ship = UnitDef::new("slot_ship", "craft");
            ship.hardpoints.push(Hardpoint { weapon: DefRef::new("supply"), node: String::new(), arc: None });
            let db = Arc::new(build.unit(ship).build().unwrap());
            let unit = UnitView {
                id: EntityId(1), def: db.key("slot_ship").unwrap(), owner: PlayerId(1),
                pos: Vec3::ZERO, heading: (Fixed::ZERO, Fixed::ONE), speed: Fixed::ZERO,
                hull: [Fixed::ONE; 2], shields: [[Fixed::ZERO; 2]; 4],
                crew: None, energy: None, autonomy: None,
                flags: UnitFlags::SELECTABLE, progress: None,
            };
            HudFeed {
                view: Arc::new(WorldView { units: vec![unit], ..Default::default() }),
                player: PlayerId(1), selected: vec![EntityId(1)], content: Some(db), ..Default::default()
            }
        };
        assert_eq!(shared(&feed(false, 1)).specials, vec![(0, SpecialKind::Resource)]);
        assert!(shared(&feed(true, 1)).specials.is_empty(), "always active: no button");
        assert!(shared(&feed(false, 0)).specials.is_empty(), "slot 0: no button");
    }

    /// The craft of [`special_slots_feed`] with two specials, `slot_special_0` and `slot_special_1`, under `tree`
    /// (`None`: no tree); the first own unit's list entries.
    fn gated_entries(profile: sta_content::Profile, tree: Option<&str>) -> Vec<Option<usize>> {
        let feed = special_slots_feed(profile, &[Some(1), Some(2)]);
        let db = (**feed.content.as_ref().unwrap()).clone();
        let db = match tree {
            Some(text) => db.with_tech_tree(sta_content::TechTree::parse("gate.tt", text).0),
            None => db,
        };
        let feed = HudFeed { content: Some(Arc::new(db)), ..feed };
        let db = feed.content.as_deref().unwrap();
        let u = feed.selected_units().into_iter().next().unwrap();
        special_list(db, feed.def(u).unwrap(), &feed.view, u.id).unwrap()
    }

    #[test]
    fn stock_and_3x_special_buttons_need_the_weapon_listed_and_possible_in_the_tree() {
        use sta_content::Profile::{Fo3, Sta2Classic};
        for profile in [Sta2Classic, Fo3] {
            // No tree loaded: nothing to test against.
            assert_eq!(gated_entries(profile, None), vec![Some(1), Some(2)], "{profile:?}");
            // Listed, research not done: still a button (shown greyed).
            assert_eq!(gated_entries(profile, Some("slot_special_0 1 base\nslot_special_1 0\nbase 0\n")), vec![Some(1), Some(2)], "{profile:?}");
            // Not listed under its own name: none; the other keeps its own entry.
            assert_eq!(gated_entries(profile, Some("slot_special_1 0\n")), vec![None, Some(2)], "{profile:?}");
            // Withheld, or behind a `-1` item: none. A `-2` neighbour does not reach dependents.
            assert_eq!(gated_entries(profile, Some("slot_special_0 -2\nslot_special_1 1 gone\ngone -1\n")), vec![None, None], "{profile:?}");
            assert_eq!(gated_entries(profile, Some("slot_special_0 1 kept\nslot_special_1 0\nkept -2\n")), vec![Some(1), Some(2)], "{profile:?}");
        }
    }

    /// [`gated_entries`] under an XML tree `xml` (the hook's file form).
    fn gated_entries_xml(profile: sta_content::Profile, xml: &str) -> Vec<Option<usize>> {
        let feed = special_slots_feed(profile, &[Some(1), Some(2)]);
        let db = (**feed.content.as_ref().unwrap()).clone().with_tech_tree(sta_content::TechTree::parse("gate.xml", xml).0);
        let feed = HudFeed { content: Some(Arc::new(db)), ..feed };
        let db = feed.content.as_deref().unwrap();
        let u = feed.selected_units().into_iter().next().unwrap();
        special_list(db, feed.def(u).unwrap(), &feed.view, u.id).unwrap()
    }

    #[test]
    fn evolution_and_roots_give_a_special_a_button_only_when_their_tree_lists_it_as_buildable() {
        use sta_content::Profile::{FleetOps4, Fo4, Sta1Classic};
        for profile in [FleetOps4, Fo4] {
            assert_eq!(gated_entries(profile, Some("slot_special_1 0\n")), vec![None, Some(2)], "unlisted hides, {profile:?}");
            assert_eq!(gated_entries(profile, Some("slot_special_0 -2\nslot_special_1 0\n")), vec![None, Some(2)], "withheld hides, {profile:?}");
            // Named only inside another entry's requirements: no entry of its own, no button.
            assert_eq!(gated_entries(profile, Some("slot_special_1 0 slot_special_0\n")), vec![None, Some(2)], "{profile:?}");
            // Listed, its requirements unmet but not flagged: the button stays (greyed).
            assert_eq!(gated_entries(profile, Some("slot_special_0 1 absent_yard\nslot_special_1 0\n")), vec![Some(1), Some(2)], "{profile:?}");
        }
        // Armada I has no special-weapon list at all.
        let feed = special_slots_feed(Sta1Classic, &[Some(1)]);
        let db = feed.content.as_deref().unwrap();
        assert!(special_list(db, feed.def(feed.selected_units()[0]).unwrap(), &feed.view, EntityId(1)).is_none());
    }

    #[test]
    fn evolution_and_roots_hide_a_special_while_a_flagged_requirement_is_unmet() {
        use sta_content::Profile::{FleetOps4, Fo3, Fo4};
        // The feed holds a `slot_ship`; nobody holds a `slot_special_1` (a known name: the hook's reader drops
        // unknown ones).
        let tree = |need: &str, flagged: bool| format!(
            "<techtree><object ODF=\"slot_special_0\"><requirement buttonHideUnavailable=\"{flagged}\"><obj>{need}</obj></requirement></object>\
             <object ODF=\"slot_special_1\"></object></techtree>"
        );
        for profile in [FleetOps4, Fo4] {
            assert_eq!(gated_entries_xml(profile, &tree("slot_special_1", true)), vec![None, Some(2)], "unmet, flagged, {profile:?}");
            assert_eq!(gated_entries_xml(profile, &tree("slot_ship", true)), vec![Some(1), Some(2)], "met, flagged, {profile:?}");
            assert_eq!(gated_entries_xml(profile, &tree("slot_special_1", false)), vec![Some(1), Some(2)], "unmet, not flagged, {profile:?}");
        }
        // The 3.x hook keeps the stock tree test: the flag plays no part.
        assert_eq!(gated_entries_xml(Fo3, &tree("slot_special_1", true)), vec![Some(1), Some(2)]);
    }

    #[test]
    fn a_granted_copy_of_an_unlisted_special_keeps_its_button_in_evolution_and_roots() {
        use sta_content::Profile::{FleetOps4, Fo4};
        for profile in [FleetOps4, Fo4] {
            let feed = special_slots_feed(profile, &[Some(1)]);
            let db = (**feed.content.as_ref().unwrap()).clone().with_tech_tree(sta_content::TechTree::parse("gate.tt", "other 0\n").0);
            let def = db.unit(db.key("slot_ship").unwrap()).unwrap();
            let weapon = db.weapon(db.key("slot_special_0").unwrap()).unwrap();
            assert!(!possible(&db, weapon, false, &feed.view, def, EntityId(1)), "{profile:?}");
            assert!(possible(&db, weapon, true, &feed.view, def, EntityId(1)), "granted, {profile:?}");
        }
    }

    #[test]
    fn armada_two_family_special_buttons_follow_the_profiles_list() {
        use sta_content::Profile;
        // Weapon order: slot 0, no key (root template 1), 3, 3 again, 312, -1.
        let slots = [Some(0), None, Some(3), Some(3), Some(312), Some(-1)];
        for profile in Profile::ALL {
            let feed = special_slots_feed(profile, &slots);
            let shown: Vec<u8> = shared(&feed).specials.iter().map(|(slot, _)| *slot).collect();
            if profile.is_armada2() {
                // The duplicate and the oversized slot take the last two free places.
                let last = if profile == Profile::Fo4 { 9 } else { 6 };
                assert_eq!(shown, vec![1, 3, last - 1, last], "{profile:?}");
                let entries: Vec<_> = (0..6).map(|slot| selected_special_entry(&feed, slot)).collect();
                let last = usize::from(last);
                assert_eq!(entries, vec![None, Some(1), Some(3), Some(last), Some(last - 1), None], "{profile:?}");
            } else {
                // Native and Armada I keep their own rules: only slot -1 is hidden here, in weapon order.
                assert_eq!(shown, vec![0, 1, 2, 3, 4], "{profile:?}");
                assert_eq!(selected_special_entry(&feed, 1), None, "{profile:?}");
            }
        }
        // Once the named places fill, the final fallback is the hidden place zero.
        for profile in Profile::ALL {
            let feed = special_slots_feed(profile, &[Some(1); 11]);
            let visible = match profile {
                Profile::Fo4 => 9,
                p if p.is_armada2() => 6,
                _ => 11,
            };
            assert_eq!(shared(&feed).specials.len(), visible, "{profile:?}");
            if profile.is_armada2() {
                assert_eq!(selected_special_entry(&feed, visible as u8), Some(0));
                assert_eq!(selected_special_entry(&feed, visible as u8 + 1), None);
            }
        }
    }

    #[test]
    fn roots_upper_places_keep_their_weapons_through_overflow_and_selection_merge() {
        use sta_content::Profile;
        let slots = [6, 7, 8, 2].map(Some);
        let feed = special_slots_feed(Profile::Fo4, &slots);
        let keys = |f: &HudFeed| shared(f).specials.iter().map(|(key, _)| *key).collect::<Vec<_>>();
        assert_eq!(keys(&feed), [2, 6, 7, 8]);
        for (key, slot) in [(2, 3), (6, 0), (7, 1), (8, 2)] {
            assert_eq!(press(&feed, key), vec![(vec![EntityId(1)], slot)]);
        }
        for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4] {
            assert_eq!(keys(&special_slots_feed(profile, &slots)), [2, 4, 5, 6], "{profile:?}");
        }

        // Two high slots overflow in hardpoint order. The second ship's
        // conflicting entry uses the selection list's own last place.
        let ships: [&[(&str, Option<&str>, i64)]; 2] = [
            &[("p", Some("p_shot"), 8), ("q", Some("q_shot"), 9),
              ("r", Some("r_shot"), 10), ("s", Some("s_shot"), 11)],
            &[("q", Some("q_shot"), 9), ("t", Some("t_shot"), 9)],
        ];
        let feed = mixed_feed(Profile::Fo4, &ships);
        assert_eq!(keys(&feed), [6, 7, 8, 9, 54]);
        assert_eq!(press(&feed, 6), vec![(vec![EntityId(1)], 3)]);
        assert_eq!(press(&feed, 7), vec![(vec![EntityId(1)], 2)]);
        assert_eq!(press(&feed, 9), vec![(vec![EntityId(2)], 0), (vec![EntityId(1)], 1)]);
        assert_eq!(press(&feed, 54), vec![(vec![EntityId(2)], 1)]);
    }

    #[test]
    fn armada_two_family_lists_only_weapons_with_the_special_key() {
        use sta_content::Profile;
        // Weapon order: the `special` key absent, 0, `true` (the Armada II family engines take the word), 2 (any
        // nonzero value); every one names place 2. Read through the content reader under the classic value rules.
        let ships: [&[(&str, Option<&str>, i64)]; 1] = [&[
            ("flag_absent", Some("flag_absent_shot"), 2), ("flag_zero", Some("flag_zero_shot"), 2),
            ("flag_true", Some("flag_true_shot"), 2), ("flag_two", Some("flag_two_shot"), 2),
        ]];
        let flag = |w: &mut WeaponDef| {
            let special = match w.odf.as_str() {
                "flag_absent" => "",
                "flag_zero" => "special = 0\n",
                "flag_true" => "special = true\n",
                _ => "special = 2\n",
            };
            let raw = sta_odf::resolve(&w.odf, &mut |_| Some(format!("{special}buttonSlot = 2\n"))).unwrap()
                .with_value_rules(sta_odf::ValueRules::Classic);
            w.base.special = sta_content::weapon::weapon_def(&w.odf, &raw, None, &mut Vec::new()).0.base.special;
            w.raw = Arc::new(raw);
        };
        for profile in Profile::ALL {
            let feed = mixed_feed_with(profile, &ships, &flag, &|_| {});
            let keys: Vec<u8> = shared(&feed).specials.iter().map(|(key, _)| *key).collect();
            if profile.is_armada2() {
                // Only the two with the key set take places: the first finds place 2 free, the second the highest.
                let last = if profile == Profile::Fo4 { 9 } else { 6 };
                assert_eq!(keys, vec![2, last], "{profile:?}");
                let entries: Vec<_> = (0..4).map(|slot| selected_special_entry(&feed, slot)).collect();
                assert_eq!(entries, vec![None, None, Some(2), Some(usize::from(last))], "{profile:?}");
            } else {
                // Native and Armada I do not read the key for their buttons.
                assert_eq!(keys.len(), 4, "{profile:?}");
            }
        }
    }

    /// One selected own craft per entry of `ships`, each mounting the given specials (name, ordnance, `buttonSlot`),
    /// all of one weapon class. Invented names.
    fn mixed_feed(profile: sta_content::Profile, ships: &[&[(&str, Option<&str>, i64)]]) -> HudFeed {
        mixed_feed_with(profile, ships, &|_| {}, &|_| {})
    }

    /// [`mixed_feed`] with each weapon and the profile's features adjusted.
    pub(in crate::ui::hud) fn mixed_feed_with(
        profile: sta_content::Profile, ships: &[&[(&str, Option<&str>, i64)]],
        adjust: &dyn Fn(&mut WeaponDef), adjust_features: &dyn Fn(&mut sta_content::Features),
    ) -> HudFeed {
        use sta_content::{A2Effect, A2SpecialDef, A2Target};
        let mut features = profile.features();
        adjust_features(&mut features);
        let mut build = ContentDb::builder().profile(profile).features(features);
        let mut weapons = std::collections::BTreeSet::new();
        let mut units = Vec::new();
        for (index, specials) in ships.iter().enumerate() {
            let mut ship = UnitDef::new(&format!("mix_ship_{index}"), "craft");
            ship.special_energy_max = Fixed::from_int(10);
            for &(name, ordnance, slot) in specials.iter() {
                if weapons.insert(name) {
                    let mut weapon = WeaponDef::new(name, "myotron", WeaponKind::Projectile);
                    weapon.ordnance_name = ordnance.map(str::to_owned);
                    weapon.a2_special = Some(A2SpecialDef {
                        target: A2Target::Immediate, effect: A2Effect::RestoreShields(Fixed::ONE),
                        duration: 0, flight: 0, max_targets: 1, hit_condition: 0, projectile: false,
                    });
                    weapon.raw = Arc::new(sta_odf::resolve(name, &mut |_| Some(format!("buttonSlot = {slot}\n"))).unwrap());
                    weapon.base.special = Some(true);
                    adjust(&mut weapon);
                    build = build.weapon(weapon);
                }
                ship.hardpoints.push(Hardpoint { weapon: DefRef::new(name), node: String::new(), arc: None });
            }
            build = build.unit(ship);
        }
        let db = Arc::new(build.build().unwrap());
        for index in 0..ships.len() {
            units.push(UnitView {
                id: EntityId(index as u32 + 1), def: db.key(&format!("mix_ship_{index}")).unwrap(), owner: PlayerId(1),
                pos: Vec3::ZERO, heading: (Fixed::ZERO, Fixed::ONE), speed: Fixed::ZERO,
                hull: [Fixed::ONE; 2], shields: [[Fixed::ZERO; 2]; 4],
                crew: None, energy: None, autonomy: None,
                flags: UnitFlags::SELECTABLE, progress: None,
            });
        }
        let selected = units.iter().map(|u| u.id).collect();
        HudFeed {
            view: Arc::new(WorldView { units, ..Default::default() }),
            player: PlayerId(1), selected, content: Some(db), ..Default::default()
        }
    }

    /// The `Order::Special`s (units, slot) a press of the button `key` gives.
    fn press(feed: &HudFeed, key: u8) -> Vec<(Vec<EntityId>, u8)> {
        crate::ui::hud::model::press_commands(feed, &Act::Special(key)).into_iter().filter_map(|(kind, _)| match kind {
            CommandKind::Order(Order::Special { units, slot, target: Target::None }) => Some((units, slot)),
            CommandKind::Order(Order::SpecialPressed { .. }) => None,
            other => panic!("{other:?}"),
        }).collect()
    }

    /// The units a press of the button `key` reaches whose weapon it leaves as it is.
    fn left_alone(feed: &HudFeed, key: u8, press: SpecialPress) -> Vec<(Vec<EntityId>, u8)> {
        crate::ui::hud::model::special_press(feed, key, press).into_iter().filter_map(|(kind, _)| match kind {
            CommandKind::Order(Order::SpecialPressed { units, slot }) => Some((units, slot)),
            _ => None,
        }).collect()
    }

    /// The button of a fusing weapon needs enough ships selected; its press is one order to all of them, wherever
    /// each mounts the weapon and also to one without it.
    #[test]
    fn a_fusing_weapon_orders_its_ships_together_once_there_are_enough() {
        use sta_content::def::{FederationWeaponDef, MultiShipRow};
        let fuse = ("join", None, 1);
        let ships: [&[(&str, Option<&str>, i64)]; 4] = [&[fuse], &[("other", Some("other_shot"), 2), fuse], &[], &[("other", Some("other_shot"), 2)]];
        for profile in [sta_content::Profile::Sta2Classic, sta_content::Profile::Fo4] {
            let mut feed = mixed_feed_with(profile, &ships, &|w| if w.odf == "join" {
                let gather = sta_content::A2Effect::Fuse { initial: Fixed::ONE, final_distance: Fixed::ONE, gather: 100, saucer: true, metal: Fixed::ZERO };
                w.a2_special.as_mut().unwrap().effect = gather;
                let rows = ["mix_ship_0", "mix_ship_1", "mix_ship_2"].map(|class| MultiShipRow { class: class.into(), min: 1, max: 1 }).into();
                w.federation = Some(FederationWeaponDef::Fuse { combined: "mix_ship_3".into(), rows });
            }, &|_| {});
            let key = commands_key(&feed, "join");
            assert_eq!(press(&feed, key), [(vec![EntityId(1), EntityId(2), EntityId(3)], 0)], "{profile:?}");
            feed.selected = vec![EntityId(1), EntityId(2), EntityId(4)];
            let key = commands_key(&feed, "join");
            assert!(press(&feed, key).is_empty(), "{profile:?}: a ship is missing");
        }
    }

    #[test]
    fn armada_two_family_palette_unites_the_selected_craft_specials() {
        use sta_content::Profile;
        // Two craft, each with its own special that names place 2.
        let ships: [&[(&str, Option<&str>, i64)]; 2] = [&[("mix_a", Some("mix_a_shot"), 2)], &[("mix_b", Some("mix_b_shot"), 2)]];
        for profile in Profile::ALL {
            let feed = mixed_feed(profile, &ships);
            let keys: Vec<u8> = shared(&feed).specials.iter().map(|(key, _)| *key).collect();
            if profile.is_armada2() {
                // The second craft's special finds place 2 taken and takes the palette list's highest free place.
                let last = if profile == Profile::Sta2Classic { 11 } else { 54 };
                assert_eq!(keys, vec![2, last], "{profile:?}");
                assert_eq!(press(&feed, 2), vec![(vec![EntityId(1)], 0)], "{profile:?}");
                assert_eq!(press(&feed, last), vec![(vec![EntityId(2)], 0)], "{profile:?}");
            } else {
                // Native and Armada I keep only what every unit shares at one slot: the first slot, one order.
                assert!(keys.iter().all(|&key| key == 0), "{profile:?}");
                if !keys.is_empty() {
                    assert_eq!(press(&feed, 0), vec![(vec![EntityId(1), EntityId(2)], 0)], "{profile:?}");
                }
            }
        }
    }

    #[test]
    fn a_weapon_of_the_same_mode_shares_one_button_and_each_craft_fires_its_own() {
        use sta_content::Profile;
        // The first craft carries the shared mode at its second slot, the second craft at its first; the
        // second craft's copy names another place.
        let ships: [&[(&str, Option<&str>, i64)]; 2] = [
            &[("mix_own", Some("mix_own_shot"), 1), ("mix_shared", Some("mix_shared_shot"), 3)],
            &[("mix_shared_copy", Some("mix_shared_shot"), 3)],
        ];
        for profile in Profile::ALL.into_iter().filter(|p| p.is_armada2()) {
            let feed = mixed_feed(profile, &ships);
            assert_eq!(shared(&feed).specials.iter().map(|(key, _)| *key).collect::<Vec<_>>(), vec![1, 3], "{profile:?}");
            // One order per distinct slot: each craft at its own weapon.
            assert_eq!(press(&feed, 3), vec![(vec![EntityId(2)], 0), (vec![EntityId(1)], 1)], "{profile:?}");
        }
        // Same class and ordnance but another `buttonSlot`: one mode in stock Armada II, two where a Fleet
        // Operations hook compares the slot too.
        let ships: [&[(&str, Option<&str>, i64)]; 2] = [&[("mix_x", Some("mix_shot"), 2)], &[("mix_y", Some("mix_shot"), 4)]];
        for profile in Profile::ALL.into_iter().filter(|p| p.is_armada2()) {
            let keys: Vec<u8> = shared(&mixed_feed(profile, &ships)).specials.iter().map(|(key, _)| *key).collect();
            assert_eq!(keys, if profile.has_fo_hook() { vec![2, 4] } else { vec![2] }, "{profile:?}");
        }
        // Within one craft too: a second weapon of the mode takes no place of its own.
        let ships: [&[(&str, Option<&str>, i64)]; 1] = [&[("mix_x", None, 2), ("mix_y", None, 2)]];
        let keys: Vec<u8> = shared(&mixed_feed(Profile::Sta2Classic, &ships)).specials.iter().map(|(key, _)| *key).collect();
        assert_eq!(keys, vec![2]);
        assert_eq!(shared(&mixed_feed(Profile::Native, &ships)).specials.len(), 2, "Native keeps every special");
    }

    #[test]
    fn a_press_on_a_partly_active_button_switches_off_those_that_are_on() {
        use sta_content::Profile;
        let ships: [&[(&str, Option<&str>, i64)]; 2] = [&[("mix_toggle", None, 2)], &[("mix_toggle", None, 2)]];
        for profile in Profile::ALL {
            let mut feed = mixed_feed(profile, &ships);
            let key = shared(&feed).specials[0].0;
            Arc::make_mut(&mut feed.view).a1_specials.active = vec![(EntityId(2), 0)];
            let expected = if profile.is_armada2() { vec![EntityId(2)] } else { vec![EntityId(1), EntityId(2)] };
            assert_eq!(press(&feed, key), vec![(expected, 0)], "{profile:?}");
            // The press still counts as a command to the craft it leaves alone.
            assert_eq!(left_alone(&feed, key, SpecialPress::Plain), if profile.is_armada2() { vec![(vec![EntityId(1)], 0)] } else { vec![] }, "{profile:?}");
            assert_eq!(left_alone(&feed, key, SpecialPress::SwitchOn), if profile.is_armada2() { vec![(vec![EntityId(2)], 0)] } else { vec![] }, "{profile:?}");
            // With Shift the press switches on: only the craft that has it off takes the order.
            let on: Vec<_> = crate::ui::hud::model::special_press(&feed, key, SpecialPress::SwitchOn).into_iter()
                .filter(|(kind, _)| matches!(kind, CommandKind::Order(Order::Special { .. }))).map(|(_, units)| units).collect();
            let expected = if profile.is_armada2() { vec![EntityId(1)] } else { vec![EntityId(1), EntityId(2)] };
            assert_eq!(on, vec![expected], "{profile:?}");
        }
    }

    #[test]
    fn a_press_on_a_partly_active_point_defence_switches_off_those_that_are_on() {
        use sta_content::Profile;
        let ships: [&[(&str, Option<&str>, i64)]; 2] = [&[("mix_pd", None, 2)], &[("mix_pd", None, 2)]];
        let pd = |w: &mut WeaponDef| { w.kind = WeaponKind::PointDefence; w.a2_special = None; };
        let cycles = |f: &mut sta_content::Features| { f.pd_energy = true; f.point_defense_cycles = true; };
        for profile in Profile::ALL {
            let mut feed = mixed_feed_with(profile, &ships, &pd, &cycles);
            let Some(&(key, SpecialKind::PointDefence)) = shared(&feed).specials.first() else { panic!("{profile:?}: no point-defence button") };
            Arc::make_mut(&mut feed.view).active_point_defence = vec![(EntityId(2), 0)];
            let expected = if profile.is_armada2() { vec![EntityId(2)] } else { vec![EntityId(1), EntityId(2)] };
            assert_eq!(press(&feed, key), vec![(expected, 0)], "{profile:?}");
        }
    }

    /// Two own craft with an aimed special, the first at its second slot, the second at its first; an enemy craft
    /// (unit 3) to aim at. Invented names.
    fn aimed_feed(profile: sta_content::Profile) -> HudFeed {
        let ships: [&[(&str, Option<&str>, i64)]; 2] = [
            &[("mix_own", Some("mix_own_shot"), 1), ("mix_aimed", Some("mix_aimed_shot"), 3)],
            &[("mix_aimed_copy", Some("mix_aimed_shot"), 3)],
        ];
        let aimed = |w: &mut WeaponDef| {
            if w.odf.starts_with("mix_aimed") {
                w.a2_special.as_mut().unwrap().target = sta_content::A2Target::Entity;
                w.range = Fixed::from_int(1000);
                w.base.targets.enemy_craft = Some(true);
                w.base.targets.allied_craft = Some(true);
            }
        };
        let mut feed = mixed_feed_with(profile, &ships, &aimed, &|_| {});
        let view = Arc::make_mut(&mut feed.view);
        let mut enemy = view.units[0].clone();
        enemy.id = EntityId(3);
        enemy.owner = PlayerId(2);
        view.units.push(enemy);
        view.players = vec![sta_sim::view::PlayerView {
            id: PlayerId(1), team: sta_sim::TeamId(1), crew: None,
            resources: Vec::new(), officers: [Fixed::ZERO; 2], eliminated: false,
            relations: vec![(PlayerId(2), sta_sim::view::Relation::Enemy)],
        }];
        feed
    }

    /// The (units, slot) of each special order an aimed pick of `target` gives.
    fn aim(feed: &HudFeed, key: u8, target: EntityId) -> Vec<(Vec<EntityId>, u8)> {
        let (orders, _) = crate::ui::hud::target_order(feed, crate::ui::hud::model::TargetMode::Special(key), Some(target), None)
            .unwrap_or_default();
        orders.into_iter().map(|order| match order {
            Order::Special { units, slot, target: Target::Entity(at) } if at == target => (units, slot),
            other => panic!("{other:?}"),
        }).collect()
    }

    #[test]
    fn an_aimed_special_fires_each_craft_at_its_own_slot() {
        use sta_content::Profile;
        for profile in Profile::ALL.into_iter().filter(|p| p.is_armada2()) {
            let feed = aimed_feed(profile);
            assert_eq!(aim(&feed, 3, EntityId(3)), vec![(vec![EntityId(2)], 0), (vec![EntityId(1)], 1)], "{profile:?}");
        }
    }

    #[test]
    fn a_selected_craft_picked_as_the_target_does_not_fire_at_itself() {
        use sta_content::Profile;
        for profile in Profile::ALL.into_iter().filter(|p| p.is_armada2()) {
            let feed = aimed_feed(profile);
            // The second craft is the pick: only the first fires.
            assert_eq!(aim(&feed, 3, EntityId(2)), vec![(vec![EntityId(1)], 1)], "{profile:?}");
        }
    }

    #[test]
    fn a_partly_active_button_is_lit_as_each_game_draws_it() {
        use sta_content::Profile;
        let ships: [&[(&str, Option<&str>, i64)]; 2] = [&[("mix_toggle", None, 2)], &[("mix_toggle", None, 2)]];
        for profile in Profile::ALL {
            let mut feed = mixed_feed(profile, &ships);
            let key = shared(&feed).specials[0].0;
            Arc::make_mut(&mut feed.view).a1_specials.active = vec![(EntityId(2), 0)];
            // Stock Armada II draws a partly active button as an enabled one; the others light it.
            assert_eq!(crate::ui::hud::stock::special_lit(&feed, key), profile != Profile::Sta2Classic, "{profile:?}");
            Arc::make_mut(&mut feed.view).a1_specials.active = vec![(EntityId(1), 0), (EntityId(2), 0)];
            assert!(crate::ui::hud::stock::special_lit(&feed, key), "{profile:?}");
        }
    }

    #[test]
    fn a_recharging_craft_counts_for_the_light_and_the_press() {
        use sta_content::Profile;
        let ships: [&[(&str, Option<&str>, i64)]; 2] = [&[("mix_toggle", None, 2)], &[("mix_toggle", None, 2)]];
        for profile in Profile::ALL.into_iter().filter(|p| p.is_armada2()) {
            let mut feed = mixed_feed(profile, &ships);
            let key = shared(&feed).specials[0].0;
            // The first craft is recharging with its weapon off, the second has it on: stock Armada II lights the button
            // only when all have it on.
            Arc::make_mut(&mut feed.view).a1_specials.cooling = vec![(EntityId(1), 0)];
            Arc::make_mut(&mut feed.view).a1_specials.active = vec![(EntityId(2), 0)];
            assert_eq!(crate::ui::hud::stock::special_lit(&feed, key), profile != Profile::Sta2Classic, "{profile:?}");
            // A plain press switches it off on the craft that has it on; Shift switches it on for the recharging one.
            assert_eq!(press(&feed, key), vec![(vec![EntityId(2)], 0)], "{profile:?}");
            let on: Vec<_> = crate::ui::hud::model::special_press(&feed, key, SpecialPress::SwitchOn).into_iter()
                .filter(|(kind, _)| matches!(kind, CommandKind::Order(Order::Special { .. }))).map(|(_, units)| units).collect();
            assert_eq!(on, vec![vec![EntityId(1)]], "{profile:?}");
            // With the weapon off everywhere a plain press goes to both, ready or not.
            Arc::make_mut(&mut feed.view).a1_specials.active.clear();
            assert!(!crate::ui::hud::stock::special_lit(&feed, key), "{profile:?}");
            assert_eq!(press(&feed, key), vec![(vec![EntityId(1), EntityId(2)], 0)], "{profile:?}");
        }
    }

    #[test]
    fn a_cloak_button_switches_the_whole_selection_one_way() {
        use sta_content::Profile;
        use sta_sim::view::{CloakPhase, CloakRow};
        let ships: [&[(&str, Option<&str>, i64)]; 3] = [&[("mix_cloak", None, 2)]; 3];
        let cloak = |w: &mut WeaponDef| { w.class = sta_content::ClassLabel::new("cloakingdevice"); w.a2_special = None; };
        let (one, two, three) = (EntityId(1), EntityId(2), EntityId(3));
        let ordered = |feed: &HudFeed, key, how| -> Vec<Vec<EntityId>> {
            crate::ui::hud::model::special_press(feed, key, how).into_iter()
                .filter(|(kind, _)| matches!(kind, CommandKind::Order(Order::Special { .. }))).map(|(_, units)| units).collect()
        };
        for profile in Profile::ALL {
            let mut feed = mixed_feed_with(profile, &ships, &cloak, &|_| {});
            let Some(&(key, SpecialKind::Cloak)) = shared(&feed).specials.first() else { panic!("{profile:?}: no cloak button") };
            let all = vec![vec![one, two, three]];
            assert_eq!(ordered(&feed, key, SpecialPress::Plain), all, "{profile:?}: none is cloaked");
            assert!(!crate::ui::hud::stock::special_lit(&feed, key), "{profile:?}");
            // The first cloaks, the second is cloaked, the third is coming out of its cloak.
            Arc::make_mut(&mut feed.view).cloak_rows = [(one, CloakPhase::Engaging), (two, CloakPhase::Cloaked), (three, CloakPhase::Disengaging)]
                .map(|(id, phase)| CloakRow { id, phase, left: 5, total: 10 }).to_vec();
            if profile.is_armada2() {
                assert_eq!(ordered(&feed, key, SpecialPress::Plain), vec![vec![one, two]], "{profile:?}: off");
                assert_eq!(ordered(&feed, key, SpecialPress::SwitchOn), vec![vec![three]], "{profile:?}: on with Shift");
                assert_eq!(crate::ui::hud::stock::special_lit(&feed, key), profile != Profile::Sta2Classic, "{profile:?}");
            } else {
                assert_eq!(ordered(&feed, key, SpecialPress::Plain), all, "{profile:?}: each toggles its own");
            }
        }
    }

    #[test]
    fn a_press_orders_every_carrier_ready_or_not() {
        use sta_content::Profile;
        // Four craft: three carry the weapon, one carries another.
        let ships: [&[(&str, Option<&str>, i64)]; 4] = [
            &[("mix_toggle", None, 2)], &[("mix_toggle", None, 2)], &[("mix_other", Some("mix_other_shot"), 3)], &[("mix_toggle", None, 2)],
        ];
        for profile in Profile::ALL.into_iter().filter(|p| p.is_armada2()) {
            let mut feed = mixed_feed_with(profile, &ships, &|w| w.energy_cost = Fixed::from_int(5), &|_| {});
            let key = commands_key(&feed, "mix_toggle");
            let all = vec![(vec![EntityId(1), EntityId(2), EntityId(4)], 0)];
            assert_eq!(press(&feed, key), all, "{profile:?}: all ready");
            {
                let view = Arc::make_mut(&mut feed.view);
                view.a1_specials.cooling = vec![(EntityId(1), 0)];
                view.units[1].flags = view.units[1].flags.with(UnitFlags::WEAPONS_OFF, true);
                view.units[3].energy = Some([Fixed::ZERO, Fixed::from_int(10)]);
            }
            assert_eq!(press(&feed, key), all, "{profile:?}: recharging, weapons off, short of energy");
            // No craft is ready now, yet the button stays enabled and unlit.
            assert!(!crate::ui::hud::stock::special_lit(&feed, key), "{profile:?}");
            let button = crate::ui::hud::model::grid(&feed, crate::ui::hud::model::Page::Top).into_iter()
                .find(|b| b.act == Act::Special(key)).unwrap();
            assert_eq!(button.look, crate::ui::hud::model::Look::Ready, "{profile:?}");
            // A craft held in stasis takes none.
            Arc::make_mut(&mut feed.view).a1_specials.stasis = vec![EntityId(1)];
            assert_eq!(press(&feed, key), vec![(vec![EntityId(2), EntityId(4)], 0)], "{profile:?}: stasis");
        }
    }

    /// The palette key of the button of the weapon `odf`.
    fn commands_key(feed: &HudFeed, odf: &str) -> u8 {
        let db = feed.content.as_deref().unwrap();
        palette_specials(feed).into_iter().find(|s| db.weapon(s.weapon).is_some_and(|w| w.odf == odf)).unwrap().key
    }

    #[test]
    fn a_weapon_that_starts_on_lights_its_button_also_while_it_waits() {
        use sta_content::Profile;
        let ships: [&[(&str, Option<&str>, i64)]; 2] = [&[("mix_toggle", None, 2)], &[("mix_toggle", None, 2)]];
        let starts_on = |w: &mut WeaponDef| w.starts_toggled_on = true;
        for profile in Profile::ALL.into_iter().filter(|p| p.has_fo_hook()) {
            let mut feed = mixed_feed_with(profile, &ships, &starts_on, &|_| {});
            let key = shared(&feed).specials[0].0;
            assert!(crate::ui::hud::stock::special_lit(&feed, key), "{profile:?}");
            Arc::make_mut(&mut feed.view).a1_specials.cooling = vec![(EntityId(1), 0), (EntityId(2), 0)];
            assert!(crate::ui::hud::stock::special_lit(&feed, key), "{profile:?}: recharging");
        }
    }

    #[test]
    fn an_enabled_button_asks_only_for_the_technology() {
        use sta_content::{A1SpecialDef, A1SpecialKind, Profile};
        use crate::ui::hud::model::Look;
        // Each kind by the button's name: a point defence short of energy, a special shared with Armada I that waits.
        let ships: [&[(&str, Option<&str>, i64)]; 1] = [&[("mix_pd", Some("mix_pd_shot"), 2), ("mix_shared", Some("mix_shared_shot"), 3)]];
        let adjust = |w: &mut WeaponDef| {
            w.a2_special = None;
            w.energy_cost = Fixed::from_int(5);
            if w.odf == "mix_pd" {
                w.kind = WeaponKind::PointDefence;
            } else {
                w.a1_special = Some(A1SpecialDef {
                    kind: A1SpecialKind::Reflector, duration_ticks: 1, flight_ticks: 0, radius: Fixed::ZERO, limit: 0,
                    bonus_damage: Fixed::ZERO, reflect_missile: true, reflect_beam: true, reflect_chance: None,
                    hit_condition: 0, shields_returned: Fixed::ZERO, detect_class: 0,
                });
            }
        };
        let energy_rule = |f: &mut sta_content::Features| { f.pd_energy = true; f.point_defense_cycles = true; };
        for profile in Profile::ALL {
            let mut feed = mixed_feed_with(profile, &ships, &adjust, &energy_rule);
            {
                let view = Arc::make_mut(&mut feed.view);
                view.units[0].energy = Some([Fixed::ZERO, Fixed::from_int(10)]);
                view.a1_specials.cooling = vec![(EntityId(1), 0), (EntityId(1), 1)];
            }
            let looks = |feed: &HudFeed| -> Vec<Look> {
                grid(feed, Page::Top).into_iter().filter(|b| matches!(b.act, Act::Special(_))).map(|b| b.look).collect()
            };
            let enabled = if profile.is_armada2() { Look::Ready } else { Look::Locked };
            assert_eq!(looks(&feed), vec![enabled; 2], "{profile:?}: not ready");
            // The press reaches the craft all the same.
            let pressed = palette_specials(&feed).iter().filter(|s| !press(&feed, s.key).is_empty()).count();
            assert_eq!(pressed, if profile.is_armada2() { 2 } else { 0 }, "{profile:?}");
            // Listed, but its requirement is not met: greyed in every game.
            let tree = sta_content::TechTree::parse("gate.tt", "mix_pd 1 mix_yard\nmix_shared 1 mix_yard\n").0;
            let db = (**feed.content.as_ref().unwrap()).clone().with_tech_tree(tree);
            feed.content = Some(Arc::new(db));
            if profile.is_armada2() {
                assert_eq!(looks(&feed), vec![Look::Locked; 2], "{profile:?}: not researched");
            }
        }
    }

    /// Armada II family: an aimed special shared with Armada I is offered while it recharges or is short of energy, as every
    /// other is, by button, pick and hotkey; the sim takes the order. Armada I and Native: only when ready.
    #[test]
    fn an_aimed_special_shared_with_armada_one_is_offered_ready_or_not() {
        use sta_content::{A1SpecialDef, A1SpecialKind, Profile};
        use crate::ui::hud::model::{Look, TargetMode};
        let ships: [&[(&str, Option<&str>, i64)]; 1] = [&[("mix_aimed", Some("mix_aimed_shot"), 2)]];
        for kind in [A1SpecialKind::Gemini, A1SpecialKind::EngineeringTeam, A1SpecialKind::Stasis] {
            let adjust = |w: &mut WeaponDef| { w.a2_special = None; w.a1_special = Some(A1SpecialDef::new(kind)); w.energy_cost = Fixed::from_int(5); };
            for profile in Profile::ALL {
                let mut feed = mixed_feed_with(profile, &ships, &adjust, &|_| {});
                let offered = |feed: &HudFeed| {
                    let key = palette_specials(feed)[0].key;
                    let button = grid(feed, Page::Top).into_iter().find(|b| b.act == Act::Target(TargetMode::Special(key))).unwrap();
                    let hotkey = crate::ui::hud::special_hotkeys::special_hotkey(feed, "mix_aimed", None, false).is_some();
                    (button.look == Look::Ready, crate::ui::hud::target_mode_available(feed, TargetMode::Special(key)), hotkey)
                };
                assert_eq!(offered(&feed), (true, true, profile.is_armada2()), "{profile:?} {kind:?}: ready");
                Arc::make_mut(&mut feed.view).a1_specials.cooling = vec![(EntityId(1), 0)];
                let family = profile.is_armada2();
                assert_eq!(offered(&feed), (family, family, family), "{profile:?} {kind:?}: recharging");
                feed.weapon_waits = vec![sta_sim::combat::weapons::WeaponWait { unit: EntityId(1), mount: 0, left: 5, whole: 10 }];
                let fill = crate::ui::hud::recharge_fill::special_fill(&feed, palette_specials(&feed)[0].key);
                assert_eq!(fill, profile.is_fleet_ops4_family().then_some(0.5), "{profile:?} {kind:?}: the fill");
                let view = Arc::make_mut(&mut feed.view);
                view.a1_specials.cooling.clear();
                view.units[0].energy = Some([Fixed::ONE, Fixed::from_int(10)]);
                assert_eq!(offered(&feed), (family, family, family), "{profile:?} {kind:?}: short of energy");
            }
        }
    }

    #[test]
    fn a_special_buttons_picture_is_the_weapon_files_name_in_every_kind() {
        use sta_content::Profile;
        let ships: [&[(&str, Option<&str>, i64)]; 1] = [&[
            ("mix_plain", Some("mix_plain_shot"), 1), ("mix_pd", Some("mix_pd_shot"), 2), ("mix_cloak", Some("mix_cloak_shot"), 3),
        ]];
        let adjust = |w: &mut WeaponDef| match w.odf.as_str() {
            "mix_pd" => { w.kind = WeaponKind::PointDefence; w.a2_special = None; }
            "mix_cloak" => { w.class = sta_content::ClassLabel::new("cloakingdevice"); w.a2_special = None; }
            _ => {}
        };
        let energy_rule = |f: &mut sta_content::Features| { f.pd_energy = true; f.point_defense_cycles = true; };
        for profile in Profile::ALL {
            let feed = mixed_feed_with(profile, &ships, &adjust, &energy_rule);
            let mut names: Vec<Vec<String>> = grid(&feed, Page::Top).into_iter()
                .filter(|b| matches!(b.act, Act::Special(_))).map(|b| b.sprite_names).collect();
            names.sort();
            let expected = ["mix_cloak", "mix_pd", "mix_plain"].map(|stem| {
                let button = format!("b_{stem}");
                if profile.is_armada2() { vec![button] } else { vec![button, stem.to_owned()] }
            });
            assert_eq!(names, expected, "{profile:?}");
        }
    }

    /// #2341: a special without its project has no place in a list, one merged into the hidden first place has one but no
    /// button. Its hotkey finds the second, and orders it.
    #[test]
    fn a_special_without_its_project_and_one_in_the_hidden_place_are_told_apart() {
        use sta_content::Profile::Fo4;
        // Eleven specials that all name place 1: the tenth takes the hidden place 0, the eleventh gets none.
        let feed = special_slots_feed(Fo4, &[Some(1); 11]);
        let hidden = |feed: &HudFeed| -> (Option<usize>, bool) {
            let shown = palette_specials(feed).iter().any(|s| Some(s.weapon) == feed.content.as_deref().unwrap().key("slot_special_9"));
            (selected_special_entry(feed, 9), shown)
        };
        assert_eq!(hidden(&feed), (Some(0), false), "a place, but no button");
        // The same weapon left out of the technology tree: no place, and the next one moves up into the hidden place.
        let listed: String = (0..11).filter(|n| *n != 9).map(|n| format!("slot_special_{n} 0\n")).collect();
        let db = (**feed.content.as_ref().unwrap()).clone().with_tech_tree(sta_content::TechTree::parse("gate.tt", &listed).0);
        let gated = HudFeed { content: Some(Arc::new(db)), ..feed.clone() };
        assert_eq!(hidden(&gated), (None, false), "no place");
        assert_eq!(selected_special_entry(&gated, 10), Some(0));
        // The hotkey asks the technology alone: it reaches the weapon in the hidden place, not the one without its project.
        use crate::ui::hud::special_hotkeys::special_hotkey;
        assert!(special_hotkey(&feed, "slot_special_9", None, false).is_some());
        assert!(special_hotkey(&gated, "slot_special_9", None, false).is_none());
        assert!(special_hotkey(&gated, "slot_special_10", None, false).is_some());
    }

    #[test]
    fn specials_require_same_supported_slot_and_weapon_capability() {
        let fake = sta_content::fake::db();
        let mut build = ContentDb::builder()
            .profile(fake.profile())
            .features(fake.features().clone());
        for w in fake.weapons() {
            build = build.weapon(w.clone());
        }
        build = build.weapon(WeaponDef::new(
            "test_cloak",
            "cloakingdevice",
            WeaponKind::Beam,
        ));
        build = build.weapon(WeaponDef::new(
            "test_cloak_other",
            "cloakingdeviceimp",
            WeaponKind::Beam,
        ));
        build = build.weapon(WeaponDef::new(
            "test_unknown",
            "test_special",
            WeaponKind::Beam,
        ));
        for u in fake.units() {
            let mut u = u.clone();
            if u.odf == "fx_cruiser" || u.odf == "fx_frigate" {
                u.hardpoints.push(Hardpoint {
                    weapon: DefRef::new(if u.odf == "fx_cruiser" {
                        "test_cloak"
                    } else {
                        "test_cloak_other"
                    }),
                    node: "cloak".into(),
                    arc: None,
                });
            }
            if u.odf == "fx_frigate" {
                u.hardpoints.push(Hardpoint {
                    weapon: DefRef::new("test_unknown"),
                    node: "unknown".into(),
                    arc: None,
                });
            }
            build = build.unit(u);
        }
        let db = Arc::new(build.build().unwrap());
        let make = |id, odf| UnitView {
            id: EntityId(id),
            def: db.key(odf).unwrap(),
            owner: PlayerId(1),
            pos: Vec3::ZERO,
            heading: (Fixed::ZERO, Fixed::ONE),
            speed: Fixed::ZERO,
            hull: [Fixed::ONE; 2],
            shields: [[Fixed::ZERO; 2]; 4],
            crew: None,
            energy: None, autonomy: None,
            flags: UnitFlags::SELECTABLE,
            progress: None,
        };
        let mut feed = HudFeed {
            view: Arc::new(WorldView {
                units: vec![make(1, "fx_cruiser"), make(2, "fx_frigate")],
                ..Default::default()
            }),
            player: PlayerId(1),
            selected: vec![EntityId(1)],
            content: Some(db), ..Default::default()
        };
        assert_eq!(shared(&feed).specials, vec![(0, SpecialKind::Cloak)]);
        assert!(
            grid(&feed, Page::Top)
                .iter()
                .any(|b| b.act == Act::Special(0))
        );
        assert!(matches!(
            command(&feed, &Act::Special(0)),
            Some((
                CommandKind::Order(Order::Special {
                    slot: 0,
                    target: Target::None,
                    ..
                }),
                _
            ))
        ));
        feed.selected.push(EntityId(2));
        assert_eq!(shared(&feed).specials, vec![(0, SpecialKind::Cloak)]);
        Arc::make_mut(&mut feed.view).units[1].flags =
            UnitFlags::SELECTABLE.with(UnitFlags::WEAPONS_OFF, true);
        assert!(!shared(&feed).attack);
    }

    /// An aimed bio pulse is one order to the main unit and its supporters, whatever slot each has it in.
    #[test]
    fn an_aimed_bio_pulse_is_one_order_to_the_whole_group() {
        let mut pulse = WeaponDef::new("fx_pulse", "biopulse", WeaponKind::Beam);
        pulse.base.special = Some(true);
        let rows = [("fx_lead", 1), ("fx_mate", 2)].map(|(class, min)| sta_content::def::MultiShipRow { class: class.into(), min, max: min }).into();
        pulse.bio_pulse = Some(sta_content::bio_pulse::BioPulseDef { rows, behind: Fixed::ONE, radius: Fixed::ONE, support_shot: None, main_shot: None });
        let mut other = WeaponDef::new("fx_other", "other", WeaponKind::Beam);
        other.base.special = Some(true);
        for w in [&mut pulse, &mut other] {
            w.a2_special = Some(sta_content::A2SpecialDef { effect: sta_content::A2Effect::Myotron, target: sta_content::A2Target::Entity,
                duration: 30, flight: 0, max_targets: 1, hit_condition: 0, projectile: false });
        }
        let ship = |name: &str, arms: &[&str]| {
            let mut u = UnitDef::new(name, "craft");
            u.hardpoints = arms.iter().map(|&arm| Hardpoint { weapon: DefRef::new(arm), node: "hp01".into(), arc: None }).collect();
            u
        };
        let profile = sta_content::Profile::Sta2Classic;
        let db = sta_content::ContentDb::builder().profile(profile).features(profile.features())
            .unit(ship("fx_lead", &["fx_pulse"])).unit(ship("fx_mate", &["fx_other", "fx_pulse"])).weapon(pulse).weapon(other).build().unwrap();
        let make = |id, odf: &str| sta_sim::view::UnitView { id: EntityId(id), def: db.key(odf).unwrap(), owner: PlayerId(1),
            pos: Vec3::ZERO, heading: (Fixed::ZERO, Fixed::ONE), speed: Fixed::ZERO, hull: [Fixed::ONE; 2], shields: [[Fixed::ZERO; 2]; 4],
            crew: None, energy: None, autonomy: None, flags: UnitFlags::SELECTABLE, progress: None };
        let units = vec![make(1, "fx_mate"), make(2, "fx_lead"), make(3, "fx_mate")];
        let feed = HudFeed { view: Arc::new(WorldView { units, ..Default::default() }), player: PlayerId(1), content: Some(Arc::new(db)), ..Default::default() };
        let at = Target::Entity(EntityId(9));
        let orders = |members: &[(EntityId, u8)]| crate::ui::hud::model::aimed_special_orders(&feed, members, at);
        let group = [(EntityId(1), 1), (EntityId(2), 0), (EntityId(3), 1)];
        assert_eq!(orders(&group), [Order::Special { units: vec![EntityId(1), EntityId(2), EntityId(3)], slot: 0, target: at }]);
        // Another special still goes out slot by slot.
        assert_eq!(orders(&[(EntityId(1), 0), (EntityId(2), 0), (EntityId(3), 1)]).len(), 2);
    }

    /// UI-31: a unit with a toggleable point defence (the energy rule on) offers it as a special
    /// button; the press is `Order::Special` on its slot, which the sim toggles.
    #[test]
    fn a_toggleable_point_defence_is_offered_as_a_special() {
        let fake = sta_content::fake::db();
        let mut features = fake.features().clone();
        features.pd_energy = true;
        features.point_defense_cycles = true;
        let mut build = ContentDb::builder().profile(fake.profile()).features(features);
        for w in fake.weapons() {
            let mut w = w.clone();
            if w.odf == "fx_pd" { w.energy_cost = Fixed::from_int(3); }
            build = build.weapon(w);
        }
        for u in fake.units() {
            let mut u = u.clone();
            if u.odf == "fx_station" { u.special_energy_max = Fixed::from_int(10); }
            build = build.unit(u);
        }
        let db = Arc::new(build.build().unwrap());
        let station = UnitView {
            id: EntityId(1), def: db.key("fx_station").unwrap(), owner: PlayerId(1), pos: Vec3::ZERO,
            heading: (Fixed::ZERO, Fixed::ONE), speed: Fixed::ZERO, hull: [Fixed::ONE; 2], shields: [[Fixed::ZERO; 2]; 4],
            crew: None, energy: None, autonomy: None, flags: UnitFlags::SELECTABLE, progress: None,
        };
        let mut feed = HudFeed { view: Arc::new(WorldView { units: vec![station], ..Default::default() }), player: PlayerId(1), selected: vec![EntityId(1)], content: Some(db), ..Default::default() };
        let specials = shared(&feed).specials;
        let Some(&(slot, _)) = specials.iter().find(|(_, k)| *k == SpecialKind::PointDefence) else { panic!("{specials:?}") };
        let b = grid(&feed, Page::Top).into_iter().find(|b| b.act == Act::Special(slot)).expect("a point-defence button");
        assert_eq!(b.label, "PD: OFF");
        assert_eq!(b.look, crate::ui::hud::model::Look::Ready); // absent pool starts at its authored cap
        assert!(matches!(command(&feed, &Act::Special(slot)), Some((CommandKind::Order(Order::Special { slot: s, .. }), _)) if s == slot));
        Arc::make_mut(&mut feed.view).units[0].energy = Some([Fixed::ZERO, Fixed::from_int(10)]);
        let b = grid(&feed, Page::Top).into_iter().find(|b| b.act == Act::Special(slot)).unwrap();
        assert_eq!(b.look, crate::ui::hud::model::Look::Locked);
        assert!(command(&feed, &Act::Special(slot)).is_none());
        Arc::make_mut(&mut feed.view).active_point_defence = vec![(EntityId(1), slot)];
        let b = grid(&feed, Page::Top).into_iter().find(|b| b.act == Act::Special(slot)).unwrap();
        assert_eq!(b.label, "PD: ON");
        assert_eq!(b.look, crate::ui::hud::model::Look::Ready);
        assert!(command(&feed, &Act::Special(slot)).is_some()); // turning off needs no energy
        let mut second = feed.view.units[0].clone();
        second.id = EntityId(2);
        Arc::make_mut(&mut feed.view).units.push(second);
        feed.selected.push(EntityId(2));
        let b = grid(&feed, Page::Top).into_iter().find(|b| b.act == Act::Special(slot)).unwrap();
        assert_eq!(b.label, "PD: MIXED");
        assert_eq!(b.look, crate::ui::hud::model::Look::Ready);
    }
}
