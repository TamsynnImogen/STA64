//! Quad shield graphics for an owned single selection. A presentation
//! remap changes the source row, never combat facing or sensor visibility.
use bevy::prelude::*;
use bevy::picking::Pickable;
use sta_assets::cfg_h::CfgH;
use sta_sim::{EntityId, Fixed};
use super::{info::{chosen_rect, node}, layout::StockLayout};
use super::super::{layout::R, model::HudFeed};
use crate::ui::gui_sprites::GuiImage;
use crate::viewer::Mounted;

const FACES: [&str; 4] = ["Forward", "Aft", "Port", "Starboard"];
// A2FOCraftIdentity graphic slots in screen order, read from module data.
const SPRITES: [&str; 4] = ["dsf", "dsr", "dsb", "dsl"];

#[derive(Clone, Copy)]
pub(in crate::ui::hud) struct Policy {
    source: [usize; 4],
    fixed_size: bool,
}

impl Policy {
    fn read(cfg: Option<&CfgH>) -> Self {
        let mut source = [0, 3, 1, 2];
        let mut order = [usize::MAX; 4];
        for (face, name) in FACES.iter().enumerate() {
            let slot = cfg.and_then(|c| c.i64(&format!("directionalShield{name}Position")))
                .unwrap_or([0, 2, 3, 1][face]);
            if let Some(row) = order.get_mut(slot as usize) { *row = face; }
        }
        if !order.contains(&usize::MAX) { source = order; }
        Self { source, fixed_size: cfg.and_then(|c| c.i64("directionalShieldDisplayMode")) == Some(2) }
    }
}

#[derive(Component)]
pub(in crate::ui::hud) struct Segment {
    id: EntityId,
    slot: usize,
    fill: Entity,
    area: R,
    palette: [Color; 3],
}

fn position(layout: &StockLayout, origin: Vec2, ring: R, builder: bool, odf: &sta_odf::Odf, slot: usize) -> Option<R> {
    let name = FACES[[0, 3, 1, 2][slot]];
    let single = format!("infoSingleDirectionalShields{name}Area");
    let tall = format!("infoBuildDirectionalShields{name}Area");
    if layout.raw_rect(&single).is_some() || (builder && layout.raw_rect(&tall).is_some()) {
        return chosen_rect(layout, origin, builder, &tall, &single);
    }
    let mut values = odf.list(&format!("{name}ShieldPos")).into_iter();
    let mut number = || values.next()?.parse::<f32>().ok().filter(|n| n.is_finite());
    if let [Some(x), Some(y), Some(w), Some(h)] = [number(), number(), number(), number()] {
        return (w > 0.0 && h > 0.0).then(|| R::new(
            ring.x + layout.scale_x * x, ring.y + layout.scale * y, layout.scale_x * w, layout.scale * h,
        ));
    }
    let [x, y, w, h] = [[26., 0., 76., 20.], [108., 26., 20., 76.], [26., 108., 76., 20.], [0., 26., 20., 76.]][slot];
    Some(R::new(ring.x + x * ring.w / 128., ring.y + y * ring.h / 128., w * ring.w / 128., h * ring.h / 128.))
}

pub(super) fn spawn(
    commands: &mut Commands, root: Entity, layout: &StockLayout, origin: Vec2, builder: bool,
    id: EntityId, odf: &sta_odf::Odf,
) {
    let Some(ring) = chosen_rect(layout, origin, builder, "infoBuildDirectionalShieldsGraphicArea", "infoSingleDirectionalShieldsGraphicArea") else { return };
    let palette = [
        layout.colour("directionalShieldColor").unwrap_or(Color::srgb(0.1, 1.0, 0.1)),
        layout.colour("directionalShieldLowColor").unwrap_or(Color::srgb(1.0, 0.5, 0.0)),
        layout.colour("directionalShieldCriticalColor").unwrap_or(Color::srgb(1.0, 0.05, 0.02)),
    ];
    for (slot, sprite) in SPRITES.into_iter().enumerate() {
        let Some(area) = position(layout, origin, ring, builder, odf, slot) else { continue };
        let mut track = GuiImage::new(sprite);
        track.color = Color::srgb(0.17, 0.17, 0.17);
        commands.spawn((ChildOf(root), node(area), track, Pickable::IGNORE));
        let clip = commands.spawn((ChildOf(root), Node { overflow: Overflow::clip(), ..node(area) }, Pickable::IGNORE)).id();
        let fill = commands.spawn((
            ChildOf(clip), node(R::new(0., 0., area.w, area.h)), GuiImage::new(sprite), Pickable::IGNORE,
        )).id();
        commands.entity(clip).insert(Segment { id, slot, fill, area, palette });
    }
}

