//! Shared UniBeam and UniTorpedo impact effects from the Fleet Ops 4 hook (static).

use serde::{Deserialize, Serialize};
use sta_content::{A2Effect, A2SpecialDef, ContentDb, Lookup, WeaponDef, def::{FleetCloak, FleetSpecial, FleetSpecialKind}};
use sta_core::{ContentKey, EntityId, Fixed, PlayerId, TICK_HZ, Tick, seconds_to_ticks};

use super::{Effect, Shot, Status as A2Status};
use crate::{Sim, SimEvent, command::{Subsystem, Target}, relations::Diplomacy, view::UnitFlags, world::{Entity, EntityKind}};

const DISABLE: [Subsystem; 5] = [Subsystem::Weapons, Subsystem::Engines, Subsystem::Shields, Subsystem::LifeSupport, Subsystem::Sensors];
const DRAIN: [u32; 4] = [7, 8, 9, 10];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum Status {
    Drain(u8),
    ExtraWeapon(ContentKey),
    Boarding(PlayerId),
    Spy(PlayerId),
    Repair,
    CloakControl,
    InitialCloak,
    CloakShield,
    Reveal,
    ExtraCooldown,
    Ramming(EntityId),
}

pub(super) fn valid(db: Option<&ContentDb>, weapon: ContentKey, status: Status) -> bool {
    let Some(db) = db.filter(|db| db.profile().has_fo_hook()) else { return false };
    let Some(w) = db.weapon(weapon) else { return false };
    if let Status::Spy(owner) = status {
        return owner.is_player() && matches!(w.a2_special.map(|rule| rule.effect),
            Some(A2Effect::FleetOps(FleetSpecial { kind: FleetSpecialKind::Sleeper { .. }, .. })));
    }
    if status == Status::Repair {
        return matches!(w.a2_special.map(|rule| rule.effect),
            Some(A2Effect::FleetOps(FleetSpecial { kind: FleetSpecialKind::Repair, .. })));
    }
    if status == Status::CloakControl {
        return matches!(w.a2_special.map(|rule| rule.effect),
            Some(A2Effect::FleetOps(FleetSpecial { kind: FleetSpecialKind::CloakControl(_), .. })));
    }
    if matches!(status, Status::InitialCloak | Status::CloakShield) { return w.fleet_cloak.is_some(); }
    if status == Status::Reveal { return w.fleet_cloak_reveal > 0; }
    if status == Status::ExtraCooldown { return crate::combat::weapons::attacks_units(w); }
    if matches!(status, Status::Ramming(_)) { return w.a2_special.is_some_and(|rule| rule.effect.is_ram()); }
    let Some(rule) = w.uni_ordnance.as_deref() else { return false };
    match status {
        Status::Drain(index) => rule.drain_rates.get(usize::from(index)).is_some_and(|&rate| rate > Fixed::ZERO),
        Status::ExtraWeapon(key) => rule.extra_weapon.as_deref().and_then(|name| db.key(name)) == Some(key)
            && db.weapon(key).is_some(),
        Status::Boarding(owner) => owner.is_player() && rule.boarding_rate > Fixed::ZERO,
        _ => false,
    }
}

impl super::Specials {
    pub(in crate::specials) fn fleet_cloak_control(&self, db: &ContentDb, target: EntityId) -> Option<FleetCloak> {
        let effect = self.a2.effects.iter().find(|e| e.target == target && e.status == A2Status::Fleet(Status::CloakControl))?;
        match db.weapon(effect.weapon)?.a2_special?.effect {
            A2Effect::FleetOps(FleetSpecial { kind: FleetSpecialKind::CloakControl(cloak), .. }) => Some(cloak),
            _ => None,
        }
    }

