//! The guard order (LUA-39, `Order::Guard`, tag 20): a craft keeps station beside a
//! ward, fights what attacks the ward and stops when the ward is gone.
//!
//! Rule (Armada II GUARD, command 23; read from the executable, static): the ward is the
//! command's target object; the script call needs both objects to be live craft and tests
//! no owner and no special-forces flag; its parameter and voice flag are not applied. The
//! order ends (the craft stops) when the ward is gone, dying or no craft. A player's seat may guard
//! any owner's craft too ([`takes_any_ward`]). Self-guarding is refused. On
//! Armada I a guard whose ward goes into a wormhole takes the same gate and guards again on
//! the far side (the original's follow, #1481, `crate::wormholes`).
//!
//! A ward may also be a station (#1474): the stock commands name ship and facility targets
//! (read from data), and the original's test is its craft flag, which stations carry (read
//! from the executable, static).
//!
//! **Armada II family** (stock Armada II, Fleet Operations 3.x, Evolution, Roots; read from
//! the executable, static; [`Sim::step_guard_a2`]):
//!
//! - When the order is given, the guard stores an offset ([`Job::Guard`]): the direction from
//!   the ward to the guard, as long as the larger of a multiple of the two radii and the
//!   rules file's `FORMATION_SPACING`. It is never re-expressed afterwards.
//! - Its enemy, every tick: who hit the ward last when the ward took an enemy hit within
//!   [`ATTACKER_WINDOW`], else what an idle craft would pick in its weapon reach. It fires at that
//!   enemy without an attack order, so it never chases it.
//! - Radii are the engine's class radii, and distances run between the middles of the shapes they
//!   are measured about (`crate::avoid::object_centre`). Like every STA64 move, the guard's flight
//!   brings its own [`Entity::pos`] to the point.
//! - The far point lies beside the ward, [`FAR_MARGIN`] past the two radii, toward the guard
//!   (no enemy) or toward the enemy.
//! - A station ward with no enemy (not an orbital mining station) is circled at
//!   [`CIRCLE_FACTOR`] times that distance, as a colony ship circles its planet.
//! - Otherwise a guard farther than [`PLANNING_DISTANCE`] from the far point flies there by
//!   the path planner. Nearer, with an enemy, it only turns toward it. Nearer, with no enemy,
//!   it keeps station: the stored world-frame offset is read as right, up and forward
//!   components in the ward's facing frame, so the station turns with the ward's heading and
//!   matches the side the guard stood on only while the ward faces the world's forward axis (a
//!   quirk of the original). It is anchored on the ward's goal while the ward is on a move,
//!   else on its position. That point takes the `avoidanceClass` follow
//!   branch ([`crate::avoid::goal::guard_station`]): inside a stopped outsider it is displaced
//!   while the ward moves and the guard is held (no new steering) while the ward is idle.
//!   A held guard that makes no headway toward the target it has for [`crate::watchdog::REPLAN`]
//!   rests where it is until the station is free or the ward moves on (STA64's own).
//! - Roots only: the order is dropped when the ward is not in its team's sight.
//!
//! A guard whose ward goes into a wormhole takes the same gate (`crate::wormholes`, "Escorts").
//!
//! While the ward is on its way, a guard that keeps station and is ahead of its place there flies at a share of the
//! ward's speed, as a follower in a formation does ([`crate::group::pace::follower_share`]; that the original scales
//! it by the ward's speed: read from the executable, static); one behind its place catches up at its own speed.
//!
//! Not modelled: an AI fleet's guard flying its formation slot, the guard's own fleet orientation, special weapons.
//! INTERIM (STA64's own): the guard turns toward an enemy at its own turn rate.
//!
//! **Wards that are replaced** ([`Sim::ward_successor`]). When the ward is no live craft, the
//! Fleet Operations hooks look for the craft that goes on under its log entry, which a
//! replacement weapon's first result does with `replacementRegisterAsNew = 0`, and guard that
//! one with the stored offset; without one the order ends (read from the hooks of 3.x, 4 and
//! Roots, static). The hooks match the first ship of the line only, so a guard ordered onto a
//! later one stops at the next swap; STA64 follows every swap of the line (docs/DIFFERENCES.md).
//! A rank-up hands guards on in the same way (read from the hook of Roots, static); that a change
//! of class with a new owner does so too is inferred.
//!
//! **Native** keeps STA64's authored reading (the numbers are **not measured**): the craft
//! keeps a station at `spacing` from the ward on the side it is on, `spacing` being twice
//! the two radii (at least [`MIN_SPACING`]): it flies there when it is farther than one
//! spacing from it and stops within half a spacing. An enemy craft that is attacking the
//! ward and stands within the leash of the ward (the guard's attack range plus the spacing)
//! is attacked through the ordinary attack order; the attack ends, and the craft goes back to
//! its station, when that enemy dies, is not seen or leaves the leash.
//!
//! Armada I (`Sta1Classic`, #1474; measured on the original, the tick read from the
//! executable, static): a player may guard an enemy's craft too. The guard never chases:
//! when it is farther than [`A1_SPACING`] from the ward's centre it flies to the point that
//! far from it on its own side (it settled there behind a ward that moved away). When the
//! ward took an enemy hit within the last second, the guard fires at the ward's attacker if
//! it is within its weapon reach, at any alert level (a guard at green fired at it), without
//! moving; otherwise it fires as its alert level lets any craft fire. The order ends when the
//! ward is gone.
//! The Armada I ward can also be an asteroid.

