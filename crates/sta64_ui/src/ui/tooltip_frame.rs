//! The help button's tooltip modes and the fixed tooltip frame (Armada II engine family).
//!
//! Rules, read from the Armada II executable (static; Fleet Operations 3.x and Roots run the same
//! executable, whose hook is not checked; Armada I has neither the mode nor the frame):
//! - The tooltip has three modes ([`TooltipMode`]). The button panel's help button steps through them
//!   in turn, wrapping: at the pointer (the default), framed, off.
//!   - **At the pointer:** as [`notices`](super::notices) draws it; the verbose text replaces the short one.
//!   - **Framed:** the short text stays at the pointer and is never replaced; once the verbose delay has
//!     passed, the verbose text (the short one for a target without verbose text) shows in a fixed frame.
//!   - **Off:** no tooltip at all, of interface elements or of units.
//! - The frame is laid out from the HUD cfg (read from data): `frameLocation` (its x and y only) is the
//!   frame's anchor; `tooltipFrameBottomRect_0/_1`, `tooltipFrameTopRect_0/_1`, `tooltipFrameLeftRect`
//!   and `tooltipFrameRightRect` place the race sheet's six frame pictures, relative to the anchor. All in
//!   the HUD's 1600 x 1200 virtual units, as the tooltip box ([`stock_tooltip`](super::stock_tooltip)).
//!   - The text (the default stock font role, in `tooltipTextColor`) wraps at [`FRAME_WRAP_UNITS`].
//!   - The side pieces stack upward from the anchor, one pair per left piece's height, as many as the
//!     text's height plus [`FRAME_TEXT_PAD`] needs (rounded up). Left and right pieces are drawn at their
//!     rect's x and width and the left piece's height; their rect's y is not used.
//!   - The two bottom pieces sit at their rects below the anchor; the two top pieces above the side stack,
//!     each as high as the first bottom piece.
//!   - A black rectangle at half opacity spans from the anchor's x to the right piece's x, over the side
//!     stack's height, behind the text and the frame pictures.
//!   - The text is placed by the tooltip's own placement rule, as if the pointer were at the left piece's
//!     right edge plus [`FRAME_TEXT_INSET`] and [`FRAME_TEXT_RISE`] above the first bottom piece's height
//!     over the anchor, its bottom there (so the rule's step below the pointer brings it down onto the stack).
//!   - Draw order: the black rectangle, the text, then the frame pictures over them.
//!
//! The mode is the player's: the original keeps it in the player's profile (read from the executable,
//! static), STA64 in its settings file (`tooltip_mode`, [`settings`](super::settings)).
//!
//! INTERIM, marked where they apply:
//! - The frame is drawn where the stock tooltip box is ([`stock_tip`]). Elsewhere (a look on another
//!   engine's install, a font that lacks a character) the framed mode keeps the verbose text at the pointer,
//!   as the pointer mode does; the off mode applies there as well.
//! - A cfg whose canvas is not 1600 x 1200 has its frame keys scaled into the virtual units with the
//!   other keys of the sheet; how the original reads them on such a sheet is not established.

use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use crate::render::gui_sprites::GuiImage;
use crate::shared::ui_profile::UiProfile;
use crate::render::sprite_font::{SpriteFonts, SpriteTextStyle, sprite_text_styled, stock_tip};
use crate::render::stock_font::{STOCK_SPACE, StockRole, StockTextCanvas};
use super::stock_tooltip::{TIP_TEXT_SHIFT, measure_wrapped, tooltip_place};
use super::theme::Theme;

/// The width the frame's text wraps at, in virtual units. Read from the executable, static.
pub const FRAME_WRAP_UNITS: f32 = 290.0;
/// Space added to the text's height before the side stack is counted, in virtual units. Static.
pub const FRAME_TEXT_PAD: f32 = 8.0;
/// The text's left beyond the left piece's width, in virtual units. Static.
pub const FRAME_TEXT_INSET: f32 = 8.0;
/// How far above the anchor, beyond the first bottom piece's height, the text's placement starts, in
/// virtual units. Static.
pub const FRAME_TEXT_RISE: f32 = 45.0;
/// The opacity of the black rectangle behind the text. Static.
pub const FRAME_SHADE_ALPHA: f32 = 0.5;

