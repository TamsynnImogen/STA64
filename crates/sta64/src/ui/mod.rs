//! The UI lane: the LCARS theme and widget kit (UI-03); the HUD (UI-04), menus
//! and the rest build on it.

pub mod presentation;
pub mod script_text;
pub mod bridge_scene;
pub mod objectives_panel;
#[cfg(test)]
mod objectives_panel_gpu;
pub mod profile;
pub mod cursor;
pub mod hud;
pub mod ingame_menu;
pub mod pause_box;
pub mod save_menu;
pub(crate) mod admirals_log;
pub mod i18n;
pub mod notices;
pub mod theme;
pub mod radar;
pub mod radar_fog;
pub mod radar_layers;
mod radar_ping;
mod radar_trace;
#[cfg(test)]
mod radar_sampling;
pub mod settings;
pub mod display;
pub mod graphics;
pub mod options;
pub(crate) mod shell_art;
pub mod shell_layout;
pub mod stock_tooltip;
pub mod tooltip_frame;

// Temporary, until INT-11: moved to `render/` (ADR 0016 K3, K5).
pub use crate::render::{gui_sprites, sprite_font, stock_font};
