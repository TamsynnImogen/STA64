//! Legacy transwarp pairs, Galaxy separation and holographic impersonation.

use serde::{Deserialize, Serialize};
use sta_content::{A2Effect, A2SpecialDef, ContentDb, FederationWeaponDef, WeaponDef};
use sta_core::{ContentKey, EntityId, Fixed, PlayerId, TICK_HZ, Tick, Vec3};

use super::fusion::Fusion;
use super::{close_gap, weapon_at_with};
use crate::Sim;
use crate::command::Target;
use crate::event::SimEvent;
use crate::view::UnitFlags;
use crate::world::{Entities, Entity, EntityKind, NEUTRAL};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Federation {
    gates: Vec<Gate>,
    projections: Vec<Projection>,
    pub(super) fusions: Vec<Fusion>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
struct Gate {
    source: EntityId,
    slot: u8,
    owner: PlayerId,
    ends: [EntityId; 2],
    until: Tick,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
struct Projection {
    source: EntityId,
    slot: u8,
    owner: PlayerId,
    model: ContentKey,
    perceived: PlayerId,
    prior: PlayerId,
    /// The tick the projection runs out, once its weapon was switched off.
    #[serde(default)]
    lapses: Option<Tick>,
}

/// How long a hologram projection keeps running after its weapon is toggled off: half a second
/// (the weapon tops the projection's remaining time up to at least that while on, so the run-out
/// is at most that long; inferred from the executable, static, not measured; the projection then
/// ends at once, with no fade).
const HOLO_RUNOUT_TICKS: Tick = (TICK_HZ / 2) as Tick;

fn alive(u: &Entity) -> bool {
    u.hull[0] > Fixed::ZERO && !u.is_unfinished() && !u.flags.contains(UnitFlags::DYING)
}

fn can_sustain(u: &Entity, owner: PlayerId) -> bool {
    alive(u) && u.owner == owner && !u.flags.contains(UnitFlags::WEAPONS_OFF)
}

/// The craft a galaxy separation leaves in the ship's place, the `new` of its [`SimEvent::Replaced`]: the first part.
pub fn galaxy_separation_product(db: &ContentDb) -> Option<ContentKey> {
    craft_key(db, "fsaucer")
}

pub(super) fn craft_key(db: &ContentDb, name: &str) -> Option<ContentKey> {
    let key = db.key(name)?;
    db.unit(key).filter(|d| {
        EntityKind::of_def(d) == EntityKind::Craft && d.a1_officer_upgrade_gain.is_none()
    })?;
    Some(key)
}

fn offset(at: Vec3, heading: (Fixed, Fixed), distance: Fixed) -> Vec3 {
    Vec3 {
        x: at.x + heading.0 * distance,
        y: at.y,
        z: at.z + heading.1 * distance,
    }
}

impl Federation {
    pub(super) fn is_empty(&self) -> bool {
        self.gates.is_empty() && self.projections.is_empty() && self.fusions.is_empty()
    }

    /// Whether `id` takes part in a running fusion (the engine's fusing fleet).
    pub(crate) fn fusing(&self, id: EntityId) -> bool {
        self.fusions.iter().any(|f| f.has(id))
    }

    /// Whether `id` turns or closes in with its fusion, which then moves it in place of its engines.
    pub(crate) fn guides(&self, id: EntityId) -> bool {
        self.fusions.iter().any(|f| f.guides() && f.has(id))
    }

    /// `special`: the weapon in a unit's special slot and what it does.
    pub(super) fn valid(&self, tick: Tick, units: &Entities, db: Option<&ContentDb>, special: impl Fn(EntityId, u8) -> Option<(ContentKey, A2Effect)>) -> bool {
        let effect = |id, slot| special(id, slot).map(|(_, effect)| effect);
        self.gates.iter().all(|g| {
            g.until >= tick
                && g.ends[0] != g.ends[1]
                && !g.ends.contains(&g.source)
                && matches!(effect(g.source, g.slot), Some(A2Effect::TranswarpGate
                    | A2Effect::Stock(sta_content::stock_special::StockSpecial::TransientRift)))
                && g.ends.iter().all(|&id| {
                    units
                        .get(id)
                        .and_then(|u| db?.unit(u.def))
                        .is_some_and(|d| d.class.0 == "wormhole_obj")
                })
        }) && self.projections.iter().all(|p| {
            effect(p.source, p.slot) == Some(A2Effect::HoloGenerator)
                && p.lapses.is_none_or(|end| end <= tick.saturating_add(HOLO_RUNOUT_TICKS))
                && crate::perception::representable(p.perceived)
                && crate::perception::representable(p.prior)
                && db
                    .and_then(|d| d.unit(p.model))
                    .is_some_and(|d| EntityKind::of_def(d) == EntityKind::Craft)
        }) && self.fusions.iter().all(|f| f.valid(tick, units, db, |id, slot| special(id, slot).map(|(weapon, _)| weapon)))
    }

    pub(super) fn active(&self, tick: Tick) -> impl Iterator<Item = (EntityId, u8)> + '_ {
        self.gates
            .iter()
            .filter(move |g| g.until > tick)
            .map(|g| (g.source, g.slot))
            .chain(self.projections.iter().filter(|p| p.lapses.is_none()).map(|p| (p.source, p.slot)))
            .chain(self.fusions.iter().flat_map(Fusion::slots))
    }

    /// Test hook: push the end of every running-out projection `by` ticks later.
    #[cfg(test)]
    pub(super) fn stretch_run_out(&mut self, by: Tick) {
        for p in &mut self.projections {
            p.lapses = p.lapses.map(|end| end.saturating_add(by));
        }
    }

    /// Whether `id` runs a hologram projection from its special in `slot`.
    pub(super) fn projects(&self, id: EntityId, slot: u8) -> bool {
        self.projections.iter().any(|p| (p.source, p.slot) == (id, slot) && p.lapses.is_none())
    }

    /// Whether `id` holds a gate open from its special in `slot`.
    pub(super) fn holds_gate(&self, id: EntityId, slot: u8) -> bool {
        self.gates.iter().any(|g| (g.source, g.slot) == (id, slot))
    }

    pub(crate) fn gate_ends(&self) -> impl Iterator<Item = EntityId> + '_ {
        self.gates.iter().flat_map(|g| g.ends)
    }

    pub(crate) fn gate_pairs(&self, tick: Tick) -> impl Iterator<Item = (EntityId, EntityId)> + '_ {
        self.gates
            .iter()
            .filter(move |g| g.until > tick)
            .flat_map(|g| [(g.ends[0], g.ends[1]), (g.ends[1], g.ends[0])])
    }

    /// The live gates as `(source, slot, [entry, exit])`.
    pub(super) fn gate_sources(&self, tick: Tick) -> impl Iterator<Item = (EntityId, u8, [EntityId; 2])> + '_ {
        self.gates.iter().filter(move |gate| gate.until > tick)
            .map(|gate| (gate.source, gate.slot, gate.ends))
    }

    pub(crate) fn projections(&self) -> Vec<(EntityId, ContentKey, PlayerId)> {
        let mut rows: Vec<_> = self
            .projections
            .iter()
            .map(|p| (p.source, p.model, p.perceived))
            .collect();
        rows.sort_unstable_by_key(|r| r.0);
        rows
    }
}