/// The race sheet's frame pictures: fixed lookup names of the Armada II engine's cursor interface (read
/// from the executable, static); the install's sprite table defines them, a mod may define its own.
const TOP: &str = "tooltipFrameTop";
const BOTTOM: &str = "tooltipFrameBottom";
const LEFT: &str = "tooltipFrameLeft";
const RIGHT: &str = "tooltipFrameRight";

/// What the tooltip shows, chosen with the help button.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TooltipMode {
    /// At the pointer, the verbose text replacing the short one.
    #[default]
    Pointer,
    /// The short text at the pointer, the verbose text in the fixed frame.
    Framed,
    /// No tooltips.
    Off,
}

impl TooltipMode {
    /// The mode's word in the settings file.
    pub const fn key(self) -> &'static str {
        match self {
            TooltipMode::Pointer => "pointer",
            TooltipMode::Framed => "framed",
            TooltipMode::Off => "off",
        }
    }

    pub fn from_key(key: &str) -> Option<TooltipMode> {
        [TooltipMode::Pointer, TooltipMode::Framed, TooltipMode::Off].into_iter().find(|mode| mode.key().eq_ignore_ascii_case(key.trim()))
    }

    /// The help button's step: pointer, framed, off, and round again.
    pub fn next(self) -> TooltipMode {
        match self {
            TooltipMode::Pointer => TooltipMode::Framed,
            TooltipMode::Framed => TooltipMode::Off,
            TooltipMode::Off => TooltipMode::Pointer,
        }
    }
}

/// The mode in force for a look: the looks with the Armada II engine's button panel follow the help
/// button; Armada I and STA64's own look always show tooltips at the pointer.
pub fn mode_for(look: Option<&UiProfile>, mode: TooltipMode) -> TooltipMode {
    match look {
        Some(UiProfile::Armada2 | UiProfile::FleetOps) => mode,
        _ => TooltipMode::Pointer,
    }
}

/// The frame's keys, in virtual units: the anchor and the six pieces' rects relative to it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameKeys {
    pub anchor: Vec2,
    pub top: [Rect; 2],
    pub bottom: [Rect; 2],
    pub left: Rect,
    pub right: Rect,
}

impl FrameKeys {
    /// The keys of a layout, `None` when any is missing or a piece's height the frame counts with is not
    /// positive (no frame is drawn then).
    pub fn from_layout(cfg: &sta_content::GuiLayout) -> Option<FrameKeys> {
        let to_units = Vec2::new(STOCK_SPACE.x / cfg.canvas.0.max(1) as f32, STOCK_SPACE.y / cfg.canvas.1.max(1) as f32);
        let rect = |key: &str| {
            cfg.rects.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, r)| {
                let min = Vec2::new(r.x as f32, r.y as f32) * to_units;
                Rect::from_corners(min, min + Vec2::new(r.w as f32, r.h as f32) * to_units)
            })
        };
        let keys = FrameKeys {
            anchor: rect("frameLocation")?.min,
            top: [rect("tooltipFrameTopRect_0")?, rect("tooltipFrameTopRect_1")?],
            bottom: [rect("tooltipFrameBottomRect_0")?, rect("tooltipFrameBottomRect_1")?],
            left: rect("tooltipFrameLeftRect")?,
            right: rect("tooltipFrameRightRect")?,
        };
        (keys.left.height() > 0.0 && keys.bottom[0].height() > 0.0).then_some(keys)
    }
}

/// One frame picture: its sprite, the sprite's frame number (`<name>.<n>`) and its rectangle.
#[derive(Clone, Debug, PartialEq)]
pub struct FramePiece {
    pub sprite: &'static str,
    pub frame: usize,
    pub rect: Rect,
}

