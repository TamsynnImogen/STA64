//! The stock top InfoBar follows the actor under the pointer independently of selection.

use std::collections::BTreeMap;

use bevy::{picking::Pickable, prelude::*};
use sta_assets::a2fmt::odf::Odf;
use sta_content::{OdfIndex, Profile, Races};
use sta_sim::{Fixed, UnitView, view::UnitFlags};
use sta_sim::world::EntityKind;
use sta_vfs::Vfs;

use super::{StockState, layout::StockLayout};
use crate::input::hover::HoveredUnit;
use crate::ui::gui_sprites::GuiImage;
use crate::ui::hud::model::HudFeed;
use crate::ui::sprite_font::{SpriteText, SpriteTextStyle, sprite_text_styled};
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
}

/// The healthy colour of the crew, energy and system icons where no HUD sheet states one: the last
/// resort after the mod's sheet and the base game's sheet of the same name (`game::gui_layout`).
/// Green: the vanilla default, used only when no sheet in any layer states `systemIconHealthyColor`
/// (stated by a maintainer, matching vanilla data, where no stock sheet sets the key). A game that sets
/// the key, such as Roots per faction, supplies it through the sheet lookup.
pub(in crate::ui::hud) fn healthy_colour() -> Color {
    Color::srgb(0.0, 1.0, 0.0)
}

impl InfoStyle {
    pub fn load(vfs: &Vfs) -> Self {
        let (index, _) = OdfIndex::build(vfs);
        let (races, _) = Races::load(vfs, &index);
        let a2_first = Profile::detect(vfs) == Profile::Sta2Classic;
        let mut thresholds = BTreeMap::new();
        for race in races.iter() {
            let name = format!("{}.odf", race.stem);
            let fetch = |n: &str, version| index.load(vfs, n, version).map(String::into_bytes);
            let odf = if a2_first { Odf::load_layered_first(&name, fetch) } else { Odf::load_layered(&name, fetch) };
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
        Self { races, thresholds, healthy: Some(healthy_colour()) }
    }

    pub(super) fn healthy(&self) -> Color {
        self.healthy.unwrap_or_else(healthy_colour)
    }

    pub(super) fn color(&self, race: &str, ratio: Option<f32>) -> Color {
        if ratio.is_none_or(|ratio| ratio < 0.0) {
            return Color::srgb(0.2, 0.2, 0.2);
        }
        let Some(race) = self.races.get(race) else {
            return self.healthy();
        };
        let (yellow, red) = self
            .thresholds
            .get(&race.stem)
            .copied()
            .unwrap_or((0.5, 0.25));
        let Some(ratio) = ratio else {
            return Color::srgb(0.2, 0.2, 0.2);
        };
        if ratio > yellow {
            self.healthy()
        } else if ratio > red {
            Color::srgb(1.0, 1.0, 0.0)
        } else {
            Color::srgb(1.0, 0.0, 0.0)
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

fn value(unit: &UnitView, field: InfoBarField) -> Option<(String, Option<f32>)> {
    let pair = match field {
        InfoBarField::Hull => {
            let (now, max) = (
                i128::from(unit.hull[0].to_bits()),
                i128::from(unit.hull[1].to_bits()),
            );
            return percent(now, max).map(|p| (p.to_string(), ratio(now, max)));
        }
        InfoBarField::Shields => {
            let (now, max) = shield_bits(unit);
            return percent(now, max).map(|p| (p.to_string(), ratio(now, max)));
        }
        InfoBarField::Crew => unit.crew?,
        InfoBarField::Energy => {
            let [now, max] = unit.energy?;
            let (now, max) = (i128::from(now.to_bits()), i128::from(max.to_bits()));
            return percent(now, max).map(|p| (p.to_string(), ratio(now, max)));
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
/// for a percentage the `systemIcon*Color` of its tier (destroyed at zero, healthy above 50%, low
/// above 25%, critical below), else the faction's palette (`InfoStyle`).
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
            value(unit, *field)
        });
        let (label, status) = shown.unwrap_or_default();
        let color = if *field == InfoBarField::Name {
            layout
                .and_then(|layout| layout.colour("shipNameColor"))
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
        let shown = unit.and_then(|unit| value(unit, icon.0));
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
        assert_eq!(value(&actor, InfoBarField::Hull).unwrap().0, "50");
        assert_eq!(value(&actor, InfoBarField::Shields).unwrap().0, "25");
        assert_eq!(value(&actor, InfoBarField::Crew).unwrap().0, "73");
        assert_eq!(value(&actor, InfoBarField::Energy), None);
        actor.crew = Some([Fixed::ZERO; 2]);
        assert_eq!(
            value(&actor, InfoBarField::Crew),
            Some(("0".into(), Some(1.0)))
        );
        actor.crew = None;
        assert_eq!(value(&actor, InfoBarField::Crew), None);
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
            minimal_units: Vec::new(),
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
}
