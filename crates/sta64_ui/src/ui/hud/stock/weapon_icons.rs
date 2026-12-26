//! Fleet Operations weapon pictures over the single-selection systems backdrop.

use bevy::prelude::*;
use bevy::ui::RelativeCursorPosition;
use sta_content::{Availability, ContentDb, TechTree, WeaponDef};
use sta_sim::{ContentKey, EntityId, Fixed, UnitView};

use super::super::{HudFeed, model::{HudTechState, tech_state}};
use super::{StockLayout, node};
use crate::ui::notices::Tooltip;
use crate::render::gui_sprites::GuiImage;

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
}

#[cfg(test)]
impl WeaponIcon {
    pub(super) fn for_tests(backdrop: Entity, unit: EntityId, weapon: ContentKey) -> Self {
        Self { slot: 1, backdrop, unit, weapon, mount: 0 }
    }
}

// The negative and tech-locked colours are the native icon's own colour constants, and the depleted underlay
// is a literal colour of its own (read from the executable, static). The ready colour is `ready_tint`
// (the sheet's `weaponIcon*Color` keys, else the vanilla green `infobar::healthy_colour`).
const NEGATIVE: Color = Color::srgb(1.0, 1.0, 0.0);
const TECH_LOCKED: Color = Color::srgb(0.5, 0.5, 0.5);