/// The frame laid out for one text, in virtual units.
#[derive(Clone, Debug, PartialEq)]
pub struct FrameShape {
    /// The black rectangle behind the text.
    pub shade: Rect,
    /// The text block's top left.
    pub text: Vec2,
    /// The pictures in draw order: bottom, the side pairs from the anchor upward, top.
    pub pieces: Vec<FramePiece>,
}

/// The frame around a text block `block` (virtual units) at `per_unit` physical px per virtual unit.
pub fn frame_shape(k: &FrameKeys, block: Vec2, per_unit: Vec2) -> FrameShape {
    let a = k.anchor;
    let height = block.y.trunc();
    let side = k.left.height();
    let rim = k.bottom[0].height();
    let pairs = ((height + FRAME_TEXT_PAD) / side).ceil().max(1.0) as usize;
    let stack = pairs as f32 * side;
    let at = |x: f32, y: f32, w: f32, h: f32| Rect::from_corners(Vec2::new(x, y), Vec2::new(x + w, y + h));
    let mut pieces = Vec::with_capacity(4 + 2 * pairs);
    for (frame, b) in k.bottom.iter().enumerate() {
        pieces.push(FramePiece { sprite: BOTTOM, frame, rect: at(a.x + b.min.x, a.y + b.min.y, b.width(), rim) });
    }
    for i in 1..=pairs {
        let y = a.y - i as f32 * side;
        pieces.push(FramePiece { sprite: LEFT, frame: 0, rect: at(a.x + k.left.min.x, y, k.left.width(), side) });
        pieces.push(FramePiece { sprite: RIGHT, frame: 0, rect: at(a.x + k.right.min.x, y, k.right.width(), side) });
    }
    for (frame, t) in k.top.iter().enumerate() {
        pieces.push(FramePiece { sprite: TOP, frame, rect: at(a.x + t.min.x, a.y + t.min.y - (stack + rim), t.width(), rim) });
    }
    // The placement rule's pointer: whole units, as the engine passes them; its y is the text's bottom,
    // the block's height taken off and truncated again.
    let pointer = Vec2::new((a.x + k.left.width() + FRAME_TEXT_INSET).trunc(), ((a.y - rim - FRAME_TEXT_RISE).trunc() - block.y).trunc());
    let text = tooltip_place(pointer, block, per_unit).text;
    FrameShape { shade: at(a.x, a.y - stack, k.right.min.x, stack), text, pieces }
}

/// The text the frame shows this frame (set with the pointer's tooltip) and its underlined characters.
#[derive(Resource, Default, Clone, Debug, PartialEq)]
pub struct TipFrameText {
    pub text: Option<String>,
    pub marks: Vec<usize>,
}

/// The frame's root: covers the window, holds the shade, the text and the pictures.
#[derive(Component)]
pub(crate) struct TipFrameRoot;

pub(crate) fn spawn_root(mut commands: Commands) {
    commands.spawn((
        TipFrameRoot,
        Pickable::IGNORE,
        GlobalZIndex(999),
        Node { display: Display::None, position_type: PositionType::Absolute, width: Val::Percent(100.0), height: Val::Percent(100.0), ..default() },
    ));
}

/// What was last drawn: the frame is rebuilt only when this changes.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Drawn {
    text: String,
    marks: Vec<usize>,
    colour: [u32; 4],
    shade: [i32; 4],
    pen: [i32; 2],
    wrap_bits: u32,
    pieces: Vec<(&'static str, usize, [i32; 4])>,
}

