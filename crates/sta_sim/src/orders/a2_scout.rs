//! The Armada II family's scout order beyond the unexplored-ground search: a computer player's
//! scouts roaming outside missions, and every scout's flight when attacked (stock Armada II,
//! Fleet Operations 3.x and 4, Roots: one routine the hooks and Roots' executable leave as it is;
//! read from the executables, static).
//!
//! - **Roaming.** A craft of a seat that sent a [`ScoutPlan`](crate::command::ScoutPlan) (the
//!   computer players outside missions) starts at its own position. Each step at its point
//!   (within [`ARRIVAL`], in 3D) or stalled (it has not moved more than one unit for more than
//!   [`STALL_SECONDS`]), it takes a random point of the map at the plan's chance and otherwise
//!   stays: with a chance of 0 it never leaves. The point is uniform over the map less
//!   `MAP_EDGE_BUFFER` on every side, at a height in the middle half of the map's, and must not
//!   lie inside a blocked part of the pathing grid (up to [`POINT_TRIES`] draws; the last stands).
//!   Other scouts keep the unexplored-ground search (`orders` module docs).
//! - **Flight.** A scout that is not at red alert, was hit by an enemy within the last second or has
//!   an armed enemy near that it could fight (within the larger of its `rangeScan` and its weapon
//!   range, stations too) and is not already fleeing flies to its flee point once; reaching it (or stalling, or a new point)
//!   ends the flight. The flee point is next to the nearest own shipyard or starbase that is not
//!   derelict (on the line from it to the scout, [`YARD_CLEARANCE`] times both class radii from its
//!   centre), or the scout's own position without one. A computer player's scout takes the first
//!   live `nebulaType` 4 nebula of the map instead, in map order whatever its distance: the
//!   engine's nearest-refuge search keeps a flag where the distance belongs, so the first
//!   candidate wins unless a later one lies strictly within one unit of the scout (then the last
//!   such), and the search answers a distance of one, which also leaves the
//!   least-threatened explored cell (its third candidate) no chance once such a nebula exists.
//!   The nebula's position is its drawn centre (a mission may move it).
//! - **Nebulae.** A person's scout leaves out every point in a nebula that does damage or switches
//!   shields off, near its start and over the whole map; a computer player's does not look
//!   ([`ScoutCaution`]).
//!
//! No computer player sets an alert, so its craft (red by default) do not flee unless a script
//! or a class's `defaultGreenAlert` set another level.

use serde::{Deserialize, Serialize};
use sta_core::{EntityId, Fixed, PlayerId, TICK_HZ, Tick, Vec3};

use super::rules::ScoutCaution;
use crate::Sim;
use crate::combat::targeting;
use crate::command::{AlertState, ScoutPlan};
use crate::world::{EntityKind, Fnv};

/// A scout within this distance of its point has reached it (an engine constant; read from the
/// executable, static).
pub(super) const ARRIVAL: Fixed = Fixed::from_int(100);
/// A scout that moved no more than one unit for longer than this has stalled (an engine
/// constant; read from the executable, static).
const STALL_SECONDS: u64 = 6;
/// Random map points tried before the last one stands (an engine constant; read from the
/// executable, static).
pub(super) const POINT_TRIES: usize = 100;
/// The flee point's distance from the yard's centre, in the two class radii summed (an engine
/// constant, 1.2; read from the executable, static).
const YARD_CLEARANCE: Fixed = Fixed::from_bits(5_153_960_755);

/// The per-craft state the Armada II family's scout keeps beyond the search.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScoutWatch {
    /// Flying to the flee point.
    pub(super) fleeing: bool,
    /// Roaming: the last position it moved more than one unit from, and when.
    pub(super) moved: Option<(Vec3, Tick)>,
}

impl ScoutWatch {
    pub(super) fn hash_into(self, h: &mut Fnv) {
        if self == ScoutWatch::default() {
            return;
        }
        h.str("a2-scout");
        h.u64(u64::from(self.fleeing));
        if let Some((at, tick)) = self.moved {
            for c in [at.x, at.y, at.z] {
                h.fixed(c);
            }
            h.u64(tick);
        }
    }
}

/// The computer players' scouting plans ([`ScoutPlan`]), ascending seat.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct ScoutPlans(Vec<(PlayerId, Fixed)>);

impl ScoutPlans {
    pub(crate) fn set(&mut self, player: PlayerId, plan: ScoutPlan) -> bool {
        if plan.roam < Fixed::ZERO || plan.roam > Fixed::ONE {
            return false;
        }
        match self.0.binary_search_by_key(&player, |r| r.0) {
            Ok(i) => self.0[i].1 = plan.roam,
            Err(i) => self.0.insert(i, (player, plan.roam)),
        }
        true
    }

