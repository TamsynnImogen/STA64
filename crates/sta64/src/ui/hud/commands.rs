//! Capabilities shared by every live, owned unit in the selection.
//! Cell positions in `model` are a fallback until mod GUI command layouts
//! are available; these rules describe sim support, not native grid parity.

use sta_content::ContentDb;
use sta_sim::command::AlertState;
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
    /// Same supported special kind at the same sim slot on every unit.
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
    let attack = (db.profile() != sta_content::Profile::Native || def.raw.bool("canAttack").unwrap_or(true))
        && !u.flags.contains(UnitFlags::WEAPONS_OFF)
        && def.hardpoints.iter().any(|h| {
            db.weapon(h.weapon.key)
                .is_some_and(|w| w.kind != sta_content::WeaponKind::PointDefence
                    && !w.raw.bool("special").unwrap_or(false)
                    && !sta_sim::specials::is_special(w))
        });
    let entries = special_list(db, def, view, u.id);
    let mut specials: Vec<(u8, SpecialKind)> = specials_in_view(db, def, view, u.id)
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
                && !super::avatar::choice_weapon(db, def, view, u.id, slot)).then_some((slot as u8, kind))
        })
        .collect();
    if let Some(entries) = &entries {
        specials.sort_by_key(|(slot, _)| entries.get(*slot as usize).copied().flatten());
    }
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
        transport_attack_ready: t.ready && sta_sim::combat::boarding::attack_capable(db, def),
        recrew,
        recrew_ready,
        specials,
    }
}

/// Entries in the Armada II family's special-weapon button list (stock A2, FO 3.x, FO 4, Roots): the engine
/// sizes it at seven in every one of them; the FO hooks widen only the build list (read from the executables
/// and hooks, static).
pub(crate) const SPECIAL_LIST_LEN: usize = 7;

/// A weapon's `buttonSlot` in the Armada II family: absent inherits the parent class, and the root weapon
/// template sets 1 (read from the executable, static).
pub(crate) fn button_slot(weapon: &sta_content::WeaponDef) -> i64 {
    weapon.raw.i64("buttonSlot").unwrap_or(1)
}

/// Places a craft's special weapons, given their `buttonSlot`s in weapon order, into the special-weapon list
/// as the Armada II family engine does: a slot of zero or below gets no entry; otherwise the entry the slot
/// names when it lies in the list and is still free, else the highest free entry; with every entry taken, none
/// (read from the executable, static). Returns each weapon's entry.
pub(crate) fn place_specials(slots: impl IntoIterator<Item = i64>) -> Vec<Option<usize>> {
    let mut taken = [false; SPECIAL_LIST_LEN];
    slots
        .into_iter()
        .map(|slot| {
            if slot <= 0 {
                return None;
            }
            let entry = usize::try_from(slot)
                .ok()
                .filter(|&e| e < SPECIAL_LIST_LEN && !taken[e])
                .or_else(|| (0..SPECIAL_LIST_LEN).rev().find(|&e| !taken[e]))?;
            taken[entry] = true;
            Some(entry)
        })
        .collect()
}

/// The special-weapon list entry of each of a unit's specials (in [`specials_in_view`] order), in the Armada
/// II family; `None` in Native and Armada I, whose palettes follow their own rules. The engine fills the list in
/// weapon (hardpoint) order.
pub(crate) fn special_list(db: &ContentDb, def: &sta_content::UnitDef, view: &sta_sim::WorldView, id: EntityId) -> Option<Vec<Option<usize>>> {
    if !db.profile().is_armada2() {
        return None;
    }
    let specials: Vec<(usize, &sta_content::WeaponDef)> = sta_sim::specials::specials_indexed_in_view(db, def, view, id)
        .map(|(index, _, weapon)| (index, weapon))
        .collect();
    let mut order: Vec<usize> = (0..specials.len()).collect();
    order.sort_by_key(|&n| specials[n].0);
    let placed = place_specials(order.iter().map(|&n| button_slot(specials[n].1)));
    let mut entries = vec![None; specials.len()];
    for (&n, entry) in order.iter().zip(placed) {
        entries[n] = entry;
    }
    Some(entries)
}

