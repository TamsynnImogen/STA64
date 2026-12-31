//! Gameplay for legacy effects used by the Armada I and II weapon classes.

use serde::{Deserialize, Serialize};
use sta_content::stock_special::{Aura, Beam, FieldKind, StockSpecial};
use sta_content::{A2Effect, A2SpecialDef, ContentDb, Profile, WeaponDef};
use sta_content::target_hardpoints::AimLocation;
use sta_core::{ContentKey, EntityId, Fixed, PlayerId, TICK_HZ, Tick, Vec3};

use super::{Effect, Shot, Specials, a1, target_in_reach};
use crate::Sim;
use crate::combat::weapons::flat;
use crate::command::Target;
use crate::relations::Diplomacy;
use crate::view::UnitFlags;
use crate::world::{Entity, EntityKind, NEUTRAL};

/// The class label of the planet object type, the only type whose planet query answers yes (read from
/// the executables, static).
const PLANET_CLASS: &str = "planet";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum Status {
    Slow(Fixed),
    Intel {
        observer: PlayerId,
        fleet: bool,
    },
    Override {
        previous: PlayerId,
        perceived: PlayerId,
        controller: PlayerId,
    },
    /// A push, which also switches the craft's engines off where `holds`.
    Drift {
        dx: Fixed,
        dz: Fixed,
        holds: bool,
    },
    Boost(u8),
    Disguise {
        previous: PlayerId,
        as_owner: PlayerId,
    },
    Nanites(PlayerId),
    Field {
        started: Tick,
    },
    Drones,
    Aura(u8),
    Assimilated(sta_core::ContentKey),
    Portal,
    Rogue,
}

impl Status {
    pub(super) fn matches(self, effect: StockSpecial) -> bool {
        matches!(
            (self, effect),
            (Self::Slow(_), StockSpecial::GravityMine { .. })
                | (
                    Self::Intel { .. },
                    StockSpecial::RomulanSpy
                        | StockSpecial::Clairvoyance
                        | StockSpecial::Beam {
                            effect: Beam::ClairvoyantLink,
                            ..
                        }
                )
                | (
                    Self::Override { .. },
                    StockSpecial::ComputerOverride | StockSpecial::Insanity
                )
                | (Self::Drift { .. }, StockSpecial::Repulsion { .. })
                | (Self::Boost(_), StockSpecial::SpeedBoost { .. })
                | (Self::Disguise { .. }, StockSpecial::HoloEmitter)
                | (Self::Nanites(_), StockSpecial::Nanites { .. })
                | (Self::Field { .. }, StockSpecial::Field { .. })
                | (Self::Drones, StockSpecial::Drones)
                | (Self::Aura(_), StockSpecial::Aura { .. })
                | (
                    Self::Assimilated(_),
                    StockSpecial::Beam {
                        effect: Beam::TechAssimilation { .. },
                        ..
                    } | StockSpecial::ShareTechnology
                )
                | (
                    Self::Portal | Self::Rogue,
                    StockSpecial::QuantumSingularity { .. }
                )
        )
    }

    pub(super) fn slot(self) -> Option<u8> {
        match self {
            Self::Boost(slot) | Self::Aura(slot) => Some(slot),
            _ => None,
        }
    }
}

impl Specials {
    pub(in crate::specials) fn stock_override_from(&self, source: EntityId, weapon: ContentKey, tick: Tick) -> bool {
        self.a2.effects.iter().any(|e| e.source == source && e.weapon == weapon && e.until > tick
            && matches!(e.status, super::Status::Stock(Status::Override { .. })))
    }

    /// Percent of normal travel speed left by a gravity mine.
    pub(crate) fn gravity_slow(&self, id: EntityId, tick: Tick) -> Option<Fixed> {
        self.a2.effects.iter().find_map(|e| match e.status {
            super::Status::Stock(Status::Slow(fraction)) if e.target == id && e.until > tick => {
                Some(fraction)
            }
            _ => None,
        })
    }

    pub(crate) fn stock_boost(&self, db: &ContentDb, id: EntityId, tick: Tick) -> Fixed {
        self.a2
            .effects
            .iter()
            .find_map(|e| {
                if e.target != id
                    || e.until <= tick
                    || !matches!(e.status, super::Status::Stock(Status::Boost(_)))
                {
                    return None;
                }
                match db.weapon(e.weapon)?.a2_special?.effect {
                    A2Effect::Stock(StockSpecial::SpeedBoost { multiplier }) => Some(multiplier),
                    _ => None,
                }
            })
            .unwrap_or(Fixed::ONE)
    }

    /// Roots: how many times faster `id` builds while its speed boost with a negative `speedModifier` is on, the
    /// factor's magnitude; `None` for any other object or game. The patched engine's build update looks up the
    /// first timed speed enhancer on the building object itself (a yard's or evolver's queue, a rig's site) and
    /// multiplies the build's time step by minus its factor when the factor is negative (read from the executable,
    /// static). Only the speed boost creates that enhancer, one at a time; recycling is not a build and is not
    /// boosted.
    pub(crate) fn build_boost(&self, db: &ContentDb, id: EntityId, tick: Tick) -> Option<Fixed> {
        if db.profile() != sta_content::Profile::Fo4 {
            return None;
        }
        let factor = self.a2.effects.iter().find_map(|e| {
            if e.target != id || e.until <= tick || !matches!(e.status, super::Status::Stock(Status::Boost(_))) {
                return None;
            }
            match db.weapon(e.weapon)?.a2_special?.effect {
                A2Effect::Stock(StockSpecial::SpeedBoost { multiplier }) => Some(multiplier),
                _ => None,
            }
        })?;
        (factor < Fixed::ZERO).then(|| factor.abs())
    }

