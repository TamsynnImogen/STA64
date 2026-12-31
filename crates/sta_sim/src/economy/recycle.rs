//! Decommissioning and recycling (SIM-45, first slice). Evidence: **S** read from the
//! executable, static; **D** read from data; **ours** STA64's own choice; nothing measured.
//!
//! - *Order (S).* `Order::Decommission { units, yard }` for live, finished, own crafts and
//!   stations that a script has not made undecommissionable (`SetCanBeDecommissioned`).
//!   Roots also refuses a station while a launched hostile transporter party is in
//!   flight to it (D: installed Roots `Engine_Changelog.txt:64`; exact pulse timing ours).
//! - *Where (S, D).* A station, or a craft with `recyclesInPlace = 1`, is recycled where it
//!   stands. Any other craft goes to the named yard when it is one of its owner's live,
//!   finished yards that take decommissioned ships (`decommissionFacility`, resolved per profile
//!   at load: on by default for the Armada II family's shipyard class, off for its starbase
//!   class, none in Armada I), else to the best such yard: the highest
//!   `dilithium fraction x dilithium cost + metal fraction x metal cost - 0.1 x distance`. No yard,
//!   no order for that craft.
//! - *At the yard (S; queue ours).* The craft flies until it is [`DOCK_GAP`] off the yard's
//!   surface. The original puts it in the yard's repair queue; here each yard has its own
//!   decommission queue, the head is taken, the others hold [`WAIT_GAP`] off (ours).
//! - *Time (S, D).* The recycle takes the unit's build time times `DECONSTRUCT_PERCENT_TIME`
//!   (`RTS_CFG.h`; absent: stock Armada II's 0.67, ours). The match's build-time modifier
//!   scales it (S): stock Armada II takes the share of the scaled build time, the Fleet
//!   Operations hooks scale their recycle time by their own class test.
//! - *Refund (S, D).* Dilithium and metal cost times the yard's `dilithiumRecyclingFraction` /
//!   `metalRecyclingFraction`, else the yard's race's `recycleDilithiumFraction` /
//!   `recycleMetalFraction`; in place, the unit's race's (default 0.8, S). Biomatter cost times
//!   `cfgBIOMATTER_RECYCLE_FRACTION` (absent: 0). The unit's crew goes back to the team pool
//!   (A2 `AddCrew`). Latinum is not returned. Then the unit leaves the world without dying.
//!   The costs are what the owner pays for a build at that moment ([`crate::economy::Economy::build_cost`]):
//!   the engine and the Fleet Operations 4 and Roots hooks read them through the team's cost
//!   getters (S). The Fleet Operations 3 hook pays no fractions: only the authored amounts below,
//!   so a unit that sets none returns its crew alone (S); there the fractions only choose the yard.
//! - *End (S, ours).* Any other order, the yard's loss or the unit's end stops it; nothing is
//!   refunded then.
//!
//! - *FO/Roots keys (S).* A unit that sets any
//!   of `recycleDilithium` / `recycleLatinum` / `recycleMetal` / `recycleBiomatter` returns those
//!   amounts instead of the fractions (the crew still goes back), each times the owner's cost factor
//!   (unit cost modifier times a computer seat's handicap), not truncated; `recycleTime` (seconds) replaces
//!   build time x `DECONSTRUCT_PERCENT_TIME`. The hooks multiply that base by the owner's
//!   computer build-time factor (slider times level handicap, any game type, read from the hooks,
//!   static) and then by the setup modifier for the classes it scales.
//!
//! Not done: `destroyedBiomatterCost`, `recycler`
//! / `recycleExchangeRate`, Roots' rule
//! against decommissioning a ship being boarded, between-pulse boarding state, the Borg
//! holding beam, and the shared yard queue.
//!
//! Never done: `eventDecommission`. No game reads it; a decommission order always says the
//! fixed ship or station decommission line (read from the executable, static).

use serde::{Deserialize, Serialize};
use sta_content::ContentDb;
use sta_core::{EntityId, Fixed, PlayerId, Tick, Vec3};

use super::rules::{RecycleCost, RecycleRules, RecycleTime};
use crate::Sim;
use crate::avoid::has_reached_station;
use crate::command::TeamOp;
use crate::view::UnitFlags;
use crate::world::{Entity, EntityKind, Fnv};

