//! Live readouts for the stock medium and tall single-selection cards.

use bevy::{picking::Pickable, prelude::*};
use sta_sim::{EntityId, Fixed, UnitView};

use super::{
    StockState,
    a1::info::{LiveTint, emblem_names},
    info::{node, text},
    layout::StockLayout,
};
use crate::ui::{hud::{model::{self, HudFeed, Single}, readouts::{self, Readout}}, theme::Theme};
use crate::render::{gui_sprites::{GuiImage, GuiImageSampling}, sprite_font::SpriteText};

#[derive(Component, Clone, Copy)]
pub(in crate::ui::hud) struct SelectionReadout(EntityId, Field);

#[derive(Clone, Copy, PartialEq)]
enum Field {
    Crew,
    Officers,
    Energy,
}

impl Field {
    fn keys(self, builder: bool) -> (&'static str, &'static str, &'static str, Readout) {
        // The native info panel uses a different set of rectangles for the yard card.
        // Both modes use the same sprite identifiers and value sources (Armada II, static).
        match self {
            Self::Crew => {
                let (value, icon) = if builder {
                    ("infoBuildCrew", "infoBuildCrewIcon")
                } else {
                    ("infoCrewNum", "infoCrewNumIcon")
                };
                (value, icon, "crew_amt", Readout::Crew)
            }
            Self::Officers => {
                let (value, icon) = if builder {
                    ("infoBuildOfficers", "infoBuildOfficersIcon")
                } else {
                    ("infoOfficers", "infoOfficersIcon")
                };
                (value, icon, "officers", Readout::Officers)
            }
            Self::Energy => {
                let (value, icon) = if builder {
                    ("infoBuildEnergy", "infoBuildEnergyIcon")
                } else {
                    ("infoEnergy", "infoEnergyIcon")
                };
                (value, icon, "energy_amt", Readout::Energy)
            }
        }
    }

    fn value(self, unit: &UnitView, def: &sta_content::UnitDef) -> Option<(i64, f32)> {
        let whole = |value: Fixed| value.to_bits() / Fixed::ONE.to_bits();
        match self {
            Self::Crew => unit.crew.filter(|[_, max]| *max > Fixed::ZERO).map(|pool| {
                let count = whole(pool[0]).max(i64::from(pool[0] > Fixed::ZERO));
                (count, model::frac(pool))
            }),
            // The original reads the class's raw officer cost, independent of player capacity.
            Self::Officers => {
                (def.build.officers > Fixed::ZERO).then(|| (whole(def.build.officers), 1.0))
            }
            Self::Energy => unit
                .energy
                .filter(|[_, max]| *max > Fixed::ZERO)
                .map(|pool| {
                    let [now, max] = pool.map(|value| i128::from(value.to_bits()));
                    let percent = (now.clamp(0, max) * 100 + max / 2) / max;
                    (percent as i64, model::frac(pool))
                }),
        }
    }
}

pub(super) fn spawn(
    commands: &mut Commands,
    root: Entity,
    layout: &StockLayout,
    origin: Vec2,
    theme: &Theme,
    single: &Single,
    def: &sta_content::UnitDef,
) {
    let id = single.id;
    let builder = layout.info_uses_builder(single);
    // Roots-hosted mods can use these info panel fields even with FleetOps presentation.
    for field in [Field::Crew, Field::Officers, Field::Energy] {
        let (value_key, icon_key, sprite, tip) = field.keys(builder);
        let marker = SelectionReadout(id, field);
        if let Some(rect) = layout.at(origin, value_key) {
            let label = text(
                commands,
                root,
                rect,
                String::new(),
                Color::WHITE,
                theme.small_size,
                None,
            );
            commands
                .entity(label)
                .insert((marker, Pickable::IGNORE, Visibility::Hidden));
            commands.entity(root).with_child((
                node(rect),
                marker,
                readouts::bind(id, tip),
                Visibility::Hidden,
            ));
        }
        if let Some(rect) = layout.at(origin, icon_key) {
            commands.entity(root).with_child((
                node(rect),
                marker,
                GuiImage::new(sprite),
                readouts::bind(id, tip),
                Visibility::Hidden,
            ));
        }
    }

    if !(def.class.0 == "constructionrig" || builder && layout.has_a2_info()) {
        return;
    }
    // Both the team tint and the emblem's sprite name come from the selected object.
    // The original only draws a backing when the mounted CFG names one.
    let queue = QueueRaceIcon(id, def.stats.race_icon_at_full_queue);
    if let Some(sprite) = layout.name("infoSingleRaceIconBackground")
        && let Some(rect) = layout.at(origin, "infoSingleRaceIconArea")
    {
        commands.entity(root).with_child((
            node(rect),
            GuiImage::new(sprite),
            LiveTint::Race(id),
            Pickable::IGNORE,
            queue,
        ));
    }
    if let Some(rect) = layout.at(origin, "infoSingleRaceIconDisplayArea") {
        let mut image = GuiImage::new("").with_sampling(GuiImageSampling::Linear);
        image.names = emblem_names(&def.race);
        commands
            .entity(root)
            .with_child((node(rect), image, LiveTint::Race(id), Pickable::IGNORE, queue));
    }
}

