//! Capabilities shared by every live, owned unit in the selection.
//! Cell positions in `model` are a fallback until mod GUI command layouts
//! are available; these rules describe sim support, not native grid parity.

use sta_content::ContentDb;
use sta_sim::command::{AlertState, CommandKind, Order};
use sta_sim::specials::{SpecialKind, specials_in_view};
use sta_sim::view::UnitFlags;
use sta_sim::world::EntityKind;
use sta_sim::{EntityId, Fixed, UnitView};

use super::model::{HudFeed, finished};

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Capabilities {
    pub stop: bool,
    pub move_order: bool,
    pub attack: bool,
    pub build: bool,
    /// Stationary producers may set a launch rally; mobile builders may not.
    pub rally: bool,
    pub mine: bool,
    /// A pod colony ship the sim takes `Order::Colonize` for. The stock command
    /// (`colonize.odf`) names `colony_ship` as its source: the ship definition's
    /// `colony_ship` flag, plus the sim's own pod-ship rule (Borg beam ships are refused).
    /// Evidence: read from data (the game's command and ship definitions).
    pub colonize: bool,
    /// The stock TRANSPORT command is shown: an own, finished, crewed ship or station
    /// (`transport.odf` names the `transporter` class as its source; the sim treats every
    /// crewed craft and station as one). Evidence: read from data; the sim's rule.
    pub transport: bool,
    /// At least one selected unit meets the simulation's crew floor and transporter rules.
    pub transport_ready: bool,
    /// At least one selected transporter has a positive crew count, the stock Armada I UI gate.
    pub transport_has_crew: bool,
    /// At least one ready carrier has the Roots transport-attack switch and zero weld speed.
    pub transport_attack_ready: bool,
    /// At least one selected transporter belongs to a game family the sim takes the order for
    /// (tells a greyed press apart: the family is refused, or the crew is too low).
    pub transport_family: bool,
    /// The stock REPAIR command (`repair.odf`, command `GET_REPAIR`): a craft that can move and
    /// whose ODF does not say `canShipyardRepair = 0` (the sim's `Order::Repair` gate, SIM-40;
    /// whether it needs repair and which yard is the sim's to judge).
    pub repair: bool,
    /// The stock DECOMMISSION command (`decom.odf`: source a ship or a facility, not a planet or
    /// species mine): an own ship or finished station (the sim's `Order::Decommission` gate,
    /// SIM-45; which yard, or in place, is the sim's to judge).
    pub decommission: bool,
    /// A finished station with a positive live crew capacity can show Recrew.
    pub recrew: bool,
    /// At least one eligible station is below its live crew maximum.
    pub recrew_ready: bool,
    /// The special buttons, each with its key and kind ([`palette_specials`]): in Native and Armada I the sim slot
    /// where every unit has the same supported kind, in the Armada II family the palette list place.
    pub specials: Vec<(u8, SpecialKind)>,
}

pub(super) fn can_move(def: &sta_content::UnitDef, u: &UnitView) -> bool {
    EntityKind::orderable_def(def)
        && !u.flags.contains(UnitFlags::ENGINES_OFF)
        && !u.flags.contains(UnitFlags::BUILDING)
}

fn one(db: &ContentDb, view: &sta_sim::WorldView, u: &UnitView) -> Capabilities {
    let Some(def) = db.unit(u.def) else {
        return Capabilities::default();
    };
    let kind = EntityKind::of_def(def);
    let stop = matches!(kind, EntityKind::Craft | EntityKind::Station) || EntityKind::producer_def(def);
    if !finished(u) {
        return Capabilities {
            stop,
            ..Default::default()
        };
    }
    let mobile = can_move(def, u);
    // `canAttack = 0` hides the button in Native only: no original game reads the key for its
    // command palette (read from the executables and hooks, static; #1766).
    let attack = (db.profile().is_original_game() || def.raw.bool("canAttack").unwrap_or(true))
        && !u.flags.contains(UnitFlags::WEAPONS_OFF)
        && def.hardpoints.iter().any(|h| {
            db.weapon(h.weapon.key)
                .is_some_and(|w| w.kind != sta_content::WeaponKind::PointDefence
                    && !w.raw.bool("special").unwrap_or(false)
                    && !sta_sim::specials::is_special(w))
        });
    let specials = button_specials(db, def, view, u).into_iter().map(|(slot, kind, _)| (slot, kind)).collect();
    let t = transport_state(db, def, kind, u);
    let transport_has_crew = t.shown && u.crew.is_some_and(|crew| crew[0] > Fixed::ZERO)
        && (db.profile() != sta_content::Profile::Sta1Classic || view.a1_specials.copies.binary_search(&u.id).is_err());
    let recrew = sta_sim::recrew::recrews(db, def, kind) && u.crew.is_some_and(|crew| crew[1] > Fixed::ZERO);
    let recrew_ready = recrew && u.crew.is_some_and(|crew| crew[0] < crew[1]);
    Capabilities {
        stop,
        move_order: mobile,
        attack,
        build: !def.build.list.is_empty() && !u.flags.contains(UnitFlags::BUILDING),
        rally: ((EntityKind::producer_def(def) && !def.build.list.is_empty())
            || def.trade_station.is_some()) && !u.flags.contains(UnitFlags::BUILDING),
        mine: mobile && def.mines(),
        colonize: mobile && def.raw.bool("colony_ship").unwrap_or(false) && sta_sim::colony::is_colony_ship(db, def),
        transport: t.shown,
        repair: mobile && def.repair.can_shipyard_repair != Some(false),
        decommission: matches!(kind, EntityKind::Craft | EntityKind::Station) && !u.flags.contains(UnitFlags::BUILDING) && u.progress.is_none_or(|p| p >= Fixed::ONE),
        transport_family: t.family,
        transport_ready: t.ready && transport_has_crew,
        transport_has_crew,
        transport_attack_ready: t.attack,
        recrew,
        recrew_ready,
        specials,
    }
}

