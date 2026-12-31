//! Fleet Operations weapon pictures over the single-selection systems backdrop.

use bevy::prelude::*;
use bevy::ui::RelativeCursorPosition;
use sta_content::{Availability, ContentDb, Profile, TechTree, UnitDef, WeaponDef};
use sta_sim::{ContentKey, EntityId, Fixed, TICK_HZ, Tick, UnitView};

use super::super::{HudFeed, model::{HudTechState, tech_state}};
use super::{StockLayout, node};
use crate::render::gui_sprites::{GuiImage, picture_fill::{Fill, FillPart, PictureFill}};

mod rules;
use rules::{LongWait, long_wait};

/// Consecutive weapon entries retain their one-based ODF labels, including after
/// unresolved weapons. A2FOExtensions can author as many as 128 icon positions.
const WEAPON_SLOTS: usize = 128;

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::ui::hud) struct WeaponIcon {
    pub slot: usize,
    backdrop: Entity,
    pub(super) unit: EntityId,
    pub(super) weapon: ContentKey,
    pub(super) mount: u8,
    /// The technology tree gives the weapon no button: no picture and no tooltip either.
    withheld: bool,
}

#[cfg(test)]
impl WeaponIcon {
    pub(super) fn for_tests(backdrop: Entity, unit: EntityId, weapon: ContentKey) -> Self {
        Self { slot: 1, backdrop, unit, weapon, mount: 0, withheld: false }
    }
}

// The colours of the hooks' weapon pictures (read from the hooks and the executable, static; the energy underlay also
// measured in Roots). The ready colour is `ready_tint` (the sheet's `weaponIcon*Color` keys, else the vanilla green
// `infobar::healthy_colour`).
const NEGATIVE: Color = Color::srgb(1.0, 1.0, 0.0);
const TECH_LOCKED: Color = Color::srgb(0.5, 0.5, 0.5);
const SHORT_OF_ENERGY_UNDERLAY: Color = Color::srgb(0.25, 0.2, 0.0);
const ACTIVE_UNDERLAY: Color = Color::srgb(0.2, 0.25, 0.2);
/// The underlay of a reload is the ready colour at this strength: Roots divides its own colour by four, the other two
/// hooks have the dark green that makes of their fixed green (read from the hooks, static; Roots measured).
const RELOAD_UNDERLAY: f32 = 0.25;
/// What a weapon that is on adds to each channel in its bright phase: Roots adds it, the other hooks have the light green
/// that makes of their fixed green (read from the hooks, static).
const ACTIVE_ADDS: f32 = 0.7;
/// A reload shorter than a second brightens the whole picture from this strength on (read from the hooks, static; the
/// brightening measured in Roots).
const QUICK_RELOAD_FROM: f32 = 0.2;
/// What is left of the bright colour of the other pictures while the pointer singles one weapon out (read from the
/// hooks, static).
const DIMMED: f32 = 0.5;

/// What decides one weapon picture.
#[derive(Clone, Copy, Debug)]
struct Charge {
    /// The technology tree keeps the weapon from its owner.
    locked: bool,
    special: bool,
    /// The weapon is switched on.
    on: bool,
    energy: Fixed,
    /// The special energy a shot takes, the ordnance's part included.
    need: Fixed,
    /// Ticks left of the reload, and the ticks they are measured against.
    left: Tick,
    whole: Tick,
    /// The pointer rests on the button of another weapon of the craft.
    dimmed: bool,
}

/// A weapon picture: in one colour, or in two.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Look {
    Whole(Color),
    Part(Fill),
}

fn rgb(colour: Color) -> [f32; 3] {
    let c = colour.to_srgba();
    [c.red, c.green, c.blue]
}

fn scaled(colour: Color, by: f32) -> Color {
    let [r, g, b] = rgb(colour).map(|c| c * by);
    Color::srgb(r, g, b)
}

/// The look of a weapon picture (the three Fleet Operations hooks, read from the hooks, static; the shapes measured in
/// Roots). Short of special energy, the share is energy over need; else it is the reload, full without a `shotDelay`.
/// The dark picture lies under the bright share: the left part for a regular weapon, a sector for a special one.
/// `bright` is the bright phase of the engine's flash. While another weapon is singled out the bright colour is
/// halved; the dark one under it and a locked weapon's grey are not.
fn look(charge: Charge, long_wait: LongWait, ready: Color, bright: bool) -> Look {
    if charge.locked {
        return Look::Whole(TECH_LOCKED);
    }
    let short = charge.energy < charge.need;
    let mut share = if short {
        charge.energy.to_f32() / charge.need.to_f32()
    } else if charge.whole == 0 {
        1.0
    } else {
        1.0 - charge.left as f32 / charge.whole as f32
    };
    let strength = if charge.dimmed { DIMMED } else { 1.0 };
    let mut state = ready;
    let mut underlay = if short { SHORT_OF_ENERGY_UNDERLAY } else { scaled(ready, RELOAD_UNDERLAY) };
    if share < 0.0 {
        if long_wait == LongWait::Warns {
            return Look::Whole(if bright { scaled(NEGATIVE, strength) } else { underlay });
        }
        share = 1.0;
    } else if charge.on && bright {
        let [r, g, b] = rgb(ready).map(|c| (c + ACTIVE_ADDS).min(1.0));
        (state, underlay) = (Color::srgb(r, g, b), ACTIVE_UNDERLAY);
    }
    state = scaled(state, strength);
    if share >= 1.0 {
        return Look::Whole(state);
    }
    if !short && charge.whole < Tick::from(TICK_HZ) {
        return Look::Whole(scaled(state, QUICK_RELOAD_FROM + (1.0 - QUICK_RELOAD_FROM) * share));
    }
    let part = if charge.special { FillPart::Turn } else { FillPart::Left };
    Look::Part(Fill { part, share, inside: rgb(state), outside: rgb(underlay) })
}

