//! Shared UniBeam and UniTorpedo impact effects from the Fleet Ops 4 hook (static).

use serde::{Deserialize, Serialize};
use sta_content::{A2Effect, A2SpecialDef, ContentDb, Lookup, UnitDef, WeaponDef, def::{FleetCloak, FleetSpecial, FleetSpecialKind}};
use sta_content::weapon::OrdnanceEffect;
use sta_core::{ContentKey, EntityId, Fixed, PlayerId, TICK_HZ, Tick, seconds_to_ticks};

use super::super::hook_rules;
use super::{Effect, Shot, Status as A2Status};
use crate::combat::weapons::CannonProgress;
use crate::production::{afford::{Shortfall, start_shortfall}, rules::{PriceTest, taken}};
use crate::{Sim, SimEvent, command::{Subsystem, Target}, view::UnitFlags, world::{Entity, EntityKind}};

const DISABLE: [Subsystem; 5] = [Subsystem::Weapons, Subsystem::Engines, Subsystem::Shields, Subsystem::LifeSupport, Subsystem::Sensors];
const DRAIN: [u32; 4] = [7, 8, 9, 10];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum Status {
    /// One hit's drain of system `DRAIN[index]`: the engine's timed drain takes `drain*Rate` as
    /// the total over the effect's time and drains `per_second` = rate / time (read from the
    /// executable, static). Each hit runs its own drain, so overlapping drains add up.
    Drain { index: u8, per_second: Fixed },
    ExtraWeapon(ContentKey),
    /// One boarding party of `size` crew for `team`: it acts once, when the effect's time runs
    /// out (the hooks build the engine's boarding party, a timed effect; acting at expiry is
    /// inferred from its timer base class, not traced further).
    Boarding { team: PlayerId, size: Fixed },
    Spy(PlayerId),
    Repair,
    CloakControl,
    InitialCloak,
    /// A cloak detector's shot by this team: the team and its confirmed allies see the craft fully cloaked too, where
    /// the team's own sensors cover it (read from the hooks, static).
    Reveal(PlayerId),
    ExtraCooldown,
    Ramming(EntityId),
    /// A `resourceweapon` with `oneTimeMode` on hardpoint `.0` that has made its one grant.
    ResourceGranted(u8),
    /// A button (toggled) `resourceweapon`, special `.0` of its carrier (the `Order::Special`
    /// slot), that is switched on.
    ResourceOn(u8),
    /// The granted regeneration the effect's weapon names is switched on (it runs beside its grant).
    GrantRunning,
    /// The place of the granted cannon the effect's weapon names in its numbered delay cycle (it runs beside its
    /// grant).
    GrantCycle(CannonProgress),
}

impl Status {
    /// State of a granted weapon that ends with its grant.
    fn of_grant(self) -> bool {
        matches!(self, Status::GrantRunning | Status::GrantCycle(_))
    }
}

pub(super) fn valid(db: Option<&ContentDb>, weapon: ContentKey, status: Status) -> bool {
    if let Status::ResourceGranted(_) = status {
        return db.and_then(|db| db.weapon(weapon)).and_then(|w| w.resource.as_ref()).is_some_and(|r| r.one_time);
    }
    if let Status::ResourceOn(_) = status {
        return db.and_then(|db| db.weapon(weapon)).is_some_and(|w| w.resource.is_some());
    }
    let Some(db) = db.filter(|db| hook_rules::has_the_hooks_weapons(db.profile())) else { return false };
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
    if status == Status::InitialCloak { return w.fleet_cloak.is_some(); }
    if let Status::Reveal(team) = status {
        return team.is_player() && matches!(w.ordnance_effect, Some(OrdnanceEffect::RevealCloak { .. }));
    }
    if status == Status::GrantRunning { return w.unordered_regeneration.is_some(); }
    if let Status::GrantCycle(progress) = status { return progress.fits(db, w); }
    if status == Status::ExtraCooldown { return crate::combat::weapons::attacks_units(w); }
    // Added by a mission script: the effect names the weapon itself ([`Sim::edit_add_weapon`]).
    if status == Status::ExtraWeapon(weapon) { return true; }
    if matches!(status, Status::Ramming(_)) { return w.a2_special.is_some_and(|rule| rule.effect.is_ram()); }
    let Some(rule) = w.uni_ordnance.as_deref() else { return false };
    match status {
        Status::Drain { index, per_second } => per_second != Fixed::ZERO
            && rule.drain_rates.get(usize::from(index)).is_some_and(|&rate| rate != Fixed::ZERO),
        Status::ExtraWeapon(key) => rule.extra_weapon.as_deref().and_then(|name| db.key(name)) == Some(key)
            && db.weapon(key).is_some(),
        Status::Boarding { team, size } => team.is_player() && size > Fixed::ZERO && rule.boarding_rate > Fixed::ZERO,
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

    /// The craft cloak detectors have marked, each with the team that did.
    pub(crate) fn fleet_cloak_reveals(&self, tick: Tick) -> impl Iterator<Item = (EntityId, PlayerId)> + '_ {
        self.a2.effects.iter().filter_map(move |e| match e.status {
            A2Status::Fleet(Status::Reveal(team)) if e.until > tick => Some((e.target, team)),
            _ => None,
        })
    }

    /// `team`'s cloak detector, the shot of `source`, has reached `target`.
    pub(in crate::specials) fn reveal_cloak(&mut self, target: EntityId, source: EntityId, team: PlayerId, weapon: ContentKey, until: Tick) {
        self.a2.record_effect(Effect { source, target, weapon, status: A2Status::Fleet(Status::Reveal(team)), until });
    }

    pub(crate) fn fleet_extra_weapons(&self, target: EntityId, now: Tick) -> impl Iterator<Item = ContentKey> + '_ {
        self.a2.effects.iter().filter_map(move |e| match e.status {
            A2Status::Fleet(Status::ExtraWeapon(weapon)) if e.target == target && e.until > now => Some(weapon),
            _ => None,
        })
    }

    /// The effects a Fleet Operations hook's effect bar can show, per unit in the order cast: running extra-weapon
    /// grants, line-of-sight effects (the two spying specials') and slowing-field slows, each with the
    /// weapon class that cast it (read from the hooks, static). Nothing in a game without the bar.
    pub(crate) fn effect_bar_rows(&self, db: &ContentDb, now: Tick) -> Vec<crate::view::EffectBarRow> {
        use crate::view::{EffectBarKind, EffectBarRow};
        if !hook_rules::has_an_effect_bar(db.profile()) {
            return Vec::new();
        }
        let mut rows: Vec<EffectBarRow> = self.a2.effects.iter().filter(|e| e.until > now).filter_map(|e| {
            let (kind, ticks_left) = match e.status {
                _ if added_by_script(e) => return None,
                A2Status::Fleet(Status::ExtraWeapon(granted)) => (EffectBarKind::ExtraWeapon { granted }, Some(e.until - now)),
                A2Status::Fleet(Status::Spy(_)) => (EffectBarKind::LineOfSight, Some(e.until - now)),
                A2Status::Stock(super::stock::Status::Intel { .. })
                    if db.weapon(e.weapon).is_some_and(|w| matches!(w.a2_special.map(|r| r.effect), Some(A2Effect::Stock(sta_content::stock_special::StockSpecial::RomulanSpy)))) =>
                {
                    (EffectBarKind::LineOfSight, Some(e.until - now))
                }
                A2Status::Stock(super::stock::Status::Slow(_)) => (EffectBarKind::Slow, None),
                _ => return None,
            };
            Some(EffectBarRow { unit: e.target, kind, caster: e.weapon, ticks_left })
        }).collect();
        rows.sort_by_key(|r| r.unit);
        rows
    }

    /// `transferExtraWeapons`: recreate `from`'s running extra-weapon effects on `to`, each with
    /// the time it has left (the hooks build each copy with the old effect's remaining time; read
    /// from the hooks, static). One whose weapon class `to`, of the class `def`, is built with is left
    /// out: the add routine never adds a class that is aboard (read from the executable, static). A weapon a
    /// mission script added is no effect, so it stays behind (inferred).
    pub(crate) fn copy_fleet_extra_weapons(&mut self, from: EntityId, to: EntityId, def: &UnitDef, now: Tick) {
        let copies: Vec<Effect> = self.a2.effects.iter()
            .filter(|e| e.target == from && e.until > now && !added_by_script(e) && matches!(e.status, A2Status::Fleet(Status::ExtraWeapon(key)) if !built_with(def, key)))
            .map(|e| Effect { target: to, ..*e })
            .collect();
        for effect in copies {
            self.a2.record_effect(effect);
        }
    }

    #[cfg(test)]
    pub(crate) fn add_fleet_extra_weapon(&mut self, target: EntityId, weapon: ContentKey, until: Tick) {
        self.add_fleet_extra_weapon_by(target, weapon, weapon, until);
    }

    /// The grant of `weapon` by the ordnance of `giver`; a match can only be loaded with one that names it.
    #[cfg(test)]
    pub(crate) fn add_fleet_extra_weapon_by(&mut self, target: EntityId, giver: ContentKey, weapon: ContentKey, until: Tick) {
        self.a2.record_effect(Effect { target, source: target, weapon: giver, until, status: A2Status::Fleet(Status::ExtraWeapon(weapon)) });
    }

    pub(crate) fn fleet_extra_ready(&self, target: EntityId, weapon: ContentKey, now: Tick) -> bool {
        !self.a2.effects.iter().any(|e| e.target == target && e.weapon == weapon && e.until > now
            && e.status == A2Status::Fleet(Status::ExtraCooldown))
    }

    pub(crate) fn fleet_cool_extra(&mut self, target: EntityId, weapon: ContentKey, until: Tick) {
        self.a2.record_effect(Effect { target, source: target, weapon, until, status: A2Status::Fleet(Status::ExtraCooldown) });
    }

    /// The place of the granted `weapon` in its numbered delay cycle; `None` before its first shot.
    pub(crate) fn granted_cycle(&self, target: EntityId, weapon: ContentKey) -> Option<CannonProgress> {
        self.a2.effects.iter().filter(|e| e.target == target && e.weapon == weapon).find_map(|e| match e.status {
            A2Status::Fleet(Status::GrantCycle(progress)) => Some(progress),
            _ => None,
        })
    }

    pub(crate) fn set_granted_cycle(&mut self, target: EntityId, weapon: ContentKey, progress: CannonProgress) {
        let status = A2Status::Fleet(Status::GrantCycle(progress));
        if let Some(row) = self.a2.effects.iter_mut()
            .find(|e| e.target == target && e.weapon == weapon && matches!(e.status, A2Status::Fleet(Status::GrantCycle(_))))
        {
            row.status = status;
            return;
        }
        let grant = self.a2.effects.iter().find(|e| e.target == target && e.status == A2Status::Fleet(Status::ExtraWeapon(weapon)));
        if let Some(until) = grant.map(|e| e.until) {
            self.a2.effects.push(Effect { target, source: target, weapon, until, status });
        }
    }

    pub(crate) fn cancel_fleet_ram(&mut self, target: EntityId) {
        self.a2.effects.retain(|e| e.target != target || !matches!(e.status, A2Status::Fleet(Status::Ramming(_))));
    }

    /// Whether the `oneTimeMode` resource weapon on `unit`'s hardpoint `slot` has made its grant.
    pub(crate) fn resource_granted(&self, unit: EntityId, weapon: ContentKey, slot: u8) -> bool {
        self.a2.effects.iter().any(|e| e.target == unit && e.weapon == weapon
            && e.status == A2Status::Fleet(Status::ResourceGranted(slot)))
    }

    pub(crate) fn mark_resource_granted(&mut self, unit: EntityId, weapon: ContentKey, slot: u8) {
        self.a2.record_effect(Effect { target: unit, source: unit, weapon, until: Tick::MAX,
            status: A2Status::Fleet(Status::ResourceGranted(slot)) });
    }

    /// Whether the button `resourceweapon` that is `unit`'s special `slot` is switched on.
    pub(crate) fn resource_on(&self, unit: EntityId, weapon: ContentKey, slot: u8) -> bool {
        self.a2.effects.iter().any(|e| e.target == unit && e.weapon == weapon
            && e.status == A2Status::Fleet(Status::ResourceOn(slot)))
    }

    /// Switch the button `resourceweapon` that is `unit`'s special `slot` on or off.
    pub(crate) fn set_resource_on(&mut self, unit: EntityId, weapon: ContentKey, slot: u8, on: bool) {
        let status = A2Status::Fleet(Status::ResourceOn(slot));
        if on {
            self.a2.record_effect(Effect { target: unit, source: unit, weapon, until: Tick::MAX, status });
        } else {
            self.a2.effects.retain(|e| !(e.target == unit && e.weapon == weapon && e.status == status));
        }
    }

    /// Whether `id` is on a ram's run.
    pub(crate) fn is_ramming(&self, id: EntityId) -> bool {
        self.a2.effects.iter().any(|e| e.source == id && matches!(e.status, A2Status::Fleet(Status::Ramming(_))))
    }

    pub(crate) fn has_fleet_ram(&self) -> bool {
        self.a2.effects.iter().any(|e| matches!(e.status, A2Status::Fleet(Status::Ramming(_))))
    }
}

