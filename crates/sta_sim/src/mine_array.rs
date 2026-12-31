//! Armada II family mine arrays: the `minearray` craft class that waits where it was made, chases
//! enemy craft that come near, blows up on them, and goes back home (read from the executable,
//! static; the Fleet Operations engines and Roots carry the same class; Armada I has none).
//!
//! Each tick a finished mine array:
//! 1. looks for an enemy craft or station (both views of the two seats enemy, not dying) whose
//!    distance from the mine, squared, is at most its class radius plus `detectRange` times the mine's class
//!    radius plus `detectRange`, and chases the first one found; with none it heads home, the place
//!    where it stood when it was finished.
//! 2. moves. Chasing: with `d` the distance to the target's centre less half its class radius (at least
//!    0.0001) and `v` the mine's speed, the acceleration toward the target is
//!    `acceleration / d + accelCont - v drag`; the mine's velocity is turned onto the line to the
//!    target, it moves `v dt + a dt^2 / 2` along it and its speed becomes `v + a dt`. When that step
//!    reaches `d`, the mine is removed and its `selfDestruct` explosion goes off at the target's
//!    centre over `destructRadius`. A target that is gone or dying stops the mine for the tick.
//!    Going home: `returnSpeed`, scaled down linearly within `slowdownDist` of home, straight at
//!    home, never past it; within 0.001 of home it stands.
//!
//! The chase and the return home are the mine controller's (`aiName`), not the class label's: a
//! mine array that names another controller runs that controller and never chases (read from the
//! executable, static; Roots' executable leaves the mine controller as stock).
//!
//! Interim (STA64's own): the first enemy is the one with the lowest id, where the engine takes the
//! first its map grid lists; a mine array under construction does nothing.

use serde::{Deserialize, Serialize};
use sta_content::{ContentDb, MineArray};
use sta_core::{EntityId, Fixed, TICK_HZ, Vec3};

use crate::avoid::object_centre;
use crate::relations::Diplomacy;
use crate::view::{Relation, UnitFlags};
use crate::world::{EntityKind, Fnv};
use crate::Sim;

/// What a mine array is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Mode {
    /// Nothing this tick (its target went away).
    Idle,
    Chase(EntityId),
    Home,
}

/// One mine array's state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Mine {
    pub home: Vec3,
    pub mode: Mode,
    pub vel: Vec3,
}

/// Every finished mine array, ascending id; in the digest and the snapshot once any exists.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct MineArrays {
    rows: Vec<(EntityId, Mine)>,
}

/// The distance to the target below which the engine stops dividing by it.
const NEAR: Fixed = Fixed::from_bits(429_497); // 0.0001
/// Closer to home than this, a mine stands.
const AT_HOME: Fixed = Fixed::from_bits(4_294_967); // 0.001

fn sub(a: Vec3, b: Vec3) -> Vec3 {
    Vec3 { x: a.x - b.x, y: a.y - b.y, z: a.z - b.z }
}

fn add(a: Vec3, b: Vec3) -> Vec3 {
    Vec3 { x: a.x + b.x, y: a.y + b.y, z: a.z + b.z }
}

fn scale(a: Vec3, k: Fixed) -> Vec3 {
    Vec3 { x: a.x * k, y: a.y * k, z: a.z * k }
}

fn length(a: Vec3) -> Fixed {
    (a.x * a.x + a.y * a.y + a.z * a.z).sqrt()
}

/// Whether a mine at `mine` of class radius `own` notices a unit at `at` of class radius `theirs`: the squared distance
/// against the product of the two radii, each widened by `detect`.
fn notices(mine: Vec3, own: Fixed, at: Vec3, theirs: Fixed, detect: Fixed) -> bool {
    let wide = |radius: Fixed| i128::from((radius + detect).max(Fixed::ZERO).to_bits());
    crate::combat::weapons::squared_3d(mine, at) <= wide(own) * wide(theirs)
}

/// Whether `def` runs the mine array's chase: an Armada II family mine array whose `aiName` names
/// the mine controller (see the module docs).
pub(crate) fn chases(db: &ContentDb, def: &sta_content::UnitDef) -> bool {
    db.profile().is_armada2() && def.mine_array.is_some() && def.controller == Some(sta_content::Controller::Mine)
}

impl MineArrays {
    pub(crate) fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    pub(crate) fn rows(&self) -> &[(EntityId, Mine)] {
        let MineArrays { rows } = self;
        rows
    }

    pub(crate) fn restore(rows: Vec<(EntityId, Mine)>) -> Option<MineArrays> {
        rows.is_sorted_by(|a, b| a.0 < b.0).then_some(MineArrays { rows })
    }

    pub(crate) fn hash_into(&self, h: &mut Fnv) {
        if self.is_empty() {
            return;
        }
        h.str("mine-arrays-v1");
        for (id, m) in &self.rows {
            h.u64(u64::from(id.0));
            let (mode, target) = match m.mode {
                Mode::Idle => (0, 0),
                Mode::Chase(t) => (1, t.0),
                Mode::Home => (2, 0),
            };
            h.u64(mode);
            h.u64(u64::from(target));
            for v in [m.home.x, m.home.y, m.home.z, m.vel.x, m.vel.y, m.vel.z] {
                h.u64(v.to_bits() as u64);
            }
        }
    }
}

/// How a chase step ends.
enum Chase {
    Move(Vec3, Vec3),
    Hit,
}