use sta_content::{ContentDb, ContentKey, Profile};
use sta_core::{EntityId, Fixed, PlayerId, TICK_HZ, Vec3};

use super::{Job, db_radius, flat};
use crate::avoid::object_centre;
use crate::combat::ordnance_motion::{difference, direction, length};
use crate::combat::targeting;
use crate::movement::approach;
use crate::relations::Diplomacy;
use crate::view::UnitFlags;
use crate::world::{Entity, EntityKind};
use crate::Sim;

/// The smallest station distance from the ward (authored, not measured).
pub const MIN_SPACING: i32 = 100;
/// Armada I: how far from the ward's centre the guard keeps (measured on the original).
pub const A1_SPACING: i32 = 100;
/// Armada II family: the station offset's length is at least the two radii times this,
/// 1.25 (read from the executable, static).
pub(super) const OFFSET_RADII: Fixed = Fixed::from_bits(5 << 30);
/// Armada II family: the far point lies this far past the two radii from the ward's centre,
/// units (read from the executable, static).
pub(crate) const FAR_MARGIN: i32 = 50;
/// Armada II family: a station ward is circled at this many times the far point's distance
/// (read from the executable, static).
pub(crate) const CIRCLE_FACTOR: i32 = 3;
/// Armada II family: the ward's attacker counts while the ward's last enemy hit is younger
/// than this, ticks: one second (read from the executable, static).
const ATTACKER_WINDOW: u64 = TICK_HZ as u64;
/// Armada II family: the original's move-to-object planning distance, a constant in the
/// executable, units: farther than this from the far point the guard flies there by the path
/// planner (read from the executable, static).
pub(super) const PLANNING_DISTANCE: i32 = 1000;
/// The class label of the orbital mining station class, whose wards are not circled (the
/// engine tests that class; read from the executable, static).
const ORBITAL_MINING_CLASS: &str = "p_mining";

/// Armada II family guard decisions of one tick ([`Sim::step_guard_a2`]), ascending guard id:
/// read by the weapons and the kinematics later in the same tick.
#[derive(Debug, Clone, Default)]
pub(crate) struct GuardTick {
    /// Each guard's enemy, fired at without an attack order.
    pub(crate) fire: Vec<(EntityId, EntityId)>,
    /// Guards near their far point with an enemy: they only turn toward it.
    pub(crate) face: Vec<(EntityId, EntityId)>,
    /// Top speeds of guards that are ahead of their station beside a ward on its way.
    pub(crate) pace: Vec<(EntityId, Fixed)>,
}

