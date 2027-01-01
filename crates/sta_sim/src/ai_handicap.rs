//! Computer players' handicaps (#1993): the Armada II family engines scale a computer team's
//! build times and build costs by its difficulty level (read from the executables and the Fleet
//! Operations hooks, static).
//!
//! - *Build time.* A computer team's build time is the item's `buildTime` times the match's AI
//!   build-time slider times the level's `RTS_CFG.h` speed handicap (`EASY_`, `MEDIUM_`,
//!   `HARD_AI_SPEED_HANDICAP`, the engine's own values when the header has none); the game-setup
//!   build-time modifier then scales the items it scales. The three factors are multiplied in an
//!   x87 register at the engines' extended game-step precision and stored as a single once
//!   ([`sta_content::build_time::extended_product`]). The engines test only whether the team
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
//!   ([`crate::economy::Economy::charge_destroyed`]). The hooks' `recycle<Resource>` amounts take
//!   the same factor; a refund by fractions is a share of the build cost ([`crate::economy::recycle`]).
//! - *Payouts and weapon costs (Fleet Operations hooks).* The resources a promotion pays (`rankup<Resource>`) and those
//!   the use of a hook weapon or a replacement costs take that factor as well, not truncated; crew never does.
//!
//! Armada I has one factor for both ([`Handicaps::OneFactorInSkirmish`]): a computer team of the medium or hard level
//! builds in `MEDIUM_` or `HARD_AI_COST_AND_SPEED_HANDICAP` times the item's time and pays that share of its cost,
//! truncated; the easy level has none, and in a scripted mission nobody has (read from the executable, static). The
//! factor on its crew and officer costs is not applied yet.
//!
//! The three game-setup factors are match options (`GameOptions::ai_build_time_percent`,
//! `ai_resource_cost_percent`, `unit_cost_percent`; `sta_content::setup_sliders`), one by default
//! as in the original. A computer seat's level follows the AI it names ([`difficulty`]); a seat
//! whose map start location fixes a level (a scripted mission's own computer teams, fixed easy
//! and hard seats; [`sta_content::MapDef::start_levels`]) takes that level whoever runs it. Native
//! takes no handicap, and neither it nor Armada I a unit cost modifier. The factors are resolved once at the start,
//! saved with the match and hashed once any differs from one.

use sta_content::{AiDifficulty, ContentDb, Profile};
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

/// The level of `seat`, run by the AI `name` if any: the one its start location fixes in `levels`, else the AI's.
pub(crate) fn level_of(levels: &[(u8, AiDifficulty)], seat: PlayerId, name: Option<&str>) -> Option<AiDifficulty> {
    levels.iter().find(|l| l.0 == seat.0).map(|l| l.1).or_else(|| name.map(difficulty))
}

/// How a computer player's level changes what it builds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Handicaps {
    Nothing,
    /// One factor on time and cost, and none in a scripted mission.
    OneFactorInSkirmish,
    /// A factor on time in every match and another on cost outside scripted missions, each times the game setup's
    /// slider.
    TimeAndCost,
}

impl Handicaps {
    fn of(profile: Profile) -> Self {
        match profile {
            // Read from the executable, static.
            Profile::Sta1Classic => Self::OneFactorInSkirmish,
            // Read from the executables and the hooks, static.
            Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => Self::TimeAndCost,
            // Ours, not chosen.
            Profile::Native => Self::Nothing,
        }
    }
}

/// One factor per computer seat, as `f32` bits (or `f64` bits for [`TimeRows`]), ascending seat;
/// a seat whose factor is exactly one has no row.
pub(crate) type Rows<Bits = u32> = Vec<(PlayerId, Bits)>;

/// The build-time rows: each the AI build-time slider times the level's speed handicap, exact,
/// as `f64` bits (a product of two singles fits a double).
pub(crate) type TimeRows = Rows<u64>;

/// The level per computer seat, ascending seat.
pub(crate) type Levels = Vec<(PlayerId, AiDifficulty)>;

