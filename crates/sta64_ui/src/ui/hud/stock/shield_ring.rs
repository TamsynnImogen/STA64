//! Directional shield graphics for an owned single selection. A presentation
//! remap changes the source row, never combat facing or sensor visibility.
use bevy::prelude::*;
use bevy::picking::Pickable;
use sta_assets::cfg_h::CfgH;
use sta_sim::{EntityId, Fixed};
use super::{info::{chosen_rect, node}, layout::StockLayout};
use super::super::{layout::R, model::HudFeed};
use crate::ui::notices::Tooltip;
use crate::render::gui_sprites::{GuiImage, GuiSkin, without_art};
use crate::shared::i18n::Strings;
use crate::shared::mounted::Mounted;

const FACES: [&str; 4] = ["Forward", "Aft", "Port", "Starboard"];
// A2FOCraftIdentity graphic slots in screen order, read from module data.
const SPRITES: [&str; 4] = ["dsb", "dsr", "dsf", "dsl"];

#[derive(Clone, Copy)]
pub(in crate::ui::hud) struct Policy {
    source: Option<[usize; 4]>,
    fixed_size: bool,
}

impl Policy {
    fn read(cfg: Option<&CfgH>) -> Self {
        let mut configured = false;
        let mut order = [usize::MAX; 4];
        for (face, name) in FACES.iter().enumerate() {
            let slot = cfg.and_then(|c| c.i64(&format!("directionalShield{name}Position")));
            configured |= slot.is_some();
            let slot = slot.unwrap_or([0, 2, 3, 1][face]);
            if let Some(row) = order.get_mut(slot as usize) { *row = face; }
        }
        let source = (configured && !order.contains(&usize::MAX)).then_some(order);
        Self { source, fixed_size: cfg.and_then(|c| c.i64("directionalShieldDisplayMode")) == Some(2) }
    }
}

#[derive(Component)]
pub(in crate::ui::hud) struct Segment {
    id: EntityId,
    slot: usize,
    original: usize,
    track: Entity,
    remappable: bool,
    fill: Entity,
    area: R,
    palette: [Color; 3],
}

/// Geometry follows the resolved capacity template, never the remaining
/// charge. A depleted sector still has a track, an inactive one has none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Layout { Quad, TriFront, TriRear, Longitudinal, Lateral }

impl Layout {
    fn of(caps: [Fixed; 4]) -> Self {
        match caps.map(|n| n > Fixed::ZERO) {
            [true, false, true, true] => Self::TriFront,
            [false, true, true, true] => Self::TriRear,
            [true, true, false, false] => Self::Longitudinal,
            [false, false, true, true] => Self::Lateral,
            _ => Self::Quad,
        }
    }

    /// Screen order is north, east, south, west. Dimensions are expressed
    /// on the extension's logical 128-pixel canvas before GUI scaling.
    fn art(self, slot: usize) -> Option<(&'static str, [f32; 4], Mirror)> {
        let side = slot % 2 == 1;
        let plain = Mirror(false, false);
        match self {
            Self::Quad => Some((SPRITES[slot], [[26., 0., 76., 20.], [108., 26., 20., 76.],
                [26., 108., 76., 20.], [0., 26., 20., 76.]][slot], plain)),
            Self::TriFront | Self::TriRear => {
                let rear = self == Self::TriRear;
                if side {
                    Some(("dsts", [if slot == 1 { 56. } else { 0. }, if rear { 0. } else { 48. }, 72., 80.], Mirror(slot == 1, rear)))
                } else {
                    ((slot == 2) == rear).then_some(("dstc", [10., if rear { 64. } else { 0. }, 108., 64.], Mirror(false, rear)))
                }
            }
            Self::Longitudinal => (!side).then_some(("dsh", [0., 0., 128., 128.], Mirror(false, slot == 2))),
            Self::Lateral => side.then_some(("dshs", [0., 0., 128., 128.], Mirror(slot == 1, false))),
        }
    }
}

/// The shared GUI painter may replace a sprite when the tint changes.
/// Apply the orientation after painting, once per changed shield image.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::ui::hud) struct Mirror(bool, bool);

#[derive(Component)]
pub(in crate::ui::hud) struct QuadArt {
    slot: usize,
    original_region: Rect,
}

