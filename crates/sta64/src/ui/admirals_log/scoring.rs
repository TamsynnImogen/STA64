//! The Armada II family's Admiral's Log scoring (Armada II, Fleet Operations 3.x and 4.0, Roots).
//!
//! Rules (read from the executable, static; the same code in every profile above): every data item is
//! cut toward zero to a whole number before it is weighted; a column is the sum of count times weight,
//! cut toward zero again; the running totals are whole numbers; the weights are read from the
//! `RTS_CFG.h` unit with its includes, case-sensitively, and a key that is missing or not a number keeps
//! the engine's own value. Seven further keys of the scoring header (crew and trade counts) are parsed
//! by the engine and read by nothing: they are ignored here too.

use std::collections::BTreeMap;

use sta_assets::cfg_h::CfgH;

/// One weight of the scoring header.
#[derive(Clone, Copy)]
enum W {
    ShipsKilled, ShipsLost, ShipsBuilt, StationsKilled, StationsLost, StationsBuilt,
    PlanetsColonized, PlanetsLost,
    DilithiumGathered, DilithiumSpent, DilithiumBought, DilithiumSold,
    LatinumGathered, LatinumSpent,
    MetalGathered, MetalSpent, MetalBought, MetalSold,
    BiomatterGathered, BiomatterSpent,
    TradeProfit, WinnersBonus,
}

/// Key and the engine's own value, which a missing or non-numeric key keeps (read from the executable,
/// static; the same in every profile above). The winners' bonus is not set by the engine: zero.
const TABLE: [(&str, f32); 22] = [
    ("cfgShipsKilled", 1000.0), ("cfgShipsLost", -10.0), ("cfgShipsBuilt", 100.0),
    ("cfgStationsKilled", 2000.0), ("cfgStationsLost", -50.0), ("cfgStationsBuilt", 500.0),
    ("cfgPlanetsColonized", 5000.0), ("cfgPlanetsLost", -500.0),
    ("cfgDilithiumGathered", 10.0), ("cfgDilithiumSpent", 10.0), ("cfgDilithiumBought", -1.0), ("cfgDilithiumSold", 1.0),
    ("cfgLatinumGathered", 10.0), ("cfgLatinumSpent", 10.0),
    ("cfgMetalGathered", 10.0), ("cfgMetalSpent", 10.0), ("cfgMetalBought", -1.0), ("cfgMetalSold", 1.0),
    ("cfgBiomatterGathered", 10.0), ("cfgBiomatterSpent", 10.0),
    ("cfgTradeProfit", 10.0), ("cfgWINNERS_BONUS", 0.0),
];

/// The race whose economy uses the biomatter weights in place of the dilithium, latinum, metal and
/// trade ones (a lookup name the engine compares case-insensitively; read from the executable, static).
const BIOMATTER_RACE: &str = "species8472";

/// Science points per research pod created (a fixed factor in the engine; read from the executable,
/// static).
const SCIENCE_PER_POD: f64 = 100.0;

/// The 22 weights of one install.
#[derive(Clone)]
pub(super) struct Weights([f32; TABLE.len()]);

impl Weights {
    /// The engine's own values: what every key keeps when the unit does not define it.
    pub(super) fn builtin() -> Self {
        Self(TABLE.map(|(_, value)| value))
    }

    /// The weights `RTS_CFG.h` (with its includes already expanded by the loader) defines; each key
    /// the unit lacks or gives a value that is not a plain number keeps its built-in value.
    pub(super) fn from_cfg(cfg: &CfgH) -> Self {
        Self(TABLE.map(|(key, builtin)| number(cfg, key).unwrap_or(builtin)))
    }

    fn get(&self, w: W) -> f64 {
        f64::from(self.0[w as usize])
    }
}

/// An int or float value: the engine's runtime-float lookup refuses anything else.
pub(super) fn number(cfg: &CfgH, key: &str) -> Option<f32> {
    let raw = cfg.raw(key)?.trim();
    raw.starts_with(|c: char| c.is_ascii_digit() || matches!(c, '-' | '+' | '.'))
        .then(|| cfg.f32(key))
        .flatten()
        .filter(|v| v.is_finite())
}

/// Killed, lost and built counts of a ship or a station group.
#[derive(Clone, Copy, Default)]
pub(super) struct Counts {
    pub killed: u32,
    pub lost: u32,
    pub built: u32,
}

