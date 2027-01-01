//! Dropdown select (faction, colour, team, map size): a closed field showing the
//! choice that opens a list over everything below it. The list is a root UI node that
//! only points back at its field ([`DropdownPopup::owner`]), so an ancestor of the
//! field that clips (`Overflow`, a scrolling page) cannot clip it. It is placed from
//! the field's laid-out rectangle each frame, drawn on a global z layer, and closes on a
//! choice, on Escape and on a press outside the field and its list.
//!
//! The list shows every option while they fit the window: below the field, else above it,
//! else moved up over it. Only a list taller than the window scrolls; it then has a scroll
//! bar and also answers the wheel and the keyboard.
//!
//! Mouse: press the field to open, press a row to choose. Keyboard (field focused):
//! Up/Down change the choice while closed; Enter or Space opens; open, Up/Down/Home/End
//! move the highlight, Enter or Space chooses, Escape closes.

use bevy::picking::Pickable;
use bevy::picking::pointer::{PointerId, PointerLocation};
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use bevy::ui::{ComputedUiRenderTargetInfo, ComputedUiTargetCamera, IgnoreScroll, RelativeCursorPosition, UiTargetCamera};
use bevy::window::PrimaryWindow;

use super::focus::{KitKey, is_within};
use super::scroll::{ScrollArea, scroll_to_row};
use super::{Focusable, Theme, WidgetState, kit_text};
use crate::render::sprite_font::SpriteText;
use crate::ui::theme::{row_colour, state_colour};

/// Space kept between an open list and its field, and the window's edges (logical px).
const GAP: f32 = 2.0;
/// The list's own border, both sides together.
const BORDER: f32 = 2.0;
/// The scroll bar's width and its thumb's least height.
const BAR_W: f32 = 10.0;
const THUMB_MIN: f32 = 16.0;

#[derive(Component, Debug, Clone)]
pub struct Dropdown {
    pub options: Vec<String>,
    pub selected: usize,
    pub open: bool,
    /// The row Enter would choose while open.
    pub highlight: usize,
    /// Where the pointer was when the list opened or a key last moved the highlight.
    /// Until it moves, the row under it does not take the highlight.
    pub pointer_held: Option<Vec2>,
}

/// Optional mounted artwork for a field and the rows of its open list.
#[derive(Component, Clone, Debug, Default, PartialEq, Eq)]
pub struct DropdownSkin {
    pub closed: [Option<Handle<Image>>; 3],
    pub row: Option<Handle<Image>>,
    pub highlighted_row: Option<Handle<Image>>,
    pub embedded_arrow: bool,
}

/// Marks the image owned by the dropdown painter.
#[derive(Component)]
pub(super) struct DropdownSkinImage;

impl Dropdown {
    pub fn value(&self) -> Option<&str> {
        self.options.get(self.selected).map(String::as_str)
    }
}

/// The choice changed.
#[derive(Message, Debug, Clone, Copy)]
pub struct DropdownChanged {
    pub entity: Entity,
    pub index: usize,
}

#[derive(Component, Debug, Clone, Copy)]
pub(super) struct DropdownLabel;
#[derive(Component, Debug, Clone, Copy)]
pub(super) struct DropdownArrow;
/// The open list. `owner` is its field (the list is not a child of it); `count` is
/// how many rows it was built with.
#[derive(Component, Debug, Clone, Copy)]
pub struct DropdownPopup {
    pub owner: Entity,
    pub count: usize,
    /// Hash of the option texts it shows, to rebuild the list when they change.
    pub signature: u64,
}

fn signature(options: &[String]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    options.hash(&mut h);
    h.finish()
}
#[derive(Component, Debug, Clone, Copy)]
pub struct DropdownOption(pub usize);
/// The scroll bar of a list taller than the window: a child of the list, there only then.
#[derive(Component, Debug, Clone, Copy, Default)]
pub(super) struct DropdownScrollBar {
    /// Pressed, and the mouse button not released since: the pointer may leave the bar.
    pub held: bool,
}
#[derive(Component, Debug, Clone, Copy)]
pub(super) struct DropdownScrollThumb;

fn row_h(theme: &Theme) -> f32 {
    theme.list_row_h.max(theme.small_size + 8.0)
}