    pub(crate) fn fleet_cloak_reveals(&self, tick: Tick) -> impl Iterator<Item = EntityId> + '_ {
        self.a2.effects.iter().filter(move |e| e.status == A2Status::Fleet(Status::Reveal) && e.until > tick).map(|e| e.target)
    }

    pub(crate) fn fleet_extra_weapons(&self, target: EntityId, now: Tick) -> impl Iterator<Item = ContentKey> + '_ {
        self.a2.effects.iter().filter_map(move |e| match e.status {
            A2Status::Fleet(Status::ExtraWeapon(weapon)) if e.target == target && e.until > now => Some(weapon),
            _ => None,
        })
    }

    pub(crate) fn fleet_extra_ready(&self, target: EntityId, weapon: ContentKey, now: Tick) -> bool {
        !self.a2.effects.iter().any(|e| e.target == target && e.weapon == weapon && e.until > now
            && e.status == A2Status::Fleet(Status::ExtraCooldown))
    }

    pub(crate) fn fleet_cool_extra(&mut self, target: EntityId, weapon: ContentKey, until: Tick) {
        self.a2.record_effect(Effect { target, source: target, weapon, until, status: A2Status::Fleet(Status::ExtraCooldown) });
    }

    pub(crate) fn cancel_fleet_ram(&mut self, target: EntityId) {
        self.a2.effects.retain(|e| e.target != target || !matches!(e.status, A2Status::Fleet(Status::Ramming(_))));
    }

    pub(crate) fn has_fleet_ram(&self) -> bool {
        self.a2.effects.iter().any(|e| matches!(e.status, A2Status::Fleet(Status::Ramming(_))))
    }
}

fn for_target(table: &Lookup, name: &str) -> Fixed {
    table.iter().find(|(target, _)| target.trim_end_matches(".odf").eq_ignore_ascii_case(name))
        .map_or(table.base, |(_, value)| value)
}

impl Sim {
    pub(crate) fn register_fleet_cloak(&mut self, id: EntityId) {
        let Some(db) = self.content.as_deref().filter(|db| db.profile().has_fo_hook()) else { return };
        let Some(def) = self.units.get(id).and_then(|u| db.unit(u.def)) else { return };
        if let Some(w) = def.hardpoints.iter().filter_map(|hp| db.weapon(hp.weapon.key)).find(|w| w.fleet_cloak.is_some_and(|cloak| cloak.initial)) {
            self.specials.a2.record_effect(Effect { source: id, target: id, weapon: w.key,
                status: A2Status::Fleet(Status::InitialCloak), until: Tick::MAX });
        }
    }

    pub(crate) fn update_fleet_cloak(&mut self, db: &ContentDb) {
        if !db.profile().has_fo_hook() { return; }
        let initial: Vec<_> = self.specials.a2.effects.iter().copied().filter(|e| e.status == A2Status::Fleet(Status::InitialCloak)).collect();
        for effect in initial {
            let (Some(unit), Some(w)) = (self.units.get(effect.target), db.weapon(effect.weapon)) else { continue };
            let dip = Diplomacy::new(&self.players, &self.relations);
            if !unit.is_unfinished() && super::a1::researched_in_world(db, &self.units, dip, unit, w) {
                self.specials.a2.effects.retain(|e| *e != effect);
                if self.specials.cloak_state(effect.target).is_none() {
                    self.specials.cloak_one(db, &self.units, PlayerId::SCRIPT, effect.target, Some(true));
                }
            }
        }
        for unit in self.units.iter_mut() {
            let Some(super::super::CloakState::Engaging(_) | super::super::CloakState::Cloaked) = self.specials.cloak_state(unit.id) else { continue };
            let Some(def) = db.unit(unit.def) else { continue };
            let Some((w, base)) = def.hardpoints.iter().filter_map(|hp| db.weapon(hp.weapon.key))
                .find_map(|w| w.fleet_cloak.map(|cloak| (w, cloak))) else { continue };
            let disabled = self.specials.fleet_cloak_control(db, unit.id).map_or(base.disable_shields, |cloak| cloak.disable_shields);
            if disabled {
                unit.shields.now.fill(Fixed::ZERO);
                self.specials.a2.record_effect(Effect { source: unit.id, target: unit.id, weapon: w.key, status: A2Status::Fleet(Status::CloakShield),
                    until: self.clock.saturating_add(base.shield_delay.max(1)) });
            }
        }
    }