/// Everything one seat's scores are made of.
#[derive(Clone, Default)]
pub(super) struct Facts {
    pub ships: Counts,
    pub stations: Counts,
    pub colonized: u32,
    pub planets_lost: u32,
    /// Per resource slot (dilithium, latinum, metal, biomatter).
    pub gathered: [f32; 4],
    pub spent: [f32; 4],
    pub bought: [f32; 4],
    pub sold: [f32; 4],
    pub trade_profit: f32,
    pub pods: f32,
    pub winner: bool,
    pub race: String,
}

/// Whether a seat's race takes the biomatter path of the economy screen.
pub(super) fn is_biomatter_race(race: &str) -> bool {
    race.eq_ignore_ascii_case(BIOMATTER_RACE)
}

impl Facts {
    pub(super) fn biomatter_race(&self) -> bool {
        is_biomatter_race(&self.race)
    }
}

/// The whole-number figures of one seat's Score screen.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub(super) struct Score {
    pub military: i32,
    pub economy: i32,
    pub game_points: i32,
    pub science: i32,
    pub total: i32,
}

/// `base` plus the weighted sum of `terms`, each amount cut toward zero first, the result cut toward
/// zero again.
fn column(base: i32, terms: &[(f32, f64)]) -> i32 {
    let sum: f64 = terms.iter().map(|&(amount, weight)| f64::from(amount as i32) * weight).sum();
    (f64::from(base) + sum) as i32
}

/// The military total: ships set it, stations and planets add to it.
fn military(w: &Weights, f: &Facts) -> i32 {
    let ships = column(0, &[
        (f.ships.built as f32, w.get(W::ShipsBuilt)),
        (f.ships.lost as f32, w.get(W::ShipsLost)),
        (f.ships.killed as f32, w.get(W::ShipsKilled)),
    ]);
    let stations = column(ships, &[
        (f.stations.built as f32, w.get(W::StationsBuilt)),
        (f.stations.lost as f32, w.get(W::StationsLost)),
        (f.stations.killed as f32, w.get(W::StationsKilled)),
    ]);
    column(stations, &[
        (f.planets_lost as f32, w.get(W::PlanetsLost)),
        (f.colonized as f32, w.get(W::PlanetsColonized)),
    ])
}

/// The economy total. `carried` is the seat slot's total from the previous log built in this process:
/// the biomatter race's path never resets it (an original bug kept on purpose), every other race's
/// first column sets it. Returns the new total, which is also the new `carried`.
fn economy(w: &Weights, f: &Facts, carried: i32) -> i32 {
    if f.biomatter_race() {
        let gathered = column(carried, &[(f.gathered[3], w.get(W::BiomatterGathered))]);
        return column(gathered, &[(f.spent[3], w.get(W::BiomatterSpent))]);
    }
    let dilithium = column(0, &[
        (f.sold[0], w.get(W::DilithiumSold)), (f.bought[0], w.get(W::DilithiumBought)),
        (f.spent[0], w.get(W::DilithiumSpent)), (f.gathered[0], w.get(W::DilithiumGathered)),
    ]);
    let latinum = column(dilithium, &[(f.spent[1], w.get(W::LatinumSpent)), (f.gathered[1], w.get(W::LatinumGathered))]);
    let metal = column(latinum, &[
        (f.sold[2], w.get(W::MetalSold)), (f.bought[2], w.get(W::MetalBought)),
        (f.spent[2], w.get(W::MetalSpent)), (f.gathered[2], w.get(W::MetalGathered)),
    ]);
    column(metal, &[(f.trade_profit, w.get(W::TradeProfit))])
}

/// One seat's Score screen figures, in the engine's order: economy and military first, then the
/// winners' bonus, then the sum. Updates `carried` (the seat slot's economy total).
pub(super) fn score(w: &Weights, f: &Facts, carried: &mut i32) -> Score {
    let military = military(w, f);
    *carried = economy(w, f, *carried);
    let economy = *carried;
    let game_points = if f.winner { column(0, &[(1.0, w.get(W::WinnersBonus))]) } else { 0 };
    let science = (f64::from(f.pods) * SCIENCE_PER_POD) as i32;
    let total = game_points.saturating_add(military).saturating_add(economy).saturating_add(science);
    Score { military, economy, game_points, science, total }
}

/// The economy totals of the seat slots, kept for the life of the process like the engine's static
/// arrays.
pub(super) type Totals = BTreeMap<u8, i32>;

#[cfg(test)]
mod tests;