/// Surface gap at which the head of a yard's decommission queue is taken (S: radius + 20).
pub const DOCK_GAP: Fixed = Fixed::from_bits(20 << 32);
/// Surface gap at which a waiting craft holds (ours).
pub const WAIT_GAP: Fixed = Fixed::from_bits(150 << 32);
/// The engine's race recycle fraction when the race ODF sets none (S).
const RACE_DEFAULT_FRACTION: Fixed = Fixed::from_bits(3_435_973_837);
/// `DECONSTRUCT_PERCENT_TIME` when the header has none (stock A2's value, ours).
const DEFAULT_DECONSTRUCT: Fixed = Fixed::from_bits(2_877_628_088);

/// One unit being decommissioned.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Job {
    /// `None`: in place.
    pub yard: Option<EntityId>,
    /// Ticks of recycling left once started; `None` while it travels or waits.
    pub left: Option<Tick>,
}

/// A unit whose recycling has started, for the client to draw ([`Sim::recycle_view`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecycleView {
    pub unit: EntityId,
    /// Ticks still to go, of the `ticks` the whole recycle takes.
    pub left: Tick,
    pub ticks: Tick,
}

/// Every unit being decommissioned, in the order the orders came.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Recycles {
    jobs: Vec<(EntityId, Job)>,
}

/// The snapshot form of [`Recycles`] (format 38).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecyclesRec {
    pub version: u8,
    pub jobs: Vec<(EntityId, Job)>,
}

impl Recycles {
    pub fn is_empty(&self) -> bool {
        self.jobs.is_empty()
    }

    /// The craft a yard has started to take apart, ascending id.
    pub(crate) fn started_at_yard(&self) -> Vec<EntityId> {
        let mut out: Vec<EntityId> = self.jobs.iter().filter(|(_, j)| j.yard.is_some() && j.left.is_some()).map(|&(id, _)| id).collect();
        out.sort_unstable();
        out
    }

    pub fn job_of(&self, id: EntityId) -> Option<Job> {
        self.jobs.iter().find(|(u, _)| *u == id).map(|(_, j)| *j)
    }

    pub(crate) fn end(&mut self, id: EntityId) {
        self.jobs.retain(|(u, _)| *u != id);
    }

    /// An entity left the world: as the unit or as its yard.
    pub(crate) fn remove_entity(&mut self, id: EntityId) {
        self.jobs.retain(|(u, j)| *u != id && j.yard != Some(id));
    }

    pub(crate) fn hash_into(&self, h: &mut Fnv) {
        if self.jobs.is_empty() {
            return;
        }
        h.str("recycles-v1");
        h.u64(self.jobs.len() as u64);
        for (u, j) in &self.jobs {
            h.u64(u64::from(u.0));
            h.u64(j.yard.map_or(0, |y| u64::from(y.0) + 1));
            h.u64(j.left.map_or(0, |t| t + 1));
        }
    }

    pub(crate) fn to_rec(&self) -> RecyclesRec {
        let Recycles { jobs } = self;
        RecyclesRec { version: 1, jobs: jobs.clone() }
    }

    /// No unit twice, none its own yard, every id in the world.
    pub(crate) fn from_rec(rec: RecyclesRec, exists: impl Fn(EntityId) -> bool) -> Option<Recycles> {
        if rec.version != 1 {
            return None;
        }
        let mut seen: Vec<EntityId> = rec.jobs.iter().map(|(u, _)| *u).collect();
        let n = seen.len();
        seen.sort();
        seen.dedup();
        let ok = seen.len() == n && rec.jobs.iter().all(|(u, j)| exists(*u) && j.yard.is_none_or(|y| y != *u && exists(y)));
        ok.then_some(Recycles { jobs: rec.jobs })
    }
}

fn alive(e: &Entity) -> bool {
    e.hull[0] > Fixed::ZERO && !e.flags.contains(UnitFlags::DYING) && e.progress.is_none_or(|p| p >= Fixed::ONE)
}

/// Saturating `a x b`.
fn mul(a: Fixed, b: Fixed) -> Fixed {
    Fixed::from_bits(((i128::from(a.to_bits()) * i128::from(b.to_bits())) >> 32).clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64)
}

fn dist(a: Vec3, b: Vec3) -> Fixed {
    let d = |p: Fixed, q: Fixed| i128::from(p.to_bits()) - i128::from(q.to_bits());
    let (dx, dz) = (d(a.x, b.x), d(a.z, b.z));
    Fixed::from_bits(((dx * dx + dz * dz) >> 32).min(i128::from(i64::MAX)) as i64).sqrt()
}