    pub(super) fn pay_fleet_special(&mut self, player: PlayerId, ability: FleetSpecial) -> bool {
        if ability.cost == [Fixed::ZERO; 4] && ability.crew_cost == Fixed::ZERO { return true; }
        let cost = self.economy.scaled_cost(player, &ability.cost);
        let Ok(mut stock): Result<[Fixed; 4], _> = self.economy.stock_of(player).try_into() else { return false };
        let crew = self.economy.crew_of(player).unwrap_or(Fixed::ZERO);
        if stock.iter().zip(&cost).any(|(available, cost)| available < cost) || crew < ability.crew_cost { return false; }
        for (available, cost) in stock.iter_mut().zip(cost) {
            *available = Fixed::from_bits(available.to_bits().saturating_sub(cost.to_bits()));
        }
        self.economy.set_stock(player, stock);
        if ability.crew_cost != Fixed::ZERO {
            self.economy.edit_team_crew(player, Fixed::from_bits(crew.to_bits().saturating_sub(ability.crew_cost.to_bits())));
        }
        true
    }

    pub(super) fn cast_fleet_special(&mut self, db: &ContentDb, caster: &Entity, weapon: &WeaponDef,
        rule: A2SpecialDef, kind: FleetSpecialKind, target: Target) {
        match kind {
            FleetSpecialKind::Sleeper { award_xp } => {
                if let Some(target) = self.fleet_spy_target(db, caster, false) {
                    self.specials.a2.record_effect(Effect { target, source: caster.id, weapon: weapon.key,
                        status: A2Status::Fleet(Status::Spy(caster.owner)), until: self.clock.saturating_add(rule.duration.max(1)) });
                    self.events.push(SimEvent::SpyPlanted { observer: caster.owner, at: self.units.get(target).expect("spy target").pos });
                    if award_xp { self.credit_rank_kill(target, caster.id); }
                }
            }
            FleetSpecialKind::Sabotage { probability, award_xp } => {
                if probability > self.fleet_roll() && let Some(target) = self.fleet_spy_target(db, caster, true) {
                    if rule.projectile {
                        if award_xp { self.credit_rank_kill(target, caster.id); }
                        self.specials.a2.shots.push(Shot { source: caster.id, owner: caster.owner, target, weapon: weapon.key,
                            at: caster.pos, expires: self.clock.saturating_add(rule.flight.max(1)) });
                    } else {
                        self.despawn(target, award_xp.then_some(caster.id));
                    }
                }
            }
            FleetSpecialKind::Ram { .. } => {
                if let Target::Entity(target) = target {
                    self.stop_order(caster.id);
                    self.specials.a2.record_effect(Effect { source: caster.id, target: caster.id, weapon: weapon.key,
                        status: A2Status::Fleet(Status::Ramming(target)), until: Tick::MAX });
                    self.set_target(caster.id, self.units.get(target).map(|unit| unit.pos));
                }
            }
            FleetSpecialKind::Detector { radius, shrink, color } => {
                self.events.extend(self.units.iter().filter(|u| u.hull[0] > Fixed::ZERO && u.flags.contains(UnitFlags::CLOAKED))
                    .map(|unit| SimEvent::CloakPing { owner: caster.owner, at: unit.pos, radius, shrink, color, ticks: rule.duration }));
            }
            FleetSpecialKind::Repair => {
                if rule.duration == 0 {
                    self.fleet_repair_effects(caster.id);
                } else {
                    self.specials.a2.record_effect(Effect { target: caster.id, source: caster.id, weapon: weapon.key,
                        status: A2Status::Fleet(Status::Repair), until: self.clock.saturating_add(rule.duration) });
                }
            }
            FleetSpecialKind::TerrainArtillery => {
                if let Target::Point(point) = target {
                    let distance = crate::combat::weapons::flat(caster.pos, point).1;
                    let per_tick = weapon.shot_speed / Fixed::from_int(TICK_HZ as i32);
                    let flight = if per_tick > Fixed::ZERO {
                        let (d, step) = (distance.to_bits().max(0) as u64, per_tick.to_bits() as u64);
                        d.div_ceil(step).max(1)
                    } else { 1 };
                    if rule.flight == 0 || flight <= rule.flight {
                        self.specials.a2.shots.push(Shot { source: caster.id, owner: caster.owner,
                            target: EntityId::NONE, weapon: weapon.key, at: point, expires: self.clock.saturating_add(flight) });
                    }
                }
            }
            FleetSpecialKind::CloakControl(control) => {
                let status = A2Status::Fleet(Status::CloakControl);
                let had = self.specials.a2.effects.iter().any(|e| e.target == caster.id && e.status == status && e.weapon == weapon.key);
                self.specials.a2.effects.retain(|e| e.target != caster.id || e.status != status);
                if !had {
                    self.specials.a2.record_effect(Effect { source: caster.id, target: caster.id, weapon: weapon.key, status, until: Tick::MAX });
                    if control.initial && self.specials.cloak_state(caster.id).is_none() {
                        self.specials.cloak_one(db, &self.units, caster.owner, caster.id, Some(true));
                    }
                }
            }
        }
    }

