//! The bio pulse: several ships charge one, which fires (Armada II family; read from the executables, static; the
//! hooks of the later games leave the class alone. Armada I has none).
//!
//! One order to a selection makes one or more groups, each of a main unit (`multiReqClass0`) and its supporters
//! (`multiReqClass1`, `multiReqMin1` to `multiReqMax1`). A group goes through these stages:
//!
//! 1. **Gather.** Around the main unit, where it stands, the supporters take their places: a circle of radius
//!    `formationRadius` around its line to the target, `formationBehind` behind it, upright across that line.
//! 2. **Close.** The group flies in formation to `range` less [`STAND_INSIDE`] from the target, backwards too.
//! 3. **Settle.** Near enough, every ship goes to red alert; it waits until each supporter is in its place again.
//! 4. **Charge.** Each supporter fires `battleOrdnance` at the main unit; `mainDelay` runs.
//! 5. **Fire.** The main unit fires `frigateOrdnance` at the target. From then on it loses `specialEnergyLossRate` a second
//!    and the target takes `damageRate` a second for every ship of the group, at any distance, until the energy is gone.
//!
//! From the order on the ships neither move nor use specials of their own accord; what they were set to comes back at
//! the end. A lost ship starts the group again at stage 1 with the ships left, at any stage; with too few left, or
//! without its target, the pulse ends. So it does when a ship of it is given another order. Nothing is spent before
//! stage 5.
//!
//! STA64's own (`docs/DIFFERENCES.md`): the original waits without a limit. Here a supporter that has come to rest as
//! near as it gets, within the weapon's range of the main unit, counts as in its place, and after [`PATIENCE_SECONDS`]
//! without progress ([`WAY_PATIENCE_SECONDS`] on the way) the group goes on with the supporters in that range, or gives up. A target that moved off is
//! followed for as long as it takes.

use super::*;
use crate::command::{AlertState, Order};
use crate::combat::ordnance_motion::{difference, length};
use crate::combat::weapons::PulseShot;
use crate::group::{rotate_offset, unit_vec_xz};
use sta_content::stock_special::Beam;

/// The group stops this far inside the weapon's `range`, centre to centre (an engine constant, read from the
/// executable, static).
const STAND_INSIDE: i32 = 50;
/// It is near enough at `range` and both class radii less this (an engine constant, read from the executable, static).
const NEAR_INSIDE: i32 = 100;
/// How long the group waits without coming nearer to its places or its target (STA64's own).
const PATIENCE_SECONDS: u64 = 15;
/// How long the group flies without coming nearer to where it is to stand: its way may lead round something, as an
/// attack's may, which waits as long (STA64's own).
const WAY_PATIENCE_SECONDS: u64 = 60;
/// What counts as coming nearer (STA64's own).
const PROGRESS: i32 = 10;

/// A group of ships at a bio pulse.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct BioPulse {
    owner: PlayerId,
    weapon: ContentKey,
    /// [`EntityId::NONE`] once the pulse is to end.
    target: EntityId,
    /// The main unit first, then the supporters in the order of their places.
    ships: Vec<Ship>,
    stage: Stage,
    /// The least that was missing in this stage so far, and when that was.
    least: Option<Fixed>,
    since: Tick,
    /// Where the main unit was last sent, while the group closes in.
    goal: Option<Vec3>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
struct Ship {
    id: EntityId,
    /// Its special slot with the pulse's weapon.
    slot: Option<u8>,
    /// What it was set to before.
    alert: AlertState,
    autonomy: [u8; 2],
    /// Sent to its place in this stage.
    sent: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
enum Stage {
    Gather,
    Close,
    Settle,
    /// The main unit fires at this tick.
    Charge(Tick),
    Fire,
}

impl BioPulse {
    fn main(&self) -> EntityId {
        self.ships[0].id
    }

    fn has(&self, id: EntityId) -> bool {
        self.ships.iter().any(|ship| ship.id == id)
    }

    pub(super) fn active_slots(&self) -> impl Iterator<Item = (EntityId, u8)> + '_ {
        self.ships.iter().filter_map(|ship| Some((ship.id, ship.slot?)))
    }