impl Sim {
    pub(crate) fn remove_federation_entity(&mut self, id: EntityId) {
        let state = &mut self.specials.a2.federation;
        state.projections.retain(|p| p.source != id);
        let removed_gates: Vec<_> = state
            .gates
            .extract_if(.., |g| g.source == id || g.ends.contains(&id))
            .collect();
        // What is left of its fusion may be too little: `step_fusions` sees.
        for fusion in &mut state.fusions {
            fusion.drop_ship(id);
        }
        for gate in removed_gates {
            for end in gate.ends {
                if end != id {
                    self.retire(end);
                }
            }
        }
    }

    /// Closes the gate and ends the projection `id` runs from its special in slot `gone`, and takes it out of
    /// its fusion; those of later slots move along.
    pub(super) fn vacate_federation_slot(&mut self, id: EntityId, gone: u8) {
        let state = &mut self.specials.a2.federation;
        let gates: Vec<_> = state.gates.extract_if(.., |g| g.source == id && !close_gap(&mut g.slot, gone)).collect();
        let projections: Vec<_> = state.projections.extract_if(.., |p| p.source == id && !close_gap(&mut p.slot, gone)).collect();
        for fusion in &mut state.fusions {
            fusion.vacate_slot(id, gone);
        }
        for end in gates.into_iter().flat_map(|gate| gate.ends) {
            self.retire(end);
        }
        for projection in projections {
            self.clear_projection(projection);
        }
    }

    pub(super) fn cancel_federation(
        &mut self,
        id: EntityId,
        slot: u8,
        target: Target,
    ) -> Option<bool> {
        let state = &mut self.specials.a2.federation;
        if let Some(i) = state
            .gates
            .iter()
            .position(|g| (g.source, g.slot) == (id, slot))
        {
            if target != Target::None {
                return Some(false);
            }
            let gate = state.gates.remove(i);
            for end in gate.ends {
                self.retire(end);
            }
            return Some(true);
        }
        if let Some(i) = state
            .projections
            .iter()
            .position(|p| (p.source, p.slot) == (id, slot) && p.lapses.is_none())
        {
            if target != Target::None {
                return Some(false);
            }
            state.projections[i].lapses = Some(self.clock.saturating_add(HOLO_RUNOUT_TICKS));
            return Some(true);
        }
        if let Some(i) = state.fusions.iter().position(|f| f.slots().any(|at| at == (id, slot))) {
            if target != Target::None {
                return Some(false);
            }
            let fusion = state.fusions.remove(i);
            if let Some(db) = self.content.clone() {
                self.call_off(&db, fusion);
            }
            return Some(true);
        }
        None
    }

