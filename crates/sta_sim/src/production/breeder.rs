//! A virgin producer commits to one physical seed. Its replacement uses the ordinary paid yard queue.
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sta_content::{ContentDb, ContentKey};
use sta_core::{EntityId, Fixed, PlayerId, Vec3};

use crate::command::Order;
use crate::world::{Fnv, distance_squared};
use crate::{Sim, SimEvent};

const RETRY: u8 = 15; // Half a second at the lockstep rate.
const REFRESH: u8 = 30; // The seed is sent to the breeder's current position once a second.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct Waiting {
    seed: EntityId,
    result: ContentKey,
    target: ContentKey,
    refresh: u8,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct State {
    waiting: BTreeMap<EntityId, Waiting>,
    retry: BTreeMap<EntityId, u8>,
}

impl State {
    pub(crate) fn is_empty(&self) -> bool {
        self.waiting.is_empty() && self.retry.is_empty()
    }

    pub(crate) fn waiting_ids(&self) -> Vec<EntityId> {
        self.waiting.keys().copied().collect()
    }

    pub(crate) fn valid(
        &self,
        units: &crate::world::Entities,
        content: Option<&ContentDb>,
    ) -> bool {
        if self.is_empty() {
            return true;
        }
        let Some(db) = content else {
            return false;
        };
        let mut seeds = std::collections::BTreeSet::new();
        if !self.waiting.iter().all(|(&id, row)| {
            units
                .get(id)
                .and_then(|u| db.unit(u.def))
                .and_then(|d| d.breeder.as_ref())
                .is_some_and(|r| r.producer && r.produces.is_none())
                && seeds.insert(row.seed)
                && units
                    .get(row.seed)
                    .is_some_and(|u| db.breeder_recipe(row.target) == Some((u.def, row.result)))
        }) || !self.retry.keys().all(|&id| {
            units
                .get(id)
                .and_then(|u| db.unit(u.def))
                .and_then(|d| d.breeder.as_ref())
                .is_some_and(|r| r.producer && r.produces.is_some())
        }) {
            return false;
        }
        self.waiting
            .iter()
            .all(|(id, row)| *id != row.seed && row.refresh < REFRESH)
            && self.retry.values().all(|&ticks| ticks > 0 && ticks < RETRY)
    }

    pub(super) fn hash(&self, h: &mut Fnv) {
        if !self.is_empty() {
            h.str("breeders");
            h.bytes(&postcard::to_allocvec(self).expect("breeder state serialises"));
        }
    }

    pub(crate) fn remove(&mut self, id: EntityId) -> Option<EntityId> {
        self.retry.remove(&id);
        self.waiting.retain(|_, row| row.seed != id);
        self.waiting.remove(&id).map(|row| row.seed)
    }
}

fn within(a: Vec3, b: Vec3, radius: Fixed) -> bool {
    distance_squared(a, b) <= u128::from(radius.to_bits().unsigned_abs()).pow(2)
}

fn mother_reaches(db: &ContentDb, mother: ContentKey, from: Vec3, breeder: Vec3) -> bool {
    db.unit(mother).is_some_and(|def| {
        def.breeder_mother
            && def
                .breeder
                .as_ref()
                .is_some_and(|r| within(from, breeder, r.mother_radius))
    })
}

impl crate::WorldView {
    /// Allows an AI planner to skip choices that cannot receive an owned seed.
    pub fn breeder_has_mother(&self, db: &ContentDb, id: EntityId) -> bool {
        let Some(breeder) = self.unit(id) else {
            return false;
        };
        self.units.iter().any(|u| {
            u.id != id
                && u.owner == breeder.owner
                && !u.flags.contains(crate::view::UnitFlags::DYING)
                && mother_reaches(db, u.def, u.pos, breeder.pos)
        })
    }
}

impl Sim {
    /// None leaves the ordinary producer order in charge. A breeder always claims its own choice.
    pub(crate) fn order_breeder_choice(
        &mut self,
        db: &ContentDb,
        player: PlayerId,
        id: EntityId,
        what: ContentKey,
        plain: bool,
    ) -> Option<bool> {
        let unit = self.units.get(id)?;
        let def = db.unit(unit.def)?;
        let policy = def.breeder.as_ref().filter(|policy| policy.producer)?;
        if !plain
            || (player.is_player() && player != unit.owner)
            || !super::finished(unit)
            || self.dying.contains(id)
            || policy.produces.is_some()
            || self.production.breeders.waiting.contains_key(&id)
            || !def.build.list.iter().any(|item| item.key == what)
        {
            return Some(false);
        }
        Some(self.begin_seed(db, id, what).is_some())
    }

