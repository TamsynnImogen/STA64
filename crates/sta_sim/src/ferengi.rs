//! Neutral encounters in legacy games. Stock ODFs select the roles, traders share
//! the regular berth queues, and scavengers use their authored tractor weapon.
//!
//! The salvage controller of an unowned craft (Armada II family: stock Armada II, Fleet
//! Operations 3.x and 4.0 and Roots run the same, unpatched routine; read from the executables,
//! static):
//!
//! - Its home is where it came into play: its placement on the map, or where it became unowned.
//!   The marauders a match sends in come into play at a random point off the map
//!   ([`Sim::off_map_pose`]), one at a time while there are fewer scavengers than seats, so an
//!   arrival counts until it is destroyed.
//! - No map edge holds it, nor a derelict from the moment it is towed (every tick, and for good).
//! - While idle (no move under way) it looks for the nearest derelict craft (distance with
//!   altitude, no range limit) every [`SALVAGE_SEARCH_TICKS`]; a station is never taken. Finding
//!   none, it stays where it is.
//! - It goes for the derelict while it may: marauders may steal, its own hull is at a fixed share
//!   of its maximum or more (`step_salvage`), the derelict is still derelict, nobody tows it, no
//!   hiding nebula covers it and no other scavenger going for it is closer. Otherwise it gives up
//!   and flies home.
//! - In range it fires its tractor, listed by the tech tree or not ([`Sim::commanded_a2_special`]). Whenever it holds a derelict and has no move under way:
//!   within [`HOME_REACH`] of home (ours: or where its movement data end the way there) the derelict is gone
//!   (stolen), its own hull and crew are restored and it stays there; else it sets off home and the computer warns the derelict's
//!   owner ([`SimEvent::SalvageTowStarted`]). When a way home of the same tow ended elsewhere, it
//!   first takes a new home at a random point off the map.
//!
//! Armada I keeps the earlier search and leaves over the nearest map edge with its tow (its
//! controller is not traced).
//!
//! The trade controller of an unowned craft (the same games; read from the executable, static; where
//! STA64 decides, the line says so):
//!
//! - Its home is where it came into play, for those a match sends in a random point off the map
//!   ([`Sim::off_map_pose`]); no map edge holds it.
//! - Free, it goes from where it is to a trading station that is due a visit, with goods that are worth the
//!   station's distance from its home. It flies home once they are sold, and as soon as its station is lost.
//! - Within [`HOME_REACH`] of home, or stopped where its movement data end the way there (ours), its hold
//!   is emptied, its hull and crew are restored, and it is free again. Something solid over the home
//!   gives it a new one off the map (ours: ships of the original slide over it).
//! - A match that sends traders in fills them up to [`TRADERS_PER_STATION`] for each trading station: a due
//!   station with no free trader waits while there are that many. Of more than that it takes free ones out of
//!   play, the first of its list first; one on a visit comes home before it goes.

use std::collections::BTreeSet;

use sta_content::{ContentDb, def::FerengiRole};
use sta_core::{ContentKey, EntityId, Fixed, TICK_HZ, Tick, Vec3};
use serde::{Deserialize, Serialize};

use crate::Sim;
use crate::command::Target;
use crate::event::{Departure, SimEvent};
use crate::economy::trade::TradeRules;
use crate::view::UnitFlags;
use crate::world::{Entities, Entity, EntityKind, Fnv, NEUTRAL, Table};

// The original's ambient spawner looks these entries up in the mount (static).
const TRADER_ODF: &str = "zfercarg";
const SCAVENGER_ODF: &str = "zferscav";
const SPAWN_INTERVAL: Tick = 15 * TICK_HZ as Tick;
const MARAUDERS_PER_MATCH: u8 = 100;
// The salvage controller's idle derelict search runs every 5 s (Armada II executable, static).
const SALVAGE_SEARCH_TICKS: Tick = 5 * TICK_HZ as Tick;
// A tow or a visit ends at home within 50 units on the ground plane (Armada II executable, static).
const HOME_REACH: i32 = 50;
// The ambient spawner keeps no more traders than this for each trading station (Armada II executable, static).
const TRADERS_PER_STATION: usize = 2;
// A scavenger goes for a derelict only with a quarter of its hull or more (Armada II executable, static).
const SALVAGE_HULL_SHARE: i32 = 4;

type VisitRows = Vec<(EntityId, Tick)>;
pub(crate) type FerengiRec = (bool, VisitRows);
/// The homes of the unowned traders and scavengers, and the derelict each scavenger goes for (Armada II family).
pub(crate) type SalvageRec = (Vec<(EntityId, Vec3)>, Vec<(EntityId, EntityId)>);
/// The unowned craft that have to come home ([`Ferengi::homebound`]).
pub(crate) type HomeboundRec = Vec<EntityId>;

/// The dispatch switches and the remaining marauder pool. All three defaults
/// are read from the Armada II executable, static.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Policy {
    pub(crate) can_trade: bool,
    pub(crate) can_steal: bool,
    marauders: u8,
}

impl Default for Policy {
    fn default() -> Self {
        Self { can_trade: true, can_steal: true, marauders: MARAUDERS_PER_MATCH }
    }
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Ferengi {
    spawn: bool,
    actors: Table<FerengiRole>,
    visits: Table<Tick>,
    pub(crate) policy: Policy,
    /// Armada II family: where each unowned trader and scavenger came into play.
    homes: Table<Vec3>,
    /// Armada II family: the derelict each unowned scavenger goes for.
    pursuits: Table<EntityId>,
    /// Armada II family: the unowned scavengers that set off home with the derelict they tow, and the
    /// unowned traders since they left home.
    homebound: BTreeSet<EntityId>,
}

impl Ferengi {
    pub(crate) fn enable_spawning(&mut self, db: &ContentDb, allowed: bool) {
        self.spawn = allowed
            && db.profile().is_armada2()
            && (template(db, TRADER_ODF, FerengiRole::Trader).is_some()
                || template(db, SCAVENGER_ODF, FerengiRole::Scavenger).is_some());
    }

    pub(crate) fn register(&mut self, db: &ContentDb, unit: &Entity) {
        if unit.owner == NEUTRAL
            && let Some(role) = db.unit(unit.def).and_then(|def| def.ferengi_role)
            && supported(db, role)
        {
            self.actors.insert(unit.id, role);
            if db.profile().is_armada2() && self.homes.get(unit.id).is_none() {
                self.homes.insert(unit.id, unit.pos);
            }
        }
    }

    pub(crate) fn remove(&mut self, id: EntityId) {
        self.actors.remove(id);
        self.visits.remove(id);
        self.homes.remove(id);
        self.pursuits.remove(id);
        self.homebound.remove(&id);
        let chasing: Vec<_> = self.pursuits.iter().filter(|(_, target)| **target == id).map(|(id, _)| id).collect();
        for scavenger in chasing {
            self.pursuits.remove(scavenger);
        }
    }

    /// Where the unowned trader or scavenger `id` came into play.
    pub(crate) fn home_of(&self, id: EntityId) -> Option<Vec3> {
        self.homes.get(id).copied()
    }

    /// Whether `id` is an unowned trader that has left home and not come back.
    pub(crate) fn flies_home(&self, id: EntityId) -> bool {
        self.homebound.contains(&id) && self.actors.get(id) == Some(&FerengiRole::Trader)
    }

    pub(crate) fn salvage_record(&self) -> SalvageRec {
        (
            self.homes.iter().map(|(id, at)| (id, *at)).collect(),
            self.pursuits.iter().map(|(id, target)| (id, *target)).collect(),
        )
    }

    /// Put the saved homes and pursuits back over the ones [`Ferengi::restore`] registered.
    pub(crate) fn restore_salvage(&mut self, (homes, pursuits): SalvageRec, units: &Entities) -> Option<()> {
        let scavenger = |id| self.actors.get(id) == Some(&FerengiRole::Scavenger);
        if homes.iter().any(|(id, _)| self.actors.get(*id).is_none())
            || pursuits.iter().any(|(id, target)| !scavenger(*id) || !units.contains(*target))
        {
            return None;
        }
        self.homes = Table::from_rows(homes)?;
        self.pursuits = Table::from_rows(pursuits)?;
        Some(())
    }