/// The compact artwork is an optional pair. If either resolved frame cannot
/// be drawn, all four edges use the original four canvases.
pub(in crate::ui::hud) fn select_quad_art(
    mounted: Option<Res<Mounted>>, skin: Option<Res<GuiSkin>>,
    mut available: Local<Option<bool>>,
    mut quads: Query<(Ref<QuadArt>, &mut GuiImage, &mut Mirror)>,
) {
    let changed = mounted.as_ref().is_some_and(|m| m.is_changed())
        || skin.as_ref().is_some_and(|s| s.is_changed()) || mounted.is_none();
    if changed { *available = None; }
    if quads.is_empty() { return; }
    let compact = *available.get_or_insert_with(|| mounted.as_ref().is_some_and(|m| {
        let missing = without_art(&m.0, skin.as_ref().and_then(|s| s.table.as_deref()), &[vec!["dsq".into()], vec!["dsqs".into()]]);
        missing == [false, false]
    }));
    for (quad, mut image, mut mirror) in &mut quads {
        if !changed && !quad.is_added() { continue; }
        let slot = quad.slot;
        let (name, region, orientation) = if compact {
            (if slot.is_multiple_of(2) { "dsq" } else { "dsqs" }, None, Mirror(slot == 1, slot == 2))
        } else {
            (SPRITES[slot], Some(quad.original_region), Mirror(false, false))
        };
        if image.names[0] != name || image.region != region {
            image.names[0] = name.into();
            image.region = region;
        }
        mirror.set_if_neq(orientation);
    }
}

type OrientationChanged = Or<(Changed<ImageNode>, Changed<Mirror>)>;

pub(in crate::ui::hud) fn orient(mut images: Query<(&Mirror, &mut ImageNode), OrientationChanged>) {
    for (&Mirror(x, y), mut image) in &mut images {
        if image.flip_x != x { image.flip_x = x; }
        if image.flip_y != y { image.flip_y = y; }
    }
}

fn position(layout: &StockLayout, origin: Vec2, ring: R, builder: bool, odf: &sta_odf::Odf, slot: usize, kind: Layout) -> Option<R> {
    let (_, [x, y, w, h], _) = kind.art(slot)?;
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
    Some(R::new(ring.x + x * ring.w / 128., ring.y + y * ring.h / 128., w * ring.w / 128., h * ring.h / 128.))
}

/// ODF rectangles can already be rotated. Identify the physical destinations
/// before applying ART_CFG, retaining authored faces on incomplete layouts.
fn destinations(areas: [Option<R>; 4]) -> Option<[usize; 4]> {
    let [Some(a), Some(b), Some(c), Some(d)] = areas else { return None };
    let rects = [a, b, c, d];
    if rects.iter().filter(|r| r.w >= r.h).count() != 2 { return None; }
    let mut slots = [0, 1, 2, 3];
    slots.sort_by(|&a, &b| {
        let key = |r: R| if r.w >= r.h { (false, r.y + r.h * 0.5) } else { (true, r.x + r.w * 0.5) };
        let (axis, centre) = key(rects[a]);
        let (other, position) = key(rects[b]);
        axis.cmp(&other).then_with(|| centre.total_cmp(&position))
    });
    Some([slots[0], slots[3], slots[1], slots[2]])
}

/// Clip both ends equally, leaving the underlying sprite at full scale.
fn inset(area: R, horizontal: bool, fraction: f32) -> Vec2 {
    let half = 0.5 * (1.0 - fraction);
    if horizontal { Vec2::new(area.w * half, 0.) } else { Vec2::new(0., area.h * half) }
}

/// Cache displayed values, so fractional regeneration does not allocate
/// new labels every frame. The face is the same source as the painted fill.
#[derive(Component, Default)]
pub(in crate::ui::hud) struct ShieldHint(Option<(usize, [i32; 2])>);

