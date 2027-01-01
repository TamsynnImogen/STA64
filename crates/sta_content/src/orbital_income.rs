//! Typed content keys for orbital mining income (CON-51, part of #748).
//!
//! The Armada II family has stations of class `p_mining` that mine their
//! planet's resource node into the team's stock. The income rule itself is the
//! sim's. Resolve stock Armada II defaults for working orbital stations and
//! resource nodes of every kind here, in every Armada II family profile, before hashing the
//! effective values (executable and hooks, static: no hook reads or patches these keys).
//! Armada I and Native keep absent keys unset.
//!
//! - Station (`p_mining`): `miningMultiplier`, `resourcesCanHandle`.
//!   A station with a resolved `freighterName` also reads the resource mask.
//! - Resource node (the ODF a planet's `resource` names): `miningRate`,
//!   `trickleAmount`, `trickleMiningRateFraction`, `isInfinite`, `amt<slot>`.
//! - Race: `miningRateModifier` (see [`crate::Races::mining_rate_modifiers`]).
//!
//! Nothing in this crate applies them; what a node starts with and how it
//! mines is the sim's (SIM-72). `isInfinite` is the Armada II family's node key (read
//! from data); Armada I's inexhaustible moon carries `infinite` on the moon's own
//! ODF, which has no resource node, so it is not typed here.

use sta_core::{Fixed, Vec3};
use sta_odf::Odf;

use crate::resources::{KEYS, SLOTS};
use crate::{ResourceModel, Warning};

/// An orbital station's height above the sphere of its planet's class radius, units (read from the executable, static).
pub const ORBIT_ALTITUDE: i32 = 75;

/// The place on the orbit of the planet at `centre` with class radius `radius` at the bearing of `at`, and the
/// heading there, outward. On the centre the bearing is 0 (+z), as the original's `atan2(0, 0)` is.
pub fn on_orbit(centre: Vec3, radius: Fixed, at: Vec3) -> (Vec3, (Fixed, Fixed)) {
    let (dx, dz) = (at.x - centre.x, at.z - centre.z);
    let d = (dx * dx + dz * dz).sqrt();
    let heading = if d == Fixed::ZERO { (Fixed::ZERO, Fixed::ONE) } else { (dx / d, dz / d) };
    let r = radius + Fixed::from_int(ORBIT_ALTITUDE);
    (Vec3 { x: centre.x + heading.0 * r, y: centre.y, z: centre.z + heading.1 * r }, heading)
}

/// The station mining keys, including the resource mask a free freighter and a computer player's
/// bases go by.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct StationMining {
    /// `miningMultiplier`: the station's factor on the node's mining rate.
    /// Stock Armada II defaults to one for a station with resources to mine.
    pub multiplier: Option<Fixed>,
    /// `resourcesCanHandle` as a mask over the four stock slots. `None` when
    /// the key is absent; an authored empty list is `Some` of all false.
    pub can_handle: Option<[bool; SLOTS]>,
}

impl StationMining {
    pub(crate) fn is_empty(&self) -> bool {
        *self == StationMining::default()
    }
}

/// The resolved income keys of a resource node.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NodeIncome {
    /// `miningRate`: units per second before the station and race factors.
    pub mining_rate: Option<Fixed>,
    /// `trickleAmount`: the level at which the node stops depleting.
    pub trickle_amount: Option<Fixed>,
    /// `trickleMiningRateFraction`: the share of `miningRate` yielded at the floor.
    pub trickle_fraction: Option<Fixed>,
    /// `isInfinite` of the node ODF: the node never depletes (`0` is `Some(false)`).
    pub infinite: Option<bool>,
    /// `amt<slot>` per slot: what the node starts with of each resource (absent: none of it,
    /// except a node with no amount at all for its own slot).
    pub amounts: [Option<Fixed>; SLOTS],
}

impl NodeIncome {
    pub(crate) fn is_empty(&self) -> bool {
        *self == NodeIncome::default()
    }
}

/// A finite non-negative number, clamped so the fixed-point value cannot
/// overflow; `None` with a warning when malformed or negative.
pub(crate) fn read_nonneg(file: &str, odf: &Odf, key: &str, warnings: &mut Vec<Warning>) -> Option<Fixed> {
    let raw = odf.raw(key)?;
    match odf.f32(key) {
        Some(v) if v.is_finite() && v >= 0.0 => {
            let exact = v.to_string().parse::<f64>().unwrap_or(f64::from(v));
            Some(Fixed::from_f64(exact.min(1.0e9)))
        }
        _ => {
            warnings.push(Warning::new(file, format!("{key} = {raw} is not a finite non-negative number; ignored")));
            None
        }
    }
}

