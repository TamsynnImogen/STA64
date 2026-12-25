//! Per-projectile ammunition and deterministic resupply.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sta_content::{ContentDb, UnitDef, ammunition::{Amounts, Provider, Recharge}};
use sta_core::{EntityId, Fixed, TICK_HZ, Tick, Vec3};

use crate::{Fnv, view::UnitFlags, world::{Entities, Entity, EntityKind}};

const EMPTY: Amounts = [Fixed::ZERO; 3];
const GRACE: Tick = TICK_HZ as Tick / 2;
type Mount = (EntityId, u8);

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
struct Activity {
    receiver: EntityId,
    until: Tick,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Ammunition {
    // Full stores need no sim row. A new build or replacement starts full.
    spent: BTreeMap<EntityId, Amounts>,
    activity: BTreeMap<Mount, Activity>,
}

#[derive(Default, Serialize, Deserialize)]
pub(crate) struct Record {
    spent: Vec<(EntityId, Amounts)>,
    activity: Vec<(Mount, Activity)>,
}

impl Ammunition {
    pub(crate) fn current(&self, id: EntityId, def: &UnitDef) -> Amounts {
        self.spent.get(&id).copied().unwrap_or_else(|| def.ammunition.capacity())
    }

    /// A capture changes class without reloading spent stores. Preserve
    /// available rounds up to the new capacity and omit full rows as usual.
    pub(crate) fn carry_stores(&mut self, old: EntityId, new: EntityId, before: &UnitDef, after: &UnitDef) {
        let current = self.current(old, before);
        let capacity = after.ammunition.capacity();
        let carried = std::array::from_fn(|i| current[i].min(capacity[i]));
        if carried != capacity { self.spent.insert(new, carried); }
    }

    pub(crate) fn affordable(&self, owner: &Entity, def: &UnitDef, cost: Amounts) -> usize {
        if cost == EMPTY { return usize::MAX; }
        let current = self.current(owner.id, def);
        current.into_iter().zip(cost).filter(|&(_, cost)| cost > Fixed::ZERO)
            .map(|(now, cost)| (now.to_bits() / cost.to_bits()) as usize).min().unwrap_or(usize::MAX)
    }

    pub(crate) fn spend(&mut self, owner: &Entity, def: &UnitDef, cost: Amounts) -> bool {
        if cost == EMPTY { return true; }
        let now = self.current(owner.id, def);
        if now.iter().zip(cost).any(|(&now, cost)| now < cost) { return false; }
        self.spent.insert(owner.id, std::array::from_fn(|i| now[i] - cost[i]));
        true
    }

    pub(super) fn marker_target(&self, id: EntityId, slot: u8) -> Option<EntityId> {
        self.activity.get(&(id, slot)).map(|a| a.receiver)
    }

    pub(crate) fn view(&self, units: &Entities, db: &ContentDb) -> crate::view::AmmunitionView {
        let mut view = crate::view::AmmunitionView::default();
        let mut providers = None;
        for unit in units.iter() {
            let Some(def) = db.unit(unit.def) else { continue; };
            let capacity = def.ammunition.capacity();
            if capacity == EMPTY { continue; }
            let current = self.current(unit.id, def);
            view.stores.push((unit.id, std::array::from_fn(|i| [current[i], capacity[i]])));
            if available(unit) && def.ammunition.stores.iter().any(|store| store.recharge == Recharge::Resupply)
                && providers.get_or_insert_with(|| provider_list(units, db)).iter()
                    .any(|&(provider, policy)| eligible(provider, policy, unit, def))
            {
                view.supplied.push(unit.id);
            }
        }
        view.resupplying = self.activity.iter().map(|(&(id, slot), active)| (id, slot, active.receiver)).collect();
        view
    }