fn hint(face: usize, [now, cap]: [i32; 2], strings: Option<&Strings>) -> Tooltip {
    // A2FOCraftIdentity uses separate directional strings. The ODF's
    // shieldTooltip describes the aggregate bar, not an individual arc.
    let key = format!("GUI_SD_DIRSHIELD_{}", FACES[face].to_ascii_uppercase());
    let lookup = |key: &str, fallback: &str| strings.and_then(|s| s.native_text(key))
        .filter(|s| !s.trim().is_empty())
        .map(std::borrow::Cow::Borrowed)
        .unwrap_or_else(|| std::borrow::Cow::Owned(crate::shared::i18n::tr(fallback)));
    let label = lookup(&format!("{key}_TOOLTIP"), FACES[face]);
    let fallback = ["Protection at the bow", "Protection at the stern", "Protection on the port side", "Protection on the starboard side"];
    let detail = lookup(&format!("{key}_VTOOLTIP"), fallback[face]);
    let strength = lookup("GUI_SD_DIRSHIELD_STRENGTH", "Shield strength");
    let amount = format!("{now} / {cap}");
    Tooltip::new(crate::shared::i18n::trf("{0}: {1}", &[&label, &amount]))
        .verbose(crate::shared::i18n::trf("{0}\n{1}: {2}", &[&detail, &strength, &amount]))
}

pub(super) fn spawn(
    commands: &mut Commands, root: Entity, layout: &StockLayout, origin: Vec2, builder: bool,
    id: EntityId, def: &sta_content::UnitDef,
) {
    let Some(caps) = def.shield_facings else { return };
    let kind = Layout::of(caps);
    let Some(ring) = chosen_rect(layout, origin, builder, "infoBuildDirectionalShieldsGraphicArea", "infoSingleDirectionalShieldsGraphicArea") else { return };
    let palette = [
        layout.colour("directionalShieldColor").unwrap_or(Color::srgb(0.1, 1.0, 0.1)),
        layout.colour("directionalShieldLowColor").unwrap_or(Color::srgb(1.0, 0.5, 0.0)),
        layout.colour("directionalShieldCriticalColor").unwrap_or(Color::srgb(1.0, 0.05, 0.02)),
    ];
    let areas = std::array::from_fn(|slot| position(layout, origin, ring, builder, &def.raw, slot, kind));
    let mapping = destinations(areas);
    for (slot, index) in mapping.unwrap_or([0, 1, 2, 3]).into_iter().enumerate() {
        let Some(area) = areas[index] else { continue };
        let Some((sprite, [x, y, w, h], mirror)) = kind.art(slot) else { continue };
        // Four separate legacy pictures paint their arcs on a common 128-unit canvas, and only the strip along the
        // edge is drawn: art that reaches further inwards or to the corners is cut off there, as in the original
        // (measured, and read from the extension's source).
        // Triangular and two-facing masks use their complete sprite frames.
        let picture = || {
            let mut image = GuiImage::new(sprite);
            if kind == Layout::Quad {
                image.region = Some(Rect::from_corners(Vec2::new(x, y) / 128., Vec2::new(x + w, y + h) / 128.));
            }
            image
        };
        let mut track = picture();
        track.color = Color::srgb(0.17, 0.17, 0.17);
        // Pick the full track. The charge clip can shrink to zero. Do not
        // intercept controls beneath the ring or make the fill a second target.
        let track = commands.spawn((
            ChildOf(root), node(area), track, ShieldHint::default(), Tooltip::new(""),
            Pickable { is_hoverable: true, should_block_lower: false },
        )).id();
        let clip = commands.spawn((ChildOf(root), Node { overflow: Overflow::clip(), ..node(area) }, Pickable::IGNORE)).id();
        let fill = commands.spawn((
            ChildOf(clip), node(R::new(0., 0., area.w, area.h)), picture(), Pickable::IGNORE,
        )).id();
        if kind == Layout::Quad {
            let original_region = Rect::from_corners(Vec2::new(x, y) / 128., Vec2::new(x + w, y + h) / 128.);
            for id in [track, fill] {
                commands.entity(id).insert((QuadArt { slot, original_region }, mirror));
            }
        } else if mirror != Mirror(false, false) {
            commands.entity(track).insert(mirror);
            commands.entity(fill).insert(mirror);
        }
        commands.entity(clip).insert(Segment { id, slot, original: [0, 3, 1, 2][index], track, remappable: mapping.is_some(), fill, area, palette });
    }
}

fn style([now, cap]: [Fixed; 2], palette: [Color; 3], fixed: bool) -> (f32, Color) {
    let fraction = if cap > Fixed::ZERO { (now.to_f32() / cap.to_f32()).clamp(0., 1.) } else { 0. };
    let color = if fixed && fraction == 0. { Color::BLACK }
        else if fraction <= 0.25 { palette[2] } else if fraction <= 0.5 { palette[1] } else { palette[0] };
    (if fixed { 1. } else { fraction }, color)
}

