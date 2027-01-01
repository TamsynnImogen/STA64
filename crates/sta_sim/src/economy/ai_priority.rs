//! A computer player's resource priority, which decides the preferred set of its freighters'
//! node choice (`node_choice`).
//!
//! The Armada II family engines rank the team's resources afresh at every pick (read from the
//! executables, static; the same routine in stock, Fleet Operations 3.x, Evolution and Roots).
//! Each resource's priority is one word of three parts, the higher part deciding first:
//!
//! 1. the build plan: what the AI's next build-list entries cost in it, divided by the team's
//!    stock of it when that stock is above one, scaled so the largest of the three is full;
//! 2. the shortage: how far the stock lies below a fixed target per resource, as a share of the
//!    target;
//! 3. the AIP's tendency for the resource.
//!
//! Only dilithium, latinum and metal are ranked; every other resource ranks zero. The build plan
//! and the tendencies are the computer player's own: it sends them as a
//! [`ResourcePlan`](crate::command::ResourcePlan) command whenever they change, so every peer
//! holds the same plan; the stock part is the sim's own, read at the pick. Saved, and hashed once
//! any plan exists. A seat that has sent none ranks by its shortage alone.

use std::collections::BTreeMap;

use sta_content::resources::{DILITHIUM, LATINUM, METAL};
use sta_core::{Fixed, PlayerId};

use super::{Economy, RESOURCES};
use crate::command::ResourcePlan;
use crate::world::Fnv;

/// The ranked resources, in the plan's slot order.
const RANKED: [usize; 3] = [DILITHIUM, LATINUM, METAL];

/// The stock each ranked resource is short of: the engine's fixed targets, in the plan's slot
/// order (read from the executables, static; the same values in every Armada II family engine).
const SHORTAGE_TARGET: [i32; 3] = [2000, 1000, 5000];

/// The full value of one part of the priority word (read from the executables, static).
const FULL: i128 = 255;

/// `Fixed`'s fraction bits.
const ONE_BITS: i128 = 1 << 32;

/// Saved plans, ascending seat.
pub(crate) type PlanRows = Vec<(PlayerId, ResourcePlan)>;

impl Economy {
    /// Take a computer player's plan. `false` for negative costs (the engine sums `count x cost`
    /// of entries that exist).
    pub(crate) fn set_resource_plan(&mut self, player: PlayerId, plan: ResourcePlan) -> bool {
        if plan.costs.iter().any(|&c| c < Fixed::ZERO) {
            return false;
        }
        self.plans.insert(player, plan);
        true
    }

    /// Each resource's priority for `player`'s freighters, by resource id.
    pub(super) fn resource_priorities(&self, player: PlayerId) -> [u32; RESOURCES] {
        let stock = self.stock.iter().find(|s| s.0 == player).map_or([Fixed::ZERO; RESOURCES], |s| s.1);
        let plan = self.plans.get(&player).copied().unwrap_or_default();
        priorities(&plan, |slot| stock[RANKED[slot]])
    }

    pub(crate) fn plan_rows(&self) -> PlanRows {
        self.plans.iter().map(|(&p, &plan)| (p, plan)).collect()
    }

    /// Restore [`Self::plan_rows`]; `None` for rows out of order or with a negative cost.
    pub(crate) fn restore_plans(&mut self, rows: PlanRows) -> Option<()> {
        if rows.windows(2).any(|w| w[0].0 >= w[1].0) || rows.iter().any(|(_, p)| p.costs.iter().any(|&c| c < Fixed::ZERO)) {
            return None;
        }
        self.plans = rows.into_iter().collect::<BTreeMap<_, _>>();
        Some(())
    }

    pub(super) fn hash_plans(&self, h: &mut Fnv) {
        if self.plans.is_empty() {
            return;
        }
        h.u64(0x6169_5f70_6c61_6e73);
        h.u64(self.plans.len() as u64);
        for (p, plan) in &self.plans {
            h.u64(u64::from(p.0));
            for &f in plan.costs.iter().chain(&plan.tendencies) {
                h.fixed(f);
            }
        }
    }
}

/// The engine's float-to-integer conversion, toward zero, of `bits` scaled by `FULL`. A decimal
/// tendency such as 0.2 is a hair below its value as a `Fixed` and a hair above it as the
/// engine's double; a non-negative value is therefore taken at the top of its last bit (STA64's
/// own rounding, so `0.2` gives the engine's 51, not 50).
fn scaled_part(bits: i128) -> i128 {
    if bits >= 0 { (bits * FULL + FULL) / ONE_BITS } else { bits * FULL / ONE_BITS }
}

/// The priority word per resource id from `plan` and the team's stock of each ranked slot.
fn priorities(plan: &ResourcePlan, stock: impl Fn(usize) -> Fixed) -> [u32; RESOURCES] {
    let mut out = [0u32; RESOURCES];
    // The build plan, divided by the stock where it is above one.
    let ratio: [i128; 3] = std::array::from_fn(|slot| {
        let cost = i128::from(plan.costs[slot].to_bits());
        let have = stock(slot);
        if have > Fixed::ONE { cost * ONE_BITS / i128::from(have.to_bits()) } else { cost }
    });
    let most = ratio.iter().copied().max().unwrap_or(0);
    for (slot, &res) in RANKED.iter().enumerate() {
        // An empty plan converts nothing: the engine's 0 / 0 gives no part.
        // The quotient above truncated its last bit; taken at the top of it, as the tendency.
        let planned = if most > 0 { (ratio[slot] * FULL + FULL) / most } else { 0 };
        let target = Fixed::from_int(SHORTAGE_TARGET[slot]);
        let short = (target - stock(slot)).max(Fixed::ZERO);
        let shortage = i128::from(short.to_bits()) * FULL / i128::from(target.to_bits());
        let tendency = scaled_part(i128::from(plan.tendencies[slot].to_bits()));
        // The engine ORs the three parts into one word, a part past its byte spilling over.
        out[res] = ((planned as u32) << 16) | ((shortage as u32) << 8) | (tendency as i32 as u32);
    }
    out
}

