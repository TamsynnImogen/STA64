//! The repulsion wave: a growing arc that wrecks and pushes what it reaches.
//!
//! Rules (read from the executables, static; Armada I, Armada II and the engines of Fleet Operations and Roots alike):
//! firing the wave builds its explosion at the caster, turned toward the aim, and destroys the caster. The arc grows by
//! twice the explosion's `rate` a second. On every tick until it has passed `explosionRadius` times `radiusFactor`, each
//! craft and station inside the arc and no farther away than it reaches, whoever owns it, takes the explosion's
//! `damageBase` times the tick, without variance, falloff or an attacker. A craft also gets its velocity set to
//! `repulsionForce` straight away from the wave's middle, and its engines go off for `disableTime`: while the wave lasts
//! both start anew on every tick. A phase-cloaked craft is passed over. A wave whose `damageBase` is not above
//! [`WAVE_MIN_DAMAGE`] touches nothing.
//!
//! Without engines the craft then coasts, slower and slower, as any craft without power does. STA64 pushes in the plane
//! only: the part of the push that goes up or down is left out (INTERIM).

use serde::{Deserialize, Serialize};
use sta_content::stock_special::WAVE_MIN_DAMAGE;

use super::*;

/// A repulsion wave under way.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(crate) struct WaveRow {
    /// The craft that fired it, which its first tick destroys.
    source: EntityId,
    weapon: ContentKey,
    at: Vec3,
    /// The unit direction of its middle.
    dir: (Fixed, Fixed),
    /// How far it has come; zero before its first tick.
    reached: Fixed,
}

impl WaveRow {
    pub(in crate::specials) fn new(caster: &Entity, weapon: ContentKey, dir: (Fixed, Fixed)) -> Self {
        Self { source: caster.id, weapon, at: caster.pos, dir, reached: Fixed::ZERO }
    }

    pub(super) fn hash_into(&self, h: &mut Fnv) {
        h.u64(u64::from(self.source.0));
        h.u64(u64::from(self.weapon.0));
        for part in [self.at.x, self.at.y, self.at.z, self.dir.0, self.dir.1, self.reached] {
            h.fixed(part);
        }
    }
}

/// The push and the arc of the repulsion wave `weapon` fires, and how long it holds engines.
fn wave_of(db: &ContentDb, weapon: ContentKey) -> Option<(Fixed, sta_content::stock_special::PushWave, Tick)> {
    let special = db.weapon(weapon)?.a2_special?;
    match special.effect {
        A2Effect::Stock(StockSpecial::Repulsion { force, wave: Some(wave) }) => Some((force, wave, special.duration)),
        _ => None,
    }
}

impl State {
    pub(crate) fn push_waves(&self) -> &[WaveRow] {
        &self.push_waves
    }

    /// Takes the saved waves; `None` when one is not of a repulsion wave or is past its end.
    pub(crate) fn restore_push_waves(&mut self, waves: Vec<WaveRow>, db: Option<&ContentDb>) -> Option<()> {
        let unit = Fixed::from_f64(1.01);
        let good = waves.iter().all(|wave| {
            db.and_then(|db| wave_of(db, wave.weapon)).is_some_and(|(_, rule, _)| (Fixed::ZERO..=rule.end).contains(&wave.reached))
                && wave.dir.0.abs() <= unit && wave.dir.1.abs() <= unit
        });
        good.then(|| self.push_waves = waves)
    }
}

impl Sim {
    /// One tick of every repulsion wave. Returns the owners of the casters it removed at once.
    pub(super) fn step_push_waves(&mut self, db: &ContentDb) -> Vec<PlayerId> {
        let mut lost = Vec::new();
        for mut wave in std::mem::take(&mut self.specials.a2.push_waves) {
            let Some((force, rule, disable)) = wave_of(db, wave.weapon) else { continue };
            if wave.reached == Fixed::ZERO {
                lost.extend(self.spend_caster(db, wave.source));
            }
            if rule.rate <= Fixed::ZERO {
                continue;
            }
            wave.reached = wave.reached + (rule.rate * Fixed::from_int(2) / Fixed::from_int(TICK_HZ as i32)).max(Fixed::from_bits(1));
            if rule.damage > Fixed::from_f64(WAVE_MIN_DAMAGE) {
                for (id, away) in self.reached_by(db, &wave, rule.cone_cos) {
                    self.push_wave_hits(&wave, id, rule.damage);
                    self.push_away(&wave, id, (away.0 * force, away.1 * force), disable);
                }
            }
            if wave.reached <= rule.end {
                self.specials.a2.push_waves.push(wave);
            }
        }
        lost
    }

    /// The craft and stations `wave` acts on this tick, each with the way out in the plane (the unit vector in space
    /// without its height).
    fn reached_by(&self, db: &ContentDb, wave: &WaveRow, cone_cos: Fixed) -> Vec<(EntityId, (Fixed, Fixed))> {
        self.units.iter().filter(|u| {
            matches!(u.kind, EntityKind::Craft | EntityKind::Station) && u.hull[0] > Fixed::ZERO && !u.flags.contains(UnitFlags::DYING)
                && !self.wormhole_transit.is_stuffed(u.id)
        }).filter_map(|u| {
            let out = Vec3 { x: u.pos.x - wave.at.x, y: u.pos.y - wave.at.y, z: u.pos.z - wave.at.z };
            if !a1::in_range(wave.at, u.pos, wave.reached) || out.y.abs() > wave.reached {
                return None;
            }
            // In the very middle there is no way out, and the original's test fails.
            let (dir, flat) = flat(wave.at, u.pos);
            let distance = (out.x * out.x + out.y * out.y + out.z * out.z).sqrt();
            if flat == Fixed::ZERO || distance > wave.reached || dir.0 * wave.dir.0 + dir.1 * wave.dir.1 < cone_cos || self.specials.phased(db, u) {
                return None;
            }
            Some((u.id, (out.x / distance, out.z / distance)))
        }).collect()
    }

