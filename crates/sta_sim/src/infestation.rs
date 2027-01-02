//! Delayed special-weapon hatches and the subsequent movement of the released craft.
use crate::command::{Command, CommandKind, Order, Target};
use crate::world::Entities;
use crate::{EntityId, Fnv, Sim, SimEvent, combat::damage::ImpactRule, world::EntityKind};
use serde::{Deserialize, Serialize};
use sta_content::ContentDb;
use sta_core::{ContentKey, Fixed, PlayerId, TICK_HZ, Tick, Vec3};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Infection {
    source: EntityId,
    owner: PlayerId,
    weapon: ContentKey,
    hatch: Tick,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Route {
    owner: PlayerId,
    next: Tick,
    mother: Option<EntityId>,
}

#[derive(Default, Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Infestations {
    victims: BTreeMap<EntityId, Infection>,
    larvae: BTreeMap<EntityId, Route>,
}

impl Infestations {
    pub(crate) fn remove(&mut self, id: EntityId) {
        self.victims.remove(&id);
        self.larvae.remove(&id);
    }
    pub(crate) fn is_empty(&self) -> bool {
        self.victims.is_empty() && self.larvae.is_empty()
    }
    pub(crate) fn hash_into(&self, hash: &mut Fnv) {
        if !self.is_empty() {
            hash.str("infestation");
            hash.bytes(&postcard::to_allocvec(self).expect("infestation state serializes"));
        }
    }
    pub(crate) fn valid(&self, units: &Entities, db: Option<&ContentDb>) -> bool {
        self.victims.iter().all(|(&id, row)| {
            row.owner.is_player()
                && id != row.source
                && db.is_some_and(|db| db.infestation(row.weapon).is_some())
                && units.get(id).is_some_and(|u| u.kind == EntityKind::Craft)
        }) && self.larvae.iter().all(|(&id, r)| {
            r.owner.is_player() && units.get(id).is_some_and(|u| u.kind == EntityKind::Craft)
        })
    }
}

fn distance(a: Vec3, b: Vec3) -> u128 {
    [(a.x, b.x), (a.y, b.y), (a.z, b.z)]
        .into_iter()
        .map(|(a, b)| u128::from(a.to_bits().abs_diff(b.to_bits())).pow(2))
        .fold(0, u128::saturating_add)
}

impl Sim {
    pub(crate) fn infestation_same_team(&self, a: PlayerId, b: PlayerId) -> bool {
        a == b
            || self
                .players
                .iter()
                .find(|(p, _)| *p == a)
                .is_some_and(|(_, team)| {
                    self.players
                        .iter()
                        .any(|&(p, other)| p == b && *team == other)
                })
    }

    pub(crate) fn can_infest(&self, owner: PlayerId, target: Target) -> bool {
        let Target::Entity(victim) = target else {
            return false;
        };
        !self.infestations.victims.contains_key(&victim)
            && self.units.get(victim).is_some_and(|u| {
                u.kind == EntityKind::Craft
                    && u.hull[0] > Fixed::ZERO
                    && !self.dying.contains(victim)
                    && self.diplomacy().is_enemy(owner, u.owner)
            })
    }

    pub(crate) fn with_infestation(
        &mut self,
        db: &ContentDb,
        source: EntityId,
        target: Target,
        weapon: ContentKey,
        fire: impl FnOnce(&mut Sim) -> Option<bool>,
    ) -> Option<bool> {
        let Some(rule) = db.infestation(weapon) else {
            return fire(self);
        };
        let Target::Entity(victim) = target else {
            return Some(false);
        };
        let owner = self.units.get(source)?.owner;
        if !self.can_infest(owner, target) {
            return Some(false);
        }
        let start = self.events.len();
        let accepted = fire(self);
        if accepted == Some(true)
            && self.units.contains(victim)
            && self.events[start..].iter().any(|e| {
                matches!(e,
            SimEvent::Fired { shooter, weapon: w, .. } if *shooter == source && *w == weapon)
            })
        {
            self.infestations.victims.insert(
                victim,
                Infection {
                    source,
                    owner,
                    weapon,
                    hatch: self.clock.saturating_add(rule.delay),
                },
            );
        }
        accepted
    }

    fn available_mother(&self, db: &ContentDb, owner: PlayerId, id: EntityId) -> bool {
        self.units.get(id).is_some_and(|u| {
            u.hull[0] > Fixed::ZERO
                && !self.dying.contains(id)
                && self.infestation_same_team(owner, u.owner)
                && db.unit(u.def).is_some_and(|d| d.breeder_mother)
        })
    }