/// A unit's specials that may have a palette button, each with its `Order::Special` slot and, in the Armada II
/// family, its entry in the unit's special-weapon list (in entry order there; in slot order elsewhere).
fn button_specials(db: &ContentDb, def: &sta_content::UnitDef, view: &sta_sim::WorldView, u: &UnitView) -> Vec<(u8, SpecialKind, Option<usize>)> {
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
                && !super::avatar::choice_weapon(db, def, view, u.id, slot))
                .then_some((slot as u8, kind, entries.as_ref().and_then(|e| e.get(slot).copied().flatten())))
        })
        .collect();
    if entries.is_some() {
        specials.sort_by_key(|(_, _, entry)| *entry);
    }
    specials
}

/// The per-craft list is distinct from the larger, shared selection palette.
/// The Armada II layout has seven places (static). On the Roots profile,
/// mounted and authored panels show nine usable places and one hidden (#2432).
const SPECIAL_LIST_LEN: usize = 7;
const ROOTS_SPECIAL_LIST_LEN: usize = 10;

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

/// Whether the owner's technology tree lets a special weapon have a button. Stock Armada II and the 3.x hook
/// (the stock tree): the tree lists the weapon's own ODF name, not withheld, and nothing behind it is marked `-1`
/// ([`sta_content::TechTree::possible`]); research does not enter, an unresearched special has its button greyed.
/// Evolution and Roots (the hook's tree): the tree lists the weapon as an entry of its own and not as not buildable
/// (a weapon it does not list, or names only inside another entry's requirements, has no button), and no
/// requirement of that entry flagged `buttonHideUnavailable` is unmet for the owning seat. A weapon the craft was
/// granted at run time (`granted`, an assimilated technology) skips the test. No tree, or Native and Armada I: no
/// gate (read from the executables and the hooks, static).
fn possible(db: &ContentDb, weapon: &sta_content::WeaponDef, granted: bool, view: &sta_sim::WorldView, def: &sta_content::UnitDef, id: EntityId) -> bool {
    use sta_content::Profile;
    let Some(tree) = db.tech_tree().filter(|_| !granted) else { return true };
    match db.profile() {
        Profile::Sta2Classic | Profile::Fo3 => tree.possible(&weapon.odf),
        Profile::FleetOps4 | Profile::Fo4 => {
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
                !tree.hidden_by_unmet_requirement(&weapon.odf, &super::model::tech_state_in_view(view, db, race, player))
            })
        },
        _ => true,
    }
}