    fn fleet_roll(&mut self) -> Fixed {
        Fixed::from_bits((self.rng.next_u64() >> 32) as i64)
    }

    fn fleet_spy_target(&mut self, db: &ContentDb, caster: &Entity, sabotaging: bool) -> Option<EntityId> {
        let dip = Diplomacy::new(&self.players, &self.relations);
        let targets: Vec<_> = self.units.iter().filter(|u| u.kind == EntityKind::Craft && u.hull[0] > Fixed::ZERO
            && !u.is_unfinished() && !u.flags.contains(UnitFlags::DYING) && dip.is_enemy(caster.owner, u.owner)
            && db.unit(u.def).is_some_and(|def| !def.hidden && !def.invalid_as_target)
            && self.specials.a2.effects.iter().any(|effect| effect.target == u.id && effect.until > self.clock
                && effect.status == A2Status::Fleet(Status::Spy(caster.owner))) == sabotaging).map(|u| u.id).collect();
        if targets.is_empty() { return None; }
        Some(targets[(self.rng.next_u64() % targets.len() as u64) as usize])
    }

    pub(super) fn fleet_repair_effects(&mut self, target: EntityId) {
        self.specials.a2.effects.retain(|effect| effect.target != target || matches!(effect.status,
            A2Status::Disable(_) | A2Status::Destruct(_) | A2Status::Regenerate(_)
                | A2Status::Stock(super::stock::Status::Assimilated(_))));
        self.stop_order(target);
    }