    fn push_wave_hits(&mut self, wave: &WaveRow, id: EntityId, damage: Fixed) {
        let Some(target) = self.units.get(id) else { return };
        // Its hit carries no crew keys (read from the executables, static).
        self.specials.a2.blast_hits.push((self.events.len(), sta_content::OrdnanceCrewLoss::default(), None, None));
        self.events.push(SimEvent::Hit {
            target: id,
            by: EntityId::NONE,
            weapon: ContentKey::NONE,
            facing: shield_facing(target, wave.at),
            shield: Fixed::ZERO,
            hull: damage / Fixed::from_int(TICK_HZ as i32),
            at: target.pos,
        });
    }

    /// Sets the velocity of the craft `id` to `velocity` and switches its engines off for `disable`.
    fn push_away(&mut self, wave: &WaveRow, id: EntityId, velocity: (Fixed, Fixed), disable: Tick) {
        if self.units.get(id).is_none_or(|u| u.kind != EntityKind::Craft) {
            return;
        }
        let holds = !self.engines_spared(id);
        // The push takes the place of whatever speed the craft had, and ends its warp.
        self.approach_warp.remove(id);
        let status = Status::Stock(stock::Status::Drift { dx: velocity.0, dz: velocity.1, holds });
        let until = self.clock.saturating_add(disable.max(1));
        let old = self.specials.a2.effects.iter_mut().find(|e| {
            e.target == id && e.weapon == wave.weapon && matches!(e.status, Status::Stock(stock::Status::Drift { .. }))
        });
        if let Some(effect) = old {
            (effect.status, effect.until, effect.source) = (status, effect.until.max(until), wave.source);
        } else {
            self.specials.a2.effects.push(Effect { target: id, source: wave.source, weapon: wave.weapon, status, until });
        }
        // It has one velocity, so that of another weapon's push is gone; its hold on the engines runs on.
        for effect in self.specials.a2.effects.iter_mut().filter(|e| e.target == id && e.weapon != wave.weapon) {
            if let Status::Stock(stock::Status::Drift { dx, dz, .. }) = &mut effect.status {
                (*dx, *dz) = (Fixed::ZERO, Fixed::ZERO);
            }
        }
    }

    /// The wave takes its caster along, unless that cannot die or is dying already. Returns its owner when it is gone
    /// at once.
    fn spend_caster(&mut self, db: &ContentDb, id: EntityId) -> Option<PlayerId> {
        let caster = self.units.get(id).filter(|u| !u.flags.contains(UnitFlags::IMMORTAL) && !u.flags.contains(UnitFlags::DYING))?;
        let owner = caster.owner;
        self.units.get_mut(id)?.hull[0] = Fixed::ZERO;
        let gone = self.start_dying(db, vec![(id, Some(id))]);
        gone.into_iter().any(|(id, by)| self.despawn(id, by)).then_some(owner)
    }

    /// One tick of every push of a repulsion wave or field: the craft moves with it, held by the map's edge and by what
    /// is solid as a craft under power is. The push wears off as the speed of a craft without power does (wave and field
    /// alike: read from the executables, static). A craft that something else leads, through a gate, in from warp, into a fusion or down to a planet,
    /// stays on that way.
    pub(super) fn step_pushes(&mut self, db: &ContentDb, paused: &[EntityId]) {
        let pushes: Vec<(usize, EntityId, (Fixed, Fixed))> = self.specials.a2.effects.iter().enumerate().filter_map(|(i, e)| match e.status {
            Status::Stock(stock::Status::Drift { dx, dz, .. }) if e.until > self.clock && paused.binary_search(&e.target).is_err()
                && !self.specials.stasis(e.target, self.clock) => Some((i, e.target, (dx, dz))),
            _ => None,
        }).collect();
        if pushes.is_empty() {
            return;
        }
        let obstacles = self.obstacles();
        let hz = Fixed::from_int(TICK_HZ as i32);
        for (i, id, (dx, dz)) in pushes {
            if self.wormhole_transit.in_transit(id) || self.warp_ins.contains(id) || self.specials.fusion_guides(id) || self.colonies.is_landing(id) {
                continue;
            }
            let Some(u) = self.units.get_mut(id).filter(|u| !u.flags.contains(UnitFlags::DYING) && u.progress.is_none()) else { continue };
            let previous = u.pos;
            u.pos = Vec3 { x: previous.x + dx / hz, z: previous.z + dz / hz, ..previous };
            u.speed = Fixed::ZERO;
            self.black_hole_drift.remove(id);
            crate::avoid::finish_motion(&mut self.confinement, u, previous, Some(db), &obstacles, &self.economy);
            let kept = crate::kinematics::coasting_share(rules::coasting(db.profile()), (dx * dx + dz * dz).sqrt());
            if let Status::Stock(stock::Status::Drift { dx, dz, .. }) = &mut self.specials.a2.effects[i].status {
                (*dx, *dz) = (*dx * kept, *dz * kept);
            }
        }
    }
}