/// Station keys: the multiplier belongs to `p_mining`; a resolved free-unit
/// station may also declare the resources its first freighter should seek, and
/// a computer player founds a base for a starbase, mining or trading station
/// at the resources the station declares (`reads_can_handle`: the profile has
/// that key).
pub(crate) fn resolve_station(
    file: &str,
    odf: &Odf,
    class: &str,
    has_free_unit: bool,
    reads_can_handle: bool,
    model: &ResourceModel,
    warnings: &mut Vec<Warning>,
) -> Option<StationMining> {
    if !matches!(class, "p_mining" | "starbase" | "mining" | "trading_station") && !has_free_unit {
        return None;
    }
    // `miningMultiplier` belongs with `resourcesCanHandle`: Armada I reads neither (read from the
    // executable, static).
    let multiplier = (class == "p_mining" && reads_can_handle).then(|| read_nonneg(file, odf, "miningMultiplier", warnings)).flatten();
    let can_handle = reads_can_handle.then(|| resource_mask(file, odf, model, warnings)).flatten();
    let mining = StationMining { multiplier, can_handle };
    (!mining.is_empty()).then_some(mining)
}

pub(crate) fn resource_mask(
    file: &str,
    odf: &Odf,
    model: &ResourceModel,
    warnings: &mut Vec<Warning>,
) -> Option<[bool; SLOTS]> {
    odf.raw("resourcesCanHandle").map(|raw| {
        let mut mask = [false; SLOTS];
        for word in raw.split_whitespace().map(|w| w.trim_matches('"')).filter(|w| !w.is_empty()) {
            let lower = word.to_ascii_lowercase();
            match KEYS.iter().position(|k| *k == lower).or_else(|| model.slot_of_text(word)) {
                Some(slot) => mask[slot] = true,
                None => warnings.push(Warning::new(file, format!("resourcesCanHandle word {word:?} names no resource; ignored"))),
            }
        }
        mask
    })
}

/// The engine's node `miningRate` when the key is absent (read from the executable, static, #1786).
const NODE_DEFAULT_RATE: i32 = 10;

/// The engine's absolute trickle yield per second when a node has a `trickleAmount` floor but no
/// `trickleMiningRateFraction` (read from the executable, static, #1786).
const TRICKLE_DEFAULT_YIELD: i128 = 2;

/// Armada II family node defaults, for every node kind (planets, moons, nebulae, any class whose
/// ODF names a `resource` node; read from the executable, static, #1786). The missing fraction
/// denotes a fixed absolute yield per second, independent of the normal mining rate; it is
/// stored as the fraction of the rate that gives it. Keep malformed keys distinct from
/// omissions, and never divide by zero.
fn engine_node_defaults(income: &mut NodeIncome, node: &Odf) {
    if node.raw("miningRate").is_none() {
        income.mining_rate = Some(Fixed::from_int(NODE_DEFAULT_RATE));
    }
    if income.trickle_amount.is_some()
        && node.raw("trickleMiningRateFraction").is_none()
        && let Some(rate) = income.mining_rate.filter(|rate| *rate > Fixed::ZERO)
    {
        // Round once to the nearest fixed-point value, just as for an
        // authored fraction. A tiny positive rate must not overflow.
        let scale = i128::from(Fixed::ONE.to_bits());
        let divisor = i128::from(rate.to_bits());
        let fraction = (TRICKLE_DEFAULT_YIELD * scale * scale + divisor / 2) / divisor;
        income.trickle_fraction = Some(Fixed::from_bits(fraction.min(1_000_000_000 * scale) as i64));
    }
}

/// The node keys; `None` when the node has none of them.
pub(crate) fn resolve_node(file: &str, node: &Odf, engine_defaults: bool, warnings: &mut Vec<Warning>) -> Option<NodeIncome> {
    let infinite = node.raw("isInfinite").and_then(|raw| {
        let flag = node.bool("isInfinite");
        if flag.is_none() {
            warnings.push(Warning::new(file, format!("isInfinite = {raw} is not a flag; ignored")));
        }
        flag
    });
    let mut amounts = [None; SLOTS];
    for (slot, amount) in amounts.iter_mut().enumerate() {
        *amount = read_nonneg(file, node, &crate::resources::odf_key(slot, "amt", ""), warnings);
    }
    let mut income = NodeIncome {
        mining_rate: read_nonneg(file, node, "miningRate", warnings),
        trickle_amount: read_nonneg(file, node, "trickleAmount", warnings),
        trickle_fraction: read_nonneg(file, node, "trickleMiningRateFraction", warnings),
        infinite,
        amounts,
    };
    if income.is_empty() {
        return None;
    }
    if engine_defaults {
        engine_node_defaults(&mut income, node);
    }
    Some(income)
}