    fn nearest_mother(
        &self,
        db: &ContentDb,
        owner: PlayerId,
        at: Vec3,
        exclude: EntityId,
    ) -> Option<EntityId> {
        self.units
            .iter()
            .filter(|u| u.id != exclude && self.available_mother(db, owner, u.id))
            .min_by_key(|u| (distance(at, u.pos), u.id))
            .map(|u| u.id)
    }

    pub(crate) fn step_infestations(
        &mut self,
        db: &ContentDb,
        rules: &mut Vec<(usize, ImpactRule)>,
    ) {
        if self.infestations.is_empty() {
            return;
        }
        for (victim, infection) in std::mem::take(&mut self.infestations.victims) {
            let Some(unit) = self
                .units
                .get(victim)
                .filter(|u| u.hull[0] > Fixed::ZERO && !self.dying.contains(victim))
            else {
                continue;
            };
            if self.infestation_at_repair_yard(db, victim) {
                continue;
            }
            if self.clock < infection.hatch {
                self.infestations.victims.insert(victim, infection);
                continue;
            }
            let (at, heading) = (unit.pos, unit.heading);
            let Some(rule) = db.infestation(infection.weapon) else {
                continue;
            };
            if rule.explosion.is_some() {
                self.events.push(SimEvent::InfestationExplosion {
                    weapon: infection.weapon,
                    at,
                });
            }
            if rule.damage > Fixed::ZERO {
                let by = self
                    .units
                    .get(infection.source)
                    .filter(|u| {
                        u.hull[0] > Fixed::ZERO
                            && !self.dying.contains(u.id)
                            && self.infestation_same_team(u.owner, infection.owner)
                    })
                    .map_or(EntityId::NONE, |u| u.id);
                rules.push((
                    self.events.len(),
                    ImpactRule::Infestation {
                        bypass: rule.bypass,
                    },
                ));
                self.events.push(SimEvent::Hit {
                    target: victim,
                    by,
                    weapon: ContentKey::NONE,
                    facing: 0,
                    shield: Fixed::ZERO,
                    hull: rule.damage,
                    at,
                });
            }
            let Some(kind) = rule.larva else { continue };
            let mother = self.nearest_mother(db, infection.owner, at, victim);
            let right = crate::kinematics::attitude::body_offset(
                unit,
                Vec3 {
                    x: rule.radius,
                    ..Vec3::ZERO
                },
            );
            let forward = crate::kinematics::attitude::body_offset(
                unit,
                Vec3 {
                    z: rule.radius,
                    ..Vec3::ZERO
                },
            );
            for n in 0..rule.count {
                let mut pos = at;
                if rule.count > 1 {
                    let angle = (crate::kinematics::pi() + crate::kinematics::pi())
                        * Fixed::from_int(i32::from(n))
                        / Fixed::from_int(i32::from(rule.count));
                    let (x, z) = crate::kinematics::attitude::cos_sin(angle);
                    pos.x = at.x + right.x * x + forward.x * z;
                    pos.y = at.y + right.y * x + forward.y * z;
                    pos.z = at.z + right.z * x + forward.z * z;
                }
                if let Some(id) = self.spawn_def(kind, infection.owner, pos, heading) {
                    self.infestations.larvae.insert(
                        id,
                        Route {
                            owner: infection.owner,
                            next: self.clock,
                            mother,
                        },
                    );
                }
            }
        }
        for (larva, mut route) in std::mem::take(&mut self.infestations.larvae) {
            let Some(unit) = self.units.get(larva).filter(|u| {
                u.hull[0] > Fixed::ZERO && u.owner == route.owner && !self.dying.contains(larva)
            }) else {
                continue;
            };
            if route.next <= self.clock {
                route.mother = route
                    .mother
                    .filter(|&id| self.available_mother(db, route.owner, id))
                    .or_else(|| self.nearest_mother(db, route.owner, unit.pos, larva));
                if let Some(mother) = route.mother.and_then(|id| self.units.get(id)) {
                    let at = mother.pos;
                    let arrival = Fixed::from_int(40).to_bits() as u128;
                    if distance(unit.pos, at) <= arrival * arrival {
                        continue;
                    }
                    self.apply_command(&Command {
                        player: route.owner,
                        seq: 0,
                        kind: CommandKind::Order(Order::move_to(vec![larva], at, false)),
                    });
                }
                route.next = self.clock.saturating_add(u64::from(TICK_HZ));
            }
            self.infestations.larvae.insert(larva, route);
        }
    }
}

#[cfg(test)]
mod tests;