/// The ticks a unit of `def` recycles for: its `recycleTime` (seconds) where set, else `percent` of its
/// build time, scaled by the owner's computer factor `ai` (`crate::ai_handicap`) and the match's
/// build time option `setup` as `time` says.
pub(super) fn recycle_ticks(time: RecycleTime, def: &sta_content::UnitDef, percent: Fixed, ai: Option<f64>, setup: Option<f32>) -> Fixed {
    let base = |build: u64| match def.repair.recycle_time {
        Some(t) => mul(t, Fixed::from_int(sta_core::TICK_HZ as i32)),
        None => mul(Fixed::from_int(build.min(i32::MAX as u64) as i32), percent),
    };
    match time {
        RecycleTime::ShareOfScaledBuildTime => base(def.build.ticks_for(ai, setup)),
        RecycleTime::ScaledAfterwards => {
            let mut ticks = base(def.build.ticks);
            if let Some(ai) = ai {
                ticks = mul(ticks, Fixed::from_f64(ai));
            }
            // The classes it scales: `sta_content::build_time::SetupScale`.
            if def.build.setup_scale.recycle && let Some(setup) = setup {
                ticks = mul(ticks, Fixed::from_f64(f64::from(setup)));
            }
            ticks
        }
    }
}

impl Sim {
    /// The units whose recycling has started, by id.
    pub fn recycle_view(&self) -> Vec<RecycleView> {
        let Some(db) = self.content.as_deref() else { return Vec::new() };
        let mut rows: Vec<RecycleView> = self.recycles.jobs.iter()
            .filter_map(|&(unit, job)| {
                let left = job.left?;
                let ticks = self.recycle_length(db, self.units.get(unit)?)?;
                Some(RecycleView { unit, left, ticks: ticks.max(left).max(1) })
            })
            .collect();
        rows.sort_by_key(|r| r.unit);
        rows
    }

    /// The whole ticks the recycling of `u` takes.
    fn recycle_length(&self, db: &ContentDb, u: &Entity) -> Option<Tick> {
        let percent = db.rules().cfg.deconstruct_percent_time.unwrap_or(DEFAULT_DECONSTRUCT).max(Fixed::ZERO);
        let times = self.production.build_times();
        let ticks = recycle_ticks(RecycleRules::of(db.profile()).time, db.unit(u.def)?, percent, times.ai(u.owner), times.setup);
        Some((ticks.to_bits() >> 32).max(0) as Tick)
    }

    /// A race's recycle fractions (dilithium, metal), the engine's 0.8 where it sets none.
    fn race_recycle(db: &ContentDb, race: &str) -> (Fixed, Fixed) {
        let r = db.rules().race_repair_of(race).unwrap_or_default();
        (r.recycle_dilithium.unwrap_or(RACE_DEFAULT_FRACTION), r.recycle_metal.unwrap_or(RACE_DEFAULT_FRACTION))
    }