    /// The save record of the craft that have to come home, ascending id.
    pub(crate) fn homebound_record(&self) -> HomeboundRec {
        self.homebound.iter().copied().collect()
    }

    /// `None` for rows out of order or repeated, or for one that is no unowned trader or scavenger.
    pub(crate) fn restore_homebound(&mut self, rows: HomeboundRec) -> Option<()> {
        if rows.windows(2).any(|w| w[0] >= w[1]) || rows.iter().any(|&id| self.actors.get(id).is_none()) {
            return None;
        }
        self.homebound = rows.into_iter().collect();
        Some(())
    }

    pub(crate) fn record(&self) -> FerengiRec {
        let Ferengi {
            spawn,
            visits,
            // Every unowned unit with a role registers again (`restore`).
            actors: _,
            // Records of their own: the policy itself, `salvage_record`, `homebound_record`.
            policy: _,
            homes: _,
            pursuits: _,
            homebound: _,
        } = self;
        (
            *spawn,
            visits.iter().map(|(id, tick)| (id, *tick)).collect(),
        )
    }

    pub(crate) fn restore(
        (spawn, visits): FerengiRec,
        policy: Policy,
        units: &Entities,
        db: Option<&ContentDb>,
        tick: Tick,
    ) -> Option<Self> {
        let mut state = Self::default();
        if let Some(db) = db {
            state.enable_spawning(db, spawn);
            for unit in units.iter() {
                state.register(db, unit);
            }
        }
        if policy.marauders > MARAUDERS_PER_MATCH || state.spawn != spawn
            || visits
                .iter()
                .any(|(id, at)| *at > tick || !units.contains(*id))
        {
            return None;
        }
        state.visits = Table::from_rows(visits)?;
        state.policy = policy;
        Some(state)
    }

    pub(crate) fn hash_into(&self, h: &mut Fnv) {
        if self.spawn || !self.visits.is_empty() {
            h.str("ferengi");
            h.u64(u64::from(self.spawn));
            h.u64(self.visits.len() as u64);
            for (id, tick) in self.visits.iter() {
                h.u64(u64::from(id.0));
                h.u64(*tick);
            }
        }
        if self.policy != Policy::default() {
            h.str("ferengi policy");
            h.u64(u64::from(self.policy.can_trade));
            h.u64(u64::from(self.policy.can_steal));
            h.u64(u64::from(self.policy.marauders));
        }
        if !self.homes.is_empty() || !self.pursuits.is_empty() {
            h.str("salvage");
            h.u64(self.homes.len() as u64);
            for (id, at) in self.homes.iter() {
                h.u64(u64::from(id.0));
                h.fixed(at.x);
                h.fixed(at.y);
                h.fixed(at.z);
            }
            h.u64(self.pursuits.len() as u64);
            for (id, target) in self.pursuits.iter() {
                h.u64(u64::from(id.0));
                h.u64(u64::from(target.0));
            }
        }
        if !self.homebound.is_empty() {
            h.str("salvage homebound");
            h.u64(self.homebound.len() as u64);
            for id in &self.homebound {
                h.u64(u64::from(id.0));
            }
        }
    }
}

// Armada I places neutral salvage craft in selected maps. Its controller
// checks the match permission and uses the craft's tractor (data and static).
// Ambient dispatch and trade stay exclusive to the Armada II family.
fn supported(db: &ContentDb, role: FerengiRole) -> bool {
    db.profile().is_armada2()
        || (db.profile() == sta_content::Profile::Sta1Classic && role == FerengiRole::Scavenger)
}

pub(crate) fn has_role(db: &ContentDb, unit: &Entity, role: FerengiRole) -> bool {
    unit.owner == NEUTRAL
        && supported(db, role)
        && db
            .unit(unit.def)
            .is_some_and(|def| def.ferengi_role == Some(role))
}

fn template(db: &ContentDb, name: &str, role: FerengiRole) -> Option<ContentKey> {
    let key = db.key(name)?;
    (db.unit(key)?.ferengi_role == Some(role)).then_some(key)
}

/// Keep the flight inside the map so the normal movement and confinement
/// systems apply. The least distant boundary is chosen in fixed order.
fn exit_point(at: Vec3, (low, high): (Vec3, Vec3)) -> Vec3 {
    [
        Vec3 { x: low.x, ..at },
        Vec3 { x: high.x, ..at },
        Vec3 { z: low.z, ..at },
        Vec3 { z: high.z, ..at },
    ]
    .into_iter()
    .min_by_key(|&p| crate::combat::weapons::flat(at, p).1)
    .expect("four map edges")
}

fn at_home(at: Vec3, home: Vec3) -> bool {
    crate::combat::weapons::flat(at, home).1 <= Fixed::from_int(HOME_REACH)
}

/// Where the way of `ship` to its `home` ends: at home, or stopped as near as its movement model takes it (ours; the
/// smooth model ends a move within `tooCloseToTurn` of its goal).
fn came_home(db: &ContentDb, ship: &Entity, home: Vec3) -> bool {
    let stops = crate::kinematics::Model::for_content(db).arrival_speed(&ship.stats).is_some();
    at_home(ship.pos, home)
        || stops && ship.target.is_none() && crate::combat::weapons::flat(ship.pos, home).1 <= ship.stats.too_close_to_turn
}

/// What a craft gets at home.
fn restore(ship: &mut Entity) {
    ship.target = None;
    ship.hull[0] = ship.hull[1];
    if let Some(crew) = ship.crew.as_mut() {
        crew[0] = crew[1];
    }
}

/// Squared distance with altitude, as the salvage search measures it.
fn distance_sq(a: Vec3, b: Vec3) -> u128 {
    let dy = u128::from(a.y.to_bits().abs_diff(b.y.to_bits()));
    crate::group::dist_sq_xz(a, b).saturating_add(dy * dy)
}

impl Sim {
    pub(crate) fn step_ferengi(&mut self) {
        self.remove_barred_ferengi();
        if !self.ferengi.spawn && self.ferengi.actors.is_empty() {
            return;
        }
        let (Some(db), Some(bounds)) = (self.content.clone(), self.bounds) else {
            return;
        };
        if self.clock.is_multiple_of(SPAWN_INTERVAL) {
            if self.ferengi.spawn && !self.match_switches.ferengi_off && self.ferengi.policy.can_steal && self.ferengi.policy.marauders > 0 {
                let count = self
                    .ferengi
                    .actors
                    .iter()
                    .filter(|(_, role)| **role == FerengiRole::Scavenger)
                    .count();
                if count < self.players.len().min(21)
                    && let Some(key) = template(&db, SCAVENGER_ODF, FerengiRole::Scavenger)
                {
                    let (pos, heading) = self.off_map_pose().expect("the map has bounds");
                    if self.spawn_unqueued_def(key, NEUTRAL, pos, heading).is_some() {
                        self.ferengi.policy.marauders -= 1;
                    }
                }
            }
            if self.ferengi.policy.can_trade {
                self.dispatch_ferengi_traders(&db);
            }
        }

        if db.profile().is_armada2() {
            self.step_traders(&db);
            self.step_salvage(&db);
            return;
        }
        // Active tows are checked each tick. Searching the unit list for a
        // new wreck is only needed twice a second.
        let search = self.clock.is_multiple_of(TICK_HZ as Tick / 2);
        let mut claimed = BTreeSet::new();
        let scavengers: Vec<_> = self
            .ferengi
            .actors
            .iter()
            .filter_map(|(id, role)| {
                if *role == FerengiRole::Scavenger {
                    self.scavenger_tractor(&db, id).map(|beam| (id, beam))
                } else {
                    None
                }
            })
            .collect();
        for (_, (_, _, target)) in &scavengers {
            claimed.extend(target);
        }
        for (id, (slot, range, target)) in scavengers {
            let Some(ship) = self.units.get(id).filter(|ship| {
                has_role(&db, ship, FerengiRole::Scavenger)
                    && ship.orderable()
                    && ship.hull[0] > Fixed::ZERO
                    && !ship.flags.contains(UnitFlags::DYING)
            }) else {
                continue;
            };
            let pos = ship.pos;
            if let Some(target) = target {
                if self.is_derelict(target) == Some(true) {
                    let edge = exit_point(pos, bounds);
                    // Navigation clamps goals inside the map. A tow can never reach
                    // the raw edge if the boundary inset exceeds the exit tolerance.
                    let goal = self.confinement.active_volume(ship)
                        .map_or(edge, |volume| volume.check(edge, true).position);
                    if crate::combat::weapons::flat(pos, goal).1 <= Fixed::from_int(40) {
                        self.take_derelict(target);
                        self.retire(id);
                    } else {
                        self.set_target(id, Some(goal));
                    }
                }
                continue;
            }

            if !search || !self.ferengi.policy.can_steal {
                continue;
            }
            let Some(def) = db.unit(ship.def) else {
                continue;
            };
            let max = self.specials.max_energy(id, def);
            let energy = self.specials.energy_of(id).unwrap_or(max);
            if energy < max / Fixed::from_int(4) {
                continue;
            }
            let target = self
                .units
                .iter()
                .filter(|unit| {
                    unit.kind == EntityKind::Craft
                        && unit.owner.is_player()
                        && unit.hull[0] > Fixed::ZERO
                        && !unit.flags.contains(UnitFlags::CLOAKED)
                        && !unit.flags.contains(UnitFlags::DYING)
                        && !claimed.contains(&unit.id)
                        && self.active_tractor_for(&db, unit.id).is_none()
                        && self.is_derelict(unit.id) == Some(true)
                })
                // The salvage search includes altitude (Armada II executable, static).
                .min_by_key(|unit| {
                    let dy = u128::from(pos.y.to_bits().abs_diff(unit.pos.y.to_bits()));
                    (crate::group::dist_sq_xz(pos, unit.pos).saturating_add(dy * dy), unit.id)
                });
            let Some(target) = target else {
                self.set_target(id, Some(exit_point(pos, bounds)));
                continue;
            };
            let (target, at) = (target.id, target.pos);
            claimed.insert(target);
            if crate::combat::weapons::flat(pos, at).1 <= range
                && self.order_a2_special(&db, NEUTRAL, id, slot, Target::Entity(target))
                    == Some(true)
            {
                self.set_target(id, Some(exit_point(pos, bounds)));
            } else {
                self.set_target(id, Some(at));
            }
        }
    }