/// The special-weapon list entry of the selection's special `slot` (the first own selected unit's list;
/// selections share only the specials every unit has at that slot). `None` outside the Armada II family or
/// without an entry.
pub(crate) fn selected_special_entry(feed: &HudFeed, slot: u8) -> Option<usize> {
    let db = feed.content.as_deref()?;
    let u = feed.selected_units().into_iter().find(|u| u.owner == feed.player)?;
    special_list(db, feed.def(u)?, &feed.view, u.id)?.get(slot as usize).copied().flatten()
}

/// What the HUD says about one unit's transport command: whether the button is shown (a crewed ship or
/// station that is not a planet), whether the unit may transport at all (the sim's game-family rule and the
/// palette's `transporter` flag, [`palette_transporter`]), and whether the unit is ready (allowed and live crew
/// above both floors). The sim's answers are its own (`sta_sim::combat::boarding::{transport_allowed,
/// can_transport}`); the client adds only the palette flag.
struct TransportState { shown: bool, family: bool, ready: bool }

fn transport_state(db: &ContentDb, def: &sta_content::UnitDef, kind: EntityKind, u: &UnitView) -> TransportState {
    let crew_max = u.crew.map_or(Fixed::ZERO, |c| c[1]);
    let shown = matches!(kind, EntityKind::Craft | EntityKind::Station) && def.planet_role.is_none() && crew_max > Fixed::ZERO;
    let palette = palette_transporter(db, def, crew_max);
    let family = shown && palette && sta_sim::combat::boarding::transport_allowed(db, def, crew_max);
    let ready = family && u.crew.is_some_and(|c| sta_sim::combat::boarding::can_transport(db, def, c));
    TransportState { shown, family, ready }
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
mod tests {
    use super::*;
    use crate::ui::hud::model::{Act, Page, command, grid};
    use sta_content::{DefRef, Hardpoint, PlanetRole, UnitDef, WeaponDef, WeaponKind};
    use sta_sim::command::{CommandKind, Order, Target};
    use sta_sim::{EntityId, PlayerId, Vec3, WorldView};
    use std::sync::Arc;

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
            weapon.a2_special = Some(A2SpecialDef {
                target: A2Target::Immediate, effect: A2Effect::RestoreShields(Fixed::ONE),
                duration: 0, flight: 0, max_targets: 1, hit_condition: 0, projectile: false,
            });
            weapon.raw = Arc::new(sta_odf::resolve(&name, &mut |_| Some(slot.map_or(String::new(), |n| format!("buttonSlot = {n}\n")))).unwrap());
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
        assert_eq!(entries, vec![Some(6), Some(3)]);
        assert_eq!(shared(&feed).specials, vec![(1, SpecialKind::Resource), (0, SpecialKind::A2(sta_content::A2Target::Immediate))]);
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

    #[test]
    fn armada_two_family_special_buttons_follow_the_seven_entry_list() {
        use sta_content::Profile;
        // Weapon order: slot 0, no key (root template 1), 3, 3 again, 312, -1.
        let slots = [Some(0), None, Some(3), Some(3), Some(312), Some(-1)];
        for profile in Profile::ALL {
            let feed = special_slots_feed(profile, &slots);
            let shown: Vec<u8> = shared(&feed).specials.iter().map(|(slot, _)| *slot).collect();
            if profile.is_armada2() {
                // No button for slot 0 or -1; the others by list entry: 1, 3, 5 (312), 6 (the second 3).
                assert_eq!(shown, vec![1, 2, 4, 3], "{profile:?}");
                let entries: Vec<_> = (0..6).map(|slot| selected_special_entry(&feed, slot)).collect();
                assert_eq!(entries, vec![None, Some(1), Some(3), Some(6), Some(5), None], "{profile:?}");
            } else {
                // Native and Armada I keep their own rules: only slot -1 is hidden here, in weapon order.
                assert_eq!(shown, vec![0, 1, 2, 3, 4], "{profile:?}");
                assert_eq!(selected_special_entry(&feed, 1), None, "{profile:?}");
            }
        }
        // Eight specials: seven buttons in the Armada II family, the eighth has no free entry.
        for profile in Profile::ALL {
            let shown = shared(&special_slots_feed(profile, &[Some(1); 8])).specials.len();
            assert_eq!(shown, if profile.is_armada2() { 7 } else { 8 }, "{profile:?}");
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
