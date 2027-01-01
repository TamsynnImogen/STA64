//! The front end: the menu scene (UI-06), the screens (UI-07) and the loading
//! screen (UI-08). Each package adds its own module here; on a merge conflict
//! keep every `pub mod` line.

mod a1_start;
mod build_time;
pub mod campaign;
pub(crate) mod deployment;
pub mod loading;
pub(crate) mod match_options;
pub(crate) mod loading_stock;
pub mod lobby;
pub mod scene;
pub mod screens;
pub(crate) mod shell_art;
mod tech_level;
#[cfg(test)]
mod testkit;