/// Armada I: how far past [`A1_SPACING`] the guard may drift before it flies back, and how far
/// its goal may lag the moving point before it is set again (STA64's own tolerance).
const A1_SLACK: i32 = 2;

/// Craft and stations are valid wards. Armada I also allows asteroids.
pub fn can_guard(content: Option<&ContentDb>, kind: EntityKind, def: ContentKey) -> bool {
    matches!(kind, EntityKind::Craft | EntityKind::Station)
        || kind == EntityKind::Resource && content.is_some_and(|db| db.profile() == Profile::Sta1Classic
            && db.unit(def).is_some_and(|def| def.class.0 == "asteroid"))
}

/// Whether a player's Guard order takes a ward of any owner, an enemy's included; else own and allied wards only.
pub fn takes_any_ward(profile: Profile) -> bool {
    match profile {
        // Measured on the original.
        Profile::Sta1Classic => true,
        // Neither the pointer nor the order asks whose the object is (read from the executables, static).
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
        // Ours, not chosen.
        Profile::Native => false,
    }
}

impl Sim {
    /// The ward as a live object eligible for this profile.
    fn live_ward(&self, ward: EntityId) -> Option<&Entity> {
        self.units.get(ward).filter(|w| can_guard(self.content.as_deref(), w.kind, w.def) && w.hull[0] > Fixed::ZERO
            && !w.flags.contains(UnitFlags::DYING) && !w.is_unfinished())
    }

    /// The live craft or station that goes on under the log entry of `ward`, however many swaps
    /// later: the oldest one, should several live. Only the Fleet Operations games keep these links
    /// ([`crate::view::RefitRecord`]).
    pub(super) fn ward_successor(&self, ward: EntityId) -> Option<EntityId> {
        let mut line = vec![ward];
        // Ascending ids, and a result is younger than its source, so one pass follows the whole line.
        for row in self.fleet_ops4.rules.refit_log.values() {
            if row.log_id == row.vessel || !(line.contains(&row.log_id) || line.contains(&row.source)) {
                continue;
            }
            if self.live_ward(row.vessel).is_some() {
                return Some(row.vessel);
            }
            line.push(row.vessel);
        }
        None
    }

    /// The ward an order names, or the one that goes on in its place when it is gone.
    pub(crate) fn current_ward(&self, ward: EntityId) -> EntityId {
        if self.live_ward(ward).is_some() { ward } else { self.ward_successor(ward).unwrap_or(ward) }
    }

    /// The crafts of `ids` (already the ones `player` may give a scripted order)
    /// that may guard `ward`: not the ward itself, and for a player's seat an
    /// enemy's ward only where [`takes_any_ward`]. Empty when the ward is not a live craft or station.
    pub(super) fn guard_takers(&self, player: PlayerId, ids: Vec<EntityId>, ward: EntityId) -> Vec<EntityId> {
        let Some(w) = self.live_ward(ward) else { return Vec::new() };
        let dip = self.diplomacy();
        let any_owner = !player.is_player() || self.content.as_deref().is_some_and(|db| takes_any_ward(db.profile()));
        ids.into_iter()
            .filter(|&id| id != ward)
            .filter(|&id| self.units.get(id).is_some_and(|u| u.kind == EntityKind::Craft && (any_owner || !dip.is_enemy(u.owner, w.owner))))
            .collect()
    }

    /// One tick of one guard (see the module docs). `seen`: what the guard's
    /// owner sees, as the other scripted orders take it.
    pub(super) fn step_guard(&mut self, id: EntityId, ward: EntityId, offset: Vec3, db: &ContentDb, dip: Diplomacy<'_>, seen: Option<&[EntityId]>) {
        let current = self.current_ward(ward);
        if current == id {
            // A craft that went on in its own ward's place has nobody left to guard.
            self.end_guard(id);
            return;
        }
        if current != ward {
            self.scripted.set_ward(id, current);
        }
        let ward = current;
        if self.armada1() {
            self.step_guard_a1(id, ward);
        } else if db.profile().is_armada2() {
            self.step_guard_a2(id, ward, offset, db, dip, seen);
        } else {
            self.step_guard_native(id, ward, db, dip, seen);
        }
    }

