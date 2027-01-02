//! Shared Armada I and II special ordnance and timed effects. Casts, impacts and status
//! durations are deterministic sim state, separate from ordinary gun fire.

use serde::{Deserialize, Serialize};
use sta_content::{A1SpecialDef, A2Effect, A2SpecialDef, A2Target, ContentDb, Profile, UnitDef, WeaponDef};
use sta_content::stock_special::StockSpecial;
use sta_core::{ContentKey, EntityId, Fixed, PlayerId, TICK_HZ, Tick, Vec3};

use super::{SpecialKind, Specials, a1, specials_indexed};
use crate::Sim;
use crate::combat::hit_condition::{Condition, hit_condition, passes_over, wanted_side};
use crate::combat::weapons::{flat, shield_facing, shot_reload};
use crate::command::{Subsystem, Target};
use crate::event::SimEvent;
use crate::relations::Diplomacy;
use crate::view::{Relation, UnitFlags, WorldView};
use crate::world::{Entities, Entity, EntityKind, Fnv};

#[path = "a2_channel.rs"]
mod channel;
#[path = "a2_federation.rs"]
mod federation;
pub use federation::galaxy_separation_product;
#[path = "a2_fusion.rs"]
mod fusion;
pub use fusion::ships_to_fuse;
#[path = "stock.rs"]
pub(crate) mod stock;
pub use stock::affector_pulse_period;
#[cfg(test)]
pub(super) use stock::AURA_AUTO_OFF_WINDOW_SECONDS;
#[path = "field_time.rs"]
mod field_time;
#[path = "storms.rs"]
mod storms;
pub(crate) use storms::placed_storm_life;
#[path = "fleet_ops4.rs"]
mod fleet_ops4;

mod area;
pub(crate) mod bio_pulse;
mod blast;
mod clear;
pub(crate) use blast::Wave;
mod drain;
mod gained;
mod holds;
mod order;
mod push_wave;
mod ready;
mod step;
mod targets;

use super::weapon_rules::{self, DriveAtAnObject, follows_artillery};
use super::{authored_a1_gate_exit, cloak_lets_special, nodes, passes_cloak_hold, rules, weapon_hold};
use area::area_search;
pub(super) use channel::{give_shields, shield_room};
use drain::add_capped;
pub(super) use gained::{close_gap, slot_without};
use ready::tech_beam_full;
pub(crate) use push_wave::WaveRow;
use step::shot_life;
use targets::{allowed, judged, terrain_artillery, valid_def};
pub use ready::{a2_special_ready, a2_special_researched, a2_special_takes_order, a2_special_wait_left, special_takes_press};
pub use targets::{a2_special_can_snap_to_entity, a2_special_target_ok};
pub(super) use targets::{closes_in, view_in_reach};
pub(crate) use targets::{special_in_reach, target_in_reach};
pub(in crate::specials) use targets::picks_planets;
pub(super) use ready::trigger_allows_in_view;
pub(super) use targets::target_ok;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct State {
    cooling: Vec<(EntityId, u8, Tick)>,
    shots: Vec<Shot>,
    effects: Vec<Effect>,
    blasts: Vec<Blast>,
    channels: Vec<channel::Channel>,
    pub(crate) federation: federation::Federation,
    /// This tick's hits of blasts and drones: the event index of each, its own crew law, who a kill
    /// is credited to and the location if it is not rolled, for the damage step
    /// ([`crate::combat::damage::ImpactRule::Blast`]). Empty between ticks.
    #[serde(skip)]
    pub(crate) blast_hits: Vec<(usize, sta_content::OrdnanceCrewLoss, Option<EntityId>, Option<sta_content::target_hardpoints::AimLocation>)>,
    /// Roots: the flight of each artillery round in `shots`, in their order, for its ordnance defence
    /// ([`State::artillery`]). A snapshot record of its own; empty in every other game.
    #[serde(skip)]
    rounds: Vec<Round>,
    /// The bio pulses under way ([`bio_pulse`]), in the order they were ordered. A snapshot record of its own.
    #[serde(skip)]
    pulses: Vec<bio_pulse::BioPulse>,
    /// The repulsion waves under way. A snapshot record of its own.
    #[serde(skip)]
    push_waves: Vec<WaveRow>,
}

/// Where and when an artillery round was fired: its craft moves on, so the way it flies cannot be told from the round's
/// end alone.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(crate) struct Round {
    /// Numbered with the torpedoes (`Weapons::next_shot`), so a point defence remembers either kind it missed.
    pub(crate) id: u32,
    pub(crate) from: Vec3,
    pub(crate) launched: Tick,
}

