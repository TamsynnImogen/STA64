//! Client decisions and payloads shared with the active backend.
//!
//! Depend on plain Rust domain types here. Device input, message delivery,
//! resource registration and frame scheduling stay with their adapters.

pub(crate) mod actions;
pub mod ammunition_readout;
pub mod audio;
pub mod display;
pub mod lifecycle;
pub(crate) mod pace;
pub mod presentation;
pub mod shield_readout;