    /// The station offset of a guard order given now (Armada II family, module docs): from the
    /// ward toward the guard, as long as the larger of [`OFFSET_RADII`] times the two radii and
    /// `FORMATION_SPACING`. Zero when either is gone or they share a centre.
    pub(super) fn guard_offset(&self, id: EntityId, ward: EntityId) -> Vec3 {
        let (Some(u), Some(w)) = (self.units.get(id), self.live_ward(ward)) else { return Vec3::ZERO };
        let spacing = (OFFSET_RADII * (self.class_radius(u.def) + self.class_radius(w.def))).max(self.group_rules().formation_spacing);
        let d = self.content.as_deref().map_or_else(|| difference(u.pos, w.pos), |db| difference(object_centre(db, u), object_centre(db, w)));
        let len = length(d);
        if len == Fixed::ZERO {
            return Vec3::ZERO;
        }
        let unit = direction(d, len);
        Vec3 { x: unit.x * spacing, y: unit.y * spacing, z: unit.z * spacing }
    }

    /// One tick of an Armada II family guard (module docs).
    fn step_guard_a2(&mut self, id: EntityId, ward: EntityId, offset: Vec3, db: &ContentDb, dip: Diplomacy<'_>, seen: Option<&[EntityId]>) {
        let Some(u) = self.units.get(id).cloned() else { return };
        let Some(w) = self.live_ward(ward).cloned() else {
            self.end_guard(id);
            return;
        };
        // Roots: the engine drops the order when the ward is out of the guard's team's sight
        // (read from the executable, static).
        if db.profile() == Profile::Fo4 && dip.is_seat(u.owner) && seen.is_some_and(|ids| ids.binary_search(&ward).is_err()) {
            self.end_guard(id);
            return;
        }
        let enemy = self.guard_enemy(&u, &w, db, dip, seen);
        if let Some(e) = enemy {
            self.scripted.guard_tick.fire.push((id, e));
        }
        if self.wormhole_transit.ahead.contains_key(&id) {
            // Through a gate the ward has yet to pass: it waits on the far side (`crate::wormholes`).
            self.set_target(id, None);
            return;
        }
        let enemy_at = enemy.and_then(|e| self.units.get(e)).map(|e| object_centre(db, e));
        let reach = self.class_radius(u.def) + self.class_radius(w.def) + Fixed::from_int(FAR_MARGIN);
        let (u_at, w_at) = (object_centre(db, &u), object_centre(db, &w));
        let toward = difference(enemy_at.unwrap_or(u_at), w_at);
        let far = match length(toward) {
            len if len == Fixed::ZERO => w_at,
            len => {
                let dir = direction(toward, len);
                Vec3 { x: w_at.x + dir.x * reach, y: w_at.y + dir.y * reach, z: w_at.z + dir.z * reach }
            }
        };
        let orbital = db.unit(w.def).is_some_and(|d| d.class.0 == ORBITAL_MINING_CLASS);
        if enemy.is_none() && w.kind == EntityKind::Station && !orbital {
            // Circled as a colony ship circles its planet (the same routine in the original).
            let radius = reach * Fixed::from_int(CIRCLE_FACTOR);
            if let Some(point) = crate::colony::orbit_point(w_at, u.pos, radius, u.stats.too_close_to_turn) {
                self.set_target(id, Some(point));
            }
            return;
        }
        if length(difference(u_at, far)) > Fixed::from_int(PLANNING_DISTANCE) {
            self.set_target(id, Some(far));
            return;
        }
        if let Some(e) = enemy {
            // Turn toward the enemy, no move (`orders::guard_face_plans`).
            self.set_target(id, None);
            self.scripted.guard_tick.face.push((id, e));
            return;
        }
        // The offset in the ward's facing frame.
        self.keep_station(&u, &w, crate::group::rotate_offset(offset, w.heading), db);
    }