/// The ticks left of the reload of the weapon at hardpoint `mount` of `unit`, and what they are measured against. A
/// row of the craft's own waits comes first (regular weapons, replacement weapons, the hooks' own cannon class); any
/// other special keeps its wait with the specials. Point and ordnance defence set no wait: they look full, or short of
/// energy (read from the hooks, static).
fn reload(feed: &HudFeed, db: &ContentDb, def: &UnitDef, unit: EntityId, mount: u8, weapon: &WeaponDef) -> (Tick, Tick) {
    if let Some(wait) = feed.weapon_waits.iter().find(|wait| wait.unit == unit && wait.mount == mount) {
        return (wait.left, wait.whole);
    }
    let left = special_slot(db, def, mount).map_or(0, |slot| sta_sim::specials::a2_special_wait_left(&feed.view, unit, slot));
    (left, weapon.refire)
}

/// The place among the unit's specials of the weapon at hardpoint `mount`.
fn special_slot(db: &ContentDb, def: &UnitDef, mount: u8) -> Option<u8> {
    let slot = sta_sim::specials::specials_indexed(db, def).position(|(hardpoint, ..)| hardpoint == usize::from(mount))?;
    u8::try_from(slot).ok()
}

/// Whether the player sees the unit; a view without visibility lists shows everything.
fn seen(feed: &HudFeed, unit: EntityId) -> bool {
    let visibility = &feed.view.visibility;
    visibility.is_empty()
        || visibility.binary_search_by_key(&feed.player, |(player, _)| *player).is_ok_and(|i| visibility[i].1.binary_search(&unit).is_ok())
}

/// The colour of a weapon icon that has its energy, by the weapons system's state: `weaponIconColor`
/// and its Low, Critical, Disabled and Destroyed variants, each falling back to the matching
/// `systemIcon*Color`, then to the healthy tier's colour, then to the vanilla green (modding guide).
fn ready_tint(layout: Option<&StockLayout>, health: Fixed, on: bool) -> Color {
    let tier = super::info::system_icon_key(health, on);
    let weapon_key = match tier.as_str() {
        "systemIconHealthyColor" => "weaponIconColor".to_owned(),
        other => other.replacen("systemIcon", "weaponIcon", 1),
    };
    let colour = |key: &str| layout.and_then(|l| l.colour(key));
    let healthy = || colour("weaponIconColor").or_else(|| colour("systemIconHealthyColor")).unwrap_or_else(super::infobar::healthy_colour);
    colour(&weapon_key).or_else(|| colour(&tier)).unwrap_or_else(healthy)
}

/// The ready colour of `weapon`'s picture: `ready`, or the layout's `systemIconHealthyColor` (vanilla green without
/// one) for a weapon in the game's [`rules::system_colour_slot`].
fn own_ready_tint(profile: Profile, layout: Option<&StockLayout>, weapon: &WeaponDef, ready: Color) -> Color {
    if rules::system_colour_slot(profile) == Some(weapon.status_match.button_slot) {
        layout.and_then(|l| l.colour("systemIconHealthyColor")).unwrap_or_else(super::infobar::healthy_colour)
    } else {
        ready
    }
}

/// Whether the technology tree still keeps a weapon from the seat whose state `owned` is.
pub(super) fn tech_locked(tree: &TechTree, owned: &HudTechState, weapon: &WeaponDef) -> bool {
    matches!(tree.availability(&weapon.odf, owned), Availability::Locked { .. } | Availability::Withheld)
}

fn icon_position(raw: &sta_odf::Odf, slot: usize) -> Option<Vec2> {
    let key = format!("weapon{slot}IconPos");
    if !has_key(raw, &key) {
        return None;
    }
    let value = raw.str(&key)?;
    let mut words = value
        .split(|c: char| c.is_ascii_whitespace() || c == ',')
        .filter(|word| !word.is_empty());
    let x = words.next()?.parse::<f32>().ok()?;
    let y = words.next()?.parse::<f32>().ok()?;
    (x.is_finite() && y.is_finite()).then_some(Vec2::new(x, y))
}

fn has_key(raw: &sta_odf::Odf, key: &str) -> bool {
    // PrefixFirst ODF lookup would otherwise let `weapon1` match `weapon10`.
    raw.keys()
        .any(|authored| authored.eq_ignore_ascii_case(key))
}