    pub(super) fn vacate_slot(&mut self, id: EntityId, gone: u8) {
        for ship in self.ships.iter_mut().filter(|ship| ship.id == id) {
            if ship.slot.as_mut().is_some_and(|slot| !close_gap(slot, gone)) {
                ship.slot = None;
            }
        }
    }

    fn enter(&mut self, stage: Stage, now: Tick) {
        self.stage = stage;
        (self.least, self.since, self.goal) = (None, now, None);
        self.ships.iter_mut().for_each(|ship| ship.sent = false);
    }

    /// Whether the group has waited too long with `missing` still to go.
    fn waited_out(&mut self, missing: Fixed, now: Tick) -> bool {
        if self.least.is_none_or(|least| missing <= least - Fixed::from_int(PROGRESS)) {
            (self.least, self.since) = (Some(missing), now);
        }
        now.saturating_sub(self.since) >= (if self.stage == Stage::Close { WAY_PATIENCE_SECONDS } else { PATIENCE_SECONDS }) * u64::from(TICK_HZ)
    }
}

impl State {
    /// The pulse `id` takes part in ends at the next step.
    pub(super) fn break_pulses_of(&mut self, id: EntityId) {
        self.pulses.iter_mut().filter(|pulse| pulse.has(id)).for_each(|pulse| pulse.target = EntityId::NONE);
    }

    pub(crate) fn pulses(&self) -> &[BioPulse] {
        &self.pulses
    }

    /// Takes the saved pulses: each of a bio pulse weapon, no ship in two places. A ship may be gone: it was lost after
    /// the pulse's step of the saved tick, and the next step takes it out.
    pub(crate) fn restore_pulses(&mut self, pulses: Vec<BioPulse>, db: Option<&ContentDb>) -> Option<()> {
        let mut seen = std::collections::BTreeSet::new();
        let good = pulses.iter().all(|pulse| {
            db.and_then(|db| db.weapon(pulse.weapon)).is_some_and(|w| w.bio_pulse.is_some())
                && !pulse.ships.is_empty()
                && pulse.ships.iter().all(|ship| seen.insert(ship.id) && ship.autonomy.iter().all(|&level| level <= 2))
        });
        good.then(|| self.pulses = pulses)
    }
}

/// The supporters a bio pulse asks for: at least, at most.
fn support_of(w: &WeaponDef) -> (usize, usize) {
    match w.a2_special.map(|rule| rule.effect) {
        Some(A2Effect::Stock(StockSpecial::Beam { effect: Beam::BioPulse { min, max, .. }, .. })) => (usize::from(min), usize::from(max)),
        _ => (1, 0),
    }
}

fn alive(u: &Entity) -> bool {
    u.hull[0] > Fixed::ZERO && !u.is_unfinished() && !u.flags.contains(UnitFlags::DYING)
}

/// The places of `n` supporters relative to the main unit ([`crate::group::Member::offset`]'s axes).
fn places(pulse: &sta_content::bio_pulse::BioPulseDef, n: usize) -> Vec<Vec3> {
    (0..n).map(|i| {
        let angle = Fixed::from_f64(std::f64::consts::TAU * i as f64 / n as f64);
        let (cos, sin) = crate::kinematics::attitude::cos_sin(angle);
        Vec3 { x: pulse.radius * sin, y: pulse.radius * cos, z: -pulse.behind }
    }).collect()
}

impl Sim {
    /// The ships of an order to `units` that take it as a bio pulse: when one has such a weapon in `slot`, every ship with
    /// that weapon, in whichever slot of its own.
    pub(crate) fn at_bio_pulse_order(&self, db: &ContentDb, units: &[EntityId], slot: u8) -> Vec<EntityId> {
        let weapon = units.iter().find_map(|&id| self.ordered_special(db, id, slot).map(|(_, _, w)| w).filter(|w| w.bio_pulse.is_some()));
        let Some(weapon) = weapon else { return Vec::new() };
        units.iter().copied().filter(|&id| self.bio_pulse_slot(db, id, weapon.key).is_some()).collect()
    }