fn weapon_tint(locked: bool, energy: Fixed, cost: Fixed, ready: Color) -> Color {
    if locked {
        TECH_LOCKED
    } else if cost <= Fixed::ZERO || energy >= cost {
        ready
    } else if energy < Fixed::ZERO {
        NEGATIVE
    } else {
        // STA64 tints one image. Blend the native foreground and underlay
        // in proportion to the charge until there is energy for a full shot.
        let charge = energy.to_f32() / cost.to_f32();
        Color::srgb(0.25 * (1.0 - charge), 0.2 + 0.8 * charge, 0.0)
    }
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
        let tip = weapon.raw.str("tooltip").unwrap_or(&weapon.odf);
        let mut tooltip = Tooltip::new(crate::shared::i18n::tooltip_key(tip)).stock_class_details();
        // The weapon class reads `verboseTooltip` only; `verbose` is a command definition's key.
        if let Some(verbose) = weapon.raw.str("verboseTooltip") {
            tooltip = tooltip.verbose(crate::shared::i18n::tooltip_key(verbose));
        }
        commands.spawn((
            node(icon_rect(display, size, position)),
            image,
            tooltip,
            WeaponIcon {
                slot,
                backdrop,
                unit: unit.id,
                weapon: weapon.key,
                mount: index,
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
    mut icons: Query<(&WeaponIcon, &mut GuiImage)>,
) {
    // Only the single-selection card owns these sprites.
    let Some(unit) = icons
        .iter()
        .next()
        .and_then(|(icon, _)| feed.view.unit(icon.unit))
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
    let ready = ready_tint(state.as_deref().and_then(|st| st.layout.as_ref()), health, on);
    for (icon, mut image) in &mut icons {
        let Some(weapon) = db.weapon(icon.weapon) else {
            continue;
        };
        let locked = (weapon.base.special == Some(true) || weapon.resupply_filter.is_some())
            && tech.as_ref().is_some_and(|(tree, owned)| tech_locked(tree, owned, weapon));
        let color = weapon_tint(locked, energy, weapon.energy_cost, ready);
        if image.color != color {
            image.color = color;
        }
    }
}

/// The GUI painter removes `ImageNode` when the mounted backdrop SPR or its
/// texture cannot be resolved. An unresolved icon also loses its hover target.
pub(in crate::ui::hud) fn update_visibility(
    pictures: Query<(), With<ImageNode>>,
    mut icons: Query<(Entity, &WeaponIcon, &mut Visibility)>,
) {
    for (entity, icon, mut visibility) in &mut icons {
        let next = if pictures.contains(icon.backdrop) && pictures.contains(entity) {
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
    use crate::ui::hud::layout::R;

    #[test]
    fn weapon_tints_follow_native_palette_with_live_charge() {
        let f = Fixed::from_int;
        assert_eq!(super::super::infobar::healthy_colour(), Color::srgb(0.0, 1.0, 0.0));
        let blue = Color::srgb(0.0, 0.25, 1.0);
        assert_eq!(weapon_tint(false, f(10), f(10), blue), blue);
        assert_eq!(weapon_tint(false, f(0), f(0), Color::srgb(0.0, 1.0, 0.0)), Color::srgb(0.0, 1.0, 0.0));
        assert_eq!(weapon_tint(false, f(10), f(10), Color::srgb(0.0, 1.0, 0.0)), Color::srgb(0.0, 1.0, 0.0));
        assert_eq!(weapon_tint(false, f(0), f(10), Color::srgb(0.0, 1.0, 0.0)), Color::srgb(0.25, 0.2, 0.0));
        assert_eq!(
            weapon_tint(false, f(5), f(10), Color::srgb(0.0, 1.0, 0.0)),
            Color::srgb(0.125, 0.6, 0.0)
        );
        assert_eq!(weapon_tint(false, f(-1), f(10), Color::srgb(0.0, 1.0, 0.0)), Color::srgb(1.0, 1.0, 0.0));
        assert_eq!(weapon_tint(true, f(10), f(10), Color::srgb(0.0, 1.0, 0.0)), Color::srgb(0.5, 0.5, 0.5));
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

    #[test]
    fn a_weapon_icon_reads_only_the_weapon_classes_verbose_key() {
        let db = cruiser_content(sta_content::Profile::Fo3, "weapon1 = fx_beam\nweapon1IconPos = 40 60\n");
        let mut weapons = ContentDb::builder().profile(db.profile()).features(db.features().clone());
        for weapon in db.weapons() {
            let mut weapon = weapon.clone();
            if weapon.odf == "fx_beam" {
                weapon.raw = std::sync::Arc::new(sta_odf::resolve("fx_beam", &mut |_| Some("tooltip = \"Lance\"\nverbose = \"Command text\"\n".to_owned())).unwrap());
            }
            weapons = weapons.weapon(weapon);
        }
        for unit in db.units() {
            weapons = weapons.unit(unit.clone());
        }
        let tips = spawned_icons(&weapons.build().unwrap());
        assert_eq!(tips.len(), 1);
        assert_eq!(tips[0].verbose, None, "`verbose` belongs to command definitions; a weapon has no verbose text without `verboseTooltip`");
    }

    #[test]
    fn a_positioned_weapon_keeps_its_localised_name_when_its_inherited_description_appears() {
        use crate::ui::notices::TipDelays;

        let db = cruiser_content(sta_content::Profile::Fo4, "weapon1 = fx_beam\nweapon1IconPos = 40 60\n");
        let mut builder = ContentDb::builder().profile(db.profile()).features(db.features().clone());
        for weapon in db.weapons() {
            let mut weapon = weapon.clone();
            if weapon.odf == "fx_beam" {
                let raw = sta_odf::resolve("child", &mut |name| match name {
                    "child.odf" => Some("#include \"parent.odf\"\ntooltip = WEAPON_NAME\n".to_owned()),
                    "parent.odf" => Some("verboseTooltip = WEAPON_DETAILS\n".to_owned()),
                    _ => None,
                }).unwrap();
                weapon.raw = std::sync::Arc::new(raw);
            }
            builder = builder.weapon(weapon);
        }
        for unit in db.units() {
            builder = builder.unit(unit.clone());
        }
        let tips = spawned_icons(&builder.build().unwrap());
        let [tip] = tips.as_slice() else { panic!("expected the mounted weapon's tooltip") };
        let delays = TipDelays { short: 0.5, verbose: 2.0 };
        let look = |key: &str| match key {
            "WEAPON_NAME" => "Test lance",
            "WEAPON_DETAILS" => "A focused beam",
            "GUI_CP_TOOLTIP_SEPARATE" => "!",
            other => other,
        }.to_owned();
        assert_eq!(tip.stock_text_at(0.1, &delays, &look), None);
        assert_eq!(tip.stock_text_at(0.7, &delays, &look).as_deref(), Some("Test lance"));
        assert_eq!(tip.stock_text_at(2.1, &delays, &look).as_deref(), Some("Test lance!\nA focused beam"));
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
