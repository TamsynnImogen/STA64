//! Capabilities shared by every live, owned unit in the selection.
//! Cell positions in `model` are a fallback until mod GUI command layouts
//! are available; these rules describe sim support, not native grid parity.

pub(super) mod rules;
pub(super) mod specials;
mod transport;
#[cfg(test)]
mod per_game_tests;

use sta_content::ContentDb;
use sta_sim::command::AlertState;
use sta_sim::specials::{SpecialKind, specials_in_view};
use sta_sim::view::UnitFlags;
use sta_sim::world::EntityKind;
use sta_sim::{EntityId, Fixed, UnitView};

use specials::button_specials;
use transport::transport_state;
pub use transport::{in_transport_range, rail_transport, transport_can_aim, transporters};
pub(crate) use specials::{PaletteSpecial, SpecialPress, a2_usable, palette_specials, same_mode, special_giver_members, special_givers, special_list, special_members, special_on, special_press_orders, special_ready_members};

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
        && (*rules::TransportCommand::of(db.profile()) != rules::TransportCommand::Rail || view.a1_specials.copies.binary_search(&u.id).is_err());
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

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use sta_content::{DefRef, Hardpoint, PlanetRole, UnitDef, WeaponDef, WeaponKind};
    use sta_sim::{EntityId, PlayerId, Vec3, WorldView};
    use std::sync::Arc;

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
}