pub(in crate::ui::hud) fn update(
    feed: Res<HudFeed>, (mount, strings): (Option<Res<Mounted>>, Option<Res<Strings>>),
    mut policy: Local<Option<Policy>>,
    segments: Query<(&Segment, Entity)>, mut nodes: Query<&mut Node>, mut images: Query<&mut GuiImage>,
    mut tips: Query<(&mut ShieldHint, &mut Tooltip)>,
) {
    if mount.as_ref().is_some_and(|m| m.is_changed()) { *policy = None; }
    if segments.is_empty() { return; }
    let settings = policy.get_or_insert_with(|| {
        let cfg = mount.as_ref().and_then(|v| sta_content::layered::cfg_h(&v.0, "ART_CFG.h"));
        Policy::read(cfg.as_ref())
    });
    for (arc, entity) in &segments {
        let Some(unit) = feed.view.unit(arc.id) else { continue };
        let face = settings.source.filter(|_| arc.remappable).map_or(arc.original, |m| m[arc.slot]);
        let values = unit.shields[face].map(|n| n.to_f32().round_ties_even() as i32);
        if let Ok((mut previous, mut tip)) = tips.get_mut(arc.track)
            && (previous.0 != Some((face, values)) || strings.as_ref().is_some_and(|s| s.is_changed()))
        {
            previous.0 = Some((face, values));
            *tip = hint(face, values, strings.as_deref());
        }
        let (fill, color) = style(unit.shields[face], arc.palette, settings.fixed_size);
        let rgb = color.to_srgba();
        let dim = Color::srgba(rgb.red * 0.16, rgb.green * 0.16, rgb.blue * 0.16, rgb.alpha);
        for (id, tint) in [(arc.fill, color), (arc.track, dim)] {
            if let Ok(mut image) = images.get_mut(id) && image.color != tint { image.color = tint; }
        }
        let pad = inset(arc.area, arc.slot.is_multiple_of(2), fill);
        if let Ok([mut clip, mut sprite]) = nodes.get_many_mut([entity, arc.fill]) {
            let w = Val::Px(arc.area.w - 2. * pad.x);
            let h = Val::Px(arc.area.h - 2. * pad.y);
            if clip.width == w && clip.height == h { continue; }
            clip.width = w;
            clip.height = h;
            clip.left = Val::Px(arc.area.x + pad.x);
            clip.top = Val::Px(arc.area.y + pad.y);
            sprite.left = Val::Px(-pad.x);
            sprite.top = Val::Px(-pad.y);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presentation_mapping_is_an_all_or_nothing_permutation() {
        let cfg = CfgH::parse("int directionalShieldForwardPosition=2;\nint directionalShieldAftPosition=0;");
        assert_eq!(Policy::read(Some(&cfg)).source, Some([1, 3, 0, 2]));
        let bad = CfgH::parse("int directionalShieldForwardPosition=1;");
        assert_eq!(Policy::read(Some(&bad)).source, None);
    }

    #[test]
    fn positions_scale_once_and_a_disabled_builder_area_wins() {
        use sta_content::gui_cfg::{GuiLayout, Rect};
        let mut cfg = GuiLayout { canvas: (1600, 1200), ..Default::default() };
        cfg.rects.insert("infoBuildDirectionalShieldsForwardArea".into(), Rect { x: 0, y: 0, w: 0, h: 0 });
        let odf = sta_odf::resolve("probe.odf", &mut |_| Some("forwardShieldPos = 4 6 16 8".into())).unwrap();
        let layout = StockLayout::new(&cfg, Vec2::new(800., 600.));
        let ring = R::new(20., 40., 256., 64.);
        assert_eq!(position(&layout, Vec2::ZERO, ring, false, &odf, 0, Layout::Quad), Some(R::new(22., 43., 8., 4.)));
        assert_eq!(position(&layout, Vec2::ZERO, ring, true, &odf, 0, Layout::Quad), None);
        assert_eq!(position(&layout, Vec2::ZERO, ring, false, &odf, 2, Layout::Quad), Some(R::new(72., 94., 152., 10.)));
    }

    /// A picture whose arc reaches beyond the edge strip keeps the cut of the original: the ring samples the strip
    /// alone and stretches it over the unit's own rectangle, whatever the size of the graphic area.
    #[test]
    fn quad_pictures_are_cut_to_their_edge_strips() {
        use sta_content::gui_cfg::{GuiLayout, Rect as CfgRect};
        let mut cfg = GuiLayout { canvas: (1600, 1200), ..default() };
        cfg.rects.insert("infoSingleDirectionalShieldsGraphicArea".into(), CfgRect { x: 10, y: 20, w: 400, h: 128 });
        let layout = StockLayout::new(&cfg, Vec2::new(1600., 1200.));
        let mut def = sta_content::UnitDef::new("probe", "starbase");
        def.shield_facings = Some([Fixed::ONE; 4]);
        def.raw = sta_odf::resolve("probe.odf", &mut |_| Some("forwardShieldPos = 50 40 90 24\naftShieldPos = 50 150 90 24\nportShieldPos = 30 60 24 90\nstarboardShieldPos = 140 60 24 90".into())).unwrap().into();
        let mut world = World::new();
        let root = world.spawn_empty().id();
        spawn(&mut world.commands(), root, &layout, Vec2::ZERO, false, EntityId(1), &def);
        world.flush();
        let strips = [[26., 0., 76., 20.], [108., 26., 20., 76.], [26., 108., 76., 20.], [0., 26., 20., 76.]];
        let places = [R::new(60., 60., 90., 24.), R::new(150., 80., 24., 90.), R::new(60., 170., 90., 24.), R::new(40., 80., 24., 90.)];
        let segments: Vec<_> = world.query::<&Segment>().iter(&world).map(|s| (s.slot, s.track, s.fill, s.area)).collect();
        assert_eq!(segments.len(), 4);
        for (slot, track, fill, area) in segments {
            assert_eq!(area, places[slot]);
            let [x, y, w, h] = strips[slot];
            let strip = Rect::new(x / 128., y / 128., (x + w) / 128., (y + h) / 128.);
            for id in [track, fill] {
                assert_eq!(world.get::<GuiImage>(id).unwrap().region, Some(strip), "slot {slot}");
            }
        }
    }

    #[test]
    fn rotated_odf_rectangles_use_physical_slots_and_centre_the_fill() {
        let left = R::new(0., 20., 10., 60.);
        let top = R::new(20., 0., 60., 10.);
        let right = R::new(90., 20., 10., 60.);
        let bottom = R::new(20., 90., 60., 10.);
        assert_eq!(destinations([left, top, right, bottom].map(Some)), Some([1, 2, 3, 0]));
        assert_eq!(destinations([Some(left), None, Some(right), Some(bottom)]), None);
        assert_eq!(destinations([Some(left); 4]), None);
        assert_eq!(inset(left, false, 0.5), Vec2::new(0., 15.));
        assert_eq!(inset(top, true, 0.25), Vec2::new(22.5, 0.));
        assert_eq!(Policy::read(None).source, None);
    }

    #[test]
    fn sector_geometry_uses_capacity_and_skips_inactive_overrides() {
        let layout = StockLayout::new(&sta_content::gui_cfg::GuiLayout::default(), Vec2::new(800., 600.));
        let odf = sta_odf::resolve("probe.odf", &mut |_| Some("aftShieldPos = 0 0 8 4".into())).unwrap();
        let ring = R::new(4., 8., 256., 128.);
        for (caps, count) in [
            ([1, 1, 1, 1], 4), ([1, 0, 1, 1], 3), ([0, 1, 1, 1], 3),
            ([1, 1, 0, 0], 2), ([0, 0, 1, 1], 2),
        ] {
            let kind = Layout::of(caps.map(Fixed::from_int));
            let rects = std::array::from_fn(|i| position(&layout, Vec2::ZERO, ring, false, &odf, i, kind));
            assert_eq!(rects.iter().flatten().count(), count);
            if count < 4 { assert!(destinations(rects).is_none()); }
            for (i, face) in [0, 3, 1, 2].into_iter().enumerate() {
                assert_eq!(rects[i].is_some(), caps[face] > 0);
            }
            if kind == Layout::TriFront {
                assert_eq!(rects[0], Some(R::new(24., 8., 216., 64.)));
                assert_eq!(rects[1], Some(R::new(116., 56., 144., 80.)));
            }
        }
    }

    #[test]
    fn sector_tracks_expose_live_localized_strength_even_when_depleted() {
        use sta_content::gui_cfg::{GuiLayout, Rect};
        use sta_sim::WorldSource;
        use std::sync::Arc;
        let mut layout = GuiLayout { canvas: (128, 128), ..default() };
        layout.rects.insert("infoSingleDirectionalShieldsGraphicArea".into(), Rect { x: 0, y: 0, w: 128, h: 128 });
        let layout = StockLayout::new(&layout, Vec2::splat(128.));
        let mut def = sta_content::UnitDef::new("probe", "craft");
        let db = sta_content::ContentDb::builder().unit(def.clone()).build().unwrap();
        for caps in [[1,1,1,1], [1,0,1,1], [0,1,1,1], [1,1,0,0], [0,0,1,1]] {
            let mut view = sta_sim::fake::ScriptedSource::from_json5(
                r#"{units:[{id:1,def:"probe",owner:0,hull:100,rails:[{at:0,pos:{x:0,y:0,z:0}}]}]}"#, &db,
            ).unwrap().view();
            let maxima = std::array::from_fn(|i| Fixed::from_int(caps[i] * (10 + i as i32)));
            def.shield_facings = Some(maxima);
            Arc::make_mut(&mut view).units[0].shields = maxima.map(|cap| [Fixed::ZERO, cap]);
            let mut app = App::new();
            app.insert_resource(HudFeed { view, ..default() }).add_systems(Update, update);
            let root = app.world_mut().spawn_empty().id();
            spawn(&mut app.world_mut().commands(), root, &layout, Vec2::ZERO, false, EntityId(1), &def);
            app.world_mut().flush();
            app.update();
            let tracks: Vec<_> = app.world_mut().query::<&Segment>().iter(app.world()).map(|s| (s.track, s.original)).collect();
            assert_eq!(tracks.len(), caps.iter().sum::<i32>() as usize);
            for &(entity, face) in &tracks {
                let pick = app.world().get::<Pickable>(entity).unwrap();
                assert!(pick.is_hoverable && !pick.should_block_lower);
                let tip = app.world().get::<Tooltip>(entity).unwrap();
                assert_eq!(tip.short, format!("{}: 0 / {}", FACES[face], 10 + face));
                assert_eq!(tip.text_at(0.), None);
                assert_eq!(tip.text_at(60.), tip.verbose.as_deref());
            }
            app.insert_resource(crate::shared::i18n::Strings::from_game("test", r#"
                "GUI_SD_DIRSHIELD_FORWARD_TOOLTIP", "Bug"
                "GUI_SD_DIRSHIELD_FORWARD_VTOOLTIP", "Vorderer Schild"
                "GUI_SD_DIRSHIELD_STRENGTH", "Stärke"
            "#));
            app.update();
            if let Some(&(entity, _)) = tracks.iter().find(|t| t.1 == 0) {
                assert_eq!(app.world().get::<Tooltip>(entity).unwrap().short, "Bug: 0 / 10");
                Arc::make_mut(&mut app.world_mut().resource_mut::<HudFeed>().view).units[0].shields[0][0] = Fixed::from_int(7);
                app.update();
                let tip = app.world().get::<Tooltip>(entity).unwrap();
                assert_eq!(tip.short, "Bug: 7 / 10");
                assert_eq!(tip.text_at(60.), Some("Vorderer Schild\nStärke: 7 / 10"));
            }

            // Drive the same pointer observers as the live HUD on the actual track.
            use bevy::picking::{backend::HitData, events::{Pointer, PointerEnter, PointerLeave}, pointer::{Location, PointerId}};
            use crate::ui::notices::{NoticePlugin, TipHover};
            NoticePlugin.build(&mut app);
            let entity = tracks[0].0;
            let pointer = Pointer::new(PointerId::Mouse, Location {
                target: bevy::camera::NormalizedRenderTarget::None { width: 128, height: 128 },
                position: Vec2::ZERO,
            });
            let hit = HitData::new(root, 0.0, None, None);
            app.world_mut().trigger(PointerEnter { entity, pointer: pointer.clone(), hit: hit.clone(), is_in_bounds: true });
            assert_eq!(app.world().resource::<TipHover>().target, Some(entity));
            app.world_mut().trigger(PointerLeave { entity, pointer, hit, was_in_bounds: true });
            assert_eq!(app.world().resource::<TipHover>().target, None);
        }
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

#[cfg(test)]
#[path = "shield_ring_gpu.rs"]
mod gpu;