/// A dropdown `w` wide over `options`, showing `selected`.
pub fn dropdown<'a>(theme: &'a Theme, options: &[&str], selected: usize, w: f32) -> impl Bundle + use<'a> {
    let selected = selected.min(options.len().saturating_sub(1));
    let shown = options.get(selected).copied().unwrap_or("").to_owned();
    let r = theme.corners.min(theme.button_h / 2.0);
    (
        Dropdown { options: options.iter().map(|s| (*s).to_owned()).collect(), selected, open: false, highlight: selected, pointer_held: None },
        Focusable,
        WidgetState::Normal,
        Node {
            width: Val::Px(w),
            height: Val::Px(theme.button_h),
            padding: UiRect::horizontal(Val::Px(theme.pad)),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::SpaceBetween,
            border: UiRect::all(Val::Px(1.0)),
            border_radius: BorderRadius::px(r, r, r, r),
            ..default()
        },
        BackgroundColor(theme.button),
        BorderColor::all(theme.accent2),
        children![
            (DropdownLabel, kit_text(theme, shown, theme.text_size, theme.kit_text_on)),
            (
                DropdownArrow,
                Pickable::IGNORE,
                Node {
                    width: Val::Px(8.0),
                    height: Val::Px(8.0),
                    border: UiRect { right: Val::Px(2.0), bottom: Val::Px(2.0), ..default() },
                    margin: UiRect::bottom(Val::Px(4.0)),
                    ..default()
                },
                BorderColor::all(theme.kit_text_on),
                UiTransform::from_rotation(Rot2::degrees(45.0)),
            ),
        ],
    )
}

/// Where the mouse pointer is on its target, if there is one.
fn pointer_at(w: &mut World) -> Option<Vec2> {
    let mut pointers = w.query::<(&PointerId, &PointerLocation)>();
    pointers.iter(w).find(|(id, _)| **id == PointerId::Mouse).and_then(|(_, at)| at.location.as_ref()).map(|at| at.position)
}

/// Open or close a field by hand (the click uses this).
pub(crate) fn set_open(w: &mut World, e: Entity, open: bool) {
    let at = pointer_at(w);
    if let Some(mut d) = w.get_mut::<Dropdown>(e)
        && d.open != open
    {
        d.open = open;
        if open {
            d.highlight = d.selected;
            d.pointer_held = at;
        }
    }
}

pub(crate) fn close(w: &mut World, e: Entity) {
    set_open(w, e, false);
}

/// Choose row `index`: set it, close, report a change.
pub(crate) fn choose(w: &mut World, e: Entity, index: usize) {
    let Some(mut d) = w.get_mut::<Dropdown>(e) else { return };
    if index >= d.options.len() {
        return;
    }
    let changed = d.selected != index;
    d.selected = index;
    d.highlight = index;
    d.open = false;
    if changed {
        w.write_message(DropdownChanged { entity: e, index });
    }
}

/// Click on a field or on one of its rows.
pub(super) fn click(w: &mut World, e: Entity) {
    if w.get::<WidgetState>(e) == Some(&WidgetState::Disabled) {
        return;
    }
    if let Some(&DropdownOption(i)) = w.get::<DropdownOption>(e) {
        let owner = w.get::<ChildOf>(e).and_then(|p| w.get::<DropdownPopup>(p.parent())).map(|p| p.owner);
        if let Some(owner) = owner {
            choose(w, owner, i);
        }
    } else if let Some(d) = w.get::<Dropdown>(e) {
        let open = !d.open;
        set_open(w, e, open);
    }
}

/// The field whose list `e` is in (or is), if it is in one.
pub fn popup_of(w: &World, mut e: Entity) -> Option<Entity> {
    loop {
        if let Some(p) = w.get::<DropdownPopup>(e) {
            return Some(p.owner);
        }
        e = w.get::<ChildOf>(e)?.parent();
    }
}

/// A press at `hits` (what is under the pointer): every open dropdown the press is
/// not inside closes.
pub(crate) fn dismiss_outside(w: &mut World, hits: &[Entity]) {
    let open: Vec<Entity> = w.query::<(Entity, &Dropdown)>().iter(w).filter(|(_, d)| d.open).map(|(e, _)| e).collect();
    for d in open {
        if !hits.iter().any(|h| is_within(w, *h, d) || popup_of(w, *h) == Some(d)) {
            close(w, d);
        }
    }
}

