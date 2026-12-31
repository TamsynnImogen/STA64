//! A short text for the player, from any part of the client. `ui::notices` shows it.

use bevy::prelude::*;
use sta_sim::PlayerId;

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
    /// `Some` for a line the game itself writes on screen during a match, or one an online match needs: `ui::notices`
    /// shows those in a match and keeps the others to its log.
    pub in_match: Option<LineOf>,
}

/// Whom a line shown in a match is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineOf {
    Game,
    /// The line has this player's colour, where the game colours such lines.
    Player(PlayerId),
}

impl Notice {
    pub fn new(severity: Severity, text: impl Into<String>) -> Notice {
        Notice { text: text.into(), severity, in_match: None }
    }

    /// Shown during a match too.
    pub fn in_match(mut self, of: LineOf) -> Notice {
        self.in_match = Some(of);
        self
    }
}