    /// The Armada II family's salvage controller for every unowned scavenger (module notes).
    fn step_salvage(&mut self, db: &ContentDb) {
        // INTERIM: one match-wide search phase; the original times each scavenger from its start.
        let search = self.clock.is_multiple_of(SALVAGE_SEARCH_TICKS);
        let scavengers: Vec<_> = self
            .ferengi
            .actors
            .iter()
            .filter(|(_, role)| **role == FerengiRole::Scavenger)
            .map(|(id, _)| id)
            .collect();
        for id in scavengers {
            self.lift_map_limit(id);
            // Without a tractor the controller never searches.
            let Some((slot, range, towing)) = self.scavenger_tractor(db, id) else {
                continue;
            };
            let Some(ship) = self.units.get(id).filter(|ship| {
                has_role(db, ship, FerengiRole::Scavenger)
                    && ship.orderable()
                    && ship.hull[0] > Fixed::ZERO
                    && !ship.flags.contains(UnitFlags::DYING)
            }) else {
                continue;
            };
            let (pos, idle, hull) = (ship.pos, ship.target.is_none(), ship.hull);
            // Every scavenger has a home from the moment it came into play.
            let Some(&home) = self.ferengi.homes.get(id) else { continue };
            let back = at_home(pos, home) || self.ferengi.homebound.contains(&id) && came_home(db, ship, home);
            if let Some(wreck) = towing {
                self.lift_map_limit(wreck);
                // Taking the derelict in tow ends the flight to it.
                let begins = self.ferengi.pursuits.remove(id).is_some();
                if self.is_derelict(wreck) != Some(true) || !(begins || idle) {
                    continue;
                }
                if back {
                    self.release_tractor(id, slot);
                    self.take_derelict(wreck);
                    restore(self.units.get_mut(id).expect("live scavenger"));
                    continue;
                }
                let mut goal = home;
                let failed = !self.ferengi.homebound.insert(id);
                if let Some(new) = self.off_map_home(failed) {
                    self.ferengi.homes.insert(id, new);
                    goal = new;
                }
                self.set_target(id, Some(goal));
                self.events.push(SimEvent::SalvageTowStarted { id: wreck });
                continue;
            }

            if let Some(&wreck) = self.ferengi.pursuits.get(id) {
                let at = self.units.get(wreck).map(|unit| unit.pos);
                let rival_closer = |at: Vec3| {
                    let own = distance_sq(pos, at);
                    self.ferengi.pursuits.iter().any(|(other, target)| {
                        other != id && *target == wreck
                            && self.units.get(other).is_some_and(|rival| distance_sq(rival.pos, at) < own)
                    })
                };
                let may_go = self.ferengi.policy.can_steal
                    && hull[1] > Fixed::ZERO
                    && hull[0] * Fixed::from_int(SALVAGE_HULL_SHARE) >= hull[1]
                    && at.is_some_and(|at| !rival_closer(at))
                    && self.salvageable(db, wreck)
                    // INTERIM (inferred): the original's target-disabling nebula read as a hiding nebula.
                    && self.weapons.hidden().binary_search(&wreck).is_err();
                let Some(at) = at.filter(|_| may_go) else {
                    self.ferengi.pursuits.remove(id);
                    self.set_target(id, Some(home));
                    continue;
                };
                if crate::combat::weapons::flat(pos, at).1 > range
                    || self.commanded_a2_special(db, NEUTRAL, id, slot, Target::Entity(wreck)) != Some(true)
                {
                    self.set_target(id, Some(at));
                }
                continue;
            }

            if search && idle {
                let nearest = self
                    .units
                    .iter()
                    .filter(|unit| self.salvageable(db, unit.id))
                    .min_by_key(|unit| (distance_sq(pos, unit.pos), unit.id))
                    .map(|unit| unit.id);
                if let Some(wreck) = nearest {
                    self.ferengi.pursuits.insert(id, wreck);
                    self.ferengi.homebound.remove(&id);
                }
            }
        }
    }

    /// The Armada II family's trade controller for every unowned trader, outside its visits (module notes).
    fn step_traders(&mut self, db: &ContentDb) {
        let traders: Vec<_> = self.ferengi.actors.iter().filter(|(_, role)| **role == FerengiRole::Trader).map(|(id, _)| id).collect();
        for id in traders {
            self.lift_map_limit(id);
            if !self.ferengi.homebound.contains(&id) || self.economy.trading(id) {
                continue;
            }
            let (Some(ship), Some(home)) = (self.units.get(id).filter(|u| u.hull[0] > Fixed::ZERO && !u.flags.contains(UnitFlags::DYING)), self.ferengi.home_of(id)) else { continue };
            let (back, idle, def) = (came_home(db, ship, home), ship.target.is_none(), ship.def);
            if back {
                self.ferengi.homebound.remove(&id);
                self.economy.end_visit(id);
                restore(self.units.get_mut(id).expect("live trader"));
            } else if idle {
                let covered = crate::avoid::solid_covers(db, &self.obstacles(), def, home, EntityId::NONE);
                let goal = match self.off_map_home(covered) {
                    Some(new) => {
                        self.ferengi.homes.insert(id, new);
                        new
                    }
                    None => home,
                };
                self.set_target(id, Some(goal));
            }
        }
    }

    /// A new home off the map when one is `needed`.
    fn off_map_home(&mut self, needed: bool) -> Option<Vec3> {
        needed.then(|| self.off_map_pose()).flatten().map(|(at, _)| at)
    }

    /// No map edge holds `id` any more.
    fn lift_map_limit(&mut self, id: EntityId) {
        if let Some(unit) = self.units.get(id) {
            self.confinement.set(unit, false);
        }
    }

    /// Takes `wreck` out of the match without a death; its owner is out with its last one.
    fn take_derelict(&mut self, wreck: EntityId) {
        let owner = self.units.get(wreck).map(|unit| unit.owner);
        self.retire(wreck);
        self.events.push(SimEvent::Departed { id: wreck, how: Departure::Salvaged });
        if let Some(owner) = owner {
            self.check_robbed_seat(owner);
        }
    }

