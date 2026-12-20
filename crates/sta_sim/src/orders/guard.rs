//! The guard order (LUA-39, `Order::Guard`, tag 20): a craft keeps station beside a
//! ward, fights what attacks the ward and stops when the ward is gone.
//!
//! Rule (Armada II GUARD, command 23; read from the executable, static): the ward is the
//! command's target object; the script call needs both objects to be live craft and tests
//! no owner and no special-forces flag; its parameter and voice flag are not applied. The
//! guard fires at the ward's attacker, else at targets of opportunity, keeps a station
//! beside the ward and stops when the ward is no live craft. On Armada I a guard whose ward goes
//! into a wormhole takes the same gate and guards again on the far side (the original's follow,
//! #1481, `crate::wormholes`). Not modelled: fleet-leader formation, special weapons.
//!
//! STA64's reading (the numbers are authored, **not measured**): the order is
//! [`Job::Guard`]. The craft keeps a station at `spacing` from the ward on the
//! side it is on, `spacing` being twice the two radii (at least
//! [`MIN_SPACING`]): it flies there when it is farther than one spacing from
//! it and stops within half a spacing. An enemy craft that is attacking the
//! ward and stands within the leash of the ward (the guard's attack range plus
//! the spacing) is attacked through the ordinary attack order, so the
//! approach closes in; the attack ends, and the craft goes back to its station,
//! when that enemy dies, is not seen or leaves the leash. Anything else in
//! range is left to the fire at targets of opportunity every moving or idle
//! craft has. The order ends (the craft stops) when the ward is gone, dying or
//! no craft. A player may guard an own or allied craft; scripts and the bench
//! any craft. Self-guarding is refused.
//!
//! A ward may also be a station (#1474): the stock commands name ship and facility targets
//! (read from data), and the original's test is its craft flag, which stations carry (read
//! from the executable, static).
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
/// Armada I: how far past [`A1_SPACING`] the guard may drift before it flies back, and how far
/// its goal may lag the moving point before it is set again (STA64's own tolerance).
const A1_SLACK: i32 = 2;

/// Craft and stations are valid wards. Armada I also allows asteroids.
pub fn can_guard(content: Option<&ContentDb>, kind: EntityKind, def: ContentKey) -> bool {
    matches!(kind, EntityKind::Craft | EntityKind::Station)
        || kind == EntityKind::Resource && content.is_some_and(|db| db.profile() == Profile::Sta1Classic
            && db.unit(def).is_some_and(|def| def.class.0 == "asteroid"))
}

impl Sim {
    /// The ward as a live object eligible for this profile.
    fn live_ward(&self, ward: EntityId) -> Option<&Entity> {
        self.units.get(ward).filter(|w| can_guard(self.content.as_deref(), w.kind, w.def) && w.hull[0] > Fixed::ZERO
            && !w.flags.contains(UnitFlags::DYING) && !w.is_unfinished())
    }

    /// The crafts of `ids` (already the ones `player` may give a scripted order)
    /// that may guard `ward`: not the ward itself, and for a player's seat not
    /// an enemy's ward outside Armada I. Empty when the ward is not a live craft or station.
    pub(super) fn guard_takers(&self, player: PlayerId, ids: Vec<EntityId>, ward: EntityId) -> Vec<EntityId> {
        let Some(w) = self.live_ward(ward) else { return Vec::new() };
        let dip = Diplomacy::new(&self.players, &self.relations);
        let any_owner = !player.is_player() || self.armada1();
        ids.into_iter()
            .filter(|&id| id != ward)
            .filter(|&id| self.units.get(id).is_some_and(|u| u.kind == EntityKind::Craft && (any_owner || !dip.is_enemy(u.owner, w.owner))))
            .collect()
    }

    /// One tick of one guard (see the module docs). `seen`: what the guard's
    /// owner sees, as the other scripted orders take it.
    pub(super) fn step_guard(&mut self, id: EntityId, ward: EntityId, db: &ContentDb, dip: Diplomacy<'_>, seen: Option<&[EntityId]>) {
        if self.armada1() {
            self.step_guard_a1(id, ward);
            return;
        }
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
        let derelicts = targeting::Derelicts::of(db, &self.subsystems, &self.ai_seats, &self.idle_seats);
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
    pub(crate) fn guard_fire_targets(&self) -> Vec<(EntityId, EntityId)> {
        if self.scripted.is_empty() || !self.armada1() {
            return Vec::new();
        }
        let Some(db) = self.content.as_deref() else { return Vec::new() };
        let dip = Diplomacy::new(&self.players, &self.relations);
        self.scripted.rows.iter().filter_map(|(id, job)| {
            let Job::Guard { ward } = *job else { return None };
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
                        && flat(u.pos, t.pos) <= reach
                })
                .min_by_key(|t| (flat(u.pos, t.pos), t.id))
                .map(|t| (id, t.id))
        }).collect()
    }
}
