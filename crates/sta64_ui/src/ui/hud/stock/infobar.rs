//! The stock top InfoBar follows the actor under the pointer independently of selection.

use std::collections::BTreeMap;

use bevy::{picking::Pickable, prelude::*};
use sta_content::{OdfIndex, Profile, Races, UnitDef};
use sta_sim::{Fixed, UnitView, view::UnitFlags};
use sta_sim::world::EntityKind;
use sta_vfs::Vfs;

use super::{StockState, commands::resolve_odf, layout::StockLayout};
use crate::shared::selection::HoveredUnit;
use crate::render::gui_sprites::GuiImage;
use crate::ui::hud::model::HudFeed;
use crate::render::sprite_font::{SpriteText, SpriteTextStyle, sprite_text_styled};
use crate::ui::theme::Theme;

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::ui::hud) enum InfoBarField {
    Name,
    Hull,
    Shields,
    Crew,
    Energy,
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::ui::hud) struct InfoBarIcon(pub InfoBarField);

impl InfoBarField {
    fn key(self) -> &'static str {
        match self {
            Self::Name => "shipName",
            Self::Hull => "hull",
            Self::Shields => "shields",
            Self::Crew => "crew_amt",
            Self::Energy => "energy_amt",
        }
    }

    fn all() -> [Self; 5] {
        [
            Self::Name,
            Self::Hull,
            Self::Shields,
            Self::Crew,
            Self::Energy,
        ]
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct InfoStyle {
    races: Races,
    thresholds: BTreeMap<String, (f32, f32)>,
    healthy: Option<Color>,
    /// The sheet's `systemIcon*Color` keys colour the race-threshold tiers (Roots); else they follow
    /// the A2FOExtensions tiers of [`percent_colour`].
    race_tiers: bool,
}

/// The status tier of a percentage readout by the owner race's crew thresholds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Tier {
    /// No value, or a negative one: the grey of the native readouts.
    None,
    Healthy,
    Low,
    Critical,
}

/// Whether the profile colours the readout tiers with the sheet's `systemIconHealthyColor`,
/// `systemIconLowColor` and `systemIconCriticalColor` on the race's thresholds: the Roots engine does
/// (read from the executable, static); the other games have no reader of these keys, where STA64 keeps
/// them as the A2FOExtensions surface.
pub(super) fn race_tiers(profile: Profile) -> bool {
    profile == Profile::Fo4
}

/// The healthy colour of the crew, energy and system icons where no HUD sheet states one: the last
/// resort after the mod's sheet and the base game's sheet of the same name (`ui::hud::gui_sheet::gui_layout`).
/// Green: the vanilla default, used only when no sheet in any layer states `systemIconHealthyColor`
/// (stated by a maintainer, matching vanilla data, where no stock sheet sets the key). A game that sets
/// the key, such as Roots per faction, supplies it through the sheet lookup.
pub(in crate::ui::hud) fn healthy_colour() -> Color {
    Color::srgb(0.0, 1.0, 0.0)
}

impl InfoStyle {
    pub(crate) fn load(vfs: &Vfs) -> Self {
        let (index, _) = OdfIndex::build(vfs);
        let (races, _) = Races::load(vfs, &index);
        let profile = Profile::detect(vfs);
        let mut thresholds = BTreeMap::new();
        for race in races.iter() {
            let odf = resolve_odf(vfs, &index, profile, &format!("{}.odf", race.stem));
            let (yellow, red) = odf.map_or((0.5, 0.25), |odf| {
                (
                    odf.get_f32("crewYellowStatus")
                        .filter(|v| v.is_finite())
                        .unwrap_or(0.5),
                    odf.get_f32("crewRedStatus")
                        .filter(|v| v.is_finite())
                        .unwrap_or(0.25),
                )
            });
            thresholds.insert(race.stem.clone(), (yellow, red));
        }
        Self { races, thresholds, healthy: Some(healthy_colour()), race_tiers: race_tiers(profile) }
    }

    pub(super) fn race_tiers(&self) -> bool {
        self.race_tiers
    }

    pub(super) fn healthy(&self) -> Color {
        self.healthy.unwrap_or_else(healthy_colour)
    }

    /// The tier of `ratio` for a unit of `race` (its `race` value, which finds the race named so exactly,
    /// not a race file's stem): none (grey) without a value or below zero, healthy
    /// above the race's `crewYellowStatus` or without a known race, low above its `crewRedStatus`,
    /// else critical, zero included.
    pub(super) fn tier(&self, race: &str, ratio: Option<f32>) -> Tier {
        let Some(ratio) = ratio.filter(|ratio| ratio.is_nan() || *ratio >= 0.0) else {
            return Tier::None;
        };
        let Some(race) = self.races.of_unit_race(race) else {
            return Tier::Healthy;
        };
        let (yellow, red) = self
            .thresholds
            .get(&race.stem)
            .copied()
            .unwrap_or((0.5, 0.25));
        if ratio > yellow {
            Tier::Healthy
        } else if ratio > red {
            Tier::Low
        } else {
            Tier::Critical
        }
    }