/// Whether a mission script added this weapon ([`Sim::edit_add_weapon`]): it stays as long as its craft.
fn added_by_script(e: &Effect) -> bool {
    matches!(e.status, A2Status::Fleet(Status::ExtraWeapon(_))) && e.until == Tick::MAX
}

/// Whether the class `def` carries a weapon of the class `weapon`.
fn built_with(def: &UnitDef, weapon: ContentKey) -> bool {
    def.hardpoints.iter().any(|hp| hp.weapon.key == weapon)
}

fn for_target(table: &Lookup, name: &str) -> Fixed {
    table.iter().find(|(target, _)| target.trim_end_matches(".odf").eq_ignore_ascii_case(name))
        .map_or(table.base, |(_, value)| value)
}

impl Sim {
    pub(crate) fn register_fleet_cloak(&mut self, id: EntityId) {
        let Some(db) = self.content.as_deref().filter(|db| hook_rules::has_the_hooks_weapons(db.profile())) else { return };
        let Some(def) = self.units.get(id).and_then(|u| db.unit(u.def)) else { return };
        if let Some(w) = def.hardpoints.iter().filter_map(|hp| db.weapon(hp.weapon.key)).find(|w| w.fleet_cloak.is_some_and(|cloak| cloak.initial)) {
            self.specials.a2.record_effect(Effect { source: id, target: id, weapon: w.key,
                status: A2Status::Fleet(Status::InitialCloak), until: Tick::MAX });
        }
    }

    /// The Fleet Operations cloaks that start by themselves (`initialCloak`), once their craft is finished and the device
    /// researched.
    pub(crate) fn start_initial_cloaks(&mut self, db: &ContentDb) {
        if !hook_rules::has_the_hooks_weapons(db.profile()) { return; }
        let initial: Vec<_> = self.specials.a2.effects.iter().copied().filter(|e| e.status == A2Status::Fleet(Status::InitialCloak)).collect();
        for effect in initial {
            let (Some(unit), Some(w)) = (self.units.get(effect.target), db.weapon(effect.weapon)) else { continue };
            let dip = self.diplomacy();
            if !unit.is_unfinished() && super::a1::researched_in_world(db, &self.units, dip, unit, w) {
                self.specials.a2.effects.retain(|e| *e != effect);
                if self.specials.cloak_state(effect.target).is_none() {
                    self.specials.cloak_one(db, &self.units, PlayerId::SCRIPT, effect.target, Some(true));
                }
            }
        }
    }

    /// The craft whose Fleet Operations cloak takes the shields down on this tick, and the device's
    /// `decloakShieldDelay`. The cloak does so while it engages and while it is on, not while it lifts.
    pub(crate) fn fleet_cloaks_without_shields(&self, db: &ContentDb) -> Vec<(EntityId, Tick)> {
        if self.specials.cloak_is_empty() { return Vec::new(); }
        self.units.iter().filter_map(|unit| {
            let (super::super::CloakState::Engaging(_) | super::super::CloakState::Cloaked) = self.specials.cloak_state(unit.id)? else { return None };
            let base = db.unit(unit.def)?.hardpoints.iter().filter_map(|hp| db.weapon(hp.weapon.key)).find_map(|w| w.fleet_cloak)?;
            let control = self.specials.fleet_cloak_control(db, unit.id).unwrap_or(base);
            control.disable_shields.then_some((unit.id, base.shield_delay))
        }).collect()
    }