/// The special-weapon list entry of each of a unit's specials (in [`specials_in_view`] order), in the Armada
/// II family; `None` in Native and Armada I, whose palettes follow their own rules. The engine fills the list in
/// weapon (hardpoint) order and skips a weapon whose `special` key is not set (absent reads as off), whatever kind of special it is (read
/// from the executable and the hooks, static).
pub(crate) fn special_list(db: &ContentDb, def: &sta_content::UnitDef, view: &sta_sim::WorldView, id: EntityId) -> Option<Vec<Option<usize>>> {
    if !db.profile().is_armada2() {
        return None;
    }
    let specials: Vec<(usize, &sta_content::WeaponDef)> = sta_sim::specials::specials_indexed_in_view(db, def, view, id)
        .map(|(index, _, weapon)| (index, weapon))
        .collect();
    let mut order: Vec<usize> = (0..specials.len()).collect();
    order.sort_by_key(|&n| specials[n].0);
    // A weapon of the same mode as one already in the list only joins that one's entry (read from the executable
    // and the hooks, static; [`same_mode`]).
    let mut occupied = [false; ROOTS_SPECIAL_LIST_LEN];
    let taken = if db.profile() == sta_content::Profile::Fo4 {
        &mut occupied[..]
    } else {
        &mut occupied[..SPECIAL_LIST_LEN]
    };
    let mut listed: Vec<&sta_content::WeaponDef> = Vec::new();
    let placed: Vec<Option<usize>> = order.iter().map(|&n| {
        let weapon = specials[n].1;
        if weapon.base.special != Some(true) || !possible(db, weapon, specials[n].0 >= def.hardpoints.len(), view, def, id)
            || listed.iter().any(|w| same_mode(db, w, weapon))
        {
            return None;
        }
        let entry = place_special(taken, button_slot(weapon))?;
        listed.push(weapon);
        Some(entry)
    }).collect();
    let mut entries = vec![None; specials.len()];
    for (&n, entry) in order.iter().zip(placed) {
        entries[n] = entry;
    }
    Some(entries)
}

/// Places in the palette's own special-weapon list in the Armada II family, into which it merges the individual
/// list of each selected craft: twelve in the stock engine, fifty-five where a Fleet Operations hook builds the
/// palette (read from the executables and the hooks, static).
pub(crate) fn palette_list_len(profile: sta_content::Profile) -> usize {
    if profile.has_fo_hook() { FO_PALETTE_LIST_LEN } else { STOCK_PALETTE_LIST_LEN }
}
/// See [`palette_list_len`]: the stock engine's palette list.
const STOCK_PALETTE_LIST_LEN: usize = 12;
/// See [`palette_list_len`]: the Fleet Operations hooks' palette list.
const FO_PALETTE_LIST_LEN: usize = 55;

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
        && (!db.profile().has_fo_hook() || button_slot(a) == button_slot(b))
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
    if !db.profile().is_armada2() {
        return shared(feed).specials.into_iter().filter_map(|(slot, kind)| Some(PaletteSpecial {
            key: slot,
            kind,
            weapon: weapon_at(own.first()?, slot)?.key,
            members: own.iter().map(|u| (u.id, slot)).collect(),
        })).collect();
    }
    let len = palette_list_len(db.profile());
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

