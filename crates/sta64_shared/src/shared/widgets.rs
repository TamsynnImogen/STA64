//! What a button is and how the pointer stands to it, for the code that draws its picture. Kept up to date by
//! `ui::theme`.

use bevy::prelude::*;

/// Pointer state of an interactive widget. Set by the pointer observers;
/// tests set it directly. `Disabled` is never overwritten by the pointer.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WidgetState {
    #[default]
    Normal,
    Hovered,
    Pressed,
    Disabled,
}

/// Marks a button of the client's own widgets. Inserted by the code that spawns one.
#[derive(Component, Debug, Clone, Copy)]
pub struct UiButton;