    pub(super) fn color(&self, race: &str, ratio: Option<f32>) -> Color {
        match self.tier(race, ratio) {
            Tier::None => Color::srgb(0.2, 0.2, 0.2),
            Tier::Healthy => self.healthy(),
            Tier::Low => Color::srgb(1.0, 1.0, 0.0),
            Tier::Critical => Color::srgb(1.0, 0.0, 0.0),
        }
    }
}

fn node(r: super::super::layout::R) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: Val::Px(r.x),
        top: Val::Px(r.y),
        width: Val::Px(r.w),
        height: Val::Px(r.h),
        ..default()
    }
}

pub(super) fn spawn(
    commands: &mut Commands,
    root: Entity,
    layout: &StockLayout,
    theme: &Theme,
    variant: usize,
) {
    for field in InfoBarField::all() {
        if let Some(rect) = layout.info_bar_at(variant, field.key()) {
            let wrapper = commands
                .spawn((
                    Node {
                        justify_content: if field == InfoBarField::Name {
                            JustifyContent::FlexEnd
                        } else {
                            JustifyContent::FlexStart
                        },
                        align_items: AlignItems::Center,
                        // A map's or a script's name must not leave its authored rect sideways (not
                        // vertically: the glyph line may be taller than the rect). A longer name
                        // shows its end, as the right-justified name always did.
                        overflow: if field == InfoBarField::Name { Overflow::clip_x() } else { Overflow::visible() },
                        ..node(rect)
                    },
                    Pickable::IGNORE,
                    ChildOf(root),
                ))
                .id();
            commands.spawn((
                field,
                sprite_text_styled("", theme.small_size.max(18.0), theme.text, SpriteTextStyle::default().stock_fallback()),
                Visibility::Hidden,
                ChildOf(wrapper),
            ));
        }
        if field == InfoBarField::Name {
            continue;
        }
        if let Some(rect) = icon_at(layout, variant, field) {
            commands.spawn((
                InfoBarIcon(field),
                node(rect),
                GuiImage::new(field.key()).with_color(Color::WHITE),
                Visibility::Hidden,
                Pickable::IGNORE,
                ChildOf(root),
            ));
        }
    }
}

fn icon_at(layout: &StockLayout, variant: usize, field: InfoBarField) -> Option<super::super::layout::R> {
    (field != InfoBarField::Name)
        .then(|| layout.info_bar_at(variant, &format!("icon_{}", field.key())))
        .flatten()
}

pub(super) fn solid(layout: &StockLayout, variant: usize) -> impl Iterator<Item = super::super::layout::R> + '_ {
    InfoBarField::all().into_iter().flat_map(move |field| {
        [layout.info_bar_at(variant, field.key()), icon_at(layout, variant, field)].into_iter().flatten()
    })
}

const SCALE: i128 = Fixed::ONE.to_bits() as i128;

fn percent(now: i128, max: i128) -> Option<i128> {
    (max > 0).then(|| (now * 200 + max).div_euclid(max * 2))
}

fn count(now: Fixed) -> i128 {
    let bits = i128::from(now.to_bits());
    if bits > 0 {
        (bits / SCALE).max(1)
    } else {
        bits / SCALE
    }
}

fn ratio(now: i128, max: i128) -> Option<f32> {
    (max > 0).then(|| (now as f64 / max as f64) as f32)
}

fn shield_bits(unit: &UnitView) -> (i128, i128) {
    unit.shields.iter().fold((0, 0), |(n, m), pair| {
        (
            n + i128::from(pair[0].to_bits()),
            m + i128::from(pair[1].to_bits()),
        )
    })
}

/// The sign after a hull, shields or special-energy percentage: the Armada II family appends a percent sign
/// (read from the executable and the Fleet Operations hooks, static); Armada I's info bar is not read, so it
/// keeps the bare number (INTERIM, not measured).
fn percent_sign(profile: Option<Profile>) -> &'static str {
    if profile == Some(Profile::Sta1Classic) { "" } else { "%" }
}

fn value(unit: &UnitView, field: InfoBarField, sign: &str) -> Option<(String, Option<f32>)> {
    let pair = match field {
        InfoBarField::Hull => {
            let (now, max) = (
                i128::from(unit.hull[0].to_bits()),
                i128::from(unit.hull[1].to_bits()),
            );
            return percent(now, max).map(|p| (format!("{p}{sign}"), ratio(now, max)));
        }
        InfoBarField::Shields => {
            let (now, max) = shield_bits(unit);
            return percent(now, max).map(|p| (format!("{p}{sign}"), ratio(now, max)));
        }
        InfoBarField::Crew => unit.crew?,
        InfoBarField::Energy => {
            let [now, max] = unit.energy?;
            let (now, max) = (i128::from(now.to_bits()), i128::from(max.to_bits()));
            return percent(now, max).map(|p| (format!("{p}{sign}"), ratio(now, max)));
        }
        InfoBarField::Name => return None,
    };
    let (now, max) = (i128::from(pair[0].to_bits()), i128::from(pair[1].to_bits()));
    let status = if field == InfoBarField::Crew && max == 0 {
        Some(1.0)
    } else {
        ratio(now, max).map(|ratio| {
            if field == InfoBarField::Crew {
                ratio.min(1.0)
            } else {
                ratio
            }
        })
    };
    Some((count(pair[0]).to_string(), status))
}