/// Whether a unit has its special at `slot` switched on: a running special or toggle, or point defence that is on.
/// The palette's lit state and its press read the same state.
pub(crate) fn special_on(feed: &HudFeed, id: EntityId, slot: u8) -> bool {
    sta_sim::specials::a1_special_active(&feed.view, id, slot) || feed.view.point_defence_on(id, slot)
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
pub(crate) fn special_ready(feed: &HudFeed, kind: SpecialKind, id: EntityId, slot: u8) -> bool {
    let Some(db) = feed.content.as_deref() else { return false };
    match kind {
        SpecialKind::A2(_) => sta_sim::specials::a2_special_ready(&feed.view, db, id, slot),
        SpecialKind::A1(_) => sta_sim::specials::a1_special_ready(&feed.view, db, id, slot),
        _ => true,
    }
}

/// The members of `special` that may fire its weapon now ([`special_ready`]): those the button's lit state counts in
/// the Armada II family. Native and Armada I: every member. The original counts the givers of a press here too
/// ([`special_giver_members`]), which differs only in stock Armada II with one craft's weapon on and another's not
/// ready (docs/todo/odf-buttonslot-kept-orders.md).
pub(crate) fn special_ready_members(feed: &HudFeed, special: &PaletteSpecial) -> Vec<(EntityId, u8)> {
    let mut members = special.members.clone();
    if feed.content.as_deref().is_some_and(|db| db.profile().is_armada2()) {
        members.retain(|&(id, slot)| special_ready(feed, special.kind, id, slot));
    }
    members
}

/// Whether a press of an Armada II family special button orders the craft `id`: its weapon's technology is there and
/// it is no copy that may not use the weapon. Recharge, special energy, switched-off weapons and a cloak are not asked
/// (read from the executables, static); what such an order does is the sim's rule
/// ([`sta_sim::specials::a2_special_takes_order`]).
fn special_giver(feed: &HudFeed, kind: SpecialKind, id: EntityId, slot: u8) -> bool {
    let Some(db) = feed.content.as_deref() else { return false };
    match kind {
        SpecialKind::A2(_) => sta_sim::specials::a2_special_takes_order(&feed.view, db, id, slot),
        _ => special_ready(feed, kind, id, slot),
    }
}

/// The givers of `special`: Armada II family, the members a press orders ([`special_giver`]). Native and Armada I:
/// every member.
pub(crate) fn special_giver_members(feed: &HudFeed, special: &PaletteSpecial) -> Vec<(EntityId, u8)> {
    let mut members = special.members.clone();
    if feed.content.as_deref().is_some_and(|db| db.profile().is_armada2()) {
        members.retain(|&(id, slot)| special_giver(feed, special.kind, id, slot));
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
    let Some(db) = feed.content.as_deref() else { return Vec::new() };
    if !db.profile().is_armada2() {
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
    super::model::special_orders(&givers, none).into_iter()
        .chain(super::model::special_orders(&rest, none).into_iter().map(left_alone))
        .map(|order| {
            let units = match &order { Order::Special { units, .. } | Order::SpecialPressed { units, .. } => units.clone(), _ => Vec::new() };
            (CommandKind::Order(order), units)
        }).collect()
}

/// The units a palette special's press orders, each with its own `Order::Special` slot (see [`palette_specials`]).
pub(crate) fn special_members(feed: &HudFeed, key: u8) -> Vec<(EntityId, u8)> {
    if !feed.content.as_deref().is_some_and(|db| db.profile().is_armada2()) {
        // Native and Armada I: the key is the slot every selected unit shares.
        return feed.own_selection().into_iter().map(|id| (id, key)).collect();
    }
    palette_specials(feed).into_iter().find(|s| s.key == key).map(|s| s.members).unwrap_or_default()
}

/// What the HUD says about one unit's transport command: whether the button is shown (a crewed ship or
/// station that is not a planet), whether the unit may transport at all (the sim's game-family rule and the
/// palette's `transporter` flag, [`palette_transporter`]), and whether the unit is ready (allowed and live crew
/// above both floors). The sim's answers are its own (`sta_sim::combat::boarding::{transport_allowed,
/// can_transport}`); the client adds only the palette flag.
///
/// The capture command (`TRANSPORT_ATTACK`) has flags of its own in its command ODF, so it does not ask for the
/// `transporter` flag (`attack`; read from the executable and data, static).
struct TransportState { shown: bool, family: bool, ready: bool, attack: bool }

fn transport_state(db: &ContentDb, def: &sta_content::UnitDef, kind: EntityKind, u: &UnitView) -> TransportState {
    let crew_max = u.crew.map_or(Fixed::ZERO, |c| c[1]);
    let shown = matches!(kind, EntityKind::Craft | EntityKind::Station) && def.planet_role.is_none() && crew_max > Fixed::ZERO;
    let palette = palette_transporter(db, def, crew_max);
    let allowed = shown && sta_sim::combat::boarding::transport_allowed(db, def, crew_max);
    let crewed = u.crew.is_some_and(|c| sta_sim::combat::boarding::can_transport(db, def, c));
    TransportState {
        shown,
        family: allowed && palette,
        ready: allowed && palette && crewed,
        attack: allowed && crewed && sta_sim::combat::boarding::attack_capable(db, def),
    }
}

/// Whether the player's palette offers the transport command for a unit: in the Armada II family the unit's
/// `transporter` flag, off when an original ODF (one with a classLabel) leaves it out (the engine's default; it
/// gates the palette only, the sim takes the order without it; read from the executable, static). STA64's own
/// content without the key: any crewed unit. Armada I reads no such key.
fn palette_transporter(db: &ContentDb, def: &sta_content::UnitDef, crew_max: Fixed) -> bool {
    let crewed = crew_max > Fixed::ZERO;
    if db.profile() == sta_content::Profile::Sta1Classic {
        return crewed;
    }
    def.transport.transporter.unwrap_or(crewed && !(db.profile().is_armada2() && def.raw.class_label().is_some()))
}

pub fn shared(feed: &HudFeed) -> Capabilities {
    let Some(db) = feed.content.as_deref() else {
        return Capabilities::default();
    };
    let mut own = feed
        .selected_units()
        .into_iter()
        .filter(|u| u.owner == feed.player);
    let Some(first) = own.next() else {
        return Capabilities::default();
    };
    let mut common = one(db, &feed.view, first);
    for u in own {
        let next = one(db, &feed.view, u);
        common.stop &= next.stop;
        common.move_order &= next.move_order;
        common.attack &= next.attack;
        common.build &= next.build;
        common.rally &= next.rally;
        // Mine shows when any selected unit can mine; the others simply do not get the order (see `miners`).
        common.mine |= next.mine;
        // Likewise: only the colony ships of a mixed selection take a Colonize order (see `colony_ships`).
        common.colonize |= next.colonize;
        // Transport shows when any selected unit is a transporter and is ready when any can take the order.
        common.transport |= next.transport;
        common.transport_ready |= next.transport_ready;
        common.transport_has_crew |= next.transport_has_crew;
        common.transport_attack_ready |= next.transport_attack_ready;
        common.transport_family |= next.transport_family;
        // Only the craft of a mixed selection that can go to a yard take the order (see `repairers`).
        common.repair |= next.repair;
        common.decommission |= next.decommission;
        common.recrew |= next.recrew;
        common.recrew_ready |= next.recrew_ready;
        common.specials.retain(|s| next.specials.contains(s));
    }
    if db.profile().is_armada2() {
        common.specials = palette_specials(feed).into_iter().map(|s| (s.key, s.kind)).collect();
    }
    common
}

/// The members of `ids` that take an Armada I alert level: an own craft, armed or not, and an
/// own armed station (measured on the original).
pub fn alert_units(feed: &HudFeed, ids: &[EntityId]) -> Vec<EntityId> {
    let Some(db) = feed.content.as_deref() else { return Vec::new() };
    ids.iter().copied().filter(|id| {
        feed.view.unit(*id).is_some_and(|u| {
            u.owner == feed.player && finished(u) && !u.flags.contains(UnitFlags::DYING) && db.unit(u.def).is_some_and(|def| {
                match EntityKind::of_def(def) {
                    EntityKind::Craft => true,
                    EntityKind::Station => one(db, &feed.view, u).attack,
                    _ => false,
                }
            })
        })
    }).collect()
}

/// Each own selected unit that mounts a self-destruct special for the Orders page, with the
/// `Order::Special` slot it has it at on that unit. The slot is each unit's own: one press toggles
/// the countdown of every unit that has one, wherever it sits (measured on the original, mixed
/// slots in one selection). A self-destruct whose `buttonSlot` is 1 or more belongs to the speed
/// rail instead, and a craft or a station may mount one (read from the executable, static).
pub fn self_destruct_units(feed: &HudFeed) -> Vec<(EntityId, u8)> {
    let Some(db) = feed.content.as_deref() else { return Vec::new() };
    feed.selected_units().into_iter().filter(|u| u.owner == feed.player).filter_map(|u| {
        let def = db.unit(u.def)?;
        let slot = specials_in_view(db, def, &feed.view, u.id).position(|(_, weapon)| {
            weapon.a2_special.is_some_and(|rule| matches!(rule.effect, sta_content::A2Effect::SelfDestruct(_)))
                && weapon.raw.i64("buttonSlot").is_none_or(|n| n < 1)
        })?;
        Some((u.id, u8::try_from(slot).ok()?))
    }).collect()
}

/// The alert level of a unit in the view (red has no row).
pub fn alert_level(feed: &HudFeed, id: EntityId) -> AlertState {
    let rows = &feed.view.attrs.alerts;
    rows.binary_search_by_key(&id, |row| row.0).map_or(AlertState::Red, |index| rows[index].1)
}

/// Whether the own selection is finished stations only.
pub fn stations_only(feed: &HudFeed) -> bool {
    let Some(db) = feed.content.as_deref() else { return false };
    let mut own = feed.selected_units().into_iter().filter(|u| u.owner == feed.player).peekable();
    own.peek().is_some()
        && own.all(|u| finished(u) && db.unit(u.def).is_some_and(|def| EntityKind::of_def(def) == EntityKind::Station))
}

/// Owned, finished stations below their live crew maximum in a mixed selection.
/// These are the only units sent with a Recrew order.
pub fn recrew_stations(feed: &HudFeed, ids: &[EntityId]) -> Vec<EntityId> {
    let Some(db) = feed.content.as_deref() else { return Vec::new() };
    ids.iter().copied().filter(|id| {
        feed.view.unit(*id).is_some_and(|u| {
            u.owner == feed.player && !u.flags.contains(UnitFlags::DYING) && one(db, &feed.view, u).recrew_ready
        })
    }).collect()
}

/// Mobile members of `ids` that can mine one of the resources the node `node` gives.
pub fn miners(feed: &HudFeed, ids: &[EntityId], node: &sta_content::UnitDef) -> Vec<EntityId> {
    let Some(db) = feed.content.as_deref() else { return Vec::new() };
    ids.iter().copied().filter(|id| feed.view.unit(*id).is_some_and(|u| {
        one(db, &feed.view, u).move_order
            && db.unit(u.def).is_some_and(|def| def.can_mine_node(node))
    })).collect()
}

/// The members of `ids` that can take a Repair order (the rest of a mixed selection do not receive it).
pub fn repairers(feed: &HudFeed, ids: &[EntityId]) -> Vec<EntityId> {
    let Some(db) = feed.content.as_deref() else { return Vec::new() };
    ids.iter().copied().filter(|id| feed.view.unit(*id).is_some_and(|u| one(db, &feed.view, u).repair)).collect()
}

/// The members of `ids` that can take a Colonize order (the rest of a mixed selection do not receive it).
pub fn colony_ships(feed: &HudFeed, ids: &[EntityId]) -> Vec<EntityId> {
    let Some(db) = feed.content.as_deref() else { return Vec::new() };
    ids.iter().copied().filter(|id| feed.view.unit(*id).is_some_and(|u| one(db, &feed.view, u).colonize)).collect()
}

/// How the Armada I transporter button stands for the own selection (all measured on the
/// original). Other families' buttons are not measured: neither lit nor cancelling.
#[derive(Debug, Default)]
pub struct RailTransport {
    /// Lit: every own selected unit is transporting.
    pub lit: bool,
    /// What a press stops instead of arming a pick: empty unless the selection's lead unit is
    /// transporting, then every own selected unit that is. STA64's lead is the first own
    /// selected unit.
    pub stop: Vec<EntityId>,
}

pub fn rail_transport(feed: &HudFeed) -> RailTransport {
    if feed.content.as_deref().is_none_or(|db| db.profile() != sta_content::Profile::Sta1Classic) {
        return RailTransport::default();
    }
    let own = feed.own_selection();
    let on = |id: &EntityId| feed.view.transport_rows.binary_search_by_key(id, |row| row.0).is_ok();
    let stop = if own.first().is_some_and(on) { own.iter().copied().filter(on).collect() } else { Vec::new() };
    RailTransport { lit: !own.is_empty() && own.iter().all(on), stop }
}

/// Armada I can aim with any crew aboard. Picking a target still checks the crew floor.
pub fn transport_can_aim(feed: &HudFeed, caps: &Capabilities) -> bool {
    if feed.content.as_deref().is_some_and(|db| db.profile() == sta_content::Profile::Sta1Classic) {
        caps.transport_has_crew
    } else {
        caps.transport_ready
    }
}

/// The carriers of `ids` close enough to `target` for the pick: Armada I refuses an
/// out-of-range target at the pick (the invalid cursor, no order; measured), centre to centre.
/// Other families leave range to the sim.
pub fn in_transport_range(feed: &HudFeed, ids: Vec<EntityId>, target: EntityId) -> Vec<EntityId> {
    let Some(db) = feed.content.as_deref().filter(|db| db.profile() == sta_content::Profile::Sta1Classic) else { return ids };
    let Some(to) = feed.view.unit(target).map(|u| u.pos.to_f32()) else { return Vec::new() };
    let range = db.rules().transporter().range.to_f32();
    ids.into_iter().filter(|id| feed.view.unit(*id).is_some_and(|u| {
        let from = u.pos.to_f32();
        (0..3).map(|a| (from[a] - to[a]).powi(2)).sum::<f32>() <= range * range
    })).collect()
}

/// Ready carriers for the selected transport command, including the extra Roots attack gate.
pub fn transporters(feed: &HudFeed, ids: &[EntityId], attack: bool) -> Vec<EntityId> {
    let Some(db) = feed.content.as_deref() else { return Vec::new() };
    ids.iter().copied().filter(|id| feed.view.unit(*id).is_some_and(|u| {
        let caps = one(db, &feed.view, u);
        if attack { caps.transport_attack_ready } else { caps.transport_ready }
    })).collect()
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::ui::hud::model::{Act, Page, command, grid};
    use sta_content::{DefRef, Hardpoint, PlanetRole, UnitDef, WeaponDef, WeaponKind};
    use sta_sim::command::{CommandKind, Order, Target};
    use sta_sim::{EntityId, PlayerId, Vec3, WorldView};
    use std::sync::Arc;

/// Places specials with the given `buttonSlot`s, in weapon order, into an empty list ([`place_special`]); each one's entry.
fn place_specials(slots: impl IntoIterator<Item = i64>) -> Vec<Option<usize>> {
    let mut taken = [false; SPECIAL_LIST_LEN];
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
                let last = palette_list_len(profile) as u8 - 1;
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
    fn only_craft_that_may_fire_now_light_a_button() {
        use sta_content::Profile;
        let ships: [&[(&str, Option<&str>, i64)]; 2] = [&[("mix_toggle", None, 2)], &[("mix_toggle", None, 2)]];
        for profile in Profile::ALL.into_iter().filter(|p| p.is_armada2()) {
            let mut feed = mixed_feed(profile, &ships);
            let key = shared(&feed).specials[0].0;
            // The first craft is recharging, so it may not fire now: only the second, which has it on, counts.
            Arc::make_mut(&mut feed.view).a1_specials.cooling = vec![(EntityId(1), 0)];
            Arc::make_mut(&mut feed.view).a1_specials.active = vec![(EntityId(2), 0)];
            assert!(crate::ui::hud::stock::special_lit(&feed, key), "{profile:?}");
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
    fn a_weapon_that_starts_on_lights_its_button_only_through_craft_that_may_fire_now() {
        use sta_content::Profile;
        let ships: [&[(&str, Option<&str>, i64)]; 2] = [&[("mix_toggle", None, 2)], &[("mix_toggle", None, 2)]];
        let starts_on = |w: &mut WeaponDef| w.starts_toggled_on = true;
        for profile in Profile::ALL.into_iter().filter(|p| p.has_fo_hook()) {
            let mut feed = mixed_feed_with(profile, &ships, &starts_on, &|_| {});
            let key = shared(&feed).specials[0].0;
            assert!(crate::ui::hud::stock::special_lit(&feed, key), "{profile:?}");
            Arc::make_mut(&mut feed.view).a1_specials.cooling = vec![(EntityId(1), 0)];
            assert!(crate::ui::hud::stock::special_lit(&feed, key), "{profile:?}: the second craft may fire");
            Arc::make_mut(&mut feed.view).a1_specials.cooling = vec![(EntityId(1), 0), (EntityId(2), 0)];
            assert!(!crate::ui::hud::stock::special_lit(&feed, key), "{profile:?}: no craft may fire");
        }
    }

    #[test]
    fn welding_constructor_keeps_stop_but_loses_move_mine_and_build() {
        let mut constructor = UnitDef::new("test_constructor", "constructionrig");
        constructor.movement = sta_content::MoveStats::from_f32(100.0, 1.0, 1.0, 1.0, 0.2);
        constructor.miner = true;
        constructor.build.list = vec![DefRef::new("test_station")];
        let db = ContentDb::builder().unit(constructor).unit(UnitDef::new("test_station", "starbase")).build().unwrap();
        let mut unit = UnitView {
            id: EntityId(1), def: db.key("test_constructor").unwrap(), owner: PlayerId(0),
            pos: Vec3::ZERO, heading: (Fixed::ZERO, Fixed::ONE), speed: Fixed::ZERO,
            hull: [Fixed::ONE; 2], shields: [[Fixed::ZERO; 2]; 4],
            crew: None, energy: None, autonomy: None,
            flags: UnitFlags::SELECTABLE, progress: None,
        };
        let idle = one(&db, &Default::default(), &unit);
        assert!(idle.stop && idle.move_order && idle.mine && idle.build);
        unit.flags = unit.flags.with(UnitFlags::BUILDING, true);
        let welding = one(&db, &Default::default(), &unit);
        assert!(welding.stop);
        assert!(!welding.move_order && !welding.mine && !welding.build);
    }

    #[test]
    fn a_freighter_with_mining_switched_off_cannot_mine() {
        let mut data = UnitDef::new("test_data", "freighter");
        data.movement = sta_content::MoveStats::from_f32(100.0, 1.0, 1.0, 1.0, 0.2);
        data.miner_off = true;
        let mut freight = UnitDef::new("test_freight", "freighter");
        freight.movement = data.movement;
        let db = ContentDb::builder().unit(data).unit(freight).build().unwrap();
        let unit = |odf: &str| UnitView {
            id: EntityId(1), def: db.key(odf).unwrap(), owner: PlayerId(0),
            pos: Vec3::ZERO, heading: (Fixed::ZERO, Fixed::ONE), speed: Fixed::ZERO,
            hull: [Fixed::ONE; 2], shields: [[Fixed::ZERO; 2]; 4],
            crew: None, energy: None, autonomy: None,
            flags: UnitFlags::SELECTABLE, progress: None,
        };
        assert!(!one(&db, &Default::default(), &unit("test_data")).mine);
        assert!(one(&db, &Default::default(), &unit("test_freight")).mine);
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

    #[test]
    fn typed_producer_builder_has_stop_and_build_while_background_has_neither() {
        let item = UnitDef::new("test_item", "craft");
        let mut producer = UnitDef::new("test_producer", "planet");
        producer.planet_role = Some(PlanetRole::Producer);
        producer.build.list = vec![DefRef::new("test_item")];
        let mut background = UnitDef::new("test_background", "planet_obj");
        background.planet_role = Some(PlanetRole::Background);
        let db = Arc::new(ContentDb::builder().unit(item).unit(producer).unit(background).build().unwrap());
        let make = |id, name| UnitView {
            id: EntityId(id), def: db.key(name).unwrap(), owner: PlayerId(0),
            pos: Vec3::ZERO, heading: (Fixed::ZERO, Fixed::ONE), speed: Fixed::ZERO,
            hull: [Fixed::ONE; 2], shields: [[Fixed::ZERO; 2]; 4],
            crew: None, energy: None, autonomy: None,
            flags: UnitFlags::SELECTABLE, progress: None,
        };
        let producer_view = make(1, "test_producer");
        let background_view = make(2, "test_background");
        let producer_caps = one(&db, &Default::default(), &producer_view);
        assert!(producer_caps.stop && producer_caps.build);
        assert!(!producer_caps.move_order && !producer_caps.mine);
        let background_caps = one(&db, &Default::default(), &background_view);
        assert!(!background_caps.stop && !background_caps.build);

        let mut feed = HudFeed {
            view: Arc::new(WorldView { units: vec![producer_view, background_view], ..Default::default() }),
            player: PlayerId(0), selected: vec![EntityId(1)], content: Some(db), ..Default::default()
        };
        assert!(shared(&feed).stop && shared(&feed).build);
        feed.selected = vec![EntityId(2)];
        assert!(!shared(&feed).stop && !shared(&feed).build);
    }

    #[test]
    fn authored_attack_flags_and_producer_rally_match_available_commands() {
        let mut gun = WeaponDef::new("cmd_gun", "phaser", WeaponKind::Beam);
        gun.damage=Fixed::ONE;
        let pd=WeaponDef::new("cmd_pd", "pointdefenselaser", WeaponKind::PointDefence);
        let mut special=WeaponDef::new("cmd_special", "utility", WeaponKind::Beam);
        special.raw=Arc::new(sta_odf::resolve("w", &mut |_| Some("special=1".into())).unwrap());
        let make_def=|name:&str, weapon:Option<&str>, flag:Option<bool>| {
            let mut def=UnitDef::new(name,"craft");
            def.movement.max_speed=Fixed::ONE;
            if let Some(weapon)=weapon { def.hardpoints.push(Hardpoint {weapon:DefRef::new(weapon),node:"hp01".into(),arc:None}); }
            if let Some(flag)=flag {
                // The derived file's explicit zero must override inherited one.
                def.raw=Arc::new(sta_odf::resolve("child", &mut |n| Some(if n.trim_end_matches(".odf")=="base" {
                    "canAttack=1".into()
                } else { format!("#include \"base.odf\"\ncanAttack={}",u8::from(flag)) })).unwrap());
            }
            def
        };
        let normal=make_def("normal",Some("cmd_gun"),None);
        let disabled=make_def("disabled",Some("cmd_gun"),Some(false));
        let enabled=make_def("enabled",Some("cmd_gun"),Some(true));
        let pd_only=make_def("pd_only",Some("cmd_pd"),None);
        let special_only=make_def("special_only",Some("cmd_special"),None);
        let mut builder=make_def("builder",None,None);
        builder.build.list=vec![DefRef::new("normal")];
        let mut yard=UnitDef::new("yard","shipyard");
        yard.build.list=vec![DefRef::new("normal")];
        let db=ContentDb::builder().weapon(gun).weapon(pd).weapon(special)
            .unit(normal).unit(disabled).unit(enabled).unit(pd_only).unit(special_only).unit(builder).unit(yard).build().unwrap();
        let cap=|name| one(&db, &Default::default(), &UnitView {
            id:EntityId(1),def:db.key(name).unwrap(),owner:PlayerId(0),pos:Vec3::ZERO,
            heading:(Fixed::ZERO,Fixed::ONE),speed:Fixed::ZERO,hull:[Fixed::ONE;2],
            shields:[[Fixed::ZERO;2];4],crew:None,energy: None, autonomy: None,flags:UnitFlags::SELECTABLE,progress:None,
        });
        assert!(cap("normal").attack && cap("enabled").attack);
        assert!(!cap("disabled").attack && !cap("pd_only").attack && !cap("special_only").attack);
        // #1766: in a game profile `canAttack = 0` leaves the button.
        let mut game = ContentDb::builder().profile(sta_content::Profile::Sta2Classic);
        for w in db.weapons().cloned() { game = game.weapon(w); }
        for u in db.units().cloned() { game = game.unit(u); }
        let game = game.build().unwrap();
        let view = UnitView {
            id:EntityId(1),def:game.key("disabled").unwrap(),owner:PlayerId(0),pos:Vec3::ZERO,
            heading:(Fixed::ZERO,Fixed::ONE),speed:Fixed::ZERO,hull:[Fixed::ONE;2],
            shields:[[Fixed::ZERO;2];4],crew:None,energy: None, autonomy: None,flags:UnitFlags::SELECTABLE,progress:None,
        };
        assert!(one(&game, &Default::default(), &view).attack);
        assert!(cap("builder").build && !cap("builder").rally);
        assert!(cap("yard").build && cap("yard").rally);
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