    pub(crate) fn intel(
        &self,
        owner: PlayerId,
        tick: Tick,
    ) -> impl Iterator<Item = (EntityId, bool)> + '_ {
        self.a2.effects.iter().filter_map(move |e| match e.status {
            super::Status::Stock(Status::Intel { observer, fleet })
                if owner == observer && e.until > tick =>
            {
                Some((e.target, fleet))
            }
            super::Status::Fleet(super::fleet_ops4::Status::Spy(observer)) if owner == observer && e.until > tick => {
                Some((e.target, true))
            }
            _ => None,
        })
    }

    pub(crate) fn command_jammed(&self, owner: PlayerId, tick: Tick) -> bool {
        self.a2
            .effects
            .iter()
            .any(|e| e.status == super::Status::Stock(Status::Nanites(owner)) && e.until > tick)
    }

    pub(crate) fn assimilated(
        &self,
        id: EntityId,
    ) -> impl Iterator<Item = sta_core::ContentKey> + '_ {
        self.a2.assimilated(id)
    }

    pub(crate) fn rogue(&self, id: EntityId, tick: Tick) -> bool {
        self.a2.effects.iter().any(|e| {
            e.target == id
                && e.until > tick
                && matches!(
                    e.status,
                    super::Status::Stock(
                        Status::Rogue
                            | Status::Override {
                                controller: NEUTRAL,
                                ..
                            }
                    )
                )
        })
    }

    pub(crate) fn temporarily_controlled_by(&self, unit: &Entity, tick: Tick) -> Option<PlayerId> {
        self.a2.effects.iter().find_map(|e| match e.status {
            super::Status::Stock(Status::Override {
                previous,
                controller,
                ..
            }) if e.target == unit.id && unit.owner == controller && e.until > tick => {
                Some(previous)
            }
            _ => None,
        })
    }

    pub(crate) fn auras<'a>(
        &'a self,
        db: &'a ContentDb,
        units: &'a crate::world::Entities,
        tick: Tick,
        target: &'a Entity,
        dip: Diplomacy<'a>,
    ) -> impl Iterator<Item = Aura> + 'a {
        self.a2.effects.iter().filter_map(move |row| {
            if row.until <= tick || !matches!(row.status, super::Status::Stock(Status::Aura(_))) {
                return None;
            }
            let source = units.get(row.source)?;
            let weapon = db.weapon(row.weapon)?;
            if !dip.confirmed_ally(source.owner, target.owner)
                || !a1::in_range(source.pos, target.pos, weapon.range)
            {
                return None;
            }
            match weapon.a2_special?.effect {
                A2Effect::Stock(StockSpecial::Aura { effect, .. }) if !aura_skips(db, target, effect) => Some(effect),
                _ => None,
            }
        })
    }

    /// The craft each weapon enhancer and sensor scrambler aura reaches now, the objects whose speed boost runs and the
    /// craft a psionic insanity holds, ascending by craft then kind, each with the first casting weapon of its kind (in
    /// effect order): the renderer's wave lights. An aura's reach is [`Self::auras`]'s; the other two light the object
    /// they are on for as long as they run, a computer override lights nothing (read from the executable, static).
    pub(crate) fn aura_rows(&self, db: &ContentDb, units: &crate::world::Entities, tick: Tick, dip: Diplomacy<'_>) -> Vec<crate::view::AuraRow> {
        use crate::view::{AuraKind, AuraRow};
        let mut rows: Vec<AuraRow> = Vec::new();
        for row in &self.a2.effects {
            if row.until <= tick {
                continue;
            }
            let Some(weapon) = db.weapon(row.weapon) else { continue };
            let own = match (row.status, weapon.a2_special.map(|s| s.effect)) {
                (super::Status::Stock(Status::Boost(_)), _) => Some(AuraKind::Speed),
                (super::Status::Stock(Status::Override { .. }), Some(A2Effect::Stock(StockSpecial::Insanity))) => Some(AuraKind::Insanity),
                (super::Status::Stock(Status::Aura(_)), _) => None,
                _ => continue,
            };
            if let Some(kind) = own {
                if units.contains(row.target) && !rows.iter().any(|r| r.unit == row.target && r.kind == kind) {
                    rows.push(AuraRow { unit: row.target, kind, weapon: row.weapon });
                }
                continue;
            }
            let kind = match weapon.a2_special.map(|s| s.effect) {
                Some(A2Effect::Stock(StockSpecial::Aura { effect: Aura::Weapons { .. }, .. })) => AuraKind::Weapons,
                Some(A2Effect::Stock(StockSpecial::Aura { effect: Aura::Sensors { .. }, .. })) => AuraKind::Sensors,
                _ => continue,
            };
            let effect = if kind == AuraKind::Weapons { Aura::Weapons { damage: Fixed::ONE, range: Fixed::ONE } } else { Aura::Sensors { fraction: Fixed::ONE } };
            let Some(source) = units.get(row.source) else { continue };
            for e in units.iter() {
                if e.kind == EntityKind::Craft
                    && dip.confirmed_ally(source.owner, e.owner)
                    && a1::in_range(source.pos, e.pos, weapon.range)
                    && !aura_skips(db, e, effect)
                    && !rows.iter().any(|r| r.unit == e.id && r.kind == kind)
                {
                    rows.push(AuraRow { unit: e.id, kind, weapon: row.weapon });
                }
            }
        }
        rows.sort_by_key(|r| (r.unit, r.kind));
        rows
    }

    /// Craft whose cloak-enhancer timer runs, ascending. Rule (Armada II family, read from the
    /// executable, static; the Fleet Operations engines and Roots leave it): the enhancer starts
    /// the timer on every allied craft in its range that passes the cloak ability check (its
    /// device researched by its team, the pool holding `specialEnergyCost`, its weapons system
    /// not switched off), cloaked or not. While it runs, every cloak fire gate is open in every
    /// cloak state, firing does not end the cloak, and the craft is lit. It hides no craft.
    /// INTERIM: the engine keeps the timer a short fixed time after the craft leaves the range;
    /// STA64 ends it on the tick the craft leaves.
    pub(crate) fn cloak_enhanced(&self, db: &ContentDb, units: &crate::world::Entities, tick: Tick, dip: Diplomacy<'_>) -> Vec<EntityId> {
        if !self.any_aura(tick) {
            return Vec::new();
        }
        units.iter().filter(|e| self.enhanced_by_cloak_aura(db, units, tick, dip, e)).map(|e| e.id).collect()
    }

    fn any_aura(&self, tick: Tick) -> bool {
        self.a2.effects.iter().any(|row| row.until > tick && matches!(row.status, super::Status::Stock(Status::Aura(_))))
    }

    /// [`Specials::cloak_enhanced`] for one craft.
    pub(crate) fn enhanced_by_cloak_aura(&self, db: &ContentDb, units: &crate::world::Entities, tick: Tick, dip: Diplomacy<'_>, e: &Entity) -> bool {
        if e.kind != EntityKind::Craft || e.hull[0] <= Fixed::ZERO || !self.any_aura(tick) {
            return false;
        }
        let Some(def) = db.unit(e.def) else { return false };
        let Some((_, device)) = crate::specials::specials_of(db, def).find(|(kind, _)| *kind == crate::specials::SpecialKind::Cloak) else { return false };
        let switched_off = e.flags.contains(UnitFlags::WEAPONS_OFF) && self.muted.get(e.id).is_none()
            || self.a2_held(e.id, crate::command::Subsystem::Weapons, tick);
        !switched_off
            && self.energy_of(e.id).unwrap_or_else(|| self.max_energy(e.id, def)) >= device.energy_cost
            && self.auras(db, units, tick, e, dip).any(|aura| aura == Aura::Cloak)
            && crate::specials::a1::researched_in_world(db, units, dip, e, device)
    }

    /// Whether a field weapon made the object `id` and times its life.
    pub(crate) fn made_by_field_weapon(&self, id: EntityId) -> bool {
        self.a2.effects.iter().any(|e| e.target == id && matches!(e.status, super::Status::Stock(Status::Field { .. })))
    }

    pub(crate) fn generated_nebulae<'a>(
        &'a self,
        db: &'a ContentDb,
        units: &'a crate::world::Entities,
        tick: Tick,
    ) -> impl Iterator<Item = (sta_core::ContentKey, Vec3, Fixed)> + 'a {
        self.a2.effects.iter().filter_map(move |e| {
            let super::Status::Stock(Status::Field { started }) = e.status else {
                return None;
            };
            if e.until <= tick {
                return None;
            }
            let A2Effect::Stock(StockSpecial::Field {
                kind: FieldKind::Nebula,
                growth,
                shrink,
                scale,
            }) = db.weapon(e.weapon)?.a2_special?.effect
            else {
                return None;
            };
            let unit = units.get(e.target)?;
            let radius = db.unit(unit.def)?.special_hazard?.radius;
            Some((
                unit.def,
                unit.pos,
                radius * scale * field_fraction(tick, started, e.until, growth, shrink),
            ))
        })
    }

    /// The computer overrides that have hit and whose takeover still runs, for their visual (`OverrideVisual`): who
    /// fired, whom, with what, and on which tick it hit; in target order.
    pub(crate) fn override_visuals(&self, db: &ContentDb) -> Vec<crate::appearance::OverrideRow> {
        let mut rows: Vec<_> = self.a2.effects.iter().filter_map(|e| {
            if !matches!(e.status, super::Status::Stock(Status::Override { .. })) {
                return None;
            }
            let rule = db.weapon(e.weapon)?.a2_special?;
            matches!(rule.effect, A2Effect::Stock(StockSpecial::ComputerOverride)).then(|| crate::appearance::OverrideRow {
                target: e.target,
                source: e.source,
                weapon: e.weapon,
                hit: e.until.saturating_sub(rule.duration),
            })
        }).collect();
        rows.sort_unstable_by_key(|r| (r.target, r.hit));
        rows
    }

    /// The units a temporary takeover (computer override, psionic insanity) holds, with the owner it took them from,
    /// ascending id ([`crate::view::WorldView::real_owners`]). A takeover whose controller no longer owns the unit
    /// (a script or a capture moved it on) is left out, as its expiry leaves such a unit alone.
    pub(crate) fn real_owners(&self, units: &crate::world::Entities) -> Vec<(EntityId, PlayerId)> {
        let mut rows: Vec<_> = self.a2.effects.iter().filter_map(|e| match e.status {
            super::Status::Stock(Status::Override { previous, controller, .. })
                if units.get(e.target).is_some_and(|u| u.owner == controller) => Some((e.target, previous)),
            _ => None,
        }).collect();
        rows.sort_unstable_by_key(|row| row.0);
        rows.dedup_by_key(|row| row.0);
        rows
    }

    /// The black hole creators and flux waves at work, for their model ([`crate::appearance::ScaledShotRow`]).
    pub(crate) fn scaled_shots(&self, db: &ContentDb) -> Vec<crate::appearance::ScaledShotRow> {
        self.a2.shots.iter().filter_map(|shot| {
            let rule = db.weapon(shot.weapon)?.a2_special?;
            matches!(rule.effect, A2Effect::Stock(StockSpecial::Singularity { .. } | StockSpecial::FluxWave { .. })).then(|| {
                crate::appearance::ScaledShotRow {
                    weapon: shot.weapon,
                    owner: shot.owner,
                    at: shot.at,
                    opened: shot.expires.saturating_sub(rule.duration.max(1)),
                    ends: shot.expires,
                }
            })
        }).collect()
    }

    /// The nebula creators at work, for their light: each from the start of its cloud to the cloud's end, at the cloud's
    /// centre ([`crate::appearance::AppearanceView::nebula_creators`]).
    pub(crate) fn nebula_creators(&self, db: &ContentDb, units: &crate::world::Entities, tick: Tick) -> Vec<crate::appearance::ScaledShotRow> {
        self.a2.effects.iter().filter_map(|e| {
            let super::Status::Stock(Status::Field { started }) = e.status else { return None };
            let rule = db.weapon(e.weapon)?.a2_special?;
            if e.until <= tick || !matches!(rule.effect, A2Effect::Stock(StockSpecial::Field { kind: FieldKind::Nebula, .. })) {
                return None;
            }
            Some(crate::appearance::ScaledShotRow {
                weapon: e.weapon,
                owner: units.get(e.source).map_or(NEUTRAL, |u| u.owner),
                at: units.get(e.target)?.pos,
                opened: started,
                ends: e.until,
            })
        }).collect()
    }

    /// The model scales of the fields: Armada I's utritium ball, and the ion storm's growth in every profile
    /// ([`sta_content::stock_special::StormGrowth`]).
    pub(crate) fn field_model_scales(&self, db: &ContentDb, units: &crate::world::Entities, now: Tick) -> Vec<(EntityId, Fixed)> {
        let a1 = db.profile() == Profile::Sta1Classic;
        let mut scales: Vec<_> = self.a2.effects.iter().filter_map(|effect| {
            let super::Status::Stock(Status::Field { started }) = effect.status else { return None };
            let weapon = db.weapon(effect.weapon)?;
            if let Some(A2Effect::Stock(StockSpecial::Field { kind: FieldKind::IonStorm, .. })) = weapon.a2_special.map(|rule| rule.effect) {
                // Kept at the last count until the storm is removed (the step after its life ends), so it never
                // shows at the model's own size.
                let hazard = db.unit(units.get(effect.target)?.def)?.special_hazard?;
                let storm = hazard.storm?;
                let hold = super::field_time::storm_hold(&storm, started, effect.until);
                let count = storm.count_at(now.saturating_sub(started), hold).unwrap_or(1);
                return Some((effect.target, storm.step_size * Fixed::from_int(count as i32)));
            }
            if effect.until <= now || !a1 {
                return None;
            }
            Some((effect.target, weapon.a1_utritium_scale?))
        }).collect();
        scales.sort_unstable_by_key(|row| row.0);
        scales
    }
}

