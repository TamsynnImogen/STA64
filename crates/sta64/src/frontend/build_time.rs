//! The shared match build-time control. Use the simulation's profile limits for
//! Instant Action, presets and both sides of the lobby.

use bevy::ecs::hierarchy::ChildSpawner;
use bevy::ecs::spawn::SpawnWith;
use bevy::prelude::*;
use sta_content::{Profile, build_time};

use crate::ui::i18n::{tr, trf};
use crate::ui::theme::{Theme, disabled_button, kit_button, kit_text};

/// A bounded stepper, with a read-only view for guests. Rebuilding the screen
/// on a changed draft would interrupt a slider drag.
pub(super) fn control<A: Component>(
    theme: &Theme,
    size: Vec2,
    profile: Profile,
    value: u16,
    editable: bool,
    action: fn(u16) -> A,
) -> Option<impl Bundle + use<A>> {
    let (low, high, step) = build_time::range(profile)?;
    let value = build_time::normalize(profile, value);
    let mut t = theme.clone();
    t.button_h = t.button_h.min(size.y).min(size.x / 8.0);
    t.text_size = t.text_size.min(t.button_h * 0.55).min(size.x / 17.0);
    t.caps_buttons = false;
    let width = t.button_h * 1.65;
    let caption = trf("Build time: {0}%", &[&value]);
    Some((
        Node {
            width: Val::Px(size.x),
            height: Val::Px(size.y),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::SpaceBetween,
            ..default()
        },
        Children::spawn(SpawnWith(move |p: &mut ChildSpawner| {
            if editable && value > low {
                p.spawn((kit_button(&t, &tr("-"), width), action(value - step)));
            } else {
                p.spawn(disabled_button(&t, &tr("-"), width));
            }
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
            if editable && value < high {
                p.spawn((kit_button(&t, &tr("+"), width), action(value + step)));
            } else {
                p.spawn(disabled_button(&t, &tr("+"), width));
            }
        })),
    ))
}