/// The builder card's race icon (backing and emblem) of a producer, and whether its class keeps it at a full queue.
#[derive(Component, Clone, Copy)]
pub(in crate::ui::hud) struct QueueRaceIcon(EntityId, bool);

/// The build queue size at which the builder card stops drawing the race icon: its ten queue slots cover that place
/// (read from the executable, static; the same in every Armada II family engine).
const RACE_ICON_QUEUE_SIZE: usize = 10;

/// The builder card leaves the race icon out while the producer's build queue holds [`RACE_ICON_QUEUE_SIZE`] or more
/// items, in every profile that draws the card (the Armada II family's engines; read from the executables, static);
/// Roots keeps it for a class whose `percentNebulaWarn` is exactly zero (`race_icon_at_full_queue`).
pub(in crate::ui::hud) fn update_race_icon(feed: Res<HudFeed>, mut icons: Query<(&QueueRaceIcon, &mut Visibility)>) {
    for (&QueueRaceIcon(id, keep), mut visibility) in &mut icons {
        let queued = feed.production.iter().find(|p| p.builder == id).map_or(0, |p| p.jobs.iter().filter(|j| j.queue_id.is_some()).count());
        let next = if queued >= RACE_ICON_QUEUE_SIZE && !keep { Visibility::Hidden } else { Visibility::Inherited };
        if *visibility != next {
            *visibility = next;
        }
    }
}

#[allow(clippy::type_complexity)]
pub(in crate::ui::hud) fn update(
    feed: Res<HudFeed>,
    state: Res<StockState>,
    mut parts: Query<(
        &SelectionReadout,
        &mut Visibility,
        Option<&mut SpriteText>,
        Option<&mut GuiImage>,
    )>,
) {
    for (&SelectionReadout(id, field), mut visibility, label, image) in &mut parts {
        let value = feed
            .view
            .unit(id)
            .and_then(|unit| feed.def(unit).map(|def| (unit, def)))
            .and_then(|(unit, def)| {
                field.value(unit, def).map(|(value, share)| {
                    // The native text-and-icon readout uses the faction's thresholds for crew and energy.
                    let layout = state.layout.as_ref();
                    let fixed = match field {
                        Field::Energy => layout.and_then(|l| l.colour("specialEnergyIconColor")),
                        Field::Officers => layout.and_then(|l| l.colour("officerIconColor")),
                        Field::Crew => None,
                    };
                    // Crew takes the sheet's `systemIcon*Color` tier; energy and officers their fixed keys.
                    // Roots has no destroyed tier: zero is critical there.
                    let colour = if let Some(fixed) = fixed {
                        fixed
                    } else if share > 0.0 || state.info_style.race_tiers() {
                        let layout = layout.filter(|_| field == Field::Crew);
                        super::infobar::percent_colour(layout, None, None, &state.info_style, &def.race, Some(share))
                    } else {
                        layout.filter(|_| field == Field::Crew).and_then(|l| l.colour("systemIconDestroyedColor")).unwrap_or(Color::srgb(0.2, 0.2, 0.2))
                    };
                    // The energy readout is the info bar's, display mode included: one text object of the
                    // engine serves both places (read from the hooks, static).
                    let text = match field {
                        Field::Energy => feed.content.as_deref().and_then(|db| super::infobar::energy_text(db.profile(), &feed.texts, unit, def)).unwrap_or_default(),
                        Field::Officers | Field::Crew => value.to_string(),
                    };
                    (text, colour)
                })
            });
        let next = if value.is_some() {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *visibility != next {
            *visibility = next;
        }
        let Some((value, colour)) = value else {
            continue;
        };
        if let Some(mut label) = label {
            if label.text != value {
                label.text = value;
            }
            if label.color != colour {
                label.color = colour;
            }
        }
        if let Some(mut image) = image
            && image.color != colour
        {
            image.color = colour;
        }
    }
}