pub(crate) fn key(w: &mut World, e: Entity, k: &KitKey) {
    let Some(d) = w.get::<Dropdown>(e).cloned() else { return };
    let n = d.options.len();
    if n == 0 {
        return;
    }
    let activate = matches!(k.code, KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space);
    if d.open {
        let mut lists = w.query::<(&DropdownPopup, &ScrollArea)>();
        let page = lists.iter(w).find(|(list, _)| list.owner == e).map_or(1, |(_, area)| area.rows);
        let to = match k.code {
            KeyCode::ArrowDown => Some((d.highlight + 1).min(n - 1)),
            KeyCode::ArrowUp => Some(d.highlight.saturating_sub(1)),
            KeyCode::Home => Some(0),
            KeyCode::End => Some(n - 1),
            KeyCode::PageDown => Some((d.highlight + page).min(n - 1)),
            KeyCode::PageUp => Some(d.highlight.saturating_sub(page)),
            _ => None,
        };
        if let Some(to) = to {
            let at = pointer_at(w);
            let mut d = w.get_mut::<Dropdown>(e).unwrap();
            d.highlight = to;
            d.pointer_held = at;
        } else if activate {
            choose(w, e, d.highlight);
        } else if k.code == KeyCode::Escape {
            close(w, e);
        }
    } else if activate {
        set_open(w, e, true);
    } else {
        let to = match k.code {
            KeyCode::ArrowDown => (d.selected + 1).min(n - 1),
            KeyCode::ArrowUp => d.selected.saturating_sub(1),
            _ => return,
        };
        choose(w, e, to);
    }
}

/// Keep the field's label, its list and the list's scroll in step with the component.
#[allow(clippy::type_complexity)]
pub(super) fn sync(
    mut commands: Commands,
    theme: Res<Theme>,
    changed: Query<(Entity, &Dropdown, &Children), Changed<Dropdown>>,
    popups: Query<(Entity, &DropdownPopup, &ScrollArea)>,
    mut labels: Query<&mut SpriteText, With<DropdownLabel>>,
    mut scrolls: Query<(&ScrollArea, &mut ScrollPosition)>,
) {
    for (e, d, kids) in &changed {
        for kid in kids.iter() {
            if let Ok(mut t) = labels.get_mut(kid) {
                let shown = d.value().unwrap_or("");
                if t.text != shown {
                    t.text = shown.to_owned();
                }
            }
        }
        let popup = popups.iter().find(|(_, pop, _)| pop.owner == e);
        match (d.open, popup) {
            (true, None) => spawn_popup(&mut commands, &theme, e, d),
            (true, Some((p, pop, _))) if pop.count != d.options.len() || pop.signature != signature(&d.options) => {
                commands.entity(p).despawn();
                spawn_popup(&mut commands, &theme, e, d);
            }
            (true, Some((p, ..))) => {
                if let Ok((area, mut pos)) = scrolls.get_mut(p) {
                    scroll_to_row(area, &mut pos, d.highlight);
                }
            }
            (false, Some((p, ..))) => commands.entity(p).despawn(),
            (false, None) => {}
        }
    }
}

fn spawn_popup(commands: &mut Commands, theme: &Theme, owner: Entity, d: &Dropdown) {
    // `place_popups` cuts this to what the window holds.
    let rows = d.options.len().max(1);
    let h = row_h(theme);
    let area = ScrollArea { row_h: h, rows, count: d.options.len() };
    let mut pos = ScrollPosition::default();
    scroll_to_row(&area, &mut pos, d.highlight);
    let popup = commands
        .spawn((
            DropdownPopup { owner, count: d.options.len(), signature: signature(&d.options) },
            // Hidden until `place_popups` has the field's rectangle and the list's size.
            Visibility::Hidden,
            area,
            pos,
            GlobalZIndex(1000),
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(0.0),
                top: Val::Px(0.0),
                width: Val::Px(0.0),
                min_width: Val::Px(0.0),
                height: Val::Px(h * rows as f32 + BORDER),
                flex_direction: FlexDirection::Column,
                overflow: Overflow::scroll_y(),
                border: UiRect::all(Val::Px(1.0)),
                ..default()
            },
            BackgroundColor(theme.panel),
            BorderColor::all(theme.accent2),
        ))
        .id();
    for (i, s) in d.options.iter().enumerate() {
        commands.spawn((
            DropdownOption(i),
            WidgetState::Normal,
            Node {
                height: Val::Px(h),
                flex_shrink: 0.0,
                padding: UiRect::horizontal(Val::Px(theme.pad)),
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(Color::NONE),
            ChildOf(popup),
            children![(DropdownLabel, kit_text(theme, s.clone(), theme.text_size, theme.text))],
        ));
    }
}