    /// A derelict craft of a seat that nobody tows: what the salvage controller looks for.
    /// INTERIM (inferred readings, `docs/todo/odf-ainame-scavenger-tow.md`): the original's team
    /// flag read as "a seat's craft", its target field read as "nobody tows it".
    fn salvageable(&self, db: &ContentDb, id: EntityId) -> bool {
        self.units.get(id).is_some_and(|unit| {
            unit.kind == EntityKind::Craft
                && unit.owner.is_player()
                && unit.hull[0] > Fixed::ZERO
                && !unit.flags.contains(UnitFlags::DYING)
        }) && self.active_tractor_for(db, id).is_none()
            && self.is_derelict(id) == Some(true)
    }

    fn dispatch_ferengi_traders(&mut self, db: &ContentDb) {
        let rules = TradeRules(db, &self.attrs);
        let stations: Vec<_> = self
            .units
            .iter()
            .filter(|station| rules.station(station).is_some())
            .map(|station| station.id)
            .collect();
        let wanted = stations.len() * TRADERS_PER_STATION;
        let traders: Vec<_> = self.ferengi.actors.iter().filter(|(_, role)| **role == FerengiRole::Trader).map(|(id, _)| id).collect();
        let mut count = traders.len();
        if self.ferengi.spawn {
            let surplus = count.saturating_sub(wanted);
            for id in traders.into_iter().filter(|id| !self.ferengi.homebound.contains(id)).take(surplus).collect::<Vec<_>>() {
                self.retire(id);
                count -= 1;
            }
        }
        let mut idle: Vec<_> = self
            .ferengi
            .actors
            .iter()
            .filter_map(|(id, role)| {
                (*role == FerengiRole::Trader
                    && !self.ferengi.homebound.contains(&id)
                    && self.units.get(id).is_some_and(|u| has_role(db, u, *role) && u.hull[0] > Fixed::ZERO))
                .then_some(id)
            })
            .collect();
        idle.reverse();

        for station in stations {
            if self
                .ferengi
                .visits
                .get(station)
                .is_some_and(|&last| self.clock - last < db.rules().ferengi_visit_ticks())
                || self.economy.ferengi_visiting(station)
            {
                continue;
            }
            let trader = idle.pop().or_else(|| {
                if !self.ferengi.spawn || count >= wanted {
                    return None;
                }
                let key = template(db, TRADER_ODF, FerengiRole::Trader)?;
                let (at, heading) = self.off_map_pose()?;
                let id = self.spawn_unqueued_def(key, NEUTRAL, at, heading)?;
                count += 1;
                Some(id)
            });
            let Some((trader, home)) = trader.and_then(|id| Some((id, self.ferengi.home_of(id)?))) else { continue };
            if self
                .economy
                .dispatch_ferengi(db, &self.units, trader, station, home)
            {
                self.ferengi.homebound.insert(trader);
                self.ferengi.visits.insert(station, self.clock);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::WorldSource;
    use crate::command::{Command, CommandKind, Edit, MissionSwitch};
    use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
    use sta_content::{
        A2Effect, A2SpecialDef, A2Target, DefRef, Hardpoint, MapDef, MoveStats, Profile,
        TradeStationDef, UnitDef, WeaponDef, WeaponKind,
    };
    use sta_core::{PlayerId, TeamId};
    use std::sync::Arc;

    fn scenario() -> (Sim, Arc<ContentDb>, EntityId) {
        scenario_for(Profile::Sta2Classic)
    }

    /// The fixture tractor's `lifeSpan`: shorter than any way home below.
    const TRACTOR_LIFE: Tick = TICK_HZ as Tick;

    fn scenario_for(profile: Profile) -> (Sim, Arc<ContentDb>, EntityId) {
        scenario_with(profile, &[1])
    }

    /// Seat 1 owns the derelict-to-be and a port; the other `seats` own nothing.
    fn scenario_with(profile: Profile, seats: &[u8]) -> (Sim, Arc<ContentDb>, EntityId) {
        scenario_in_tree(profile, seats, None)
    }

    /// [`scenario_with`] in a match with the text tech tree `tree`.
    fn scenario_in_tree(profile: Profile, seats: &[u8], tree: Option<&str>) -> (Sim, Arc<ContentDb>, EntityId) {
        let mut tractor = WeaponDef::new("fixture_tractor", "tractor_bm", WeaponKind::Beam);
        tractor.range = Fixed::from_int(200);
        tractor.a2_special = Some(A2SpecialDef {
            effect: A2Effect::TractorBeam(Fixed::from_int(25)),
            target: A2Target::Entity,
            flight: TRACTOR_LIFE,
            duration: 0,
            max_targets: 1,
            hit_condition: 0,
            projectile: false,
        });

        let mobile = |name, class, role| {
            let mut ship = UnitDef::new(name, class);
            ship.ferengi_role = Some(role);
            ship.hull = Fixed::from_int(100);
            ship.movement = MoveStats::from_f32(200.0, 2.0, 2.0, 2.0, 1.0);
            ship
        };
        let mut trader = mobile(TRADER_ODF, "cargo_ship", FerengiRole::Trader);
        trader.trade_cargo_capacity = Some(Fixed::from_int(40));
        let mut scavenger = mobile(SCAVENGER_ODF, "scavenger", FerengiRole::Scavenger);
        scavenger.hardpoints = vec![Hardpoint {
            weapon: DefRef::new("fixture_tractor"),
            node: "hp".into(),
            arc: None,
        }];

        let mut port = UnitDef::new("port", "trading_station");
        port.hull = Fixed::from_int(100);
        port.trade_station = Some(TradeStationDef {
            transfer_rate: Fixed::from_int(100),
            profit_share: Fixed::ONE,
            goods: Vec::new(),
        });
        let mut wreck = UnitDef::new("wreck", "craft");
        wreck.hull = Fixed::from_int(100);
        wreck.crew = Fixed::from_int(20);
        wreck.maximum_crew = Some(wreck.crew);

        let mut db = ContentDb::builder()
            .profile(profile)
            .features(profile.features())
            .weapon(tractor)
            .unit(trader)
            .unit(scavenger)
            .unit(port)
            .unit(wreck)
            .build()
            .unwrap();
        if let Some(text) = tree {
            let (tree, warnings) = sta_content::TechTree::parse("fixture.tt", text);
            assert!(warnings.is_empty(), "{warnings:?}");
            db = db.with_tech_tree(tree);
        }
        let db = Arc::new(db);
        let mut map = MapDef::empty();
        map.bounds.0.x = Fixed::from_int(-800);
        map.bounds.1.x = Fixed::from_int(800);
        map.bounds.0.z = Fixed::from_int(-800);
        map.bounds.1.z = Fixed::from_int(800);
        let owner = PlayerId(1);
        let mut sim = Sim::from_setup(&GameSetup {
            seed: 42,
            map: Arc::new(map),
            content: db.clone(),
            players: seats.iter().map(|&seat| PlayerSetup {
                id: PlayerId(seat),
                team: TeamId(seat),
                race: String::new(),
                control: Control::Idle,
            }).collect(),
            options: GameOptions::default(),
        });
        let wreck = sim
            .spawn_def(
                db.key("wreck").unwrap(),
                owner,
                Vec3 {
                    x: Fixed::from_int(250),
                    ..Vec3::ZERO
                },
                (Fixed::ZERO, Fixed::ONE),
            )
            .unwrap();
        sim.spawn_def(
            db.key("port").unwrap(),
            owner,
            Vec3::ZERO,
            (Fixed::ZERO, Fixed::ONE),
        )
        .unwrap();
        (sim, db, wreck)
    }

    #[test]
    fn ferengi_visit_a_station_and_salvage_with_the_authored_beam() {
        let (mut sim, db, wreck) = scenario();
        let crew = Command {
            player: PlayerId::SCRIPT,
            seq: 0,
            kind: CommandKind::Edit(Edit::UnitCrew(wreck, Fixed::ZERO)),
        };
        sim.step(&[crew]);
        assert_eq!(sim.is_derelict(wreck), Some(true));
        assert_eq!(sim.ferengi.actors.len(), 2);
        let start = sim.units.get(wreck).unwrap().pos;
        for _ in 0..(30 * TICK_HZ) {
            sim.step(&[]);
            if sim.units.get(wreck).is_some_and(|unit| unit.pos != start) {
                break;
            }
        }
        assert_ne!(sim.units.get(wreck).expect("wreck in tow").pos, start);
        let mut restored = Sim::from_snapshot(&sim.snapshot(), Some(db)).unwrap();

        for _ in 0..(40 * TICK_HZ) {
            sim.step(&[]);
            restored.step(&[]);
        }
        assert_eq!(sim.digest(), restored.digest());
        assert!(
            !sim.units.contains(wreck),
            "the tractor towed the derelict off the map"
        );
        assert!(
            sim.economy
                .stock_of(PlayerId(1))
                .get(1)
                .is_some_and(|&amount| amount > Fixed::ZERO)
        );
        assert!(sim.economy.stock_of(NEUTRAL).is_empty());
    }

    fn trader(sim: &Sim) -> Option<EntityId> {
        sim.ferengi.actors.iter().find(|(_, role)| **role == FerengiRole::Trader).map(|(id, _)| id)
    }

    fn port(sim: &Sim) -> EntityId {
        sim.units.iter().find(|u| u.kind == EntityKind::Station).unwrap().id
    }

    fn latinum(sim: &Sim) -> Fixed {
        sim.economy.stock_of(PlayerId(1)).get(1).copied().unwrap_or(Fixed::ZERO)
    }

    /// A match with traders and no marauders.
    fn trade_only(profile: Profile) -> Sim {
        let (mut sim, _, _) = scenario_for(profile);
        sim.ferengi.policy.can_steal = false;
        sim.step(&[]);
        sim
    }

    #[test]
    fn a_trader_comes_from_off_the_map_goes_home_and_visits_again_from_there() {
        for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            let mut sim = trade_only(profile);
            let ship = trader(&sim).expect("one arrival");
            let home = sim.ferengi.home_of(ship).unwrap();
            assert!(off_map(home), "{profile:?}");
            assert!(crate::combat::weapons::flat(sim.units.get(ship).unwrap().pos, home).1 <= Fixed::from_int(HOME_REACH), "{profile:?}: it starts at home");
            sim.units.get_mut(ship).unwrap().hull[0] = Fixed::from_int(40);
            until(&mut sim, "the visit", |sim| latinum(sim) > Fixed::ZERO);
            let mut back = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
            until(&mut sim, "the way home", |sim| !sim.ferengi.homebound.contains(&ship));
            while back.clock < sim.clock {
                back.step(&[]);
            }
            assert_eq!(back.digest(), sim.digest(), "{profile:?}");
            let unit = sim.units.get(ship).unwrap();
            assert!(crate::combat::weapons::flat(unit.pos, home).1 <= Fixed::from_int(HOME_REACH), "{profile:?}");
            assert_eq!(unit.hull[0], unit.hull[1], "{profile:?}: repaired at home");
            let earned = latinum(&sim);
            for _ in 0..(sim.content.as_ref().unwrap().rules().ferengi_visit_ticks() + 60 * TICK_HZ as Tick) {
                sim.step(&[]);
            }
            assert!(latinum(&sim) > earned, "{profile:?}: the same trader comes again");
            assert_eq!(trader(&sim), Some(ship), "{profile:?}");
        }
    }

    /// The goods are worth the way from the trader's home.
    #[test]
    fn a_trader_from_farther_off_pays_more() {
        let paid = |x: i32| {
            let (mut sim, db, _) = scenario();
            sim.ferengi.spawn = false;
            let home = Vec3 { x: Fixed::from_int(x), ..Vec3::ZERO };
            sim.spawn_def(db.key(TRADER_ODF).unwrap(), NEUTRAL, home, (Fixed::ZERO, Fixed::ONE)).unwrap();
            until(&mut sim, "the visit", |sim| latinum(sim) > Fixed::ZERO);
            latinum(&sim)
        };
        assert!(paid(-700) > paid(-350));
    }

    /// The match takes it out of play as well, but not before it is home.
    #[test]
    fn a_trader_whose_station_is_lost_goes_home() {
        let mut sim = trade_only(Profile::Sta2Classic);
        let ship = trader(&sim).unwrap();
        for _ in 0..(3 * TICK_HZ) {
            sim.step(&[]);
        }
        let home = sim.ferengi.home_of(ship).unwrap();
        assert!(crate::combat::weapons::flat(sim.units.get(ship).unwrap().pos, home).1 > Fixed::from_int(HOME_REACH));
        let port = port(&sim);
        sim.retire(port);
        until(&mut sim, "the way home", |sim| !sim.ferengi.homebound.contains(&ship));
        assert!(crate::combat::weapons::flat(sim.units.get(ship).unwrap().pos, home).1 <= Fixed::from_int(HOME_REACH));
        assert!(!sim.economy.trading(ship));
        for _ in 0..=SPAWN_INTERVAL {
            sim.step(&[]);
        }
        assert!(sim.ferengi.actors.is_empty(), "no station, no trader");
    }

    /// Its movement data stop it farther from its home than [`HOME_REACH`].
    #[test]
    fn a_trader_that_stops_short_of_its_home_is_free_again() {
        let mut sim = trade_only(Profile::Sta2Classic);
        let ship = trader(&sim).unwrap();
        until(&mut sim, "the visit", |sim| latinum(sim) > Fixed::ZERO);
        until(&mut sim, "clear of the station", |sim| !sim.economy.trading(ship));
        let home = sim.ferengi.home_of(ship).unwrap();
        let unit = sim.units.get_mut(ship).unwrap();
        unit.stats.too_close_to_turn = Fixed::from_int(200);
        (unit.pos, unit.speed, unit.target) = (Vec3 { x: home.x + Fixed::from_int(150), ..home }, Fixed::ZERO, None);
        for _ in 0..3 {
            sim.step(&[]);
        }
        assert!(!sim.ferengi.homebound.contains(&ship));
        assert!(!at_home(sim.units.get(ship).unwrap().pos, home));
    }

    /// A match set up without Ferengi sends no marauder in; the station's trader comes all the same.
    #[test]
    fn without_ferengi_only_the_trader_arrives() {
        for off in [false, true] {
            let (mut sim, _, _) = scenario();
            sim.match_switches.ferengi_off = off;
            sim.step(&[]);
            let arrived = |role| sim.ferengi.actors.iter().filter(|(_, r)| **r == role).count();
            assert_eq!((arrived(FerengiRole::Scavenger), arrived(FerengiRole::Trader)), (usize::from(!off), 1));
        }
    }

    /// One pushed off its home goes to the next station from where it is.
    #[test]
    fn a_free_trader_need_not_be_at_home() {
        let (mut sim, db, _) = scenario();
        sim.ferengi.spawn = false;
        let home = Vec3 { x: Fixed::from_int(-700), ..Vec3::ZERO };
        let ship = sim.spawn_def(db.key(TRADER_ODF).unwrap(), NEUTRAL, home, (Fixed::ZERO, Fixed::ONE)).unwrap();
        sim.units.get_mut(ship).unwrap().pos.x = Fixed::from_int(-500);
        sim.dispatch_ferengi_traders(&db);
        assert!(sim.economy.trading(ship) && sim.ferengi.homebound.contains(&ship));
    }

    /// Both traders of the one station are out: its visit waits for one of them.
    #[test]
    fn a_due_visit_sends_no_third_trader() {
        let mut sim = trade_only(Profile::Sta2Classic);
        let db = sim.content.clone().unwrap();
        let (first, port) = (trader(&sim).unwrap(), port(&sim));
        let at = Vec3 { x: Fixed::from_int(-700), ..Vec3::ZERO };
        let second = sim.spawn_def(db.key(TRADER_ODF).unwrap(), NEUTRAL, at, (Fixed::ZERO, Fixed::ONE)).unwrap();
        sim.ferengi.homebound.extend([first, second]);
        sim.economy.end_visit(first);
        sim.ferengi.visits.remove(port);
        sim.dispatch_ferengi_traders(&db);
        assert_eq!(sim.ferengi.actors.len(), 2);
        assert!(sim.ferengi.visits.get(port).is_none(), "still due");
        sim.ferengi.homebound.remove(&second);
        sim.dispatch_ferengi_traders(&db);
        assert!(sim.economy.trading(second) && sim.ferengi.visits.get(port).is_some());
    }

    /// Clear of the station it no longer keeps others from the berth.
    #[test]
    fn a_trader_on_its_way_home_frees_the_berth() {
        let mut sim = trade_only(Profile::Sta2Classic);
        let ship = trader(&sim).unwrap();
        until(&mut sim, "the visit", |sim| latinum(sim) > Fixed::ZERO);
        for _ in 0..(2 * TICK_HZ) {
            sim.step(&[]);
        }
        assert!(sim.ferengi.homebound.contains(&ship) && sim.economy.trade_dock_of(ship).is_none());
        assert_eq!(sim.units.get(ship).unwrap().target, sim.ferengi.home_of(ship));
    }

    /// Rocks over its home: it takes a new one instead of waiting beside them for ever.
    #[test]
    fn a_trader_whose_home_rocks_cover_takes_a_new_one() {
        let mut sim = trade_only(Profile::Sta2Classic);
        let ship = trader(&sim).unwrap();
        let home = sim.ferengi.home_of(ship).unwrap();
        until(&mut sim, "the visit", |sim| latinum(sim) > Fixed::ZERO);
        sim.regions.push(sta_content::Region {
            kind: sta_content::RegionKind::AsteroidField, odf: "fx_rocks".into(),
            shape: sta_content::RegionShape::Sphere { centre: home, radius: Fixed::from_int(150) },
        });
        until(&mut sim, "the way home", |sim| !sim.ferengi.homebound.contains(&ship));
        assert_ne!(sim.ferengi.home_of(ship), Some(home));
    }

    #[test]
    fn a_match_keeps_two_traders_for_each_station() {
        let mut sim = trade_only(Profile::Sta2Classic);
        let db = sim.content.clone().unwrap();
        let first = trader(&sim).unwrap();
        for x in [-300, 0, 300] {
            let at = Vec3 { x: Fixed::from_int(x), z: Fixed::from_int(600), ..Vec3::ZERO };
            sim.spawn_def(db.key(TRADER_ODF).unwrap(), NEUTRAL, at, (Fixed::ZERO, Fixed::ONE)).unwrap();
        }
        assert!(sim.ferengi.homebound.contains(&first));
        sim.dispatch_ferengi_traders(&db);
        assert_eq!(sim.ferengi.actors.len(), 2);
        assert_eq!(trader(&sim), Some(first), "the one on its visit stays");
    }

    #[test]
    fn classic_salvage_needs_a_placed_neutral_controller_and_permission() {
        let (mut sim, db, wreck) = scenario_for(Profile::Sta1Classic);
        sim.step(&[Command {
            player: PlayerId::SCRIPT,
            seq: 0,
            kind: CommandKind::Edit(Edit::UnitCrew(wreck, Fixed::ZERO)),
        }]);
        assert!(sim.ferengi.actors.is_empty());
        let key = db.key(SCAVENGER_ODF).unwrap();
        let pos = Vec3 { x: Fixed::from_int(180), ..Vec3::ZERO };
        let heading = (Fixed::ZERO, Fixed::ONE);
        sim.spawn_def(key, PlayerId(1), Vec3::ZERO, heading).unwrap();
        assert!(sim.ferengi.actors.is_empty());
        let neutral = sim.spawn_def(key, NEUTRAL, pos, heading).unwrap();
        sim.ferengi.policy.can_steal = false;
        for _ in 0..SPAWN_INTERVAL { sim.step(&[]); }
        assert_eq!(sim.ferengi.actors.len(), 1);
        assert!(sim.scavenger_tractor(&db, neutral).unwrap().2.is_none());
        sim.ferengi.policy.can_steal = true;
        let mut restored = Sim::from_snapshot(&sim.snapshot(), Some(db)).unwrap();
        for _ in 0..(30 * TICK_HZ) { restored.step(&[]); }
        assert!(!restored.units.contains(wreck));
        assert!(!restored.units.contains(neutral));
        assert!(restored.ferengi.actors.is_empty());
    }

    #[test]
    fn a_late_derelict_is_found_by_distance_including_altitude() {
        let (mut sim, db, wreck) = scenario();
        // On the map, whose edges would hold the wrecks beside an arrival.
        sim.ferengi.spawn = false;
        let origin = Vec3 { x: Fixed::from_int(-600), ..Vec3::ZERO };
        let scav = sim.spawn_def(db.key(SCAVENGER_ODF).unwrap(), NEUTRAL, origin, (Fixed::ZERO, Fixed::ONE)).unwrap();
        let other = sim.spawn_def(db.key("wreck").unwrap(), PlayerId(1), origin, (Fixed::ZERO, Fixed::ONE)).unwrap();
        sim.units.get_mut(other).unwrap().pos.y = Fixed::from_int(180);
        sim.units.get_mut(wreck).unwrap().pos = Vec3 {
            x: origin.x * Fixed::from_f64(0.9), z: origin.z * Fixed::from_f64(0.9), ..origin
        };
        let ship = sim.units.get_mut(wreck).unwrap();
        ship.flags = ship.flags.with(UnitFlags::ENGINES_OFF, true);
        for _ in 0..TICK_HZ { sim.step(&[]); }
        assert_eq!(sim.is_derelict(wreck), Some(false));
        assert!(sim.scavenger_tractor(&db, scav).unwrap().2.is_none());
        let disable = |id, seq| Command {
            player: PlayerId::SCRIPT, seq, kind: CommandKind::Edit(Edit::UnitCrew(id, Fixed::ZERO)),
        };
        sim.step(&[disable(wreck, 1), disable(other, 2)]);
        // The idle search runs on its own timer.
        for _ in 0..(SALVAGE_SEARCH_TICKS + TICK_HZ as Tick) {
            if let Some(target) = sim.scavenger_tractor(&db, scav).and_then(|s| s.2) {
                assert_eq!(target, wreck);
                return;
            }
            sim.step(&[]);
        }
        panic!("no tow");
    }

    /// Roots, no arrivals from the edge: a scavenger placed unowned on the map, and the wreck made
    /// derelict.
    fn placed(hull: i32) -> (Sim, Arc<ContentDb>, EntityId, EntityId, Vec3) {
        let (mut sim, db, wreck) = scenario_for(Profile::Fo4);
        sim.ferengi.spawn = false;
        sim.step(&[Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(Edit::UnitCrew(wreck, Fixed::ZERO)) }]);
        let home = Vec3 { x: Fixed::from_int(-300), z: Fixed::from_int(100), ..Vec3::ZERO };
        let scav = sim.spawn_def(db.key(SCAVENGER_ODF).unwrap(), NEUTRAL, home, (Fixed::ZERO, Fixed::ONE)).unwrap();
        sim.units.get_mut(scav).unwrap().hull[0] = Fixed::from_int(hull);
        (sim, db, scav, wreck, home)
    }

    #[test]
    fn a_placed_unowned_scavenger_tows_a_derelict_home_and_stays() {
        let (mut sim, db, scav, wreck, home) = placed(60);
        assert_eq!(sim.is_derelict(wreck), Some(true));
        assert_eq!(sim.ferengi.homes.get(scav), Some(&home));
        let start = sim.units.get(wreck).unwrap().pos;
        let mut warned = 0;
        let mut step = |sim: &mut Sim| {
            warned += sim.step(&[]).events.iter().filter(|e| matches!(e, SimEvent::SalvageTowStarted { id } if *id == wreck)).count();
        };
        while sim.units.get(wreck).is_some_and(|unit| unit.pos == start) {
            assert!(sim.clock < 30 * TICK_HZ as Tick, "no tow");
            step(&mut sim);
        }
        let mut restored = Sim::from_snapshot(&sim.snapshot(), Some(db)).unwrap();
        assert_eq!(restored.digest(), sim.digest());
        for _ in 0..(90 * TICK_HZ) {
            if !sim.units.contains(wreck) {
                break;
            }
            step(&mut sim);
            restored.step(&[]);
        }
        assert_eq!(warned, 1, "the owner is warned once, as the tow begins");
        assert_eq!(sim.digest(), restored.digest());
        assert!(!sim.units.contains(wreck), "the derelict was taken home");
        let ship = sim.units.get(scav).expect("the scavenger stays");
        assert!(crate::combat::weapons::flat(ship.pos, home).1 <= Fixed::from_int(HOME_REACH));
        assert_eq!(ship.hull[0], ship.hull[1], "repaired at home");
        assert!(sim.ferengi.actors.get(scav).is_some());
    }

    /// Whether a scavenger of `owner` beside the derelict has it in tow within ten seconds, in a match with the tech
    /// tree `tree`. A seat's scavenger is ordered to use its tractor on it, an unowned one acts on its own.
    fn tows(profile: Profile, owner: PlayerId, tree: &str) -> bool {
        let (mut sim, db, wreck) = scenario_in_tree(profile, &[1], Some(tree));
        sim.ferengi.spawn = false;
        derelict(&mut sim, wreck);
        assert_eq!(sim.is_derelict(wreck), Some(true));
        let at = Vec3 { x: Fixed::from_int(150), ..Vec3::ZERO };
        let scav = sim.spawn_def(db.key(SCAVENGER_ODF).unwrap(), owner, at, (Fixed::ONE, Fixed::ZERO)).unwrap();
        if owner.is_player() {
            let order = crate::command::Order::Special { units: vec![scav], slot: 0, target: Target::Entity(wreck) };
            sim.step(&[Command { player: owner, seq: 0, kind: CommandKind::Order(order) }]);
        }
        (0..10 * TICK_HZ).any(|_| {
            sim.step(&[]);
            sim.active_tractor_for(&db, wreck).is_some()
        })
    }

    /// The salvage controller does not ask the tech tree for its tractor; a player's order of the same weapon does.
    #[test]
    fn an_unowned_scavenger_tows_with_a_tractor_the_tech_tree_does_not_list() {
        for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            let (unlisted, listed) = ("port.odf 0\n", "port.odf 0\nfixture_tractor.odf 0\n");
            assert!(tows(profile, NEUTRAL, unlisted), "{profile:?}: unowned");
            assert!(!tows(profile, PlayerId(1), unlisted), "{profile:?}: a player's order, unlisted");
            assert!(tows(profile, PlayerId(1), listed), "{profile:?}: a player's order, listed");
        }
    }

