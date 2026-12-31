//! The range rings of the Fleet Operations hooks: circles on the map while the pointer rests on a weapon or
//! system of the selection, and around a building that is being placed.
//!
//! Rules, the same in the 3.x, Evolution and Roots hooks unless named (read from the hooks, static, except where a
//! rule says inferred; no frame of the originals was measured). Armada I and stock Armada II have no such rings.
//!
//! - A weapon's palette button: every selected craft that carries the button's weapon or an equivalent of it
//!   ([`WeaponDef::equivalent`]) gets one ring. A weapon picture of the single-selection card: that craft alone; a
//!   special weapon's picture only once the weapon is researched (3.x: only a `showOnlyIfHasTech` weapon asks that).
//! - Both look the weapon up by the engine's one search: the first equivalent in the craft's weapon list, special or
//!   regular. So of two equivalent weapons on one craft both pictures draw the first one's ring, and a button draws
//!   the ring of a regular weapon that is equivalent to its special one, though a press would not use it.
//! - The craft's own weapon decides: no ring without `showRange`; the radius is `visibleRange`, taken as written,
//!   else the weapon's own `range`. Zero draws nothing, a negative radius the circle of its absolute value.
//! - The sensor system (picture or text, or its icon under the unit, [`SystemIcon`]) of an own craft: its live scan range. The weapons system, alike: the longest
//!   range of all its weapons, and of its regular ones. A building in placement: its `rangeScan` and its longest
//!   regular weapon range. None of these asks `showRange`.
//! - The colours are constants of the hooks, not team colours.
//!
//! A foreign craft the player's side does not see has no ring, though its card may still be up: the ring would give
//! its place away (STA64's own guard; what the original does with such a card is not measured).

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::ui::UiScale;
use sta_content::{ContentDb, ContentKey, Profile, UnitDef, WeaponDef};
use sta_sim::specials::specials_in_view;
use sta_sim::view::UnitFlags;
use sta_sim::{EntityId, Fixed, UnitView};

use crate::input::orders::Aim;
use crate::render::ghost::{Ghost, PinnedBlueprint};
use crate::render::overlays::systems::SystemIcon;
use super::super::model::{selected_special_weapon, tech_state};
use super::super::panels::GridCell;
use super::super::readouts::{Readout, ReadoutTarget};
use super::super::{Act, HudFeed, HudPointer, TargetMode};
use super::info::{SENSORS, WEAPONS};
use super::weapon_icons::{WeaponIcon, tech_locked};
use crate::shared::selection::target_seen;
use crate::render::units::to_bevy;
use crate::sim_link::SimEntities;
use crate::ui::notices::TipHover;

/// A weapon's reach, and the longest regular one: Evolution and Roots; in 3.x only the latter.
const RED: Color = Color::srgb(1.0, 0.0, 0.0);
/// A weapon's reach in 3.x.
const PURPLE: Color = Color::srgb(0.31, 0.0, 0.19);
/// The longest reach of all weapons.
const CYAN: Color = Color::srgb(0.0, 1.0, 1.0);
/// A craft's scan range.
const GREEN: Color = Color::srgb(0.0, 1.0, 0.0);
/// The scan range of a building in placement.
const SITE_GREEN: Color = Color::srgba(0.0, 0.4, 0.0, 0.15);

/// Straight pieces of a circle.
const SEGMENTS: u32 = 60;

/// What the pointer rests on, as far as it has rings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pointed {
    /// The button of a special weapon.
    Button(ContentKey),
    /// A weapon picture of the single-selection card.
    Picture(EntityId, ContentKey),
    Sensors(EntityId),
    Weapons(EntityId),
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Ring {
    unit: EntityId,
    radius: f32,
    colour: Color,
}

/// A radius a circle can be seen at; the hooks' circle of a negative radius is that of its absolute value.
fn visible(radius: Fixed) -> Option<f32> {
    (radius != Fixed::ZERO).then(|| radius.to_f32().abs())
}

/// What the hook builds do differently.
struct RingRules {
    /// The colour of a weapon's `showRange` ring.
    weapon: Color,
    /// The picture of a special weapon waits for its research only when the weapon sets `showOnlyIfHasTech`; else
    /// every special weapon's does.
    research_by_key: bool,
}

/// The rules of a game's hook; `None` for a game without rings.
fn ring_rules(profile: Profile) -> Option<RingRules> {
    match profile {
        Profile::Fo3 => Some(RingRules { weapon: PURPLE, research_by_key: true }),
        Profile::FleetOps4 | Profile::Fo4 => Some(RingRules { weapon: RED, research_by_key: false }),
        Profile::Sta1Classic | Profile::Sta2Classic | Profile::Native => None,
    }
}

/// The weapons a craft carries: its class's, in weapon order, then its specials with the ones it was granted.
fn carried<'a>(feed: &'a HudFeed, db: &'a ContentDb, def: &'a UnitDef, id: EntityId) -> impl Iterator<Item = &'a WeaponDef> {
    let own = def.hardpoints.iter().filter_map(|h| db.weapon(h.weapon.key));
    own.chain(specials_in_view(db, def, &feed.view, id).map(|(_, weapon)| weapon))
}

