//! Neutral encounters in legacy games. Stock ODFs select the roles, traders share
//! the regular berth queues, and scavengers use their authored tractor weapon.

use sta_content::{ContentDb, def::FerengiRole};
use sta_core::{ContentKey, EntityId, Fixed, TICK_HZ, Tick, Vec3};
use serde::{Deserialize, Serialize};

use crate::Sim;
use crate::command::Target;
use crate::economy::trade::TradeRules;
use crate::view::UnitFlags;
use crate::world::{Entities, Entity, EntityKind, Fnv, NEUTRAL, Table};

// The original's ambient spawner looks these entries up in the mount (static).
const TRADER_ODF: &str = "zfercarg";
const SCAVENGER_ODF: &str = "zferscav";
const SPAWN_INTERVAL: Tick = 15 * TICK_HZ as Tick;
const MARAUDERS_PER_MATCH: u8 = 100;

type VisitRows = Vec<(EntityId, Tick)>;
pub(crate) type FerengiRec = (bool, VisitRows);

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
        }
    }

    pub(crate) fn remove(&mut self, id: EntityId) {
        self.actors.remove(id);
        self.visits.remove(id);
    }

    pub(crate) fn record(&self) -> FerengiRec {
        (
            self.spawn,
            self.visits.iter().map(|(id, tick)| (id, *tick)).collect(),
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
pub(crate) fn exit_point(at: Vec3, (low, high): (Vec3, Vec3)) -> Vec3 {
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

fn spawn_pose((low, high): (Vec3, Vec3), side: u32) -> (Vec3, (Fixed, Fixed)) {
    let mid = Vec3 {
        x: low.x + (high.x - low.x) / Fixed::from_int(2),
        y: Fixed::ZERO,
        z: low.z + (high.z - low.z) / Fixed::from_int(2),
    };
    match side % 4 {
        0 => (Vec3 { x: low.x, ..mid }, (Fixed::ONE, Fixed::ZERO)),
        1 => (Vec3 { x: high.x, ..mid }, (-Fixed::ONE, Fixed::ZERO)),
        2 => (Vec3 { z: low.z, ..mid }, (Fixed::ZERO, Fixed::ONE)),
        _ => (Vec3 { z: high.z, ..mid }, (Fixed::ZERO, -Fixed::ONE)),
    }
}

impl Sim {
    pub(crate) fn step_ferengi(&mut self) {
        if !self.ferengi.spawn && self.ferengi.actors.is_empty() {
            return;
        }
        let (Some(db), Some(bounds)) = (self.content.clone(), self.bounds) else {
            return;
        };
        if self.clock.is_multiple_of(SPAWN_INTERVAL) {
            if self.ferengi.spawn && self.ferengi.policy.can_steal && self.ferengi.policy.marauders > 0 {
                let count = self
                    .ferengi
                    .actors
                    .iter()
                    .filter(|(_, role)| **role == FerengiRole::Scavenger)
                    .count();
                if count < self.players.len().min(21)
                    && let Some(key) = template(&db, SCAVENGER_ODF, FerengiRole::Scavenger)
                {
                    let (pos, heading) = spawn_pose(bounds, self.units.next_id().0);
                    if self.spawn_unqueued_def(key, NEUTRAL, pos, heading).is_some() {
                        self.ferengi.policy.marauders -= 1;
                    }
                }
            }
            if self.ferengi.policy.can_trade {
                self.dispatch_ferengi_traders(&db, bounds);
            }
        }

        // Active tows are checked each tick. Searching the unit list for a
        // new wreck is only needed twice a second.
        let search = self.clock.is_multiple_of(TICK_HZ as Tick / 2);
        let mut claimed = std::collections::BTreeSet::new();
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
                        self.retire(target);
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

    fn dispatch_ferengi_traders(&mut self, db: &ContentDb, bounds: (Vec3, Vec3)) {
        let rules = TradeRules(db, &self.attrs);
        let stations: Vec<_> = self
            .units
            .iter()
            .filter(|station| rules.station(station).is_some())
            .map(|station| station.id)
            .collect();
        let mut idle: Vec<_> = self
            .ferengi
            .actors
            .iter()
            .filter_map(|(id, role)| {
                (*role == FerengiRole::Trader
                    && self
                        .units
                        .get(id)
                        .is_some_and(|u| has_role(db, u, *role) && u.hull[0] > Fixed::ZERO)
                    && !self.economy.trading(id))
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
                if !self.ferengi.spawn {
                    return None;
                }
                let key = template(db, TRADER_ODF, FerengiRole::Trader)?;
                let (at, heading) = spawn_pose(bounds, self.units.next_id().0);
                self.spawn_unqueued_def(key, NEUTRAL, at, heading)
            });
            let Some(trader) = trader else { continue };
            if self
                .economy
                .dispatch_ferengi(db, &self.units, trader, station)
            {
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

    fn scenario_for(profile: Profile) -> (Sim, Arc<ContentDb>, EntityId) {
        let mut tractor = WeaponDef::new("fixture_tractor", "tractor_bm", WeaponKind::Beam);
        tractor.range = Fixed::from_int(200);
        tractor.a2_special = Some(A2SpecialDef {
            effect: A2Effect::TractorBeam(Fixed::from_int(25)),
            target: A2Target::Entity,
            flight: 30 * TICK_HZ as Tick,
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

        let db = Arc::new(
            ContentDb::builder()
                .profile(profile)
                .features(profile.features())
                .weapon(tractor)
                .unit(trader)
                .unit(scavenger)
                .unit(port)
                .unit(wreck)
                .build()
                .unwrap(),
        );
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
            players: vec![PlayerSetup {
                id: owner,
                team: TeamId(1),
                race: String::new(),
                control: Control::Idle,
            }],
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
        for _ in 0..(12 * TICK_HZ) {
            sim.step(&[]);
            if sim.units.get(wreck).is_some_and(|unit| unit.pos != start) {
                break;
            }
        }
        assert_ne!(sim.units.get(wreck).expect("wreck in tow").pos, start);
        let mut restored = Sim::from_snapshot(&sim.snapshot(), Some(db)).unwrap();

        for _ in 0..(14 * TICK_HZ) {
            sim.step(&[]);
            restored.step(&[]);
        }
        assert_eq!(sim.digest(), restored.digest());
        assert!(
            !sim.units.contains(wreck),
            "the tractor towed the derelict to the edge"
        );
        assert!(
            sim.economy
                .stock_of(PlayerId(1))
                .get(1)
                .is_some_and(|&amount| amount > Fixed::ZERO)
        );
        assert!(sim.economy.stock_of(NEUTRAL).is_empty());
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
        sim.step(&[]);
        let scav = sim.ferengi.actors.iter().find(|(_, role)| **role == FerengiRole::Scavenger).unwrap().0;
        let origin = sim.units.get(scav).unwrap().pos;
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
        for _ in 0..TICK_HZ {
            if let Some(target) = sim.scavenger_tractor(&db, scav).and_then(|s| s.2) {
                assert_eq!(target, wreck);
                return;
            }
            sim.step(&[]);
        }
        panic!("no tow");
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