/// The pointer moving onto a row highlights it. A row that comes under a resting pointer
/// (the list opened there, or a key scrolled it) does not.
pub(super) fn hover_highlight(
    rows: Query<(&DropdownOption, Ref<WidgetState>, &ChildOf)>,
    popups: Query<&DropdownPopup>,
    pointers: Query<(&PointerId, &PointerLocation)>,
    bars: Query<&DropdownScrollBar>,
    mut dropdowns: Query<&mut Dropdown>,
) {
    // Dragging the bar crosses rows without choosing among them.
    if bars.iter().any(|bar| bar.held) {
        return;
    }
    let at = pointers.iter().find(|(id, _)| **id == PointerId::Mouse).and_then(|(_, at)| at.location.as_ref()).map(|at| at.position);
    for (DropdownOption(i), state, parent) in &rows {
        if *state != WidgetState::Hovered {
            continue;
        }
        let Ok(popup) = popups.get(parent.parent()) else { continue };
        let Ok(mut d) = dropdowns.get_mut(popup.owner) else { continue };
        if d.pointer_held.is_some() {
            if d.pointer_held == at {
                continue;
            }
            d.pointer_held = None;
        } else if !state.is_changed() {
            continue;
        }
        if d.highlight != *i {
            d.highlight = *i;
        }
    }
}

fn paint_skin(
    commands: &mut Commands,
    entity: Entity,
    current: Option<Mut<ImageNode>>,
    supplied: bool,
    wanted: Option<&Handle<Image>>,
) -> bool {
    if current.is_some() && !supplied {
        return false;
    }
    if let Some(wanted) = wanted {
        if let Some(mut node) = current {
            if node.image != *wanted {
                node.image = wanted.clone();
            }
        } else {
            // The widget may be gone when this is applied (a redraw in the same frame): nothing to paint then.
            commands.entity(entity).try_insert((
                DropdownSkinImage,
                ImageNode { image: wanted.clone(), image_mode: bevy::ui::widget::NodeImageMode::Stretch, ..default() },
            ));
        }
        true
    } else {
        if supplied {
            commands.entity(entity).try_remove::<(ImageNode, DropdownSkinImage)>();
        }
        false
    }
}

/// Whether a row picture needs light text: its visible pixels average below [`DARK_ART`]. STA64's own rule (the
/// original's text colour on these rows is not measured): installs and mods bring light and nearly black rows.
fn is_dark_art(image: &Image) -> bool {
    /// Between the mid grey rows of the light button sets, which take dark text, and the dark sets.
    const DARK_ART: f32 = 90.0;
    let Some(pixels) = image.data.as_deref() else { return false };
    let (mut light, mut weight) = (0.0f32, 0.0f32);
    for p in pixels.as_chunks::<4>().0 {
        let alpha = f32::from(p[3]) / 255.0;
        light += alpha * (0.299 * f32::from(p[0]) + 0.587 * f32::from(p[1]) + 0.114 * f32::from(p[2]));
        weight += alpha;
    }
    weight > 0.0 && light / weight < DARK_ART
}