/// An artillery round in flight, as the ordnance defence and the view see it.
pub(crate) struct Artillery {
    pub(crate) id: u32,
    pub(crate) source: EntityId,
    pub(crate) owner: PlayerId,
    pub(crate) weapon: ContentKey,
    pub(crate) pos: Vec3,
    /// The unit direction of the flight.
    pub(crate) dir: Vec3,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
struct Shot {
    source: EntityId,
    owner: PlayerId,
    target: EntityId,
    weapon: ContentKey,
    // A transwarp drive targets its caster. Its point and completion tick
    // occupy the same fields as a travelling shot's position and expiry.
    at: Vec3,
    expires: Tick,
    /// A transwarp drive launched at an object that the caster follows to the jump
    /// ([`DriveAtAnObject::FollowsIt`]), or the unit a computer player's point shot follows; `EntityId::NONE` for
    /// every other shot.
    aim: EntityId,
}

/// A self-destruct shockwave: its ring grows at twice the shockwave's `rate` and, on every tick
/// until it reaches `radius`, hurts each craft and station whose centre it has reached by
/// `damageBase x (1 - d / ring) / TICK_HZ` (read from the executable, static, the same in both
/// games; the integrated losses at several distances measured on Armada I).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(from = "BlastRec", into = "BlastRec")]
struct Blast {
    source: EntityId,
    def: ContentKey,
    weapon: ContentKey,
    at: Vec3,
    radius: Fixed,
    reached: Fixed,
}

/// The saved shape of [`Blast`]. `struck` is the list of units hit once each by the blast rule
/// before #1475; it is kept as an empty slot so earlier snapshots still decode, and what such a
/// snapshot holds there is dropped at load.
#[derive(Serialize, Deserialize)]
struct BlastRec {
    source: EntityId,
    def: ContentKey,
    weapon: ContentKey,
    at: Vec3,
    radius: Fixed,
    reached: Fixed,
    struck: Vec<EntityId>,
}

impl From<BlastRec> for Blast {
    fn from(r: BlastRec) -> Blast {
        Blast { source: r.source, def: r.def, weapon: r.weapon, at: r.at, radius: r.radius, reached: r.reached }
    }
}

impl From<Blast> for BlastRec {
    fn from(b: Blast) -> BlastRec {
        BlastRec { source: b.source, def: b.def, weapon: b.weapon, at: b.at, radius: b.radius, reached: b.reached, struck: Vec::new() }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
enum Status {
    Disable(Subsystem),
    Remodulate,
    Drain,
    Destruct(u8),
    Regenerate(u8),
    Chant,
    Stock(stock::Status),
    Fleet(fleet_ops4::Status),
    /// A commando team on its way aboard: it boards when the effect ends, `timeDelay` after the hit
    /// (read from the executable, static), and is lost with its target.
    Boarding { size: Fixed, team: PlayerId },
    /// A starbase taken by fighting boarders (the effect's target): seat `team`, which took it,
    /// sees what seat `from`, its owner before, sees, while the station stays `team`'s (read from
    /// the executable, static; [`Specials::capture_views`]).
    GiveView { team: PlayerId, from: PlayerId },
}

impl Status {
    /// The special slot of an effect a repeated order can switch off: a self-destruct countdown,
    /// a regeneration, a speed boost or an area effect running from that slot.
    fn toggled_slot(self) -> Option<u8> {
        match self {
            Status::Destruct(slot) | Status::Regenerate(slot) => Some(slot),
            Status::Stock(status) => status.slot(),
            _ => None,
        }
    }

    /// [`Self::toggled_slot`], to move it.
    fn toggled_slot_mut(&mut self) -> Option<&mut u8> {
        match self {
            Status::Destruct(slot) | Status::Regenerate(slot)
            | Status::Stock(stock::Status::Boost(slot) | stock::Status::Aura(slot)) => Some(slot),
            _ => None,
        }
    }

    /// The weapon this effect adds to its craft, taken for good or given for a time.
    fn gained_weapon(self) -> Option<ContentKey> {
        match self {
            Status::Stock(stock::Status::Assimilated(key)) | Status::Fleet(fleet_ops4::Status::ExtraWeapon(key)) => Some(key),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
struct Effect {
    target: EntityId,
    source: EntityId,
    weapon: ContentKey,
    status: Status,
    until: Tick,
}

impl State {
    /// Test hook: `target` is invulnerable until `until`.
    #[cfg(test)]
    pub(super) fn protect(&mut self, target: EntityId, until: Tick) {
        self.effects.push(Effect { target, source: target, weapon: ContentKey::NONE, status: Status::Remodulate, until });
    }

    /// The waits of the specials and of the granted weapons, by owner: the tick each ends.
    pub(super) fn weapon_waits(&mut self) -> impl Iterator<Item = (EntityId, &mut Tick)> {
        let granted = self.effects.iter_mut().filter_map(|e| match &mut e.status {
            Status::Fleet(fleet_ops4::Status::ExtraCooldown) => Some((e.target, &mut e.until)),
            Status::Fleet(fleet_ops4::Status::GrantCycle(progress)) => Some((e.target, progress.reset_at.as_mut()?)),
            _ => None,
        });
        self.cooling.iter_mut().map(|r| (r.0, &mut r.2)).chain(granted)
    }
}

impl Effect {
    /// A self-destruct whose countdown is over: the craft is dying and blows up at the end of it.
    fn committed_destruct(&self) -> bool {
        self.until == Tick::MAX && matches!(self.status, Status::Destruct(_))
    }
}

fn weapon_at_with<'a>(
    db: &'a ContentDb, def: &'a UnitDef, slot: u8,
    extra: impl Iterator<Item = ContentKey>,
) -> Option<(usize, &'a WeaponDef, A2SpecialDef)> {
    let (mount, _, w) = super::with_assimilated(db, def, extra).nth(usize::from(slot))?;
    Some((mount, w, w.a2_special?))
}

/// A special the Armada II family's order path may hold until its target is in reach. That path asks no weapon class
/// (read from the executable, static), so the aimed specials shared with Armada I go through it like the family's own.
#[derive(Clone, Copy)]
enum Ordered {
    Own(A2SpecialDef),
    Shared(A1SpecialDef, A2Target),
}

impl Ordered {
    fn target(self) -> A2Target {
        match self {
            Ordered::Own(rule) => rule.target,
            Ordered::Shared(_, target) => target,
        }
    }

    fn own(self) -> Option<A2SpecialDef> {
        match self {
            Ordered::Own(rule) => Some(rule),
            Ordered::Shared(..) => None,
        }
    }
}

/// [`weapon_at_with`] for an order: also an aimed special shared with Armada I.
fn ordered_at<'a>(
    db: &'a ContentDb, def: &'a UnitDef, slot: u8,
    extra: impl Iterator<Item = ContentKey>,
) -> Option<(usize, &'a WeaponDef, Ordered)> {
    let (mount, _, w) = super::with_assimilated(db, def, extra).nth(usize::from(slot))?;
    let ordered = match (w.a2_special, w.a1_special) {
        (Some(rule), _) => Ordered::Own(rule),
        (None, Some(data)) => Ordered::Shared(data, a1::aim(data.kind)?),
        (None, None) => return None,
    };
    Some((mount, w, ordered))
}

impl State {
    /// The rounds `follows_artillery` covers, ascending by number, at their place on tick `now`: straight from where they
    /// were fired to their point at the weapon's speed (read from the executable, static).
    pub(crate) fn artillery<'a>(&'a self, db: &'a ContentDb, now: Tick) -> impl Iterator<Item = Artillery> + 'a {
        self.shots.iter().filter_map(|shot| Some((shot, db.weapon(shot.weapon).filter(|w| w.ground_ordnance.is_some())?)))
            .zip(&self.rounds)
            .map(move |((shot, w), round)| {
                let way = Vec3 { x: shot.at.x - round.from.x, y: shot.at.y - round.from.y, z: shot.at.z - round.from.z };
                let length = (way.x * way.x + way.y * way.y + way.z * way.z).sqrt();
                let dir = if length > Fixed::ZERO {
                    Vec3 { x: way.x / length, y: way.y / length, z: way.z / length }
                } else {
                    Vec3::ZERO
                };
                let age = Fixed::from_int(now.saturating_sub(round.launched).min(i32::MAX as u64) as i32);
                let gone = (w.shot_speed / Fixed::from_int(TICK_HZ as i32) * age).min(length);
                let pos = Vec3 { x: round.from.x + dir.x * gone, y: round.from.y + dir.y * gone, z: round.from.z + dir.z * gone };
                Artillery { id: round.id, source: shot.source, owner: shot.owner, weapon: shot.weapon, pos, dir }
            })
    }

    /// The round `id` was shot down: it is gone without an explosion (read from the executable, static).
    pub(crate) fn intercept_artillery(&mut self, db: &ContentDb, id: u32) {
        let Ok(at) = self.rounds.binary_search_by_key(&id, |round| round.id) else { return };
        self.rounds.remove(at);
        if let Some((index, _)) = self.shots.iter().enumerate()
            .filter(|(_, shot)| db.weapon(shot.weapon).is_some_and(|w| w.ground_ordnance.is_some())).nth(at)
        {
            self.shots.remove(index);
        }
    }

    pub(crate) fn rounds(&self) -> &[Round] {
        &self.rounds
    }

    /// Takes the saved rounds: one for each artillery round in flight where the game follows them, ascending, numbered
    /// apart from the torpedoes `taken` up to `last`, and none fired after `now`.
    pub(crate) fn restore_rounds(&mut self, rounds: Vec<Round>, db: Option<&ContentDb>, now: Tick, last: u32, taken: impl Fn(u32) -> bool) -> Option<()> {
        let flying = db.filter(|db| follows_artillery(db.profile())).map_or(0, |db| {
            self.shots.iter().filter(|shot| db.weapon(shot.weapon).is_some_and(|w| w.ground_ordnance.is_some())).count()
        });
        let good = rounds.len() == flying && rounds.windows(2).all(|pair| pair[0].id < pair[1].id)
            && rounds.iter().all(|round| round.id != 0 && round.id <= last && round.launched <= now && !taken(round.id));
        good.then(|| self.rounds = rounds)
    }

    /// Set the cooldown of `id`'s special in `slot` to run until `until` (tests).
    #[cfg(test)]
    pub(crate) fn set_cooldown_for_test(&mut self, id: EntityId, slot: u8, until: Tick) {
        match self.cooling.binary_search_by_key(&(id, slot), |r| (r.0, r.1)) {
            Ok(i) => self.cooling[i].2 = until,
            Err(i) => self.cooling.insert(i, (id, slot, until)),
        }
    }

    /// Whether `id` runs a sustained beam from its special in `slot`.
    pub(crate) fn channel_running(&self, id: EntityId, slot: u8) -> bool {
        self.channels.iter().any(|c| c.source == id && c.slot == slot)
    }

    /// The specials switched on or running, as (unit, special slot): a self-destruct countdown, a
    /// regeneration, a speed boost or an area effect, a switched-on resource button, a sustained
    /// beam and a gate, projection or fusion. The special button shows them lit, and the
    /// computer's special-weapon choice reads them as specials in use
    /// ([`crate::Sim::special_in_use`]). A unit may be listed more than once.
    pub(crate) fn active_slots(&self, tick: Tick) -> impl Iterator<Item = (EntityId, u8)> + '_ {
        self.effects.iter().filter_map(move |e| match e.status {
            Status::Destruct(slot) | Status::Regenerate(slot) if e.until > tick => Some((e.target, slot)),
            Status::Stock(status) if e.until > tick => status.slot().map(|slot| (e.target, slot)),
            Status::Fleet(fleet_ops4::Status::ResourceOn(slot)) => Some((e.target, slot)),
            _ => None,
        })
        .chain(self.channels.iter().filter(move |c| c.until > tick).map(|c| (c.source, c.slot)))
        .chain(self.federation.active(tick))
        .chain(self.pulses.iter().flat_map(bio_pulse::BioPulse::active_slots))
    }

    /// Whether `id` is with the formation of a fusion or a bio pulse: standing in its place there is no idling.
    pub(crate) fn in_formation(&self, id: EntityId) -> bool {
        self.federation.fusing(id) || self.pulses.iter().any(|pulse| pulse.has(id))
    }

    /// Switch off the sustained beam `id` runs from its special in `slot`, if any.
    pub(crate) fn end_channel(&mut self, id: EntityId, slot: u8) {
        self.channels.retain(|c| c.source != id || c.slot != slot);
        self.break_pulses_of(id);
    }

    /// End the toggled-on specials of `id`: its switched-on auras and boosts and its sustained
    /// beams ([`crate::Sim::toggle_off_for_cloak`]).
    pub(crate) fn end_toggles(&mut self, id: EntityId) {
        self.effects.retain(|e| e.source != id || !matches!(e.status, Status::Stock(stock::Status::Aura(_) | stock::Status::Boost(_))));
        self.channels.retain(|c| c.source != id);
        self.break_pulses_of(id);
    }

    /// End the switched-on specials of `id` whose weapon sets `overrideSubSystem`: its boosts,
    /// auras and regeneration ([`super::weapon_hold`]).
    pub(super) fn drop_override_toggles(&mut self, db: &ContentDb, id: EntityId) {
        self.effects.retain(|e| e.source != id || e.target != id
            || !matches!(e.status, Status::Regenerate(_) | Status::Stock(stock::Status::Aura(_) | stock::Status::Boost(_)))
            || !db.weapon(e.weapon).is_some_and(super::weapon_hold::overrides));
    }

    /// The units some timed effect runs on, in the list's order; a unit may be listed twice.
    pub(super) fn affected(&self) -> impl Iterator<Item = EntityId> + '_ {
        self.effects.iter().map(|e| e.target)
    }

    /// How many switched-on auras and boosts `id` runs ([`State::end_toggles`]' tests).
    #[cfg(test)]
    pub(crate) fn toggles_of(&self, id: EntityId) -> usize {
        self.effects.iter().filter(|e| e.source == id && matches!(e.status, Status::Stock(stock::Status::Aura(_) | stock::Status::Boost(_)))).count()
    }

    /// Whether the self-destruct ring of craft `id` still grows.
    pub(crate) fn has_ring_of(&self, id: EntityId) -> bool {
        self.blasts.iter().any(|blast| blast.source == id)
    }

    /// Self-destruct shockwaves still growing.
    #[cfg(test)]
    pub(crate) fn growing_blasts(&self) -> usize {
        self.blasts.len()
    }

    pub(super) fn assimilated(&self, id: EntityId) -> impl Iterator<Item = ContentKey> + '_ {
        self.effects.iter().filter(move |e| e.target == id).filter_map(|e| e.status.gained_weapon())
    }

