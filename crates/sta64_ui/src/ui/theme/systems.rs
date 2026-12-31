//! Interaction and look systems (`GameSet::Ui`) and pointer observers.

use bevy::picking::events::{PointerClick, PointerOut, PointerOver, PointerPress, PointerRelease};
use bevy::prelude::*;
use bevy::ui::RelativeCursorPosition;

use super::tokens::{Theme, mix};
use super::widgets::*;
use crate::shared::widgets::{UiButton, WidgetState};

/// A button was clicked.
#[derive(Message, Debug, Clone, Copy)]
pub struct ButtonClicked(pub Entity);

/// A key took the place of a click on a button of the command palette. A press nothing took (the button is greyed or
/// not there) sends none.
#[derive(Message, Debug, Clone, Copy)]
pub struct ButtonKeyed;

/// A toggle changed.
#[derive(Message, Debug, Clone, Copy)]
pub struct ToggleChanged {
    pub entity: Entity,
    pub on: bool,
}

/// A slider's value changed by the pointer.
#[derive(Message, Debug, Clone, Copy)]
pub struct SliderChanged {
    pub entity: Entity,
    pub value: f32,
}

/// A list row was chosen.
#[derive(Message, Debug, Clone, Copy)]
pub struct ListSelected {
    pub list: Entity,
    pub index: usize,
}

fn set_state(states: &mut Query<&mut WidgetState>, e: Entity, to: WidgetState, only_from: Option<WidgetState>) {
    if let Ok(mut s) = states.get_mut(e)
        && *s != WidgetState::Disabled
        && only_from.is_none_or(|f| *s == f)
    {
        *s = to;
    }
}

pub(crate) fn on_over(ev: On<PointerOver>, mut q: Query<&mut WidgetState>) {
    set_state(&mut q, ev.entity, WidgetState::Hovered, Some(WidgetState::Normal));
}
pub(crate) fn on_out(ev: On<PointerOut>, mut q: Query<&mut WidgetState>) {
    set_state(&mut q, ev.entity, WidgetState::Normal, None);
}
pub(crate) fn on_press(ev: On<PointerPress>, mut q: Query<&mut WidgetState>) {
    set_state(&mut q, ev.entity, WidgetState::Pressed, None);
}
pub(crate) fn on_release(ev: On<PointerRelease>, mut q: Query<&mut WidgetState>) {
    set_state(&mut q, ev.entity, WidgetState::Hovered, Some(WidgetState::Pressed));
}

/// Pointer click: the widget's kind decides what happens.
pub(crate) fn on_click(ev: On<PointerClick>, mut commands: Commands, editing: Option<Res<crate::shared::run::EditorOpen>>) {
    if editing.is_some() && ev.button != bevy::picking::pointer::PointerButton::Primary {
        return;
    }
    let e = ev.entity;
    commands.queue(move |w: &mut World| click(w, e));
}

/// What a click on `e` does. Public so tests can click without a pointer.
pub fn click(w: &mut World, e: Entity) {
    if w.get_resource::<crate::shared::run::LifecycleGate>().is_some_and(|gate| !gate.is_foreground()) {
        return;
    }
    if w.get::<WidgetState>(e) == Some(&WidgetState::Disabled) {
        return;
    }
    if w.get::<UiButton>(e).is_some() {
        w.write_message(ButtonClicked(e));
    } else if let Some(mut t) = w.get_mut::<Toggle>(e) {
        t.on = !t.on;
        let on = t.on;
        w.write_message(ToggleChanged { entity: e, on });
    } else if let (Some(&ListItem(i)), Some(&ChildOf(list))) = (w.get::<ListItem>(e), w.get::<ChildOf>(e)) {
        if let Some(mut l) = w.get_mut::<List>(list) {
            l.selected = Some(i);
        }
        w.write_message(ListSelected { list, index: i });
    }
}

/// Dragging across a pressed slider sets its value from the cursor.
pub(crate) fn drive_sliders(
    mut sliders: Query<(Entity, &WidgetState, &RelativeCursorPosition, &mut Slider)>,
    mut out: MessageWriter<SliderChanged>,
) {
    for (entity, state, rel, mut s) in &mut sliders {
        if *state != WidgetState::Pressed {
            continue;
        }
        let Some(p) = rel.normalized else { continue };
        let value = s.min + (p.x + 0.5).clamp(0.0, 1.0) * (s.max - s.min);
        if (value - s.value).abs() > f32::EPSILON {
            s.value = value;
            out.write(SliderChanged { entity, value });
        }
    }
}

/// The fill a button (`on: None`) or toggle has in a state, from the theme's
/// button roles: `button` -> `button_hot` on hover -> `button_down` pressed;
/// a toggle that is on is `button_on` (gold), eased half way to `button_hot`
/// on hover; disabled is `button_off`.
pub fn state_colour(theme: &Theme, state: WidgetState, on: Option<bool>) -> Color {
    match (state, on) {
        (WidgetState::Disabled, _) => theme.button_off,
        (WidgetState::Pressed, _) => theme.button_down,
        (WidgetState::Hovered, Some(true)) => mix(theme.button_on, theme.button_hot, theme.on_hover_mix),
        (WidgetState::Hovered, _) => theme.button_hot,
        (WidgetState::Normal, Some(true)) => theme.button_on,
        (WidgetState::Normal, _) => theme.button,
    }
}

/// A list row's fill: selected `row_sel`, hovered `row_hot`, odd rows faintly
/// lit (`row_alt`), else clear.
pub fn row_colour(theme: &Theme, state: WidgetState, selected: bool, index: usize) -> Color {
    if selected {
        theme.row_sel
    } else if state == WidgetState::Hovered {
        theme.row_hot
    } else if index % 2 == 1 {
        theme.row_alt
    } else {
        Color::NONE
    }
}