/// Fields and rows take their colours from the state, the highlight and the theme.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub(super) fn paint(
    mut commands: Commands,
    theme: Res<Theme>,
    mut fields: Query<(Entity, &Dropdown, &WidgetState, &Children, &mut BackgroundColor, &mut BorderColor,
        Option<&DropdownSkin>, Option<&mut ImageNode>, Has<DropdownSkinImage>), (Without<DropdownOption>, Without<DropdownArrow>)>,
    mut labels: Query<&mut SpriteText, With<DropdownLabel>>,
    mut arrows: Query<&mut BorderColor, (With<DropdownArrow>, Without<Dropdown>, Without<DropdownPopup>)>,
    mut rows: Query<(Entity, &DropdownOption, &WidgetState, &ChildOf, &Children, &mut BackgroundColor,
        Option<&mut ImageNode>, Has<DropdownSkinImage>), Without<Dropdown>>,
    mut popups: Query<(&DropdownPopup, &mut BackgroundColor, &mut BorderColor), (Without<Dropdown>, Without<DropdownOption>, Without<DropdownArrow>)>,
    owners: Query<(&Dropdown, Option<&DropdownSkin>)>,
    images: Option<Res<Assets<Image>>>,
    mut dark: Local<HashMap<AssetId<Image>, bool>>,
) {
    for (e, d, state, kids, mut bg, mut border, skin, image, supplied) in &mut fields {
        let base = if d.open { WidgetState::Hovered } else { *state };
        let art = skin.and_then(|skin| {
            let index = match state {
                WidgetState::Disabled => return None,
                _ if d.open || *state == WidgetState::Pressed => 2,
                WidgetState::Hovered => 1,
                _ => 0,
            };
            skin.closed[index].as_ref().or(skin.closed[0].as_ref())
        });
        let painted = paint_skin(&mut commands, e, image, supplied, art);
        let want = if painted { Color::NONE } else { state_colour(&theme, base, None) };
        if bg.0 != want {
            bg.0 = want;
        }
        let edge = if painted { Color::NONE } else if d.open { theme.accent } else { theme.accent2 };
        if border.top != edge {
            *border = BorderColor::all(edge);
        }
        let ink = if *state == WidgetState::Disabled { theme.text_off } else { theme.kit_text_on };
        let arrow = if painted && skin.is_some_and(|skin| skin.embedded_arrow) { Color::NONE } else { ink };
        for kid in kids.iter() {
            if let Ok(mut t) = labels.get_mut(kid)
                && t.color != ink
            {
                t.color = ink;
            }
            if let Ok(mut a) = arrows.get_mut(kid)
                && a.top != arrow
            {
                *a = BorderColor::all(arrow);
            }
        }
    }
    for (popup, mut bg, mut edge) in &mut popups {
        let painted = owners.get(popup.owner).is_ok_and(|(_, skin)| skin.is_some_and(|skin| skin.row.is_some()));
        let color = if painted { Color::NONE } else { theme.panel };
        if bg.0 != color {
            bg.0 = color;
        }
        let border = if painted { Color::NONE } else { theme.accent2 };
        if edge.top != border {
            *edge = BorderColor::all(border);
        }
    }
    for (entity, DropdownOption(i), state, parent, kids, mut bg, image, supplied) in &mut rows {
        let Some((d, skin)) = popups.get(parent.parent()).ok().and_then(|(p, ..)| owners.get(p.owner).ok()) else { continue };
        let highlighted = d.highlight == *i;
        let art = skin.and_then(|skin| {
            if highlighted {
                skin.highlighted_row.as_ref().or(skin.row.as_ref())
            } else {
                skin.row.as_ref()
            }
        });
        let painted = paint_skin(&mut commands, entity, image, supplied, art);
        let want = if painted { Color::NONE } else { row_colour(&theme, *state, highlighted, *i) };
        if bg.0 != want {
            bg.0 = want;
        }
        let ink = match art {
            Some(art) if painted => {
                let on_dark = match dark.get(&art.id()) {
                    Some(&known) => known,
                    None => images.as_ref().and_then(|images| images.get(art)).is_some_and(|image| {
                        let is = is_dark_art(image);
                        dark.insert(art.id(), is);
                        is
                    }),
                };
                if on_dark { theme.kit_text_on } else { theme.text_on }
            }
            _ => theme.text,
        };
        for kid in kids.iter() {
            if let Ok(mut text) = labels.get_mut(kid)
                && text.color != ink
            {
                text.color = ink;
            }
        }
    }
}

/// How many of `count` rows a list can show in a window `win_h` logical pixels high.
pub fn fit_rows(count: usize, row_h: f32, win_h: f32) -> usize {
    let room = win_h - 2.0 * GAP - BORDER;
    ((room / row_h).floor().max(1.0) as usize).min(count.max(1))
}