/// Draw the frame for [`TipFrameText`], or hide it.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn draw_frame(
    mut commands: Commands,
    shown: Res<TipFrameText>,
    (canvas, fonts, profile, hud): (Option<Res<StockTextCanvas>>, Option<Res<SpriteFonts>>, Option<Res<UiProfile>>, Option<Res<super::hud::HudConfig>>),
    theme: Res<Theme>,
    ui_scale: Option<Res<UiScale>>,
    window: Query<&Window, With<PrimaryWindow>>,
    mut root: Single<(Entity, &mut Node), With<TipFrameRoot>>,
    mut last: Local<Option<Drawn>>,
) {
    let gui = hud.as_deref().and_then(|h| h.gui.as_ref());
    let scale_factor = window.single().ok().map_or(1.0, |w| w.scale_factor());
    let px = (ui_scale.map_or(1.0, |u| u.0) * scale_factor).max(0.1);
    let want = (|| {
        let text = shown.text.as_deref().filter(|t| !t.is_empty())?;
        if !stock_tip(profile.as_deref(), fonts.as_deref(), canvas.as_deref()) {
            return None;
        }
        let keys = FrameKeys::from_layout(gui?)?;
        let stock = canvas.as_deref()?.0?;
        let block = measure_wrapped(fonts.as_deref()?, canvas.as_deref()?, px, text, FRAME_WRAP_UNITS)?;
        let per_unit = stock.hud * px / STOCK_SPACE;
        let origin = stock.origin() * px;
        let shape = frame_shape(&keys, block / per_unit, per_unit);
        let edges = |r: Rect| {
            let min = (origin + r.min * per_unit).round();
            let max = (origin + r.max * per_unit).round();
            [min.x as i32, min.y as i32, (max.x - min.x) as i32, (max.y - min.y) as i32]
        };
        let pen = (origin + shape.text * per_unit).round() + TIP_TEXT_SHIFT;
        let colour = super::notices::tip_colours(gui, true, &theme).1.to_srgba().to_f32_array().map(f32::to_bits);
        Some(Drawn {
            text: text.to_owned(),
            marks: shown.marks.clone(),
            colour,
            shade: edges(shape.shade),
            pen: [pen.x as i32, pen.y as i32],
            wrap_bits: (FRAME_WRAP_UNITS * stock.hud.x / STOCK_SPACE.x).to_bits(),
            pieces: shape.pieces.iter().map(|p| (p.sprite, p.frame, edges(p.rect))).collect(),
        })
    })();
    let entity = root.0;
    let display = if want.is_some() { Display::Flex } else { Display::None };
    if root.1.display != display {
        root.1.display = display;
    }
    if *last == want {
        return;
    }
    commands.entity(entity).despawn_children();
    last.clone_from(&want);
    let Some(d) = want else { return };
    let logical = |v: i32| Val::Px(v as f32 / px);
    let at = |r: [i32; 4]| Node { position_type: PositionType::Absolute, left: logical(r[0]), top: logical(r[1]), width: logical(r[2]), height: logical(r[3]), ..default() };
    commands.entity(entity).with_children(|p| {
        p.spawn((at(d.shade), Pickable::IGNORE, BackgroundColor(Color::BLACK.with_alpha(FRAME_SHADE_ALPHA))));
        let colour = Color::srgba(f32::from_bits(d.colour[0]), f32::from_bits(d.colour[1]), f32::from_bits(d.colour[2]), f32::from_bits(d.colour[3]));
        let style = SpriteTextStyle { tint_all: true, underline: d.marks.clone(), ..SpriteTextStyle::default().stock_role(StockRole::Default).wrapped(f32::from_bits(d.wrap_bits)) };
        p.spawn((
            Node { position_type: PositionType::Absolute, left: logical(d.pen[0]), top: logical(d.pen[1]), ..default() },
            Pickable::IGNORE,
            children![(TipFrameWords, sprite_text_styled(d.text.clone(), theme.small_size, colour, style))],
        ));
        for (sprite, frame, r) in &d.pieces {
            p.spawn((at(*r), Pickable::IGNORE, GuiImage::new(*sprite).with_frame(*frame)));
        }
    });
}

/// The frame's text node.
#[derive(Component)]
pub(crate) struct TipFrameWords;

#[cfg(test)]
pub(crate) mod tests;