    pub(crate) fn roam(&self, player: PlayerId) -> Option<Fixed> {
        self.0.binary_search_by_key(&player, |r| r.0).ok().map(|i| self.0[i].1)
    }

    pub(crate) fn rows(&self) -> &[(PlayerId, Fixed)] {
        let ScoutPlans(rows) = self;
        rows
    }

    /// Restore [`Self::rows`]; `None` out of order or out of range.
    pub(crate) fn from_rows(rows: Vec<(PlayerId, Fixed)>) -> Option<ScoutPlans> {
        let ordered = rows.windows(2).all(|w| w[0].0 < w[1].0);
        (ordered && rows.iter().all(|(_, r)| (Fixed::ZERO..=Fixed::ONE).contains(r))).then_some(ScoutPlans(rows))
    }

    pub(crate) fn hash_into(&self, h: &mut Fnv) {
        if self.0.is_empty() {
            return;
        }
        h.str("scout-plans");
        h.u64(self.0.len() as u64);
        for (player, roam) in &self.0 {
            h.u64(u64::from(player.0));
            h.fixed(*roam);
        }
    }
}

fn square(v: Fixed) -> u128 {
    let a = i128::from(v.to_bits()).unsigned_abs();
    a.saturating_mul(a)
}

fn distance_squared(a: Vec3, b: Vec3) -> u128 {
    square(a.x - b.x).saturating_add(square(a.y - b.y)).saturating_add(square(a.z - b.z))
}

impl Sim {
    /// The Armada II family's scout rules apply (not Armada I).
    pub(super) fn a2_scouting(&self) -> bool {
        self.content.as_deref().is_some_and(|db| db.profile() != sta_content::Profile::Sta1Classic)
    }

    /// The roaming chance of `owner`'s scouts, when `owner` is a computer player that sent a plan.
    pub(super) fn scout_roam(&self, owner: PlayerId) -> Option<Fixed> {
        if !self.a2_scouting() || !self.ai_seats.contains(&owner) {
            return None;
        }
        self.scout_plans.roam(owner)
    }

    /// One roaming step at `pos`: the destination it flies to next.
    pub(super) fn step_scout_roam(&mut self, pos: Vec3, chance: Fixed, dest: Option<Vec3>, watch: &mut ScoutWatch) -> Option<Vec3> {
        let (mut last, mut since) = watch.moved.unwrap_or((pos, self.clock));
        if distance_squared(pos, last) > square(Fixed::ONE) {
            (last, since) = (pos, self.clock);
        }
        watch.moved = Some((last, since));
        let stalled = self.clock.saturating_sub(since) > STALL_SECONDS * u64::from(TICK_HZ);
        let aim = dest.unwrap_or(pos);
        if distance_squared(pos, aim) >= square(ARRIVAL) && !stalled {
            return Some(aim);
        }
        watch.fleeing = false;
        let draw = chance >= Fixed::ONE || (chance > Fixed::ZERO && self.random_unit() < chance);
        if draw && let Some(point) = self.scout_map_point() {
            return Some(point);
        }
        Some(aim)
    }

    /// A random point of the map for a roaming scout, or `None` without map bounds.
    fn scout_map_point(&mut self) -> Option<Vec3> {
        let (lo, hi) = self.bounds?;
        let edge = self.content.as_deref().and_then(|db| db.rules().cfg.map_edge_buffer).unwrap_or(Fixed::ZERO).max(Fixed::ZERO);
        let terrain = self.pathing_target_terrain();
        let two = Fixed::from_int(2);
        let mut point = None;
        for _ in 0..POINT_TRIES {
            let (a, b, c) = (self.random_unit(), self.random_unit(), self.random_unit());
            let height = hi.y - lo.y;
            let p = Vec3 {
                x: lo.x + edge + a * (hi.x - lo.x - edge * two).max(Fixed::ZERO),
                y: lo.y + height / Fixed::from_int(4) + b * height / two,
                z: lo.z + edge + c * (hi.z - lo.z - edge * two).max(Fixed::ZERO),
            };
            point = Some(p);
            if terrain.allows(p) {
                break;
            }
        }
        point
    }

    /// Whether `id` (at `owner`'s orders) starts to flee this step, and where to. `seen`: the units its owner sees,
    /// `None` without seats.
    pub(super) fn scout_flight(&self, id: EntityId, pos: Vec3, owner: PlayerId, watch: ScoutWatch, seen: Option<&[EntityId]>) -> Option<Vec3> {
        if !self.a2_scouting() || watch.fleeing || self.alert_of(id) == AlertState::Red {
            return None;
        }
        let hit = self.alerts.since_hit(id, self.clock).is_some_and(|age| age < u64::from(TICK_HZ));
        (hit || self.armed_enemy_near(id, seen)).then(|| self.scout_flee_point(id, pos, owner))
    }