    #[test]
    fn a_weak_or_idle_scavenger_stays_home() {
        // Below the hull share it goes for the derelict, gives up and stays home (each search
        // picks the derelict again and drops it on the next update).
        let (mut sim, _, scav, wreck, home) = placed(20);
        let start = sim.units.get(wreck).unwrap().pos;
        for _ in 0..(20 * TICK_HZ) {
            sim.step(&[]);
            assert!(sim.ferengi.pursuits.is_empty() || sim.clock.is_multiple_of(SALVAGE_SEARCH_TICKS) || (sim.clock - 1).is_multiple_of(SALVAGE_SEARCH_TICKS));
        }
        assert_eq!(sim.units.get(wreck).map(|unit| unit.pos), Some(start));
        assert_eq!(sim.units.get(scav).unwrap().pos, home);

        // With nothing to salvage it stays where it is instead of leaving for the edge.
        sim.retire(wreck);
        sim.units.get_mut(scav).unwrap().hull[0] = Fixed::from_int(100);
        for _ in 0..(20 * TICK_HZ) {
            sim.step(&[]);
        }
        assert_eq!(sim.units.get(scav).unwrap().pos, home);
    }

    /// Whether `at` lies outside the test map.
    fn off_map(at: Vec3) -> bool {
        let edge = Fixed::from_int(800);
        at.x < -edge || at.x > edge || at.z < -edge || at.z > edge
    }