    fn bio_pulse_slot(&self, db: &ContentDb, id: EntityId, weapon: ContentKey) -> Option<u8> {
        let def = db.unit(self.units.get(id)?.def)?;
        let slot = super::super::with_assimilated(db, def, self.specials.assimilated(id)).position(|(_, _, own)| own.key == weapon)?;
        u8::try_from(slot).ok()
    }

    /// An order of `player` to `units`, which have the bio pulse; a main unit has it in `slot`. At a target it makes as many groups as
    /// there are main units with enough supporters; without one the ordered ships leave their pulses. True when it
    /// was taken.
    ///
    /// The groups are made as the original makes them: each from the main unit farthest from the group before, with the
    /// nearest supporters up to the least number; the supporters left over then join the groups in turn up to the most.
    /// STA64's own: without enough supporters in the order, the nearest of the player's others within the weapon's
    /// range of the main unit take part (the original's button is off then).
    pub(crate) fn order_bio_pulse(&mut self, db: &ContentDb, player: PlayerId, units: &[EntityId], slot: u8, target: Target, research: bool) -> bool {
        let mine = |u: &Entity| alive(u) && (!player.is_player() || u.owner == player);
        let units: std::collections::BTreeSet<EntityId> = units.iter().copied().filter(|&id| self.units.get(id).is_some_and(mine)).collect();
        let target = match target {
            Target::Entity(target) => target,
            Target::None => {
                let pulsing: Vec<EntityId> = units.into_iter().filter(|&id| self.specials.a2.pulses.iter().any(|pulse| pulse.has(id))).collect();
                self.leave_bio_pulses(&pulsing, false);
                return !pulsing.is_empty();
            }
            Target::Point(_) => return false,
        };
        units.iter().for_each(|&id| self.make_first_waits(db, id));
        let mut groups: Vec<(EntityId, u8, Vec<EntityId>)> = Vec::new();
        let mut mains: Vec<EntityId> = units.iter().copied().filter(|&id| self.may_lead_bio_pulse(db, id, slot, target, research)).collect();
        let Some(w) = mains.first().and_then(|&id| self.ordered_special(db, id, slot)).map(|(_, _, w)| w) else { return false };
        let (min, max) = support_of(w);
        let support = w.stock_secondary.as_deref().and_then(|name| db.key(name));
        let class = |id: EntityId| self.units.get(id).map(|u| u.def);
        let at = |id: EntityId| self.units.get(id).map_or(Vec3::ZERO, |u| u.pos);
        let apart = |a: Vec3, b: Vec3| flat(a, b).1;
        let mut free: Vec<EntityId> = units.iter().copied().filter(|&id| class(id) == support && !mains.contains(&id)).collect();
        let mut last = Vec3::ZERO;
        while let Some(i) = (0..mains.len()).max_by_key(|&i| (apart(at(mains[i]), last), std::cmp::Reverse(mains[i]))) {
            let main = mains.remove(i);
            last = at(main);
            let Some(unit) = self.units.get(main) else { continue };
            let mut team = Vec::new();
            free.sort_unstable_by_key(|&id| (apart(at(id), last), id));
            if free.len() >= min {
                team.extend(free.drain(..min));
            } else {
                let taken = |id: EntityId| groups.iter().any(|group: &(EntityId, u8, Vec<EntityId>)| group.0 == id || group.2.contains(&id))
                    || !units.contains(&id) && self.specials.a2.pulses.iter().any(|pulse| pulse.has(id));
                team = self.units.iter()
                    .filter(|u| Some(u.def) == support && u.owner == unit.owner && u.id != main && alive(u) && !taken(u.id) && a1::in_range(last, u.pos, w.range))
                    .map(|u| u.id)
                    .collect();
                team.sort_unstable_by_key(|&id| (apart(at(id), last), id));
                team.truncate(max);
                if team.len() < min {
                    continue;
                }
                free.retain(|id| !team.contains(id));
            }
            groups.push((main, slot, team));
        }
        while groups.iter().any(|group| group.2.len() < max) && !free.is_empty() {
            for (main, _, team) in groups.iter_mut().filter(|group| group.2.len() < max) {
                let Some(i) = (0..free.len()).min_by_key(|&i| (apart(at(free[i]), at(*main)), free[i])) else { break };
                team.push(free.remove(i));
            }
        }
        for (main, _, team) in &groups {
            self.start_bio_pulse(db, w, *main, team, target);
        }
        !groups.is_empty()
    }