    /// Whether an enemy with a regular weapon that `id` sees and may fight is within the larger of its `rangeScan` and
    /// its weapon range, centre to centre, where the game's scouts mind one.
    fn armed_enemy_near(&self, id: EntityId, seen: Option<&[EntityId]>) -> bool {
        let Some((db, u)) = self.content.as_deref().zip(self.units.get(id)) else { return false };
        let Some(def) = db.unit(u.def).filter(|_| ScoutCaution::of(db.profile()).flees_an_armed_enemy) else { return false };
        let reach = def.sensor.max(crate::movement::approach::attack_range(db, def).unwrap_or(Fixed::ZERO));
        let dip = crate::relations::Diplomacy::new(&self.players, &self.relations).with_unlike(&self.enemy_of_all);
        let derelicts = targeting::Derelicts::of(&self.subsystems, &self.attrs, &self.ai_seats, &self.idle_seats);
        self.units.iter().any(|t| {
            distance_squared(u.pos, t.pos) <= square(reach)
                && db.unit(t.def).is_some_and(|def| crate::combat::weapons::armed(db, def))
                && targeting::candidate(db, u, t, dip, &self.perception, seen, Some(&self.switches), derelicts)
                && !self.nebula_hides(db, u, t)
        })
    }

    /// Whether `owner`'s scouts leave a point in a harmful nebula out ([`ScoutCaution`]).
    pub(super) fn scouts_mind_nebulae(&self, owner: PlayerId) -> bool {
        self.content.as_deref().is_some_and(|db| ScoutCaution::of(db.profile()).persons_avoid_harmful_nebulae) && !self.a2_computer_seat(owner)
    }

    fn scout_flee_point(&self, id: EntityId, pos: Vec3, owner: PlayerId) -> Vec3 {
        let Some(db) = self.content.as_deref() else { return pos };
        let radius = |e: &crate::world::Entity| db.unit(e.def).map_or(Fixed::ZERO, sta_content::UnitDef::class_radius);
        let own = self.units.get(id).map_or(Fixed::ZERO, radius);
        let mut nearest: Option<(u128, &crate::world::Entity)> = None;
        for yard in self.units.iter() {
            let is_yard = db.unit(yard.def).is_some_and(|d| matches!(d.class.0.as_str(), "shipyard" | "buildyard" | "starbase"));
            if yard.owner != owner || yard.kind != EntityKind::Station || !is_yard || yard.hull[0] <= Fixed::ZERO
                || self.dying.contains(yard.id) || self.subsystems.get(yard.id).is_some_and(|r| r.derelict)
            {
                continue;
            }
            let d = distance_squared(pos, yard.pos);
            if nearest.is_none_or(|(best, _)| d < best) {
                nearest = Some((d, yard));
            }
        }
        let (mut at, mut best) = (pos, u128::MAX);
        if let Some((_, yard)) = nearest {
            let centre = crate::avoid::object_centre(db, yard);
            let away = Vec3 { x: pos.x - centre.x, y: pos.y - centre.y, z: pos.z - centre.z };
            let length = (away.x * away.x + away.y * away.y + away.z * away.z).sqrt();
            let reach = (radius(yard) + own) * YARD_CLEARANCE;
            at = if length > Fixed::ZERO {
                let k = reach / length;
                Vec3 { x: centre.x + away.x * k, y: centre.y + away.y * k, z: centre.z + away.z * k }
            } else {
                centre
            };
            best = distance_squared(pos, at);
        }
        if self.ai_seats.contains(&owner) && best > square(Fixed::ONE) && let Some(refuge) = self.refuge_nebula(db, pos) {
            at = refuge;
        }
        at
    }

    /// The drawn centre of the map's first live `nebulaType` 4 nebula, in map order, unless a
    /// later one lies strictly within one unit of `pos` (in 3D): then the last such. The engine's
    /// search keeps its hit flag, one, as the squared-distance bound after the first hit (read
    /// from the executable, static).
    fn refuge_nebula(&self, db: &sta_content::ContentDb, pos: Vec3) -> Option<Vec3> {
        let mut refuges = self.regions.iter().enumerate().filter_map(|(i, region)| {
            let sta_content::RegionShape::Sphere { centre, .. } = region.shape else { return None };
            let refuge = region.kind == sta_content::RegionKind::Nebula
                && db.key(&region.odf).and_then(|k| db.unit(k)).and_then(|d| d.nebula_effects)
                    .is_some_and(|e| e.role() == sta_content::NebulaKind::Refuge);
            if !refuge {
                return None;
            }
            self.region_states.position(u32::try_from(i).ok()?, centre)
        });
        let first = refuges.next()?;
        Some(refuges.rfind(|at| distance_squared(pos, *at) < square(Fixed::ONE)).unwrap_or(first))
    }
}
