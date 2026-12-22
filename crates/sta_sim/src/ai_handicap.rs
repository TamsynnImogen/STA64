//! Computer players' handicaps (#1993): the Armada II family engines scale a computer team's
//! build times and build costs by its difficulty level (read from the executables and the Fleet
//! Operations hooks, static).
//!
//! - *Build time.* A computer team's build time is the item's `buildTime` times the match's AI
//!   build-time slider times the level's `RTS_CFG.h` speed handicap (`EASY_`, `MEDIUM_`,
//!   `HARD_AI_SPEED_HANDICAP`, the engine's own values when the header has none); the game-setup
//!   build-time modifier then scales the items it scales. The engines test only whether the team
//!   is a computer team, not the game type, so this holds in a scripted mission too. Stock Armada
//!   II's recycle time is a share of the same team build time; the hooks' recycle times keep
//!   their own rule.
//! - *Build cost.* Outside a scripted mission, a computer team pays each resource cost times the
//!   match's AI resource-cost slider times the level's cost handicap (`EASY_`, `MEDIUM_`,
//!   `HARD_AI_COST_HANDICAP`), truncated to a whole number; crew and officers are not scaled.
//!   In a scripted mission every team pays the plain cost.
//! - *Destroyed costs (Fleet Operations hooks).* The resource parts of `destroyed*Cost` take the
//!   same cost factor, not truncated ([`crate::economy::Economy::charge_destroyed`]).
//!
//! STA64 has no AI build-time slider, AI resource-cost slider or unit cost modifier among its
//! match options yet: each counts as one, the original's default. A computer seat's level
//! follows the AI it names ([`difficulty`]). Armada I (which has its own difficulty factor on
//! build time) and Native take no handicap. The factors are resolved once at the start, saved
//! with the match and hashed once any exists.

use sta_content::{AiDifficulty, ContentDb};
use sta_core::PlayerId;

use crate::setup::{Control, GameSetup};

/// Registry name of the easier built-in skirmish AI (`sta_ai` registers it): a computer seat of
/// the easy level.
pub const SKIRMISH_EASY: &str = "skirmish_easy";
/// Registry name of the harder built-in skirmish AI: a computer seat of the hard level.
pub const SKIRMISH_HARD: &str = "skirmish_hard";

/// The level of a computer seat run by the AI named `name`: the easy and hard presets are their
/// levels, and every other computer seat counts as medium (STA64's choice, as the mission API's
/// seat kinds read them; which level the originals give a new computer seat is not read, #2421).
pub fn difficulty(name: &str) -> AiDifficulty {
    match name {
        SKIRMISH_EASY => AiDifficulty::Easy,
        SKIRMISH_HARD => AiDifficulty::Hard,
        _ => AiDifficulty::Medium,
    }
}

/// One factor per computer seat, as `f32` bits, ascending seat; a seat whose factor is exactly
/// one has no row.
pub(crate) type Rows = Vec<(PlayerId, u32)>;

/// The build-time and build-cost handicap rows of a match on `db` whose computer seats are
/// `seats` (seat, AI name); `mission` is a scripted mission, where costs take no handicap.
pub(crate) fn rows_of<'a>(db: &ContentDb, mission: bool, seats: impl Iterator<Item = (PlayerId, &'a str)>) -> (Rows, Rows) {
    if !db.profile().is_armada2() {
        return (Vec::new(), Vec::new());
    }
    let cfg = &db.rules().cfg;
    let (mut speed, mut cost) = (Vec::new(), Vec::new());
    for (seat, name) in seats {
        let level = difficulty(name);
        // The AI build-time and resource-cost sliders: one (no match option yet).
        let time = 1.0f32 * cfg.ai_speed_handicap(level);
        if time != 1.0 {
            speed.push((seat, time.to_bits()));
        }
        let pay = 1.0f32 * cfg.ai_cost_handicap(level);
        if !mission && pay != 1.0 {
            cost.push((seat, pay.to_bits()));
        }
    }
    for rows in [&mut speed, &mut cost] {
        rows.sort_by_key(|r| r.0);
        rows.dedup_by_key(|r| r.0);
    }
    (speed, cost)
}

/// [`rows_of`] for a match set up as `s`: its computer seats, and whether its map runs a mission
/// script.
pub(crate) fn rows(s: &GameSetup) -> (Rows, Rows) {
    let seats = s.players.iter().filter_map(|p| match &p.control {
        Control::Ai(name) | Control::RemoteAi(name) => Some((p.id, name.as_str())),
        _ => None,
    });
    rows_of(&s.content, s.map.mission.is_some(), seats)
}

/// One cost under a computer seat's cost handicap `factor`, truncated to a whole number.
pub fn scale_cost(cost: sta_core::Fixed, factor: f32) -> sta_core::Fixed {
    crate::economy::seat::handicapped_cost(cost, factor)
}

/// The factor of `seat` in `rows`, if any.
pub(crate) fn factor(rows: &Rows, seat: PlayerId) -> Option<f32> {
    rows.binary_search_by_key(&seat, |r| r.0).ok().map(|i| f32::from_bits(rows[i].1))
}

/// Whether `rows` can be a match's: ascending seats, each factor finite and not one, and only
/// in the Armada II family.
pub(crate) fn valid(rows: &Rows, db: Option<&ContentDb>) -> bool {
    rows.windows(2).all(|w| w[0].0 < w[1].0)
        && rows.iter().all(|&(_, f)| f32::from_bits(f).is_finite() && f32::from_bits(f) != 1.0)
        && (rows.is_empty() || db.is_some_and(|db| db.profile().is_armada2()))
}

/// Hash `rows` under `tag`, only when any exists, so matches without them digest as before.
pub(crate) fn hash(rows: &Rows, tag: &str, h: &mut crate::world::Fnv) {
    if rows.is_empty() {
        return;
    }
    h.str(tag);
    h.u64(rows.len() as u64);
    for &(seat, f) in rows {
        h.u64(u64::from(seat.0));
        h.u64(u64::from(f));
    }
}

#[cfg(test)]
#[path = "ai_handicap_tests.rs"]
mod tests;