    pub(super) fn impact_fleet_special(&mut self, _db: &ContentDb, weapon: &WeaponDef, shot: Shot, kind: FleetSpecialKind) {
        if matches!(kind, FleetSpecialKind::Sabotage { .. }) {
            if let Some(target) = self.units.get(shot.target) {
                self.events.push(SimEvent::Hit { target: target.id, by: shot.source, weapon: weapon.key,
                    facing: super::facing(target.heading, target.pos, shot.at), shield: Fixed::ZERO,
                    hull: weapon.damage.max(Fixed::ZERO), at: target.pos });
            }
            return;
        }
        let FleetSpecialKind::Ram { probability } = kind else { return };
        let Some(source) = self.units.get(shot.source).filter(|u| u.hull[0] > Fixed::ZERO).cloned() else { return };
        let Some(target) = self.units.get(shot.target).filter(|u| !u.flags.contains(UnitFlags::CLOAKED)).cloned() else { return };
        let hit = self.fleet_roll() < probability;
        let disable = |target, system, seconds: Tick| Effect { target, source: source.id, weapon: weapon.key,
            status: A2Status::Disable(system), until: self.clock.saturating_add(seconds * Tick::from(TICK_HZ)) };
        if target.kind == EntityKind::Craft {
            self.specials.a2.record_effect(disable(target.id, Subsystem::Engines, 10));
            let shift = if hit { Fixed::from_f64(0.6) } else { Fixed::from_f64(0.3) };
            if let Some(unit) = self.units.get_mut(target.id) {
                unit.heading = source.heading;
                unit.speed = source.speed * shift + target.speed * (Fixed::ONE - shift);
            }
        }
        if hit {
            self.events.push(SimEvent::Hit { target: target.id, by: source.id, weapon: weapon.key,
                facing: super::facing(target.heading, target.pos, source.pos), shield: Fixed::ZERO,
                hull: weapon.damage.max(Fixed::ZERO), at: target.pos });
            self.despawn(source.id, None);
        } else {
            self.specials.a2.record_effect(disable(source.id, Subsystem::Engines, 10));
            self.specials.a2.record_effect(disable(target.id, Subsystem::Shields, 4));
            if let Some(unit) = self.units.get_mut(source.id) { unit.speed = unit.speed * Fixed::from_f64(-0.3); }
            self.a2_lose_crew(source.id, source.crew.map_or(Fixed::ZERO, |c| c[0]));
        }
    }
    pub(crate) fn apply_uni_ordnance(&mut self, db: &ContentDb, from: usize) {
        if !db.profile().has_fo_hook() { return; }
        let hits: Vec<_> = self.events[from..].iter().filter_map(|event| match *event {
            SimEvent::Hit { by: source, target, weapon, .. } if db.weapon(weapon).is_some_and(|w|
                w.fleet_cloak_reveal > 0 || w.uni_ordnance.as_deref().is_some_and(|r| r.rolls > 0)) => Some((source, target, weapon)),
            _ => None,
        }).collect();
        for (source, target, weapon) in hits {
            let Some(ship) = self.units.get(target).filter(|u| {
                matches!(u.kind, EntityKind::Craft | EntityKind::Station) && u.hull[0] > Fixed::ZERO
                    && !u.flags.contains(UnitFlags::DYING) && !self.specials.phased(db, u)
                    && !self.specials.stasis(target, self.clock) && !self.specials.a2_invulnerable(target, self.clock)
            }) else { continue };
            let Some(name) = db.name(ship.def) else { continue };
            let w = db.weapon(weapon).expect("filtered ordnance hit");
            if w.fleet_cloak_reveal > 0 {
                self.specials.a2.record_effect(Effect { source, target, weapon, status: A2Status::Fleet(Status::Reveal),
                    until: self.clock.saturating_add(w.fleet_cloak_reveal) });
            }
            let Some(rule) = w.uni_ordnance.as_deref() else { continue };
            let chances = rule.effects.each_ref().map(|(chance, _)| for_target(chance, name).max(Fixed::ZERO));
            let mut counts = [0u16; 11];
            for _ in 0..rule.rolls {
                let roll = Fixed::from_bits((self.rng.next_u64() >> 32) as i64);
                let mut chance = Fixed::ZERO;
                for (index, &weight) in chances.iter().enumerate().filter(|(_, weight)| **weight > Fixed::ZERO) {
                    chance = chance + weight.min(Fixed::ONE);
                    if roll <= chance {
                        counts[index] += 1;
                        break;
                    }
                }
            }
            for (index, count) in counts.into_iter().enumerate().filter(|(_, count)| *count > 0) {
                let seconds = f64::from(for_target(&rule.effects[index].1, name).to_f32()) * f64::from(count);
                if seconds <= 0.0 { continue; }
                let ticks = seconds_to_ticks(seconds);
                let until = self.clock.saturating_add(ticks);
                let status = match index {
                    0..=4 => A2Status::Disable(DISABLE[index]),
                    5..=8 if rule.drain_rates[index - 5] > Fixed::ZERO => A2Status::Fleet(Status::Drain((index - 5) as u8)),
                    9 => {
                        let Some(key) = rule.extra_weapon.as_deref().and_then(|name| db.key(name)) else { continue };
                        if db.weapon(key).is_none() || db.unit(ship.def).is_none_or(|def| def.hardpoints.is_empty()) { continue; }
                        let status = A2Status::Fleet(Status::ExtraWeapon(key));
                        let full = db.unit(ship.def).is_some_and(|def| self.specials.assimilated(target).count() >= super::stock::extra_weapon_cap(def));
                        if let Some(prior) = self.specials.a2.effects.iter_mut().find(|e| e.target == target && e.status == status) {
                            prior.until = if rule.extra_timer_reset { until } else { prior.until.saturating_add(ticks) };
                            prior.source = source;
                            prior.weapon = weapon;
                            continue;
                        }
                        // The add routine adds only below the class's `maxExtraWeapons`.
                        if full { continue; }
                        status
                    }
                    10 if rule.boarding_rate > Fixed::ZERO => {
                        let Some(owner) = self.units.get(source).map(|u| u.owner).filter(|p| p.is_player()) else { continue };
                        A2Status::Fleet(Status::Boarding(owner))
                    }
                    _ => continue,
                };
                self.specials.a2.record_effect(Effect { source, target, weapon, status, until });
            }
        }
    }