    pub(super) fn is_empty(&self) -> bool {
        self.cooling.is_empty()
            && self.shots.is_empty()
            && self.effects.is_empty()
            && self.blasts.is_empty()
            && self.push_waves.is_empty()
            && self.channels.is_empty()
            && self.federation.is_empty()
            && self.pulses.is_empty()
    }

    pub(super) fn hash_into(&self, h: &mut Fnv) {
        if self.is_empty() {
            return;
        }
        h.str("a2-specials-v2");
        let bytes = postcard::to_allocvec(self).expect("special state serializes");
        h.u64(bytes.len() as u64);
        for chunk in bytes.chunks(8) {
            let mut word = [0; 8];
            word[..chunk.len()].copy_from_slice(chunk);
            h.u64(u64::from_le_bytes(word));
        }
        // Absent without a round, so digests without any stay as they were.
        if !self.rounds.is_empty() {
            h.str("a2-artillery-rounds");
            h.u64(self.rounds.len() as u64);
            for round in &self.rounds {
                h.u64(u64::from(round.id));
                for part in [round.from.x, round.from.y, round.from.z] {
                    h.fixed(part);
                }
                h.u64(round.launched);
            }
        }
        // Absent without a bio pulse, likewise.
        if !self.pulses.is_empty() {
            h.str("a2-bio-pulses");
            for byte in postcard::to_allocvec(&self.pulses).expect("bio pulses serialize") {
                h.u64(u64::from(byte));
            }
        }
        // Likewise.
        if !self.push_waves.is_empty() {
            h.str("a2-push-waves");
            h.u64(self.push_waves.len() as u64);
            for wave in &self.push_waves {
                wave.hash_into(h);
            }
        }
    }