    /// Whether `id` can be the main unit of its bio pulse in `slot` at `target` now.
    fn may_lead_bio_pulse(&self, db: &ContentDb, id: EntityId, slot: u8, target: EntityId, research: bool) -> bool {
        let (Some(caster), Some(t)) = (self.units.get(id), self.units.get(target)) else { return false };
        let Some(def) = db.unit(caster.def) else { return false };
        let Some((_, w, rule)) = weapon_at_with(db, def, slot, self.specials.assimilated(id)) else { return false };
        let dip = self.diplomacy();
        // A group under way takes a new target.
        let cooldown = self.specials.a2.cooling.binary_search_by_key(&(id, slot), |r| (r.0, r.1));
        target != id
            && w.stock_object.as_deref().and_then(|name| db.key(name)) == Some(caster.def)
            && (!research || self.a2_researched(db, caster, w, dip))
            && self.a2_weapon_ready(db, caster, def, w, cooldown, dip)
            && target_ok(db, w, rule, caster, t, dip, None, None)
            && !self.a2_special_refuses(db, id, slot, Target::Entity(target))
    }

    fn start_bio_pulse(&mut self, db: &ContentDb, w: &WeaponDef, main: EntityId, team: &[EntityId], target: EntityId) {
        let ids: Vec<EntityId> = std::iter::once(main).chain(team.iter().copied()).collect();
        self.leave_bio_pulses(&ids, false);
        let Some(owner) = self.units.get(main).map(|u| u.owner) else { return };
        let mut ships = Vec::new();
        for &id in &ids {
            self.go_on_at_impulse(id);
            self.clear_orders_keeping_warp(owner, id);
            self.set_target(id, None);
            let autonomy = self.autonomy.levels(id);
            self.autonomy.put(id, [0, 0]);
            let slot = self.bio_pulse_slot(db, id, w.key);
            ships.push(Ship { id, slot, alert: self.alerts.state(id), autonomy, sent: false });
        }
        // The order replaces the ships' work as an attack does.
        self.work_ends_after_order(owner, &Order::AttackAny { units: ids });
        self.specials.a2.pulses.push(BioPulse { owner, weapon: w.key, target, ships, stage: Stage::Gather, least: None, since: self.clock, goal: None });
    }

    /// A ship given another order breaks up its group: every ship of it is let go (read from the executable, static; a
    /// stop does not do so there and leaves the group waiting, which STA64 does not).
    pub(crate) fn bio_pulses_after_order(&mut self, player: PlayerId, order: &Order) {
        if self.specials.a2.pulses.is_empty() {
            return;
        }
        let units: &[EntityId] = match order {
            Order::Move { units, .. } | Order::MoveWarp { units, .. } | Order::Follow { units, .. }
            | Order::Stop { units } | Order::StandDown { units } | Order::StopKeepingQueue { units }
            | Order::Attack { units, .. } | Order::TacticalAttack { units, .. } | Order::AttackAny { units }
            | Order::AttackPoint { units, .. } | Order::TacticalAttackPoint { units, .. }
            | Order::Mine { units, .. } | Order::Patrol { units, .. } | Order::SearchAndDestroy { units } | Order::Scout { units }
            | Order::Guard { units, .. } | Order::Colonize { units, .. } | Order::Transport { units, .. }
            | Order::Repair { units, .. } | Order::PriorityRepair { units, .. } | Order::Decommission { units, .. } | Order::Trade { units, .. } => units,
            _ => return,
        };
        let units: Vec<EntityId> = units.iter().copied().filter(|&id| self.units.get(id).is_some_and(|u| !player.is_player() || u.owner == player)).collect();
        self.leave_bio_pulses(&units, true);
    }

