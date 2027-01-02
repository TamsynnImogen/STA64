//! Special-weapon hotkeys of the Armada II family (stock Armada II, Fleet Operations 3.x, Fleet Operations 4, Roots).
//!
//! Rules (read from the executables, static; the Roots engine and every Fleet Operations hook leave this path as the
//! stock engine has it; Armada I and Native have no such hotkeys):
//! - A special weapon's hotkey is an input map control whose label is [`SPECIAL_HOTKEY_PREFIX`] followed by the
//!   weapon's file name (case ignored). The map reader gives it; nothing else declares it. A control is pressed on
//!   the frame its chord becomes true.
//! - A press acts while the match runs and the player has own live units selected. It does nothing unless a selected
//!   craft carries that very weapon. It skips the rules that decide whether the palette shows the weapon's button
//!   (`special`, the technology checks, the multi-selection flag, the palette place): a weapon with no button still
//!   fires by its key.
//! - The object under the cursor is the press's target object. The press is refused when the weapon needs a target,
//!   the object is a craft or station, and the weapon's target keys for the object's relation and kind are off
//!   (`targetEnemyCraft`, `targetEnemyBuildings`, `targetAlliedCraft`, `targetAlliedBuildings`; every object not an
//!   enemy's counts as allied). It is refused too when the weapon needs no target or the object is no craft or
//!   station, unless two or more are selected and the object is one of them. Nothing hovered, or the one selected
//!   craft hovered, always passes.
//! - The givers are the selected craft that carry the weapon, less the hovered object when two or more are
//!   selected; then the press is the button's click: with Shift held it switches the weapon on, else it switches it
//!   off where a giver has it on, and on otherwise.
//! - A switch-off press, a weapon that needs no target, or a hovered object that is not the first selected craft
//!   gives the order at once, aimed at the hovered object when the weapon needs a target. Otherwise (an aimed weapon
//!   over empty space or over the first selected craft) the press starts the weapon's target pick, whether or not
//!   the palette shows a button for it.
//!
//! STA64's own readings: "needs a target" is the weapon's `needTarget`, or a special STA64 aims (its own aimed
//! kinds need a target or a point to fire at all). The target keys' defaults for an absent key are those of the
//! generic fire test (enemy keys on, allied keys off); INTERIM: the show test's defaults are not traced on their
//! own. The target pick STA64 starts is the palette button's pick of the same mode; a weapon with no button of its
//! mode on the palette gets a pick of its own ([`TargetMode::WeaponPick`]), which orders the selected craft that
//! carry that very weapon, each at its first copy.

use sta_content::{ContentDb, ContentKey, WeaponDef};
use sta_sim::command::{CommandKind, Order};
use sta_sim::specials::SpecialKind;
use sta_sim::view::UnitFlags;
use sta_sim::EntityId;
use sta_sim::world::EntityKind;

use super::HudFeed;
use super::commands::{self, PaletteSpecial, SpecialPress};
use super::model::{self, TargetMode};
use bevy::prelude::{DetectChanges, DetectChangesMut, Local, Res, ResMut};

use crate::input::map_keys::{self, FileControls};
use crate::shared::keys::{FileKeys, KeyBindings};
use crate::sim_link::{ContentRes, SimLink};
use crate::input::input_map::{Control, InputMap, OrderControls, SpecialControls, StopControls};

/// The label prefix of a special-weapon control in the input map; the rest of the label is the weapon's file name
/// (lookup prefix of the Armada II family's palette; read from the executable, static).
pub(crate) const SPECIAL_HOTKEY_PREFIX: &str = "wc_";

/// The input map's special-weapon controls, in file order, each with the weapon file name its label gives (lower
/// case, without an `.odf` ending).
pub(crate) fn special_controls(map: &InputMap) -> Vec<(&Control, String)> {
    named_controls(map, SPECIAL_HOTKEY_PREFIX)
}

/// The controls whose label is `prefix` (case ignored) and an ODF file name, in file order, each with that name (lower
/// case, without an `.odf` ending).
pub(super) fn named_controls<'a>(map: &'a InputMap, prefix: &str) -> Vec<(&'a Control, String)> {
    map.controls().iter().filter_map(|control| {
        let label = control.label.as_bytes();
        if label.len() <= prefix.len() || !label[..prefix.len()].eq_ignore_ascii_case(prefix.as_bytes()) {
            return None;
        }
        Some((control, weapon_stem(&control.label[prefix.len()..])))
    }).collect()
}

/// The special-weapon controls of `map`.
pub(super) fn controls_of(map: &InputMap) -> SpecialControls {
    SpecialControls(special_controls(map).into_iter().map(|(control, _)| control.clone()).collect())
}