    pub(crate) fn valid(&self, tick: Tick, units: &Entities, db: Option<&ContentDb>) -> bool {
        let by_slot = |id, slot| {
            let db = db?;
            weapon_at_with(db, db.unit(units.get(id)?.def)?, slot, self.assimilated(id))
        };
        let by_key = |weapon| db?.weapon(weapon)?.a2_special;
        self.federation.valid(tick, units, db, |id, slot| by_slot(id, slot).map(|(_, w, rule)| (w.key, rule.effect))) && self.cooling
            .windows(2)
            .all(|p| (p[0].0, p[0].1) < (p[1].0, p[1].1))
            && self
                .cooling
                .iter()
                .all(|&(id, slot, until)| until >= tick && by_slot(id, slot).is_some())
            && self.shots.iter().all(|s| {
                let artillery = db.and_then(|db| db.weapon(s.weapon)).is_some_and(crate::combat::weapons::regular_artillery);
                // Only a drive flies after an object, and a computer player's point shot after its unit; both may be gone by now.
                s.expires >= tick
                    && (s.aim == EntityId::NONE || s.target == EntityId::NONE || by_key(s.weapon).is_some_and(|w| matches!(w.effect, A2Effect::TranswarpDrive { .. })))
                    && (artillery && s.target == EntityId::NONE || by_key(s.weapon)
                        .is_some_and(|w| match w.effect {
                            A2Effect::SelfDestruct(_) => false,
                            A2Effect::TranswarpDrive { .. } => s.source == s.target && units.contains(s.target),
                            A2Effect::FleetOps(rule) if matches!(rule.kind, sta_content::def::FleetSpecialKind::TerrainArtillery) =>
                                s.target == EntityId::NONE && db.and_then(|db| db.weapon(s.weapon)).is_some_and(|w| w.ground_ordnance.is_some()),
                            A2Effect::Stock(StockSpecial::GravityMine { .. } | StockSpecial::Field { .. }
                                | StockSpecial::Singularity { .. } | StockSpecial::NebulaFlux { .. } | StockSpecial::FluxWave { .. })
                                if s.target == EntityId(0) => true,
                            _ => units.contains(s.target),
                        }))
            })
            && self.channels.iter().all(|c| {
                c.until >= tick
                    && units.contains(c.target)
                    && c.source != c.target
                    && by_slot(c.source, c.slot).is_some_and(|(_, w, data)| {
                        w.key == c.weapon
                            && data.effect.sustained_beam()
                            && c.holding == matches!(data.effect, A2Effect::HoldingBeam { .. })
                    })
            })
            && self.blasts.iter().all(|blast| {
                blast.source != EntityId(0)
                    && (blast.def == ContentKey::NONE || !units.contains(blast.source))
                    && blast.reached >= Fixed::ZERO
                    && blast.radius > blast.reached
                    && db.is_some_and(|db| {
                        if blast.def == ContentKey::NONE {
                            db.weapon(blast.weapon).and_then(|w| w.ground_ordnance.as_ref()?.blast.as_ref()).is_some()
                        } else {
                            // A latinum freighter's or a mine array's blast has no weapon.
                            db.unit(blast.def).is_some_and(|def| def.self_destruct_blast.is_some())
                                && (blast.weapon == ContentKey::NONE
                                    || by_key(blast.weapon).is_some_and(|w| matches!(w.effect, A2Effect::SelfDestruct(_))))
                        }
                    })
            })
            && self.effects.iter().all(|e| {
                if let Status::Fleet(status) = e.status {
                    return units.contains(e.target) && e.until >= tick && fleet_ops4::valid(db, e.weapon, status)
                        && match status { fleet_ops4::Status::Ramming(target) => units.contains(target) && target != e.target, _ => true };
                }
                if let Status::Disable(sub) = e.status
                    && e.source == EntityId::NONE
                    && db.is_some_and(|db| db.unit(e.weapon).and_then(|unit| unit.nebula_effects).is_some_and(|effects| {
                        crate::nebula::rules::starts_disable_timer(db, &effects, sub)
                    }))
                {
                    return units.contains(e.target) && (tick..=tick.saturating_add(u64::from(TICK_HZ))).contains(&e.until);
                }
                if matches!(e.status, Status::Disable(_)) && db.and_then(|db| db.weapon(e.weapon)).is_some_and(|w| w.uni_ordnance.is_some()
                    || e.status == Status::Disable(Subsystem::Weapons) && w.ordnance_effect.as_ref().is_some_and(|o| !o.at_once()))
                {
                    return units.contains(e.target) && e.until >= tick;
                }
                // A Fleet Operations boarding party's capture invulnerability names the party's weapon.
                if e.status == Status::Remodulate && db.and_then(|db| db.weapon(e.weapon)).is_some_and(|w| w.uni_ordnance.is_some()) {
                    return units.contains(e.target) && e.until >= tick
                        && e.until <= tick.saturating_add(crate::combat::boarding::CAPTURE_INVULNERABLE);
                }
                if let Status::GiveView { team, from } = e.status {
                    return units.contains(e.target) && e.until >= tick && team != from && e.weapon == ContentKey::NONE
                        && e.until <= tick.saturating_add(crate::combat::boarding::CAPTURE_VIEW);
                }
                if e.status == Status::Chant && db.and_then(|db| db.weapon(e.weapon)?.ordnance_effect.as_ref()?.chant()).is_some() {
                    return units.contains(e.target) && e.until >= tick;
                }
                let Some(w) = by_key(e.weapon) else {
                    return false;
                };
                units.contains(e.target)
                    && e.until >= tick
                    && match (e.status, w.effect) {
                        (Status::Destruct(slot), A2Effect::SelfDestruct(_)) => {
                            // A committed one no longer needs its weapon, which may have been given for a time.
                            if e.committed_destruct() {
                                e.source == e.target && units.get(e.target).is_some_and(|u| u.flags.contains(UnitFlags::DYING))
                            } else {
                                by_slot(e.target, slot).is_some_and(|(_, w, _)| w.key == e.weapon)
                            }
                        }
                        (Status::Regenerate(slot), A2Effect::Regeneration(_)) => {
                            by_slot(e.target, slot).is_some_and(|(_, w, _)| w.key == e.weapon)
                        }
                        (Status::Disable(Subsystem::Weapons), A2Effect::Myotron)
                        | (Status::Disable(Subsystem::Sensors), A2Effect::SensorJammer)
                        | (Status::Disable(Subsystem::LifeSupport), A2Effect::ContainmentBreach)
                        | (Status::Disable(_), A2Effect::Polaron)
                        | (Status::Drain, A2Effect::MicroDrain { .. })
                        | (Status::Remodulate, A2Effect::Remodulate)
                        | (Status::Chant, A2Effect::DeathChant { .. })
                        | (Status::Boarding { .. }, A2Effect::Commando(_)) => true,
                        (Status::Disable(Subsystem::Engines | Subsystem::Shields), A2Effect::FleetOps(sta_content::def::FleetSpecial {
                            kind: sta_content::def::FleetSpecialKind::Ram { .. }, ..
                        })) => true,
                        (Status::Disable(_), A2Effect::Stock(StockSpecial::FluxWave { .. }
                            | StockSpecial::Beam { effect: sta_content::stock_special::Beam::ShieldDisruptor
                                | sta_content::stock_special::Beam::PsionicDisruption
                                | sta_content::stock_special::Beam::TechAssimilation { .. }, .. })) => true,
                        (Status::Disable(Subsystem::Engines), A2Effect::Stock(StockSpecial::Field {
                            kind: sta_content::stock_special::FieldKind::Nebula, ..
                        })) => e.target == e.source,
                        (Status::Stock(status), A2Effect::Stock(effect)) => {
                            status.matches(effect)
                                && status.slot().is_none_or(|slot| by_slot(e.target, slot).is_some_and(|(_, w, _)| w.key == e.weapon))
                                && match status {
                                    stock::Status::Assimilated(key) => db.and_then(|db| db.weapon(key))
                                        .is_some_and(|w| w.assimilatable.is_some() && (w.a2_special.is_some() || w.a1_special.is_some())),
                                    stock::Status::Field { started } => started <= tick && e.until > started,
                                    _ => true,
                                }
                        }
                        _ => false,
                    }
            })
    }