    /// The costs the recycle fractions apply to ([`RecycleRules::cost`]), to compare facilities and to
    /// pay. The price paid is the team's cost getters': race rules, unit cost modifier and computer
    /// handicap, truncated (read from the executable and the hooks, static).
    fn recycle_cost<'a>(
        &self,
        db: &ContentDb,
        owner: PlayerId,
        def: &'a sta_content::UnitDef,
    ) -> std::borrow::Cow<'a, [Fixed]> {
        let price_paid = match RecycleRules::of(db.profile()).cost {
            RecycleCost::Listed => false,
            RecycleCost::PricePaid => true,
            RecycleCost::PricePaidWithoutAmounts => db.scaled_recycle_cost() && def.repair.recycle_amounts.is_none(),
        };
        if price_paid {
            self.economy.build_cost(owner, &def.build.cost).into()
        } else {
            def.build.cost.as_slice().into()
        }
    }

    /// A yard's fractions: its own keys, else its race's.
    fn yard_fractions(&self, db: &ContentDb, yard: EntityId) -> (Fixed, Fixed) {
        let race = self.unit_race(yard).unwrap_or("").to_owned();
        let (rd, rm) = Self::race_recycle(db, &race);
        let def = self.units.get(yard).and_then(|y| db.unit(y.def));
        (def.and_then(|d| d.repair.dilithium_recycling).unwrap_or(rd), def.and_then(|d| d.repair.metal_recycling).unwrap_or(rm))
    }

    /// A live, finished yard of `owner` ([`alive`] asks both) that takes decommissioned ships.
    fn decommission_yard_stands(&self, db: &ContentDb, yard: EntityId, owner: PlayerId) -> bool {
        self.units.get(yard).is_some_and(|y| {
            y.owner == owner && alive(y) && y.kind == EntityKind::Station && db.unit(y.def).is_some_and(|d| d.repair.decommission_facility == Some(true))
        })
    }

    /// A yard a new order may send a ship to: one that stands ([`Sim::decommission_yard_stands`]) and is not being
    /// taken apart itself, or the ship would be left on its way when the yard goes (STA64's own rule; not measured).
    /// The ships already in its line keep their place for as long as it stands ([`Sim::step_recycles`]).
    fn decommission_yard_ok(&self, db: &ContentDb, yard: EntityId, owner: PlayerId) -> bool {
        self.decommission_yard_stands(db, yard, owner) && self.recycles.job_of(yard).is_none()
    }

    /// `Order::Decommission`.
    pub(crate) fn apply_decommission(&mut self, player: PlayerId, units: &[EntityId], yard: Option<EntityId>) -> bool {
        let Some(db) = self.content.clone() else { return false };
        let rules = RecycleRules::of(db.profile());
        let mut ids = units.to_vec();
        ids.sort();
        ids.dedup();
        // Stations first: a yard of the same order takes none of its ships, whatever their ids.
        ids.sort_by_key(|&id| self.units.get(id).is_none_or(|u| u.kind != EntityKind::Station));
        let mut taken = Vec::new();
        for id in ids {
            let Some(u) = self.units.get(id) else { continue };
            let Some(def) = db.unit(u.def) else { continue };
            if !matches!(u.kind, EntityKind::Craft | EntityKind::Station)
                || !alive(u)
                || (player.is_player() && u.owner != player)
                || self.switches.get(id).no_decommission
                || self.recycles.job_of(id).is_some()
                || (rules.boarding_party_blocks_station && u.kind == EntityKind::Station && self.has_incoming_hostile_party(id, u.owner))
            {
                continue;
            }
            let owner = u.owner;
            let in_place = u.kind == EntityKind::Station || def.repair.recycles_in_place == Some(true);
            let at = if in_place {
                None
            } else {
                let chosen = match yard {
                    Some(y) if self.decommission_yard_ok(&db, y, owner) => Some(y),
                    _ => {
                        let paid = self.recycle_cost(&db, owner, def);
                        let (dc, mc) = (
                            paid.first().copied().unwrap_or(Fixed::ZERO),
                            paid.get(2).copied().unwrap_or(Fixed::ZERO),
                        );
                        let pos = u.pos;
                        let mut best: Option<(Fixed, EntityId)> = None;
                        for y in self.units.iter() {
                            if !self.decommission_yard_ok(&db, y.id, owner) {
                                continue;
                            }
                            let (fd, fm) = self.yard_fractions(&db, y.id);
                            let score = mul(fd, dc) + mul(fm, mc) - mul(dist(pos, y.pos), Fixed::from_bits(429_496_730));
                            if best.is_none_or(|(b, _)| score > b) {
                                best = Some((score, y.id));
                            }
                        }
                        best.map(|(_, y)| y)
                    }
                };
                let Some(y) = chosen else { continue };
                Some(y)
            };
            self.recycles.jobs.push((id, Job { yard: at, left: None }));
            taken.push(id);
        }
        if taken.is_empty() {
            return false;
        }
        // Like every order that replaces what a unit is doing.
        self.weapons.stop_attack(&self.units, player, &taken);
        self.economy.cancel(self.content.as_deref(), &self.units, player, &taken);
        self.production.cancel(&db, &self.units, &mut self.economy, player, &taken);
        self.clear_scripted(player, &taken);
        for &id in &taken {
            self.repairs.end(id);
            self.colonies.end_process(id, false);
            self.set_target(id, None);
        }
        true
    }

    /// What other orders do to a unit being decommissioned: they stop it.
    pub(crate) fn recycles_after_order(&mut self, player: PlayerId, order: &crate::command::Order) {
        use crate::command::Order;
        if self.recycles.is_empty() {
            return;
        }
        let units: &[EntityId] = match order {
            Order::Decommission { .. } => return,
            Order::Stop { units }
            | Order::StandDown { units }
            | Order::StopKeepingQueue { units }
            | Order::Move { units, .. }
            | Order::MoveWarp { units, .. }
            | Order::Attack { units, .. }
            | Order::TacticalAttack { units, .. }
            | Order::Mine { units, .. }
            | Order::Patrol { units, .. }
            | Order::SearchAndDestroy { units }
            | Order::Scout { units }
            | Order::AttackAny { units }
            | Order::AttackPoint { units, .. }
            | Order::TacticalAttackPoint { units, .. }
            | Order::Guard { units, .. }
            | Order::Colonize { units, .. }
            | Order::Transport { units, .. }
            | Order::Repair { units, .. } => units,
            Order::Build { builder, .. } | Order::BuildFacing { builder, .. } => std::slice::from_ref(builder),
            _ => return,
        };
        for &id in units {
            if self.units.get(id).is_some_and(|u| !player.is_player() || u.owner == player) {
                self.recycles.end(id);
            }
        }
    }

    /// One tick of every decommission.
    pub(crate) fn step_recycles(&mut self) {
        if self.recycles.is_empty() {
            return;
        }
        let Some(db) = self.content.clone() else { return };
        let mut heads: Vec<EntityId> = Vec::new();
        let mut done: Vec<EntityId> = Vec::new();
        for (id, job) in self.recycles.jobs.clone() {
            let Some(u) = self.units.get(id) else { continue };
            let Some(ticks) = self.recycle_length(&db, u) else { continue };
            // A yard that is being taken apart itself goes on with its line while it stands; new orders pass it by.
            let valid = alive(u) && job.yard.is_none_or(|y| self.decommission_yard_stands(&db, y, u.owner));
            if !valid {
                self.recycles.end(id);
                if u.kind == EntityKind::Craft {
                    self.set_target(id, None);
                }
                continue;
            }
            let start = |left: Option<Tick>| left.unwrap_or(ticks);
            let left = match job.yard {
                None => Some(start(job.left)),
                Some(y) => {
                    let Some(yd) = self.units.get(y) else { continue };
                    let (docks, waits) = (has_reached_station(&db, u, yd, DOCK_GAP), has_reached_station(&db, u, yd, WAIT_GAP));
                    let ypos = yd.pos;
                    let head = !heads.contains(&y);
                    if head {
                        heads.push(y);
                    }
                    if job.left.is_some() {
                        job.left
                    } else if head && docks {
                        self.set_target(id, None);
                        Some(start(None))
                    } else {
                        let hold = !head && waits;
                        self.set_target(id, if hold { None } else { Some(ypos) });
                        None
                    }
                }
            };
            // The craft counts the time down and the yard starts and ends the work, each in its own update.
            let skipped = |id| self.specials.update_skipped(db.profile(), id, self.clock);
            let next = match job.yard.is_some_and(skipped) {
                true if job.left.is_none() => None,
                yard => left.map(|t| if skipped(id) { t } else { t.saturating_sub(1).max(Tick::from(yard)) }),
            };
            if next == Some(0) {
                done.push(id);
            }
            if let Some((_, j)) = self.recycles.jobs.iter_mut().find(|(u, _)| *u == id) {
                j.left = next;
            }
        }
        for id in done {
            self.finish_recycle(&db, id);
        }
    }

    /// The refund and the unit's exit.
    fn finish_recycle(&mut self, db: &ContentDb, id: EntityId) {
        let Some(job) = self.recycles.job_of(id) else { return };
        self.recycles.end(id);
        let Some(u) = self.units.get(id) else { return };
        let Some(def) = db.unit(u.def) else { return };
        let owner = u.owner;
        let crew = u.crew.map_or(Fixed::ZERO, |c| c[0]);
        let (fd, fm) = match job.yard {
            Some(y) => self.yard_fractions(db, y),
            None => {
                let race = self.unit_race(id).unwrap_or("").to_owned();
                Self::race_recycle(db, &race)
            }
        };
        let bio = db.rules().cfg.biomatter_recycle_fraction.unwrap_or(Fixed::ZERO).max(Fixed::ZERO);
        let paid = self.recycle_cost(db, owner, def);
        let cost = |i: usize| paid.get(i).copied().unwrap_or(Fixed::ZERO).max(Fixed::ZERO);
        // The hooks' amounts, times the owner's cost factor and not truncated (read from the three
        // hooks, static).
        let factor = self.economy.amount_factor(owner);
        let pays_fractions = RecycleRules::of(db.profile()).pays_fractions;
        let amounts = def.repair.recycle_amounts.or((!pays_fractions).then_some([Fixed::ZERO; 4]));
        let refund: Vec<(u8, Fixed)> = match amounts {
            Some(a) => (0u8..4).map(|s| (s, super::seat::scaled_amount(a[usize::from(s)], factor))).collect(),
            None => vec![(0u8, mul(cost(0), fd)), (2, mul(cost(2), fm)), (3, mul(cost(3), bio))],
        };
        for (slot, amount) in refund {
            if amount > Fixed::ZERO {
                self.edit_team_pool(owner, TeamOp::ResourceAdd(slot), amount);
            }
        }
        if crew > Fixed::ZERO {
            self.edit_team_pool(owner, TeamOp::CrewAddA2, crew);
        }
        self.retire(id);
    }
}