/// Keep [`SpecialControls`] to the loaded palette's input map: its special-weapon controls in the Armada II family,
/// none elsewhere; the map's layer of the key bindings (`input::map_keys`) in every game; [`StopControls`] and [`OrderControls`] to the controls of its stop and other order commands.
#[allow(clippy::type_complexity)] // the parameters of a system
pub(super) fn sync_controls(
    stock: Option<Res<super::stock::StockState>>,
    controls: Option<ResMut<SpecialControls>>,
    stop: Option<ResMut<StopControls>>,
    orders: Option<ResMut<OrderControls>>,
    (content, link, file, bindings): (Option<Res<ContentRes>>, Option<Res<SimLink>>, Option<ResMut<FileControls>>, Option<ResMut<KeyBindings>>),
    mut layer: Local<Option<(FileKeys, FileControls)>>,
) {
    let changed = stock.as_ref().is_some_and(|stock| stock.is_changed()) || content.as_ref().is_some_and(|content| content.is_changed());
    if changed || link.is_none() {
        let map = super::stock::toggles::input_map(stock.as_deref()).or_else(|| super::stock::toggles::a1_input_map(stock.as_deref()));
        *layer = link.and(map).zip(content.as_deref()).map(|(map, content)| {
            let profile = content.0.profile();
            (map_keys::file_keys(map, profile), FileControls::of(map, profile))
        });
    }
    if let Some(mut file) = file {
        file.set_if_neq(layer.as_ref().map(|(_, controls)| controls.clone()).unwrap_or_default());
    }
    // Every frame: settings read from the disk or applied under Controls come without the layer.
    if let Some(mut bindings) = bindings {
        map_keys::put(&mut bindings, layer.as_ref().map(|(keys, _)| keys.clone()));
    }
    let Some(mut controls) = controls else { return };
    if stock.as_ref().is_some_and(|stock| !stock.is_changed()) {
        return;
    }
    if let Some(mut stop) = stop {
        stop.set_if_neq(StopControls(super::stock::toggles::stop_controls(stock.as_deref())));
    }
    if let Some(mut orders) = orders {
        orders.set_if_neq(super::stock::toggles::order_controls(stock.as_deref()));
    }
    controls.set_if_neq(super::stock::toggles::input_map(stock.as_deref()).map(controls_of).unwrap_or_default());
}

/// A weapon file name as the hotkey labels and [`sta_content::WeaponDef::odf`] compare: lower case, no `.odf`.
fn weapon_stem(name: &str) -> String {
    let name = name.trim().to_ascii_lowercase();
    name.strip_suffix(".odf").map_or_else(|| name.clone(), str::to_owned)
}

/// What one special-weapon hotkey press does.
#[derive(Debug, PartialEq)]
pub(crate) enum SpecialHotkey {
    /// Orders given at once, each with the units it names.
    Orders(Vec<(CommandKind, Vec<EntityId>)>),
    /// The weapon's target pick starts.
    Pick(TargetMode),
}

/// The effect of pressing the hotkey of the weapon `stem` with `hovered` under the cursor and Shift `shift`; `None`
/// when the press does nothing. See the module notes for the rule.
pub(crate) fn special_hotkey(feed: &HudFeed, stem: &str, hovered: Option<EntityId>, shift: bool) -> Option<SpecialHotkey> {
    let db = feed.content.as_deref().filter(|db| commands::rules::MergedLists::of(db.profile()).is_some())?;
    let own = own_selection(feed);
    let first = own.first()?.id;
    let selected: Vec<EntityId> = own.iter().map(|u| u.id).collect();
    let (kind, weapon, mut members) = carriers(feed, db, |w| weapon_stem(&w.odf) == stem)?;
    let aimed = weapon.base.need_target == Some(true) || matches!(
        kind,
        SpecialKind::A2(sta_content::A2Target::Entity | sta_content::A2Target::Point)
            | SpecialKind::A1(sta_content::A1SpecialKind::Gemini | sta_content::A1SpecialKind::EngineeringTeam | sta_content::A1SpecialKind::Stasis)
    );
    let hovered = hovered.and_then(|id| feed.view.unit(id)).filter(|u| !u.flags.contains(UnitFlags::DYING));
    if let Some(h) = hovered && !shown(feed, weapon, aimed, &selected, h) {
        return None;
    }
    if selected.len() >= 2 && let Some(h) = hovered {
        members.retain(|&(id, _)| id != h.id);
    }
    let special = PaletteSpecial { key: 0, kind, weapon: weapon.key, members };
    let off = !shift && commands::special_giver_members(feed, &special).iter().any(|&(id, slot)| commands::special_on(feed, id, slot));
    if off || !aimed {
        let press = if shift { SpecialPress::SwitchOn } else { SpecialPress::Plain };
        let orders = commands::special_press_orders(feed, &special, press);
        return (!orders.is_empty()).then_some(SpecialHotkey::Orders(orders));
    }
    if let Some(h) = hovered.filter(|h| h.id != first) {
        let (orders, _) = super::special_target_orders(feed, &special, Some(h.id), Some(h.pos))?;
        return Some(SpecialHotkey::Orders(orders.into_iter().map(command).collect()));
    }
    // The pick of the palette button of the same mode, else the weapon's own.
    let mode = commands::palette_specials(feed).into_iter()
        .find(|s| db.weapon(s.weapon).is_some_and(|w| commands::same_mode(db, w, weapon)))
        .map_or(TargetMode::WeaponPick(weapon.key), |s| TargetMode::Special(s.key));
    super::target_mode_available(feed, mode).then_some(SpecialHotkey::Pick(mode))
}