/// The special-energy text's display mode: the class's `specialEnergyDisplayMode`, read only by the
/// Fleet Operations hooks, so by the three FO profiles; every other profile, and an absent key, keeps
/// the stock percentage, mode 0 (read from the executable and the hooks, static).
fn special_energy_display_mode(profile: Profile, def: &UnitDef) -> i64 {
    if profile.has_fo_hook() {
        def.raw.i64("specialEnergyDisplayMode").unwrap_or(0)
    } else {
        0
    }
}

/// String-table key of the mode-2 text for full special energy; the hooks look it up in the install's
/// localized strings (lookup name; read from the hooks, static).
const SPECIAL_ENERGY_READY_KEY: &str = "GUI_SD_SPE_READY";
/// String-table key of the mode-2 text for no special energy (lookup name; read from the hooks, static).
const SPECIAL_ENERGY_EMPTY_KEY: &str = "GUI_SD_SPE_EMPTY";

/// What the special-energy text of the info bar is made from.
#[derive(Clone, Copy, Debug)]
struct SpecialEnergy {
    /// The unit's current and maximum special energy.
    now: Fixed,
    max: Fixed,
    /// The class's `maxSpecialEnergy`, which mode 2 compares as a whole number.
    class_max: Fixed,
    /// The class's `specialEnergyRate`, per second.
    rate: Fixed,
}

/// Round half to even, as the hooks' rounding does (read from the hooks, static; the tie case is not
/// measured in-game).
fn round_half_even(value: Fixed) -> i64 {
    let bits = value.to_bits();
    let one = Fixed::ONE.to_bits();
    let floor = bits.div_euclid(one);
    match (bits.rem_euclid(one) * 2).cmp(&one) {
        std::cmp::Ordering::Less => floor,
        std::cmp::Ordering::Greater => floor + 1,
        std::cmp::Ordering::Equal => floor + floor.rem_euclid(2),
    }
}

/// The seconds text of a class without a rate, below and above its maximum: the hooks' runtime writes the quotient
/// so (read from the hooks, static).
const NO_RATE_TEXT: [&str; 2] = ["INFs", "-INFs"];

/// Seconds with one decimal and an `s` suffix, halves rounded away from zero (the hooks' format,
/// read from the hooks, static).
fn tenths_of_seconds(seconds: f64) -> String {
    let tenths = (seconds * 10.0).round() as i64;
    let sign = if tenths < 0 { "-" } else { "" };
    format!("{sign}{}.{}s", tenths.unsigned_abs() / 10, tenths.unsigned_abs() % 10)
}

/// The special-energy text of the info bar for a display mode (the Fleet Operations hooks' rule, read
/// from the hooks, static): mode 1 is "now / max", each rounded half to even; mode 2 is the localized
/// ready text when the energy equals the class maximum as a whole number, the empty text at zero, and
/// otherwise the seconds until full at the class's rate; any other mode is the stock percentage. A key the
/// install has no string for shows as it is written, and a class without a rate shows the runtime's text
/// for the division by zero in place of the seconds.
fn special_energy_text(mode: i64, energy: SpecialEnergy, local: &dyn Fn(&str) -> String, sign: &str) -> Option<String> {
    let SpecialEnergy { now, max, class_max, rate } = energy;
    let stock = || percent(i128::from(now.to_bits()), i128::from(max.to_bits())).map(|p| format!("{p}{sign}"));
    match mode {
        1 => Some(format!("{} / {}", round_half_even(now), round_half_even(max))),
        2 => {
            // The class maximum is held as a whole number (truncated).
            let full = class_max.to_bits() / Fixed::ONE.to_bits() * Fixed::ONE.to_bits();
            Some(if now.to_bits() == full {
                local(SPECIAL_ENERGY_READY_KEY)
            } else if now == Fixed::ZERO {
                local(SPECIAL_ENERGY_EMPTY_KEY)
            } else if rate == Fixed::ZERO {
                NO_RATE_TEXT[usize::from(now.to_bits() > full)].into()
            } else {
                tenths_of_seconds((full - now.to_bits()) as f64 / rate.to_bits() as f64)
            })
        }
        _ => stock(),
    }
}

/// The info bar's special-energy text for a unit under the active profile's display mode.
fn energy_text(profile: Profile, unit: &UnitView, def: &UnitDef) -> Option<String> {
    let [now, max] = unit.energy?;
    percent(i128::from(now.to_bits()), i128::from(max.to_bits()))?;
    let energy = SpecialEnergy { now, max, class_max: def.special_energy_max, rate: def.special_energy_rate };
    special_energy_text(special_energy_display_mode(profile, def), energy, &|key: &str| crate::shared::i18n::tr(key), percent_sign(Some(profile)))
}

