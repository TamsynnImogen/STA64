//! Ship-initiated, paid replacement at a yard's ordinary production node.
//! Staging clearances, the five-second transition, and the queue/identity handoff
//! follow A2FORefitYards (read from its source). STA64 saves the journey and berth state.
use super::*;

const DOCK_TICKS: u32 = 5 * sta_core::TICK_HZ;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Refit {
    yard: EntityId,
    owner: PlayerId,
    product: ContentKey,
    pub(super) job: Option<BuildQueueId>,
    docking: Option<Dock>,
    cancelled: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Dock {
    start: Vec3,
    heading: (Fixed, Fixed),
    elapsed: u32,
}

fn distance(a: Vec3, b: Vec3) -> u128 {
    [(a.x, b.x), (a.y, b.y), (a.z, b.z)]
        .into_iter()
        .map(|(a, b)| u128::from(a.to_bits().abs_diff(b.to_bits())).pow(2))
        .fold(0, u128::saturating_add)
}

fn staging(bay: &launch::Launch, yard: &sta_content::UnitDef, craft: Fixed) -> Vec3 {
    let gap = (yard.class_radius() + craft + Fixed::from_int(64)).clamp(Fixed::from_int(160), Fixed::from_int(1200));
    let rise = yard.launch_rise.clamp(-Fixed::ONE, Fixed::ONE);
    let level = (Fixed::ONE - rise * rise).sqrt();
    Vec3 {
        x: bay.pos.x - bay.heading.0 * level * gap,
        y: bay.pos.y - rise * gap,
        z: bay.pos.z - bay.heading.1 * level * gap,
    }
}

fn dock_heading(start: (Fixed, Fixed), end: (Fixed, Fixed), t: Fixed) -> (Fixed, Fixed) {
    // Blend on either side of the halfway direction. Direct interpolation of opposite
    // headings crosses the zero vector and flips the ship halfway through its turn.
    let (mut x, mut z) = (start.0 + end.0, start.1 + end.1);
    let length = (x * x + z * z).sqrt();
    (x, z) = if length > Fixed::ZERO {
        (x / length, z / length)
    } else {
        (start.1, -start.0)
    };
    let half = Fixed::ONE / Fixed::from_int(2);
    let (a, b, t) = if t < half {
        (start, (x, z), t + t)
    } else {
        ((x, z), end, t + t - Fixed::ONE)
    };
    let (x, z) = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
    let length = (x * x + z * z).sqrt();
    if length > Fixed::ZERO { (x / length, z / length) } else { end }
}

impl crate::Sim {
    pub(crate) fn order_refit(&mut self, owner: PlayerId, source: EntityId, product: ContentKey) -> bool {
        let Some(db) = self.content.clone() else { return false };
        let Some(ship) = self
            .units
            .get(source)
            .filter(|u| u.owner == owner && u.orderable() && u.kind == EntityKind::Craft)
        else {
            return false;
        };
        if !db.unit(product).is_some_and(|d| EntityKind::of_def(d) == EntityKind::Craft)
            || self.dying.contains(source)
            || self.specials.is_gemini(source)
            || self.production.is_welding(source)
            || self.production.refits.contains_key(&source)
            || !db
                .unit(ship.def)
                .is_some_and(|d| d.refit_items.iter().any(|i| i.key == product))
        {
            return false;
        }
        let yard = self
            .units
            .iter()
            .filter(|y| y.owner == owner && !self.dying.contains(y.id) && finished(y) && y.kind == EntityKind::Station)
            .filter(|y| {
                db.unit(y.def)
                    .is_some_and(|d| d.has_refit_bay() && db.build_queue_limit(d) > 0)
                    && crate::tech::build_allowed(&db, self, y.id, product)
            })
            .min_by_key(|y| (distance(ship.pos, y.pos), y.id))
            .map(|y| y.id);
        let Some(yard) = yard else { return false };
        self.production.cancel(&db, &self.units, &mut self.economy, owner, &[source]);
        self.economy.cancel(Some(&db), &self.units, owner, &[source]);
        self.clear_scripted(owner, &[source]);
        self.movement.clear_waypoints(source);
        self.weapons.stop_attack(&self.units, owner, &[source]);
        self.production.refits.insert(
            source,
            Refit {
                yard,
                owner,
                product,
                job: None,
                docking: None,
                cancelled: false,
            },
        );
        true
    }
}

impl Production {
    pub(crate) fn refit_destinations(&self) -> Vec<(EntityId, ContentKey)> {
        self.refits.iter().map(|(&source, r)| (source, r.product)).collect()
    }

    pub(crate) fn cancel_source_refit(&mut self, id: EntityId) {
        if let Some(r) = self.refits.get_mut(&id) {
            r.cancelled = true;
        }
    }

    pub(crate) fn refit_held(&self, source: EntityId) -> bool {
        self.refits.get(&source).is_some_and(|r| r.docking.is_some())
    }

    fn withdraw_refit(&mut self, db: &ContentDb, units: &Entities, eco: &mut Economy, r: Refit) {
        let Some(job) = r.job else { return };
        let Some(q) = self.queues.get_mut(r.yard) else { return };
        let Some(slot) = q.iter().position(|i| i.id == job) else {
            return;
        };
        let item = q.remove(slot);
        if q.is_empty() {
            self.queues.remove(r.yard);
        }
        self.memory.dropped(r.yard, &item);
        if item.paid {
            refund(eco, db, units, item.owner, item.def);
        }
    }

    pub(super) fn step_refits(
        &mut self,
        units: &mut Entities,
        db: &ContentDb,
        eco: &mut Economy,
        completed: &mut Completions,
        paused: &impl Fn(EntityId) -> bool,
        tech: crate::tech::BuildContext<'_>,
    ) {
        for (source, mut r) in std::mem::take(&mut self.refits) {
            let Some(ship) = units.get(source).filter(|u| u.owner == r.owner && u.hull[0] > Fixed::ZERO) else {
                self.withdraw_refit(db, units, eco, r);
                continue;
            };
            let Some((yard, yd)) = units
                .get(r.yard)
                .filter(|y| y.owner == r.owner && y.hull[0] > Fixed::ZERO)
                .and_then(|y| Some((y, db.unit(y.def)?)))
            else {
                self.withdraw_refit(db, units, eco, r);
                units.get_mut(source).expect("ship").target = None;
                continue;
            };
            let radius = db.unit(ship.def).map_or(Fixed::ZERO, |d| d.class_radius());
            let bay = launch::from_yard(db, yd, radius, yard.pos, yard.heading);
            let stage = staging(&bay, yd, radius);
            let slot = r
                .job
                .and_then(|job| self.queues.get(r.yard)?.iter().position(|i| i.id == job));
            if r.cancelled || r.job.is_some() && slot.is_none() {
                self.withdraw_refit(db, units, eco, r);
                if r.docking.is_some()
                    && let Some(exit) = bay.exit
                {
                    units.get_mut(source).expect("ship").target = Some(exit);
                    completed.launches.push((source, r.yard, exit));
                }
                continue;
            }
            if paused(source) || paused(r.yard) {
                self.refits.insert(source, r);
                continue;
            }
            if slot == Some(0) && self.queues.get(r.yard).is_some_and(|q| q[0].started) {
                let dock = r.docking.get_or_insert(Dock {
                    start: ship.pos,
                    heading: ship.heading,
                    elapsed: 0,
                });
                dock.elapsed = (dock.elapsed + 1).min(DOCK_TICKS);
                let t = Fixed::from_int(dock.elapsed as i32) / Fixed::from_int(DOCK_TICKS as i32);
                let t = t * t * (Fixed::from_int(3) - Fixed::from_int(2) * t);
                let lerp = |a, b| a + (b - a) * t;
                let ship = units.get_mut(source).expect("ship");
                ship.pos = Vec3 {
                    x: lerp(dock.start.x, bay.pos.x),
                    y: lerp(dock.start.y, bay.pos.y),
                    z: lerp(dock.start.z, bay.pos.z),
                };
                ship.heading = dock_heading(dock.heading, bay.heading, t);
                ship.target = None;
                ship.speed = Fixed::ZERO;
            } else if r.job.is_none() {
                let reach = (radius + Fixed::from_int(32)).clamp(Fixed::from_int(96), Fixed::from_int(320));
                let arrived = distance(ship.pos, stage) <= (reach.to_bits() as u128).pow(2);
                if arrived
                    && crate::tech::head_allowed(db, units, self, tech, r.yard, r.product)
                    && self.queue_build(db, units, eco, yard, yd, r.product).is_ok()
                {
                    r.job = Some(BuildQueueId(self.last_job_id));
                }
                units.get_mut(source).expect("ship").target = (!arrived).then_some(stage);
            }
            self.refits.insert(source, r);
        }
    }

    pub(crate) fn valid_refits(&self, units: &Entities, db: Option<&ContentDb>) -> bool {
        let mut seen_jobs = std::collections::BTreeSet::new();
        self.refits.iter().all(|(&id, r)| {
            let ship = units.get(id);
            let yard = units.get(r.yard);
            r.owner.is_player()
                && id != r.yard
                && id < units.next_id()
                && r.yard < units.next_id()
                && db
                    .and_then(|db| db.unit(r.product))
                    .is_some_and(|d| EntityKind::of_def(d) == EntityKind::Craft)
                && r.docking.is_none_or(|d| d.elapsed <= DOCK_TICKS && r.job.is_some())
                && ship.is_none_or(|u| {
                    db.and_then(|db| db.unit(u.def))
                        .is_some_and(|d| d.refit_items.iter().any(|i| i.key == r.product))
                })
                && yard.is_none_or(|y| db.and_then(|db| db.unit(y.def)).is_some_and(|d| d.refit_yard))
                && r.job.is_none_or(|j| {
                    j.0 != 0
                        && j.0 <= self.last_job_id
                        && seen_jobs.insert(j.0)
                        && self
                            .queues
                            .get(r.yard)
                            .and_then(|q| q.iter().find(|i| i.id == j))
                            .is_none_or(|i| i.owner == r.owner && i.def == r.product)
                })
        })
    }
}