fn icon_rect(
    display: super::super::layout::R,
    size: super::super::layout::R,
    position: Vec2,
) -> super::super::layout::R {
    // The native placement scales both coordinates as percentages of infoSingleSystemsDisplay,
    // then centres infoSingleSystemsIcon at that point (read from the executable, static).
    super::super::layout::R::new(
        display.x + display.w * position.x * 0.01 - size.w * 0.5,
        display.y + display.h * position.y * 0.01 - size.h * 0.5,
        size.w,
        size.h,
    )
}

/// Whether the profile places weapon pictures by `weapon<n>IconPos`: only the three Fleet Operations
/// hooks read the key (Roots included); stock Armada II, Armada I and Native have no reader (read from
/// the executable and the hooks, static).
fn reads_icon_positions(profile: sta_content::Profile) -> bool {
    profile.has_fo_hook()
}

pub(super) fn weapon_stem(name: &str) -> &str {
    let file = name.rsplit(['/', '\\']).next().unwrap_or(name);
    file.strip_suffix(".odf").unwrap_or(file)
}

/// The weapon classes the unit's definition mounts, in mount order, each once per entry (an unresolved class is skipped).
pub(super) fn mounted_weapons(unit: &UnitView, db: &ContentDb) -> Vec<ContentKey> {
    let Some(def) = db.unit(unit.def) else { return Vec::new() };
    let mut out = Vec::new();
    for slot in 1..=WEAPON_SLOTS {
        let key = format!("weapon{slot}");
        if !has_key(&def.raw, &key) {
            break;
        }
        let Some(name) = def.raw.str(&key).map(str::trim).filter(|n| !n.is_empty()) else { break };
        if let Some(weapon) = db.key(weapon_stem(name)).and_then(|key| db.weapon(key)) {
            out.push(weapon.key);
        }
    }
    out
}

pub(super) fn spawn(
    commands: &mut Commands,
    root: Entity,
    (display, size): (super::super::layout::R, super::super::layout::R),
    backdrop: Entity,
    unit: &UnitView,
    db: &ContentDb,
) {
    if !reads_icon_positions(db.profile()) {
        return;
    }
    let Some(def) = db.unit(unit.def) else { return };

    let mut mount = 0;
    for slot in 1..=WEAPON_SLOTS {
        let key = format!("weapon{slot}");
        if !has_key(&def.raw, &key) {
            break;
        }
        let Some(name) = def.raw.str(&key) else { break };
        let name = name.trim();
        if name.is_empty() {
            break;
        }
        let Some(weapon) = db.key(weapon_stem(name)).and_then(|key| db.weapon(key)) else {
            continue;
        };
        let index = mount;
        mount += 1;
        let Some(position) = icon_position(&def.raw, slot) else {
            continue;
        };
        let stem = weapon_stem(&weapon.odf);
        let mut image = GuiImage::new(format!("i_{stem}")).with_color(Color::srgb(0.0, 1.0, 0.0));
        // The native icon names this ordered fallback (read from the executable, static).
        image.names.push("systemicon_default".to_owned());
        commands.spawn((
            node(icon_rect(display, size, position)),
            image,
            PictureFill::default(),
            super::effect_bar::weapon_tooltip(weapon),
            WeaponIcon {
                slot,
                backdrop,
                unit: unit.id,
                weapon: weapon.key,
                mount: index,
                withheld: false,
            },
            RelativeCursorPosition::default(),
            Visibility::Hidden,
            ChildOf(root),
        ));
    }
}