// A2FOCraftIdentity's existing palette applies to percentage-based hull,
// shields and crew; special energy has its own optional fixed colour.
fn value_color(
    layout: Option<&StockLayout>,
    field: InfoBarField,
    style: &InfoStyle,
    race: &str,
    status: Option<f32>,
) -> Color {
    let fixed = (field == InfoBarField::Energy).then_some("specialEnergyIconColor");
    percent_colour(layout, Some(&format!("{}_color", field.key())), fixed, style, race, status)
}

/// The colour of a percentage value and its icon (hull, shields, crew, special energy, officers):
/// the field's own key, else a fixed-colour key (`specialEnergyIconColor`, `officerIconColor`), else
/// for a percentage the `systemIcon*Color` of its tier, else the faction's palette (`InfoStyle`).
/// The tiers: in Roots the race's thresholds of [`InfoStyle::tier`], with zero critical (read from the
/// executable, static) unless the sheet states the A2FOExtensions `systemIconDestroyedColor`;
/// elsewhere the A2FOExtensions tiers (destroyed at zero, healthy above 50%, low above 25%, critical
/// below), which no original engine reads.
pub(super) fn percent_colour(
    layout: Option<&StockLayout>,
    explicit: Option<&str>,
    fixed: Option<&str>,
    style: &InfoStyle,
    race: &str,
    status: Option<f32>,
) -> Color {
    if let Some(layout) = layout {
        if let Some(color) = explicit.and_then(|key| layout.colour(key)) {
            return color;
        }
        let key = if fixed.is_some() {
            fixed
        } else if style.race_tiers {
            match style.tier(race, status) {
                Tier::None => None,
                Tier::Healthy => Some("systemIconHealthyColor"),
                Tier::Low => Some("systemIconLowColor"),
                // The A2FOExtensions destroyed tier only where a sheet asks for it (no Roots sheet does).
                Tier::Critical if status == Some(0.0) && layout.colour("systemIconDestroyedColor").is_some() => {
                    Some("systemIconDestroyedColor")
                }
                Tier::Critical => Some("systemIconCriticalColor"),
            }
        } else {
            status.filter(|ratio| ratio.is_finite()).map(|ratio| {
                if ratio <= 0.0 {
                    "systemIconDestroyedColor"
                } else if ratio > 0.5 {
                    "systemIconHealthyColor"
                } else if ratio > 0.25 {
                    "systemIconLowColor"
                } else {
                    "systemIconCriticalColor"
                }
            })
        };
        if let Some(color) = key.and_then(|key| layout.colour(key)) {
            return color;
        }
    }
    style.color(race, status)
}