/// The build-time and build-cost handicap rows of a match on `db` set up with `options`, whose
/// seats are `seats` (seat, the AI it names, if it is a computer seat); `levels` are the levels the
/// map's start locations fix ([`sta_content::MapDef::start_levels`]), which win over the AI's name
/// and give a level to a seat nobody runs in the lobby; `mission` is a scripted mission, where
/// costs take no handicap. A row's factor is the match's AI slider times the level's handicap:
/// the engines round the cost product to a single before they use it, and keep the build-time
/// product in an x87 register, multiply it by the item's build time there and store a single
/// once (read from the executables and hooks, static). So the cost rows hold the single, the
/// build-time rows the exact product ([`sta_content::build_time::extended_product`]).
pub(crate) fn rows_of<'a>(db: &ContentDb, options: &GameOptions, mission: bool, levels: &[(u8, AiDifficulty)], seats: impl Iterator<Item = (PlayerId, Option<&'a str>)>) -> (TimeRows, Rows) {
    let handicaps = Handicaps::of(db.profile());
    if handicaps == Handicaps::Nothing || (handicaps == Handicaps::OneFactorInSkirmish && mission) {
        return (Vec::new(), Vec::new());
    }
    let cfg = &db.rules().cfg;
    let (time_slider, cost_slider) = (options.slider_factor(db, Slider::AiBuildTime), options.slider_factor(db, Slider::AiResourceCost));
    let (mut speed, mut cost) = (Vec::new(), Vec::new());
    for (seat, name) in seats {
        let Some(level) = level_of(levels, seat, name) else { continue };
        let (time_factor, cost_factor) = if handicaps == Handicaps::OneFactorInSkirmish {
            let both = cfg.ai_cost_and_speed_handicap(level).unwrap_or(1.0);
            (both, both)
        } else {
            (cfg.ai_speed_handicap(level), cfg.ai_cost_handicap(level))
        };
        let time = f64::from(time_slider) * f64::from(time_factor);
        if time != 1.0 {
            speed.push((seat, time.to_bits()));
        }
        let pay = cost_slider * cost_factor;
        if !mission && pay != 1.0 {
            cost.push((seat, pay.to_bits()));
        }
    }
    speed.sort_by_key(|r| r.0);
    speed.dedup_by_key(|r| r.0);
    cost.sort_by_key(|r| r.0);
    cost.dedup_by_key(|r| r.0);
    (speed, cost)
}

/// [`rows_of`] for a match set up as `s`: its seats, and whether its map runs a mission script.
pub(crate) fn rows(s: &GameSetup) -> (TimeRows, Rows) {
    let seats = s.players.iter().map(|p| (p.id, ai_name(&p.control)));
    rows_of(&s.content, &s.options, s.map.mission.is_some(), &s.map.start_levels, seats)
}

/// The level of every seat of `seats` that has one, ascending: the one the map's start location fixes, else the
/// one of the AI it names (as [`rows_of`] takes them). None where a computer's craft do not cloak on their own.
pub(crate) fn levels_of<'a>(db: &ContentDb, levels: &[(u8, AiDifficulty)], seats: impl Iterator<Item = (PlayerId, Option<&'a str>)>) -> Levels {
    if crate::specials::cloak_rules::computer_cloak(db.profile()).is_none() {
        return Vec::new();
    }
    let mut out: Levels = seats.filter_map(|(seat, name)| {
        let level = level_of(levels, seat, name)?;
        Some((seat, level))
    }).collect();
    out.sort_by_key(|r| r.0);
    out.dedup_by_key(|r| r.0);
    out
}

/// [`levels_of`] for a match set up as `s`.
pub(crate) fn levels(s: &GameSetup) -> Levels {
    levels_of(&s.content, &s.map.start_levels, s.players.iter().map(|p| (p.id, ai_name(&p.control))))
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

/// The build-time factor of `seat` in `rows`, if any.
pub(crate) fn time_factor(rows: &TimeRows, seat: PlayerId) -> Option<f64> {
    rows.binary_search_by_key(&seat, |r| r.0).ok().map(|i| f64::from_bits(rows[i].1))
}

/// Whether `rows` can be a match's: ascending seats, each factor finite and not one, and only
/// in a game with handicaps.
pub(crate) fn valid(rows: &Rows, db: Option<&ContentDb>) -> bool {
    valid_with(rows, db, |f| f64::from(f32::from_bits(f)))
}

/// [`valid`] for build-time rows.
pub(crate) fn valid_time(rows: &TimeRows, db: Option<&ContentDb>) -> bool {
    valid_with(rows, db, f64::from_bits)
}

fn valid_with<Bits: Copy>(rows: &Rows<Bits>, db: Option<&ContentDb>, value: impl Fn(Bits) -> f64) -> bool {
    rows.windows(2).all(|w| w[0].0 < w[1].0)
        && rows.iter().all(|&(_, f)| value(f).is_finite() && value(f) != 1.0)
        && (rows.is_empty() || db.is_some_and(|db| Handicaps::of(db.profile()) != Handicaps::Nothing))
}

/// Hash `rows` under `tag`, only when any exists, so matches without them digest as before.
pub(crate) fn hash<Bits: Copy + Into<u64>>(rows: &Rows<Bits>, tag: &str, h: &mut crate::world::Fnv) {
    if rows.is_empty() {
        return;
    }
    h.str(tag);
    h.u64(rows.len() as u64);
    for &(seat, f) in rows {
        h.u64(u64::from(seat.0));
        h.u64(f.into());
    }
}

#[cfg(test)]
#[path = "ai_handicap_tests.rs"]
mod tests;