/// How many extra weapons (assimilated or granted) a craft class may carry: its `maxExtraWeapons`,
/// zero when the key is absent. The add routine adds only below it, and the tech-assimilation beam
/// is offered only below it (Armada II family; read from the executable, static; Armada I has no
/// such key).
pub(crate) fn extra_weapon_cap(def: &sta_content::UnitDef) -> usize {
    def.stats.max_extra_weapons.unwrap_or(0).clamp(0, 32) as usize
}

/// How far past the launcher's `range` the tech assimilation, shield disruptor and resource extraction
/// beams hold, edge to edge (an engine constant, read from the executable, static).
const BEAM_BREAK_FACTOR: f64 = 1.33;
/// How far past the launcher's `range` the accelerated plasma beam holds, edge to edge (an engine
/// constant, read from the executable, static).
const PLASMA_BEAM_BREAK_FACTOR: f64 = 1.5;

/// Whether a stock beam ends on distance this tick. The original checks every tick, in all Armada II
/// engines alike: the gap between the two bounding spheres (centre distance in three dimensions less
/// both class radii) against a multiple of the launcher's `range` as its class sets it, without
/// upgrades. The psionic, clairvoyant and colony beams have no distance break (read from the
/// executable, static).
fn beam_out_of_reach(db: &ContentDb, w: &WeaponDef, beam: Beam, source: &Entity, target: &Entity) -> bool {
    let factor = match beam {
        Beam::TechAssimilation { .. } | Beam::ShieldDisruptor | Beam::ResourceExtraction { .. } => BEAM_BREAK_FACTOR,
        Beam::PlasmaCannon { .. } => PLASMA_BEAM_BREAK_FACTOR,
        Beam::PsionicDisruption | Beam::ClairvoyantLink | Beam::Colony { .. } | Beam::BioPulse { .. } => return false,
    };
    crate::combat::weapons::sphere_gap(db, source, target) > w.range * Fixed::from_f64(factor)
}

impl Sim {
    pub(super) fn step_stock_beam(
        &mut self,
        db: &ContentDb,
        w: &WeaponDef,
        channel: &mut super::channel::Channel,
        source: &Entity,
        target: &Entity,
        rule: (Beam, Fixed, Fixed),
    ) -> bool {
        let (beam, drain, reach) = rule;
        if let Beam::BioPulse { .. } = beam {
            if reach > Fixed::ZERO && !a1::in_range(source.pos, target.pos, reach * Fixed::from_f64(1.33)) {
                return false;
            }
        } else if beam_out_of_reach(db, w, beam, source, target) {
            return false;
        }
        let ticks = Fixed::from_int(TICK_HZ as i32);
        // The bio pulse drains its main unit only once that unit has fired (below).
        if !matches!(beam, Beam::BioPulse { .. }) && !self.a2_channel_energy(source.id, drain / ticks) {
            return false;
        }
        let apply = |sim: &mut Sim, status, time| {
            sim.specials.a2.record_effect(Effect {
                target: target.id,
                source: source.id,
                weapon: w.key,
                status,
                until: sim.clock.saturating_add(time),
            });
        };
        use crate::command::Subsystem;
        match beam {
            Beam::ShieldDisruptor => apply(
                self,
                super::Status::Disable(Subsystem::Shields),
                u64::from(TICK_HZ),
            ),
            Beam::ClairvoyantLink => apply(
                self,
                super::Status::Stock(Status::Intel {
                    observer: source.owner,
                    fleet: false,
                }),
                u64::from(TICK_HZ) / 2,
            ),
            Beam::PsionicDisruption => {
                for sub in [Subsystem::Engines, Subsystem::Weapons] {
                    apply(self, super::Status::Disable(sub), 2);
                }
            }
            Beam::PlasmaCannon { crew, civilians } => {
                self.colonies.lose_population(target.id, civilians / ticks);
                self.a2_lose_crew(target.id, crew / ticks);
            }
            Beam::BioPulse { rate, min, max, .. } => {
                let support = self
                    .bio_pulse_support(db, source, w)
                    .take(usize::from(max))
                    .count();
                if support < usize::from(min) {
                    return false;
                }
                // From the main unit's shot on, the original drains its special energy at
                // `specialEnergyLossRate` a second and deals `damageRate` a second for every
                // ship of the group, the main unit included; the pulse ends once the energy is
                // gone (read from the executable, static).
                if self.clock >= channel.next_pulse {
                    let Some(pool) = self.specials.energy_mut(source.id) else {
                        return false;
                    };
                    *pool = (*pool - drain / ticks).max(Fixed::ZERO);
                    let spent = *pool <= Fixed::ZERO;
                    self.events.push(crate::event::SimEvent::Hit {
                        target: target.id,
                        by: source.id,
                        weapon: w.key,
                        facing: crate::combat::weapons::shield_facing(target, source.pos),
                        shield: Fixed::ZERO,
                        hull: rate * Fixed::from_int(support as i32 + 1) / ticks,
                        at: target.pos,
                    });
                    if spent {
                        return false;
                    }
                }
            }
            Beam::ResourceExtraction {
                rate,
                conversion,
                interval,
            } => {
                if self.clock >= channel.next_pulse {
                    channel.next_pulse = self.clock.saturating_add(interval);
                    let time =
                        Fixed::from_int(interval.min(86_400 * u64::from(TICK_HZ)) as i32) / ticks;
                    let amount = (rate * time).min(target.hull[0]);
                    let delivered =
                        self.economy
                            .collect_extracted(db, source, target, amount * conversion);
                    if delivered <= Fixed::ZERO {
                        return false;
                    }
                    self.events.push(crate::event::SimEvent::Hit {
                        target: target.id,
                        by: source.id,
                        weapon: w.key,
                        facing: 0,
                        shield: Fixed::ZERO,
                        hull: amount.min(delivered / conversion),
                        at: target.pos,
                    });
                }
            }
            Beam::Colony { rate } => {
                let Some(people) = self.planet_population(target.id) else {
                    return false;
                };
                let amount = source.crew.map_or(Fixed::ZERO, |c| {
                    (c[0] - Fixed::ONE).max(Fixed::ZERO).min(rate / ticks)
                });
                if amount <= Fixed::ZERO || !self.edit_planet_population(target.id, people + amount)
                {
                    return false;
                }
                self.a2_lose_crew(source.id, amount);
            }
            Beam::TechAssimilation { .. } => {
                if self.clock >= channel.next_pulse {
                    self.assimilate_weapon(db, source, target, w.key);
                    return false;
                }
                apply(self, super::Status::Disable(Subsystem::Engines), 2);
            }
        }
        true
    }

