//! Computer players' handicaps (#1993): the Armada II family engines scale a computer team's
//! build times and build costs by its difficulty level (read from the executables and the Fleet
//! Operations hooks, static).
//!
//! - *Build time.* A computer team's build time is the item's `buildTime` times the match's AI
//!   build-time slider times the level's `RTS_CFG.h` speed handicap (`EASY_`, `MEDIUM_`,
//!   `HARD_AI_SPEED_HANDICAP`, the engine's own values when the header has none); the game-setup
//!   build-time modifier then scales the items it scales. The engines test only whether the team
//!   is a computer team, not the game type, so this holds in a scripted mission too. Stock Armada
//!   II's recycle time is a share of the same team build time; the hooks' recycle time takes the
//!   same slider and level factor ([`crate::economy::recycle`]).
//! - *Build cost.* Outside a scripted mission, a computer team pays each resource cost times the
//!   match's AI resource-cost slider times the level's cost handicap (`EASY_`, `MEDIUM_`,
//!   `HARD_AI_COST_HANDICAP`), truncated to a whole number; crew and officers are not scaled.
//!   In a scripted mission no team takes a handicap on costs.
//! - *Unit cost modifier.* Every team's build costs (and the destroyed-unit charges) are scaled by
//!   the match's unit cost modifier as well, computer factor or not, in a scripted mission too
//!   ([`unit_cost`]): the getters multiply the whole-number cost by the modifier times the
//!   seat's handicap (that product exact) and truncate.
//! - *Destroyed costs (Fleet Operations hooks).* The resource parts of `destroyed*Cost` take the
//!   unit cost modifier times the seat's handicap, rounded to single precision, not truncated
//!   ([`crate::economy::Economy::charge_destroyed`]).
//!
//! The three game-setup factors are match options (`GameOptions::ai_build_time_percent`,
//! `ai_resource_cost_percent`, `unit_cost_percent`; `sta_content::setup_sliders`), one by default
//! as in the original. A computer seat's level follows the AI it names ([`difficulty`]); a seat
//! whose map start location fixes a level (a scripted mission's own computer teams, fixed easy
//! and hard seats; [`sta_content::MapDef::start_levels`]) takes that level whoever runs it. Armada I
//! (which has its own difficulty factor on build time) and Native take no handicap and no unit
//! cost modifier. The factors are resolved once at the start, saved with the match and hashed
//! once any differs from one.

use sta_content::{AiDifficulty, ContentDb};
use sta_core::PlayerId;

use sta_content::setup_sliders::Slider;

use crate::setup::{Control, GameOptions, GameSetup};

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

/// The build-time and build-cost handicap rows of a match on `db` set up with `options`, whose
/// seats are `seats` (seat, the AI it names, if it is a computer seat); `levels` are the levels the
/// map's start locations fix ([`sta_content::MapDef::start_levels`]), which win over the AI's name
/// and give a level to a seat nobody runs in the lobby; `mission` is a scripted mission, where
/// costs take no handicap. A row's factor is the match's AI slider times the level's handicap, in single
/// precision: the engines round the cost product to a single before they use it (read from the
/// executables, static); the build-time product they keep at extended precision, where STA64
/// rounds it to a single too (interim: at most one unit in the last place of the build time).
pub(crate) fn rows_of<'a>(db: &ContentDb, options: &GameOptions, mission: bool, levels: &[(u8, AiDifficulty)], seats: impl Iterator<Item = (PlayerId, Option<&'a str>)>) -> (Rows, Rows) {
    if !db.profile().is_armada2() {
        return (Vec::new(), Vec::new());
    }
    let cfg = &db.rules().cfg;
    let (time_slider, cost_slider) = (options.slider_factor(db, Slider::AiBuildTime), options.slider_factor(db, Slider::AiResourceCost));
    let (mut speed, mut cost) = (Vec::new(), Vec::new());
    for (seat, name) in seats {
        let Some(level) = levels.iter().find(|l| l.0 == seat.0).map(|l| l.1).or_else(|| name.map(difficulty)) else { continue };
        let time = time_slider * cfg.ai_speed_handicap(level);
        if time != 1.0 {
            speed.push((seat, time.to_bits()));
        }
        let pay = cost_slider * cfg.ai_cost_handicap(level);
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

/// [`rows_of`] for a match set up as `s`: its seats, and whether its map runs a mission script.
pub(crate) fn rows(s: &GameSetup) -> (Rows, Rows) {
    let seats = s.players.iter().map(|p| (p.id, ai_name(&p.control)));
    rows_of(&s.content, &s.options, s.map.mission.is_some(), &s.map.start_levels, seats)
}

/// The AI a seat's control names, if it is a computer seat.
pub(crate) fn ai_name(control: &Control) -> Option<&str> {
    match control {
        Control::Ai(name) | Control::RemoteAi(name) => Some(name),
        _ => None,
    }
}

/// The match's unit cost modifier on `db`, as `f32` bits, or `None` where it is one (the default,
/// and always in Armada I and Native): every team's build costs scale by it, in a scripted mission
/// too.
pub(crate) fn unit_cost(db: &ContentDb, options: &GameOptions) -> Option<u32> {
    let factor = options.slider_factor(db, Slider::UnitCost);
    (factor != 1.0).then_some(factor.to_bits())
}

/// Whether `unit` can be a match's unit cost modifier on `db`: finite, not negative, not one, and
/// only in the Armada II family.
pub(crate) fn valid_unit_cost(unit: Option<u32>, db: Option<&ContentDb>) -> bool {
    unit.is_none_or(|bits| {
        let f = f32::from_bits(bits);
        f.is_finite() && f >= 0.0 && f != 1.0 && db.is_some_and(|db| db.profile().is_armada2())
    })
}

/// One cost under the unit cost modifier `unit` and a computer seat's cost handicap `handicap`,
/// truncated to a whole number, as the Armada II family's cost getters return it.
pub fn scale_cost(cost: sta_core::Fixed, unit: f32, handicap: f32) -> sta_core::Fixed {
    crate::economy::seat::handicapped_cost(cost, unit, handicap)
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