pub(in crate::ui::hud) fn update_tint(
    feed: Res<HudFeed>,
    status: Option<Res<crate::ui::hud::status::StatusFeed>>,
    state: Option<Res<super::StockState>>,
    hover: Option<Res<crate::ui::notices::TipHover>>,
    buttons: Query<&super::super::panels::GridCell>,
    mut icons: Query<(&mut WeaponIcon, &mut GuiImage, &mut PictureFill)>,
) {
    // Only the single-selection card owns these sprites.
    let Some(unit) = icons
        .iter()
        .next()
        .and_then(|(icon, ..)| feed.view.unit(icon.unit))
    else {
        return;
    };
    let Some(db) = feed.content.as_deref() else {
        return;
    };
    let Some(def) = db.unit(unit.def) else { return };
    let energy = unit.energy.map_or(def.special_energy_max, |[now, _]| now);
    let tech = db
        .tech_tree()
        .map(|tree| (tree, tech_state(&feed, db, &def.race, unit.owner)));
    // The weapons system is index 1 of the sim's system order.
    let (health, on) = status
        .as_deref()
        .and_then(|s| s.systems.iter().find(|v| v.entity == unit.id))
        .map_or((Fixed::ONE, true), |v| (v.health[1], v.on[1]));
    let layout = state.as_deref().and_then(|st| st.layout.as_ref());
    let ready = ready_tint(layout, health, on);
    let long_wait = long_wait(db.profile());
    let bright = super::effect_bar::blink_on(feed.view.tick);
    let seen = seen(&feed, unit.id);
    for (mut icon, ..) in &mut icons {
        let withheld = db.weapon(icon.weapon)
            .is_some_and(|w| w.base.special == Some(true) && !super::super::commands::possible(db, w, false, &feed.view, def, unit.id));
        if icon.withheld != withheld {
            icon.withheld = withheld;
        }
    }
    // The weapon whose palette button is under the pointer: the craft's first of that mode, if it has a picture.
    let singled = hover.as_deref().and_then(|hover| buttons.get(hover.target?).ok())
        .and_then(|cell| super::range_rings::button_weapon(&feed, &cell.0))
        .and_then(|weapon| icons.iter().map(|(icon, ..)| icon).filter(|icon| !icon.withheld)
            .filter(|icon| db.weapon(icon.weapon).is_some_and(|own| weapon.equivalent(own)))
            .map(|icon| icon.slot).min());
    for (icon, mut image, mut fill) in &mut icons {
        let Some(weapon) = db.weapon(icon.weapon) else {
            continue;
        };
        let dimmed = singled.is_some_and(|slot| slot != icon.slot);
        let ready = own_ready_tint(db.profile(), layout, weapon, ready);
        let special = weapon.base.special == Some(true);
        let locked = (special || weapon.resupply_filter.is_some())
            && tech.as_ref().is_some_and(|(tree, owned)| tech_locked(tree, owned, weapon));
        // The hooks ask nothing about the owner. STA64 tells the charge only of a ship the player sees; the
        // pictures of any other one look ready.
        let look = if seen || locked {
            let (left, whole) = reload(&feed, db, def, unit.id, icon.mount, weapon);
            let on = special_slot(db, def, icon.mount).is_some_and(|slot| sta_sim::specials::a1_special_active(&feed.view, unit.id, slot));
            look(Charge { locked, special, on, energy, need: weapon.recharge_need, left, whole, dimmed }, long_wait, ready, bright)
        } else {
            Look::Whole(if dimmed { scaled(ready, DIMMED) } else { ready })
        };
        // A picture that cannot be split is drawn whole in the colour of its full part.
        let (color, part) = match look {
            Look::Whole(color) => (color, None),
            Look::Part(part) => (Color::srgb_from_array(part.inside), Some(part)),
        };
        if image.color != color {
            image.color = color;
        }
        if fill.0 != part {
            fill.0 = part;
        }
    }
}

