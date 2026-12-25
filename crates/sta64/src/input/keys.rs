//! The player's key bindings.

// Temporary, until INT-11: moved to `shared/` (ADR 0016 K3, K5).
pub use crate::shared::keys::{Action, KeyBindings, SHIFT_QUEUES_SETTING, parse_flag};
pub(crate) use crate::shared::keys::plain_modifiers;