#[allow(clippy::type_complexity)]
pub(in crate::ui::hud) fn update(
    feed: Res<HudFeed>,
    hover: Res<HoveredUnit>,
    state: Res<StockState>,
    theme: Res<Theme>,
    mut texts: Query<(&InfoBarField, &mut SpriteText, &mut Visibility), Without<InfoBarIcon>>,
    mut icons: Query<(&InfoBarIcon, &mut GuiImage, &mut Visibility), Without<InfoBarField>>,
) {
    let layout = state.layout.as_ref();
    let native = layout.is_some_and(StockLayout::has_a2_info);
    let hovered = hover.0.and_then(|id| feed.view.unit(id)).filter(|unit| {
        unit.flags.contains(UnitFlags::SELECTABLE)
            && !unit.flags.contains(UnitFlags::DYING)
            && (!native || feed.def(unit).is_some_and(|def| {
                matches!(EntityKind::of_def(def), EntityKind::Craft | EntityKind::Station)
            }))
            && feed
                .view
                .visible_to(feed.player)
                .iter()
                .any(|visible| visible.id == unit.id)
    });
    // Only what is under the pointer: the selection has the info panel.
    let unit = hovered;
    for (field, mut text, mut visibility) in &mut texts {
        let shown = unit.and_then(|unit| {
            if *field == InfoBarField::Name {
                return Some((feed.unit_label(unit), None));
            }
            let sign = percent_sign(feed.content.as_deref().map(sta_content::ContentDb::profile));
            let shown = value(unit, *field, sign);
            match (field, shown, feed.content.as_deref().zip(feed.def(unit))) {
                (InfoBarField::Energy, Some((_, status)), Some((db, def))) => {
                    energy_text(db.profile(), unit, def).map(|text| (text, status))
                }
                (_, shown, _) => shown,
            }
        });
        let (label, status) = shown.unwrap_or_default();
        let color = if *field == InfoBarField::Name {
            // Every engine draws the strip in `infoTextColor` (the strip takes it when it is made);
            // `shipNameColor` is not read for it in any game (read from the executable and the
            // hooks, static).
            layout
                .and_then(|layout| layout.colour("infoTextColor"))
                .unwrap_or(theme.text)
        } else {
            let race = unit
                .and_then(|unit| feed.content.as_deref().and_then(|db| db.unit(unit.def)))
                .map_or("", |def| def.race.as_str());
            value_color(layout, *field, &state.info_style, race, status)
        };
        if text.text != label {
            text.text = label.clone();
        }
        if text.color != color {
            text.color = color;
        }
        let next = if label.is_empty() {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
        if *visibility != next {
            *visibility = next;
        }
    }
    for (icon, mut image, mut visibility) in &mut icons {
        let shown = unit.and_then(|unit| value(unit, icon.0, ""));
        let color = if let Some((_, status)) = shown.as_ref() {
            let race = unit
                .and_then(|unit| feed.content.as_deref().and_then(|db| db.unit(unit.def)))
                .map_or("", |def| def.race.as_str());
            value_color(layout, icon.0, &state.info_style, race, *status)
        } else {
            Color::WHITE
        };
        if image.color != color {
            image.color = color;
        }
        let next = if shown.is_some() {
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

    #[test]
    fn the_healthy_colour_fallback_is_green_for_every_profile() {
        let green = Color::srgb(0.0, 1.0, 0.0);
        assert_eq!(InfoStyle::default().color("any", Some(1.0)), green);
        assert_eq!(healthy_colour(), green);
        let custom = Color::srgb(0.0, 0.25, 1.0);
        let style = InfoStyle { healthy: Some(custom), ..Default::default() };
        assert_eq!(style.color("any", Some(1.0)), custom);
        assert_eq!(style.color("any", Some(-1.0)), Color::srgb(0.2, 0.2, 0.2));
    }

    #[test]
    fn a2_info_threshold_duplicates_keep_first_while_fo_keeps_last() {
        for (profile, expected) in [(Profile::Sta2Classic, 0.6), (Profile::Fo4, 0.3)] {
            let name = profile.name();
            let root = std::env::temp_dir().join(format!("sta64_infobar_duplicate_{name}_{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            let data = root.join("Data");
            std::fs::create_dir_all(data.join("odf/other")).unwrap();
            std::fs::write(data.join("info.ini"), format!("[Mod]\nProfile={name}\n")).unwrap();
            std::fs::write(data.join("odf/other/races.odf"), "numberOfRaces=1\nrace0=demo\n").unwrap();
            std::fs::write(data.join("odf/other/demo.odf"), "name=Demo\ncrewYellowStatus=0.6\nCREWYELLOWSTATUS=0.3\n").unwrap();
            let vfs = Vfs::mount_install(&root, None).unwrap();
            assert_eq!(Profile::detect(&vfs), profile);
            let style = InfoStyle::load(&vfs);
            assert_eq!(style.thresholds.get("demo").unwrap().0, expected);
            std::fs::remove_dir_all(&root).unwrap();
        }
    }

    fn unit() -> UnitView {
        sta_sim::world::Entity::new(
            sta_sim::world::EntityKind::Craft,
            sta_sim::ContentKey::NONE,
            sta_sim::PlayerId(0),
            sta_sim::Vec3::ZERO,
            (Fixed::ZERO, Fixed::ONE),
            sta_content::MoveStats::default(),
        )
        .view()
    }

    #[test]
    fn exact_percentage_and_count_formatting() {
        assert_eq!(percent(1, 2), Some(50));
        assert_eq!(percent(999, 1000), Some(100));
        assert_eq!(percent(0, 0), None);
        assert_eq!(count(Fixed::from_bits(1)), 1);
        assert_eq!(count(Fixed::from_int(73)), 73);
        assert_eq!(count(Fixed::from_bits(i64::MAX)), 2_147_483_647);
        let mut actor = unit();
        actor.hull = [Fixed::from_int(1), Fixed::from_int(2)];
        actor.shields = [[Fixed::from_int(1), Fixed::from_int(4)]; 4];
        actor.crew = Some([Fixed::from_int(73), Fixed::from_int(150)]);
        assert_eq!(value(&actor, InfoBarField::Hull, "%").unwrap().0, "50%");
        assert_eq!(value(&actor, InfoBarField::Hull, "").unwrap().0, "50");
        assert_eq!(value(&actor, InfoBarField::Shields, "%").unwrap().0, "25%");
        assert_eq!(value(&actor, InfoBarField::Crew, "%").unwrap().0, "73", "crew is a count, never a percentage");
        assert_eq!(value(&actor, InfoBarField::Energy, "%"), None);
        actor.crew = Some([Fixed::ZERO; 2]);
        assert_eq!(
            value(&actor, InfoBarField::Crew, "%"),
            Some(("0".into(), Some(1.0)))
        );
        actor.crew = None;
        assert_eq!(value(&actor, InfoBarField::Crew, "%"), None);
    }

    #[test]
    fn thresholds_use_strict_greater_than() {
        let mut style = InfoStyle::default();
        let race = sta_content::RaceDef {
            stem: "fx".into(),
            name: "fx".into(),
            display_key: None,
            slot: Some(0),
            interface: None,
            interface_sprites: None, interface_sprites_override_global: false,
            single_player_music: None,
            multiplayer_music: None, music_tracks: Vec::new(),
            standard_units: Vec::new(),
            minimal_units: Vec::new(), super_units: Vec::new(),
            stock: [0; 4],
            lots_stock: [0; 4],
            normal_crew: None,
            lots_crew: None,
        };
        style.races = Races::from_defs(vec![race.clone()]);
        style.thresholds.insert("fx".into(), (0.5, 0.25));
        assert_eq!(style.color("fx", Some(0.5001)), Color::srgb(0.0, 1.0, 0.0));
        assert_eq!(style.color("fx", Some(0.5)), Color::srgb(1.0, 1.0, 0.0));
        assert_eq!(style.color("fx", Some(0.25)), Color::srgb(1.0, 0.0, 0.0));
        assert_eq!(
            style.color("missing", Some(0.0)),
            Color::srgb(0.0, 1.0, 0.0)
        );
    }

    #[test]
    fn authored_status_colour_is_available_to_override_the_status_fallback() {
        let (cfg, warnings) = sta_content::GuiCfg::parse(
            "infobar_test.cfg",
            "screenWidth = 1600\nscreenHeight = 1200\nhull_color = 0.2 0.4 0.6 1\n",
        );
        assert!(warnings.is_empty(), "{warnings:?}");
        let layout = StockLayout::new(&cfg.layout_auto(), Vec2::new(1600.0, 1200.0));
        assert_eq!(
            layout.colour("hull_color"),
            Some(Color::srgba(0.2, 0.4, 0.6, 1.0))
        );
    }
    #[test]
    fn a2fo_existing_palette_commands_and_explicit_field_priority() {
        let cfg = sta_content::GuiCfg::parse("palette.cfg", "systemIconHealthyColor=0.2 1 0.2\nsystemIconLowColor=1 0.9 0\nsystemIconCriticalColor=1 0.15 0\nsystemIconDestroyedColor=1 0 1\nspecialEnergyIconColor=0.2 0.4 1\n").0.layout_auto();
        let layout = StockLayout::new(&cfg, Vec2::new(1600.0, 1200.0));
        let style = InfoStyle::default();
        for (ratio, expected) in [
            (1.0, Color::srgb(0.2, 1.0, 0.2)),
            (0.5, Color::srgb(1.0, 0.9, 0.0)),
            (0.25, Color::srgb(1.0, 0.15, 0.0)),
            (0.0, Color::srgb(1.0, 0.0, 1.0)),
        ] {
            for field in [
                InfoBarField::Hull,
                InfoBarField::Shields,
                InfoBarField::Crew,
            ] {
                assert_eq!(
                    value_color(Some(&layout), field, &style, "", Some(ratio)),
                    expected
                );
            }
        }
        assert_eq!(
            value_color(Some(&layout), InfoBarField::Energy, &style, "", Some(0.0)),
            Color::srgb(0.2, 0.4, 1.0)
        );
        let mut cfg = cfg;
        cfg.colours.insert(
            "hull_color".into(),
            sta_content::gui_cfg::Colour {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.4,
            },
        );
        let layout = StockLayout::new(&cfg, Vec2::new(1600.0, 1200.0));
        assert_eq!(
            value_color(Some(&layout), InfoBarField::Hull, &style, "", Some(1.0)),
            Color::srgba(0.0, 0.0, 0.0, 0.4)
        );
        let partial = sta_content::GuiCfg::parse("partial.cfg", "systemIconLowColor=1 0.9 0")
            .0
            .layout_auto();
        assert_eq!(
            value_color(
                Some(&StockLayout::new(&partial, Vec2::ONE)),
                InfoBarField::Hull,
                &style,
                "",
                Some(1.0)
            ),
            Color::srgb(0.0, 1.0, 0.0)
        );
    }

    fn energy(now: f64, max: f64, class_max: f64, rate: f64) -> SpecialEnergy {
        SpecialEnergy {
            now: Fixed::from_f64(now),
            max: Fixed::from_f64(max),
            class_max: Fixed::from_f64(class_max),
            rate: Fixed::from_f64(rate),
        }
    }

    fn strings(key: &str) -> String {
        format!("<{key}>")
    }

    #[test]
    fn special_energy_mode_0_and_unknown_modes_keep_the_stock_percentage() {
        for mode in [0, 3, -1, 99] {
            assert_eq!(special_energy_text(mode, energy(17.0, 600.0, 600.0, 2.0), &strings, "%").as_deref(), Some("3%"));
            assert_eq!(special_energy_text(mode, energy(1.0, 2.0, 2.0, 1.0), &strings, "%").as_deref(), Some("50%"));
            assert_eq!(special_energy_text(mode, energy(1.0, 2.0, 2.0, 1.0), &strings, "").as_deref(), Some("50"));
        }
    }

    #[test]
    fn special_energy_mode_1_shows_now_over_max_rounded_half_to_even() {
        let text = |now, max| special_energy_text(1, energy(now, max, max, 1.0), &strings, "%").unwrap();
        assert_eq!(text(17.0, 600.0), "17 / 600");
        assert_eq!(text(2.5, 600.0), "2 / 600");
        assert_eq!(text(3.5, 600.0), "4 / 600");
        assert_eq!(text(2.75, 600.0), "3 / 600");
        assert_eq!(text(2.25, 600.0), "2 / 600");
        assert_eq!(text(0.0, 600.5), "0 / 600");
        assert_eq!(text(0.0, 601.5), "0 / 602");
    }

    #[test]
    fn special_energy_mode_2_reads_ready_empty_or_seconds_until_full() {
        let text = |e, local: &dyn Fn(&str) -> String| special_energy_text(2, e, local, "%").unwrap();
        // Ready only at exactly the class maximum, taken as a whole number.
        assert_eq!(text(energy(600.0, 600.0, 600.0, 2.0), &strings), "<GUI_SD_SPE_READY>");
        assert_eq!(text(energy(600.0, 600.0, 600.75, 2.0), &strings), "<GUI_SD_SPE_READY>");
        assert_eq!(text(energy(0.0, 600.0, 600.0, 2.0), &strings), "<GUI_SD_SPE_EMPTY>");
        // (600 - 17) / 2 = 291.5 s.
        assert_eq!(text(energy(17.0, 600.0, 600.0, 2.0), &strings), "291.5s");
        // (600 - 599) / 3 = 0.333 s; (600 - 599.75) / 5 = 0.05 s rounds away from zero.
        assert_eq!(text(energy(599.0, 600.0, 600.0, 3.0), &strings), "0.3s");
        assert_eq!(text(energy(599.75, 600.0, 600.0, 5.0), &strings), "0.1s");
        // The class maximum counts, not the unit's current maximum.
        assert_eq!(text(energy(500.0, 500.0, 600.0, 10.0), &strings), "10.0s");
        // Above the class maximum the time runs negative, as the formula gives.
        assert_eq!(text(energy(610.0, 700.0, 600.0, 4.0), &strings), "-2.5s");
        // No string in the install: the key. No rate: the runtime's infinity.
        assert_eq!(text(energy(600.0, 600.0, 600.0, 2.0), &str::to_owned), "GUI_SD_SPE_READY");
        assert_eq!(text(energy(0.0, 600.0, 600.0, 2.0), &str::to_owned), "GUI_SD_SPE_EMPTY");
        assert_eq!(text(energy(300.0, 600.0, 600.0, 0.0), &strings), "INFs");
        assert_eq!(text(energy(610.0, 700.0, 600.0, 0.0), &strings), "-INFs");
        assert_eq!(text(energy(600.0, 600.0, 600.0, 0.0), &strings), "<GUI_SD_SPE_READY>", "full needs no rate");
    }

    fn special_energy_def(keys: &str) -> UnitDef {
        let mut def = UnitDef::new("fx_cruiser", "craft");
        def.special_energy_max = Fixed::from_int(600);
        def.special_energy_rate = Fixed::from_int(2);
        def.raw = std::sync::Arc::new(sta_odf::resolve("fx_cruiser.odf", &mut |_| Some(keys.to_owned())).unwrap());
        def
    }

    #[test]
    fn the_percent_sign_follows_the_game_family() {
        assert_eq!(percent_sign(Some(Profile::Sta1Classic)), "");
        for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4, Profile::Native] {
            assert_eq!(percent_sign(Some(profile)), "%", "{profile:?}");
        }
        assert_eq!(percent_sign(None), "%");
    }

    #[test]
    fn special_energy_display_mode_is_read_by_the_fleet_operations_profiles_only() {
        let mut actor = unit();
        actor.energy = Some([Fixed::from_int(17), Fixed::from_int(600)]);
        let one = special_energy_def("specialEnergyDisplayMode = 1\n");
        let two = special_energy_def("specialEnergyDisplayMode = 2\n");
        let absent = special_energy_def("");
        for profile in Profile::ALL {
            let fo = matches!(profile, Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4);
            assert_eq!(special_energy_display_mode(profile, &one), if fo { 1 } else { 0 }, "{profile:?}");
            assert_eq!(special_energy_display_mode(profile, &two), if fo { 2 } else { 0 }, "{profile:?}");
            assert_eq!(special_energy_display_mode(profile, &absent), 0, "{profile:?}");
            assert_eq!(energy_text(profile, &actor, &one).as_deref(), Some(if fo { "17 / 600" } else if profile == Profile::Sta1Classic { "3" } else { "3%" }), "{profile:?}");
            assert_eq!(energy_text(profile, &actor, &two).as_deref(), Some(if fo { "291.5s" } else if profile == Profile::Sta1Classic { "3" } else { "3%" }), "{profile:?}");
            assert_eq!(energy_text(profile, &actor, &absent).as_deref(), Some(if profile == Profile::Sta1Classic { "3" } else { "3%" }), "{profile:?}");
        }
        actor.energy = None;
        assert_eq!(energy_text(Profile::Fo4, &actor, &one), None, "no special energy: no text");
        actor.energy = Some([Fixed::ZERO; 2]);
        assert_eq!(energy_text(Profile::Fo4, &actor, &one), None, "no maximum: no text, as before");
    }

    /// The info panel's crew value and icon take the sheet's tier colours; no key keeps the faction palette.
    #[test]
    fn the_crew_value_takes_the_sheets_system_icon_colours() {
        let cfg = sta_content::GuiCfg::parse("crew.cfg", "systemIconHealthyColor=0.1 0.2 0.9\nsystemIconLowColor=0.9 0.5 0.1\n").0.layout_auto();
        let layout = StockLayout::new(&cfg, Vec2::new(1600.0, 1200.0));
        let style = InfoStyle::default();
        let crew = |layout: Option<&StockLayout>, ratio| percent_colour(layout, None, None, &style, "", Some(ratio));
        assert_eq!(crew(Some(&layout), 1.0), Color::srgb(0.1, 0.2, 0.9));
        assert_eq!(crew(Some(&layout), 0.4), Color::srgb(0.9, 0.5, 0.1));
        assert_eq!(crew(Some(&layout), 0.1), style.color("", Some(0.1)), "no Critical key: the palette");
        assert_eq!(crew(None, 1.0), healthy_colour(), "no sheet: vanilla green");
    }

    /// A unit's `race` finds the race named so, not the race file of that stem (#2526 review). Names invented.
    #[test]
    fn crew_tiers_find_the_units_race_by_name() {
        let race = |stem: &str, name: &str| sta_content::RaceDef {
            stem: stem.into(), name: name.into(), display_key: None, slot: Some(0), interface: None,
            interface_sprites: None, interface_sprites_override_global: false, single_player_music: None,
            multiplayer_music: None, music_tracks: Vec::new(), standard_units: Vec::new(), minimal_units: Vec::new(), super_units: Vec::new(),
            stock: [0; 4], lots_stock: [0; 4], normal_crew: None, lots_crew: None,
        };
        let mut style = InfoStyle { races: Races::from_defs(vec![race("zeta", "eta"), race("eta", "theta")]), ..Default::default() };
        style.thresholds.insert("zeta".into(), (0.8, 0.4));
        style.thresholds.insert("eta".into(), (0.3, 0.1));
        assert_eq!(style.tier("eta", Some(0.6)), Tier::Low, "the race named eta (file zeta), not the file eta");
        assert_eq!(style.tier("theta", Some(0.6)), Tier::Healthy);
    }

    /// Roots picks the sheet's tier colour on the owner race's crew thresholds, with zero critical and
    /// no destroyed tier; the other profiles keep the A2FOExtensions tiers.
    #[test]
    fn roots_tiers_follow_the_races_crew_thresholds() {
        let sheet = |text: &str| StockLayout::new(&sta_content::GuiCfg::parse("tiers.cfg", text).0.layout_auto(), Vec2::new(1600.0, 1200.0));
        let roots = sheet("systemIconHealthyColor=0.1 0.2 0.9\nsystemIconLowColor=0.9 0.5 0.1\nsystemIconCriticalColor=0.8 0.1 0.3\n");
        let layout = sheet("systemIconHealthyColor=0.1 0.2 0.9\nsystemIconLowColor=0.9 0.5 0.1\nsystemIconCriticalColor=0.8 0.1 0.3\nsystemIconDestroyedColor=0.4 0.4 0.4\n");
        let (healthy, low, critical, destroyed) = (
            Color::srgb(0.1, 0.2, 0.9),
            Color::srgb(0.9, 0.5, 0.1),
            Color::srgb(0.8, 0.1, 0.3),
            Color::srgb(0.4, 0.4, 0.4),
        );
        let mut style = InfoStyle {
            races: Races::from_defs(vec![sta_content::RaceDef {
                stem: "zeta".into(), name: "zeta".into(), display_key: None, slot: Some(0), interface: None,
                interface_sprites: None, interface_sprites_override_global: false, single_player_music: None,
                multiplayer_music: None, music_tracks: Vec::new(), standard_units: Vec::new(), minimal_units: Vec::new(), super_units: Vec::new(),
                stock: [0; 4], lots_stock: [0; 4], normal_crew: None, lots_crew: None,
            }]),
            ..Default::default()
        };
        style.thresholds.insert("zeta".into(), (0.8, 0.4));
        let colour = |style: &InfoStyle, race, ratio| percent_colour(Some(&roots), None, None, style, race, Some(ratio));
        let a2fo = |style: &InfoStyle, race, ratio| percent_colour(Some(&layout), None, None, style, race, Some(ratio));
        // Elsewhere: fixed A2FOExtensions tiers, whatever the race.
        assert_eq!(a2fo(&style, "zeta", 0.6), healthy);
        assert_eq!(a2fo(&style, "zeta", 0.0), destroyed);
        style.race_tiers = true;
        assert_eq!(colour(&style, "zeta", 0.81), healthy);
        assert_eq!(colour(&style, "zeta", 0.6), low, "between the race's thresholds");
        assert_eq!(colour(&style, "zeta", 0.8), low, "strictly above the yellow threshold for healthy");
        assert_eq!(colour(&style, "zeta", 0.4), critical);
        assert_eq!(colour(&style, "zeta", 0.0), critical, "zero is critical: no destroyed tier");
        assert_eq!(a2fo(&style, "zeta", 0.0), destroyed, "unless an A2FOExtensions sheet asks for it");
        assert_eq!(a2fo(&style, "zeta", 0.6), low);
        assert_eq!(colour(&style, "zeta", -0.5), Color::srgb(0.2, 0.2, 0.2), "negative: grey");
        assert_eq!(colour(&style, "unknown", 0.1), healthy, "no race: healthy");
        assert!(race_tiers(Profile::Fo4));
        for profile in Profile::ALL.into_iter().filter(|p| *p != Profile::Fo4) {
            assert!(!race_tiers(profile), "{profile:?}");
        }
    }
}
