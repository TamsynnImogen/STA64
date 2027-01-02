//! Team rules that follow the seat's race, and the script's edits of the team
//! pool (SIM-54). Rules are read from the executables, static (Armada II 1.1's crew,
//! crew capacity and officer limit rules, byte-identical in
//! the Roots and Fleet Operations 3.2.7 engines; Armada I's team rules),
//! nothing measured in game.

use sta_content::SeatRaceRule;

use super::*;
use crate::command::TeamOp;
use crate::team_pool::{crew_pool_after, officer_count_after};

/// Latinum's resource id.
const LATINUM: usize = 1;
const LIMIT: i64 = 1_000_000_000;

fn mul(a: Fixed, b: Fixed) -> Fixed {
    Fixed::from_bits(((i128::from(a.to_bits()) * i128::from(b.to_bits())) >> 32).clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64)
}

fn add(a: Fixed, b: Fixed) -> Fixed {
    Fixed::from_bits(a.to_bits().saturating_add(b.to_bits()))
}

/// A build cost under the match's unit cost modifier `unit` and a computer seat's cost handicap
/// `handicap`, truncated toward zero: the engine multiplies the two single-precision factors (the
/// product exact), multiplies the whole-number cost by that and truncates (read from the
/// executables, static). INTERIM: the Fleet Operations 4 and Roots hooks read the cost as an
/// unsigned number, so a negative cost scaled by a factor other than one comes out as a
/// meaningless amount there; STA64 scales it like a positive one.
pub(crate) fn handicapped_cost(cost: Fixed, unit: f32, handicap: f32) -> Fixed {
    // The factors' product is exact in double precision; the cost times it is exact for a cost
    // within the pool bounds and one factor of one, and otherwise rounds once at double
    // precision where the engine rounds at extended precision (they can part only on a product
    // within a rounding step of a whole number).
    let product = cost.to_bits() as f64 / ONE_BITS * (f64::from(unit) * f64::from(handicap));
    let whole = product.trunc().clamp(-(LIMIT as f64), LIMIT as f64) as i64;
    Fixed::from_bits(whole << 32)
}

/// An authored amount times [`Economy::amount_factor`], in single precision and not truncated.
pub(crate) fn scaled_amount(amount: Fixed, factor: Option<f32>) -> Fixed {
    factor.map_or(amount, |m| Fixed::from_f64(f64::from(amount.to_f32() * m)))
}

/// `cost` per resource id with the seat race's latinum factor and unused resources applied
/// ([`Economy::scaled_cost`]).
pub(crate) fn scaled_by(latinum_scale: Fixed, unused: &[bool], cost: &[Fixed]) -> Vec<Fixed> {
    cost.iter()
        .enumerate()
        .map(|(i, &c)| match i {
            _ if unused.get(i) == Some(&true) => Fixed::ZERO,
            LATINUM if latinum_scale != Fixed::ONE => mul(c, latinum_scale),
            _ => c,
        })
        .collect()
}

/// [`Fixed::ONE`]'s bits as a double.
const ONE_BITS: f64 = 4_294_967_296.0;

/// A team pool value kept within the bounds every pool edit writes.
pub(crate) fn bound(v: Fixed) -> Fixed {
    Fixed::from_bits(v.to_bits().clamp(-(LIMIT << 32), LIMIT << 32))
}

impl Economy {
    pub(crate) fn latinum_stock(&self, player: PlayerId) -> Fixed {
        self.stock.iter().find(|row| row.0 == player).map_or(Fixed::ZERO, |row| row.1[LATINUM])
    }

    pub(crate) fn seat_rule(&self, player: PlayerId) -> SeatRaceRule {
        self.seat.binary_search_by_key(&player, |r| r.0).map_or_else(|_| SeatRaceRule::default(), |i| self.seat[i].1)
    }

    pub(crate) fn set_seat_rule(&mut self, player: PlayerId, rule: SeatRaceRule) {
        match (self.seat.binary_search_by_key(&player, |r| r.0), rule == SeatRaceRule::default()) {
            (Ok(i), true) => {
                self.seat.remove(i);
            }
            (Ok(i), false) => self.seat[i].1 = rule,
            (Err(i), false) => self.seat.insert(i, (player, rule)),
            (Err(_), true) => {}
        }
    }

    /// The factor on the latinum part of what `player` pays for a build: 0 for
    /// a team of a race the data frees of latinum (stock Armada II's Borg), else 1.
    pub fn latinum_scale(&self, player: PlayerId) -> Fixed {
        self.seat_rule(player).latinum_scale
    }

    /// Whether `player`'s builds take crew from the team (the race's `usesCrew`).
    pub fn uses_crew(&self, player: PlayerId) -> bool {
        !self.seat_rule(player).crew_free
    }