/// Where a list goes, in logical pixels, from its field's physical rectangle
/// (`field_top`, `field_bottom`, `left`, `width`), the list's physical height, the
/// window's physical height and the physical-to-logical factor: below the field, above
/// it when it would leave the window and fits there, else at the window's bottom edge,
/// over the field. Returns `(left, top, width)`.
pub fn popup_place(left: f32, field_top: f32, field_bottom: f32, width: f32, popup_h: f32, win_h: f32, inverse_scale: f32) -> (f32, f32, f32) {
    let gap = GAP / inverse_scale;
    let top = if field_bottom + gap + popup_h <= win_h {
        field_bottom + gap
    } else if field_top - gap - popup_h >= 0.0 {
        field_top - gap - popup_h
    } else {
        (win_h - gap - popup_h).max(0.0)
    };
    // The list's 1 px border frames the field's width (1 px out on each side).
    (left * inverse_scale - 1.0, top * inverse_scale, width * inverse_scale + BORDER)
}

/// The left edge and width of a list at `left`, `width` wide as its field, whose longest entry
/// needs `need`: wide enough for the entry and moved left where it would leave the window, all in
/// logical pixels. STA64's own rule: what the originals do with a long entry is not measured.
pub fn widen(left: f32, width: f32, need: f32, win_w: f32) -> (f32, f32) {
    if need <= width {
        return (left, width);
    }
    let width = need.min(win_w).max(width);
    (left.min(win_w - width).max(0.0), width)
}

/// Keep every open list at its field: remove lists whose field is gone or closed, cut
/// the others to the rows the window holds and put them at the field's laid-out
/// rectangle ([`popup_place`]), as wide as the field or the longest entry ([`widen`]).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn place_popups(
    mut commands: Commands,
    theme: Res<Theme>,
    window: Query<&Window, With<PrimaryWindow>>,
    lists: Query<&Children, With<DropdownPopup>>,
    entries: Query<&Children, With<DropdownOption>>,
    labels: Query<&ComputedNode, With<DropdownLabel>>,
    mut popups: Query<(Entity, &DropdownPopup, &ComputedNode, &mut Node, &mut Visibility, Option<&UiTargetCamera>, &mut ScrollArea, &mut ScrollPosition)>,
    fields: Query<(&Dropdown, &ComputedNode, &UiGlobalTransform, &InheritedVisibility, &ComputedUiTargetCamera, &ComputedUiRenderTargetInfo), Without<DropdownPopup>>,
) {
    for (e, popup, own, mut node, mut vis, target, mut area, mut pos) in &mut popups {
        let Ok((d, field, at, shown, camera, info)) = fields.get(popup.owner) else {
            commands.entity(e).despawn();
            continue;
        };
        if !d.open {
            commands.entity(e).despawn();
            continue;
        }
        // The list draws on the camera its field does (a screen with its own UI camera).
        if let Some(cam) = camera.get()
            && target.map(|t| t.0) != Some(cam)
        {
            commands.entity(e).try_insert(UiTargetCamera(cam));
        }
        // Not laid out yet (first frame), or the field is not displayed: stay invisible.
        if field.size().x <= 0.0 || own.size().y <= 0.0 || !shown.get() {
            if *vis != Visibility::Hidden {
                *vis = Visibility::Hidden;
            }
            continue;
        }
        let size = field.size();
        // The height of the field's own render target (a window, or an image).
        let win_h = match info.physical_size().y {
            0 => window.single().map_or(f32::MAX, |w| w.physical_height() as f32),
            h => h as f32,
        };
        let inverse_scale = field.inverse_scale_factor();
        let rows = fit_rows(area.count, area.row_h, win_h * inverse_scale);
        if area.rows != rows {
            area.rows = rows;
            scroll_to_row(&area, &mut pos, d.highlight);
        }
        let height = area.row_h * rows as f32 + BORDER;
        let (left, top, width) = popup_place(
            at.translation.x - size.x / 2.0,
            at.translation.y - size.y / 2.0,
            at.translation.y + size.y / 2.0,
            size.x,
            height / inverse_scale,
            win_h,
            inverse_scale,
        );
        let longest = lists.get(e).into_iter().flatten()
            .filter_map(|&row| entries.get(row).ok()).flatten()
            .filter_map(|&label| labels.get(label).ok())
            .map(|label| label.size().x).fold(0.0, f32::max);
        let bar = if rows < area.count { BAR_W } else { 0.0 };
        let need = longest * inverse_scale + 2.0 * theme.pad + BORDER + bar;
        let win_w = match info.physical_size().x {
            0 => window.single().map_or(f32::MAX, |w| w.physical_width() as f32),
            w => w as f32,
        };
        let (left, width) = widen(left, width, need, win_w * inverse_scale);
        let (l, t, w, h) = (Val::Px(left), Val::Px(top), Val::Px(width), Val::Px(height));
        if node.left != l || node.top != t || node.width != w || node.height != h {
            node.left = l;
            node.top = t;
            node.width = w;
            node.height = h;
        }
        if *vis != Visibility::Inherited {
            *vis = Visibility::Inherited;
        }
    }
}