    pub(super) fn activate_federation(
        &mut self,
        db: &ContentDb,
        source: &Entity,
        weapon: &WeaponDef,
        rule: A2SpecialDef,
        slot: u8,
        target: Target,
    ) -> Option<bool> {
        let accepted =
            match rule.effect {
                A2Effect::TranswarpGate | A2Effect::Stock(sta_content::stock_special::StockSpecial::TransientRift) => {
                    let (Some(FederationWeaponDef::Gate { portal, .. }), Target::Point(at)) =
                        (&weapon.federation, target)
                    else {
                        return Some(false);
                    };
                    let Some(gate) = db.key(portal).and_then(|k| db.unit(k)).filter(|d| {
                        d.class.0 == "wormhole_obj" && d.a1_officer_upgrade_gain.is_none()
                    }) else {
                        return Some(false);
                    };
                    let (hx, hz) = source.heading;
                    let entry = db
                        .unit(source.def)
                        .and_then(|d| d.transwarp_gate.as_ref())
                        .map_or_else(
                            || {
                                offset(
                                    source.pos,
                                    source.heading,
                                    self.body_radius(source.def) + Fixed::from_int(45),
                                )
                            },
                            |point| Vec3 {
                                x: source.pos.x + hz * point.offset.0 + hx * point.offset.1,
                                y: source.pos.y + point.height,
                                z: source.pos.z - hx * point.offset.0 + hz * point.offset.1,
                            },
                        );
                    let entry = self.bound_federation_point(entry);
                    if super::a1::in_range(entry, at, Fixed::from_int(10)) {
                        return Some(false);
                    }
                    let exit = Vec3 {
                        y: gate.stats.distance_below_grid.map_or(at.y, |depth| -depth),
                        ..at
                    };
                    let first = self
                        .spawn_unqueued_def(gate.key, NEUTRAL, entry, source.heading)
                        .expect("validated gate");
                    let second = self
                        .spawn_unqueued_def(gate.key, NEUTRAL, exit, source.heading)
                        .expect("validated gate");
                    self.specials.a2.federation.gates.push(Gate {
                        source: source.id,
                        owner: source.owner,
                        slot,
                        ends: [first, second],
                        until: self.clock.saturating_add(rule.duration.max(1)),
                    });
                    if rule.effect != A2Effect::TranswarpGate {
                        self.apply_movement(source.owner, &crate::command::Order::move_to(vec![source.id], entry, false));
                    }
                    true
                }
                A2Effect::HoloGenerator => {
                    let Target::Entity(id) = target else {
                        return Some(false);
                    };
                    let projections = &mut self.specials.a2.federation.projections;
                    if projections.iter().any(|p| p.source == source.id && p.lapses.is_none()) {
                        return Some(false);
                    }
                    // A projection still running out is taken over: no gap.
                    if let Some(i) = projections.iter().position(|p| p.source == source.id) {
                        let old = projections.remove(i);
                        self.clear_projection(old);
                    }
                    let Some(copied) = self.units.get(id).cloned() else {
                        return Some(false);
                    };
                    let prior = self.perceived_owner(source.id).unwrap_or(source.owner);
                    if !self.set_perceived_owner(source.id, copied.owner) {
                        return Some(false);
                    }
                    self.specials.a2.federation.projections.push(Projection {
                        source: source.id,
                        slot,
                        owner: source.owner,
                        model: copied.def,
                        perceived: copied.owner,
                        prior,
                        lapses: None,
                    });
                    true
                }
                A2Effect::GalaxySeparate => self.separate_galaxy(db, source),
                _ => return None,
            };
        Some(accepted)
    }

    pub(super) fn bound_federation_point(&self, at: Vec3) -> Vec3 {
        self.bounds.map_or(at, |(min, max)| Vec3 {
            x: at.x.clamp(min.x, max.x),
            y: at.y,
            z: at.z.clamp(min.z, max.z),
        })
    }