    /// `cost` per resource id as `player` pays it: nothing for a resource the
    /// seat race does not use (`uses<resource> = 0`), and the latinum factor.
    pub fn scaled_cost(&self, player: PlayerId, cost: &[Fixed]) -> Vec<Fixed> {
        let rule = self.seat_rule(player);
        scaled_by(rule.latinum_scale, &rule.unused, cost)
    }

    /// What the sim view carries of `player`'s build-cost rules, for a seat that has any.
    pub(crate) fn cost_rule_rows(&self, players: impl Iterator<Item = PlayerId>) -> Vec<crate::view::CostRule> {
        players
            .filter_map(|player| {
                let rule = self.seat_rule(player);
                let factor = self.cost_handicap(player).map(f32::to_bits);
                let unit_cost = self.unit_cost;
                if !self.extra_free && rule == SeatRaceRule::default() && factor.is_none() && unit_cost.is_none() { return None; }
                let mut unused = rule.unused.to_vec();
                if self.extra_free { unused.resize(8, true); }
                Some(crate::view::CostRule {
                    player,
                    latinum_scale: rule.latinum_scale,
                    unused,
                    factor,
                    unit_cost,
                    crew_free: rule.crew_free,
                })
            })
            .collect()
    }

    fn adjust_of(&self, player: PlayerId) -> (Fixed, Fixed) {
        self.adjust.binary_search_by_key(&player, |r| r.0).map_or((Fixed::ZERO, Fixed::ZERO), |i| (self.adjust[i].1, self.adjust[i].2))
    }

    /// Roots `Player.maxCrew` writes the capacity raw: what it added to the
    /// derived capacity, and what later capacity changes then shift.
    pub fn crew_capacity_adjust(&self, player: PlayerId) -> Fixed {
        self.adjust_of(player).0
    }

    /// Armada I `AddOfficers` / `SetOfficers` write the officer count: the
    /// offset from the count of live and reserved actors.
    pub fn officer_adjust(&self, player: PlayerId) -> Fixed {
        self.adjust_of(player).1
    }

    fn set_adjust(&mut self, player: PlayerId, capacity: Option<Fixed>, officers: Option<Fixed>) {
        let (c, o) = self.adjust_of(player);
        let row = (player, capacity.map_or(c, bound), officers.map_or(o, bound));
        let empty = row.1 == Fixed::ZERO && row.2 == Fixed::ZERO;
        match (self.adjust.binary_search_by_key(&player, |r| r.0), empty) {
            (Ok(i), true) => {
                self.adjust.remove(i);
            }
            (Ok(i), false) => self.adjust[i] = row,
            (Err(i), false) => self.adjust.insert(i, row),
            (Err(_), true) => {}
        }
    }

    /// Sets the computer seats' build-cost handicaps ([`crate::ai_handicap::rows`]), at the start
    /// or from a snapshot.
    pub(crate) fn set_ai_cost(&mut self, rows: crate::ai_handicap::Rows) {
        self.ai_cost = rows;
    }

    /// The computer seats' build-cost handicap rows, for a snapshot.
    pub(crate) fn ai_cost_rows(&self) -> &crate::ai_handicap::Rows {
        &self.ai_cost
    }

    /// Sets the match's unit cost modifier ([`crate::ai_handicap::unit_cost`]), at the start or
    /// from a snapshot.
    pub(crate) fn set_unit_cost(&mut self, unit: Option<u32>) {
        self.unit_cost = unit;
    }

    /// The match's unit cost modifier, `f32` bits, for a snapshot; `None` for one.
    pub(crate) fn unit_cost(&self) -> Option<u32> {
        self.unit_cost
    }

    /// A computer seat's cost handicap outside a scripted mission ([`crate::ai_handicap`]); `None`
    /// for one.
    pub(crate) fn cost_handicap(&self, player: PlayerId) -> Option<f32> {
        crate::ai_handicap::factor(&self.ai_cost, player)
    }

    /// The factors `player`'s team pays its costs with, `(unit cost modifier, handicap)`: `None`
    /// when both are one.
    pub(crate) fn cost_factors(&self, player: PlayerId) -> Option<(f32, f32)> {
        let handicap = self.cost_handicap(player);
        let unit = self.unit_cost.map(f32::from_bits);
        (handicap.is_some() || unit.is_some()).then(|| (unit.unwrap_or(1.0), handicap.unwrap_or(1.0)))
    }

    /// The factor the Fleet Operations hooks scale a unit's authored `destroyed*Cost`,
    /// `recycle<Resource>` and `rankup<Resource>` amounts and a hook weapon's costs by: the match's
    /// unit cost modifier times a computer seat's cost handicap, that product rounded to single
    /// precision (read from the hooks, static); `None` for one.
    pub(crate) fn amount_factor(&self, player: PlayerId) -> Option<f32> {
        self.cost_factors(player).map(|(unit, handicap)| unit * handicap)
    }