    /// Breaks up every pulse with one of `units`. `ordered`: those have a new order, so their way is left alone.
    fn leave_bio_pulses(&mut self, units: &[EntityId], ordered: bool) {
        let (ended, kept) = std::mem::take(&mut self.specials.a2.pulses).into_iter().partition(|pulse| units.iter().any(|&id| pulse.has(id)));
        self.specials.a2.pulses = kept;
        let ended: Vec<BioPulse> = ended;
        for ship in ended.iter().flat_map(|pulse| &pulse.ships) {
            self.let_go(ship, !(ordered && units.contains(&ship.id)));
        }
    }

    /// `ship` is no longer at a pulse: its beam for it ends (read from the executable, static), what it was set to
    /// comes back, and with `stop` its way there ends.
    fn let_go(&mut self, ship: &Ship, stop: bool) {
        if let Some(db) = self.content.clone() {
            self.weapons.end_pulse_beams(&db, ship.id);
        }
        if self.units.get(ship.id).is_none() {
            return;
        }
        self.autonomy.put(ship.id, ship.autonomy);
        self.edit_alert(ship.id, ship.alert);
        if stop {
            self.leave_group(ship.id);
            self.set_target(ship.id, None);
        }
    }

    pub(super) fn step_bio_pulses(&mut self, db: &ContentDb) {
        for mut pulse in std::mem::take(&mut self.specials.a2.pulses) {
            if self.step_bio_pulse(db, &mut pulse) {
                self.specials.a2.pulses.push(pulse);
            } else {
                pulse.ships.iter().for_each(|ship| self.let_go(ship, true));
            }
        }
    }