    // Stock data names the frigate and the participating battleship class.
    // An available battleship contributes while it stays in formation range.
    fn bio_pulse_support<'a>(
        &'a self,
        db: &ContentDb,
        source: &'a Entity,
        w: &'a WeaponDef,
    ) -> impl Iterator<Item = EntityId> + 'a {
        let battleship = w.stock_secondary.as_deref().and_then(|n| db.key(n));
        self.units.iter().filter_map(move |u| {
            (Some(u.def) == battleship
                && u.owner == source.owner
                && u.id != source.id
                && u.hull[0] > Fixed::ZERO
                && !u.is_unfinished()
                && !u.flags.contains(UnitFlags::WEAPONS_OFF)
                && !self.specials.stasis(u.id, self.clock)
                && a1::in_range(source.pos, u.pos, w.range))
            .then_some(u.id)
        })
    }

    fn assimilate_weapon(
        &mut self,
        db: &ContentDb,
        source: &Entity,
        target: &Entity,
        acquire: sta_core::ContentKey,
    ) {
        if let Some(taken) = self.assimilable_weapon(db, source, target) {
            self.add_assimilated(db, source.id, taken, acquire);
        }
    }

    /// Armada II family: the weapon a technology assimilation beam of `caster`'s takes from `target`, which its score
    /// for a computer player asks for too: the first one, in mount order and then the ones `target` took, that has an
    /// `assimilatable` technology, is available to `target` and that `caster` holds neither mounted nor taken, while
    /// `caster` carries fewer extra weapons than its class allows (read from the executables, static). STA64 can carry
    /// over a special only, so it passes over any other weapon.
    pub(in crate::specials) fn assimilable_weapon(&self, db: &ContentDb, caster: &Entity, target: &Entity) -> Option<ContentKey> {
        let own = db.unit(caster.def)?;
        if self.specials.assimilated(caster.id).count() >= extra_weapon_cap(own) {
            return None;
        }
        let held = |key: ContentKey| own.hardpoints.iter().any(|mount| mount.weapon.key == key)
            || self.specials.assimilated(caster.id).any(|taken| taken == key);
        let dip = Diplomacy::new(&self.players, &self.relations);
        let def = db.unit(target.def)?;
        def.hardpoints.iter().map(|mount| mount.weapon.key).chain(self.specials.assimilated(target.id)).find(|&key| {
            db.weapon(key).is_some_and(|w| {
                w.assimilatable.is_some()
                    && (w.a2_special.is_some() || w.a1_special.is_some())
                    && w.kind != sta_content::WeaponKind::PointDefence
                    && !held(key)
                    && self.a2_researched(db, target, w, dip)
            })
        })
    }

    /// Whether a shield-sharing technology weapon of `owner`'s would hand a weapon on from `donor` to another craft.
    pub(in crate::specials) fn shares_technology(&self, db: &ContentDb, owner: sta_core::PlayerId, donor: EntityId) -> bool {
        self.units.iter().any(|u| {
            u.owner == owner && u.hull[0] > Fixed::ZERO && !u.is_unfinished() && u.id != donor
                && db.unit(u.def).is_some_and(|def| self.specials.assimilated(u.id).count() < extra_weapon_cap(def))
                && self.specials.assimilated(donor).any(|key| !self.specials.assimilated(u.id).any(|held| held == key))
        })
    }

    fn add_assimilated(
        &mut self,
        db: &ContentDb,
        id: EntityId,
        weapon: sta_core::ContentKey,
        acquire: sta_core::ContentKey,
    ) -> bool {
        let Some(def) = self.units.get(id).and_then(|u| db.unit(u.def)) else {
            return false;
        };
        if self.specials.assimilated(id).count() >= extra_weapon_cap(def)
            || self.specials.assimilated(id).any(|key| key == weapon)
        {
            return false;
        }
        self.specials.a2.record_effect(Effect {
            source: id,
            target: id,
            weapon: acquire,
            until: Tick::MAX,
            status: super::Status::Stock(Status::Assimilated(weapon)),
        });
        true
    }

    pub(super) fn cast_stock(
        &mut self,
        db: &ContentDb,
        caster: &Entity,
        weapon: &WeaponDef,
        rule: A2SpecialDef,
        slot: u8,
        target: Target,
    ) -> Option<bool> {
        let A2Effect::Stock(effect) = rule.effect else {
            return None;
        };
        let launch = |shots: &mut Vec<Shot>, at, target, delay| {
            shots.push(Shot {
                source: caster.id,
                owner: caster.owner,
                target,
                weapon: weapon.key,
                at,
                expires: self.clock.saturating_add(delay),
                aim: EntityId::NONE,
            });
        };
        match effect {
            StockSpecial::GravityMine { .. } => {
                if target != Target::None {
                    return Some(false);
                }
                if a1::stock_gravity_mine(db, weapon) {
                    self.specials.a1.launch_mine(caster, weapon.key, self.clock, self.clock.saturating_add(rule.flight.max(1)));
                } else {
                    launch(&mut self.specials.a2.shots, caster.pos, EntityId(0), rule.flight.max(1));
                }
            }
            StockSpecial::SpeedBoost { .. } | StockSpecial::Aura { .. } => {
                // The speed boost has no station test in the Armada II family (read from the executable, static):
                // a station switches it on as a ship does, and Roots' yards build faster by a negative factor.
                let station_boost = matches!(effect, StockSpecial::SpeedBoost { .. })
                    && caster.kind == EntityKind::Station
                    && db.profile().is_armada2();
                if target != Target::None || (caster.kind != EntityKind::Craft && !station_boost) {
                    return Some(false);
                }
                self.specials.a2.record_effect(Effect {
                    target: caster.id,
                    source: caster.id,
                    weapon: weapon.key,
                    status: super::Status::Stock(if matches!(effect, StockSpecial::Aura { .. }) {
                        Status::Aura(slot)
                    } else {
                        Status::Boost(slot)
                    }),
                    // An aura that may switch itself off runs one pulse period at a time; the first pulse
                    // is at once.
                    until: aura_auto_off(db, weapon).map_or(Tick::MAX, |(period, _)| self.clock.saturating_add(period)),
                });
            }
            StockSpecial::Repulsion {
                cone_cos: Some(cos),
                ..
            } => {
                let Target::Point(point) = target else {
                    return Some(false);
                };
                let (mut direction, distance) = flat(caster.pos, point);
                if distance == Fixed::ZERO {
                    direction = caster.heading;
                }
                let dip = Diplomacy::new(&self.players, &self.relations);
                for unit in self
                    .units
                    .iter()
                    .filter(|u| u.kind == EntityKind::Craft && u.id != caster.id)
                {
                    if target_in_reach(db, weapon, rule, caster, unit, dip, weapon.range) {
                        let (dir, distance) = flat(caster.pos, unit.pos);
                        if distance == Fixed::ZERO
                            || dir.0 * direction.0 + dir.1 * direction.1 >= cos
                        {
                            launch(
                                &mut self.specials.a2.shots,
                                caster.pos,
                                unit.id,
                                rule.flight.max(1),
                            );
                        }
                    }
                }
            }
            StockSpecial::Field { kind, growth, .. } => {
                let Some(field) = weapon
                    .stock_object
                    .as_deref()
                    .and_then(|n| db.key(n))
                    .and_then(|k| db.unit(k))
                else {
                    return Some(false);
                };
                if field.special_hazard.is_none() {
                    return Some(false);
                }
                let point = match (kind, target) {
                    (FieldKind::Nebula, Target::None) => caster.pos,
                    (FieldKind::IonStorm | FieldKind::Ultritium, Target::Point(point)) => point,
                    _ => return Some(false),
                };
                let delay = if kind == FieldKind::IonStorm {
                    point_travel(caster.pos, point, weapon.shot_speed)
                } else {
                    0
                };
                if rule.flight > 0 && delay > rule.flight {
                    return Some(false);
                }
                launch(&mut self.specials.a2.shots, point, EntityId(0), delay);
                if kind == FieldKind::Nebula && growth > 0 && !self.engines_spared(caster.id) {
                    // The nebula creator switches its caster's engines off while the cloud grows
                    // (`growTime`; read from the executable, static).
                    self.specials.a2.record_effect(Effect {
                        target: caster.id,
                        source: caster.id,
                        weapon: weapon.key,
                        status: super::Status::Disable(crate::command::Subsystem::Engines),
                        until: self.clock.saturating_add(growth),
                    });
                }
            }
            StockSpecial::Singularity { .. } | StockSpecial::FluxWave { .. } => {
                // Both open at the shooter. A black hole creator with `centerEffectOnTarget` opens on its target
                // instead, unless the target is a planet; the flux wave never moves (read from the executables,
                // static). Only the planet object type answers the target's planet query: every other class, background
                // planets and moons included, takes the target's position.
                let point = match target {
                    Target::None => caster.pos,
                    Target::Entity(id) => match effect {
                        StockSpecial::Singularity { centred: true, .. } => self
                            .units
                            .get(id)
                            .filter(|u| !db.unit(u.def).is_some_and(|d| d.class.0 == PLANET_CLASS))
                            .map_or(caster.pos, |u| u.pos),
                        _ => caster.pos,
                    },
                    _ => return Some(false),
                };
                if matches!(effect, StockSpecial::Singularity { .. })
                    && caster.flags.contains(UnitFlags::IMMORTAL)
                {
                    return Some(false);
                }
                launch(
                    &mut self.specials.a2.shots,
                    point,
                    EntityId(0),
                    rule.duration.max(1),
                );
            }
            StockSpecial::NebulaFlux { .. } => {
                let Target::Point(point) = target else {
                    return Some(false);
                };
                if !self.in_nebula_at(point) {
                    return Some(false);
                }
                let delay = point_travel(caster.pos, point, weapon.shot_speed);
                if rule.flight > 0 && delay > rule.flight {
                    return Some(false);
                }
                launch(&mut self.specials.a2.shots, point, EntityId(0), delay);
            }
            StockSpecial::Beam {
                effect: Beam::BioPulse { min, .. },
                ..
            } => {
                if weapon.stock_object.as_deref().and_then(|n| db.key(n)) != Some(caster.def)
                    || self
                        .bio_pulse_support(db, caster, weapon)
                        .take(usize::from(min))
                        .count()
                        < usize::from(min)
                {
                    return Some(false);
                }
                return None;
            }
            StockSpecial::ShareTechnology => {
                let Target::Entity(donor) = target else {
                    return Some(false);
                };
                let weapons: Vec<_> = self.specials.assimilated(donor).collect();
                let recipients: Vec<_> = self
                    .units
                    .iter()
                    .filter(|u| {
                        u.owner == caster.owner
                            && u.hull[0] > Fixed::ZERO
                            && !u.is_unfinished()
                            && u.id != donor
                    })
                    .map(|u| u.id)
                    .collect();
                let mut shared = false;
                for id in recipients {
                    for &key in &weapons {
                        shared |= self.add_assimilated(db, id, key, weapon.key);
                    }
                }
                if !shared {
                    return Some(false);
                }
            }
            StockSpecial::CubeFusion {
                count,
                metal,
                reach,
            } => {
                return Some(
                    target == Target::None
                        && self.fuse_cubes(db, caster, weapon, count, metal, reach),
                );
            }
            StockSpecial::QuantumSingularity {
                min,
                max,
                step,
                sectors,
            } => {
                if target != Target::None {
                    return Some(false);
                }
                let (Some(portal), Some(vessel)) = (
                    weapon
                        .stock_object
                        .as_deref()
                        .and_then(|s| db.key(s))
                        .and_then(|k| db.unit(k)),
                    weapon
                        .stock_secondary
                        .as_deref()
                        .and_then(|s| db.key(s))
                        .and_then(|k| db.unit(k)),
                ) else {
                    return Some(false);
                };
                if portal.class.0 != "wormhole_obj"
                    || EntityKind::of_def(vessel) != EntityKind::Craft
                {
                    return Some(false);
                }
                let Some(point) = self.singularity_exit(caster, min, max, step, sectors) else {
                    return Some(false);
                };
                let Some(gate) =
                    self.spawn_unqueued_def(portal.key, NEUTRAL, point, caster.heading)
                else {
                    return Some(false);
                };
                let Some(ship) =
                    self.spawn_unqueued_def(vessel.key, NEUTRAL, point, caster.heading)
                else {
                    self.retire(gate);
                    return Some(false);
                };
                for (id, status, until) in [
                    (
                        gate,
                        Status::Portal,
                        self.clock.saturating_add(rule.duration.max(1)),
                    ),
                    (ship, Status::Rogue, Tick::MAX),
                ] {
                    self.specials.a2.record_effect(Effect {
                        target: id,
                        source: caster.id,
                        weapon: weapon.key,
                        status: super::Status::Stock(status),
                        until,
                    });
                }
            }
            _ => return None,
        }
        Some(true)
    }

    fn fuse_cubes(
        &mut self,
        db: &ContentDb,
        caster: &Entity,
        w: &WeaponDef,
        count: usize,
        metal: Fixed,
        reach: Fixed,
    ) -> bool {
        let (Some(fused), Some(part)) = (
            w.stock_object
                .as_deref()
                .and_then(|s| db.key(s))
                .and_then(|k| db.unit(k)),
            w.stock_secondary.as_deref().and_then(|s| db.key(s)),
        ) else {
            return false;
        };
        if caster.def != part
            || EntityKind::of_def(fused) != EntityKind::Craft
            || fused.a1_officer_upgrade_gain.is_some()
        {
            return false;
        }
        let mut ships = self
            .units
            .iter()
            .filter(|u| {
                u.id != caster.id
                    && u.owner == caster.owner
                    && u.def == part
                    && u.hull[0] > Fixed::ZERO
                    && !u.is_unfinished()
                    && a1::in_range(u.pos, caster.pos, reach)
                    && !self.specials.stasis(u.id, self.clock)
            })
            .map(|u| (flat(caster.pos, u.pos).1, u.id))
            .collect::<Vec<_>>();
        ships.sort_unstable();
        if ships.len() < count.saturating_sub(1) {
            return false;
        }
        if metal > Fixed::ZERO
            && !self
                .economy
                .spend(caster.owner, sta_content::resources::METAL as u8, metal)
        {
            return false;
        }
        let result = self
            .spawn_unqueued_def(fused.key, caster.owner, caster.pos, caster.heading)
            .expect("validated fusion class");
        self.autonomy.copy_to(caster.id, result);
        let parts: Vec<_> = ships.into_iter().take(count - 1).map(|(_, id)| id).chain([caster.id]).collect();
        self.events.push(crate::event::SimEvent::Transformed {
            old: parts.clone(),
            new: vec![result],
            how: sta_content::def::LogOrigin::Fused,
        });
        for part in parts {
            self.weapons.retarget_replacement_shots(db, &self.units, part, result);
            self.retire(part);
            self.events.push(crate::event::SimEvent::Replaced {
                old: part,
                new: result,
                select: part == caster.id,
            });
        }
        true
    }

    /// Where a quantum singularity opens (read from the executable, static; Armada II family,
    /// Roots' search unchanged): rings round the caster from `min` plus a uniform part of half
    /// `step`, out while the radius stays below `max`, `step` apart; on each ring `sectors`
    /// even steps of a full turn from a random start angle, both ends included (one try more than
    /// the whole part of `sectors`, one for `sectors` below 1), at the caster's height. The first point at least
    /// [`SINGULARITY_MAP_MARGIN`] inside the map and clear of other bodies is taken.
    /// **Interim:** the clearance is STA64's (body radius + 30), not the gate class's own
    /// placement test; a `step` of 0 or less tries one ring where the original never ends, and
    /// rings and tries are capped.
    pub(in crate::specials) fn singularity_exit(
        &mut self,
        caster: &Entity,
        min: Fixed,
        max: Fixed,
        step: Fixed,
        sectors: Fixed,
    ) -> Option<Vec3> {
        const MAX_RINGS: u32 = 128;
        const MAX_TRIES: i64 = 360;
        let tau = Fixed::from_bits(26_986_075_409);
        let unit = |r: u64| Fixed::from_bits((r % (1 << 32)) as i64);
        let mut radius = min + step / Fixed::from_int(2) * unit(self.rng.next_u64());
        let start = tau * unit(self.rng.next_u64());
        let (tries, turn) = if sectors >= Fixed::ONE {
            (sectors.to_bits().div_euclid(1 << 32).min(MAX_TRIES) + 1, tau / sectors)
        } else {
            (1, Fixed::ZERO)
        };
        let margin = Fixed::from_int(SINGULARITY_MAP_MARGIN);
        let mut rings = 0;
        while radius < max && rings < MAX_RINGS {
            for k in 0..tries {
                let dir = crate::kinematics::rotate_by((Fixed::ONE, Fixed::ZERO), start + turn * Fixed::from_int(k as i32));
                let point = Vec3 {
                    x: caster.pos.x + dir.0 * radius,
                    z: caster.pos.z + dir.1 * radius,
                    ..caster.pos
                };
                if self.bounds.is_none_or(|(lo, hi)| {
                    point.x >= lo.x + margin && point.x <= hi.x - margin && point.z >= lo.z + margin && point.z <= hi.z - margin
                }) && self.units.iter().all(|u| {
                    !a1::in_range(point, u.pos, self.body_radius(u.def) + Fixed::from_int(30))
                }) {
                    return Some(point);
                }
            }
            if step <= Fixed::ZERO {
                break;
            }
            radius = radius + step;
            rings += 1;
        }
        None
    }

    pub(super) fn step_stock_point(
        &mut self,
        db: &ContentDb,
        w: &WeaponDef,
        rule: A2SpecialDef,
        mut shot: Shot,
        effect: StockSpecial,
    ) -> bool {
        match effect {
            StockSpecial::Field { kind, .. } => {
                // One fired at a unit follows it; with the unit gone it goes where the unit was last.
                if let Some(unit) = self.units.get(shot.aim) {
                    shot.at = unit.pos;
                }
                if shot.expires > self.clock {
                    self.specials.a2.shots.push(shot);
                } else if let Some(def) = w
                    .stock_object
                    .as_deref()
                    .and_then(|name| db.key(name))
                    .and_then(|key| db.unit(key))
                    && let Some(hazard) = def.special_hazard
                {
                    let owner = if kind == FieldKind::Ultritium {
                        shot.owner
                    } else {
                        NEUTRAL
                    };
                    // An ion storm grows, holds for its `lifeTimer` and shrinks, one count per step
                    // ([`sta_content::stock_special::StormGrowth`]).
                    let life = if kind == FieldKind::Nebula {
                        rule.duration
                    } else if let Some(storm) = hazard.storm.filter(|_| kind == FieldKind::IonStorm) {
                        storm.life(hazard.lifetime)
                    } else {
                        hazard.lifetime
                    };
                    if let Some(id) =
                        self.spawn_unqueued_def(def.key, owner, shot.at, (Fixed::ZERO, Fixed::ONE))
                    {
                        self.specials.a2.record_effect(Effect {
                            target: id,
                            source: shot.source,
                            weapon: w.key,
                            status: super::Status::Stock(Status::Field { started: self.clock }),
                            until: self.clock.saturating_add(life.max(1)),
                        });
                        // The field's effect is its one timer (a script may rewrite it), so the
                        // class expiry a spawned ball gets is dropped.
                        self.start_effects.drop_expiry(id);
                    }
                }
            }
            StockSpecial::Singularity {
                radius,
                start,
                growth,
                shrink,
                ..
            } => {
                if shot.expires > self.clock {
                    if self.units.contains(shot.source) {
                        self.despawn(shot.source, Some(shot.source));
                    }
                    let frac = field_fraction(
                        self.clock,
                        shot.expires.saturating_sub(rule.duration.max(1)),
                        shot.expires,
                        growth,
                        shrink,
                    );
                    self.stock_area_damage(
                        shot,
                        start + (radius - start) * frac,
                        w.damage / Fixed::from_int(TICK_HZ as i32),
                        |_| true,
                    );
                    self.specials.a2.shots.push(shot);
                }
            }
            StockSpecial::NebulaFlux { radius, damage } => {
                if shot.expires > self.clock {
                    self.specials.a2.shots.push(shot);
                } else {
                    let inside = self.nebula_contents();
                    self.nebula_flux_hits(shot, radius, damage, &inside);
                }
            }
            StockSpecial::FluxWave {
                radius,
                start,
                growth,
                shrink,
                disable,
                ..
            } => {
                if shot.expires > self.clock {
                    let radius = start
                        + (radius - start)
                            * field_fraction(
                            self.clock,
                            shot.expires.saturating_sub(rule.duration.max(1)),
                            shot.expires,
                            growth,
                            shrink,
                        );
                    let dip = Diplomacy::new(&self.players, &self.relations);
                    for u in self.units.iter().filter(|u| {
                        u.kind == EntityKind::Craft
                            && u.hull[0] > Fixed::ZERO
                            && dip.view(shot.owner, u.owner) == crate::view::Relation::Enemy
                            && a1::in_range(shot.at, u.pos, radius)
                    }) {
                        for system in [
                            crate::command::Subsystem::Engines,
                            crate::command::Subsystem::Weapons,
                        ] {
                            self.specials.a2.record_effect(Effect {
                                target: u.id,
                                source: shot.source,
                                weapon: w.key,
                                status: super::Status::Disable(system),
                                until: self.clock.saturating_add(disable.max(1)),
                            });
                        }
                    }
                    self.specials.a2.shots.push(shot);
                }
            }
            _ => return false,
        }
        true
    }

    pub(super) fn stock_area_damage(
        &mut self,
        shot: Shot,
        radius: Fixed,
        damage: Fixed,
        affects: impl Fn(&Entity) -> bool,
    ) {
        if radius <= Fixed::ZERO || damage <= Fixed::ZERO {
            return;
        }
        self.events.extend(
            self.units
                .iter()
                .filter(|u| {
                    matches!(u.kind, EntityKind::Craft | EntityKind::Station)
                        && u.hull[0] > Fixed::ZERO
                        && a1::in_range(shot.at, u.pos, radius)
                        && affects(u)
                })
                .map(|u| crate::event::SimEvent::Hit {
                    target: u.id,
                    by: shot.source,
                    weapon: shot.weapon,
                    facing: crate::combat::weapons::shield_facing(u, shot.at),
                    shield: Fixed::ZERO,
                    hull: damage,
                    at: u.pos,
                }),
        );
    }

    /// The nebula flux's one blast (read from the executable, static; Armada II family): every
    /// live craft or station in the square box of +-`range` around the hit point (X and Z, no
    /// circle) takes one hit of `damage` for each kind of nebula it is in, none outside a nebula.
    fn nebula_flux_hits(&mut self, shot: Shot, range: Fixed, damage: Fixed, inside: &crate::nebula::Inside) {
        if range <= Fixed::ZERO || damage <= Fixed::ZERO {
            return;
        }
        let hits: Vec<_> = self
            .units
            .iter()
            .filter(|u| {
                matches!(u.kind, EntityKind::Craft | EntityKind::Station)
                    && u.hull[0] > Fixed::ZERO
                    && (u.pos.x - shot.at.x).abs() <= range
                    && (u.pos.z - shot.at.z).abs() <= range
            })
            .flat_map(|u| {
                let hit = crate::event::SimEvent::Hit {
                    target: u.id,
                    by: shot.source,
                    weapon: shot.weapon,
                    facing: crate::combat::weapons::shield_facing(u, shot.at),
                    shield: Fixed::ZERO,
                    hull: damage,
                    at: u.pos,
                };
                std::iter::repeat_n(hit, inside.kinds(u.id))
            })
            .collect();
        self.events.extend(hits);
    }

    pub(super) fn mine_target(
        &self,
        db: &ContentDb,
        w: &WeaponDef,
        shot: Shot,
        radius: Fixed,
    ) -> Option<EntityId> {
        if super::super::rules::mine_picks_enemies(db.profile()) {
            return self.mine_takes(db, w, (shot.source, shot.owner), shot.at, radius);
        }
        let dip = Diplomacy::new(&self.players, &self.relations);
        self.units
            .iter()
            .filter(|u| {
                (u.kind == EntityKind::Craft
                    || u.kind == EntityKind::Station && w.base.can_attack_stations == Some(true))
                    && u.hull[0] > Fixed::ZERO
                    && !u.is_unfinished()
                    && dip.view(shot.owner, u.owner) == crate::view::Relation::Enemy
                    && !self.specials.hidden_from_mines(db, u)
                    && db.unit(u.def).is_some_and(|d| super::valid_def(w, d))
                    && a1::in_range(shot.at, u.pos, radius)
            })
            .min_by_key(|u| (flat(shot.at, u.pos).1, u.id))
            .map(|u| u.id)
    }

    pub(in crate::specials) fn apply_gravity_mine(&mut self, target: EntityId, source: EntityId, weapon: ContentKey, fraction: Fixed) {
        let cumulative = self.specials.gravity_slow(target, self.clock).unwrap_or(Fixed::ONE) * fraction;
        self.specials.a2.effects.retain(|e| {
            e.target != target || !matches!(e.status, super::Status::Stock(Status::Slow(_)))
        });
        self.specials.a2.record_effect(Effect {
            target, source, weapon, status: super::Status::Stock(Status::Slow(cumulative)), until: Tick::MAX,
        });
    }

    pub(super) fn impact_stock(
        &mut self,
        db: &ContentDb,
        w: &WeaponDef,
        rule: A2SpecialDef,
        shot: Shot,
        effect: StockSpecial,
    ) -> Option<Status> {
        let unit = self.units.get(shot.target)?.clone();
        let status = match effect {
            StockSpecial::GravityMine { fraction, .. } => {
                self.apply_gravity_mine(unit.id, shot.source, w.key, fraction);
                return None;
            }
            StockSpecial::RomulanSpy | StockSpecial::Clairvoyance => Status::Intel {
                observer: shot.owner,
                fleet: effect == StockSpecial::RomulanSpy
                    && db
                        .unit(unit.def)
                        .is_some_and(|d| d.is_starbase || d.class.0 == "starbase"),
            },
            StockSpecial::ComputerOverride | StockSpecial::Insanity => {
                let race = db.rules().race_boarding(self.unit_race(unit.id).unwrap_or(""));
                // Psionic insanity takes a unit whose race has `affectedByPsionicInsanity` set and
                // that has at least one crew aboard; `canBeCommandeered` does not gate it (read from
                // the executable, static; Armada II and every Fleet Operations engine alike).
                let open = if effect == StockSpecial::Insanity {
                    race.affected_by_psionic_insanity && unit.crew.is_some_and(|[now, _]| now >= Fixed::ONE)
                } else {
                    race.can_be_commandeered
                };
                if unit.kind != EntityKind::Craft
                    || !open
                    || self.specials.a2.effects.iter().any(|e| {
                        e.target == unit.id
                            && matches!(e.status, super::Status::Stock(Status::Override { .. }))
                    })
                {
                    return None;
                }
                let controller = if effect == StockSpecial::Insanity {
                    NEUTRAL
                } else {
                    shot.owner
                };
                let perceived = self.perceived_owner(unit.id)?;
                if unit.owner == controller
                    || !self.transfer_owner(PlayerId::SCRIPT, unit.id, controller)
                {
                    return None;
                }
                self.set_perceived_owner(unit.id, controller);
                Status::Override {
                    previous: unit.owner,
                    perceived,
                    controller,
                }
            }
            StockSpecial::Repulsion { force, .. } if unit.kind == EntityKind::Craft => {
                let from = self.units.get(shot.source).map_or(shot.at, |s| s.pos);
                let (direction, _) = flat(from, unit.pos);
                Status::Drift {
                    dx: direction.0 * force,
                    dz: direction.1 * force,
                    holds: !self.engines_spared(unit.id),
                }
            }
            StockSpecial::HoloEmitter if self.hologram_takes(db, &unit, shot.owner) => {
                if self.specials.a2.effects.iter().any(|e| {
                    e.target == unit.id
                        && matches!(e.status, super::Status::Stock(Status::Disguise { .. }))
                }) {
                    return None;
                }
                let previous = self.perceived_owner(unit.id)?;
                if !self.set_perceived_owner(unit.id, shot.owner) {
                    return None;
                }
                if crate::specials::rules::hologram_stops_its_target(db.profile()) {
                    self.give_stop(PlayerId::SCRIPT, unit.id);
                }
                Status::Disguise {
                    previous,
                    as_owner: shot.owner,
                }
            }
            StockSpecial::Nanites { ai_duration, .. } if unit.owner.is_player() => {
                if self.specials.command_jammed(unit.owner, self.clock) {
                    return None;
                }
                let timer = if self.ai_seats.contains(&unit.owner) {
                    ai_duration
                } else {
                    rule.duration
                };
                self.specials.a2.record_effect(Effect {
                    target: unit.id,
                    source: shot.source,
                    weapon: w.key,
                    status: super::Status::Stock(Status::Nanites(unit.owner)),
                    until: self.clock.saturating_add(timer.max(1)),
                });
                return None;
            }
            StockSpecial::Drones => Status::Drones,
            _ => return None,
        };
        Some(status)
    }

    /// Whether a hologram emitter fired for `team` disguises `unit` ([`crate::specials::rules::hologram_takes_stations`]).
    fn hologram_takes(&self, db: &ContentDb, unit: &Entity, team: PlayerId) -> bool {
        if !crate::specials::rules::hologram_takes_stations(db.profile()) {
            return unit.kind == EntityKind::Craft;
        }
        matches!(unit.kind, EntityKind::Craft | EntityKind::Station)
            && unit.owner != team
            && !db.unit(unit.def).is_some_and(|def| def.is_starbase)
    }

    pub(super) fn step_stock(&mut self, db: &ContentDb, effect: Effect, status: Status) -> bool {
        let tick_rate = Fixed::from_int(TICK_HZ as i32);
        match status {
            Status::Drift { dx, dz, .. } => {
                let Some(unit) = self.units.get(effect.target) else {
                    return false;
                };
                if !self.specials.stasis(unit.id, self.clock) {
                    let at = Vec3 {
                        x: unit.pos.x + dx / tick_rate,
                        z: unit.pos.z + dz / tick_rate,
                        ..unit.pos
                    };
                    self.edit_position(unit.id, at);
                }
            }
            Status::Boost(_) | Status::Aura(_) => {
                let Some(w) = db.weapon(effect.weapon) else {
                    return false;
                };
                let Some(u) = self.units.get(effect.target) else {
                    return false;
                };
                let cloak_only = db.profile().is_armada2() && db.unit(u.def)
                    .is_some_and(|def| self.specials.cloak_only_weapon_hold(db, u.id, def, &self.subsystems));
                if u.flags.contains(UnitFlags::WEAPONS_OFF) && !cloak_only && !super::super::weapon_hold::overrides(w) || u.hull[0] <= Fixed::ZERO {
                    return false;
                }
                if !self.specials.stasis(u.id, self.clock) {
                    let rate = w.energy_cost / tick_rate;
                    if rate > Fixed::ZERO {
                        let Some(energy) = self.specials.energy_mut(u.id) else {
                            return false;
                        };
                        *energy = (*energy - rate).max(Fixed::ZERO);
                        if *energy == Fixed::ZERO {
                            return false;
                        }
                    }
                }
                if let Some(timing) = aura_auto_off(db, w) {
                    return self.aura_pulse_check(db, effect, timing);
                }
            }
            Status::Drones => {
                let Some(w) = db.weapon(effect.weapon) else {
                    return false;
                };
                let Some(drones) = w.drones.as_deref() else {
                    return false;
                };
                if let Some(unit) = self.units.get(effect.target) {
                    let (damage, variance, crew_loss) = drones.against(db.unit(unit.def).map_or("", |d| d.odf.as_str()));
                    let hull = drone_damage(damage, variance);
                    if hull > Fixed::ZERO {
                        // No hit of a shot: it names neither the ship nor the weapon, nobody is credited, and its
                        // location is the hull, never rolled (read from the executable, static).
                        self.specials.a2.blast_hits.push((self.events.len(), crew_loss, None, Some(AimLocation::Hull)));
                        self.events.push(crate::event::SimEvent::Hit {
                            target: unit.id,
                            by: EntityId::NONE,
                            weapon: ContentKey::NONE,
                            facing: 0,
                            shield: Fixed::ZERO,
                            hull,
                            at: unit.pos,
                        });
                    }
                }
            }
            Status::Rogue
            | Status::Override {
                controller: NEUTRAL,
                ..
            } => {
                let Some(u) = self.units.get(effect.target) else {
                    return false;
                };
                if u.owner != NEUTRAL {
                    return false;
                }
                let pos = u.pos;
                let closest = self
                    .units
                    .iter()
                    .filter(|t| {
                        t.owner != NEUTRAL
                            && t.hull[0] > Fixed::ZERO
                            && matches!(t.kind, EntityKind::Craft | EntityKind::Station)
                            && !t.flags.contains(UnitFlags::CLOAKED)
                    })
                    .min_by_key(|t| (flat(pos, t.pos).1, t.id))
                    .map(|t| (t.id, t.pos));
                if let Some((id, point)) = closest {
                    self.weapons.set_attack(effect.target, id);
                    if !a1::in_range(pos, point, Fixed::from_int(200)) {
                        self.set_target(effect.target, Some(point));
                    }
                }
            }
            Status::Field { started } => {
                let Some(w) = db.weapon(effect.weapon) else {
                    return false;
                };
                let Some(unit) = self.units.get(effect.target) else {
                    return false;
                };
                let Some(hazard) = db.unit(unit.def).and_then(|def| def.special_hazard) else {
                    return false;
                };
                let Some(A2Effect::Stock(StockSpecial::Field {
                    kind,
                    growth,
                    shrink,
                    scale,
                })) = w.a2_special.map(|rule| rule.effect)
                else {
                    return false;
                };
                // In every original game the ultritium ball does its damage through its own area cannon
                // ([`crate::combat::effect_objects`], Armada I's in `a1_area_cannon`): the spawning beam leaves no
                // second one. Native has no such object fire and keeps the aura.
                // A shrinking ion storm does no more harm: the original ends its hold by flagging off what it
                // affects (read from the executable, static; that the flag ends the damage is inferred).
                let shrinking = kind == FieldKind::IonStorm && hazard.storm.is_some_and(|storm| {
                    let hold = super::field_time::storm_hold(&storm, started, effect.until);
                    self.clock.saturating_sub(started) > Tick::from(storm.steps).saturating_add(hold)
                });
                if kind != FieldKind::Nebula && !shrinking && !(kind == FieldKind::Ultritium && crate::combat::rules::ultritium_ball_fires(db.profile())) {
                    let frac = field_fraction(self.clock, started, effect.until, growth, shrink);
                    let radius = hazard.radius * (Fixed::ONE + (scale - Fixed::ONE) * frac);
                    let damage = if kind == FieldKind::IonStorm {
                        hazard.damage / tick_rate
                    } else {
                        hazard.damage
                    };
                    let field = Shot {
                        source: effect.source,
                        target: unit.id,
                        owner: unit.owner,
                        weapon: w.key,
                        at: unit.pos,
                        expires: effect.until,
                        aim: EntityId::NONE,
                    };
                    self.stock_area_damage(field, radius, damage, |u| {
                        kind == FieldKind::IonStorm || u.owner != field.owner
                    });
                }
            }
            _ => {}
        }
        true
    }

    pub(super) fn expire_stock(&mut self, effect: Effect, status: Status) {
        match status {
            Status::Override {
                previous,
                perceived,
                controller,
            } if self
                .units
                .get(effect.target)
                .is_some_and(|u| u.owner == controller) =>
            {
                let owner = if self.victory.is_eliminated(previous) {
                    NEUTRAL
                } else {
                    previous
                };
                if self.transfer_owner(PlayerId::SCRIPT, effect.target, owner) {
                    self.set_perceived_owner(effect.target, perceived);
                }
            }
            Status::Disguise { previous, as_owner }
                if self.perceived_owner(effect.target) == Some(as_owner) =>
            {
                self.set_perceived_owner(effect.target, previous);
            }
            Status::Field { .. } | Status::Portal => {
                self.retire(effect.target);
            }
            _ => {}
        }
    }
}