    /// `u` keeps station at `offset` from `w`, on that craft's goal while it is on a move (module docs).
    pub(super) fn keep_station(&mut self, u: &Entity, w: &Entity, offset: Vec3, db: &ContentDb) {
        let (id, ward) = (u.id, w.id);
        let (u_at, w_at) = (object_centre(db, u), object_centre(db, w));
        let anchor = if self.on_plain_move(w) { w.target.map_or(w_at, |goal| crate::avoid::centre_at(db, w.def, goal, w.heading)) } else { w_at };
        let station = Vec3 { x: anchor.x + offset.x, y: anchor.y + offset.y, z: anchor.z + offset.z };
        let point = match self.follower_obstacles() {
            Some((db, obstacles)) => {
                let group = self.groups.of_entity(id).map(|g| g.id);
                crate::avoid::goal::guard_station(&db, &obstacles, u, group, station, self.leader_idle(ward))
            }
            None => Some(station),
        };
        match point {
            Some(point) => self.set_target(id, Some(point)),
            // Held: no new steering, the target it had stays (the original ignores the result). STA64's own: without
            // headway it rests where it is until its ward or the object goes, before the stuck-order watch acts.
            None => {
                if u.target.is_some_and(|goal| self.watchdog.idle(id, goal, self.clock) >= crate::watchdog::REPLAN) {
                    self.set_target(id, None);
                }
            }
        }
        if self.on_plain_move(w) {
            let now = Vec3 { x: w_at.x + offset.x, y: w_at.y, z: w_at.z + offset.z };
            let ahead = (u_at.x - now.x) * w.heading.0 + (u_at.z - now.z) * w.heading.1;
            if let Some(share) = crate::group::pace::follower_share(ahead, w.stats.path_lead) {
                let ward_speed = self.groups.of_entity(ward).map_or(w.stats.max_speed, |g| g.min_cruise_speed.min(w.stats.max_speed));
                self.scripted.guard_tick.pace.push((id, ward_speed * share));
            }
        }
    }

    /// The Armada II family guard's enemy (module docs): the ward's attacker when the ward took
    /// an enemy hit within the last second, else the pick of an idle craft in its weapon reach.
    /// `None` for an unarmed guard and for a unit of no seat.
    fn guard_enemy(&self, u: &Entity, w: &Entity, db: &ContentDb, dip: Diplomacy<'_>, seen: Option<&[EntityId]>) -> Option<EntityId> {
        let reach = approach::attack_range(db, db.unit(u.def)?)?;
        if !dip.is_seat(u.owner) {
            return None;
        }
        let derelicts = targeting::Derelicts::of(&self.subsystems, &self.attrs, &self.ai_seats, &self.idle_seats);
        let ok = |t: &Entity| targeting::candidate(db, u, t, dip, &self.perception, seen, None, derelicts) && !self.marked_for(u, t) && !self.nebula_hides(db, u, t);
        let hit = self.alerts.since_hit(w.id, self.clock).is_some_and(|age| age < ATTACKER_WINDOW);
        if hit {
            let attacker = self.engagement.hit_of(w.id).and_then(|(_, by)| self.units.get(by))
                .filter(|t| matches!(t.kind, EntityKind::Craft | EntityKind::Station) && t.id != w.id && ok(t));
            if let Some(t) = attacker {
                return Some(t.id);
            }
        }
        if self.alerts.opportunity(u.id, self.clock, crate::alert::rules::a_wary_unit_returns_fire_only(db.profile())) == crate::alert::Opportunity::No {
            return None;
        }
        let candidates: Vec<&Entity> = self.units.iter().filter(|t| ok(t)).collect();
        targeting::best(db, u, reach, false, candidates.iter().copied())
            .or_else(|| targeting::nearest(db, u, reach, candidates.iter().copied()))
            .map(|t| t.id)
    }