    pub(super) fn step_fleet_effect(&mut self, db: &ContentDb, effect: Effect, status: Status) -> Option<PlayerId> {
        if let Status::Ramming(target) = status {
            return self.step_ram(db, effect, target);
        }
        let rule = db.weapon(effect.weapon)?.uni_ordnance.as_deref()?;
        let per_second = Fixed::from_int(TICK_HZ as i32);
        match status {
            Status::Drain(index) => {
                let index = usize::from(index);
                self.apply_drain(effect, DRAIN[index], rule.drain_rates[index] / per_second)
            }
            Status::Boarding(owner) => {
                let source = self.units.get(effect.source)?;
                let race = self.unit_race(effect.source).unwrap_or_default().to_owned();
                let strength = crate::combat::boarding::race_strength(db, &race)
                    * db.unit(source.def).map_or(Fixed::ONE, |def| def.transport.boarding_party_strength);
                let mut size = rule.boarding_rate / per_second;
                if rule.boarding_subtract {
                    size = size.min(source.crew.map_or(Fixed::ZERO, |c| c[0]));
                    self.a2_lose_crew(effect.source, size);
                }
                if size > Fixed::ZERO {
                    self.resolve_party(db, crate::combat::boarding::Party { arrive: self.clock, seq: 0, target: effect.target,
                        size, strength, race, team: owner, source: effect.source });
                }
                None
            }
            _ => None,
        }
    }