    /// Takes what an activation costs, or names the first thing the team lacks and takes nothing. The hooks' refusal
    /// says that lack's advisor line (read from the hooks, static); its test order is taken to be the build start's.
    pub(super) fn pay_fleet_special(&mut self, db: &ContentDb, player: PlayerId, ability: FleetSpecial) -> Result<(), Shortfall> {
        if ability.cost == [Fixed::ZERO; 4] && ability.crew_cost == Fixed::ZERO { return Ok(()); }
        let cost = self.economy.weapon_cost(player, &ability.cost);
        let Ok(mut stock): Result<[Fixed; 4], _> = self.economy.stock_of(player).try_into() else { return Err(Shortfall::Resource(0)) };
        let crew = self.economy.crew_of(player).unwrap_or(Fixed::ZERO);
        if let Some(lack) = start_shortfall(PriceTest::of_weapon(db.profile()), &stock, &cost, false, crew < ability.crew_cost) { return Err(lack); }
        for (available, cost) in stock.iter_mut().zip(cost) {
            *available = Fixed::from_bits(available.to_bits().saturating_sub(taken(*available, cost).to_bits()));
        }
        self.economy.set_stock(player, stock);
        if ability.crew_cost != Fixed::ZERO {
            self.economy.edit_team_crew(player, Fixed::from_bits(crew.to_bits().saturating_sub(ability.crew_cost.to_bits())));
        }
        Ok(())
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
                            at: caster.pos, expires: self.clock.saturating_add(rule.flight.max(1)), aim: EntityId::NONE });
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
                            target: EntityId::NONE, weapon: weapon.key, at: point, expires: self.clock.saturating_add(flight), aim: EntityId::NONE });
                        if super::follows_artillery(db.profile()) {
                            let id = self.weapons.number_shot();
                            self.specials.a2.rounds.push(super::Round { id, from: caster.pos, launched: self.clock });
                        }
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
                        self.engage_cloak(db, caster.owner, caster.id);
                    }
                }
            }
        }
    }

    fn fleet_roll(&mut self) -> Fixed {
        Fixed::from_bits((self.rng.next_u64() >> 32) as i64)
    }

    fn fleet_spy_target(&mut self, db: &ContentDb, caster: &Entity, sabotaging: bool) -> Option<EntityId> {
        let dip = self.diplomacy();
        let targets: Vec<_> = self.units.iter().filter(|u| u.kind == EntityKind::Craft && u.hull[0] > Fixed::ZERO
            && !u.is_unfinished() && !u.flags.contains(UnitFlags::DYING) && dip.is_enemy(caster.owner, u.owner)
            && db.unit(u.def).is_some_and(|def| !def.hidden && !def.invalid_as_target)
            && self.specials.a2.effects.iter().any(|effect| effect.target == u.id && effect.until > self.clock
                && effect.status == A2Status::Fleet(Status::Spy(caster.owner))) == sabotaging).map(|u| u.id).collect();
        if targets.is_empty() { return None; }
        Some(targets[(self.rng.next_u64() % targets.len() as u64) as usize])
    }

    pub(super) fn fleet_repair_effects(&mut self, target: EntityId) {
        // A remodulation this drops ends like one that runs out: it clears the invincible flag.
        let remodulated = self.specials.a2.effects.iter().any(|e| e.target == target && e.status == A2Status::Remodulate);
        if let Some(db) = self.content.clone() {
            self.end_given_weapons(&db, |e| e.target == target && !added_by_script(e));
        }
        self.specials.a2.effects.retain(|effect| effect.target != target || matches!(effect.status,
            A2Status::Disable(_) | A2Status::Destruct(_) | A2Status::Regenerate(_)
                | A2Status::Stock(super::stock::Status::Assimilated(_)))
            || added_by_script(effect));
        if remodulated {
            self.end_remodulation(target);
        }
        self.stop_order(target);
    }

    pub(super) fn impact_fleet_special(&mut self, _db: &ContentDb, weapon: &WeaponDef, shot: Shot, kind: FleetSpecialKind) {
        if matches!(kind, FleetSpecialKind::Sabotage { .. }) {
            if let Some(target) = self.units.get(shot.target) {
                self.events.push(SimEvent::Hit { target: target.id, by: shot.source, weapon: weapon.key,
                    facing: super::shield_facing(target, shot.at), shield: Fixed::ZERO,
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
                facing: super::shield_facing(&target, source.pos), shield: Fixed::ZERO,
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
        if !hook_rules::has_the_hooks_weapons(db.profile()) { return; }
        let hits: Vec<_> = self.events[from..].iter().filter_map(|event| match *event {
            SimEvent::Hit { by: source, target, weapon, .. } if db.weapon(weapon).is_some_and(|w|
                w.uni_ordnance.as_deref().is_some_and(|r| r.rolls > 0)) => Some((source, target, weapon)),
            _ => None,
        }).collect();
        for (source, target, weapon) in hits {
            let Some(ship_def) = self.units.get(target).filter(|u| {
                matches!(u.kind, EntityKind::Craft | EntityKind::Station) && u.hull[0] > Fixed::ZERO
                    && !u.flags.contains(UnitFlags::DYING) && !self.specials.phased(db, u)
                    && !self.specials.stasis(target, self.clock) && !self.specials.a2_invulnerable(target, self.clock)
            }).map(|u| u.def) else { continue };
            let Some(name) = db.name(ship_def) else { continue };
            let w = db.weapon(weapon).expect("filtered ordnance hit");
            let Some(rule) = w.uni_ordnance.as_deref() else { continue };
            let chances = rule.effects.each_ref().map(|(chance, _)| for_target(chance, name));
            let mut counts = [0u16; 11];
            if hook_rules::every_effect_value(db.profile()) == Some(rule.rolls) {
                for (count, chance) in counts.iter_mut().zip(chances) {
                    *count = u16::from(chance != Fixed::ZERO);
                }
            } else {
                for _ in 0..rule.rolls {
                    let roll = Fixed::from_bits((self.rng.next_u64() >> 32) as i64);
                    // Percents are summed as authored, not clamped to one; an effect at or
                    // below zero is skipped (read from the hooks, static).
                    let mut chance = Fixed::ZERO;
                    for (index, &weight) in chances.iter().enumerate().filter(|(_, weight)| **weight > Fixed::ZERO) {
                        chance = chance + weight;
                        if roll <= chance {
                            counts[index] += 1;
                            break;
                        }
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
                    5..=8 => {
                        let rate = rule.drain_rates[index - 5];
                        if rate == Fixed::ZERO { continue; }
                        // Pushed, not merged: each hit's drain runs on its own. A live effect
                        // is stepped from the tick after the hit, so it ends a tick later to run
                        // for its whole time.
                        let per_second = rate / Fixed::from_f64(seconds);
                        self.specials.a2.effects.push(Effect { source, target, weapon, until: until.saturating_add(1),
                            status: A2Status::Fleet(Status::Drain { index: (index - 5) as u8, per_second }) });
                        continue;
                    }
                    9 => {
                        let Some(key) = rule.extra_weapon.as_deref().and_then(|name| db.key(name)) else { continue };
                        if db.weapon(key).is_none() || db.unit(ship_def).is_none_or(|def| def.hardpoints.is_empty()) { continue; }
                        let status = A2Status::Fleet(Status::ExtraWeapon(key));
                        let full = db.unit(ship_def).is_some_and(|def| self.specials.assimilated(target).count() >= super::stock::extra_weapon_cap(def));
                        if let Some(at) = self.specials.a2.effects.iter().position(|e| e.target == target && e.status == status) {
                            let prior = &mut self.specials.a2.effects[at];
                            // Reset keeps the longer of the remaining and the new time; otherwise the
                            // new time is added (read from the hooks, static).
                            prior.until = if rule.extra_timer_reset { prior.until.max(until) } else { prior.until.saturating_add(ticks) };
                            prior.source = source;
                            prior.weapon = weapon;
                            let until = prior.until;
                            for state in self.specials.a2.effects.iter_mut()
                                .filter(|e| e.target == target && e.weapon == key && matches!(e.status, A2Status::Fleet(status) if status.of_grant()))
                            {
                                state.until = until;
                            }
                            continue;
                        }
                        // The add routine adds only below the class's `maxExtraWeapons`, and never a weapon class
                        // the unit already has, built in or taken (read from the executable, static).
                        let aboard = db.unit(ship_def).is_some_and(|def| built_with(def, key))
                            || self.specials.assimilated(target).any(|taken| taken == key);
                        if full || aboard { continue; }
                        self.start_granted_wait(db, target, key);
                        status
                    }
                    10 if rule.boarding_rate > Fixed::ZERO => {
                        let Some(attacker) = self.units.get(source).filter(|u| u.owner.is_player()) else { continue };
                        let (team, craft, crew) = (attacker.owner, attacker.kind == EntityKind::Craft,
                            attacker.crew.map_or(Fixed::ZERO, |c| c[0]).max(Fixed::ZERO));
                        let mut size = rule.boarding_rate;
                        // With `boardingCrewSubtract` an attacking ship sends crew it actually
                        // has: the party is the crew removed from it (read from the hooks, static).
                        if rule.boarding_subtract && craft {
                            size = size.min(crew);
                            self.a2_lose_crew(source, size);
                        }
                        if size <= Fixed::ZERO { continue; }
                        // Pushed, not merged: parallel parties board separately.
                        self.specials.a2.effects.push(Effect { source, target, weapon, until,
                            status: A2Status::Fleet(Status::Boarding { team, size }) });
                        continue;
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
        match status {
            // A repair effect that ran out earlier in this pass may have taken the weapon.
            Status::ExtraWeapon(granted) if self.specials.a2.effects.contains(&effect) => {
                self.step_granted_regeneration(db, effect, granted);
                None
            }
            Status::Drain { index, per_second } => {
                self.apply_drain(effect, DRAIN[usize::from(index)], per_second / Fixed::from_int(TICK_HZ as i32))
            }
            _ => None,
        }
    }

    /// `Edit::AddWeapon`, the Roots loader's `entity:addWeapon(name)`: the craft carries the weapon from now on,
    /// beside those of its class, and fires it from the nodes of its gained weapons. Nothing happens on a craft
    /// that carries the class already, that has all the extra weapons its class allows, or whose class has no
    /// weapon slot (read from the loader source and the executable, static). False for a unit that is gone or
    /// dying and for anything that is no weapon.
    pub(crate) fn edit_add_weapon(&mut self, id: EntityId, weapon: ContentKey) -> bool {
        let Some(db) = self.content.clone().filter(|db| hook_rules::has_the_hooks_weapons(db.profile())) else { return false };
        let unit = self.units.get(id).filter(|u| !u.flags.contains(UnitFlags::DYING));
        let (Some(def), Some(_)) = (unit.and_then(|u| db.unit(u.def)), db.weapon(weapon)) else { return false };
        let aboard = built_with(def, weapon) || self.specials.assimilated(id).any(|gained| gained == weapon);
        let full = self.specials.assimilated(id).count() >= super::stock::extra_weapon_cap(def);
        if aboard || full || def.hardpoints.is_empty() {
            return true;
        }
        self.start_granted_wait(&db, id, weapon);
        self.specials.a2.record_effect(Effect {
            source: id,
            target: id,
            weapon,
            until: Tick::MAX,
            status: A2Status::Fleet(Status::ExtraWeapon(weapon)),
        });
        true
    }

    /// A granted weapon is built like any other, so it starts on its first wait (read from the executable, static).
    pub(crate) fn start_granted_wait(&mut self, db: &ContentDb, target: EntityId, weapon: ContentKey) {
        // What is left of an earlier grant's reload, and its last firing node, went with that weapon.
        self.weapons.forget_granted(target, weapon);
        self.schedule_granted_replacement(db, target, weapon);
        self.specials.a2.effects.retain(|e| e.target != target || e.weapon != weapon || e.status != A2Status::Fleet(Status::ExtraCooldown));
        let Some(w) = db.weapon(weapon).filter(|w| crate::combat::weapons::attacks_units(w)) else { return };
        let wait = crate::combat::weapons::first_reload(db, w, &mut self.rng);
        if wait > 0 {
            self.specials.fleet_cool_extra(target, weapon, self.clock.saturating_add(wait));
        }
    }

    /// One tick of a granted regeneration without `special`. The carrier triggers it on every tick, in a fight or
    /// not, and each trigger switches it on or off: a unit with special energy left is healed every other tick. On
    /// one without, the weapon switches itself off within the same tick, so the next trigger always switches it on.
    /// While the carrier's weapons are down there is no trigger, and the weapon stays on or off as it was.
    /// (Measured in Roots; Fleet Operations 3 and 4 inferred from the same engine class. Not measured, inferred:
    /// that a destroyed or held weapon system blocks the trigger as switched-off weapons do, and stations.)
    fn step_granted_regeneration(&mut self, db: &ContentDb, grant: Effect, weapon: ContentKey) {
        let Some((w, rate)) = db.weapon(weapon).and_then(|w| Some((w, w.unordered_regeneration?))) else { return };
        let id = grant.target;
        let Some(unit) = self.units.get(id) else { return };
        let Some(def) = db.unit(unit.def) else { return };
        if unit.hull[0] <= Fixed::ZERO || unit.flags.contains(UnitFlags::DYING) || unit.is_unfinished()
            || self.specials.stasis(id, self.clock)
        {
            return;
        }
        let running = Effect { target: id, source: id, weapon, until: grant.until, status: A2Status::Fleet(Status::GrantRunning) };
        let same = |e: &Effect| e.target == id && e.weapon == weapon && e.status == running.status;
        let was_on = self.specials.a2.effects.iter().any(same);
        let triggered = self.trigger_allows(db, unit, def, w, self.diplomacy());
        let on = if triggered { !was_on && self.specials.energy_left(id, def) >= w.energy_cost } else { was_on };
        let mut stays = false;
        if on {
            let ticks = Fixed::from_int(TICK_HZ as i32);
            self.specials.ensure_pool(id, def);
            if let Some(energy) = self.specials.energy_mut(id) {
                *energy = (*energy - w.energy_cost / ticks).max(Fixed::ZERO);
            }
            let full = self.regenerate_once(db, id, rate / ticks);
            stays = !full && self.specials.energy_left(id, def) > Fixed::ZERO;
        }
        if stays && !was_on {
            self.specials.a2.effects.push(running);
        } else if !stays && was_on {
            self.specials.a2.effects.retain(|e| !same(e));
        }
    }

    /// A Uni ordnance boarding party whose time ran out boards its target once.
    pub(super) fn fleet_party_boards(&mut self, db: &ContentDb, effect: Effect, team: PlayerId, size: Fixed) {
        // The attacking craft's race, else its team's (read from the hooks, static).
        let race = self.unit_race(effect.source).or_else(|| self.seat_race(team)).unwrap_or_default().to_owned();
        let strength = crate::combat::boarding::race_strength(db, &race)
            * self.units.get(effect.source).and_then(|source| db.unit(source.def))
                .map_or(Fixed::ONE, |def| def.transport.boarding_party_strength);
        let fought = self.resolve_party(db, crate::combat::boarding::Party { arrive: self.clock, seq: 0, target: effect.target,
            size, strength, race, team, source: effect.source });
        // The hooks' own party (not the stock transporter, commando or holding-beam one): a craft
        // that is not a starbase, taken by fighting, is invulnerable for 5 s with the remodulation
        // bubble, unless such an invulnerability already runs on it, which keeps its time (read
        // from the hooks, static).
        let starbase = self.units.get(effect.target).and_then(|t| db.unit(t.def)).is_none_or(|def| def.is_starbase);
        if fought && hook_rules::a_taken_craft_is_invulnerable(db.profile()) && !starbase {
            self.specials.capture_invulnerability(effect.target, effect.source, effect.weapon, self.clock,
                crate::combat::boarding::CAPTURE_INVULNERABLE);
        }
    }

    /// One tick of a ram's run at `target`. It strikes as soon as the weapon can hit the target, as any special
    /// shot: the hooks' ram has no test of contact of its own (read from the hooks, static). The engine's test asks
    /// for the reach and the fire arc and tries again every update (read from the executable, static), so a target
    /// in reach but outside the arc keeps the run going.
    fn step_ram(&mut self, db: &ContentDb, effect: Effect, target: EntityId) -> Option<PlayerId> {
        let w = db.weapon(effect.weapon)?;
        let ability = match w.a2_special?.effect { A2Effect::FleetOps(ability) => ability, _ => return None };
        let caster = self.units.get(effect.source)?.clone();
        let victim = self.units.get(target).filter(|unit| unit.hull[0] > Fixed::ZERO && !unit.flags.contains(UnitFlags::CLOAKED));
        let Some(victim) = victim else {
            self.stop_order(effect.source);
            return None;
        };
        let in_arc = !db.rules().custom_fire_arcs() || w.custom_arc.is_none_or(|arc| arc.allows(caster.heading, caster.pos, victim.pos));
        if !in_arc || !super::special_in_reach(db, &caster, victim, w.range) {
            self.set_target(effect.source, Some(victim.pos));
            return None;
        }
        let def = db.unit(caster.def)?;
        let mount = def.hardpoints.iter().position(|hp| hp.weapon.key == w.key).unwrap_or(0) as u8;
        self.stop_order(effect.source);
        if !self.weapons.ammunition.spend(&caster, def, w.ammunition_cost) { return None; }
        self.events.push(SimEvent::Fired { shooter: caster.id, weapon: w.key, hardpoint: mount, target: Target::Entity(target) });
        self.impact_fleet_special(db, w, Shot { source: caster.id, owner: caster.owner, target,
            weapon: w.key, at: caster.pos, expires: self.clock, aim: EntityId::NONE }, ability.kind);
        (!self.units.contains(caster.id)).then_some(caster.owner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sta_content::Profile;
    use sta_content::{DefRef, Hardpoint, MapDef, WeaponKind, def::UniOrdnanceDef};
    use sta_core::{TeamId, Vec3};
    use std::sync::Arc;
    use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
    use crate::WorldSource;

    const HZ: Tick = TICK_HZ as Tick;

    fn table(base: f64) -> Lookup {
        Lookup { base: Fixed::from_f64(base), ..Default::default() }
    }

    /// A rule with `(effect index, percent, seconds)` rows, every other effect off.
    fn rule(rolls: u16, rows: &[(usize, f64, f64)]) -> UniOrdnanceDef {
        UniOrdnanceDef { damage_mode: 1, rolls,
            effects: std::array::from_fn(|i| rows.iter().find(|row| row.0 == i)
                .map_or_else(Default::default, |&(_, percent, seconds)| (table(percent), table(seconds)))),
            drain_rates: [Fixed::ZERO; 4], extra_weapon: None,
            extra_timer_reset: true, boarding_rate: Fixed::ZERO, boarding_subtract: false }
    }

    /// Player 0's ship (the attacker) and player 1's (the target), both of class `fixture_scout`
    /// with 100 special energy (no recharge) and 100 crew, and the ray's key.
    fn uni_sim(profile: Profile, uni: UniOrdnanceDef) -> (Sim, Arc<ContentDb>, EntityId, EntityId, ContentKey) {
        uni_sim_with(profile, uni, false)
    }

    /// [`uni_sim`] with the class flagged `is_starbase` when `starbase`.
    fn uni_sim_with(profile: Profile, uni: UniOrdnanceDef, starbase: bool) -> (Sim, Arc<ContentDb>, EntityId, EntityId, ContentKey) {
        uni_sim_of(profile, uni, |_, ship| ship.is_starbase = starbase)
    }

    /// [`uni_sim`] with the granted weapon and the ship class changed by `change`.
    fn uni_sim_of(profile: Profile, uni: UniOrdnanceDef, change: impl FnOnce(&mut WeaponDef, &mut UnitDef)) -> (Sim, Arc<ContentDb>, EntityId, EntityId, ContentKey) {
        let mut weapon = WeaponDef::new("fixture_ray", "unibeam", WeaponKind::Beam);
        weapon.uni_ordnance = Some(Box::new(uni));
        let mut extra = WeaponDef::new("fixture_extra", "phaser", WeaponKind::Beam);
        extra.damage = Fixed::ONE;
        let mut ship = UnitDef::new("fixture_scout", "craft");
        ship.hull = Fixed::from_int(100);
        ship.crew = Fixed::from_int(100);
        ship.special_energy_max = Fixed::from_int(100);
        ship.stats.max_extra_weapons = Some(1);
        ship.hardpoints.push(Hardpoint { weapon: DefRef::new("fixture_ray"), node: String::new(), arc: None });
        change(&mut extra, &mut ship);
        let db = Arc::new(ContentDb::builder().profile(profile).features(profile.features())
            .weapon(weapon).weapon(extra).unit(ship).build().unwrap());
        let seat = |n| PlayerSetup { id: PlayerId(n), team: TeamId(n), race: "fixture".into(), control: Control::Human };
        let mut sim = Sim::from_setup(&GameSetup { seed: 3, map: Arc::new(MapDef::empty()), content: Arc::clone(&db),
            players: vec![seat(0), seat(1)], options: GameOptions::default() });
        let key = db.key("fixture_scout").unwrap();
        let source = sim.spawn_def(key, PlayerId(0), Vec3::ZERO, (Fixed::ZERO, Fixed::ONE)).unwrap();
        let target = sim.spawn_def(key, PlayerId(1), Vec3::ZERO, (Fixed::ZERO, Fixed::ONE)).unwrap();
        let def = db.unit(key).unwrap();
        sim.specials.ensure_pool(source, def);
        sim.specials.ensure_pool(target, def);
        let ray = db.key("fixture_ray").unwrap();
        (sim, db, source, target, ray)
    }

    fn hit(sim: &mut Sim, db: &ContentDb, source: EntityId, target: EntityId, weapon: ContentKey) {
        let from = sim.events.len();
        sim.events.push(SimEvent::Hit { target, by: source, weapon, at: Vec3::ZERO, facing: 0, shield: Fixed::ZERO, hull: Fixed::ZERO });
        sim.apply_uni_ordnance(db, from);
    }

    /// Steps the special effects alone, `ticks` times.
    fn run(sim: &mut Sim, db: &ContentDb, ticks: Tick) {
        for _ in 0..ticks {
            sim.clock += 1;
            sim.tick += 1;
            sim.step_a2_specials(db, &[]);
        }
    }

    fn statuses(sim: &Sim, target: EntityId) -> Vec<Status> {
        sim.specials.a2.effects.iter().filter(|e| e.target == target)
            .filter_map(|e| match e.status { A2Status::Fleet(status) => Some(status), _ => None }).collect()
    }

    fn energy(sim: &Sim, id: EntityId) -> Fixed {
        sim.specials.energy_of(id).unwrap()
    }

    fn near(a: Fixed, b: Fixed) -> bool {
        (a - b).abs() <= Fixed::from_f64(0.01)
    }

    #[test]
    fn uni_hit_rolls_extend_the_disable_and_survive_a_save() {
        let (mut sim, db, source, target, ray) = uni_sim(Profile::FleetOps4, rule(2, &[(1, 1.0, 2.0)]));
        hit(&mut sim, &db, source, target, ray);
        let end = 4 * HZ;
        assert!(sim.specials.a2_held(target, Subsystem::Engines, end - 1));
        assert!(!sim.specials.a2_held(target, Subsystem::Engines, end));
        let resumed = Sim::from_snapshot(&sim.snapshot(), Some(db)).unwrap();
        assert_eq!(sim.digest(), resumed.digest());
        assert!(resumed.specials.a2_held(target, Subsystem::Engines, end - 1));
    }

    #[test]
    fn a_drain_rate_is_the_total_over_the_effects_time() {
        for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            let mut uni = rule(1, &[(7, 1.0, 2.0)]);
            uni.drain_rates[2] = Fixed::from_int(40);
            let (mut sim, db, source, target, ray) = uni_sim(profile, uni);
            hit(&mut sim, &db, source, target, ray);
            run(&mut sim, &db, 3 * HZ);
            assert!(near(energy(&sim, target), Fixed::from_int(60)), "{profile:?}: 40 in total over 2 s, not 80: {:?}", energy(&sim, target));
        }
    }

    #[test]
    fn a_multi_second_hull_drain_takes_its_rate_once_in_total() {
        let mut uni = rule(1, &[(8, 1.0, 5.0)]);
        uni.drain_rates[3] = Fixed::from_int(10);
        let (mut sim, db, source, target, ray) = uni_sim(Profile::FleetOps4, uni);
        hit(&mut sim, &db, source, target, ray);
        run(&mut sim, &db, 6 * HZ);
        let hull = sim.units.get(target).unwrap().hull[0];
        assert!(near(hull, Fixed::from_int(90)), "10 over 5 s, not 10 a second: {hull:?}");
    }

    #[test]
    fn each_hit_runs_its_own_drain() {
        let mut uni = rule(1, &[(7, 1.0, 2.0)]);
        uni.drain_rates[2] = Fixed::from_int(40);
        let (mut sim, db, source, target, ray) = uni_sim(Profile::Fo4, uni);
        hit(&mut sim, &db, source, target, ray);
        run(&mut sim, &db, HZ / 2);
        hit(&mut sim, &db, source, target, ray);
        assert_eq!(statuses(&sim, target).len(), 2, "two concurrent drains");
        let before = energy(&sim, target);
        run(&mut sim, &db, 1);
        assert!(near(before - energy(&sim, target), Fixed::from_int(40) / Fixed::from_int(HZ as i32)), "twice 20 per second in the overlap");
        run(&mut sim, &db, 3 * HZ);
        assert!(near(energy(&sim, target), Fixed::from_int(20)), "both totals: {:?}", energy(&sim, target));
        let resumed = Sim::from_snapshot(&sim.snapshot(), Some(db)).unwrap();
        assert_eq!(sim.digest(), resumed.digest());
    }

    #[test]
    fn a_negative_special_energy_drain_recharges_only_while_energy_is_left() {
        let mut uni = rule(1, &[(7, 1.0, 1.0)]);
        uni.drain_rates[2] = Fixed::from_int(-30);
        let (mut sim, db, source, target, ray) = uni_sim(Profile::FleetOps4, uni);
        hit(&mut sim, &db, source, target, ray);
        run(&mut sim, &db, 2 * HZ);
        assert!(near(energy(&sim, target), Fixed::from_int(130)), "no cap at the maximum: {:?}", energy(&sim, target));
        *sim.specials.energy_mut(target).unwrap() = Fixed::ZERO;
        hit(&mut sim, &db, source, target, ray);
        run(&mut sim, &db, 2 * HZ);
        assert_eq!(energy(&sim, target), Fixed::ZERO, "nothing at zero");
    }

    /// A negative shield drain adds shields while they are above zero, capped at their maximum; a negative hull
    /// drain heals, capped at the maximum health; a negative crew drain does nothing (before: all dropped).
    #[test]
    fn negative_shield_and_hull_drains_give_back_and_negative_crew_does_nothing() {
        for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            let mut shields = rule(1, &[(6, 1.0, 1.0)]);
            shields.drain_rates[1] = Fixed::from_int(-30);
            let (mut sim, db, source, target, ray) = uni_sim(profile, shields);
            {
                let u = sim.units.get_mut(target).unwrap();
                u.shields.max = Fixed::from_int(100);
                u.shields.now = [Fixed::from_int(50); 4];
                u.shields.directional = false;
            }
            hit(&mut sim, &db, source, target, ray);
            run(&mut sim, &db, 2 * HZ);
            let now = sim.units.get(target).unwrap().shields.now[0];
            assert!(near(now, Fixed::from_int(80)), "{profile:?}: 30 back over 1 s: {now:?}");
            sim.units.get_mut(target).unwrap().shields.now = [Fixed::ZERO; 4];
            hit(&mut sim, &db, source, target, ray);
            run(&mut sim, &db, 2 * HZ);
            assert_eq!(sim.units.get(target).unwrap().shields.now[0], Fixed::ZERO, "{profile:?}: nothing at zero");

            let mut hull = rule(1, &[(8, 1.0, 1.0)]);
            hull.drain_rates[3] = Fixed::from_int(-30);
            let (mut sim, db, source, target, ray) = uni_sim(profile, hull);
            sim.units.get_mut(target).unwrap().hull[0] = Fixed::from_int(60);
            hit(&mut sim, &db, source, target, ray);
            run(&mut sim, &db, 2 * HZ);
            let health = sim.units.get(target).unwrap().hull[0];
            assert!(near(health, Fixed::from_int(90)), "{profile:?}: healed 30: {health:?}");
            hit(&mut sim, &db, source, target, ray);
            run(&mut sim, &db, 2 * HZ);
            assert_eq!(sim.units.get(target).unwrap().hull[0], Fixed::from_int(100), "{profile:?}: capped at the maximum");

            let mut crew = rule(1, &[(5, 1.0, 1.0)]);
            crew.drain_rates[0] = Fixed::from_int(-30);
            let (mut sim, db, source, target, ray) = uni_sim(profile, crew);
            hit(&mut sim, &db, source, target, ray);
            run(&mut sim, &db, 2 * HZ);
            assert_eq!(sim.units.get(target).unwrap().crew.unwrap()[0], Fixed::from_int(100), "{profile:?}: crew unchanged");
        }
    }

    #[test]
    fn boarding_sends_one_party_that_acts_when_its_time_runs_out() {
        let mut uni = rule(1, &[(10, 1.0, 0.1)]);
        uni.boarding_rate = Fixed::from_int(50);
        let (mut sim, db, source, target, ray) = uni_sim(Profile::FleetOps4, uni);
        let crew = |sim: &Sim| sim.units.get(target).unwrap().crew.unwrap()[0];
        hit(&mut sim, &db, source, target, ray);
        hit(&mut sim, &db, source, target, ray);
        assert_eq!(statuses(&sim, target), vec![Status::Boarding { team: PlayerId(0), size: Fixed::from_int(50) }; 2],
            "two hits make two parties");
        run(&mut sim, &db, 2);
        assert_eq!(crew(&sim), Fixed::from_int(100), "nothing before the time runs out");
        run(&mut sim, &db, 1);
        let after = crew(&sim);
        assert!(after < Fixed::from_int(100), "both parties act at expiry");
        assert!(statuses(&sim, target).is_empty());
        run(&mut sim, &db, HZ);
        assert_eq!(crew(&sim), after, "and only once");
        assert_eq!(sim.units.get(source).unwrap().crew.unwrap()[0], Fixed::from_int(100), "no subtract: the attacker keeps its crew");
    }

    /// A party of 50 (the attacker's whole team of 100 stays aboard) on a target down to one crew:
    /// the fight takes it. Returns the tick of the capture.
    fn board_and_take(sim: &mut Sim, db: &ContentDb, source: EntityId, target: EntityId, ray: ContentKey) -> Tick {
        sim.units.get_mut(target).unwrap().crew = Some([Fixed::ONE, Fixed::from_int(100)]);
        hit(sim, db, source, target, ray);
        until_taken(sim, db, target)
    }

    fn until_taken(sim: &mut Sim, db: &ContentDb, target: EntityId) -> Tick {
        while sim.units.get(target).unwrap().owner != PlayerId(0) {
            assert!(sim.clock < HZ, "the party never took its target");
            run(sim, db, 1);
        }
        sim.clock
    }

    fn boarding_rule() -> UniOrdnanceDef {
        let mut uni = rule(1, &[(10, 1.0, 0.1)]);
        uni.boarding_rate = Fixed::from_int(50);
        uni
    }

    fn remodulated_until(sim: &Sim, db: &ContentDb, target: EntityId) -> Vec<Option<Tick>> {
        let mut view = crate::specials::a1::SpecialView::default();
        sim.specials.a2.merge_view(&mut view, sim.clock, Some(db));
        view.statuses.iter().filter(|s| s.unit == target && s.kind == crate::specials::a1::StatusKind::Remodulated)
            .map(|s| s.until).collect()
    }

    /// Fleet Operations hooks: a craft their own boarding party takes by fighting is invulnerable for 5 s of game
    /// time and shows the remodulation bubble for as long (read from the hooks, static); the effect survives a save.
    #[test]
    fn fo_party_capture_makes_the_craft_invulnerable_for_five_seconds() {
        for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            let (mut sim, db, source, target, ray) = uni_sim(profile, boarding_rule());
            let taken = board_and_take(&mut sim, &db, source, target, ray);
            let end = taken + 5 * HZ;
            assert!(sim.specials.a2_invulnerable(target, end - 1), "{profile:?}: invulnerable for 5 s");
            assert!(!sim.specials.a2_invulnerable(target, end), "{profile:?}: and no longer");
            assert_eq!(remodulated_until(&sim, &db, target), vec![Some(end)], "{profile:?}: the remodulation bubble");
            let resumed = Sim::from_snapshot(&sim.snapshot(), Some(Arc::clone(&db))).unwrap();
            assert_eq!(sim.digest(), resumed.digest(), "{profile:?}");
            assert!(resumed.specials.a2_invulnerable(target, end - 1), "{profile:?}: saved");
            run(&mut sim, &db, 5 * HZ);
            assert!(!sim.specials.invincible(Some(&db), sim.units.get(target).unwrap(), sim.clock), "{profile:?}: cleared");
            assert!(remodulated_until(&sim, &db, target).is_empty(), "{profile:?}: the bubble is gone");
        }
    }

    /// A remodulation-type invulnerability already on the craft keeps its own time: the capture adds none.
    #[test]
    fn fo_party_capture_does_not_extend_a_running_remodulation() {
        for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            let (mut sim, db, source, target, ray) = uni_sim(profile, boarding_rule());
            sim.units.get_mut(target).unwrap().crew = Some([Fixed::ONE, Fixed::from_int(100)]);
            // A hit on an invulnerable craft has no effect, so the remodulation starts while the party is on its way.
            hit(&mut sim, &db, source, target, ray);
            sim.specials.hold_effect_for_test(target, "remodulate", 40);
            until_taken(&mut sim, &db, target);
            assert!(sim.specials.a2_invulnerable(target, 39), "{profile:?}");
            assert!(!sim.specials.a2_invulnerable(target, 40), "{profile:?}: not extended");
            assert_eq!(sim.specials.a2.effects.iter().filter(|e| e.target == target && e.status == A2Status::Remodulate).count(), 1,
                "{profile:?}: no second effect");
            assert_eq!(remodulated_until(&sim, &db, target), vec![Some(40)], "{profile:?}: one bubble, the running one's");
        }
    }

    /// A derelict taken by the hooks' party without a fight, and a starbase taken by fighting, get no invulnerability;
    /// the starbase gives its shared view instead (`combat::boarding_tests`).
    #[test]
    fn fo_party_capture_of_a_derelict_or_a_starbase_gives_no_invulnerability() {
        for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            let (mut sim, db, source, target, ray) = uni_sim(profile, boarding_rule());
            sim.units.get_mut(target).unwrap().crew = Some([Fixed::ZERO, Fixed::from_int(100)]);
            sim.subsystems.edit(target, |r| r.derelict = true);
            hit(&mut sim, &db, source, target, ray);
            run(&mut sim, &db, 3);
            assert_eq!(sim.units.get(target).unwrap().owner, PlayerId(0), "{profile:?}: the derelict is taken");
            assert!(!sim.specials.a2_invulnerable(target, sim.clock), "{profile:?}: derelict");

            let (mut sim, db, source, target, ray) = uni_sim_with(profile, boarding_rule(), true);
            let taken = board_and_take(&mut sim, &db, source, target, ray);
            assert!(!sim.specials.a2_invulnerable(target, taken), "{profile:?}: starbase");
            assert!(remodulated_until(&sim, &db, target).is_empty(), "{profile:?}: no bubble on a starbase");
            assert_eq!(sim.specials.capture_views(&sim.units, taken).collect::<Vec<_>>(), vec![(PlayerId(0), PlayerId(1))],
                "{profile:?}: the starbase's shared view");
        }
    }

    #[test]
    fn boarding_with_subtract_sends_crew_the_attacker_has() {
        let mut uni = rule(1, &[(10, 1.0, 1.0)]);
        uni.boarding_rate = Fixed::from_int(150);
        uni.boarding_subtract = true;
        let (mut sim, db, source, target, ray) = uni_sim(Profile::Fo4, uni);
        hit(&mut sim, &db, source, target, ray);
        assert_eq!(statuses(&sim, target), vec![Status::Boarding { team: PlayerId(0), size: Fixed::from_int(100) }]);
        assert_eq!(sim.units.get(source).unwrap().crew.unwrap()[0], Fixed::ZERO);
    }

    #[test]
    fn an_extra_weapon_re_hit_with_reset_keeps_the_longer_time() {
        for (profile, reset, expected) in [(Profile::Fo3, true, 30), (Profile::FleetOps4, true, 30), (Profile::Fo4, false, 35)] {
            let mut uni = rule(1, &[(9, 1.0, 30.0)]);
            uni.extra_weapon = Some("fixture_extra".into());
            uni.extra_timer_reset = reset;
            let (mut sim, db, source, target, ray) = uni_sim(profile, uni.clone());
            hit(&mut sim, &db, source, target, ray);
            let mut short = uni;
            short.effects[9].1 = table(5.0);
            let mut weapon = db.weapon(ray).unwrap().clone();
            weapon.uni_ordnance = Some(Box::new(short));
            let db = Arc::new(ContentDb::builder().profile(profile).features(profile.features()).weapon(weapon)
                .weapon(db.weapon(db.key("fixture_extra").unwrap()).unwrap().clone())
                .unit(db.unit(db.key("fixture_scout").unwrap()).unwrap().clone()).build().unwrap());
            hit(&mut sim, &db, source, target, ray);
            let until: Vec<_> = sim.specials.a2.effects.iter()
                .filter(|e| matches!(e.status, A2Status::Fleet(Status::ExtraWeapon(_)))).map(|e| e.until).collect();
            assert_eq!(until, vec![expected * HZ], "{profile:?}");
        }
    }

    #[test]
    fn a_weapon_a_script_adds_stays_and_is_added_once_within_the_class_limit() {
        for (room, added) in [(1, true), (0, false)] {
            let (mut sim, db, _, target, ray) = uni_sim_of(Profile::Fo4, rule(1, &[]), |_, ship| ship.stats.max_extra_weapons = Some(room));
            let extra = db.key("fixture_extra").unwrap();
            assert!(!sim.edit_add_weapon(EntityId(999), extra), "nothing there");
            assert!(!sim.edit_add_weapon(target, db.key("fixture_scout").unwrap()), "no weapon");
            assert!(sim.edit_add_weapon(target, ray), "built in: nothing to add");
            assert!(sim.specials.assimilated(target).next().is_none());
            assert!(sim.edit_add_weapon(target, extra) && sim.edit_add_weapon(target, extra));
            let want = if added { vec![extra] } else { Vec::new() };
            assert_eq!(sim.specials.assimilated(target).collect::<Vec<_>>(), want, "room for {room}");
            assert!(sim.specials.effect_bar_rows(&db, sim.clock).is_empty(), "no timed effect to show");
            run(&mut sim, &db, 120 * HZ);
            assert_eq!(sim.specials.assimilated(target).collect::<Vec<_>>(), want, "it does not run out");
            assert!(sim.specials.a2.effects.iter().all(|e| match e.status {
                A2Status::Fleet(status) => valid(Some(&db), e.weapon, status),
                _ => true,
            }), "a save with it loads");
        }
    }

    const HOOKS: [Profile; 3] = [Profile::Fo3, Profile::FleetOps4, Profile::Fo4];

    /// A grant of a regeneration without `special` at 60 points a second for 10 s, on a ship of 1000 hull with
    /// `energy` special energy, 900 hull points short; the weapon costs `cost` a second.
    fn regeneration_sim(profile: Profile, energy: i32, cost: i32) -> (Sim, Arc<ContentDb>, EntityId, EntityId, ContentKey) {
        let mut uni = rule(1, &[(9, 1.0, 10.0)]);
        uni.extra_weapon = Some("fixture_extra".into());
        uni.extra_timer_reset = false;
        let (mut sim, db, source, target, ray) = uni_sim_of(profile, uni, |extra, ship| {
            *extra = WeaponDef::new("fixture_extra", "regeneration", WeaponKind::Beam);
            extra.unordered_regeneration = Some(Fixed::from_int(60));
            extra.energy_cost = Fixed::from_int(cost);
            ship.hull = Fixed::from_int(1000);
            ship.special_energy_max = Fixed::from_int(energy);
        });
        for id in [source, target] {
            sim.units.get_mut(id).unwrap().hull[0] = Fixed::from_int(100);
        }
        hit(&mut sim, &db, source, target, ray);
        (sim, db, source, target, ray)
    }

    fn hull(sim: &Sim, id: EntityId) -> Fixed {
        sim.units.get(id).unwrap().hull[0]
    }

    #[test]
    fn a_granted_regeneration_heals_at_half_rate_with_special_energy_and_at_full_rate_without() {
        for profile in HOOKS {
            for (energy, healed) in [(100, 300), (0, 600)] {
                let (mut sim, db, source, target, _) = regeneration_sim(profile, energy, 0);
                run(&mut sim, &db, 20 * HZ);
                let gained = hull(&sim, target) - Fixed::from_int(100);
                assert!((gained - Fixed::from_int(healed)).abs() <= Fixed::from_int(3), "{profile:?} energy {energy}: {gained:?}");
                assert_eq!(hull(&sim, source), Fixed::from_int(100), "{profile:?}: a ship without the grant gains nothing");
                assert_eq!(statuses(&sim, target), vec![], "{profile:?}: the weapon went with its grant");
            }
        }
    }

    #[test]
    fn a_granted_regeneration_pays_its_energy_while_it_is_on_and_needs_its_cost_to_start() {
        for profile in HOOKS {
            let (mut sim, db, _, target, _) = regeneration_sim(profile, 100, 10);
            run(&mut sim, &db, 2 * HZ);
            assert!(near(energy(&sim, target), Fixed::from_int(90)), "{profile:?}: on for half the time");
            *sim.specials.energy_mut(target).unwrap() = Fixed::from_int(5);
            run(&mut sim, &db, 1);
            let before = hull(&sim, target);
            run(&mut sim, &db, HZ);
            assert_eq!(hull(&sim, target), before, "{profile:?}: too little energy to switch on");
        }
    }

    /// With the weapons switched off, an off weapon stays off, an on one heals on at the full rate.
    #[test]
    fn a_granted_regeneration_is_not_switched_while_the_weapons_are_off() {
        for profile in HOOKS {
            for (ticks_on, healed) in [(0, 0), (1, 60)] {
                let (mut sim, db, _, target, _) = regeneration_sim(profile, 100, 0);
                run(&mut sim, &db, ticks_on);
                sim.set_flag(target, UnitFlags::WEAPONS_OFF, true);
                let before = hull(&sim, target);
                run(&mut sim, &db, HZ);
                let gained = hull(&sim, target) - before;
                assert!(near(gained, Fixed::from_int(healed)), "{profile:?} after {ticks_on} ticks: {gained:?}");
                run(&mut sim, &db, 20 * HZ);
                assert_eq!(statuses(&sim, target), vec![], "{profile:?}: it ends with the grant though it is on");
                let ended = hull(&sim, target);
                run(&mut sim, &db, HZ);
                assert_eq!(hull(&sim, target), ended, "{profile:?}");
            }
        }
    }

    #[test]
    fn a_longer_grant_keeps_the_regeneration_as_it_is() {
        for profile in HOOKS {
            let (mut sim, db, source, target, ray) = regeneration_sim(profile, 100, 0);
            run(&mut sim, &db, 1);
            sim.set_flag(target, UnitFlags::WEAPONS_OFF, true);
            hit(&mut sim, &db, source, target, ray);
            run(&mut sim, &db, 12 * HZ);
            let before = hull(&sim, target);
            run(&mut sim, &db, HZ);
            assert!(near(hull(&sim, target) - before, Fixed::from_int(60)), "{profile:?}: still on past the first grant's end");
        }
    }

    /// A repair effect listed before the grant runs out on the same tick and takes the weapon.
    #[test]
    fn a_weapon_a_repair_takes_does_not_run_once_more() {
        for profile in HOOKS {
            let (mut sim, db, _, target, ray) = regeneration_sim(profile, 100, 0);
            let repair = Effect { target, source: target, weapon: ray, until: sim.clock + 1, status: A2Status::Fleet(Status::Repair) };
            sim.specials.a2.effects.insert(0, repair);
            let before = hull(&sim, target);
            run(&mut sim, &db, 1);
            assert_eq!(statuses(&sim, target), vec![], "{profile:?}: nothing of the weapon is left");
            assert_eq!(hull(&sim, target), before, "{profile:?}: and it healed nothing");
        }
    }

    #[test]
    fn a_match_saved_with_a_granted_regeneration_switched_on_plays_on_the_same() {
        for profile in HOOKS {
            let (mut sim, db, _, target, _) = regeneration_sim(profile, 100, 0);
            run(&mut sim, &db, 1);
            assert!(statuses(&sim, target).contains(&Status::GrantRunning), "{profile:?}");
            let mut loaded = Sim::from_snapshot(&sim.snapshot(), Some(Arc::clone(&db))).unwrap();
            assert_eq!(loaded.digest(), sim.digest(), "{profile:?}");
            for _ in 0..HZ {
                sim.step(&[]);
                loaded.step(&[]);
            }
            assert_eq!(loaded.digest(), sim.digest(), "{profile:?}");
            assert!(hull(&sim, target) > Fixed::from_int(120), "{profile:?}: whole ticks run the weapon too");
        }
    }

    #[test]
    fn a_weapon_class_the_ship_already_has_is_not_granted() {
        for profile in HOOKS {
            let mut uni = rule(1, &[(9, 1.0, 10.0)]);
            uni.extra_weapon = Some("fixture_extra".into());
            for built_in in [false, true] {
                let (mut sim, db, source, target, ray) = uni_sim_of(profile, uni.clone(), |_, ship| {
                    if built_in {
                        ship.hardpoints.push(Hardpoint { weapon: DefRef::new("fixture_extra"), node: String::new(), arc: None });
                    }
                });
                hit(&mut sim, &db, source, target, ray);
                assert_eq!(statuses(&sim, target).len(), usize::from(!built_in), "{profile:?} built in: {built_in}");
            }
        }
    }

    /// The first wait of a granted weapon, a new one for each grant.
    #[test]
    fn a_granted_weapon_starts_on_its_first_wait() {
        for profile in HOOKS {
            let mut uni = rule(1, &[(9, 1.0, 1.0)]);
            uni.extra_weapon = Some("fixture_extra".into());
            let (mut sim, db, source, target, ray) = uni_sim_of(profile, uni, |extra, _| {
                extra.refire = 3 * HZ;
                extra.initial_shot_delay_modifier = Some(Fixed::ONE);
            });
            let extra = db.key("fixture_extra").unwrap();
            hit(&mut sim, &db, source, target, ray);
            assert!(!sim.specials.fleet_extra_ready(target, extra, sim.clock + 3 * HZ - 1), "{profile:?}");
            assert!(sim.specials.fleet_extra_ready(target, extra, sim.clock + 3 * HZ), "{profile:?}");
            // The reload the first grant's weapon had left is gone with it.
            sim.specials.fleet_cool_extra(target, extra, sim.clock + 100 * HZ);
            run(&mut sim, &db, 2 * HZ);
            hit(&mut sim, &db, source, target, ray);
            assert!(sim.specials.fleet_extra_ready(target, extra, sim.clock + 3 * HZ), "{profile:?}: a new weapon, a new wait");
            assert!(!sim.specials.fleet_extra_ready(target, extra, sim.clock + 3 * HZ - 1), "{profile:?}");
        }
    }

    /// A `replaceweapon` that starts by itself (`extra`) and makes another craft of its carrier's class.
    fn self_starting(extra: &mut WeaponDef, delay: Tick, change: impl FnOnce(&mut sta_content::lifecycle::ReplaceOptions)) {
        use sta_content::lifecycle::{ReplaceClass, ReplaceDef, ReplaceEntry, ReplaceOptions};
        let mut options = ReplaceOptions { ignore_tech_tree: true, ignore_fleet_cap: true, warp_speed: Fixed::from_int(400), ..Default::default() };
        change(&mut options);
        *extra = WeaponDef::new(&extra.odf, "replaceweapon", WeaponKind::Beam);
        extra.base.special = Some(true);
        let class = ReplaceClass { odf: "fixture_scout".into(), weight: 1, offset: [Fixed::ZERO; 3] };
        extra.replace = Some(ReplaceDef { instant: [true, false, false], delay, mode: 2, required_officers: None,
            entries: vec![ReplaceEntry { condition: Some("fixture_scout".into()), classes: vec![class] }], options });
    }

    /// Whole ticks, over a save and load each; the craft of player 1 at the end.
    fn step_saved(sim: &mut Sim, db: &Arc<ContentDb>, ticks: Tick) -> Vec<EntityId> {
        for _ in 0..ticks {
            *sim = Sim::from_snapshot(&sim.snapshot(), Some(Arc::clone(db))).unwrap();
            sim.step(&[]);
        }
        sim.units.iter().filter(|u| u.owner == PlayerId(1)).map(|u| u.id).collect()
    }

    /// Given by a hit it starts as a built-in one does, keeps its child slots, and goes with its grant.
    #[test]
    fn a_granted_replaceweapon_starts_by_itself() {
        for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            let game = |seconds| {
                let mut uni = rule(1, &[(9, 1.0, seconds)]);
                uni.extra_weapon = Some("fixture_extra".into());
                uni_sim_of(profile, uni, |extra, _| self_starting(extra, HZ / 2, |o| (o.keep_owner, o.concurrent_children, o.cycle) = (true, 2, HZ / 4)))
            };
            let (mut sim, db, source, target, ray) = game(3.0);
            hit(&mut sim, &db, source, target, ray);
            assert_eq!(step_saved(&mut sim, &db, HZ / 2 - 1), [target], "{profile:?}: not before its delay");
            assert_eq!(step_saved(&mut sim, &db, 3).len(), 2, "{profile:?}: its first child");
            let made = step_saved(&mut sim, &db, 2 * HZ);
            assert_eq!(made.len(), 3, "{profile:?}: a child for each slot, and no more");
            step_saved(&mut sim, &db, HZ);
            assert_eq!(statuses(&sim, target), vec![], "{profile:?}: the grant is over");
            sim.retire(made[2]);
            assert_eq!(step_saved(&mut sim, &db, HZ).len(), 2, "{profile:?}: and the weapon with it");
            hit(&mut sim, &db, source, target, ray);
            assert_eq!(step_saved(&mut sim, &db, 2 * HZ).len(), 4, "{profile:?}: a new weapon has its own slots");

            let (mut sim, db, source, target, ray) = game(0.25);
            hit(&mut sim, &db, source, target, ray);
            assert_eq!(step_saved(&mut sim, &db, HZ), [target], "{profile:?}: gone before its delay was over");
        }
    }

    /// Its button works while the unit has it, under the conditions of a built-in one, and shares its child slots
    /// with its timers.
    #[test]
    fn a_granted_replaceweapon_answers_its_button() {
        use crate::command::{Command, CommandKind, Order, Target};
        // The slot of the button the player sees, and a press of it.
        let slot = |sim: &Sim, db: &ContentDb, unit: EntityId| {
            let def = db.unit(sim.units.get(unit).unwrap().def).unwrap();
            crate::specials::specials_in_view(db, def, &sim.view(), unit).position(|(kind, _)| kind == crate::specials::SpecialKind::Replace)
        };
        let press = |sim: &mut Sim, db: &Arc<ContentDb>, unit: EntityId, slot: usize| {
            *sim = Sim::from_snapshot(&sim.snapshot(), Some(Arc::clone(db))).unwrap();
            let kind = CommandKind::Order(Order::Special { units: vec![unit], slot: slot as u8, target: Target::None });
            sim.apply_command(&Command { player: PlayerId(1), seq: 0, kind })
        };
        for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            let game = |by_itself: bool, change: &dyn Fn(&mut WeaponDef)| {
                let mut uni = rule(1, &[(9, 1.0, 3.0)]);
                uni.extra_weapon = Some("fixture_extra".into());
                let (mut sim, db, source, target, ray) = uni_sim_of(profile, uni, |extra, _| {
                    self_starting(extra, HZ, |o| (o.keep_owner, o.concurrent_children) = (true, 1));
                    extra.replace.as_mut().unwrap().instant = [by_itself, false, false];
                    change(extra);
                });
                assert_eq!(slot(&sim, &db, target), None, "{profile:?}: no weapon yet");
                hit(&mut sim, &db, source, target, ray);
                let at = slot(&sim, &db, target).expect("the given weapon has a slot");
                (sim, db, target, at)
            };
            let (mut sim, db, target, at) = game(true, &|_| ());
            assert!(press(&mut sim, &db, target, at), "{profile:?}");
            assert_eq!(step_saved(&mut sim, &db, 1).len(), 2, "{profile:?}: its child");
            assert!(!press(&mut sim, &db, target, at), "{profile:?}: the one child slot is taken");
            assert_eq!(step_saved(&mut sim, &db, 2 * HZ).len(), 2, "{profile:?}: for its timer too");

            let (mut sim, db, target, at) = game(false, &|_| ());
            assert_eq!(step_saved(&mut sim, &db, 4 * HZ), [target], "{profile:?}: unused, and the grant is over");
            assert_eq!(slot(&sim, &db, target), None, "{profile:?}");
            assert!(!press(&mut sim, &db, target, at), "{profile:?}: gone with its grant");
            assert_eq!(step_saved(&mut sim, &db, HZ), [target], "{profile:?}");

            let (mut sim, db, target, at) = game(false, &|w| (w.refire, w.initial_shot_delay_modifier) = (HZ, Some(Fixed::ONE)));
            step_saved(&mut sim, &db, HZ - 1);
            assert!(!press(&mut sim, &db, target, at), "{profile:?}: still on its first wait");
            step_saved(&mut sim, &db, 1);
            assert!(press(&mut sim, &db, target, at), "{profile:?}: the first wait is over");

            for overrides in [false, true] {
                let (mut sim, db, target, at) = game(false, &|w| w.fleet_policy.override_cease_fire = overrides);
                sim.fleet_ops4.rules.cease_fire_until = sim.clock + 100;
                assert_eq!(press(&mut sim, &db, target, at), overrides, "{profile:?}: under a cease-fire");
            }
        }
    }

    /// While its craft is held, the time of the gift stands still with the weapon's own timers: it acts as much later
    /// as the hold was long, also when the hold is longer than what the gift had left after the delay.
    #[test]
    fn a_hold_puts_off_a_granted_replaceweapon_and_the_end_of_its_grant() {
        const HOLD: Tick = 2 * HZ;
        for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            let mut uni = rule(1, &[(9, 1.0, 3.0)]);
            uni.extra_weapon = Some("fixture_extra".into());
            let (mut sim, db, source, target, ray) = uni_sim_of(profile, uni,
                |extra, _| self_starting(extra, 2 * HZ, |o| (o.keep_owner, o.concurrent_children) = (true, 1)));
            hit(&mut sim, &db, source, target, ray);
            // The ticks to its child, and to the end of the grant.
            let times = |sim: &Sim| {
                let (mut sim, mut child, mut end) = (sim.clone(), None, None);
                for tick in 1..=8 * HZ {
                    if step_saved(&mut sim, &db, 1).len() == 2 { child = child.or(Some(tick)); }
                    if statuses(&sim, target).is_empty() { end = end.or(Some(tick)); }
                }
                (child.expect("a child"), end.expect("the grant ends"))
            };
            let (child, end) = times(&sim);
            sim.specials.a1.pause(target, sim.clock + HOLD);
            assert_eq!(times(&sim), (child + HOLD, end + HOLD), "{profile:?}");
        }
    }

    /// Without `replacementKeepOwner` it takes the place of its carrier.
    #[test]
    fn a_granted_replaceweapon_replaces_its_carrier() {
        for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            let mut uni = rule(1, &[(9, 1.0, 3.0)]);
            uni.extra_weapon = Some("fixture_extra".into());
            let (mut sim, db, source, target, ray) = uni_sim_of(profile, uni, |extra, _| self_starting(extra, 0, |_| ()));
            hit(&mut sim, &db, source, target, ray);
            let left = step_saved(&mut sim, &db, HZ);
            assert!(left.len() == 1 && left[0] != target, "{profile:?}: {left:?}");
            assert_eq!(statuses(&sim, left[0]), vec![], "{profile:?}: the weapon is not handed on");
        }
    }

    /// A longer grant keeps the weapon's place in its delay cycle, and a new one begins at the first delay.
    #[test]
    fn a_granted_cannons_cycle_lasts_as_long_as_its_grant() {
        for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            let mut uni = rule(1, &[(9, 1.0, 2.0)]);
            uni.extra_weapon = Some("fixture_extra".into());
            uni.extra_timer_reset = false;
            let (mut sim, db, source, target, ray) = uni_sim_of(profile, uni, |extra, _| {
                extra.cannon_cycle = Some(sta_content::def::CannonCycleDef { delays: vec![3, 6], repeat_at: 0, ready_idle_reset: 0 });
            });
            let extra = db.key("fixture_extra").unwrap();
            let cycle = db.weapon(extra).unwrap().cannon_cycle.clone().unwrap();
            hit(&mut sim, &db, source, target, ray);
            assert_eq!(sim.specials.granted_cycle(target, extra), None, "{profile:?}");
            let mut place = CannonProgress::default();
            place.next_delay(0, &cycle);
            sim.specials.set_granted_cycle(target, extra, place);
            hit(&mut sim, &db, source, target, ray);
            run(&mut sim, &db, 3 * HZ);
            assert_eq!(sim.specials.granted_cycle(target, extra), Some(place), "{profile:?}: past the first grant's end");
            run(&mut sim, &db, 2 * HZ);
            assert_eq!(statuses(&sim, target), vec![], "{profile:?}: gone with its grant");
            hit(&mut sim, &db, source, target, ray);
            assert_eq!(sim.specials.granted_cycle(target, extra), None, "{profile:?}: a new weapon");
        }
    }

    #[test]
    fn the_effect_bar_rows_list_grants_and_slows_with_their_casters_and_times() {
        use crate::view::{EffectBarKind, EffectBarRow};
        for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            let mut uni = rule(1, &[(9, 1.0, 30.0)]);
            uni.extra_weapon = Some("fixture_extra".into());
            let (mut sim, db, source, target, ray) = uni_sim(profile, uni);
            let extra = db.key("fixture_extra").unwrap();
            hit(&mut sim, &db, source, target, ray);
            sim.apply_gravity_mine(target, source, ray, Fixed::from_f64(0.5));
            run(&mut sim, &db, 2 * HZ);
            let rows = sim.specials.effect_bar_rows(&db, sim.clock);
            assert_eq!(rows, vec![
                EffectBarRow { unit: target, kind: EffectBarKind::ExtraWeapon { granted: extra }, caster: ray, ticks_left: Some(28 * HZ) },
                EffectBarRow { unit: target, kind: EffectBarKind::Slow, caster: ray, ticks_left: None },
            ], "{profile:?}");
            run(&mut sim, &db, 28 * HZ);
            assert_eq!(sim.specials.effect_bar_rows(&db, sim.clock).len(), 1, "{profile:?}: the grant ran out, the slow stays");
        }
        // The other profiles have no bar.
        let (mut sim, db, source, target, ray) = uni_sim(Profile::Sta2Classic, rule(1, &[]));
        sim.apply_gravity_mine(target, source, ray, Fixed::from_f64(0.5));
        assert!(sim.specials.effect_bar_rows(&db, sim.clock).is_empty());
    }

    #[test]
    fn roots_applies_every_effect_once_at_ninety_nine() {
        let rows = [(0, 0.2, 1.0), (1, 0.3, 1.0), (4, 0.5, 1.0)];
        let (mut sim, db, source, target, ray) = uni_sim(Profile::Fo4, rule(hook_rules::ROOTS_EVERY_EFFECT, &rows));
        hit(&mut sim, &db, source, target, ray);
        for system in [Subsystem::Weapons, Subsystem::Engines, Subsystem::Sensors] {
            assert!(sim.specials.a2_held(target, system, HZ - 1), "{system:?}");
            assert!(!sim.specials.a2_held(target, system, HZ), "{system:?}: once, not summed");
        }
        assert!(!sim.specials.a2_held(target, Subsystem::Shields, 0));
        // Evolution rolls 99 times: the times add up to 99 s across the three.
        let (mut sim, db, source, target, ray) = uni_sim(Profile::FleetOps4, rule(hook_rules::ROOTS_EVERY_EFFECT, &rows));
        hit(&mut sim, &db, source, target, ray);
        let total: Tick = sim.specials.a2.effects.iter().filter(|e| e.target == target).map(|e| e.until).sum();
        assert_eq!(total, 99 * HZ);
    }
}