fn style([now, cap]: [Fixed; 2], palette: [Color; 3], fixed: bool) -> (f32, Color) {
    let fraction = if cap > Fixed::ZERO { (now.to_f32() / cap.to_f32()).clamp(0., 1.) } else { 0. };
    let color = if fixed && fraction == 0. { Color::BLACK }
        else if fraction <= 0.25 { palette[2] } else if fraction <= 0.5 { palette[1] } else { palette[0] };
    (if fixed { 1. } else { fraction }, color)
}

pub(in crate::ui::hud) fn update(
    feed: Res<HudFeed>, mount: Option<Res<Mounted>>, mut policy: Local<Option<Policy>>,
    mut segments: Query<(&Segment, &mut Node)>, mut images: Query<&mut GuiImage>,
) {
    if mount.as_ref().is_some_and(|m| m.is_changed()) { *policy = None; }
    if segments.is_empty() { return; }
    let settings = policy.get_or_insert_with(|| {
        let cfg = mount.as_ref().and_then(|v| sta_content::layered::cfg_h(&v.0, "ART_CFG.h"));
        Policy::read(cfg.as_ref())
    });
    for (arc, mut clip) in &mut segments {
        let Some(unit) = feed.view.unit(arc.id) else { continue };
        let (fill, color) = style(unit.shields[settings.source[arc.slot]], arc.palette, settings.fixed_size);
        if let Ok(mut image) = images.get_mut(arc.fill) && image.color != color { image.color = color; }
        if arc.slot % 2 == 0 {
            clip.width = Val::Px(arc.area.w * fill);
        } else {
            clip.height = Val::Px(arc.area.h * fill);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presentation_mapping_is_an_all_or_nothing_permutation() {
        let cfg = CfgH::parse("int directionalShieldForwardPosition=2;\nint directionalShieldAftPosition=0;");
        assert_eq!(Policy::read(Some(&cfg)).source, [1, 3, 0, 2]);
        let bad = CfgH::parse("int directionalShieldForwardPosition=1;");
        assert_eq!(Policy::read(Some(&bad)).source, [0, 3, 1, 2]);
    }

    #[test]
    fn positions_scale_once_and_a_disabled_builder_area_wins() {
        use sta_content::gui_cfg::{GuiLayout, Rect};
        let mut cfg = GuiLayout { canvas: (1600, 1200), ..Default::default() };
        cfg.rects.insert("infoBuildDirectionalShieldsForwardArea".into(), Rect { x: 0, y: 0, w: 0, h: 0 });
        let odf = sta_odf::resolve("probe.odf", &mut |_| Some("forwardShieldPos = 4 6 16 8".into())).unwrap();
        let layout = StockLayout::new(&cfg, Vec2::new(800., 600.));
        let ring = R::new(20., 40., 256., 64.);
        assert_eq!(position(&layout, Vec2::ZERO, ring, false, &odf, 0), Some(R::new(22., 43., 8., 4.)));
        assert_eq!(position(&layout, Vec2::ZERO, ring, true, &odf, 0), None);
        assert_eq!(position(&layout, Vec2::ZERO, ring, false, &odf, 2), Some(R::new(72., 94., 152., 10.)));
    }

    #[test]
    fn depletion_thresholds_and_empty_tracks() {
        let colors = [Color::WHITE, Color::srgb(1., 0.5, 0.), Color::srgb(1., 0., 0.)];
        let sample = |n, fixed| style([Fixed::from_int(n), Fixed::from_int(4)], colors, fixed);
        assert_eq!(sample(3, false), (0.75, colors[0]));
        assert_eq!(sample(2, false), (0.5, colors[1]));
        assert_eq!(sample(1, false), (0.25, colors[2]));
        assert_eq!(sample(0, true), (1., Color::BLACK));
        assert_eq!(style([Fixed::ZERO; 2], colors, false).0, 0.);
    }
}