    /// The Armada II family guards turning toward their enemy this tick: braking, no target.
    pub(crate) fn guard_face_plans(&self) -> Vec<(EntityId, crate::kinematics::Plan)> {
        self.scripted.guard_tick.face.iter().filter_map(|&(id, enemy)| {
            let u = self.units.get(id)?;
            let e = self.units.get(enemy)?;
            u.target.is_none().then(|| (id, crate::kinematics::Plan { face: Some(e.pos), ..Default::default() }))
        }).collect()
    }

    /// One tick of a Native guard (module docs: STA64's authored station).
    fn step_guard_native(&mut self, id: EntityId, ward: EntityId, db: &ContentDb, dip: Diplomacy<'_>, seen: Option<&[EntityId]>) {
        let Some(u) = self.units.get(id).cloned() else { return };
        let Some((wpos, wradius)) = self.live_ward(ward).map(|w| (w.pos, db_radius(self, w))) else {
            self.end_guard(id);
            return;
        };
        let (pos, has_target) = (u.pos, u.target);
        let Some(def) = db.unit(u.def) else { return };
        let spacing = (Fixed::from_int(2) * (db_radius(self, &u) + wradius)).max(Fixed::from_int(MIN_SPACING));
        let leash = approach::attack_range(db, def).unwrap_or(Fixed::ZERO) + spacing;

        // The ward's attacker: the nearest enemy craft within the leash that
        // has the ward as its attack target (nobody is picked by a seatless unit).
        let derelicts = targeting::Derelicts::of(&self.subsystems, &self.attrs, &self.ai_seats, &self.idle_seats);
        // A target marked invalid for the guard's team is no pick (`combat::invalid_target`).
        let ok = |t: &Entity| targeting::candidate(db, &u, t, dip, &self.perception, seen, None, derelicts) && !self.marked_for(&u, t);
        let attacker = if dip.is_seat(u.owner) {
            self.units
                .iter()
                .filter(|t| t.kind == EntityKind::Craft && self.weapons.attack_of(t.id) == Some(ward) && ok(t) && flat(wpos, t.pos) <= leash)
                .min_by_key(|t| (flat(wpos, t.pos), t.id))
                .map(|t| t.id)
        } else {
            None
        };
        let current = self.weapons.attack_of(id);
        if let Some(a) = attacker {
            if current != Some(a) {
                self.weapons.set_attack(id, a);
            }
            return;
        }
        if let Some(c) = current {
            // Keep a fight in progress while its target is still a fair one inside the leash.
            if self.units.get(c).is_some_and(|t| ok(t) && flat(wpos, t.pos) <= leash) {
                return;
            }
            self.weapons.stop_attack(&self.units, PlayerId::SCRIPT, &[id]);
        }

        // Station keeping: one spacing from the ward on the side the guard is on.
        let d = flat(pos, wpos);
        let (sx, sz) = if d > Fixed::ONE { ((pos.x - wpos.x) / d, (pos.z - wpos.z) / d) } else { (Fixed::ONE, Fixed::ZERO) };
        let station = Vec3 { x: wpos.x + sx * spacing, y: pos.y, z: wpos.z + sz * spacing };
        let off = flat(pos, station);
        let half = spacing / Fixed::from_int(2);
        if off > spacing {
            if has_target.is_none_or(|t| flat(t, station) > half) {
                self.set_target(id, Some(station));
            }
        } else if has_target.is_some() && off <= half {
            self.set_target(id, None);
        }
    }

    /// The object `ward` left the world: its guards go on with the one that takes its place, or end now,
    /// so none is saved with a ward that is gone.
    pub(crate) fn end_guards_of(&mut self, ward: EntityId) {
        let guards: Vec<EntityId> = self.scripted.guards().into_iter().filter(|&(_, of)| of == ward).map(|(guard, _)| guard).collect();
        if guards.is_empty() {
            return;
        }
        let successor = self.ward_successor(ward);
        for guard in guards {
            match successor.filter(|&next| next != guard) {
                Some(next) => self.scripted.set_ward(guard, next),
                None => self.end_guard(guard),
            }
        }
    }