    fn separate_galaxy(&mut self, db: &ContentDb, source: &Entity) -> bool {
        let (Some(saucer), Some(bridge)) = (galaxy_separation_product(db), craft_key(db, "fbbridge"))
        else {
            return false;
        };
        if source.kind != EntityKind::Craft {
            return false;
        }
        let side = (source.heading.1, -source.heading.0);
        let distance = (self.body_radius(saucer) + self.body_radius(bridge)) / Fixed::from_int(2)
            + Fixed::from_int(5);
        let first = self.replace_galaxy_part(
            db,
            saucer,
            source,
            self.bound_federation_point(offset(source.pos, side, distance)),
        );
        let second = self.replace_galaxy_part(
            db,
            bridge,
            source,
            self.bound_federation_point(offset(source.pos, side, -distance)),
        );
        self.weapons.retarget_replacement_shots(db, &self.units, source.id, first);
        self.retire(source.id);
        self.events.push(SimEvent::Transformed {
            old: vec![source.id],
            new: vec![first, second],
            how: sta_content::def::LogOrigin::Separated,
        });
        self.events.push(SimEvent::Replaced {
            old: source.id,
            new: first,
            select: true,
        });
        true
    }

    fn replace_galaxy_part(
        &mut self,
        db: &ContentDb,
        key: ContentKey,
        source: &Entity,
        at: Vec3,
    ) -> EntityId {
        let ratio = |now: Fixed, max: Fixed| {
            if max > Fixed::ZERO {
                (now / max).clamp(Fixed::ZERO, Fixed::ONE)
            } else {
                Fixed::ONE
            }
        };
        let id = self
            .spawn_unqueued_def(key, source.owner, at, source.heading)
            .expect("validated Galaxy class");
        self.autonomy.copy_to(source.id, id);
        self.edit_alert(id, self.alert_of(source.id));
        let u = self.units.get_mut(id).expect("spawned Galaxy class");
        u.hull[0] = u.hull[1] * ratio(source.hull[0], source.hull[1]);
        let faces = if u.shields.directional { 4 } else { 1 };
        for face in 0..faces {
            u.shields.now[face] = u.shields.max * ratio(source.shields.view()[face][0], source.shields.max);
        }
        if let Some(crew) = &mut u.crew {
            crew[0] = crew[1] * source.crew.map_or(Fixed::ONE, |c| ratio(c[0], c[1]));
        }
        if let Some(pool) = db.unit(key).and_then(crate::specials::energy_def) {
            let max = db.unit(source.def).map_or(Fixed::ZERO, |d| self.specials.max_energy(source.id, d));
            let energy = pool.max * ratio(self.specials.energy_of(source.id).unwrap_or(max), max);
            self.specials.set_energy(&self.units, db, id, energy);
        }
        // Both halves take the ship's name (read from the executable, static).
        let name = self.carried_craft_name(source.id).unwrap_or_default();
        self.set_craft_name(id, &name);
        id
    }

    pub(super) fn step_federation(&mut self, db: &ContentDb) {
        for gate in std::mem::take(&mut self.specials.a2.federation.gates) {
            if gate.until > self.clock
                && self
                    .units
                    .get(gate.source)
                    .is_some_and(|u| can_sustain(u, gate.owner))
                && gate.ends.iter().all(|&id| self.units.contains(id))
                && self.pay_gate_drain(db, gate)
            {
                self.specials.a2.federation.gates.push(gate);
            } else {
                for end in gate.ends {
                    self.retire(end);
                }
            }
        }
        for projection in std::mem::take(&mut self.specials.a2.federation.projections) {
            if self
                .units
                .get(projection.source)
                .is_some_and(|u| can_sustain(u, projection.owner))
                && !self.specials.a2_held(
                    projection.source,
                    crate::command::Subsystem::Weapons,
                    self.clock,
                )
                && self.perceived_owner(projection.source) == Some(projection.perceived)
                && projection.lapses.is_none_or(|end| end > self.clock)
            {
                self.specials.a2.federation.projections.push(projection);
            } else {
                self.clear_projection(projection);
            }
        }
        self.step_fusions(db);
    }

    /// An Armada I or Armada II family gate costs its `drain` a second of special energy while it is open
    /// and closes on the first tick the pool cannot pay it (read from the executable, static).
    fn pay_gate_drain(&mut self, db: &ContentDb, gate: Gate) -> bool {
        let drain = self.units.get(gate.source)
            .and_then(|u| db.unit(u.def))
            .and_then(|def| weapon_at_with(db, def, gate.slot, self.specials.assimilated(gate.source)))
            .and_then(|(_, w, _)| match &w.federation {
                Some(FederationWeaponDef::Gate { drain, .. }) => Some(*drain),
                _ => None,
            })
            .unwrap_or(Fixed::ZERO);
        if drain <= Fixed::ZERO {
            return true;
        }
        let cost = drain / Fixed::from_int(TICK_HZ as i32);
        match self.specials.energy_mut(gate.source) {
            Some(pool) if *pool >= cost => {
                *pool = *pool - cost;
                true
            }
            _ => false,
        }
    }

    fn clear_projection(&mut self, projection: Projection) {
        if self.perceived_owner(projection.source) == Some(projection.perceived) {
            self.set_perceived_owner(projection.source, projection.prior);
        }
    }
}