    /// One tick of `pulse`; false when it ends.
    fn step_bio_pulse(&mut self, db: &ContentDb, pulse: &mut BioPulse) -> bool {
        let Some(w) = db.weapon(pulse.weapon) else { return false };
        let (Some(formation), Some(A2Effect::Stock(StockSpecial::Beam { effect: Beam::BioPulse { charge, rate, min, .. }, drain, .. }))) =
            (&w.bio_pulse, w.a2_special.map(|rule| rule.effect)) else { return false };
        let (main, now) = (pulse.main(), self.clock);
        let (here, lost): (Vec<Ship>, Vec<Ship>) = pulse.ships.iter().partition(|ship| self.units.get(ship.id).is_some_and(|u| u.owner == pulse.owner && alive(u)));
        pulse.ships = here;
        lost.iter().for_each(|ship| self.let_go(ship, true));
        if pulse.ships.first().is_none_or(|ship| ship.id != main) || pulse.ships.len() <= usize::from(min) {
            return false;
        }
        if !lost.is_empty() {
            // STA64's own: the beams of the ships left end too, until they fire again.
            pulse.ships.iter().for_each(|ship| self.weapons.end_pulse_beams(db, ship.id));
            // On the way they stop: the places are around a main unit that stands.
            let ids: Vec<EntityId> = pulse.ships.iter().map(|ship| ship.id).collect();
            self.leave_groups(&ids);
            ids.iter().for_each(|&id| self.set_target(id, None));
            pulse.enter(Stage::Gather, now);
        }
        let (Some(unit), Some(target)) = (self.units.get(main).cloned(), self.units.get(pulse.target).filter(|t| alive(t)).cloned()) else { return false };
        let heading = unit_vec_xz(target.pos.x - unit.pos.x, target.pos.z - unit.pos.z).unwrap_or(unit.heading);
        let offsets = places(formation, pulse.ships.len() - 1);
        match pulse.stage {
            Stage::Gather => {
                if self.take_bio_pulse_places(pulse, &unit, heading, &offsets, w.range) {
                    pulse.enter(Stage::Close, now);
                    self.send_bio_pulse(pulse, &unit, &target, w.range, &offsets);
                }
            }
            Stage::Close => {
                let distance = length(difference(unit.pos, target.pos));
                let near = w.range - Fixed::from_int(NEAR_INSIDE) + self.class_radius(unit.def) + self.class_radius(target.def);
                // A main unit that came to rest a little short of its point is near enough too (STA64's own).
                if distance <= near || unit.target.is_none() && distance <= w.range {
                    for ship in &pulse.ships {
                        self.edit_alert(ship.id, AlertState::Red);
                    }
                    pulse.enter(Stage::Settle, now);
                } else if pulse.waited_out(pulse.goal.map_or(distance, |goal| length(difference(goal, unit.pos))), now) {
                    return false;
                } else if unit.target.is_none() {
                    // It has come to where the target was.
                    self.send_bio_pulse(pulse, &unit, &target, w.range, &offsets);
                }
            }
            Stage::Settle if unit.target.is_some() => {
                let left = unit.target.map_or(Fixed::ZERO, |to| crate::group::formation_move::flat_dist_xz(unit.pos, to));
                if pulse.waited_out(left, now) {
                    self.set_target(main, None);
                }
            }
            Stage::Settle => {
                if !pulse.ships[0].sent {
                    // The main unit stands: from here on every supporter has a place of its own.
                    let ids: Vec<EntityId> = pulse.ships.iter().map(|ship| ship.id).collect();
                    self.leave_groups(&ids);
                    pulse.enter(Stage::Settle, now);
                    pulse.ships[0].sent = true;
                }
                if self.take_bio_pulse_places(pulse, &unit, heading, &offsets, w.range) {
                    let (near, far): (Vec<Ship>, Vec<Ship>) = pulse.ships.iter().partition(|ship| ship.id == main
                        || self.units.get(ship.id).is_some_and(|u| a1::in_range(unit.pos, u.pos, w.range) || self.in_bio_pulse_place(pulse, u, &unit, heading, &offsets)));
                    pulse.ships = near;
                    far.iter().for_each(|ship| self.let_go(ship, true));
                    if pulse.ships.len() <= usize::from(min) {
                        return false;
                    }
                    for ship in &pulse.ships[1..] {
                        self.fire_bio_pulse_shot(db, w, ship.id, main, formation.support_shot.as_deref());
                    }
                    // The wait starts with this tick.
                    pulse.enter(Stage::Charge(now.saturating_add(charge.saturating_sub(1))), now);
                    self.bio_pulse_main_shot(db, w, pulse, formation.main_shot.as_deref());
                }
            }
            Stage::Charge(_) => self.bio_pulse_main_shot(db, w, pulse, formation.main_shot.as_deref()),
            Stage::Fire => {
                self.mark_from_ordnance(db, w, main, target.id);
                let Some(pool) = self.specials.energy_mut(main) else { return false };
                *pool = (*pool - drain / Fixed::from_int(TICK_HZ as i32)).max(Fixed::ZERO);
                let spent = *pool <= Fixed::ZERO;
                self.events.push(SimEvent::Hit {
                    target: target.id,
                    by: main,
                    weapon: w.key,
                    facing: shield_facing(&target, unit.pos),
                    shield: Fixed::ZERO,
                    hull: rate * Fixed::from_int(pulse.ships.len() as i32) / Fixed::from_int(TICK_HZ as i32),
                    at: target.pos,
                });
                return !spent;
            }
        }
        true
    }

    /// The main unit's shot, once the charge is over.
    fn bio_pulse_main_shot(&mut self, db: &ContentDb, w: &WeaponDef, pulse: &mut BioPulse, shot: Option<&str>) {
        if let Stage::Charge(at) = pulse.stage && self.clock >= at {
            let main = pulse.main();
            self.fire_bio_pulse_shot(db, w, main, pulse.target, shot);
            if let Some(def) = self.units.get(main).and_then(|u| db.unit(u.def)) {
                self.specials.ensure_pool(main, def);
            }
            pulse.enter(Stage::Fire, self.clock);
        }
    }