    fn step_ram(&mut self, db: &ContentDb, effect: Effect, target: EntityId) -> Option<PlayerId> {
        let w = db.weapon(effect.weapon)?;
        let ability = match w.a2_special?.effect { A2Effect::FleetOps(ability) => ability, _ => return None };
        let caster = self.units.get(effect.source)?.clone();
        let victim = self.units.get(target).filter(|unit| unit.hull[0] > Fixed::ZERO && !unit.flags.contains(UnitFlags::CLOAKED));
        let Some(victim) = victim else {
            self.stop_order(effect.source);
            return None;
        };
        let distance = crate::combat::weapons::flat(caster.pos, victim.pos).1;
        let radius = |unit: &Entity| db.unit(unit.def).map_or(Fixed::ZERO, |def| def.radius);
        if distance > (radius(&caster) + radius(victim)).max(Fixed::ONE) + Fixed::from_int(2) {
            self.set_target(effect.source, Some(victim.pos));
            return None;
        }
        let def = db.unit(caster.def)?;
        let mount = def.hardpoints.iter().position(|hp| hp.weapon.key == w.key).unwrap_or(0) as u8;
        let in_arc = !db.rules().custom_fire_arcs() || w.custom_arc.is_none_or(|arc| arc.allows(caster.heading, caster.pos, victim.pos));
        self.stop_order(effect.source);
        if !in_arc || !self.weapons.ammunition.spend(&caster, def, w.ammunition_cost) { return None; }
        self.events.push(SimEvent::Fired { shooter: caster.id, weapon: w.key, hardpoint: mount, target: Target::Entity(target) });
        self.impact_fleet_special(db, w, Shot { source: caster.id, owner: caster.owner, target,
            weapon: w.key, at: caster.pos, expires: self.clock }, ability.kind);
        (!self.units.contains(caster.id)).then_some(caster.owner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sta_content::Profile;
    use sta_content::{DefRef, Hardpoint, MapDef, UnitDef, WeaponKind, def::UniOrdnanceDef};
    use sta_core::{TeamId, Vec3};
    use std::sync::Arc;
    use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};

    #[test]
    fn uni_hit_rolls_extend_the_disable_and_survive_a_save() {
        let profile = Profile::FleetOps4;
        let mut weapon = WeaponDef::new("fixture_ray", "unibeam", WeaponKind::Beam);
        weapon.uni_ordnance = Some(Box::new(UniOrdnanceDef { damage_mode: 1, rolls: 2,
            effects: std::array::from_fn(|i| if i == 1 {
                (Lookup { base: Fixed::ONE, ..Default::default() }, Lookup { base: Fixed::from_int(2), ..Default::default() })
            } else { Default::default() }), drain_rates: [Fixed::ZERO; 4], extra_weapon: None,
            extra_timer_reset: true, boarding_rate: Fixed::ZERO, boarding_subtract: false }));
        let mut ship = UnitDef::new("fixture_scout", "craft");
        ship.hull = Fixed::from_int(100);
        ship.hardpoints.push(Hardpoint { weapon: DefRef::new("fixture_ray"), node: String::new(), arc: None });
        let db = Arc::new(ContentDb::builder().profile(profile).features(profile.features()).weapon(weapon).unit(ship).build().unwrap());
        let seat = |n| PlayerSetup { id: PlayerId(n), team: TeamId(n), race: "fixture".into(), control: Control::Human };
        let mut sim = Sim::from_setup(&GameSetup { seed: 3, map: Arc::new(MapDef::empty()), content: Arc::clone(&db),
            players: vec![seat(0), seat(1)], options: GameOptions::default() });
        let key = db.key("fixture_scout").unwrap();
        let source = sim.spawn_def(key, PlayerId(0), Vec3::ZERO, (Fixed::ZERO, Fixed::ONE)).unwrap();
        let target = sim.spawn_def(key, PlayerId(1), Vec3::ZERO, (Fixed::ZERO, Fixed::ONE)).unwrap();
        let from = sim.events.len();
        sim.events.push(SimEvent::Hit { target, by: source, weapon: db.key("fixture_ray").unwrap(), at: Vec3::ZERO,
            facing: 0, shield: Fixed::ZERO, hull: Fixed::ZERO });
        sim.apply_uni_ordnance(&db, from);
        let end = 4 * Tick::from(TICK_HZ);
        assert!(sim.specials.a2_held(target, Subsystem::Engines, end - 1));
        assert!(!sim.specials.a2_held(target, Subsystem::Engines, end));
        let resumed = Sim::from_snapshot(&sim.snapshot(), Some(db)).unwrap();
        assert_eq!(sim.digest(), resumed.digest());
        assert!(resumed.specials.a2_held(target, Subsystem::Engines, end - 1));
    }
}