/// One chase step of a mine at `pos` with velocity `vel` toward a target at `at` of radius
/// `radius`, over `dt`.
fn chase(keys: &MineArray, pos: Vec3, vel: Vec3, at: Vec3, radius: Fixed, dt: Fixed) -> Chase {
    let delta = sub(at, pos);
    let d = length(delta);
    if d == Fixed::ZERO {
        return Chase::Hit;
    }
    let reach = (d - radius / Fixed::from_int(2)).max(NEAR);
    let speed = length(vel);
    let accel = keys.acceleration / reach + keys.accel_cont - speed * keys.drag;
    let dir = scale(delta, Fixed::ONE / d);
    let step = speed * dt + accel * dt * dt / Fixed::from_int(2);
    if reach <= step {
        return Chase::Hit;
    }
    Chase::Move(add(pos, scale(dir, step)), scale(dir, speed + accel * dt))
}

/// One step home from `pos` over `dt`: the new place and velocity.
fn go_home(keys: &MineArray, pos: Vec3, home: Vec3, dt: Fixed) -> (Vec3, Vec3) {
    let delta = sub(home, pos);
    let d = length(delta);
    if d < AT_HOME {
        return (pos, Vec3::ZERO);
    }
    let mut speed = keys.return_speed;
    if d < keys.slowdown_dist {
        speed = d / keys.slowdown_dist * speed;
    }
    let vel = scale(delta, speed / d);
    let step = (speed * dt).min(d);
    (add(pos, scale(delta, step / d)), vel)
}

impl Sim {
    /// The tick's mine arrays: new ones take their home, each looks for prey and moves.
    pub(crate) fn step_mine_arrays(&mut self) {
        let Some(db) = self.content.clone() else { return };
        if !db.profile().is_armada2() {
            return;
        }
        let keys_of = |db: &ContentDb, def| db.unit(def).filter(|d| chases(db, d)).and_then(|d| d.mine_array);
        let finished: Vec<(EntityId, Vec3, MineArray)> = self
            .units
            .iter()
            .filter(|u| u.progress.is_none() && u.hull[0] > Fixed::ZERO && !u.flags.contains(UnitFlags::DYING))
            .filter_map(|u| keys_of(&db, u.def).map(|k| (u.id, u.pos, k)))
            .collect();
        let old = std::mem::take(&mut self.mine_arrays.rows);
        let mut rows: Vec<(EntityId, Mine)> = finished
            .iter()
            .map(|&(id, pos, _)| {
                let kept = old.binary_search_by_key(&id, |r| r.0).ok().map(|i| old[i].1);
                (id, kept.unwrap_or(Mine { home: pos, mode: Mode::Idle, vel: Vec3::ZERO }))
            })
            .collect();
        let dt = Fixed::ONE / Fixed::from_int(TICK_HZ as i32);
        let mut hits = Vec::new();
        for ((id, mine), (_, _, keys)) in rows.iter_mut().zip(&finished) {
            let Some(me) = self.units.get(*id) else { continue };
            let (pos, owner) = (me.pos, me.owner);
            mine.mode = self.prey(&db, *id, pos, owner, keys.detect_range).map_or(Mode::Home, Mode::Chase);
            let (to, vel) = match mine.mode {
                Mode::Idle => continue,
                Mode::Home => go_home(keys, pos, mine.home, dt),
                Mode::Chase(target) => {
                    let Some(t) = self.units.get(target).filter(|t| t.hull[0] > Fixed::ZERO && !t.flags.contains(UnitFlags::DYING)) else {
                        mine.mode = Mode::Idle;
                        continue;
                    };
                    let radius = db.unit(t.def).map_or(Fixed::ZERO, sta_content::UnitDef::class_radius);
                    match chase(keys, pos, mine.vel, object_centre(&db, t), radius, dt) {
                        Chase::Move(to, vel) => (to, vel),
                        Chase::Hit => {
                            hits.push((*id, t.pos, keys.destruct_radius));
                            continue;
                        }
                    }
                }
            };
            mine.vel = vel;
            if let Some(u) = self.units.get_mut(*id) {
                u.pos = to;
            }
        }
        rows.retain(|(id, _)| !hits.iter().any(|h| h.0 == *id));
        self.mine_arrays.rows = rows;
        for (id, at, radius) in hits {
            self.queue_mine_blast(&db, id, at, radius);
            self.build_mine_explosion_object(id, at);
            self.despawn_detonated(id, at, radius);
        }
    }

    /// The first enemy craft or station a mine at `pos` notices ([`notices`]).
    fn prey(&self, db: &ContentDb, mine: EntityId, pos: Vec3, owner: sta_core::PlayerId, detect: Fixed) -> Option<EntityId> {
        let dip = Diplomacy::new(&self.players, &self.relations);
        let radius = |def| db.unit(def).map_or(Fixed::ZERO, sta_content::UnitDef::class_radius);
        let own = self.units.get(mine).map_or(Fixed::ZERO, |m| radius(m.def));
        self.units
            .iter()
            .filter(|u| u.id != mine && matches!(u.kind, EntityKind::Craft | EntityKind::Station))
            .filter(|u| u.hull[0] > Fixed::ZERO && !u.flags.contains(UnitFlags::DYING))
            .filter(|u| dip.is_seat(owner) && dip.is_seat(u.owner) && dip.confirmed(owner, u.owner) == Relation::Enemy)
            .find(|u| notices(pos, own, object_centre(db, u), radius(u.def), detect))
            .map(|u| u.id)
    }
}

#[cfg(test)]
#[path = "mine_array_tests.rs"]
mod tests;
