//! Orbital mining income (SIM-72, part of #748; implements ADR 0004 D9 and D10: the rule reads
//! the typed content fields, whose values are in the content digest): a finished orbital station on its
//! planet's ring whose mining beam is alive takes from the planet's node into its owner's
//! stock, with no freighter and no dock.
//!
//! Rule (read from the executable, static; the key names read from data; see the CON-51
//! content fields): per tick of a living beam the station yields
//! `miningRate x miningMultiplier x race miningRateModifier / TICK_HZ` into its owner's metal,
//! whatever it drains: it drains the first resource in engine order (dilithium, latinum, metal,
//! biomatter) that its `resourcesCanHandle` names and the node holds above zero, limited by what
//! remains; with none, nothing happens (so a node held at a `trickleAmount` of zero pays no
//! station). Native content mines the node's own resource into that resource. At or below `trickleAmount` the node holds there and yields
//! `trickleMiningRateFraction` of that rate; an infinite node never falls. Absent keys take the
//! engine defaults the content reader resolves (#1786).
//!
//! The beam: the sim keeps no beam state (the beam is a client effect). Armada II family: the
//! station's mining weapon (the first hardpoint whose weapon is class `minebm`) fires every shot delay, counted from tick
//! 0, and each shot lives its ordnance's `lifeSpan` (at least one tick; a shot without one never
//! ends): every live shot yields the rate, so shots add up when they outlive the shot delay, as a
//! freighter's do ([`super::beam_window`]; read from the executable, static). Native content keeps
//! one pulse of `lifeSpan` every shot delay. A function of the
//! tick, so nothing is saved. Its phase against the client's drawn pulse is not synchronised
//! (not measured). A station still being built, dying, owned by nobody, or with its weapons
//! switched off (`UnitFlags::WEAPONS_OFF`: the beam is a weapon) earns nothing.
//!
//! Choices, labelled: a race without `miningRateModifier` counts 1. The single-player campaign's
//! difficulty factor on the human player's mining applies here too ([`super::beam_window`]).

use sta_content::ContentDb;
use sta_core::{Fixed, PlayerId};

use super::rules::OrbitalYield;
use super::{Economy, RESOURCES, mine_step, node_rate, node_resource, node_trickle, per_tick};
use sta_content::resources::METAL;
use crate::production::orbit;
use crate::world::{Entities, NEUTRAL};

/// The class of the mining beam's ordnance, as for freighters.
const BEAM_CLASS: &str = "minebm";

/// How many of the station's mining shots live on `tick`: those of its first mining weapon, or its
/// one pulse of `lifeSpan` every shot delay (none without a `lifeSpan`).
fn live_shots(orbital: OrbitalYield, db: &ContentDb, def: &sta_content::UnitDef, tick: u64) -> u64 {
    let Some(w) = def.hardpoints.iter().find_map(|h| db.weapon(h.weapon.key).filter(|w| w.class.0 == BEAM_CLASS)) else {
        return 0;
    };
    match orbital {
        OrbitalYield::OwnResourcePerPulse => u64::from(tick % w.refire.max(1) < w.duration),
        OrbitalYield::FirstHandledAsMetalPerShot => super::beam_window::station_live_shots(w, tick),
    }
}

/// Beyond this a factor or the running product is cut, so a mod's extreme values cannot
/// wrap the fixed-point number into a negative amount (1e6 x 1e3 stays far below the range).
const PRODUCT_CAP: i32 = 1_000_000;
const FACTOR_CAP: i32 = 1_000;

/// `rate x multiplier x modifier`, each step capped.
pub(super) fn product(rate: Fixed, multiplier: Fixed, modifier: Fixed) -> Fixed {
    let cap = Fixed::from_int(PRODUCT_CAP);
    let factor = Fixed::from_int(FACTOR_CAP);
    let step = rate.min(cap);
    let step = (step * multiplier.min(factor)).min(cap);
    (step * modifier.min(factor)).min(cap)
}

impl Economy {
    /// One tick of every orbital station's income. `race_modifiers` is each seat's
    /// `miningRateModifier` (`None`: its race authors none).
    pub(crate) fn orbital_income(&mut self, db: &ContentDb, units: &Entities, tick: u64, race_modifiers: &[(PlayerId, Option<Fixed>)]) {
        let (planets, orbiters) = orbit::from_entities(db, units);
        if planets.is_empty() || orbiters.is_empty() {
            return;
        }
        let orbital = OrbitalYield::of(db.profile());
        for e in units.iter() {
            if e.progress.is_some() || e.owner == NEUTRAL || e.flags.contains(crate::view::UnitFlags::DYING) || e.flags.contains(crate::view::UnitFlags::WEAPONS_OFF) {
                continue;
            }
            let Some(d) = db.unit(e.def).filter(|d| orbit::is_orbital(d)) else { continue };
            let Some(station) = d.station_mining else { continue };
            let (Some(mult), Some(handles)) = (station.multiplier, station.can_handle) else { continue };
            let shots = live_shots(orbital, db, d, tick);
            if shots == 0 {
                continue;
            }
            let Some(planet) = orbit::on_ring(&planets, e.pos) else { continue };
            let Some(planet_def) = units.get(planet.id).map(|p| p.def) else { continue };
            // A planet without node data holds nothing.
            let Some(node) = db.unit(planet_def).and_then(|p| p.node_income) else { continue };
            if node.mining_rate.is_none() && orbital == OrbitalYield::OwnResourcePerPulse {
                continue;
            }
            let kind = match orbital {
                OrbitalYield::OwnResourcePerPulse => {
                    Some(node_resource(db, planet_def).min(RESOURCES as u8 - 1)).filter(|&r| handles[usize::from(r)])
                }
                // With none, nothing happens, so a node held at a floor of zero pays a station nothing
                // while freighters there still trickle (read from the executable, static, #1786).
                OrbitalYield::FirstHandledAsMetalPerShot => (0..RESOURCES as u8)
                    .find(|&r| handles[usize::from(r)] && self.left_of(db, planet.id, planet_def, r) > Fixed::ZERO),
            };
            let Some(kind) = kind else { continue };
            let race = race_modifiers.iter().find(|(p, _)| *p == e.owner).and_then(|(_, m)| *m).unwrap_or(Fixed::ONE);
            let race = (race * self.difficulty_factor(e.owner).unwrap_or(Fixed::ONE)).min(Fixed::from_int(FACTOR_CAP));
            let per = per_tick(product(node_rate(db, planet_def), mult, race)) * Fixed::from_int(shots as i32);
            let left = self.left_of(db, planet.id, planet_def, kind);
            let infinite = self.is_infinite(db, planet.id, planet_def);
            let (amount, rest) = mine_step(node_trickle(db, planet_def, infinite), infinite, left, per, per);
            if let Some(rest) = rest {
                self.set_left(db, planet.id, planet_def, kind, rest);
            }
            let bank = match orbital {
                OrbitalYield::OwnResourcePerPulse => usize::from(kind),
                OrbitalYield::FirstHandledAsMetalPerShot => METAL,
            };
            if amount > Fixed::ZERO {
                self.slot(e.owner)[bank] = self.slot(e.owner)[bank] + amount;
            }
        }
    }
}