fn field_fraction(tick: Tick, started: Tick, until: Tick, growth: Tick, shrink: Tick) -> Fixed {
    let ratio = |num, den| {
        if den == 0 || num >= den {
            Fixed::ONE
        } else {
            Fixed::from_bits(((i128::from(num) << 32) / i128::from(den)) as i64)
        }
    };
    ratio(tick.saturating_sub(started), growth).min(ratio(until.saturating_sub(tick), shrink))
}

/// Drones: how often a second their damage counts (read from the executable, static).
pub(in crate::specials) const DRONE_HITS_PER_SECOND: i32 = 10;
/// Drones: `damageVariance` is divided by this and added (read from the executable, static).
pub(in crate::specials) const DRONE_VARIANCE_DIVISOR: i32 = 2;

/// The drones' damage of one tick: `damageBase` and a fixed share of `damageVariance`, without a draw, times a fixed
/// factor per second (read from the executable, static; the Fleet Operations engines and hooks and Roots leave the
/// routine alone).
fn drone_damage(damage: Fixed, variance: Fixed) -> Fixed {
    // Divided first: the largest value a file may give stays in range.
    (damage + variance / Fixed::from_int(DRONE_VARIANCE_DIVISOR)) / Fixed::from_int(TICK_HZ as i32) * Fixed::from_int(DRONE_HITS_PER_SECOND)
}

