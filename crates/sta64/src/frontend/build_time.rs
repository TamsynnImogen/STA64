//! The shared match build-time control and the game setup's cost and computer-player sliders
//! (`sta_content::setup_sliders`). Use the simulation's profile limits for Instant Action,
//! presets and both sides of the lobby.

use bevy::ecs::hierarchy::ChildSpawner;
use bevy::ecs::spawn::SpawnWith;
use bevy::prelude::*;
use sta_content::setup_sliders::{self, Slider};
use sta_content::{Profile, build_time};

use crate::shared::i18n::{tr, trf};
use crate::ui::theme::{Theme, disabled_button, kit_button, kit_text};

/// A bounded stepper, with a read-only view for guests. Rebuilding the screen
/// on a changed draft would interrupt a slider drag.
pub(super) fn control<A: Component, F: Fn(u16) -> A>(
    theme: &Theme,
    size: Vec2,
    profile: Profile,
    value: u16,
    editable: bool,
    action: F,
) -> Option<impl Bundle + use<A, F>> {
    let (low, high, step) = build_time::range(profile)?;
    let value = build_time::normalize(profile, value);
    let caption = trf("Build time: {0}%", &[&value]);
    let less = (editable && value > low).then(|| action(value - step));
    let more = (editable && value < high).then(|| action(value + step));
    Some(stepper(theme, size, caption, less, more))
}

/// The caption of `slider` at `value` percent: the factor the profile's control sets, in percent
/// (stock Armada II's AI sliders at zero set the engine's floor of 0.01, shown as 1%). STA64's own
/// wording (INTERIM): the original's captions are not read from the install here.
pub(crate) fn slider_caption(profile: Profile, slider: Slider, value: u16) -> String {
    let shown = (setup_sliders::factor(profile, slider, value) * 100.0).round() as u32;
    match slider {
        Slider::AiBuildTime => trf("AI build time: {0}%", &[&shown]),
        Slider::AiResourceCost => trf("AI resource cost: {0}%", &[&shown]),
        Slider::UnitCost => trf("Unit cost: {0}%", &[&shown]),
    }
}

/// The stepper of one of the game setup's cost and computer-player sliders, where the profile has
/// it.
pub(super) fn slider_control<A: Component, F: Fn(Slider, u16) -> A>(
    theme: &Theme,
    size: Vec2,
    profile: Profile,
    slider: Slider,
    value: u16,
    editable: bool,
    action: F,
) -> Option<impl Bundle + use<A, F>> {
    let (low, high, step) = setup_sliders::range(profile, slider)?;
    let value = setup_sliders::normalize(profile, slider, value);
    let caption = slider_caption(profile, slider, value);
    let less = (editable && value > low).then(|| action(slider, value - step));
    let more = (editable && value < high).then(|| action(slider, value + step));
    Some(stepper(theme, size, caption, less, more))
}

/// A caption between a minus and a plus button; a missing action shows its button disabled.
fn stepper<A: Component>(theme: &Theme, size: Vec2, caption: String, less: Option<A>, more: Option<A>) -> impl Bundle + use<A> {
    let mut t = theme.clone();
    t.button_h = t.button_h.min(size.y).min(size.x / 8.0);
    // Wide enough for the caption between the buttons: the build time's sixteen characters set
    // the original divisor, a longer caption a larger one.
    let chars = caption.chars().count().max(16) as f32;
    t.text_size = t.text_size.min(t.button_h * 0.55).min(size.x / (chars + 1.0));
    t.caps_buttons = false;
    let width = t.button_h * 1.65;
    (
        Node {
            width: Val::Px(size.x),
            height: Val::Px(size.y),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::SpaceBetween,
            ..default()
        },
        Children::spawn(SpawnWith(move |p: &mut ChildSpawner| {
            match less {
                Some(action) => p.spawn((kit_button(&t, &tr("-"), width), action)),
                None => p.spawn(disabled_button(&t, &tr("-"), width)),
            };
            p.spawn((
                super::screens::stock::CaptionBox::Plain,
                Node {
                    width: Val::Px(size.x - 2.0 * width),
                    height: Val::Px(size.y),
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::Center,
                    overflow: Overflow::clip(),
                    ..default()
                },
                children![kit_text(&t, caption, t.text_size, t.text)],
            ));
            match more {
                Some(action) => p.spawn((kit_button(&t, &tr("+"), width), action)),
                None => p.spawn(disabled_button(&t, &tr("+"), width)),
            };
        })),
    )
}