    /// How many shots are on their way.
    pub(super) fn shots_flying(&self) -> usize {
        self.shots.len()
    }

    /// Every shot at a point but the first `before` follows `unit`: those launched since [`Self::shots_flying`] said so.
    pub(super) fn follow_from(&mut self, before: usize, unit: EntityId) {
        for shot in self.shots.iter_mut().skip(before).filter(|shot| shot.target == EntityId(0)) {
            shot.aim = unit;
        }
    }

    pub(crate) fn remove_entity(&mut self, id: EntityId) {
        self.cooling.retain(|r| r.0 != id);
        self.effects.retain(|e| e.target != id && e.status != Status::Fleet(fleet_ops4::Status::Ramming(id)));
        self.shots.retain(|s| s.target != id);
        self.channels.retain(|c| c.source != id && c.target != id);
    }

    /// Does an effect `id` caused still run?
    pub(crate) fn has_effect_by(&self, id: EntityId) -> bool {
        self.effects.iter().any(|e| e.source == id)
    }

    /// Ends the drones' damage over time on `id` (`nebulaType` 3, #1740): the original's
    /// `KillTimedDamageEffects` flags every timed damage effect on the craft as finished.
    /// Returns whether one was ended.
    pub(crate) fn end_timed_damage(&mut self, id: EntityId) -> bool {
        let before = self.effects.len();
        self.effects.retain(|e| e.target != id || !matches!(e.status, Status::Stock(stock::Status::Drones)));
        self.effects.len() != before
    }

