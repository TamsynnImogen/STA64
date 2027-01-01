//! Fleet Operations per-shipyard upgrades and fighter carrier assignment, under every FO hook build
//! (the routines are the same in the 3.x, Evolution and Roots hooks but for what is said at each; read from
//! the hooks, static).

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use sta_content::{ContentDb, Profile};
use sta_core::{EntityId, Fixed, Tick, TICK_HZ};
use crate::production::site::Bounds;

use crate::{Sim, SimEvent, combat::targeting, command::AttackMode, view::UnitFlags, world::{Entities, Entity, EntityKind, Fnv}};

/// Whether a fighter in a fight goes over to the enemy its carrier fights now; else it ends the fight it is in first
/// (read from the hooks, static).
fn changes_enemy_with_carrier(profile: Profile) -> bool {
    match profile {
        Profile::Fo4 => true,
        // The last three have no hook fighters.
        Profile::Fo3 | Profile::FleetOps4 | Profile::Sta1Classic | Profile::Sta2Classic | Profile::Native => false,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct FighterLink {
    carrier: Option<EntityId>,
    since: Tick,
}

pub(crate) type Record = (Vec<(EntityId, FighterLink)>, Vec<EntityId>);

#[derive(Debug, Default, Clone)]
pub(crate) struct State {
    fighters: BTreeMap<EntityId, FighterLink>,
    pub ally_yards: BTreeSet<EntityId>,
    pub rules: MatchState,
}

impl State {
    /// Whether `id` is a fighter that belongs to a carrier.
    pub(crate) fn has_carrier(&self, id: EntityId) -> bool {
        self.fighters.get(&id).is_some_and(|link| link.carrier.is_some())
    }

    pub(crate) fn record(&self) -> Record {
        let State { fighters, ally_yards, rules: _ /* a record of its own */ } = self;
        (fighters.iter().map(|(&id, &link)| (id, link)).collect(), ally_yards.iter().copied().collect())
    }

    pub(crate) fn restore((fighters, yards): Record, db: Option<&ContentDb>, units: &Entities, now: Tick) -> Option<Self> {
        if fighters.is_empty() && yards.is_empty() { return Some(Self::default()); }
        let db = db.filter(|db| db.profile().has_fo_hook())?;
        if !fighters.windows(2).all(|rows| rows[0].0 < rows[1].0) || !yards.windows(2).all(|rows| rows[0] < rows[1])
            || !fighters.iter().all(|&(id, link)| link.since <= now
                && units.get(id).and_then(|unit| db.unit(unit.def)).is_some_and(|def| def.fighter.is_some())
                && link.carrier.is_none_or(|carrier| carrier != id && units.contains(carrier)))
            || !yards.iter().all(|&id| units.get(id).and_then(|u| db.unit(u.def)).is_some_and(|def| def.repair.allied_upgrade.is_some()))
        {
            return None;
        }
        Some(Self { fighters: fighters.into_iter().collect(), ally_yards: yards.into_iter().collect(), rules: MatchState::default() })
    }

    pub(crate) fn hash_into(&self, hash: &mut Fnv) {
        self.rules.hash_into(hash);
        if self.fighters.is_empty() && self.ally_yards.is_empty() { return; }
        hash.str("fleet-operations-4-state");
        hash.u64(self.fighters.len() as u64);
        for (&id, link) in &self.fighters {
            hash.u64(u64::from(id.0));
            hash.u64(u64::from(link.carrier.map_or(0, |id| id.0)));
            hash.u64(link.since);
        }
        hash.u64(self.ally_yards.len() as u64);
        for id in &self.ally_yards { hash.u64(u64::from(id.0)); }
    }

    pub(crate) fn remove(&mut self, id: EntityId) {
        self.ally_yards.remove(&id);
        self.fighters.remove(&id);
    }

    /// The carrier of the fighter `id`.
    pub(crate) fn carrier_of(&self, id: EntityId) -> Option<EntityId> {
        self.fighters.get(&id).and_then(|link| link.carrier)
    }

    /// The fighters that have a carrier, ascending: `(fighter, carrier)`.
    pub(crate) fn carriers(&self) -> Vec<(EntityId, EntityId)> {
        self.fighters.iter().filter_map(|(&id, link)| Some((id, link.carrier?))).collect()
    }

    pub(crate) fn replace_carrier(&mut self, old: EntityId, new: EntityId) {
        for link in self.fighters.values_mut().filter(|link| link.carrier == Some(old)) { link.carrier = Some(new); }
    }
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub(crate) struct MatchState {
    pub cease_fire_until: Tick,
    pub retained_footprints: Vec<Bounds>,
    pub refit_log: BTreeMap<EntityId, crate::view::RefitRecord>,
}

impl MatchState {
    pub(crate) fn valid(&self, db: Option<&ContentDb>) -> bool {
        (self.cease_fire_until == 0 && self.retained_footprints.is_empty() && self.refit_log.is_empty()
            || db.is_some_and(|db| db.profile().has_fo_hook()))
            && self.retained_footprints.iter().all(|r| r.min.0 < r.max.0 && r.min.1 < r.max.1)
            && self.refit_log.iter().all(|(&id, row)| id == row.vessel && row.source < id
                && row.log_id <= id && row.log_id != EntityId::NONE
                && db.is_some_and(|db| db.unit(row.definition).is_some() && db.unit(row.entry).is_some()))
    }

    fn hash_into(&self, hash: &mut Fnv) {
        if self.cease_fire_until == 0 && self.retained_footprints.is_empty() && self.refit_log.is_empty() { return; }
        hash.str("fleet-operations-4-match");
        hash.u64(self.cease_fire_until);
        hash.u64(self.retained_footprints.len() as u64);
        for r in &self.retained_footprints {
            for coord in [r.min.0, r.min.1, r.max.0, r.max.1] { hash.fixed(coord); }
        }
        hash.u64(self.refit_log.len() as u64);
        for row in self.refit_log.values() {
            for id in [row.source, row.vessel, row.log_id] { hash.u64(u64::from(id.0)); }
            hash.u64(u64::from(row.owner.0));
            hash.u64(u64::from(row.definition.0));
            hash.u64(row.clock);
            hash.u64(u64::from(row.entry.0));
            hash.u64(row.origin as u64);
        }
    }
}

impl Sim {
    pub(crate) fn fleet_cease_fire(&self) -> bool {
        self.clock < self.fleet_ops4.rules.cease_fire_until
    }

    pub(crate) fn fleet_built(&mut self, db: &ContentDb, from: usize) {
        if !db.profile().has_fo_hook() { return; }
        for event in &self.events[from..] {
            let SimEvent::Built { builder, id } = *event else { continue };
            let Some(def) = self.units.get(id).and_then(|u| db.unit(u.def)) else { continue };
            if self.units.get(builder).and_then(|u| db.unit(u.def)).and_then(|yard| yard.repair.allied_upgrade.as_deref()) == Some(def.odf.as_str()) {
                self.fleet_ops4.ally_yards.insert(builder);
            }
        }
    }

    /// The carrier `u` flies for by the hook's fighter routine: a craft of the fighter class that names the fighter
    /// controller. Any other craft with a carrier runs the routine of its own controller (`crate::controller`).
    pub(crate) fn fighter_carrier(&self, db: &ContentDb, u: &Entity) -> Option<EntityId> {
        db.unit(u.def)
            .filter(|def| def.fighter.is_some() && def.controller == Some(sta_content::Controller::Fighter))
            .and_then(|_| self.fleet_ops4.carrier_of(u.id))
    }

    /// The carrier the fighter `id` flies round now: it neither attacks, goes through a gate nor is at a
    /// yard for repair. From saved state.
    pub(crate) fn circled_carrier(&self, id: EntityId) -> Option<EntityId> {
        if self.fleet_ops4.fighters.is_empty() || self.weapons.attack_of(id).is_some() || self.scripted.job(id).is_some()
            || self.wormhole_transit.escorts_through_a_gate(id) || self.repairs.yard_of(id).is_some() || self.repairs.guided(id)
        {
            return None;
        }
        self.fighter_carrier(self.content.as_deref()?, self.units.get(id)?)
    }

    /// The hook fighters that circle their carrier and fire nothing on their own this tick.
    ///
    /// Under every hook such a fighter flies a cloverleaf around its carrier and picks no target of its own (read
    /// from the hooks, static). Roots' engine adds a regular shot each update at the craft's own fire choice for the
    /// hook's fighter class, while the craft it circles is neither at green alert nor scouting (read from the
    /// executable, static; that the circled craft is the carrier follows from the hook's idle routine). The fighter's
    /// own alert still gates its fire choice, as everywhere.
    pub(crate) fn fighters_holding_idle_fire(&self, db: &ContentDb) -> Vec<EntityId> {
        let fires_with_carrier = match db.profile() {
            Profile::Fo4 => true,
            Profile::Fo3 | Profile::FleetOps4 => false,
            Profile::Sta1Classic | Profile::Sta2Classic | Profile::Native => return Vec::new(),
        };
        self.fleet_ops4.fighters.keys().copied().filter(|&id| {
            let Some(carrier) = self.circled_carrier(id) else { return false };
            let scouting = matches!(self.scripted.job(carrier), Some(crate::orders::Job::Scout { .. } | crate::orders::Job::A1Scout(_)));
            !fires_with_carrier || self.assist_gate(carrier) || scouting
        }).collect()
    }

    /// The enemy the carrier `carrier` of the fighter `u` fights: whom it attacks or aims at, else who hit it within
    /// the last second (these stand in for the engine's record of a craft's fight). `seen`: what its team sees.
    fn carrier_threat(&self, db: &ContentDb, u: &Entity, carrier: EntityId, seen: Option<&[EntityId]>) -> Option<EntityId> {
        let dip = crate::relations::Diplomacy::new(&self.players, &self.relations).with_unlike(&self.enemy_of_all);
        let derelicts = targeting::Derelicts::of(&self.subsystems, &self.attrs, &self.ai_seats, &self.idle_seats);
        [self.weapons.current_target(carrier), self.alerts.aim_of(carrier), self.engagement.hit_of(carrier).map(|hit| hit.1)]
            .into_iter().flatten().filter_map(|id| self.units.get(id))
            .find(|t| targeting::candidate(db, u, t, dip, &self.perception, seen, None, derelicts)
                && !self.marked_for(u, t) && !self.nebula_hides(db, u, t) && !self.watchdog.given_up(u.id, t.id))
            .map(|t| t.id)
    }

    /// One tick of the hook fighter `id` with its carrier (every hook; read from the hooks, static): it attacks the
    /// enemy its carrier fights once that enemy is within `operationRange` of the carrier, and breaks off, whatever it
    /// was doing and whoever ordered it, when the carrier fights nobody (not when the enemy gets out of that range).
    /// Otherwise it circles the carrier ([`Sim::fighter_plans`]).
    fn fly_for_carrier(&mut self, db: &ContentDb, id: EntityId, carrier: EntityId, range: Fixed, seen: Option<&[EntityId]>) {
        let (Some(u), Some(c)) = (self.units.get(id), self.units.get(carrier)) else { return };
        let attacks = self.weapons.attack_of(id);
        let busy = attacks.is_some() || self.scripted.job(id).is_some() || self.scripted.a1_special_pending(id)
            || self.movement.course(id).is_some_and(|c| !c.waypoints.is_empty())
            || self.repairs.yard_of(id).is_some();
        let Some(threat) = self.carrier_threat(db, u, carrier, seen) else {
            // A craft on the dock motion is the yard's until that lets it go.
            if busy && !self.repairs.guided(id) {
                self.repairs.end(id);
                self.stop_order(id);
            }
            return;
        };
        let near = self.units.get(threat).is_some_and(|t| crate::combat::weapons::flat(c.pos, t.pos).1 <= range);
        let takes_up = match attacks {
            None => true,
            Some(now) => now != threat && changes_enemy_with_carrier(db.profile()),
        };
        if near && takes_up && !self.repairs.guided(id) {
            self.repairs.end(id);
            self.stop_order(id);
            self.attack_own_pick(id, crate::watchdog::OwnPick { enemy: threat, named: false });
        }
    }

    /// The fighter `id` has no carrier from now on. Its circles end here, once, with the attack pattern it had for
    /// them; an attack or any order it has goes on, and what the player gives it from now on is left alone.
    fn leave_carrier(&mut self, id: EntityId) {
        let circled = self.circled_carrier(id).is_some() && self.movement.course(id).is_none_or(|c| c.waypoints.is_empty());
        if let Some(link) = self.fleet_ops4.fighters.get_mut(&id) {
            *link = FighterLink { carrier: None, since: self.clock };
        }
        self.attack_modes.remove(id);
        if circled {
            self.stop_order(id);
        }
    }

    /// `carrier` leaves the match: its fighters are without one ([`Sim::leave_carrier`]).
    pub(crate) fn forget_carrier(&mut self, carrier: EntityId) {
        for (id, of) in self.fleet_ops4.carriers() {
            if of == carrier {
                self.leave_carrier(id);
            }
        }
    }

    pub(crate) fn step_fighters(&mut self) {
        let Some(db) = self.content.clone().filter(|db| db.profile().has_fo_hook()) else { return };
        let fighters: Vec<_> = self.units.iter().filter(|u| db.unit(u.def).is_some_and(|d| d.fighter.is_some())).map(|u| u.id).collect();
        if fighters.is_empty() { return; }
        let dip = crate::relations::Diplomacy::new(&self.players, &self.relations);
        let visibility = crate::sensors::compute_memo(&mut self.nav.sight, &self.units, Some(&db), dip, &self.specials, &self.subsystems, self.clock, self.bounds).shared;
        for (id, carrier) in self.fleet_ops4.carriers() {
            let owner = self.units.get(id).map(|u| u.owner);
            if self.units.get(carrier).is_none_or(|u| Some(u.owner) != owner || u.hull[0] <= Fixed::ZERO) {
                self.leave_carrier(id);
            }
        }
        for id in fighters {
            let Some(unit) = self.units.get(id).filter(|u| u.hull[0] > Fixed::ZERO && !u.is_unfinished() && !u.flags.contains(UnitFlags::DYING)) else { continue };
            let Some(fighter) = db.unit(unit.def).and_then(|def| def.fighter.as_ref()) else { continue };
            let link = self.fleet_ops4.fighters.entry(id).or_insert(FighterLink { carrier: None, since: self.clock });
            if link.carrier.is_none() {
                let sensor = crate::sensors::range(unit, Some(&db));
                link.carrier = self.units.iter().filter_map(|other| {
                    if other.id == id || other.owner != unit.owner || !matches!(other.kind, EntityKind::Craft | EntityKind::Station)
                        || other.hull[0] <= Fixed::ZERO || other.is_unfinished() || other.flags.contains(UnitFlags::DYING) { return None; }
                    let distance = crate::combat::weapons::flat(unit.pos, other.pos).1;
                    if distance > sensor { return None; }
                    let name = db.name(other.def)?;
                    let weight = fighter.carriers.iter().find(|(odf, _)| odf.trim_end_matches(".odf") == name)
                        .map_or(fighter.carriers.base, |(_, weight)| weight);
                    (weight > Fixed::ZERO).then_some((weight, std::cmp::Reverse(distance), std::cmp::Reverse(other.id)))
                }).max().map(|(_, _, id)| id.0);
            }
            let (owner, range, link) = (unit.owner, fighter.operation_range, *link);
            if let Some(carrier) = link.carrier.and_then(|id| self.units.get(id)) {
                let (carrier, pos) = (carrier.id, carrier.pos);
                let distance = crate::combat::weapons::flat(unit.pos, pos).1;
                let recycles = self.recycles.job_of(id).is_some();
                let hook_routine = self.fighter_carrier(&db, unit).is_some();
                self.attack_modes.insert(id, AttackMode::Cloverleaf);
                if self.wormhole_transit.escorts_through_a_gate(id) {
                    continue;
                }
                if recycles {
                    self.recycles.remove_entity(id);
                    self.stop_order(id);
                }
                if hook_routine {
                    let seen = visibility.iter().find(|(p, _)| *p == owner).map(|(_, ids)| ids.as_slice());
                    self.fly_for_carrier(&db, id, carrier, range, seen);
                } else if recycles || distance > range && range > Fixed::ZERO {
                    self.stop_order(id);
                    self.set_target(id, Some(pos));
                }
            } else if self.clock.saturating_sub(link.since) >= 20 * Tick::from(TICK_HZ) && self.recycles.job_of(id).is_none() {
                self.apply_decommission(owner, &[id], None);
            }
        }
        // A fighter that circles is no place to fly in formation with: the others go on without it.
        let circling: Vec<EntityId> = self.fleet_ops4.fighters.keys().copied()
            .filter(|&id| self.groups.of_entity(id).is_some() && self.circled_carrier(id).is_some()).collect();
        if !circling.is_empty() {
            self.leave_groups(&circling);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{WorldSource, setup::{Control, GameOptions, GameSetup, PlayerSetup}};
    use sta_content::{Lookup, MapDef, UnitDef, def::FighterDef};
    use sta_core::{PlayerId, TeamId, Vec3};
    use std::sync::Arc;

    #[test]
    fn native_fighter_policies_end_the_match_and_persist_station_footprints() {
        use crate::command::{Command, CommandKind, Edit};
        let mut fighter = UnitDef::new("fixture_fighter", "fighter");
        fighter.hull = Fixed::from_int(10);
        fighter.fleet_policy.ignore_interface = true;
        fighter.fleet_policy.excluded_from_victory = true;
        fighter.fleet_policy.neutral_appearance = true;
        let mut base = UnitDef::new("base", "shipyard");
        base.hull = Fixed::from_int(100);
        base.fleet_policy.keep_footprint = true;
        let db = Arc::new(ContentDb::builder().profile(Profile::FleetOps4).features(Profile::FleetOps4.features())
            .unit(fighter).unit(base).build().unwrap());
        let seats = [0, 1].map(|id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fixture".into(), control: Control::Human });
        let mut sim = Sim::from_setup(&GameSetup { seed: 3, content: db.clone(), map: Arc::new(MapDef::empty()),
            players: seats.to_vec(), options: GameOptions::default() });
        let spawn = |sim: &mut Sim, name, x, owner| sim.spawn_def(db.key(name).unwrap(), owner,
            Vec3 { x: Fixed::from_int(x), ..Vec3::ZERO }, (Fixed::ZERO, Fixed::ONE)).unwrap();
        let fighter = spawn(&mut sim, "fixture_fighter", 10, PlayerId(1));
        let base = spawn(&mut sim, "base", 10, PlayerId(1));
        spawn(&mut sim, "base", 300, PlayerId(0));
        assert_eq!(sim.perceived_owner(fighter), Some(crate::world::NEUTRAL));
        assert!(!sim.view().unit(fighter).unwrap().flags.contains(UnitFlags::SELECTABLE));
        assert_eq!(sim.winners(), None);
        sim.step(&[
            Command { player: PlayerId::BENCH, seq: 1, kind: CommandKind::Edit(Edit::Hull(base, Fixed::ZERO)) },
            Command { player: PlayerId::BENCH, seq: 2, kind: CommandKind::Edit(Edit::FleetCeaseFire(100)) },
        ]);
        assert_eq!(sim.winners(), Some(vec![PlayerId(0)]));
        assert!(sim.view().unit(fighter).is_some());
        assert_eq!(sim.view().retained_footprints.len(), 1);
        assert_eq!(sim.view().cease_fire_until, 100);
        let restored = Sim::from_snapshot(&sim.snapshot(), Some(db)).unwrap();
        assert_eq!(restored.digest(), sim.digest());
        assert_eq!(restored.view().retained_footprints, sim.view().retained_footprints);
    }

    #[test]
    fn every_fleet_operations_hook_keeps_footprints_and_neutral_looks_through_a_snapshot() {
        use crate::command::{Command, CommandKind, Edit};
        for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            let mut scout = UnitDef::new("fixture_scout", "craft");
            scout.hull = Fixed::from_int(10);
            scout.fleet_policy.neutral_appearance = true;
            let mut base = UnitDef::new("base", "shipyard");
            base.hull = Fixed::from_int(100);
            base.fleet_policy.keep_footprint = true;
            let db = Arc::new(ContentDb::builder().profile(profile).features(profile.features())
                .unit(scout).unit(base).build().unwrap());
            let seats = [0, 1].map(|id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fixture".into(), control: Control::Human });
            let mut sim = Sim::from_setup(&GameSetup { seed: 3, content: db.clone(), map: Arc::new(MapDef::empty()),
                players: seats.to_vec(), options: GameOptions::default() });
            let spawn = |sim: &mut Sim, name, x, owner| sim.spawn_def(db.key(name).unwrap(), owner,
                Vec3 { x: Fixed::from_int(x), ..Vec3::ZERO }, (Fixed::ZERO, Fixed::ONE)).unwrap();
            let scout = spawn(&mut sim, "fixture_scout", 10, PlayerId(1));
            let base = spawn(&mut sim, "base", 10, PlayerId(1));
            spawn(&mut sim, "base", 300, PlayerId(1));
            assert_eq!(sim.perceived_owner(scout), Some(crate::world::NEUTRAL), "{profile:?}");
            sim.step(&[
                Command { player: PlayerId::BENCH, seq: 1, kind: CommandKind::Edit(Edit::Hull(base, Fixed::ZERO)) },
                Command { player: PlayerId::BENCH, seq: 2, kind: CommandKind::Edit(Edit::FleetCeaseFire(100)) },
            ]);
            assert_eq!(sim.view().retained_footprints.len(), 1, "{profile:?}");
            assert_eq!(sim.view().cease_fire_until, 100, "{profile:?}: every hook patches the cease-fire checks");
            let restored = Sim::from_snapshot(&sim.snapshot(), Some(Arc::clone(&db))).expect("restores");
            assert_eq!(restored.view().retained_footprints, sim.view().retained_footprints, "{profile:?}");
            assert_eq!(restored.digest(), sim.digest(), "{profile:?}");
        }
    }

    #[test]
    fn stock_armada_ii_has_no_fleet_operations_cease_fire() {
        use crate::command::{Command, CommandKind, Edit};
        let profile = Profile::Sta2Classic;
        let db = Arc::new(ContentDb::builder().profile(profile).features(profile.features()).build().unwrap());
        let seats = [0, 1].map(|id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fixture".into(), control: Control::Human });
        let mut sim = Sim::from_setup(&GameSetup { seed: 3, content: db, map: Arc::new(MapDef::empty()),
            players: seats.to_vec(), options: GameOptions::default() });
        sim.step(&[Command { player: PlayerId::BENCH, seq: 1, kind: CommandKind::Edit(Edit::FleetCeaseFire(100)) }]);
        assert_eq!(sim.view().cease_fire_until, 0);
    }

    /// An idle hook fighter fires on its own in Roots only, and there only while its carrier is neither at green
    /// alert nor scouting. A fighter-class craft that names another controller keeps the craft's idle fire.
    #[test]
    fn an_idle_fighter_fires_on_its_own_only_in_roots_and_while_its_carrier_is_not_green() {
        use crate::command::{AlertState, Command, CommandKind, Order};
        use sta_content::{Controller, DefRef, Hardpoint, WeaponDef, WeaponKind};
        for (profile, controller, at_red, at_green) in [
            (Profile::Fo4, Some(Controller::Fighter), true, false),
            (Profile::Fo4, None, true, true),
            (Profile::FleetOps4, Some(Controller::Fighter), false, false),
            (Profile::Fo3, Some(Controller::Fighter), false, false),
            (Profile::Fo3, None, true, true),
        ] {
            let fires = |green: bool| {
                let mut gun = WeaponDef::new("fixture_gun", "phaser", WeaponKind::Beam);
                gun.range = Fixed::from_int(600);
                gun.damage = Fixed::ONE;
                gun.refire = 1;
                let mut fighter = UnitDef::new("fixture_fighter", "fighter");
                fighter.hull = Fixed::from_int(100);
                fighter.sensor = Fixed::from_int(800);
                fighter.controller = controller;
                fighter.hardpoints.push(Hardpoint { weapon: DefRef::new("fixture_gun"), node: "hp01".into(), arc: None });
                fighter.fighter = Some(FighterDef { carriers: Lookup { base: Fixed::ZERO, rows: [("mothership".into(), Fixed::ONE)].into() },
                    operation_range: Fixed::ZERO });
                let mut carrier = UnitDef::new("mothership", "craft");
                carrier.hull = Fixed::from_int(100);
                let mut dummy = UnitDef::new("dummy", "craft");
                dummy.hull = Fixed::from_int(1000);
                let db = Arc::new(ContentDb::builder().profile(profile).features(profile.features())
                    .weapon(gun).unit(fighter).unit(carrier).unit(dummy).build().unwrap());
                let seats = [1, 2].map(|id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fixture".into(), control: Control::Idle });
                let mut sim = Sim::from_setup(&GameSetup { seed: 5, content: Arc::clone(&db), map: Arc::new(MapDef::empty()),
                    players: seats.to_vec(), options: GameOptions::default() });
                // Both craft face the enemy ahead of them.
                let spawn = |sim: &mut Sim, name, (x, z), owner| sim.spawn_def(db.key(name).unwrap(), owner,
                    Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::from_int(z) }, (Fixed::ZERO, Fixed::ONE)).unwrap();
                let carrier = spawn(&mut sim, "mothership", (-40, 0), PlayerId(1));
                let fighter = spawn(&mut sim, "fixture_fighter", (0, 0), PlayerId(1));
                spawn(&mut sim, "dummy", (0, 240), PlayerId(2));
                let alert = |units, level| Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(Order::Alert { units, level }) };
                let carrier_level = if green { AlertState::Green } else { AlertState::Red };
                sim.step(&[alert(vec![fighter], AlertState::Red), alert(vec![carrier], carrier_level)]);
                (0..18 * TICK_HZ).any(|_| sim.step(&[]).events.iter().any(|e| matches!(e, SimEvent::Fired { shooter, .. } if *shooter == fighter)))
            };
            assert_eq!(fires(false), at_red, "{profile:?} {controller:?}: carrier at red");
            assert_eq!(fires(true), at_green, "{profile:?} {controller:?}: carrier at green");
        }
    }

    #[test]
    fn fighters_keep_their_carrier_and_shipyard_upgrades_belong_to_one_yard() {
        for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4, Profile::Sta2Classic] {
            fighters_and_yard_upgrades(profile);
        }
    }

    /// Every FO hook build runs the same fighter process and allied-repair upgrade rule (read from the
    /// hooks, static); stock Armada II has neither.
    fn fighters_and_yard_upgrades(profile: Profile) {
        let mut carrier = UnitDef::new("carrier", "shipyard");
        carrier.hull = Fixed::from_int(100);
        carrier.repair.allied_upgrade = Some("upgrade".into());
        carrier.repair.repair_facility = Some(true);
        let mut fighter = UnitDef::new("fixture_fighter", "fighter");
        fighter.hull = Fixed::from_int(10);
        fighter.sensor = Fixed::from_int(100);
        fighter.fighter = Some(FighterDef { carriers: Lookup { base: Fixed::ZERO, rows: [("carrier".into(), Fixed::ONE)].into() },
            operation_range: Fixed::from_int(25) });
        fighter.clears_fog = false;
        let upgrade = UnitDef::new("upgrade", "pod");
        let db = Arc::new(ContentDb::builder().profile(profile).features(profile.features())
            .unit(fighter).unit(carrier).unit(upgrade).build().unwrap());
        let seats = [0, 1].map(|id| PlayerSetup { id: PlayerId(id), team: TeamId(0), race: "fixture".into(), control: Control::Human });
        let mut sim = Sim::from_setup(&GameSetup { seed: 7, content: Arc::clone(&db), map: Arc::new(MapDef::empty()),
            players: seats.to_vec(), options: GameOptions::default() });
        let spawn = |sim: &mut Sim, name, x, owner| sim.spawn_def(db.key(name).unwrap(), owner,
            Vec3 { x: Fixed::from_int(x), ..Vec3::ZERO }, (Fixed::ZERO, Fixed::ONE)).unwrap();
        let team = PlayerId(0);
        let first = spawn(&mut sim, "carrier", 10, team);
        let fighter = spawn(&mut sim, "fixture_fighter", 50, team);
        sim.step_fighters();
        if !profile.has_fo_hook() {
            let project = spawn(&mut sim, "upgrade", 10, team);
            let from = sim.events.len();
            sim.events.push(SimEvent::Built { builder: first, id: project });
            sim.fleet_built(&db, from);
            assert!(sim.fleet_ops4.fighters.is_empty() && sim.fleet_ops4.ally_yards.is_empty(), "{profile:?}");
            return;
        }
        let second = spawn(&mut sim, "carrier", 45, team);
        sim.step_fighters();
        assert_eq!(sim.fleet_ops4.fighters[&fighter].carrier, Some(first), "{profile:?}");
        assert_eq!(sim.unit(fighter).unwrap().target, sim.unit(first).map(|u| u.pos), "{profile:?}");
        let project = spawn(&mut sim, "upgrade", 10, team);
        let from = sim.events.len();
        sim.events.push(SimEvent::Built { builder: first, id: project });
        sim.fleet_built(&db, from);
        let ally = PlayerId(1);
        assert!(crate::context::repair_yard_for(&db, &sim.view(), ally, first), "{profile:?}");
        assert!(!crate::context::repair_yard_for(&db, &sim.view(), ally, second), "{profile:?}");
        let upgrade = db.key("upgrade").unwrap();
        assert!(!crate::tech::build_allowed(&db, &sim, first, upgrade), "{profile:?}: the upgrade is built once");
        assert!(crate::tech::build_allowed(&db, &sim, second, upgrade), "{profile:?}");
        let resumed = Sim::from_snapshot(&sim.snapshot(), Some(Arc::clone(&db))).unwrap();
        assert_eq!(sim.digest(), resumed.digest(), "{profile:?}");
        sim.despawn_removed(first);
        sim.step_fighters();
        assert_eq!(sim.fleet_ops4.fighters[&fighter].carrier, Some(second), "{profile:?}");
    }
}

#[cfg(test)]
#[path = "fleet_ops4_fighter_tests.rs"]
mod fighter_tests;