/// The resource a freighter of `miner` should look for: dilithium when it carries it, then
/// latinum, metal and biomatter in turn where it carries them and they rank strictly higher.
/// `None` when it carries no dilithium and ranks nothing above zero (read from the executables,
/// static).
pub(super) fn best_resource(miner: &sta_content::UnitDef, priority: &[u32; RESOURCES]) -> Option<u8> {
    best_handled(|res| miner.can_mine_resource(res), priority)
}

/// What a computer player looks for where it founds a base for a station.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WantedResource {
    /// Any resource object will do.
    Any,
    /// An object with this resource.
    One(usize),
}

/// What a computer player of `race` with `plan` and `stock` (by resource id) founds a base at for a station that
/// handles `handles`: the resource it is shortest of, as its freighters rank them, or anything for one race the engine
/// names. `None`: the station handles nothing (Armada II family; read from the executable, static).
pub fn base_resource(race: &str, handles: [bool; RESOURCES], plan: &ResourcePlan, stock: &[Fixed]) -> Option<WantedResource> {
    if race == super::node_choice::ALWAYS_PREFERRED_RACE {
        return Some(WantedResource::Any);
    }
    let priority = priorities(plan, |slot| stock.get(RANKED[slot]).copied().unwrap_or(Fixed::ZERO));
    best_handled(|res| handles[res], &priority).map(|res| WantedResource::One(usize::from(res)))
}

fn best_handled(handles: impl Fn(usize) -> bool, priority: &[u32; RESOURCES]) -> Option<u8> {
    let mut best: Option<(u8, u32)> = None;
    for (res, &p) in priority.iter().enumerate() {
        if !handles(res) {
            continue;
        }
        if res == DILITHIUM || p > best.map_or(0, |b| b.1) {
            best = Some((res as u8, p));
        }
    }
    best.map(|b| b.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan(costs: [i32; 3], tendencies: [f64; 3]) -> ResourcePlan {
        ResourcePlan { costs: costs.map(Fixed::from_int), tendencies: tendencies.map(Fixed::from_f64) }
    }

    #[test]
    fn the_plan_outranks_the_shortage_and_the_shortage_the_tendency() {
        // Latinum asked for by the plan beats dilithium that is short and favoured.
        let stock = [Fixed::ZERO, Fixed::from_int(500), Fixed::from_int(9000)];
        let p = priorities(&plan([0, 300, 0], [1.0, 0.0, 0.0]), |s| stock[s]);
        assert!(p[LATINUM] > p[DILITHIUM], "{p:?}");
        assert_eq!(p[LATINUM] >> 16, 255);
        // No plan: the shortage decides; dilithium has no stock, latinum half its target.
        let p = priorities(&plan([0, 0, 0], [0.0, 1.0, 0.0]), |s| stock[s]);
        assert_eq!((p[DILITHIUM] >> 8) & 0xff, 255);
        assert_eq!((p[LATINUM] >> 8) & 0xff, 127);
        assert_eq!(p[METAL] >> 8, 0, "metal is above its target");
        assert!(p[DILITHIUM] > p[LATINUM]);
        // Equal stock and plan: the tendency decides.
        let even = [Fixed::from_int(9000); 3];
        let p = priorities(&plan([0, 0, 0], [0.2, 0.0, 0.6]), |s| even[s]);
        assert_eq!(p[DILITHIUM], 51);
        assert_eq!(p[METAL], 153);
        assert_eq!(p[sta_content::resources::BIOMATTER], 0);
    }

    #[test]
    fn a_base_is_wanted_at_the_resource_the_station_handles_and_the_team_is_shortest_of() {
        let plan = plan([0, 0, 0], [0.0; 3]);
        // Metal is short, dilithium and latinum are not.
        let stock = [9000, 9000, 10, 0].map(Fixed::from_int);
        let wants = |race, handles| base_resource(race, handles, &plan, &stock);
        assert_eq!(wants("fx", [true, true, true, false]), Some(WantedResource::One(METAL)));
        assert_eq!(wants("fx", [true, true, false, false]), Some(WantedResource::One(DILITHIUM)));
        assert_eq!(wants("fx", [false; 4]), None);
        assert_eq!(wants(crate::economy::node_choice::ALWAYS_PREFERRED_RACE, [false; 4]), Some(WantedResource::Any));
    }

    #[test]
    fn the_plan_counts_against_the_stock_above_one() {
        // Dilithium costs twice latinum's but the team holds ten times as much of it.
        let stock = [Fixed::from_int(1000), Fixed::from_int(100), Fixed::ZERO];
        let p = priorities(&plan([200, 100, 0], [0.0; 3]), |s| stock[s]);
        assert_eq!(p[LATINUM] >> 16, 255);
        assert_eq!(p[DILITHIUM] >> 16, 51);
        assert_eq!(p[METAL] >> 16, 0);
    }
}
