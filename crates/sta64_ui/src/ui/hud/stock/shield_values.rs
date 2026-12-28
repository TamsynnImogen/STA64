//! Place each numeric label independently from the artwork and its facing remap.
use super::info::{chosen_rect, readout};
use super::layout::StockLayout;
use crate::render::sprite_font::SpriteText;
use crate::ui::hud::{layout::R, model::HudFeed};
use crate::ui::theme::Theme;
use bevy::prelude::*;
use sta_sim::{EntityId, UnitView};
use sta64_shared::engine::shield_readout::{ShieldLevel, ShieldValue, ShieldValueMode};

const FACES: [&str; 4] = ["Forward", "Aft", "Port", "Starboard"];

#[derive(Component)]
pub(in crate::ui::hud) struct FacingLabel {
    id: EntityId,
    face: usize,
    mode: ShieldValueMode,
    palette: [Color; 3],
    shown: Option<ShieldValue>,
}

fn colour(value: ShieldValue, palette: [Color; 3]) -> Color {
    match value.level {
        ShieldLevel::Normal => palette[0],
        ShieldLevel::Low => palette[1],
        ShieldLevel::Critical => palette[2],
    }
}

fn area(layout: &StockLayout, origin: Vec2, builder: bool, face: usize) -> Option<R> {
    let key = format!("DirectionalShields{}ValueTextArea", FACES[face]);
    let single = format!("infoSingle{key}");
    let build = format!("infoBuild{key}");
    if layout.raw_rect(&single).is_some() || builder && layout.raw_rect(&build).is_some() {
        return chosen_rect(layout, origin, builder, &build, &single);
    }
    let ring = chosen_rect(
        layout,
        origin,
        builder,
        "infoBuildDirectionalShieldsGraphicArea",
        "infoSingleDirectionalShieldsGraphicArea",
    )?;
    let (x, y, w) = [
        (32., 22., 64.),
        (32., 88., 64.),
        (20., 55., 44.),
        (64., 55., 44.),
    ][face];
    Some(R::new(
        ring.x + x * ring.w / 128.,
        ring.y + y * ring.h / 128.,
        w * ring.w / 128.,
        18. * ring.h / 128.,
    ))
}

#[allow(clippy::too_many_arguments)]
pub(super) fn spawn(
    commands: &mut Commands,
    root: Entity,
    layout: &StockLayout,
    origin: Vec2,
    builder: bool,
    theme: &Theme,
    unit: &UnitView,
    mode: ShieldValueMode,
) {
    let normal = layout
        .colour("directionalShieldValueColor")
        .or_else(|| layout.colour("infoTextColor"))
        .unwrap_or(theme.text);
    let palette = [
        normal,
        layout
            .colour("directionalShieldValueLowColor")
            .unwrap_or(normal),
        layout
            .colour("directionalShieldValueCriticalColor")
            .unwrap_or(normal),
    ];
    for (face, pool) in unit.shields.iter().enumerate() {
        let Some(rect) = area(layout, origin, builder, face) else {
            continue;
        };
        let shown = mode.read(*pool);
        let label = readout(
            commands,
            root,
            rect,
            shown.map(|v| v.to_string()).unwrap_or_default(),
            shown.map_or(normal, |v| colour(v, palette)),
            theme.micro_size,
            None,
        );
        commands.entity(label).insert((
            FacingLabel {
                id: unit.id,
                face,
                mode,
                palette,
                shown,
            },
            Pickable::IGNORE,
        ));
    }
}