/// The scroll bar's thumb for a list: its height, and how far it travels.
fn thumb(area: &ScrollArea) -> (f32, f32) {
    let view = area.rows as f32 * area.row_h;
    let h = (view * area.rows as f32 / area.count.max(1) as f32).max(THUMB_MIN).min(view);
    (h, view - h)
}

/// Give a list that scrolls its bar, keep the thumb at the list's position, and move the
/// list where the bar is pressed or dragged.
#[allow(clippy::type_complexity)]
pub(super) fn scroll_bars(
    mut commands: Commands,
    theme: Res<Theme>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut popups: Query<(Entity, &ScrollArea, &mut ScrollPosition, &Children), With<DropdownPopup>>,
    mut bars: Query<(&mut DropdownScrollBar, &WidgetState, &RelativeCursorPosition, &Children, &mut BackgroundColor)>,
    mut thumbs: Query<&mut Node, With<DropdownScrollThumb>>,
) {
    for (popup, area, mut pos, kids) in &mut popups {
        let bar = kids.iter().find(|kid| bars.contains(*kid));
        let max = area.max_offset();
        let (thumb_h, travel) = thumb(area);
        let top = |y: f32| Val::Px(if max > 0.0 { (y / max).clamp(0.0, 1.0) * travel } else { 0.0 });
        let Some(bar) = bar else {
            if max > 0.0 {
                commands.spawn((
                    DropdownScrollBar::default(),
                    WidgetState::Normal,
                    RelativeCursorPosition::default(),
                    // It stays in place while the rows move.
                    IgnoreScroll(BVec2::TRUE),
                    Node {
                        position_type: PositionType::Absolute,
                        top: Val::Px(0.0),
                        right: Val::Px(0.0),
                        width: Val::Px(BAR_W),
                        height: Val::Px(thumb_h + travel),
                        ..default()
                    },
                    BackgroundColor(theme.track),
                    ChildOf(popup),
                    children![(
                        DropdownScrollThumb,
                        Pickable::IGNORE,
                        Node {
                            position_type: PositionType::Absolute,
                            top: top(pos.0.y),
                            width: Val::Percent(100.0),
                            height: Val::Px(thumb_h),
                            ..default()
                        },
                        BackgroundColor(theme.accent),
                    )],
                ));
            }
            continue;
        };
        if max <= 0.0 {
            commands.entity(bar).despawn();
            continue;
        }
        let Ok((mut grip, state, cursor, thumb_of, mut track)) = bars.get_mut(bar) else { continue };
        // The kit's painter colours every widget as a button; a bar keeps its track.
        if track.0 != theme.track {
            track.0 = theme.track;
        }
        // A touch has no mouse button; it holds the bar while it is pressed.
        let held = *state == WidgetState::Pressed || (grip.held && mouse.pressed(MouseButton::Left));
        if grip.held != held {
            grip.held = held;
        }
        if held
            && travel > 0.0
            && let Some(at) = cursor.normalized
        {
            let y = ((at.y + 0.5) * (thumb_h + travel) - thumb_h / 2.0) / travel;
            let to = y.clamp(0.0, 1.0) * max;
            if pos.0.y != to {
                pos.0.y = to;
            }
        }
        for kid in thumb_of.iter() {
            if let Ok(mut node) = thumbs.get_mut(kid) {
                let (t, h) = (top(pos.0.y), Val::Px(thumb_h));
                if node.top != t || node.height != h {
                    node.top = t;
                    node.height = h;
                }
            }
        }
    }
}