    /// The ward is gone: the guard stops where it is.
    fn end_guard(&mut self, id: EntityId) {
        self.weapons.stop_attack(&self.units, PlayerId::SCRIPT, &[id]);
        self.set_target(id, None);
        self.movement.clear_waypoints(id);
        self.scripted.remove(id);
    }

    /// One tick of an Armada I guard (see the module docs): no chase; a point
    /// [`A1_SPACING`] from the ward's centre on the guard's side, flown to whenever
    /// the guard is farther than that from the ward.
    fn step_guard_a1(&mut self, id: EntityId, ward: EntityId) {
        let Some(u) = self.units.get(id).cloned() else { return };
        let Some((wpos, wradius)) = self.live_ward(ward).map(|w| (w.pos, db_radius(self, w))) else {
            self.end_guard(id);
            return;
        };
        // INTERIM: the original's point can lie inside a station's hull, where the guard stops
        // short of it (measured: it stays where it is); STA64 keeps the point clear of both hulls.
        let spacing = Fixed::from_int(A1_SPACING).max(wradius + db_radius(self, &u));
        let d = flat(u.pos, wpos);
        if d > spacing + Fixed::from_int(A1_SLACK) {
            let (sx, sz) = ((u.pos.x - wpos.x) / d, (u.pos.z - wpos.z) / d);
            let point = Vec3 { x: wpos.x + sx * spacing, y: u.pos.y, z: wpos.z + sz * spacing };
            if u.target.is_none_or(|t| flat(t, point) > Fixed::from_int(A1_SLACK)) {
                self.set_target(id, Some(point));
            }
        } else if u.target.is_some() {
            self.set_target(id, None);
        }
    }

    /// The Armada I guards' fire targets this tick, ascending guard id: the ward's attacker
    /// when the ward took an enemy hit within the last second and that attacker (an enemy of
    /// the guard aiming at, or ordered to attack, the ward; the nearest one) is within the
    /// guard's weapon reach. At any alert level and without moving (measured on the original:
    /// a guard at green fired at the ward's attacker; read from the executable, static).
    /// Armada II family: this tick's guard enemies (`step_guard_a2`), fired at the same way.
    pub(crate) fn guard_fire_targets(&self) -> Vec<(EntityId, EntityId)> {
        if !self.armada1() {
            return self.scripted.guard_tick.fire.clone();
        }
        if self.scripted.is_empty() {
            return Vec::new();
        }
        let Some(db) = self.content.as_deref() else { return Vec::new() };
        let dip = self.diplomacy();
        self.scripted.rows.iter().filter_map(|(id, job)| {
            let Job::Guard { ward, .. } = *job else { return None };
            let u = self.units.get(id)?;
            self.live_ward(ward)?;
            if self.alerts.since_hit(ward, self.clock).is_none_or(|age| age >= u64::from(TICK_HZ)) {
                return None;
            }
            let reach = approach::attack_range(db, db.unit(u.def)?)?;
            self.units.iter()
                .filter(|t| {
                    t.id != id && t.id != ward
                        && matches!(t.kind, EntityKind::Craft | EntityKind::Station)
                        && t.hull[0] > Fixed::ZERO && !t.flags.contains(UnitFlags::DYING)
                        && dip.is_enemy(u.owner, t.owner)
                        && (self.alerts.aim_of(t.id) == Some(ward) || self.weapons.attack_of(t.id) == Some(ward))
                        && (flat(u.pos, t.pos) <= reach || crate::combat::fire_node::a_node_reaches(db, u, t, false) == Some(true))
                })
                .min_by_key(|t| (flat(u.pos, t.pos), t.id))
                .map(|t| (id, t.id))
        }).collect()
    }
}
