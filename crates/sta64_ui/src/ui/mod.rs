//! The UI lane: the LCARS theme and widget kit (UI-03); the HUD (UI-04), menus
//! and the rest build on it.

/// Between the parts of a line of STA64's own text. ASCII on purpose: such a line can be drawn in the mod's sprite
/// font, and Fleet Operations' and Roots' fonts hold a picture of a word at the middle dot's code (read from data).
pub const SEPARATOR: &str = "  -  ";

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
pub mod admirals_log;
pub mod i18n;
pub mod notices;
pub mod theme;
pub mod radar;
pub mod radar_fog;
pub mod radar_layers;
mod radar_ping;
mod radar_repair;
mod radar_trace;
#[cfg(test)]
mod radar_sampling;
pub mod settings;
pub mod display;
pub mod graphics;
pub mod options;
pub mod shell_art;
pub mod shell_layout;
#[cfg(test)]
mod page_surround_tests;
pub mod stock_tooltip;
pub mod tooltip_frame;