    pub(super) fn reload(&mut self, tick: Tick, units: &Entities, db: &ContentDb) {
        if self.spent.is_empty() && self.activity.is_empty() { return; }
        let mut providers = None;
        let mut credits = BTreeMap::<EntityId, Vec<(&Entity, &UnitDef)>>::new();
        self.spent.retain(|&id, values| {
            let Some(unit) = units.get(id) else { return false; };
            let Some(def) = db.unit(unit.def) else { return false; };
            if !available(unit) { return true; }
            let mut supplied = None;
            for (store, now) in def.ammunition.stores.iter().zip(values.iter_mut()) {
                if *now >= store.capacity || store.rate <= Fixed::ZERO || store.recharge == Recharge::None { continue; }
                let providers = if store.recharge == Recharge::Resupply {
                    let matching = supplied.get_or_insert_with(|| providers.get_or_insert_with(|| provider_list(units, db))
                        .iter().filter_map(|&(provider, policy)| eligible(provider, policy, unit, def).then_some(provider.id))
                        .collect::<Vec<_>>());
                    if matching.is_empty() { continue; }
                    matching.as_slice()
                } else { &[] };
                let gain = per_tick(store.rate, tick);
                if gain == Fixed::ZERO { continue; }
                *now = (*now + gain).min(store.capacity);
                for &provider in providers {
                    if provider != id {
                        let receivers = credits.entry(provider).or_default();
                        if receivers.last().is_none_or(|(last, _)| last.id != id) {
                            receivers.push((unit, def));
                        }
                    }
                }
            }
            *values != def.ammunition.capacity()
        });
        self.activity.retain(|&(provider, slot), row| {
            row.until > tick && marker_valid(units, db, provider, slot, row.receiver)
        });
        for (provider, receivers) in credits {
            let Some(def) = units.get(provider).and_then(|e| db.unit(e.def)) else { continue; };
            for (slot, point) in def.hardpoints.iter().enumerate() {
                let Some(filter) = db.weapon(point.weapon.key).and_then(|w| w.resupply_filter.as_ref()) else { continue; };
                let Ok(slot) = u8::try_from(slot) else { continue; };
                let current = self.activity.get(&(provider, slot));
                let candidate = match current {
                    Some(active) => receivers.iter().find(|(unit, _)| unit.id == active.receiver),
                    None => receivers.iter().find(|(_, receiver)| filter.allows(receiver)),
                };
                if let Some((unit, _)) = candidate {
                    self.activity.insert((provider, slot), Activity { receiver: unit.id, until: tick.saturating_add(GRACE) });
                }
            }
        }
    }

    pub(crate) fn forget(&mut self, id: EntityId) {
        self.spent.remove(&id);
        self.forget_markers(id);
    }

    pub(crate) fn forget_markers(&mut self, id: EntityId) {
        self.activity.retain(|&(provider, _), row| provider != id && row.receiver != id);
    }

    pub(super) fn is_empty(&self) -> bool {
        self.spent.is_empty() && self.activity.is_empty()
    }

    pub(super) fn hash_into(&self, h: &mut Fnv) {
        if self.is_empty() { return; }
        h.str("ammunition");
        h.u64(self.spent.len() as u64);
        for (&id, amounts) in &self.spent {
            h.u64(id.0.into());
            for &amount in amounts { h.fixed(amount); }
        }
        h.u64(self.activity.len() as u64);
        for (&(id, slot), row) in &self.activity {
            h.u64(id.0.into());
            h.u64(slot.into());
            h.u64(row.receiver.0.into());
            h.u64(row.until);
        }
    }

    pub(crate) fn record(&self) -> Record {
        let Ammunition { spent, activity } = self;
        Record {
            spent: spent.iter().map(|(&id, &row)| (id, row)).collect(),
            activity: activity.iter().map(|(&id, &row)| (id, row)).collect(),
        }
    }

    pub(crate) fn restore(record: Record, units: &Entities, db: Option<&ContentDb>, clock: Tick) -> Option<Self> {
        if !record.spent.windows(2).all(|rows| rows[0].0 < rows[1].0)
            || !record.activity.windows(2).all(|rows| rows[0].0 < rows[1].0) { return None; }
        for &(id, amounts) in &record.spent {
            let capacity = db?.unit(units.get(id)?.def)?.ammunition.capacity();
            if amounts == capacity || amounts.into_iter().zip(capacity).any(|(now, max)| now < Fixed::ZERO || now > max) {
                return None;
            }
        }
        for &((id, slot), row) in &record.activity {
            if row.until < clock || row.until - clock > GRACE { return None; }
            let db = db?;
            let provider = units.get(id)?;
            let receiver = units.get(row.receiver)?;
            let def = db.unit(provider.def)?;
            let weapon = db.weapon(def.hardpoints.get(usize::from(slot))?.weapon.key)?;
            if id == row.receiver || provider.owner != receiver.owner || weapon.resupply_filter.is_none() {
                return None;
            }
        }
        Some(Self { spent: record.spent.into_iter().collect(), activity: record.activity.into_iter().collect() })
    }
}

fn per_tick(rate: Fixed, tick: Tick) -> Fixed {
    let hz = i64::from(TICK_HZ);
    let (whole, remainder) = (rate.to_bits() / hz, rate.to_bits() % hz);
    let phase = (tick % hz as u64) as i64;
    Fixed::from_bits(whole + ((phase + 1) * remainder / hz - phase * remainder / hz))
}

fn available(unit: &Entity) -> bool {
    matches!(unit.kind, EntityKind::Craft | EntityKind::Station)
        && unit.hull[0] > Fixed::ZERO && !unit.flags.contains(UnitFlags::DYING) && !unit.is_unfinished()
}

fn provider_list<'a>(units: &'a Entities, db: &'a ContentDb) -> Vec<(&'a Entity, &'a Provider)> {
    units.iter().filter(|unit| available(unit)).filter_map(|unit| {
        Some((unit, Provider::for_unit(db.unit(unit.def)?)?))
    }).collect()
}

