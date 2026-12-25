//! LCARS theme and widget kit (UI-03). Token table and the font decision are
//! in `STYLE.md`. `ThemePlugin` registers the theme, the pointer observers and
//! the interaction systems in `GameSet::Ui`; `GalleryPlugin` (`--ui-gallery`)
//! shows every widget.

// The kit is for UI-04..08; the binary uses only the gallery for now.
#![expect(dead_code, reason = "module-wide for now: this module has items no non-test code uses yet; they are to be removed or given their own expect, item by item")]
#![allow(unused_imports)]

pub mod font;
mod gallery;
mod stock;
mod systems;
mod tokens;
mod widgets;

use bevy::prelude::*;

pub use gallery::{GalleryPlugin, GalleryProfileBar, GalleryRoot, spawn_gallery};
pub use systems::{ButtonClicked, ListSelected, SliderChanged, ToggleChanged, click, row_colour, state_colour};
pub(crate) use systems::drive_sliders;
pub use tokens::{Theme, mix, scale};
pub use stock::*;
pub use widgets::*;

use crate::app::GameSet;

pub struct ThemePlugin;

/// Artwork layers run after the shared widget background/state painter.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct WidgetPaint;

impl Plugin for ThemePlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<crate::ui::i18n::I18nPlugin>() {
            app.add_plugins(crate::ui::i18n::I18nPlugin);
        }
        if !app.is_plugin_added::<crate::ui::sprite_font::SpriteFontPlugin>() {
            app.add_plugins(crate::ui::sprite_font::SpriteFontPlugin);
        }
        app.add_plugins(stock::KitPlugin);
        app.init_resource::<Theme>()
            .add_message::<ButtonClicked>()
            .add_message::<ToggleChanged>()
            .add_message::<SliderChanged>()
            .add_message::<ListSelected>()
            .add_observer(systems::on_over)
            .add_observer(systems::on_out)
            .add_observer(systems::on_press)
            .add_observer(systems::on_release)
            .add_observer(systems::on_click)
            .add_systems(Update, (systems::drive_sliders, systems::paint_widgets.in_set(WidgetPaint), systems::fill_bars).chain().in_set(GameSet::Ui));
    }
}

#[cfg(test)]
mod tests;