#[allow(clippy::type_complexity)]
pub(crate) fn paint_widgets(
    theme: Res<Theme>,
    mut q: Query<
        (&WidgetState, Option<&Toggle>, Option<&ListItem>, Option<&ChildOf>, &mut BackgroundColor),
        Without<Slider>,
    >,
    lists: Query<&List>,
    mut texts: Query<(&ChildOf, &mut crate::render::sprite_font::SpriteText, Option<&crate::render::sprite_font::SpriteTextStyle>, Has<crate::render::gui_sprites::GuiButtonLabel>), With<ButtonText>>,
    mut plain: Query<(&ChildOf, &mut TextColor), (With<ButtonText>, Without<crate::render::sprite_font::SpriteText>)>,
    mut marks: Query<(&ChildOf, &mut BackgroundColor), (With<RowMark>, Without<WidgetState>)>,
) {
    for (state, toggle, item, parent, mut bg) in &mut q {
        let c = if let Some(&ListItem(i)) = item {
            let selected = parent.and_then(|p| lists.get(p.parent()).ok()).is_some_and(|l| l.selected == Some(i));
            row_colour(&theme, *state, selected, i)
        } else {
            state_colour(&theme, *state, toggle.map(|t| t.on))
        };
        if bg.0 != c {
            bg.0 = c;
        }
    }
    for (parent, mut tc, style, hud_cell) in &mut texts {
        let disabled = q.get(parent.parent()).is_ok_and(|(s, ..)| *s == WidgetState::Disabled);
        let on = q.get(parent.parent()).is_ok_and(|(_, t, ..)| t.is_some_and(|t| t.on));
        // Kit labels (styled) read on the skin's pills; a toggle that is on is the bright
        // accent, so its label stays the dark one; plain sprite text and HUD grid captions (`GuiButtonLabel`) keep `text_on`.
        let c = if disabled {
            theme.text_off
        } else if style.is_some() && !hud_cell && !on {
            theme.kit_text_on
        } else {
            theme.text_on
        };
        if tc.color != c {
            tc.color = c;
        }
    }
    for (parent, mut tc) in &mut plain {
        let disabled = q.get(parent.parent()).is_ok_and(|(s, ..)| *s == WidgetState::Disabled);
        let c = if disabled { theme.text_off } else { theme.text_on };
        if tc.0 != c {
            tc.0 = c;
        }
    }
    for (parent, mut bg) in &mut marks {
        let selected = q
            .get(parent.parent())
            .ok()
            .and_then(|(_, _, item, list, _)| Some((item?.0, list?.parent())))
            .and_then(|(i, l)| lists.get(l).ok().map(|l| l.selected == Some(i)))
            .unwrap_or(false);
        let c = if selected { theme.accent } else { Color::NONE };
        if bg.0 != c {
            bg.0 = c;
        }
    }
}

pub(crate) fn fill_bars(
    sliders: Query<(&Slider, &Children), Changed<Slider>>,
    progress: Query<(&ProgressBar, &Children), Changed<ProgressBar>>,
    mut fills: Query<&mut Node, With<Fill>>,
) {
    let mut set = |kids: &Children, f: f32| {
        for k in kids.iter() {
            if let Ok(mut n) = fills.get_mut(k) {
                n.width = Val::Percent(f.clamp(0.0, 1.0) * 100.0);
            }
        }
    };
    for (s, kids) in &sliders {
        set(kids, (s.value - s.min) / (s.max - s.min).max(f32::EPSILON));
    }
    for (p, kids) in &progress {
        set(kids, p.0);
    }
}

#[test]
fn editor_buttons_ignore_secondary_pointer_clicks() {
    use bevy::picking::{backend::HitData, pointer::{Location, PointerButton, PointerId}};
    let mut app = App::new();
    app.init_resource::<crate::shared::run::EditorOpen>().add_message::<ButtonClicked>().add_observer(on_click);
    let world = app.world_mut();
    let e = world.spawn(UiButton).id();
    for (button, count) in [(PointerButton::Secondary, 0), (PointerButton::Primary, 1)] {
        world.trigger(PointerClick {
            entity: e,
            pointer: bevy::picking::events::Pointer::new(
                PointerId::Mouse,
                Location { target: bevy::camera::NormalizedRenderTarget::None { width: 1, height: 1 }, position: Vec2::ZERO },
            ),
            button, hit: HitData::new(e, 0.0, None, None), duration: std::time::Duration::ZERO, count: 1,
        });
        world.flush();
        assert_eq!(world.resource::<Messages<ButtonClicked>>().len(), count);
    }
}

/// Draws the text of a [`FitWidth`] box smaller when it is wider than the box, by the last frame's layout. Only the
/// drawing changes: the layout keeps the text's full size, so the measure does not depend on the scale set here.
pub(super) fn fit_width(
    boxes: Query<(Ref<ComputedNode>, &Children), With<FitWidth>>,
    mut texts: Query<(Ref<ComputedNode>, &mut UiTransform), With<crate::render::sprite_font::SpriteText>>,
) {
    for (area, children) in &boxes {
        let room = area.content_box().width();
        for &child in children {
            let Ok((text, mut transform)) = texts.get_mut(child) else { continue };
            let width = text.size().x;
            if !area.is_changed() && !text.is_changed() || room <= 0.0 || width <= 0.0 { continue; }
            let scale = (room / width).clamp(FitWidth::LEAST, 1.0);
            // A transform scales about the middle: move the left edge back.
            let left = Val::Px((scale - 1.0) * 0.5 * width * area.inverse_scale_factor());
            if transform.scale != Vec2::splat(scale) || transform.translation.x != left {
                transform.scale = Vec2::splat(scale);
                transform.translation.x = left;
            }
        }
    }
}