pub(in crate::ui::hud) fn update(
    feed: Res<HudFeed>,
    mut labels: Query<(&mut FacingLabel, &mut SpriteText)>,
) {
    for (mut label, mut text) in &mut labels {
        let current = feed
            .view
            .unit(label.id)
            .and_then(|u| label.mode.read(u.shields[label.face]));
        if current == label.shown {
            continue;
        }
        label.shown = current;
        if let Some(value) = current {
            text.text = value.to_string();
            text.color = colour(value, label.palette);
        } else {
            text.text.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sta_content::gui_cfg::{GuiLayout, Rect};
    use sta_sim::{Fixed, WorldSource};
    use std::sync::Arc;

    #[test]
    fn authored_positions_and_disabled_rectangles_override_scaled_ring_defaults() {
        let mut gui = GuiLayout {
            canvas: (800, 600),
            ..default()
        };
        for (key, x, y, w, h) in [
            ("infoSingleDirectionalShieldsGraphicArea", 40, 80, 256, 128),
            (
                "infoSingleDirectionalShieldsForwardValueTextArea",
                10,
                20,
                30,
                40,
            ),
            (
                "infoBuildDirectionalShieldsForwardValueTextArea",
                0,
                0,
                0,
                0,
            ),
        ] {
            gui.rects.insert(key.into(), Rect { x, y, w, h });
        }
        for (w, h) in [(800., 600.), (1920., 1080.), (2560., 1440.), (3440., 1440.)] {
            let layout = StockLayout::new(&gui, Vec2::new(w, h));
            let origin = Vec2::new(3., 9.);
            assert_eq!(
                area(&layout, origin, false, 0),
                layout.at(origin, "infoSingleDirectionalShieldsForwardValueTextArea")
            );
            assert_eq!(area(&layout, origin, true, 0), None);
            let ring = layout
                .at(origin, "infoSingleDirectionalShieldsGraphicArea")
                .unwrap();
            assert_eq!(
                area(&layout, origin, false, 2),
                Some(R::new(
                    ring.x + ring.w * 20. / 128.,
                    ring.y + ring.h * 55. / 128.,
                    ring.w * 44. / 128.,
                    ring.h * 18. / 128.
                ))
            );
        }
    }

    #[test]
    fn labels_follow_each_placed_crafts_live_pools() {
        let mut gui = GuiLayout {
            canvas: (128, 128),
            ..default()
        };
        gui.rects.insert(
            "infoSingleDirectionalShieldsGraphicArea".into(),
            Rect {
                x: 0,
                y: 0,
                w: 128,
                h: 128,
            },
        );
        gui.colours.insert(
            "infoTextColor".into(),
            sta_content::gui_cfg::Colour {
                r: 0.12,
                g: 0.34,
                b: 0.56,
                a: 1.,
            },
        );
        let layout = StockLayout::new(&gui, Vec2::splat(128.));
        let db = sta_content::ContentDb::builder()
            .unit(sta_content::UnitDef::new("probe", "craft"))
            .build()
            .unwrap();
        let mut view = sta_sim::fake::ScriptedSource::from_json5(
            r#"{units:[{id:1,def:"probe",owner:0,hull:100,rails:[{at:0,pos:{x:0,y:0,z:0}}]}]}"#,
            &db,
        )
        .unwrap()
        .view();
        Arc::make_mut(&mut view).units[0].shields =
            [[2, 8], [4, 5], [0, 9], [0, 0]].map(|p| p.map(Fixed::from_int));
        let mut app = App::new();
        let root = app.world_mut().spawn_empty().id();
        spawn(
            &mut app.world_mut().commands(),
            root,
            &layout,
            Vec2::ZERO,
            false,
            &Theme::default(),
            &view.units[0],
            ShieldValueMode::Amount,
        );
        app.insert_resource(HudFeed { view, ..default() })
            .add_systems(Update, update);
        app.world_mut().flush();
        fn texts(app: &mut App) -> [String; 4] {
            let mut out = std::array::from_fn(|_| String::new());
            for (label, text) in app
                .world_mut()
                .query::<(&FacingLabel, &SpriteText)>()
                .iter(app.world())
            {
                out[label.face] = text.text.clone();
            }
            out
        }
        assert_eq!(texts(&mut app), ["2/8", "4/5", "0/9", ""]);
        for (_, text) in app
            .world_mut()
            .query::<(&FacingLabel, &SpriteText)>()
            .iter(app.world())
        {
            assert_eq!(text.color, layout.colour("infoTextColor").unwrap());
        }
        Arc::make_mut(&mut app.world_mut().resource_mut::<HudFeed>().view).units[0].shields[0] =
            [7, 12].map(Fixed::from_int);
        app.update();
        assert_eq!(texts(&mut app), ["7/12", "4/5", "0/9", ""]);
    }
}