/// The GUI painter removes `ImageNode` when the mounted backdrop SPR or its
/// texture cannot be resolved. An unresolved icon also loses its hover target, and so does the picture of a special
/// weapon that gets no button from the technology tree (the three Fleet Operations hooks, read from the hooks, static).
pub(in crate::ui::hud) fn update_visibility(
    pictures: Query<(), With<ImageNode>>,
    mut icons: Query<(Entity, &WeaponIcon, &mut Visibility)>,
) {
    for (entity, icon, mut visibility) in &mut icons {
        let next = if !icon.withheld && pictures.contains(icon.backdrop) && pictures.contains(entity) {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *visibility != next {
            *visibility = next;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::notices::{TipDelays, Tooltip};
    use crate::ui::hud::layout::R;

    const GREEN: Color = Color::srgb(0.0, 1.0, 0.0);
    const SECOND: Tick = TICK_HZ as Tick;

    fn charge(special: bool) -> Charge {
        Charge { locked: false, special, on: false, energy: Fixed::from_int(10), need: Fixed::from_int(10), left: 0, whole: 4 * SECOND, dimmed: false }
    }

    fn part(part: FillPart, share: f32, inside: [f32; 3], outside: [f32; 3]) -> Look {
        Look::Part(Fill { part, share, inside, outside })
    }

    #[test]
    fn a_reload_fills_the_left_part_of_a_regular_weapon_and_turns_round_a_special_one() {
        let (bright, dark) = ([0.0, 1.0, 0.0], [0.0, 0.25, 0.0]);
        for (special, shape) in [(false, FillPart::Left), (true, FillPart::Turn)] {
            let at = |left| look(Charge { left, ..charge(special) }, LongWait::LooksReady, GREEN, true);
            assert_eq!(at(4 * SECOND), part(shape, 0.0, bright, dark));
            assert_eq!(at(SECOND), part(shape, 0.75, bright, dark));
            assert_eq!(at(0), Look::Whole(GREEN));
        }
        // The underlay follows the sheet's colour.
        let blue = Color::srgb(0.0, 0.4, 1.0);
        assert_eq!(look(Charge { left: 2 * SECOND, ..charge(false) }, LongWait::LooksReady, blue, true), part(FillPart::Left, 0.5, [0.0, 0.4, 1.0], [0.0, 0.1, 0.25]));
        assert_eq!(look(Charge { left: 5, whole: 0, ..charge(false) }, LongWait::Warns, GREEN, true), Look::Whole(GREEN), "no `shotDelay`");
    }

    #[test]
    fn short_energy_comes_before_the_reload_and_has_its_own_underlay() {
        let short = Charge { energy: Fixed::from_int(5), left: SECOND, ..charge(true) };
        assert_eq!(look(short, LongWait::Warns, GREEN, true), part(FillPart::Turn, 0.5, [0.0, 1.0, 0.0], [0.25, 0.2, 0.0]));
        // Also for a weapon with a quick reload.
        assert_eq!(look(Charge { whole: 1, ..short }, LongWait::Warns, GREEN, true), part(FillPart::Turn, 0.5, [0.0, 1.0, 0.0], [0.25, 0.2, 0.0]));
        assert_eq!(look(Charge { need: Fixed::ZERO, energy: Fixed::ZERO, ..charge(true) }, LongWait::Warns, GREEN, true), Look::Whole(GREEN));
    }

    #[test]
    fn a_reload_under_a_second_brightens_the_whole_picture() {
        let whole = SECOND / 2;
        for special in [false, true] {
            assert_eq!(look(Charge { left: whole, whole, ..charge(special) }, LongWait::Warns, GREEN, true), Look::Whole(Color::srgb(0.0, 0.2, 0.0)));
        }
        assert!(matches!(look(Charge { left: SECOND, whole: SECOND, ..charge(false) }, LongWait::Warns, GREEN, true), Look::Part(_)), "a second is no quick reload");
    }

    #[test]
    fn a_wait_longer_than_the_shot_delay_warns_except_in_roots() {
        let slow = Charge { left: 5 * SECOND, ..charge(false) };
        for profile in [Profile::Fo3, Profile::FleetOps4] {
            assert_eq!(look(slow, long_wait(profile), GREEN, true), Look::Whole(NEGATIVE), "{profile:?}");
            assert_eq!(look(slow, long_wait(profile), GREEN, false), Look::Whole(Color::srgb(0.0, 0.25, 0.0)), "{profile:?}");
        }
        assert_eq!(look(slow, long_wait(Profile::Fo4), GREEN, true), Look::Whole(GREEN));
    }

    #[test]
    fn a_weapon_that_is_on_flashes_light_and_a_locked_one_is_grey() {
        let on = Charge { on: true, left: 2 * SECOND, ..charge(true) };
        assert_eq!(look(on, LongWait::LooksReady, GREEN, true), part(FillPart::Turn, 0.5, [0.7, 1.0, 0.7], [0.2, 0.25, 0.2]));
        assert_eq!(look(on, LongWait::LooksReady, GREEN, false), part(FillPart::Turn, 0.5, [0.0, 1.0, 0.0], [0.0, 0.25, 0.0]));
        assert_eq!(look(Charge { locked: true, ..on }, LongWait::Warns, GREEN, true), Look::Whole(TECH_LOCKED));
    }

    #[test]
    fn a_dimmed_picture_halves_its_bright_colour_only() {
        let dim = Charge { dimmed: true, ..charge(true) };
        assert_eq!(look(dim, LongWait::Warns, GREEN, true), Look::Whole(Color::srgb(0.0, 0.5, 0.0)));
        assert_eq!(look(Charge { left: SECOND, ..dim }, LongWait::Warns, GREEN, true), part(FillPart::Turn, 0.75, [0.0, 0.5, 0.0], [0.0, 0.25, 0.0]));
        assert_eq!(look(Charge { left: 5 * SECOND, ..dim }, LongWait::Warns, GREEN, true), Look::Whole(Color::srgb(0.5, 0.5, 0.0)));
        assert_eq!(look(Charge { left: 5 * SECOND, ..dim }, LongWait::Warns, GREEN, false), Look::Whole(Color::srgb(0.0, 0.25, 0.0)));
        assert_eq!(look(Charge { locked: true, ..dim }, LongWait::Warns, GREEN, true), Look::Whole(TECH_LOCKED));
    }

    /// The colours and the visibility of the pictures of a cruiser with two special weapons and a point defence, the
    /// technology tree `tree` and the pointer on the button of the special at `pointer`.
    fn pictures(profile: Profile, tree: Option<&str>, pointer: Option<u8>, waits: &[(u8, Tick, Tick)], pd_on: bool) -> Vec<(Color, Option<f32>, bool)> {
        use sta_content::{A2Effect, A2SpecialDef, A2Target, DefRef, Hardpoint, WeaponKind};
        use sta_sim::{PlayerId, WorldSource};
        let text = "weapon1 = wi_a\nweapon1IconPos = 10 10\nweapon2 = wi_b\nweapon2IconPos = 20 10\nweapon3 = wi_pd\nweapon3IconPos = 30 10\n";
        let base = cruiser_content(profile, text);
        let mut features = profile.features();
        (features.pd_energy, features.point_defense_cycles) = (true, true);
        let mut builder = ContentDb::builder().profile(profile).features(features);
        for (n, name) in ["wi_a", "wi_b", "wi_pd"].into_iter().enumerate() {
            let pd = name == "wi_pd";
            let mut weapon = WeaponDef::new(name, name, if pd { WeaponKind::PointDefence } else { WeaponKind::Beam });
            weapon.base.special = Some(true);
            weapon.refire = 4 * SECOND;
            weapon.status_match.weapon_type = name.to_owned();
            weapon.status_match.button_slot = n as i64;
            weapon.a2_special = (!pd).then_some(A2SpecialDef {
                target: A2Target::Immediate, effect: A2Effect::RestoreShields(Fixed::ONE),
                duration: 0, flight: 0, max_targets: 1, hit_condition: 0, projectile: false,
            });
            weapon.raw = std::sync::Arc::new(sta_odf::resolve(name, &mut |_| Some(format!("buttonSlot = {}\n", n + 1))).unwrap());
            builder = builder.weapon(weapon);
        }
        for unit in base.units().filter(|unit| unit.odf == "fx_cruiser") {
            let mut unit = unit.clone();
            unit.hardpoints = ["wi_a", "wi_b", "wi_pd"].map(|w| Hardpoint { weapon: DefRef::new(w), node: String::new(), arc: None }).to_vec();
            unit.build = Default::default();
            builder = builder.unit(unit);
        }
        let mut db = builder.build().unwrap();
        if let Some(tree) = tree {
            db = db.with_tech_tree(TechTree::parse("wi.tt", tree).0);
        }
        let db = std::sync::Arc::new(db);
        let mut source = sta_sim::fake::ScriptedSource::from_json5(
            "{ units: [{ id: 1, def: 'fx_cruiser', owner: 1, hull: 100, rails: [{ at: 0, pos: { x: 0, y: 0, z: 0 } }] }] }", &db,
        ).unwrap();
        let mut view = (*source.step(&[]).view).clone();
        view.units[0].owner = PlayerId(1);
        if pd_on {
            view.a1_specials.active = vec![(EntityId(1), 2)];
        }
        let unit = view.units[0].clone();
        let mut app = App::new();
        app.insert_resource(HudFeed {
            view: std::sync::Arc::new(view), player: PlayerId(1), selected: vec![EntityId(1)], content: Some(db.clone()),
            weapon_waits: waits.iter().map(|&(mount, left, whole)| sta_sim::combat::weapons::WeaponWait { unit: EntityId(1), mount, left, whole }).collect(),
            ..default()
        }).init_resource::<crate::ui::notices::TipHover>().add_systems(Update, (update_tint, update_visibility).chain());
        let world = app.world_mut();
        let root = world.spawn_empty().id();
        let backdrop = world.spawn(ImageNode::default()).id();
        let button = world.spawn(super::super::super::panels::GridCell(crate::ui::hud::Act::Special(pointer.unwrap_or(1)))).id();
        world.resource_mut::<crate::ui::notices::TipHover>().target = pointer.map(|_| button);
        spawn(&mut world.commands(), root, (R::new(0.0, 0.0, 200.0, 100.0), R::new(0.0, 0.0, 34.0, 34.0)), backdrop, &unit, &db);
        world.flush();
        let icons: Vec<Entity> = world.query_filtered::<Entity, With<WeaponIcon>>().iter(world).collect();
        for icon in icons {
            world.entity_mut(icon).insert(ImageNode::default());
        }
        app.update();
        let world = app.world_mut();
        let mut rows: Vec<_> = world.query::<(&WeaponIcon, &GuiImage, &PictureFill, &Visibility)>().iter(world)
            .map(|(icon, image, fill, visibility)| (icon.slot, (image.color, fill.0.map(|fill| fill.share), *visibility != Visibility::Hidden))).collect();
        rows.sort_by_key(|row| row.0);
        rows.into_iter().map(|row| row.1).collect()
    }

    #[test]
    fn a_special_without_a_button_by_the_technology_tree_has_no_picture() {
        for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            let shown = |tree| -> Vec<bool> { pictures(profile, tree, None, &[], false).into_iter().map(|row| row.2).collect() };
            assert_eq!(shown(None), [true; 3], "{profile:?}: no tree");
            assert_eq!(shown(Some("wi_a 0\nwi_pd 0\n")), [true, false, true], "{profile:?}: not listed");
            // Listed with an unmet requirement: greyed, still there.
            let rows = pictures(profile, Some("wi_a 1 wi_b\nwi_b 1 wi_a\nwi_pd 0\n"), None, &[], false);
            assert_eq!((rows[0].0, rows[0].2), (TECH_LOCKED, true), "{profile:?}");
        }
    }

    #[test]
    fn the_pointer_on_a_weapons_button_dims_the_other_pictures() {
        let half = scaled(GREEN, DIMMED);
        for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            let colours = |pointer| -> Vec<Color> { pictures(profile, None, pointer, &[], false).into_iter().map(|row| row.0).collect() };
            assert_eq!(colours(None), [GREEN; 3], "{profile:?}");
            assert_eq!(colours(Some(1)), [GREEN, half, half], "{profile:?}");
            assert_eq!(colours(Some(2)), [half, GREEN, half], "{profile:?}");
        }
    }

    #[test]
    fn a_wait_row_fills_a_special_picture_and_point_defence_looks_full_and_lit() {
        for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            let rows = pictures(profile, None, None, &[(1, SECOND, 4 * SECOND)], true);
            assert_eq!([rows[0].1, rows[1].1, rows[2].1], [None, Some(0.75), None], "{profile:?}");
            assert_ne!(rows[2].0, GREEN, "{profile:?}: switched on, in the flash's bright phase");
        }
    }

    /// The tint system on a feed: the wait of another player's ship shows while the player sees the ship, and not once
    /// it is hidden.
    #[test]
    fn a_seen_ships_reload_shows_whoever_owns_it_and_a_hidden_ones_does_not() {
        use sta_sim::combat::weapons::WeaponWait;
        use sta_sim::{PlayerId, WorldSource};
        for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            let db = std::sync::Arc::new(cruiser_content(profile, "weapon1 = fx_beam\nweapon1IconPos = 40 60\n"));
            let mut source = sta_sim::fake::ScriptedSource::from_json5(
                "{ units: [{ id: 1, def: 'fx_cruiser', owner: 2, hull: 100, rails: [{ at: 0, pos: { x: 0, y: 0, z: 0 } }] }] }",
                &db,
            )
            .unwrap();
            let shown = |visible: Vec<EntityId>| {
                let mut view = (*source.step(&[]).view).clone();
                view.visibility = vec![(PlayerId(1), visible)];
                let unit = view.units[0].clone();
                let mut app = App::new();
                app.insert_resource(HudFeed {
                    view: std::sync::Arc::new(view),
                    player: PlayerId(1),
                    selected: vec![EntityId(1)],
                    content: Some(db.clone()),
                    weapon_waits: vec![WeaponWait { unit: EntityId(1), mount: 0, left: SECOND, whole: 4 * SECOND }],
                    ..default()
                })
                .add_systems(Update, update_tint);
                let world = app.world_mut();
                let (root, backdrop) = (world.spawn_empty().id(), world.spawn_empty().id());
                spawn(&mut world.commands(), root, (R::new(0.0, 0.0, 200.0, 100.0), R::new(0.0, 0.0, 34.0, 34.0)), backdrop, &unit, &db);
                world.flush();
                app.update();
                let world = app.world_mut();
                let (image, fill) = world.query::<(&GuiImage, &PictureFill)>().single(world).unwrap();
                (image.color, fill.0.map(|fill| (fill.part, fill.share)))
            };
            let mut shown = shown;
            assert_eq!(shown(vec![EntityId(1)]), (GREEN, Some((FillPart::Left, 0.75))), "{profile:?}");
            assert_eq!(shown(Vec::new()), (GREEN, None), "{profile:?}");
        }
    }

    fn sheet(text: &str) -> StockLayout {
        StockLayout::new(&sta_content::GuiCfg::parse("t.cfg", text).0.layout_auto(), Vec2::new(1600.0, 1200.0))
    }

    #[test]
    fn weapon_keys_fall_back_to_system_keys_then_to_vanilla() {
        let f = Fixed::from_f64;
        let vanilla = Color::srgb(0.0, 1.0, 0.0);
        let sheet_full = sheet("weaponIconColor=0.1 0.2 0.3\nweaponIconLowColor=0.4 0.4 0.4\nsystemIconHealthyColor=0.9 0.9 0.9\nsystemIconCriticalColor=0.7 0.1 0.1\nsystemIconLowColor=0.8 0.8 0.0\n");
        // The weapon key itself wins over the system key.
        assert_eq!(ready_tint(Some(&sheet_full), Fixed::ONE, true), Color::srgb(0.1, 0.2, 0.3));
        assert_eq!(ready_tint(Some(&sheet_full), f(0.4), true), Color::srgb(0.4, 0.4, 0.4));
        // No weapon key for the state: the matching systemIcon key.
        assert_eq!(ready_tint(Some(&sheet_full), f(0.1), true), Color::srgb(0.7, 0.1, 0.1));
        let system_only = sheet("systemIconHealthyColor=0.9 0.9 0.9\nsystemIconLowColor=0.8 0.8 0.0\n");
        assert_eq!(ready_tint(Some(&system_only), Fixed::ONE, true), Color::srgb(0.9, 0.9, 0.9));
        assert_eq!(ready_tint(Some(&system_only), f(0.4), true), Color::srgb(0.8, 0.8, 0.0));
        // No key for a state: the healthy tier's colour, as before.
        assert_eq!(ready_tint(Some(&system_only), Fixed::ZERO, true), Color::srgb(0.9, 0.9, 0.9));
        // No key anywhere: vanilla.
        assert_eq!(ready_tint(Some(&sheet("")), Fixed::ONE, true), vanilla);
        assert_eq!(ready_tint(None, f(0.1), false), vanilla);
    }

    #[test]
    fn button_slot_minus_one_takes_the_system_colour_in_roots() {
        let sheet = sheet("weaponIconColor=0.1 0.2 0.3\nsystemIconHealthyColor=0.9 0.8 0.7\n");
        let ready = ready_tint(Some(&sheet), Fixed::ONE, true);
        let fake = sta_content::fake::db();
        let mut weapon = fake.weapons().next().unwrap().clone();
        weapon.status_match.button_slot = 1;
        assert_eq!(own_ready_tint(Profile::Fo4, Some(&sheet), &weapon, ready), ready);
        weapon.status_match.button_slot = -1;
        assert_eq!(own_ready_tint(Profile::Fo4, Some(&sheet), &weapon, ready), Color::srgb(0.9, 0.8, 0.7));
        assert_eq!(own_ready_tint(Profile::Fo4, None, &weapon, ready), GREEN);
        assert_eq!(own_ready_tint(Profile::FleetOps4, Some(&sheet), &weapon, ready), ready);
    }

    /// The fake content under `profile`, its cruiser carrying `odf` as its resolved definition.
    fn cruiser_content(profile: sta_content::Profile, odf: &str) -> ContentDb {
        let fake = sta_content::fake::db();
        let mut builder = ContentDb::builder().profile(profile).features(fake.features().clone());
        for weapon in fake.weapons() {
            builder = builder.weapon(weapon.clone());
        }
        for unit in fake.units() {
            let mut unit = unit.clone();
            if unit.odf == "fx_cruiser" {
                unit.raw = std::sync::Arc::new(sta_odf::resolve("fx_cruiser", &mut |_| Some(odf.to_owned())).unwrap());
            }
            builder = builder.unit(unit);
        }
        builder.build().unwrap()
    }

    fn spawned_icons(db: &ContentDb) -> Vec<Tooltip> {
        use sta_sim::WorldSource;
        let mut source = sta_sim::fake::ScriptedSource::from_json5(
            "{ units: [{ id: 1, def: 'fx_cruiser', owner: 1, hull: 100, rails: [{ at: 0, pos: { x: 0, y: 0, z: 0 } }] }] }",
            db,
        )
        .unwrap();
        let view = source.step(&[]).view;
        let mut world = World::new();
        let root = world.spawn_empty().id();
        let backdrop = world.spawn_empty().id();
        let rect = R::new(0.0, 0.0, 200.0, 100.0);
        spawn(&mut world.commands(), root, (rect, R::new(0.0, 0.0, 34.0, 34.0)), backdrop, &view.units[0], db);
        world.flush();
        world.query_filtered::<&Tooltip, With<WeaponIcon>>().iter(&world).cloned().collect()
    }

    #[test]
    fn icon_positions_are_read_by_the_fleet_operations_profiles_only() {
        use sta_content::Profile;
        let odf = "weapon1 = fx_beam\nweapon1IconPos = 40 60\n";
        for profile in Profile::ALL {
            let fo = matches!(profile, Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4);
            assert_eq!(spawned_icons(&cruiser_content(profile, odf)).len(), usize::from(fo), "{profile:?}");
        }
    }

    /// The one weapon picture of a cruiser under `profile` whose beam weapon is the definition `odf`.
    fn beam_icon_tooltip(profile: sta_content::Profile, odf: &str) -> Tooltip {
        let db = cruiser_content(profile, "weapon1 = fx_beam\nweapon1IconPos = 40 60\n");
        let mut weapons = ContentDb::builder().profile(db.profile()).features(db.features().clone());
        for weapon in db.weapons() {
            let mut weapon = weapon.clone();
            if weapon.odf == "fx_beam" {
                weapon.raw = std::sync::Arc::new(sta_odf::resolve("fx_beam", &mut |_| Some(odf.to_owned())).unwrap());
            }
            weapons = weapons.weapon(weapon);
        }
        for unit in db.units() {
            weapons = weapons.unit(unit.clone());
        }
        let tips = spawned_icons(&weapons.build().unwrap());
        assert_eq!(tips.len(), 1);
        tips[0].clone()
    }

    #[test]
    fn a_weapon_picture_shows_its_name_with_the_description_after_the_long_delay() {
        let delays = TipDelays { short: 0.5, verbose: 3.0 };
        let look = |key: &str| if key == "GUI_CP_TOOLTIP_SEPARATE" { "!".to_owned() } else { key.to_owned() };
        for profile in [sta_content::Profile::Fo3, sta_content::Profile::FleetOps4, sta_content::Profile::Fo4] {
            let tip = beam_icon_tooltip(profile, "tooltip = \"Lance\"\nverboseTooltip = \"A long beam\"\n");
            assert_eq!(tip.stock_text_at(0.6, &delays, &look), None, "{profile:?}");
            assert_eq!(tip.stock_text_at(3.1, &delays, &look).as_deref(), Some("Lance!\nA long beam"), "{profile:?}");
        }
    }

    #[test]
    fn a_weapon_icon_reads_only_the_weapon_classes_verbose_key() {
        let tip = beam_icon_tooltip(sta_content::Profile::Fo3, "tooltip = \"Lance\"\nverbose = \"Command text\"\n");
        assert_eq!(tip.verbose, None, "`verbose` belongs to command definitions; a weapon has no verbose text without `verboseTooltip`");
    }

    #[test]
    fn sparse_positions_keep_odf_slot_and_both_percentage_axes() {
        let raw = sta_odf::resolve("ship", &mut |_| Some(
            "weapon1 = missing\nweapon2 = beam\nweapon2IconPos = 61 50\nweapon3 = burst\nweapon3IconPos = -5, 125\n".to_owned()
        )).unwrap();
        assert_eq!(icon_position(&raw, 1), None);
        assert_eq!(icon_position(&raw, 2), Some(Vec2::new(61.0, 50.0)));
        assert_eq!(icon_position(&raw, 3), Some(Vec2::new(-5.0, 125.0)));
        assert_eq!(
            icon_rect(
                R::new(10.0, 20.0, 200.0, 100.0),
                R::new(0.0, 0.0, 34.0, 34.0),
                Vec2::new(61.0, 50.0)
            ),
            R::new(115.0, 53.0, 34.0, 34.0)
        );
    }
}