    fn record_effect(&mut self, effect: Effect) {
        // Every chant on a craft runs its own time, one of the same weapon too: the oldest gives the factors, and each
        // one's end puts out the craft's glow (read from the executables, static). So does every flight of drones,
        // and all of them hurt at once.
        if matches!(effect.status, Status::Chant | Status::Stock(stock::Status::Drones)) {
            self.effects.push(effect);
        } else if let Some(e) = self.effects.iter_mut().rfind(|e| {
            e.target == effect.target && e.status == effect.status && e.weapon == effect.weapon
        }) {
            e.until = e.until.max(effect.until);
        } else {
            self.effects.push(effect);
        }
    }

    pub(super) fn merge_view(&self, view: &mut a1::SpecialView, tick: Tick, db: Option<&ContentDb>) {
        if self.is_empty() {
            return;
        }
        view.cooling.extend(
            self.cooling
                .iter()
                .filter(|r| r.2 > tick)
                .map(|r| (r.0, r.1)),
        );
        view.cooling.sort_unstable();
        view.ready_at.extend(self.cooling.iter().filter(|r| r.2 > tick).copied());
        view.ready_at.sort_unstable();
        view.active.extend(self.active_slots(tick));
        view.assimilated.extend(self.effects.iter().filter_map(|e| match e.status {
            Status::Stock(stock::Status::Assimilated(key)) => Some((e.target, key)),
            Status::Fleet(fleet_ops4::Status::ExtraWeapon(key)) if e.until > tick => Some((e.target, key)),
            _ => None,
        }));
        view.scrambled.extend(self.effects.iter().filter_map(|e| match e.status {
            Status::Stock(stock::Status::Nanites(player)) if e.until > tick => {
                Some(super::a1::ScrambleView { player, until: e.until, weapon: e.weapon })
            }
            _ => None,
        }));
        if let Some(db) = db {
            view.romulan_spies.extend(self.effects.iter().filter_map(|e| {
                if e.until <= tick { return None; }
                match e.status {
                    Status::Fleet(fleet_ops4::Status::Spy(_)) => Some(e.target),
                    Status::Stock(stock::Status::Intel { .. })
                        if db.weapon(e.weapon)?.a2_special?.effect == A2Effect::Stock(StockSpecial::RomulanSpy) => Some(e.target),
                    _ => None,
                }
            }));
            view.romulan_spies.sort_unstable();
            view.romulan_spies.dedup();
            // The original's spy, clairvoyance and clairvoyant link all attach the same
            // line-of-sight effect (read from the executable, static).
            view.line_of_sight.extend(self.effects.iter().filter_map(|e| {
                (e.until > tick && matches!(e.status, Status::Fleet(fleet_ops4::Status::Spy(_)) | Status::Stock(stock::Status::Intel { .. })))
                    .then_some(e.target)
            }));
            view.line_of_sight.sort_unstable();
            view.line_of_sight.dedup();
            // A clairvoyant link's shield bubble shows on its target while the link runs (read from the executable,
            // static).
            view.statuses.extend(self.channels.iter().filter(|c| c.until > tick).filter(|c| {
                db.weapon(c.weapon).and_then(|w| w.a2_special).is_some_and(|s| matches!(s.effect,
                    A2Effect::Stock(StockSpecial::Beam { effect: sta_content::stock_special::Beam::ClairvoyantLink, .. })))
            }).map(|c| a1::StatusView { unit: c.target, kind: a1::StatusKind::ClairvoyantLink, until: None }));
        }
        // A remodulation's shield bubble: the original starts it only when no other remodulation runs on the object
        // and stops it with the effect that started it (read from the executable, static). Effects keep the order
        // they were recorded in, so the first running one per target is the oldest.
        let mut remodulated = std::collections::BTreeSet::new();
        view.statuses.extend(self.effects.iter()
            .filter(|e| e.status == Status::Remodulate && e.until > tick && remodulated.insert(e.target))
            .map(|e| a1::StatusView { unit: e.target, kind: a1::StatusKind::Remodulated, until: Some(e.until) }));
        view.statuses.extend(self.effects.iter()
            .filter(|e| e.status == Status::Chant && e.until > tick)
            .map(|e| a1::StatusView { unit: e.target, kind: a1::StatusKind::Chant { weapon: e.weapon, ends: e.until }, until: Some(e.until) }));
        self.held_rows(db, tick, &mut view.statuses);
        view.statuses.extend(self.effects.iter()
            .filter(|e| e.status == Status::Stock(stock::Status::Drones) && e.until > tick)
            .map(|e| a1::StatusView { unit: e.target, kind: a1::StatusKind::Drones { source: e.source, weapon: e.weapon }, until: Some(e.until) }));
        view.statuses.sort_by_key(|s| (s.unit, s.kind));
        // Two flights of drones sent in the same tick are two.
        view.statuses.dedup_by(|a, b| a == b && !matches!(a.kind, a1::StatusKind::Drones { .. }));
        view.active.sort_unstable();
    }
}

impl State {
    /// One row for each target a micro-organism drain or a psionic disruption beam works on, while it does.
    fn held_rows(&self, db: Option<&ContentDb>, tick: Tick, statuses: &mut Vec<a1::StatusView>) {
        let row = |unit, weapon, source, until| a1::StatusView { unit, kind: a1::StatusKind::Held { weapon, source }, until };
        statuses.extend(self.effects.iter()
            .filter(|e| e.status == Status::Drain && e.until > tick)
            .map(|e| row(e.target, e.weapon, e.source, Some(e.until))));
        let disrupts = |weapon| db.and_then(|db| db.weapon(weapon)).and_then(|w| w.a2_special).is_some_and(|s| matches!(s.effect,
            A2Effect::Stock(StockSpecial::Beam { effect: sta_content::stock_special::Beam::PsionicDisruption, .. })));
        statuses.extend(self.channels.iter()
            .filter(|c| c.until > tick && disrupts(c.weapon))
            .map(|c| row(c.target, c.weapon, c.source, None)));
    }
}

#[cfg(test)]
#[path = "special_effects_tests.rs"]
mod special_effects_tests;
#[cfg(test)]
#[path = "a2_federation_tests.rs"]
mod federation_tests;

#[cfg(test)]
#[path = "a2_ring_tests.rs"]
mod ring_tests;
#[cfg(test)]
#[path = "first_wait_tests.rs"]
mod first_wait_tests;
#[cfg(test)]
#[path = "a2_sweep_tests.rs"]
mod sweep_tests;

#[cfg(test)]
mod aim_tests {
    use super::*;
    use crate::movement::approach_tests;