    /// The group flies until its main unit is [`STAND_INSIDE`] the weapon's `range` of the target, on the line between
    /// them. A new goal gives it new time.
    fn send_bio_pulse(&mut self, pulse: &mut BioPulse, main: &Entity, target: &Entity, range: Fixed, offsets: &[Vec3]) {
        let stand = (range - Fixed::from_int(STAND_INSIDE)).max(Fixed::ZERO);
        let way = difference(target.pos, main.pos);
        let distance = length(way);
        if !main.mobile() || distance <= Fixed::ZERO {
            return;
        }
        let share = (distance - stand) / distance;
        let to = Vec3 { x: main.pos.x + way.x * share, y: main.pos.y + way.y * share, z: main.pos.z + way.z * share };
        let to = self.on_bio_pulse_ground(main, to);
        if pulse.goal.is_none_or(|goal| length(difference(goal, to)) > Fixed::from_int(PROGRESS)) {
            (pulse.goal, pulse.least) = (Some(to), None);
        }
        let places: Vec<(EntityId, Vec3)> = pulse.ships[1..].iter().map(|ship| ship.id).zip(offsets.iter().copied()).collect();
        self.fly_in_places(main.id, &places, to);
    }

    /// Sends the supporters to their places; true once all are there or the wait is over.
    fn take_bio_pulse_places(&mut self, pulse: &mut BioPulse, main: &Entity, heading: (Fixed, Fixed), offsets: &[Vec3], range: Fixed) -> bool {
        let (mut missing, mut all) = (Fixed::ZERO, true);
        for (i, offset) in offsets.iter().enumerate() {
            let ship = pulse.ships[i + 1];
            let Some(unit) = self.units.get(ship.id).cloned() else { continue };
            let place = self.bio_pulse_place(&unit, main, heading, *offset);
            let away = crate::kinematics::way_to_rest(&unit, place);
            // One that stopped short lies as near to its place as it gets.
            let rests = unit.target.is_none() && a1::in_range(main.pos, unit.pos, range) && (ship.sent || !unit.mobile());
            if away <= place_reach(&unit) || rests {
                continue;
            }
            (missing, all) = (missing + away, false);
            if unit.target.is_none() || !ship.sent {
                pulse.ships[i + 1].sent = true;
                self.set_target(ship.id, Some(place));
            }
        }
        all || pulse.waited_out(missing, self.clock)
    }

    fn in_bio_pulse_place(&self, pulse: &BioPulse, unit: &Entity, main: &Entity, heading: (Fixed, Fixed), offsets: &[Vec3]) -> bool {
        pulse.ships[1..].iter().zip(offsets).any(|(ship, offset)| ship.id == unit.id
            && crate::kinematics::way_to_rest(unit, self.bio_pulse_place(unit, main, heading, *offset)) <= place_reach(unit))
    }

    fn bio_pulse_place(&self, unit: &Entity, main: &Entity, heading: (Fixed, Fixed), offset: Vec3) -> Vec3 {
        let turned = rotate_offset(offset, heading);
        self.on_bio_pulse_ground(unit, Vec3 { x: main.pos.x + turned.x, y: main.pos.y + turned.y, z: main.pos.z + turned.z })
    }

    /// `point`, moved to where `unit` may fly: the map's height band and its edges.
    fn on_bio_pulse_ground(&self, unit: &Entity, point: Vec3) -> Vec3 {
        let point = self.clamp_move_goal(point);
        let point = self.confinement.active_volume(unit).map_or(point, |volume| volume.check(point, true).position);
        crate::boundary::keep_on_map(point, self.bounds, Fixed::ZERO)
    }

    fn fire_bio_pulse_shot(&mut self, db: &ContentDb, w: &WeaponDef, shooter: EntityId, target: EntityId, shot: Option<&str>) {
        let Some(weapon) = shot.and_then(|name| db.key(name)) else { return };
        let mount = self.units.get(shooter).and_then(|u| db.unit(u.def))
            .and_then(|def| super::super::with_assimilated(db, def, self.specials.assimilated(shooter)).find(|(_, _, own)| own.key == w.key))
            .map_or(0, |(mount, ..)| mount);
        self.weapons.queue_pulse_shot(PulseShot { shooter, target, weapon, mount });
    }
}

/// How near to its place a ship counts as there: as near as it ends a move.
fn place_reach(unit: &Entity) -> Fixed {
    unit.stats.too_close_to_turn.max(crate::kinematics::arrive_distance())
}

#[cfg(test)]
#[path = "bio_pulse_tests.rs"]
mod tests;