fn point_travel(from: Vec3, to: Vec3, speed: Fixed) -> Tick {
    if speed <= Fixed::ZERO {
        return 0;
    }
    let distance = flat(from, to).1;
    (u128::from(distance.to_bits().max(0) as u64) * u128::from(TICK_HZ))
        .div_ceil(u128::from(speed.to_bits() as u64)) as Tick
}

/// How far inside the map a quantum singularity must open (read from the executable, static).
const SINGULARITY_MAP_MARGIN: i32 = 100;

/// Roots (`Fo4`): the `avoidanceClass` values that keep an allied craft out of the weapon enhancer's
/// and the sensor scrambler's aura. Rule (read from the Roots executable, static): the enhancer
/// skips an ally of the first two values, the scrambler an ally of the last two; the cloak aura and
/// the other profiles skip nobody (they read the key for obstacle avoidance only).
const ROOTS_ENHANCER_SKIP_CLASSES: [i32; 2] = [124, 125];
const ROOTS_SCRAMBLER_SKIP_CLASSES: [i32; 2] = [123, 124];

/// Roots: the `hitChanceMod` value that makes a ranged affector switch itself off when nobody near it is
/// under attack (read from the executable, static).
pub(crate) const AURA_AUTO_OFF_MODE: i32 = 3;