    fn begin_seed(&mut self, db: &ContentDb, breeder: EntityId, target: ContentKey) -> Option<()> {
        let source = self.units.get(breeder)?;
        let (owner, pos) = (source.owner, source.pos);
        let (seed_class, result) = db.breeder_recipe(target)?;
        let mother = self
            .units
            .iter()
            .filter(|u| u.id != breeder && u.owner == owner && !self.dying.contains(u.id))
            .filter(|u| mother_reaches(db, u.def, u.pos, pos))
            .min_by_key(|u| (distance_squared(pos, u.pos), u.id))?;
        let seed = self.spawn_def(seed_class, owner, mother.pos, mother.heading)?;
        self.production.breeders.waiting.insert(
            breeder,
            Waiting {
                seed,
                result,
                target,
                refresh: 0,
            },
        );
        self.apply_movement(owner, &Order::move_to(vec![seed], pos, false));
        Some(())
    }

    pub(crate) fn step_breeders(&mut self, db: &ContentDb) {
        if !db.has_breeder_producers {
            return;
        }
        // Snapshot IDs before spawning or retiring units; a new producer first acts on the next tick.
        let active: Vec<_> = self
            .units
            .iter()
            .filter(|u| {
                super::finished(u)
                    && !self.dying.contains(u.id)
                    && !self.specials.stasis(u.id, self.clock)
            })
            .filter_map(|u| {
                let rule = db.unit(u.def)?.breeder.as_ref()?;
                rule.producer.then_some((
                    u.id,
                    rule.produces.as_ref().map(|r| r.key),
                    rule.consume_radius,
                ))
            })
            .collect();
        for (id, produces, radius) in active {
            if let Some(row) = self.production.breeders.waiting.get(&id).copied() {
                self.step_seed(id, row, radius);
            } else if let Some(target) = produces {
                self.step_committed(db, id, target);
            }
        }
    }

    fn step_seed(&mut self, id: EntityId, row: Waiting, radius: Fixed) {
        let Some(breeder) = self.units.get(id) else {
            return;
        };
        let (owner, pos, heading) = (breeder.owner, breeder.pos, breeder.heading);
        let Some(seed) = self
            .units
            .get(row.seed)
            .filter(|_| !self.dying.contains(row.seed))
        else {
            self.production.breeders.waiting.remove(&id);
            return;
        };
        if within(pos, seed.pos, radius) {
            let Some(new) = self.spawn_def(row.result, owner, pos, heading) else {
                return;
            };
            self.production.breeders.waiting.remove(&id);
            self.autonomy.copy_to(id, new);
            self.retire(id);
            self.retire(row.seed);
            self.events.push(SimEvent::Replaced {
                old: id,
                new,
                select: true,
            });
        } else {
            let next = (row.refresh + 1) % REFRESH;
            self.production
                .breeders
                .waiting
                .get_mut(&id)
                .unwrap()
                .refresh = next;
            if next == 0 {
                self.apply_movement(seed.owner, &Order::move_to(vec![row.seed], pos, false));
            }
        }
    }

    fn step_committed(&mut self, db: &ContentDb, id: EntityId, target: ContentKey) {
        if self
            .production
            .queues
            .get(id)
            .is_some_and(|q| !q.is_empty())
        {
            return;
        }
        if let Some(left) = self.production.breeders.retry.get_mut(&id) {
            *left -= 1;
            if *left == 0 {
                self.production.breeders.retry.remove(&id);
            }
            return;
        }
        let owner = self.units.get(id).unwrap().owner;
        let admitted = crate::tech::build_allowed(db, self, id, target)
            && self
                .collective_product(db, id, target)
                .is_some_and(|resolved| {
                    super::can_pay(&self.economy, db, owner, resolved)
                        && self.production.officers_admit(
                            &self.units,
                            db,
                            &self.economy,
                            owner,
                            resolved,
                        )
                        && self.production.push_build_item(
                            db,
                            &self.units,
                            &mut self.economy,
                            id,
                            resolved,
                        )
                });
        if !admitted {
            self.production.breeders.retry.insert(id, RETRY - 1);
        }
    }
}