/// The own selected units that are finished, in selection order.
pub(super) fn own_selection(feed: &HudFeed) -> Vec<&sta_sim::UnitView> {
    feed.selected_units().into_iter().filter(|u| u.owner == feed.player && model::finished(u)).collect()
}

/// A special's kind, its weapon and the craft that carry it, each with the slot of its copy.
type Carried<'a> = (SpecialKind, &'a WeaponDef, Vec<(EntityId, u8)>);

/// The first selected craft's copy of the first special `matches` takes, and every own selected craft that carries
/// one, each at its first copy; `None` when no selected craft carries one.
fn carriers<'a>(feed: &'a HudFeed, db: &'a ContentDb, matches: impl Fn(&WeaponDef) -> bool) -> Option<Carried<'a>> {
    let mut members = Vec::new();
    let mut found = None;
    for u in own_selection(feed) {
        let Some(def) = db.unit(u.def) else { continue };
        let carried = sta_sim::specials::specials_in_view(db, def, &feed.view, u.id).enumerate()
            .find(|(_, (_, weapon))| matches(weapon));
        if let Some((slot, (kind, weapon))) = carried
            && let Ok(slot) = u8::try_from(slot)
        {
            members.push((u.id, slot));
            found.get_or_insert((kind, weapon));
        }
    }
    let (kind, weapon) = found?;
    Some((kind, weapon, members))
}

/// The special a weapon's own target pick ([`TargetMode::WeaponPick`]) orders: every own selected craft that carries
/// the weapon `weapon`, each at its first copy (Armada II family).
pub(super) fn weapon_special(feed: &HudFeed, weapon: ContentKey) -> Option<PaletteSpecial> {
    let db = feed.content.as_deref().filter(|db| commands::rules::MergedLists::of(db.profile()).is_some())?;
    let (kind, weapon, members) = carriers(feed, db, |w| w.key == weapon)?;
    Some(PaletteSpecial { key: 0, kind, weapon: weapon.key, members })
}

/// An order with the units it names.
fn command(order: Order) -> (CommandKind, Vec<EntityId>) {
    let units = match &order { Order::Special { units, .. } => units.clone(), _ => Vec::new() };
    (CommandKind::Order(order), units)
}

/// The palette's show test against the hovered object `h` (see the module notes).
fn shown(feed: &HudFeed, weapon: &WeaponDef, aimed: bool, selected: &[EntityId], h: &sta_sim::UnitView) -> bool {
    if selected == [h.id] {
        return true;
    }
    let kind = feed.def(h).map(EntityKind::of_def);
    let craft = matches!(kind, Some(EntityKind::Craft | EntityKind::Station)) && feed.def(h).is_some_and(|d| d.planet_role.is_none());
    if !aimed || !craft {
        return selected.len() >= 2 && selected.contains(&h.id);
    }
    let station = kind == Some(EntityKind::Station);
    let mask = &weapon.base.targets;
    // A disguised unit is asked by the side it shows (read from the executable, static).
    let owner = sta_sim::context::clicked_owner(feed.content.as_deref(), &feed.view, h);
    match (super::enemy_target(feed, owner), station) {
        (true, false) => mask.enemy_craft.unwrap_or(true),
        (true, true) => mask.enemy_buildings.unwrap_or(true),
        (false, false) => mask.allied_craft.unwrap_or(false),
        (false, true) => mask.allied_buildings.unwrap_or(false),
    }
}