fn in_range(from: Vec3, to: Vec3, range: Fixed) -> bool {
    let range = i128::from(range.to_bits());
    let offsets = [(from.x, to.x), (from.y, to.y), (from.z, to.z)].map(|(a, b)| {
        i128::from(a.to_bits()) - i128::from(b.to_bits())
    });
    offsets.iter().all(|d| d.abs() <= range)
        && offsets.into_iter().map(|d| d * d).sum::<i128>() <= range * range
}

fn eligible(provider: &Entity, policy: &Provider, unit: &Entity, def: &UnitDef) -> bool {
    provider.owner == unit.owner && if provider.id == unit.id {
        policy.self_supply
    } else {
        policy.filter.allows(def) && in_range(provider.pos, unit.pos, policy.range)
    }
}

fn marker_valid(units: &Entities, db: &ContentDb, provider: EntityId, slot: u8, receiver: EntityId) -> bool {
    let check = || {
        let provider = units.get(provider).filter(|provider| available(provider))?;
        let receiver = units.get(receiver).filter(|receiver| available(receiver))?;
        let def = db.unit(provider.def)?;
        let target = db.unit(receiver.def)?;
        let weapon = db.weapon(def.hardpoints.get(usize::from(slot))?.weapon.key)?;
        Some(provider.id != receiver.id && eligible(provider, Provider::for_unit(def)?, receiver, target)
            && weapon.resupply_filter.as_ref()?.allows(target))
    };
    check() == Some(true)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use sta_content::Profile;
    use sta_core::{PlayerId, TeamId};

    use super::*;
    use crate::{Sim, WorldSource, command::{Command, CommandKind, Order}, event::{SimEvent, Target}, setup::{Control, GameOptions, GameSetup, PlayerSetup}};

    const AHEAD: (Fixed, Fixed) = (Fixed::ZERO, Fixed::ONE);

    fn setup() -> (Arc<ContentDb>, Sim) {
        let files = [
            ("shooter", "classLabel = craft\nmaxHealth = 500\nrangeScan = 500\nmaxPhotonTorpedoes = 3\nmaxQuantumTorpedoes = 1\nweapon1 = dual\n"),
            ("carrier", "classLabel = shipyard\nmaxHealth = 500\ncanResupplySelf = 0\nresupplyValidTargets = \"type:fighter !odf:denied\"\nweapon1 = marker\n"),
            ("fighter", "classLabel = craft\nmaxHealth = 500\nresupplyTargetType = fighter\nmaxShuttleCraft = 3\nshuttleCraftRate = 1\nshuttleCraftRechargeMode = 2\n"),
            ("denied", "classLabel = craft\nmaxHealth = 500\nresupplyTargetType = fighter\nmaxShuttleCraft = 3\nshuttleCraftRate = 1\nshuttleCraftRechargeMode = 2\n"),
            ("dual", "classLabel = cannon\nrange = 180\nshotDelay = 0.1\nordName = quiet\nphotonTorpedoCost = 1\nquantumTorpedoCost = 1\nfireArcYawAngle = 50\nfireArcPitchAngle = 60\n"),
            ("marker", "classLabel = resupplyweapon\nrange = 200\nshotDelay = 0.1\nordName = quiet\n"),
            ("quiet", "classLabel = phaser\ndamageBase = 0\n"),
        ];
        let names = files.map(|(name, _)| name.to_owned());
        let (db, warnings) = sta_content::odf::load_with(Profile::Native, &Default::default(), &names, &mut |name, layer| {
            let name = name.strip_suffix(".odf").unwrap_or(name);
            (layer == 0).then(|| files.iter().find(|(key, _)| *key == name).map(|(_, text)| text.to_string())).flatten()
        }).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        let db = Arc::new(db);
        let player = |id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: String::new(), control: Control::Idle };
        let setup = GameSetup { seed: 3, map: Arc::new(sta_content::MapDef::empty()), content: db.clone(), players: vec![player(0), player(1)], options: GameOptions::default() };
        (db, Sim::from_setup(&setup))
    }

    fn at(x: i32, y: i32, z: i32) -> Vec3 {
        Vec3 { x: Fixed::from_int(x), y: Fixed::from_int(y), z: Fixed::from_int(z) }
    }

    #[test]
    fn arc_rejection_and_empty_second_store_do_not_spend_the_first_store() {
        let (db, mut sim) = setup();
        let shooter = sim.spawn_def(db.key("shooter").unwrap(), PlayerId(0), Vec3::ZERO, AHEAD).unwrap();
        let foe = sim.spawn_def(db.key("fighter").unwrap(), PlayerId(1), at(0, 100, 20), AHEAD).unwrap();
        let fire = Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(Order::Attack { units: vec![shooter], target: foe }) };
        let fired = |events: &[SimEvent]| events.iter().filter(|event| matches!(event, SimEvent::Fired { shooter: id, .. } if *id == shooter)).count();
        let blocked = sim.step(&[fire]);
        assert_eq!(sim.weapons.attack_of(shooter), Some(foe), "{:?}", blocked.events);
        assert!(blocked.view.visible_to(PlayerId(0)).iter().any(|unit| unit.id == foe));
        assert_eq!(fired(&blocked.events), 0);
        assert_eq!(sim.view().ammunition.stores_for(shooter).unwrap()[0][0], Fixed::from_int(3));
        sim.units.get_mut(foe).unwrap().pos = at(0, 0, 40);
        assert_eq!((0..30).map(|_| fired(&sim.step(&[]).events)).sum::<usize>(), 1);
        let amounts = sim.view().ammunition.stores_for(shooter).unwrap();
        assert_eq!(amounts[0], [Fixed::from_int(2), Fixed::from_int(3)]);
        assert_eq!(amounts[1], [Fixed::ZERO, Fixed::ONE]);
        let back = Sim::from_snapshot(&sim.snapshot(), Some(db)).unwrap();
        assert_eq!(back.view().ammunition, sim.view().ammunition);
        assert_eq!(back.digest(), sim.digest());
    }

    #[test]
    fn resupply_is_same_seat_and_exact_odf_overrides_type() {
        let (db, mut sim) = setup();
        let provider = sim.spawn_def(db.key("carrier").unwrap(), PlayerId(0), Vec3::ZERO, AHEAD).unwrap();
        let mut craft = Vec::new();
        for (name, owner) in [("fighter", 0), ("denied", 0), ("fighter", 1)] {
            let def = db.unit(db.key(name).unwrap()).unwrap();
            let id = sim.spawn_def(def.key, PlayerId(owner), at(0, 20, 40), AHEAD).unwrap();
            assert!(sim.weapons.ammunition.spend(sim.units.get(id).unwrap(), def, [Fixed::ZERO, Fixed::ZERO, Fixed::ONE]));
            craft.push(id);
        }
        let mut markers = 0;
        for _ in 0..TICK_HZ {
            markers += sim.step(&[]).events.iter().filter(|event| matches!(event, SimEvent::Fired {
                shooter, target: Target::Entity(target), ..
            } if *shooter == provider && *target == craft[0])).count();
        }
        assert!(markers > 0);
        let view = sim.view();
        assert_eq!(view.ammunition.resupply_target(provider, 0), Some(craft[0]));
        assert_eq!(view.ammunition.stores_for(craft[0]).unwrap()[2], [Fixed::from_int(3); 2]);
        for &id in &craft[1..] {
            assert_eq!(view.ammunition.stores_for(id).unwrap()[2], [Fixed::from_int(2), Fixed::from_int(3)]);
        }
        let mut restored = Sim::from_snapshot(&sim.snapshot(), Some(db)).unwrap();
        for _ in 0..TICK_HZ {
            assert_eq!(restored.step(&[]).events, sim.step(&[]).events);
        }
        assert_eq!(sim.view().ammunition.resupply_target(provider, 0), None);
    }

    /// A provider or the craft it supplies changes sides.
    #[test]
    fn a_unit_being_supplied_or_its_provider_changes_sides() {
        let (db, mut sim) = setup();
        let provider = sim.spawn_def(db.key("carrier").unwrap(), PlayerId(0), Vec3::ZERO, AHEAD).unwrap();
        let def = db.unit(db.key("fighter").unwrap()).unwrap();
        let craft = sim.spawn_def(def.key, PlayerId(0), at(0, 20, 40), AHEAD).unwrap();
        assert!(sim.weapons.ammunition.spend(sim.units.get(craft).unwrap(), def, [Fixed::ZERO, Fixed::ZERO, Fixed::ONE]));
        let supplied = |s: &Sim| s.view().ammunition.resupply_target(provider, 0) == Some(craft);
        crate::snapshot::hand_over::Scene { what: "resupply", units: &[provider, craft], state: &supplied, ticks: [30, 30], after: 3 }.hand_over(sim);
    }
}