    fn derelict(sim: &mut Sim, id: EntityId) {
        sim.step(&[Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(Edit::UnitCrew(id, Fixed::ZERO)) }]);
    }

    /// Steps until `done`, at most a minute and a half.
    fn until(sim: &mut Sim, what: &str, done: impl Fn(&Sim) -> bool) {
        for _ in 0..(90 * TICK_HZ) {
            if done(sim) {
                return;
            }
            sim.step(&[]);
        }
        panic!("never: {what}");
    }

    #[test]
    fn a_marauder_waits_off_the_map_steals_from_there_and_keeps_counting() {
        let (mut sim, db, wreck) = scenario_for(Profile::Fo4);
        sim.ferengi.policy.can_trade = false;
        sim.step(&[]);
        let marauders = |sim: &Sim| sim.ferengi.actors.iter().map(|(id, _)| id).collect::<Vec<_>>();
        let [scav] = marauders(&sim)[..] else { panic!("one arrival") };
        let home = sim.units.get(scav).unwrap().pos;
        assert!(off_map(home));
        assert_eq!(sim.ferengi.homes.get(scav), Some(&home));
        // Nothing to salvage: it waits there, and with one seat no other one comes.
        for _ in 0..(2 * SPAWN_INTERVAL) {
            sim.step(&[]);
        }
        assert_eq!((marauders(&sim), sim.units.get(scav).unwrap().pos), (vec![scav], home));

        // The map edge held the derelict until it was towed.
        assert_eq!(sim.confinement.flag(sim.units.get(wreck).unwrap()), Some(true));
        derelict(&mut sim, wreck);
        until(&mut sim, "the derelict crosses the edge", |sim| sim.units.get(wreck).is_some_and(|u| off_map(u.pos)));
        until(&mut sim, "the derelict is taken", |sim| !sim.units.contains(wreck));
        let ship = sim.units.get(scav).expect("the marauder stays");
        assert!(crate::combat::weapons::flat(ship.pos, home).1 <= Fixed::from_int(HOME_REACH));

        // It comes back for another one, and is still the only one.
        let second = sim.spawn_def(db.key("wreck").unwrap(), PlayerId(1), Vec3::ZERO, (Fixed::ZERO, Fixed::ONE)).unwrap();
        derelict(&mut sim, second);
        let mut told = Vec::new();
        for _ in 0..(90 * TICK_HZ) {
            told.extend(sim.step(&[]).events.into_iter().filter(|e| matches!(e, SimEvent::Departed { .. } | SimEvent::Destroyed { .. })));
            if !sim.units.contains(second) {
                break;
            }
        }
        assert_eq!(told, [SimEvent::Departed { id: second, how: Departure::Salvaged }], "taken, not destroyed");
        assert_eq!(marauders(&sim), [scav]);
        assert_eq!(sim.ferengi.policy.marauders, MARAUDERS_PER_MATCH - 1);
        // Only its end makes room for the next.
        sim.retire(scav);
        until(&mut sim, "the next arrival", |sim| !marauders(sim).is_empty());
        assert_eq!(sim.ferengi.policy.marauders, MARAUDERS_PER_MATCH - 2);
    }