/// Roots: seconds without an attack on the affector's owner or on an ally in its scanner range after
/// which that affector switches itself off (read from the executable, static).
const AURA_AUTO_OFF_QUIET_SECONDS: f64 = 10.0;

/// Roots: the pulse timer value under which the affector runs its check. While the timer is below it
/// the timer runs down at twice the rate, and each update checks until it runs out (read from the
/// executable, static).
pub(crate) const AURA_AUTO_OFF_WINDOW_SECONDS: f64 = 0.25;

/// How often a ranged affector's pulse comes round, in ticks, for its `timeBetween` of `interval` ticks. Stock
/// Armada II, Fleet Operations 3.x and 4: the interval. Roots (read from the executable, static): the pulse
/// timer runs at twice its rate through its last [`AURA_AUTO_OFF_WINDOW_SECONDS`] for every affector, so a
/// period is the interval less half the window (at least one tick). The render's pulse ring beats by it.
pub fn affector_pulse_period(profile: Profile, interval: Tick) -> Tick {
    if profile != Profile::Fo4 {
        return interval;
    }
    let window = interval.min(sta_core::seconds_to_ticks(AURA_AUTO_OFF_WINDOW_SECONDS)) / 2;
    interval.saturating_sub(window).max(1)
}

/// Roots' auto-off aura: its pulse period and its check window, in ticks, or `None` for an aura that
/// stays on. Only Roots has the rule, for an affector whose `hitChanceMod` is [`AURA_AUTO_OFF_MODE`]
/// (read from the executable, static); the other games run the stock affector, which never checks.
/// The timer, set to `timeBetween` at each pulse, runs at the normal rate down to the window and at
/// twice the rate through it, so a period is the interval less half the window, and the last half
/// window of each period is checked.
pub(super) fn aura_auto_off(db: &ContentDb, w: &WeaponDef) -> Option<(Tick, Tick)> {
    match w.a2_special.map(|rule| rule.effect) {
        Some(A2Effect::Stock(StockSpecial::Aura { interval, .. }))
            if db.profile() == Profile::Fo4 && w.base.hit_chance_mode == AURA_AUTO_OFF_MODE =>
        {
            let window = interval.min(sta_core::seconds_to_ticks(AURA_AUTO_OFF_WINDOW_SECONDS)) / 2;
            Some((affector_pulse_period(db.profile(), interval), window.max(1)))
        }
        _ => None,
    }
}

