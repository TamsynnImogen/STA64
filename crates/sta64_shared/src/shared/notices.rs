//! A short text for the player, from any part of the client. `ui::notices` shows it.

use bevy::prelude::*;

/// How much a notice matters. Set by whoever writes the [`Notice`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Severity {
    #[default]
    Info,
    Good,
    Warn,
    Bad,
}

/// Ask for a notice.
#[derive(Message, Debug, Clone, PartialEq)]
pub struct Notice {
    pub text: String,
    pub severity: Severity,
}

impl Notice {
    pub fn new(severity: Severity, text: impl Into<String>) -> Notice {
        Notice { text: text.into(), severity }
    }
}