/// The ring of the first weapon the craft carries that is `weapon`'s equivalent; none for a craft without one.
fn weapon_ring(feed: &HudFeed, db: &ContentDb, unit: &UnitView, weapon: &WeaponDef, colour: Color) -> Option<Ring> {
    let own = carried(feed, db, db.unit(unit.def)?, unit.id).find(|w| weapon.equivalent(w))?;
    if !own.fleet_policy.display_range {
        return None;
    }
    let radius = visible(own.fleet_policy.visible_range.unwrap_or(own.range))?;
    Some(Ring { unit: unit.id, radius, colour })
}

/// Whether a weapon picture draws its ring: a regular weapon's always, a special one's once it is researched.
fn picture_draws(feed: &HudFeed, db: &ContentDb, unit: &UnitView, weapon: &WeaponDef, rules: &RingRules) -> bool {
    let asks = weapon.base.special == Some(true) && (!rules.research_by_key || weapon.fleet_policy.hide_without_tech);
    if !asks {
        return true;
    }
    let Some((tree, def)) = db.tech_tree().zip(db.unit(unit.def)) else { return true };
    !tech_locked(tree, &tech_state(feed, db, &def.race, unit.owner), weapon)
}

fn longest<'a>(weapons: impl Iterator<Item = &'a WeaponDef>) -> Option<f32> {
    weapons.map(|w| w.range).max().filter(|r| *r > Fixed::ZERO).map(Fixed::to_f32)
}

fn regular(weapon: &&WeaponDef) -> bool {
    weapon.base.special != Some(true)
}

/// The range a craft scans at now: its disc of the sensor pass, which holds failed sensors to `damagedScan`.
///
/// Inferred, not measured: a craft with `clearsFog = 0` has the ring too, from its disc among those that uncover
/// explored ground only. The hooks were not read for that key.
fn scan_range(feed: &HudFeed, unit: &UnitView, def: &UnitDef) -> Fixed {
    let Some(sight) = &feed.view.sight else { return def.sensor };
    let here: Vec<Fixed> = sight.own.iter().chain(&sight.explored).filter(|(player, _)| *player == unit.owner).flat_map(|(_, discs)| discs)
        .filter(|disc| disc.x == unit.pos.x && disc.z == unit.pos.z).map(|disc| disc.range).collect();
    // Another scanner may stand on the same spot: the class's own range is this craft's, where it is there.
    here.iter().copied().find(|range| *range == def.sensor).or_else(|| here.first().copied()).unwrap_or(Fixed::ZERO)
}

fn rings(feed: &HudFeed, pointed: Pointed) -> Vec<Ring> {
    let Some(db) = feed.content.as_deref() else { return Vec::new() };
    let Some(rules) = ring_rules(db.profile()) else { return Vec::new() };
    let live = |id: EntityId| feed.view.unit(id).filter(|u| !u.flags.contains(UnitFlags::DYING))
        .filter(|u| u.owner == feed.player || target_seen(&feed.view, Some(feed.player), id));
    let own = |id: EntityId| live(id).filter(|u| u.owner == feed.player).and_then(|u| Some((u, db.unit(u.def)?)));
    match pointed {
        Pointed::Button(weapon) => {
            let Some(weapon) = db.weapon(weapon) else { return Vec::new() };
            feed.own_selection().into_iter().filter_map(live).filter_map(|u| weapon_ring(feed, db, u, weapon, rules.weapon)).collect()
        }
        Pointed::Picture(id, weapon) => live(id).zip(db.weapon(weapon))
            .filter(|(unit, weapon)| picture_draws(feed, db, unit, weapon, &rules))
            .and_then(|(unit, weapon)| weapon_ring(feed, db, unit, weapon, rules.weapon)).into_iter().collect(),
        Pointed::Sensors(id) => own(id).and_then(|(unit, def)| visible(scan_range(feed, unit, def)))
            .map(|radius| Ring { unit: id, radius, colour: GREEN }).into_iter().collect(),
        Pointed::Weapons(id) => own(id).map(|(_, def)| {
            let all = longest(carried(feed, db, def, id)).map(|radius| Ring { unit: id, radius, colour: CYAN });
            let guns = longest(carried(feed, db, def, id).filter(regular)).map(|radius| Ring { unit: id, radius, colour: RED });
            all.into_iter().chain(guns).collect()
        }).unwrap_or_default(),
    }
}

/// The rings around a building of class `what` while it is being placed.
fn site_rings(db: &ContentDb, what: ContentKey) -> Vec<(f32, Color)> {
    let Some(def) = db.unit(what).filter(|_| ring_rules(db.profile()).is_some()) else { return Vec::new() };
    let guns = longest(def.hardpoints.iter().filter_map(|h| db.weapon(h.weapon.key)).filter(regular));
    visible(def.sensor).map(|r| (r, SITE_GREEN)).into_iter().chain(guns.map(|r| (r, RED))).collect()
}

