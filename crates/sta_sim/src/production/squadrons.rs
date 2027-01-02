//! Synchronized membership and the producer jobs associated with it. A squad's identity is its
//! original queue ID. Losing a member leaves its exact slot vacant, including after save/load.
use std::collections::BTreeSet;

use super::*;
use crate::repair::Repairs;
use crate::view::UnitFlags;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SquadView {
    pub id: u64,
    pub descriptor: ContentKey,
    pub owner: PlayerId,
    pub slots: Vec<Option<EntityId>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Visit {
    yard: EntityId,
    serviced: BTreeSet<EntityId>,
    ticket: Option<(BuildQueueId, usize)>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Squad {
    view: SquadView,
    /// The next physical output of the completed original job.
    launch: Option<(EntityId, usize)>,
    visit: Option<Visit>,
}

impl Squad {
    pub(super) fn owner(&self) -> PlayerId {
        self.view.owner
    }
}

pub(crate) type Rows = Vec<(u64, Squad)>;

fn live(units: &Entities, id: EntityId, owner: PlayerId) -> bool {
    units
        .get(id)
        .is_some_and(|u| u.owner == owner && u.hull[0] > Fixed::ZERO && !u.flags.contains(UnitFlags::DYING))
}

/// A surviving member can have advanced along its configured slot's rank chain.
fn matches_member(db: &ContentDb, name: &str, actual: ContentKey) -> bool {
    let Some(mut key) = db.key(name) else { return false };
    while key != actual {
        let Some(rank) = db.unit(key).and_then(|d| d.rank.as_ref()) else { return false };
        let Some(next) = rank.promotion.as_ref().and_then(|p| db.key(&p.odf)) else { return false };
        if !db.unit(next).and_then(|d| d.rank.as_ref()).is_some_and(|r| r.level > rank.level) {
            return false;
        }
        key = next;
    }
    true
}

impl Production {
    pub(crate) fn promote_squad_member(&mut self, old: EntityId, new: EntityId) {
        for squad in self.squads.values_mut() {
            if let Some(slot) = squad.view.slots.iter_mut().find(|slot| **slot == Some(old)) {
                *slot = Some(new);
                if let Some(visit) = &mut squad.visit && visit.serviced.remove(&old) {
                    visit.serviced.insert(new);
                }
                return;
            }
        }
    }

    pub(crate) fn squad_views(&self, units: &Entities) -> Vec<SquadView> {
        self.squads
            .values()
            .filter_map(|s| {
                let mut view = s.view.clone();
                for slot in &mut view.slots {
                    *slot = slot.filter(|&id| live(units, id, view.owner));
                }
                view.slots.iter().any(Option::is_some).then_some(view)
            })
            .collect()
    }

    pub(super) fn start_squad(
        &mut self,
        job: BuildQueueId,
        def: &sta_content::UnitDef,
        owner: PlayerId,
        yard: EntityId,
    ) {
        let count = def.squadron.as_ref().expect("validated descriptor").members().count();
        self.squads.insert(
            job.0,
            Squad {
                view: SquadView {
                    id: job.0,
                    descriptor: def.key,
                    owner,
                    slots: vec![None; count],
                },
                launch: Some((yard, 0)),
                visit: None,
            },
        );
    }

    pub(crate) fn squad_rows(&self) -> Rows {
        self.squads.iter().map(|(&id, squad)| (id, squad.clone())).collect()
    }

    pub(crate) fn restore_squads(&mut self, rows: Rows, units: &Entities, db: Option<&ContentDb>) -> bool {
        if rows.is_empty() {
            return true;
        }
        let Some(db) = db else { return false };
        if rows.len() > 4096 || rows.windows(2).any(|w| w[0].0 >= w[1].0) {
            return false;
        }
        let mut members = BTreeSet::new();
        let mut tickets = BTreeSet::new();
        for (id, squad) in &rows {
            let v = &squad.view;
            let Some(def) = db.unit(v.descriptor).and_then(|d| d.squadron.as_ref()) else {
                return false;
            };
            if *id == 0
                || *id > self.last_job_id
                || v.id != *id
                || def.members().count() != v.slots.len()
                || !v.owner.is_player()
                || v.slots.iter().zip(def.members()).any(|(slot, name)| {
                    slot.is_some_and(|ship| {
                        !members.insert(ship)
                            || units
                                .get(ship)
                                .is_none_or(|u| u.owner != v.owner || !matches_member(db, name, u.def))
                    })
                })
            {
                return false;
            }
            if let Some((yard, next)) = squad.launch
                && (next >= v.slots.len()
                    || v.slots[next..].iter().any(Option::is_some)
                    || units.get(yard).is_none_or(|u| u.owner != v.owner))
            {
                return false;
            }
            if let Some(visit) = &squad.visit {
                if squad.launch.is_some()
                    || !def.reinforce
                    || units.get(visit.yard).is_none_or(|yard| yard.owner != v.owner)
                    || visit.serviced.iter().any(|ship| !v.slots.contains(&Some(*ship)))
                {
                    return false;
                }
                if let Some((job, slot)) = visit.ticket {
                    let member = def.members().nth(slot).and_then(|name| db.key(name));
                    if !tickets.insert(job.0)
                        || v.slots.get(slot) != Some(&None)
                        || !self.queues.get(visit.yard).is_some_and(|q| {
                            q.iter()
                                .any(|j| j.id == job && j.owner == v.owner && Some(j.def) == member)
                        })
                    {
                        return false;
                    }
                }
            }
        }
        self.squads = rows.into_iter().collect();
        true
    }

    /// Seats retain the officers of unlaunched ships until their physical actors join the census.
    pub(super) fn unlaunched<'a>(&'a self, db: &'a ContentDb) -> impl Iterator<Item = (PlayerId, ContentKey)> + 'a {
        self.squads
            .values()
            .filter_map(|s| {
                Some((
                    s.view.owner,
                    s.launch?.1,
                    db.unit(s.view.descriptor)?.squadron.as_ref()?,
                ))
            })
            .flat_map(move |(owner, next, def)| {
                def.members()
                    .skip(next)
                    .filter_map(move |name| Some((owner, db.key(name)?)))
            })
    }

    pub(crate) fn depleted(&self, db: &ContentDb, ship: EntityId) -> Option<ContentKey> {
        self.squads
            .values()
            .find(|s| {
                s.launch.is_none()
                    && s.view.slots.contains(&Some(ship))
                    && s.view.slots.contains(&None)
                    && db
                        .unit(s.view.descriptor)
                        .and_then(|d| d.squadron.as_ref())
                        .is_some_and(|d| d.reinforce)
            })
            .map(|s| s.view.descriptor)
    }

    pub(crate) fn squad_yard(&self, db: &ContentDb, units: &Entities, ship: EntityId, yard: EntityId) -> bool {
        let Some(descriptor) = self.depleted(db, ship) else {
            return false;
        };
        let Some(ship) = units.get(ship) else { return false };
        units
            .get(yard)
            .filter(|u| u.owner == ship.owner)
            .and_then(|u| db.unit(u.def))
            .is_some_and(|bay| bay.build.list.iter().any(|item| item.key == descriptor))
    }

    pub(crate) fn squad_arrival(&mut self, db: &ContentDb, units: &Entities, ship: EntityId, yard: EntityId) {
        if !self.squad_yard(db, units, ship, yard) {
            return;
        }
        let Some(s) = self.squads.values_mut().find(|s| s.view.slots.contains(&Some(ship))) else {
            return;
        };
        if s.visit.as_ref().is_none_or(|v| v.yard != yard) {
            s.visit = Some(Visit {
                yard,
                serviced: BTreeSet::new(),
                ticket: None,
            });
        }
    }

    pub(crate) fn squad_needs_berth(&self, ship: EntityId, yard: EntityId) -> bool {
        self.squads.values().any(|s| {
            s.view.slots.contains(&Some(ship))
                && s.visit
                    .as_ref()
                    .is_some_and(|v| v.yard == yard && !v.serviced.contains(&ship))
        })
    }

    pub(crate) fn squad_serviced(&mut self, ship: EntityId, yard: EntityId) {
        if let Some(v) = self
            .squads
            .values_mut()
            .find(|s| s.view.slots.contains(&Some(ship)))
            .and_then(|s| s.visit.as_mut())
            && v.yard == yard
        {
            v.serviced.insert(ship);
        }
    }

    pub(super) fn cancel_squad_ticket(&mut self, job: BuildQueueId) {
        for s in self.squads.values_mut() {
            if s.visit.as_ref().and_then(|v| v.ticket).is_some_and(|t| t.0 == job) {
                s.visit = None;
            }
        }
    }

    pub(crate) fn end_squad_visits(&mut self, ships: &[EntityId]) {
        for s in self.squads.values_mut() {
            if ships.iter().any(|id| s.view.slots.contains(&Some(*id))) {
                s.visit = None;
            }
        }
    }

    pub(super) fn squad_rebuilt(&mut self, job: BuildQueueId, member: EntityId, owner: PlayerId) {
        for s in self.squads.values_mut().filter(|s| s.view.owner == owner) {
            let Some(visit) = &mut s.visit else { continue };
            let Some((ticket, slot)) = visit.ticket else { continue };
            if ticket == job && s.view.slots[slot].is_none() {
                s.view.slots[slot] = Some(member);
                visit.serviced.insert(member);
                visit.ticket = None;
                break;
            }
        }
    }

    pub(crate) fn remove_squad_entity(&mut self, id: EntityId) {
        self.squads.retain(|_, s| {
            for slot in &mut s.view.slots {
                if *slot == Some(id) {
                    *slot = None;
                }
            }
            if s.launch.is_some_and(|(yard, _)| yard == id) {
                s.launch = None;
            }
            if let Some(v) = &mut s.visit {
                v.serviced.remove(&id);
                if v.yard == id {
                    s.visit = None;
                }
            }
            s.launch.is_some() || s.view.slots.iter().any(Option::is_some)
        });
    }

    pub(super) fn update_squad_visits(
        &mut self,
        db: &ContentDb,
        units: &Entities,
        eco: &mut Economy,
        repairs: &Repairs,
        tech: crate::tech::BuildContext<'_>,
    ) {
        let mut requests = Vec::new();
        for (id, squad) in &mut self.squads {
            let Some(visit) = &mut squad.visit else { continue };
            let Some(yard) = units.get(visit.yard).filter(|u| live(units, u.id, squad.view.owner)) else {
                squad.visit = None;
                continue;
            };
            let radius = db
                .unit(yard.def)
                .map_or(Fixed::ZERO, |d| d.class_radius())
                .to_bits()
                .max(0)
                .saturating_add(Fixed::from_int(512).to_bits()) as u128;
            if squad.view.slots.iter().flatten().any(|&ship| {
                !live(units, ship, squad.view.owner)
                    || visit.serviced.contains(&ship)
                        && units
                            .get(ship)
                            .is_none_or(|u| crate::world::distance_squared(u.pos, yard.pos) > radius * radius)
            }) {
                squad.visit = None;
                continue;
            }
            if let Some((ticket, _)) = visit.ticket {
                if !self
                    .queues
                    .get(yard.id)
                    .is_some_and(|q| q.iter().any(|j| j.id == ticket))
                {
                    squad.visit = None;
                }
                continue;
            }
            let Some(slot) = squad.view.slots.iter().position(Option::is_none) else {
                squad.visit = None;
                continue;
            };
            if !squad
                .view
                .slots
                .iter()
                .flatten()
                .all(|ship| visit.serviced.contains(ship) && !repairs.guided(*ship) && repairs.yard_of(*ship).is_none())
            {
                continue;
            }
            if let Some(member) = db
                .unit(squad.view.descriptor)
                .and_then(|d| d.squadron.as_ref())
                .and_then(|d| d.members().nth(slot))
                .and_then(|name| db.key(name))
            {
                requests.push((*id, yard.id, slot, member));
            }
        }
        for (id, yard, slot, member) in requests {
            let Some(b) = units.get(yard) else { continue };
            let Some(def) = db.unit(b.def) else { continue };
            if crate::tech::head_allowed(db, units, self, tech, yard, member)
                && self.queue_build(db, units, eco, b, def, member).is_ok()
            {
                self.squads.get_mut(&id).unwrap().visit.as_mut().unwrap().ticket =
                    Some((BuildQueueId(self.last_job_id), slot));
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn launch_squads(
        &mut self,
        db: &ContentDb,
        units: &mut Entities,
        repairs: &Repairs,
        confinement: &mut crate::boundary::state::Confinement,
        completed: &mut Completions,
        events: &mut Vec<SimEvent>,
        newly_finished: &mut Vec<EntityId>,
        paused: &impl Fn(EntityId) -> bool,
    ) {
        if self.squads.is_empty() {
            return;
        }
        let mut busy: BTreeSet<_> = repairs
            .launching_yards()
            .into_iter()
            .chain(completed.launches.iter().map(|row| row.1))
            .collect();
        self.squads.retain(|_, squad| {
            let view = &mut squad.view;
            for slot in &mut view.slots {
                *slot = slot.filter(|&id| live(units, id, view.owner));
            }
            let Some((yard, next)) = squad.launch else {
                return view.slots.iter().any(Option::is_some);
            };
            let Some(b) = units.get(yard).filter(|u| live(units, u.id, view.owner)) else {
                squad.launch = None;
                return view.slots.iter().any(Option::is_some);
            };
            if paused(yard) || !busy.insert(yard) {
                return true;
            }
            let builder = db.unit(b.def).expect("squad yard");
            let member = db
                .unit(view.descriptor)
                .and_then(|d| d.squadron.as_ref())
                .and_then(|d| d.members().nth(next))
                .and_then(|name| db.key(name))
                .and_then(|key| db.unit(key))
                .expect("resolved physical member");
            let out = super::launch::from_yard(db, builder, member.class_radius(), b.pos, b.heading);
            let target = self.rallies.destination(yard, view.owner, units).or(out.exit);
            let mut unit = Entity::from_def(member, db.features(), view.owner, out.pos, out.heading);
            unit.target = target;
            let id = units.spawn(unit);
            confinement.initialize(units.get_mut(id).expect("spawned squad member"));
            if let Some(exit) = out.exit.filter(|_| {
                builder.launch.as_ref().is_some_and(|p| p.node.is_some()) && member.movement.max_speed > Fixed::ZERO
            }) {
                completed.launches.push((id, yard, exit));
            }
            view.slots[next] = Some(id);
            squad.launch = (next + 1 < view.slots.len()).then_some((yard, next + 1));
            self.memory.built(yard, id);
            events.push(SimEvent::Built { builder: yard, id });
            events.push(SimEvent::Spawned { id });
            newly_finished.push(id);
            true
        });
    }
}
