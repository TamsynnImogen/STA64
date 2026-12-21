//! Client decisions and payloads shared with the active backend.
//!
//! Depend on plain Rust domain types here. Device input, message delivery,
//! resource registration and frame scheduling stay with their adapters.

pub(crate) mod actions;
pub(crate) mod audio;
pub(crate) mod lifecycle;
pub(crate) mod pace;
pub(crate) mod presentation;