/// The special weapon of a palette button.
pub(super) fn button_weapon<'a>(feed: &'a HudFeed, act: &Act) -> Option<&'a WeaponDef> {
    match *act {
        Act::Special(slot) | Act::Target(TargetMode::Special(slot)) => selected_special_weapon(feed, slot),
        // The speed rail of Armada I's interface, which a mod may choose on any game (`UiProfile`).
        Act::RailSpecial(position) | Act::Target(TargetMode::RailSpecial(position)) => super::a1::speed::special_weapon(feed, position),
        _ => None,
    }
}

/// What `target`, the thing with a tooltip under the pointer, stands for.
fn pointed(
    feed: &HudFeed,
    target: Entity,
    buttons: &Query<&GridCell>,
    pictures: &Query<&WeaponIcon>,
    systems: &Query<&ReadoutTarget>,
) -> Option<Pointed> {
    if let Ok(cell) = buttons.get(target) {
        return button_weapon(feed, &cell.0).map(|w| Pointed::Button(w.key));
    }
    if let Ok(icon) = pictures.get(target) {
        return Some(Pointed::Picture(icon.unit, icon.weapon));
    }
    match *systems.get(target).ok()? {
        ReadoutTarget(id, Readout::System(SENSORS)) => Some(Pointed::Sensors(id)),
        ReadoutTarget(id, Readout::System(WEAPONS)) => Some(Pointed::Weapons(id)),
        _ => None,
    }
}

/// The system icon under the pointer. The icons take no pointer events (a click goes to the map behind them), so their
/// rectangles are asked.
#[derive(SystemParam)]
pub(in crate::ui::hud) struct IconsUnderUnits<'w, 's> {
    aim: Option<Res<'w, Aim>>,
    hud: Option<Res<'w, HudPointer>>,
    ui_scale: Option<Res<'w, UiScale>>,
    icons: Query<'w, 's, (&'static SystemIcon, &'static Node)>,
}

impl IconsUnderUnits<'_, '_> {
    fn pointed(&self) -> Option<Pointed> {
        let cursor = self.aim.as_ref()?.0?.cursor / self.ui_scale.as_ref().map_or(1.0, |s| s.0).max(1e-3);
        if self.hud.as_ref().is_some_and(|hud| hud.0) {
            return None;
        }
        self.icons.iter().find_map(|(icon, node)| {
            let (Val::Px(x), Val::Px(y), Val::Px(w), Val::Px(h)) = (node.left, node.top, node.width, node.height) else { return None };
            if !Rect::new(x, y, x + w, y + h).contains(cursor) {
                return None;
            }
            match icon.system() {
                SENSORS => Some(Pointed::Sensors(icon.unit)),
                WEAPONS => Some(Pointed::Weapons(icon.unit)),
                _ => None,
            }
        })
    }
}

/// The circles to draw this frame, `(centre, radius, colour)`, at the craft or building they belong to.
#[allow(clippy::too_many_arguments)] // Bevy injects these system parameters.
pub(in crate::ui::hud) fn circles(
    feed: Res<HudFeed>,
    hover: Res<TipHover>,
    roots: Option<Res<SimEntities>>,
    places: Query<&GlobalTransform>,
    buttons: Query<&GridCell>,
    pictures: Query<&WeaponIcon>,
    systems: Query<&ReadoutTarget>,
    under_units: IconsUnderUnits,
    ghosts: Query<(&Ghost, &Transform, &Visibility), Without<PinnedBlueprint>>,
) -> Vec<(Vec3, f32, Color)> {
    let mut out = Vec::new();
    let shown = hover.target.and_then(|target| pointed(&feed, target, &buttons, &pictures, &systems)).or_else(|| under_units.pointed());
    for ring in shown.map(|p| rings(&feed, p)).unwrap_or_default() {
        // The drawn craft moves between the sim's steps; its ring moves with it.
        let drawn = roots.as_ref().and_then(|roots| roots.0.get(&ring.unit)).and_then(|e| places.get(*e).ok()).map(GlobalTransform::translation);
        if let Some(at) = drawn.or_else(|| feed.view.unit(ring.unit).map(|u| to_bevy(u.pos.to_f32()))) {
            out.push((at, ring.radius, ring.colour));
        }
    }
    if let Some(db) = feed.content.as_deref() {
        for (ghost, place, _) in ghosts.iter().filter(|(.., visibility)| **visibility != Visibility::Hidden) {
            out.extend(site_rings(db, ghost.def).into_iter().map(|(radius, colour)| (place.translation, radius, colour)));
        }
    }
    out
}

/// Draws [`circles`], flat on the map plane.
pub(in crate::ui::hud) fn draw(In(circles): In<Vec<(Vec3, f32, Color)>>, mut gizmos: Gizmos) {
    let flat = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
    for (at, radius, colour) in circles {
        gizmos.circle(Isometry3d::new(at, flat), radius, colour).resolution(SEGMENTS);
    }
}

#[cfg(test)]
#[path = "range_rings_tests.rs"]
mod tests;