    /// Only a transwarp drive's shot names an object to fly after, and that may be gone.
    #[test]
    fn a_loader_refuses_an_aim_on_any_other_shot() {
        let base = approach_tests::db(sta_content::Profile::Fo4, None);
        let mut b = ContentDb::builder().profile(base.profile()).features(base.features().clone());
        for (name, effect) in [("st_drive", A2Effect::TranswarpDrive { initial: Fixed::ZERO }), ("st_jam", A2Effect::SensorJammer)] {
            let mut w = sta_content::WeaponDef::new(name, name, sta_content::WeaponKind::Beam);
            w.a2_special = Some(sta_content::A2SpecialDef { effect, target: sta_content::A2Target::Entity, duration: 1, flight: 100, max_targets: 1, hit_condition: 0, projectile: false });
            b = b.weapon(w);
        }
        for w in base.weapons() {
            b = b.weapon(w.clone());
        }
        for u in base.units() {
            b = b.unit(u.clone());
        }
        let db = std::sync::Arc::new(b.build().unwrap());
        let mut sim = approach_tests::sim_with(std::sync::Arc::clone(&db));
        let ship = sim.spawn_def(db.key("st_target").unwrap(), PlayerId(1), Vec3::ZERO, (Fixed::ONE, Fixed::ZERO)).unwrap();
        let gone = EntityId(9999);
        for (weapon, aim, ok) in [("st_drive", EntityId::NONE, true), ("st_drive", gone, true), ("st_jam", EntityId::NONE, true), ("st_jam", gone, false)] {
            let shot = Shot { source: ship, owner: PlayerId(1), target: ship, weapon: db.key(weapon).unwrap(), at: Vec3::ZERO, expires: 10, aim };
            let state = State { shots: vec![shot], ..State::default() };
            assert_eq!(state.valid(0, &sim.units, Some(&db)), ok, "{weapon} {aim:?}");
        }
    }
}
