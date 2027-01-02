//! What differs between the games in the lines they write on screen during a match, chat included.

use bevy::prelude::*;
use sta_content::Profile;

use crate::ui::presentation::{A1_CANVAS, A2_CANVAS};

const GREEN: Color = Color::srgb(0.0, 1.0, 0.0);

/// Armada I counts drawn frames, not time: STA64 takes this many for a second.
const FRAMES_PER_SECOND: f32 = 30.0;

/// When a line goes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Leaves {
    /// Each line after this many seconds of its own.
    Each(f32),
    /// The oldest line every so many seconds, counted anew when a line goes or the first one comes.
    Oldest(f32),
}

/// How a game shows its lines.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct FeedRule {
    /// Lines at once; one more pushes the oldest out.
    pub lines: usize,
    pub leaves: Leaves,
    /// Where the first line starts, on `canvas`; the others follow below it.
    pub at: Vec2,
    pub canvas: Vec2,
    /// From one line to the next, on `canvas`.
    pub pitch: f32,
    pub colour: Color,
    /// A player's line has the player's colour.
    pub player_colours: bool,
    /// Between a player's name and what the player says.
    pub after_name: &'static str,
}

/// The rule of `profile`. `key` reads a whole number from one of the game's header files. Counts, places, colours and
/// the numbers used where a header lacks the key are read from the executables, static; so is the white of the Fleet
/// Operations hooks. Native has STA64's own.
pub(super) fn feed(profile: Profile, key: impl Fn(&str, &str) -> Option<i64>) -> FeedRule {
    let number = |file, name, default: f32| key(file, name).filter(|n| *n > 0).map_or(default, |n| n as f32);
    let armada2 = |colour| FeedRule {
        lines: 10,
        leaves: Leaves::Each(number("ART_CFG.h", "SCROLL_INTERVAL", 5000.0) / 1000.0),
        at: Vec2::new(10.0, 150.0),
        canvas: A2_CANVAS,
        pitch: number("ART_CFG.h", "DEFAULT_CHAT_TEXT_HEIGHT", 15.0),
        colour,
        player_colours: true,
        after_name: " : ",
    };
    match profile {
        // Which canvas the place is on was not read: the one of this game's titles.
        Profile::Sta1Classic => FeedRule {
            lines: 6,
            leaves: Leaves::Oldest(number("RTS_CFG.h", "SCROLL_INTERVAL", 300.0) / FRAMES_PER_SECOND),
            at: Vec2::splat(10.0),
            canvas: A1_CANVAS,
            pitch: number("RTS_CFG.h", "DEFAULT_CHAT_TEXT_HEIGHT", 15.0),
            colour: GREEN,
            player_colours: false,
            after_name: ": ",
        },
        Profile::Sta2Classic => armada2(GREEN),
        Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => armada2(Color::WHITE),
        Profile::Native => FeedRule {
            lines: super::CHAT_SHOWN,
            leaves: Leaves::Each(super::CHAT_SECS),
            pitch: 25.0,
            after_name: ": ",
            ..armada2(Color::WHITE)
        },
    }
}

/// The rule until a game's content is there.
pub(super) fn before_a_game() -> FeedRule {
    feed(Profile::Native, |_, _| None)
}

/// Whether the game writes a line when another player is out of the match. `objective`: the match is about flags or
/// planets to defend. Armada II family: only then, and never taken back (read from the executable, static); in the other
/// match types a player who is out sees a title, and the others are told nothing. Armada I: not established, so none.
pub(super) fn tells_who_is_out(profile: Profile, objective: bool) -> bool {
    match profile {
        Profile::Sta1Classic => false,
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => objective,
        Profile::Native => true,
    }
}