    #[test]
    fn a_tow_outlasts_the_tractor_ordnances_life() {
        let (mut sim, db, scav, wreck, _) = placed(100);
        let towing = |sim: &Sim| sim.scavenger_tractor(&db, scav).unwrap().2 == Some(wreck);
        until(&mut sim, "the tow", |sim| towing(sim));
        let (mut ticks, mut warned) = (0, 0);
        while sim.units.contains(wreck) {
            assert!(towing(&sim), "dropped after {ticks} ticks");
            warned += sim.step(&[]).events.iter().filter(|e| matches!(e, SimEvent::SalvageTowStarted { .. })).count();
            ticks += 1;
        }
        assert!(ticks > 2 * TRACTOR_LIFE, "a way home of {ticks} ticks");
        assert_eq!(warned, 1, "one tow, one warning");
    }

    /// Three seats at war with one ship each; the first one's becomes a derelict that a marauder takes.
    fn robbed_seat() -> (Sim, EntityId, EntityId) {
        let (mut sim, db, wreck) = scenario_with(Profile::Fo4, &[1, 2, 3]);
        sim.ferengi.policy.can_trade = false;
        let port = sim.units.iter().find(|u| u.kind == EntityKind::Station).unwrap().id;
        sim.retire(port);
        let mut ship = |seat, z| sim.spawn_def(db.key("wreck").unwrap(), PlayerId(seat),
            Vec3 { x: Fixed::from_int(-700), z: Fixed::from_int(z), ..Vec3::ZERO }, (Fixed::ZERO, Fixed::ONE)).unwrap();
        ship(2, 700);
        let last = ship(3, -700);
        derelict(&mut sim, wreck);
        assert!(!sim.is_eliminated(PlayerId(1)), "the others still fight, and it may be crewed again");
        (sim, wreck, last)
    }