impl Sim {
    /// Roots' auto-off aura ([`aura_auto_off`]): its row's `until` is its next pulse. In the check
    /// window before it, the aura switches off at once unless its owner, or an allied craft that is
    /// not dying and whose centre lies in the square of half-width the owner's scanner range round it,
    /// was attacked by an enemy within [`AURA_AUTO_OFF_QUIET_SECONDS`]; at the pulse it runs on for
    /// another period (read from the executable, static). Returns whether it stays on.
    fn aura_pulse_check(&mut self, db: &ContentDb, effect: Effect, (period, window): (Tick, Tick)) -> bool {
        let left = effect.until.saturating_sub(self.clock);
        if left > window {
            return true;
        }
        let Some(owner) = self.units.get(effect.target) else {
            return false;
        };
        let quiet = sta_core::seconds_to_ticks(AURA_AUTO_OFF_QUIET_SECONDS);
        let attacked = |e: &Entity| self.alerts.since_hit(e.id, self.clock).is_some_and(|age| age < quiet);
        let reach = crate::sensors::range_override(owner, Some(db), &self.subsystems, &self.specials, self.clock)
            .unwrap_or_else(|| crate::sensors::range(owner, Some(db)));
        let dip = Diplomacy::new(&self.players, &self.relations);
        let busy = attacked(owner)
            || self.units.iter().any(|e| {
                e.id != owner.id
                    && e.kind == EntityKind::Craft
                    && !e.flags.contains(UnitFlags::DYING)
                    && dip.confirmed_ally(owner.owner, e.owner)
                    && (e.pos.x - owner.pos.x).abs() <= reach
                    && (e.pos.z - owner.pos.z).abs() <= reach
                    && attacked(e)
            });
        if busy && left == 1 && let Some(row) = self.specials.a2.effects.iter_mut().find(|e| **e == effect) {
            row.until = row.until.saturating_add(period);
        }
        busy
    }
}

/// Whether `aura` passes over `target` for its `avoidanceClass` tag (Roots only).
fn aura_skips(db: &ContentDb, target: &Entity, aura: Aura) -> bool {
    if db.profile() != sta_content::Profile::Fo4 {
        return false;
    }
    let skipped: &[i32] = match aura {
        Aura::Weapons { .. } => &ROOTS_ENHANCER_SKIP_CLASSES,
        Aura::Sensors { .. } => &ROOTS_SCRAMBLER_SKIP_CLASSES,
        _ => return false,
    };
    db.unit(target.def).and_then(|d| d.stats.avoidance_class).is_some_and(|c| skipped.contains(&c))
}