    /// `cost` per resource id as `player` pays it for a build ([`Economy::scaled_cost`]), times the
    /// match's unit cost modifier and a computer seat's cost handicap, truncated to a whole number
    /// as the Armada II family's build-cost getters return it (read from the executables and hooks,
    /// static). Crew and officers are not part of `cost` and are never scaled.
    pub fn build_cost(&self, player: PlayerId, cost: &[Fixed]) -> Vec<Fixed> {
        let mut scaled = self.scaled_cost(player, cost);
        if self.extra_free {
            for amount in scaled.iter_mut().skip(sta_content::resources::SLOTS) { *amount = Fixed::ZERO; }
        }
        if let Some((unit, handicap)) = self.cost_factors(player) {
            for c in scaled.iter_mut().take(sta_content::resources::SLOTS) { *c = handicapped_cost(*c, unit, handicap); }
        }
        scaled
    }

    /// `cost` per resource id as `player` pays it for the use of a Fleet Operations hook weapon: times
    /// [`Economy::amount_factor`], in single precision and not truncated (read from the hooks, static). Interim: a
    /// resource the seat race does not use is free, as in [`Economy::scaled_cost`]; the hooks take it.
    pub(crate) fn weapon_cost(&self, player: PlayerId, cost: &[Fixed]) -> Vec<Fixed> {
        let factor = self.amount_factor(player);
        self.scaled_cost(player, cost).into_iter().map(|c| scaled_amount(c, factor)).collect()
    }

    /// One scripted team-pool edit. `capacity` is the derived crew capacity
    /// without the script offset. The officer arguments carry the census,
    /// its effective capacity, and whether to edit available officers.
    pub(crate) fn team_op(&mut self, player: PlayerId, op: TeamOp, x: Fixed, derived_capacity: Option<Fixed>, officers: Option<(Fixed, Fixed, bool)>) -> bool {
        let offset = self.crew_capacity_adjust(player);
        let capacity = derived_capacity.map(|c| add(c, offset));
        match op {
            TeamOp::CrewAddA2 | TeamOp::CrewSetA2 | TeamOp::CrewAddA1 | TeamOp::CrewSetA1 => {
                let Some(capacity) = capacity else { return false };
                let pool = self.crew_of(player).unwrap_or(Fixed::ZERO);
                let to = crew_pool_after(op, pool, x, capacity).expect("a crew op");
                let limit = self.officer_base(player);
                self.set_personnel(player, Some(bound(to)), limit);
                true
            }
            TeamOp::CapacityRaw => {
                let Some(derived) = derived_capacity else { return false };
                self.set_adjust(player, Some(Fixed::from_bits(x.to_bits().saturating_sub(derived.to_bits()))), None);
                true
            }
            TeamOp::OfficersAddA1 | TeamOp::OfficersSetA1 => {
                let Some((census, cap, available)) = officers else { return false };
                let used = add(census, self.officer_adjust(player));
                let current = if available { Fixed::from_bits(cap.to_bits().saturating_sub(used.to_bits())) } else { used };
                let next = officer_count_after(op, current, x, cap).expect("an officer op");
                let next_used = if available { Fixed::from_bits(cap.to_bits().saturating_sub(next.to_bits())) } else { next };
                let adjust = Fixed::from_bits(next_used.to_bits().saturating_sub(census.to_bits()));
                self.set_adjust(player, None, Some(bound(adjust)));
                true
            }
            TeamOp::ResourceAdd(_) | TeamOp::DilithiumCapacityA1 | TeamOp::DilithiumSetA1 | TeamOp::DilithiumAddA1 => false,
        }
    }

    pub(super) fn hash_adjust(&self, h: &mut Fnv) {
        if self.adjust.is_empty() {
            return;
        }
        h.u64(0x6164_6a75_7374_7631);
        h.u64(self.adjust.len() as u64);
        for &(player, capacity, officers) in &self.adjust {
            h.u64(u64::from(player.0));
            h.fixed(capacity);
            h.fixed(officers);
        }
    }

    pub(crate) fn adjust_rec(&self) -> Vec<(PlayerId, i64, i64)> {
        self.adjust.iter().map(|&(p, c, o)| (p, c.to_bits(), o.to_bits())).collect()
    }

    pub(crate) fn restore_adjust(&mut self, rows: Vec<(PlayerId, i64, i64)>, players: &[(PlayerId, sta_core::TeamId)]) -> Result<(), &'static str> {
        let limit = LIMIT << 32;
        if rows.windows(2).any(|w| w[0].0 >= w[1].0)
            || rows.iter().any(|&(p, c, o)| !players.iter().any(|q| q.0 == p) || (c == 0 && o == 0) || c.unsigned_abs() > limit as u64 || o.unsigned_abs() > limit as u64)
        {
            return Err("invalid team adjustment rows");
        }
        self.adjust = rows.into_iter().map(|(p, c, o)| (p, Fixed::from_bits(c), Fixed::from_bits(o))).collect();
        Ok(())
    }
}