    #[test]
    fn a_stolen_last_ship_eliminates_its_owner() {
        let (mut sim, wreck, _) = robbed_seat();
        while sim.units.contains(wreck) {
            assert!(!sim.is_eliminated(PlayerId(1)) && sim.clock < 90 * TICK_HZ as Tick);
            sim.step(&[]);
        }
        assert!(sim.is_eliminated(PlayerId(1)));
        assert_eq!(sim.winners(), None, "two seats fight on");
    }

    #[test]
    fn a_derelict_dropped_off_the_map_does_not_keep_its_seat_in() {
        let (mut sim, wreck, last) = robbed_seat();
        until(&mut sim, "the derelict crosses the edge", |sim| sim.units.get(wreck).is_some_and(|u| off_map(u.pos)));
        sim.ferengi.spawn = false;
        let scav = sim.ferengi.actors.iter().next().unwrap().0;
        sim.retire(scav);
        for _ in 0..TICK_HZ {
            sim.step(&[]);
        }
        assert!(off_map(sim.units.get(wreck).unwrap().pos) && !sim.is_eliminated(PlayerId(1)));
        derelict(&mut sim, last);
        assert!(sim.is_eliminated(PlayerId(1)) && sim.is_eliminated(PlayerId(3)));
        assert_eq!(sim.winners(), Some(vec![PlayerId(2)]));
    }

    #[test]
    fn a_failed_way_home_takes_a_new_home_off_the_map_and_warns_again() {
        let (mut sim, db, scav, wreck, home) = placed(100);
        until(&mut sim, "the way home", |sim| sim.ferengi.homebound.contains(&scav));
        assert_eq!(sim.ferengi.homes.get(scav), Some(&home));
        // The way home ends short of it.
        sim.set_target(scav, None);
        let mut back = Sim::from_snapshot(&sim.snapshot(), Some(db.clone())).unwrap();
        assert_eq!(back.digest(), sim.digest());
        let mut unmarked = back.clone();
        unmarked.ferengi.homebound.clear();
        assert_ne!(unmarked.digest(), sim.digest(), "the mark is hashed");

        let warned = |sim: &mut Sim| sim.step(&[]).events.iter().any(|e| matches!(e, SimEvent::SalvageTowStarted { id } if *id == wreck));
        assert!(warned(&mut sim) && warned(&mut back), "the owner is warned again, after a load too");
        let new = *sim.ferengi.homes.get(scav).unwrap();
        assert!(off_map(new));
        assert_eq!(back.ferengi.homes.get(scav), Some(&new));
        until(&mut sim, "the derelict is taken", |sim| !sim.units.contains(wreck));
        let at = sim.units.get(scav).unwrap().pos;
        assert!(crate::combat::weapons::flat(at, new).1 <= Fixed::from_int(HOME_REACH));
        // The next tow starts afresh: its first way home keeps that home.
        let second = sim.spawn_def(db.key("wreck").unwrap(), PlayerId(1), Vec3::ZERO, (Fixed::ZERO, Fixed::ONE)).unwrap();
        derelict(&mut sim, second);
        until(&mut sim, "the second derelict is taken", |sim| !sim.units.contains(second));
        assert_eq!(sim.ferengi.homes.get(scav), Some(&new));
    }

    #[test]
    fn a_derelict_within_reach_of_home_is_taken_without_a_warning() {
        let (mut sim, db, scav, wreck, _) = placed(100);
        sim.retire(scav);
        // The derelict is in the tractor's range from here.
        let home = Vec3 { x: Fixed::from_int(150), ..Vec3::ZERO };
        let scav = sim.spawn_def(db.key(SCAVENGER_ODF).unwrap(), NEUTRAL, home, (Fixed::ZERO, Fixed::ONE)).unwrap();
        let mut warned = false;
        for _ in 0..(20 * TICK_HZ) {
            warned |= sim.step(&[]).events.iter().any(|e| matches!(e, SimEvent::SalvageTowStarted { .. }));
        }
        assert!(!sim.units.contains(wreck));
        assert_eq!(sim.units.get(scav).unwrap().pos, home);
        assert!(!warned);
    }

    #[test]
    fn a_snapshot_with_bad_homebound_rows_is_refused() {
        use crate::snapshot::chain;
        let (sim, db, scav, wreck, _) = placed(100);
        let load = |rows: Vec<EntityId>| Sim::from_snapshot(&chain::with(&sim.snapshot(), chain::HOMEBOUND, postcard::to_allocvec(&rows).unwrap()), Some(db.clone()));
        assert!(load(vec![scav]).is_ok());
        assert!(load(vec![wreck]).is_err(), "no scavenger");
        assert!(load(vec![scav, scav]).is_err(), "a repeated row");
    }

    #[test]
    fn the_closer_scavenger_keeps_the_derelict() {
        let (mut sim, db, far, wreck, _) = placed(100);
        let near_at = Vec3 { x: Fixed::from_int(-100), ..Vec3::ZERO };
        let near = sim.spawn_def(db.key(SCAVENGER_ODF).unwrap(), NEUTRAL, near_at, (Fixed::ZERO, Fixed::ONE)).unwrap();
        while sim.ferengi.pursuits.get(near).is_none() {
            assert!(sim.clock <= SALVAGE_SEARCH_TICKS + 1, "no search");
            sim.step(&[]);
        }
        assert_eq!((sim.ferengi.pursuits.get(near), sim.ferengi.pursuits.get(far)), (Some(&wreck), Some(&wreck)));
        sim.step(&[]);
        assert_eq!((sim.ferengi.pursuits.get(near), sim.ferengi.pursuits.get(far)), (Some(&wreck), None));
    }

    #[test]
    fn trade_and_salvage_switches_gate_dispatch_independently_after_loading() {
        let (mut sim, db, wreck) = scenario();
        let command = |seq, edit| Command {
            player: PlayerId::SCRIPT,
            seq,
            kind: CommandKind::Edit(edit),
        };
        sim.step(&[
            command(0, Edit::MissionSwitch(MissionSwitch::FerengiTrade, false)),
            command(1, Edit::MissionSwitch(MissionSwitch::FerengiSteal, false)),
            command(2, Edit::UnitCrew(wreck, Fixed::ZERO)),
        ]);
        for _ in 0..SPAWN_INTERVAL {
            sim.step(&[]);
        }
        assert!(sim.ferengi.actors.is_empty());
        let mut restored = Sim::from_snapshot(&sim.snapshot(), Some(db)).unwrap();
        assert_eq!(restored.digest(), sim.digest());
        assert!(!restored.ferengi.policy.can_trade && !restored.ferengi.policy.can_steal);

        restored.step(&[command(3, Edit::MissionSwitch(MissionSwitch::FerengiTrade, true))]);
        for _ in 0..SPAWN_INTERVAL {
            restored.step(&[]);
        }
        assert!(!restored.ferengi.actors.is_empty());
        assert!(restored.ferengi.actors.iter().all(|(_, role)| *role == FerengiRole::Trader));
        assert_eq!(restored.is_derelict(wreck), Some(true));
        assert_eq!(restored.ferengi.policy.marauders, MARAUDERS_PER_MATCH);

        restored.step(&[command(4, Edit::MissionSwitch(MissionSwitch::FerengiSteal, true))]);
        for _ in 0..SPAWN_INTERVAL {
            restored.step(&[]);
        }
        assert!(restored.ferengi.actors.iter().any(|(_, role)| *role == FerengiRole::Scavenger));
        assert_eq!(restored.ferengi.policy.marauders, MARAUDERS_PER_MATCH - 1);
    }
}
