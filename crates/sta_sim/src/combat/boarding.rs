//! The transporter order, crew transfer, boarding and capture (SIM-46 P1).
//!
//! Armada II family: a transport is accepted when the carrier's resolved
//! features have `crew_loss_on_hit` (stock A2, Classic, FO 3.x, Roots), because
//! the derelict latch the capture rules lean on exists only there. The Armada I
//! profile (SIM-71) is accepted too, with its own differences below; Native is
//! refused. Planets, boarding specials, the other Roots/FO deltas and hold fire are not
//! here.
//!
//! **Transport attack** (`Order::Transport { attack: true }`, feature
//! `transport_attack_by_weld`, on in Fo4, the Roots engine): taken only from a
//! seat that is not an AI seat, and only by carriers whose `weldingAnimSpeed` is
//! 0; such a transport boards an enemy whose shields are still up. Everything
//! else is the plain transport. Elsewhere the attack form is refused. Rule from
//! the WORKPLAN row (Roots), not measured; assault ships' faster capture is not
//! here.
//!
//! **Armada I** (read from the executable, static; keys from data; **not
//! measured**: the Armada I bench cannot script scenes). The same pulse, arrival
//! delay, stop rule, crew floor, target shield hold, derelict and capture rules,
//! with these differences: the kills use only the two races' `boardingStrength`
//! (no 1.5 factor, no unit multiplier); the range is centre to centre; an enemy
//! is boardable when its single health pool is at or below 1 % (a latched derelict
//! passes); the carrier keeps its shields; no `transporter`, `canCommandeer` or
//! `canBeCommandeered` (every crewed craft can transport); no capture command; no
//! planets. A transport runs beside the carrier's orders: starting one interrupts nothing, no
//! other order ends it, and only `StopTransport`, a new transport or a refused pulse does
//! (measured; out of range and an enemy above 1 % are refused at once, without approach).
//! After an Armada I capture, what happens to production, officers and
//! the unit cap is not established. A boarding loss that empties the crew latches the
//! target derelict, which empties its health pool (#1484; the latch measured on the
//! original, as is the capture at health 0): a unit taken by a
//! boarding fight starts at health 0 and regenerates from there.
//!
//! **Allies** (Armada II family, measured on stock Armada II): the boarder's own
//! view decides enemy or friend; a friend or ally gains crew up to its maximum
//! and the overflow is lost; an allied derelict revives and stays its owner's.
//! A non-enemy target's shields drop for the transfer and return in full after
//! the hold (its own class's `disableShieldsOnTransport`).
//!
//! Rules, evidence **M** = measured on stock Armada II (bench, 2026-11-15),
//! **S** = read from the executable (static), **D** = read from data:
//! - The first pulse is on the order tick; one pulse per `TRANSPORTER_DELAY`;
//!   each takes `TRANSPORTER_MAX` crew from the carrier (M).
//! - In range when the centre distance is at most `TRANSPORTER_RANGE` plus both
//!   radii (M). Out of range, or an enemy whose shields are not down, the order
//!   is taken and nothing happens: no approach, no beam (M).
//! - Friend (anyone who is not an enemy seat): the party joins at once; crew
//!   above the target's maximum is lost; stops when the target is full (M).
//! - Enemy (a derelict too): shields must be at most 0.01 (M); each party arrives
//!   `TRANSPORTER_ACTION_DELAY` after its pulse (M). Arrival on a derelict adds
//!   the party and captures it (M). Otherwise the boarding fight:
//!   `kills = size x A / D`, `D = defender multiplier x race strength x 1.5`;
//!   capture when `kills > crew` (a tie leaves a derelict that keeps its owner)
//!   with `survivors = (kills - crew) x D / A` (M, two pairings); the survivors
//!   become the crew.
//! - Capture changes owner and race on one tick, the order becomes Stop and the
//!   perceived owner follows (M); the carrier goes on transporting to it.
//! - A capture by fighting needs the crew at zero and survivors left (S). A starbase
//!   (`is_starbase`) taken that way, by any party, lets the capturing seat see what the
//!   old owner's seat sees for 5 s ([`CAPTURE_VIEW`]), one way only, ending early when
//!   the station changes hands again (S). Under the Fleet Operations hooks a craft that
//!   is not a starbase, taken that way by the hooks' own party (the uni-ordnance
//!   boarding effect), is invulnerable for 5 s and shows the remodulation bubble
//!   ([`CAPTURE_INVULNERABLE`]; the hooks, static); transporter, commando-team and
//!   holding-beam parties run the stock rule, which gives a craft nothing (S). A derelict
//!   taken without a fight gets neither.
//! - The carrier stops when `(crew - max) / maxCrew <= crewRedStatus` after a
//!   pulse (M); its shields go to 0 at the first pulse and return in full in one
//!   step a fixed time after the last (M); the target's recharge delay is set to 3.0 s on every
//!   pulse (M).
//!
//! **Content seam (SIM-69).** The numbers come from content: the header's
//! `TRANSPORTER_*` ([`TransportRules`]), the unit's `transporter`,
//! `boardingPartyStrength`, `disableShieldsOnTransport` and `shieldDelay`, the
//! race's `boardingStrength`, `canCommandeer` and `canBeCommandeered` (through
//! `Rules::race_boarding`). Absent keys take the documented defaults of
//! `sta_content`. All of them are in the content digest when set. The
//! executable constants (crew floor 9, the 1.5 defence factor, the carrier's
//! 3.3 s shield return) and the race `crewRedStatus` stay as before.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sta_content::{ContentDb, Profile, UnitDef};
use sta_core::{EntityId, Fixed, PlayerId, TICK_HZ, Tick, Vec3};

use super::casualty::{Ctx, kill_crew};
use super::rules::{Transporter, captured_starbase_shares_its_sight};
use crate::avoid::object_centre;
use crate::relations::Diplomacy;
use crate::view::UnitFlags;
use crate::world::{Entity, EntityKind, Fnv};
use crate::Sim;

/// 0.01: an enemy with at most this much shield is "shields down" (S, M).
const SHIELDS_DOWN: Fixed = Fixed::from_bits(42_949_673);
/// 1.5, the defender's factor of the boarding fight (S, M).
pub(crate) const DEFENCE_FACTOR: Fixed = Fixed::from_bits(6_442_450_944);
/// 0.25, the executable's default `crewRedStatus`.
const DEFAULT_CREW_RED: Fixed = Fixed::from_bits(1 << 30);
/// 5 s of game time: how long a starbase taken by fighting boarders lets the capturing seat see
/// what the station's old owner sees (Armada II family; read from the executable, static).
pub(crate) const CAPTURE_VIEW: Tick = 5 * TICK_HZ as Tick;
/// 5 s of game time: the remodulation-type invulnerability the Fleet Operations hooks give a
/// craft (not a starbase) their own boarding party takes by fighting (read from the hooks, static).
pub(crate) const CAPTURE_INVULNERABLE: Tick = 5 * TICK_HZ as Tick;

/// The transporter numbers of the content: `RTS_CFG.h`'s `TRANSPORTER_*`
/// (the engine's defaults for a key the header leaves out) and the executable's
/// constants (SIM-69).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TransportRules {
    /// `TRANSPORTER_RANGE`, surface to surface.
    pub range: Fixed,
    /// `TRANSPORTER_MAX`: the party size and the carrier's loss per pulse.
    pub party: Fixed,
    /// `TRANSPORTER_DELAY` in ticks.
    pub delay: Tick,
    /// `TRANSPORTER_ACTION_DELAY` in ticks: an enemy party's flight.
    pub action_delay: Tick,
    /// The carrier needs more crew than this to start (9, exe constant, S).
    pub min_crew: Fixed,
    /// The target's shield recharge delay set per pulse when its ODF has no
    /// `shieldDelay` (3.0 s, M); [`shield_hold`] reads the key.
    pub target_shield_hold: Tick,
    /// How long after a pulse the carrier's shields stay off (3.3 s, M; not a data key).
    pub carrier_shield_return: Tick,
    pub transporter: Transporter,
}

/// Seconds as ticks, rounded to the nearest; negative reads as zero.
pub(crate) fn ticks(seconds: Fixed) -> Tick {
    ((i128::from(seconds.to_bits().max(0)) * i128::from(TICK_HZ) + (1 << 31)) >> 32) as Tick
}

impl TransportRules {
    pub(crate) fn of(db: &ContentDb) -> TransportRules {
        let t = db.rules().transporter();
        TransportRules {
            range: t.range,
            party: Fixed::from_int(t.max.clamp(0, 1_000_000) as i32),
            delay: ticks(t.delay),
            action_delay: ticks(t.action_delay),
            min_crew: Fixed::from_int(9),
            target_shield_hold: 3 * TICK_HZ as Tick,
            carrier_shield_return: 99,
            transporter: Transporter::of(db.profile()),
        }
    }
}

/// A pool at or below 1 % is "down" for the enemy gate of Armada I (S): the
/// ratio of the shield pool when the unit has one, else of the hull pool (Armada
/// I has a single health pool; the sim holds it as the hull when the converted
/// definition has no shield maximum). A derelict passes: the original's latch
/// zeroes that pool, which the sim keeps as hull.
fn pool_down(e: &Entity, derelict: bool) -> bool {
    if derelict {
        return true;
    }
    let (now, max) = if e.shields.max > Fixed::ZERO {
        let pools = if e.shields.directional { 4 } else { 1 };
        (
            e.shields.now[..pools].iter().copied().fold(Fixed::ZERO, |sum, n| sum + n),
            e.shields.caps()[..pools].iter().copied().fold(Fixed::ZERO, |sum, n| sum + n),
        )
    } else {
        (e.hull[0], e.hull[1])
    };
    max <= Fixed::ZERO || now * Fixed::from_int(100) <= max
}

/// Whether the unit's game family allows `Order::Transport` at all, whatever its crew: a crewed unit of the
/// Armada II family (`crew_loss_on_hit`, see the module docs) or of the Armada I profile (SIM-71); never a planet.
/// The unit's `transporter` key is not part of it: in the Armada II family it only decides whether the player's
/// palette offers the command, and an order that arrives otherwise is taken without it (no reader of the flag in
/// the order path; read from the executable, static). Read-only; a client shows its button from this, from
/// [`can_transport`] and from its own palette rule.
pub fn transport_allowed(db: &ContentDb, def: &UnitDef, crew_max: Fixed) -> bool {
    let crewed = crew_max > Fixed::ZERO;
    def.planet_role.is_none()
        && crewed
        && (Transporter::of(db.profile()) == Transporter::RacesOnly || db.unit_features(def).crew_loss_on_hit)
}

/// The sim's own answer to "may this unit be ordered to transport now?": [`transport_allowed`] and
/// the crew floors (`crew` is current and maximum crew: the carrier needs more than the
/// executable's 9 and more than one party). Read-only; the order validation uses it.
pub fn can_transport(db: &ContentDb, def: &UnitDef, crew: [Fixed; 2]) -> bool {
    let rules = TransportRules::of(db);
    transport_allowed(db, def, crew[1]) && crew[0] > rules.min_crew && crew[0] > rules.party
}

/// `boardingPartyStrength` (1.0 when absent).
fn boarding_multiplier(def: &UnitDef) -> Fixed {
    def.transport.boarding_party_strength
}

/// The race's `boardingStrength` (1.0 when absent).
pub(crate) fn race_strength(db: &ContentDb, race: &str) -> Fixed {
    db.rules().race_boarding(race).boarding_strength
}

/// Race `canBeCommandeered` (true when absent).
fn can_be_commandeered(db: &ContentDb, race: &str) -> bool {
    db.rules().race_boarding(race).can_be_commandeered
}

/// Race `canCommandeer` (true when absent).
fn can_commandeer(db: &ContentDb, race: &str) -> bool {
    db.rules().race_boarding(race).can_commandeer
}

/// `disableShieldsOnTransport` (true when absent).
fn drops_shields(def: &UnitDef) -> bool {
    def.transport.disable_shields_on_transport
}

/// The recharge hold set on a boarded target: its `shieldDelay`, else the default.
fn shield_hold(db: &ContentDb, def: &UnitDef, rules: &TransportRules) -> Tick {
    shield_delay(db, def, rules.target_shield_hold)
}

/// A unit's `shieldDelay` in ticks, its parent class's when its own ODF has none; without a value in the
/// class chain, what each game does then.
pub(crate) fn shield_delay(db: &ContentDb, def: &UnitDef, fallback: Tick) -> Tick {
    if let Some(seconds) = def.transport.shield_delay {
        return ticks(seconds);
    }
    match db.profile() {
        // The root craft class starts the key at zero and no hook reads it (read from the executables, static).
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => 0,
        // INTERIM: STA64's own wait.
        Profile::Sta1Classic | Profile::Native => fallback,
    }
}

/// The carrier race's `crewRedStatus` (data), the executable's 0.25 when absent.
pub(crate) fn crew_red_status(db: &ContentDb, race: &str) -> Fixed {
    db.rules().race_repair_of(race).and_then(|r| r.crew_red_status).unwrap_or(DEFAULT_CREW_RED)
}

/// One carrier's transport.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TransportRow {
    pub target: EntityId,
    pub next_pulse: Tick,
    /// A transport attack: the enemy's shields do not stop it.
    pub attack: bool,
}

/// A boarding party in flight to an enemy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Party {
    pub arrive: Tick,
    pub seq: u32,
    pub target: EntityId,
    pub size: Fixed,
    /// `boardingStrength` of the race times the carrier's `boardingPartyStrength`.
    pub strength: Fixed,
    /// The boarders' race (the carrier's at the pulse); empty when it had none.
    pub race: String,
    pub team: PlayerId,
    /// The carrier; a party whose carrier is gone is lost (S).
    pub source: EntityId,
}

/// The transporter state; in the digest and the snapshot once any exists.
#[derive(Debug, Clone, Default)]
pub struct Transports {
    rows: BTreeMap<EntityId, TransportRow>,
    /// Ascending `(arrive, seq)`.
    parties: Vec<Party>,
    next_seq: u32,
    /// Shield recharge held until this tick (exclusive): targets and carriers.
    /// Keyed by entity and kind ([`TARGET_HOLD`], [`CARRIER_HOLD`]), so a unit that is a
    /// carrier and an enemy's target at once keeps both; each kind keeps its later end.
    pub(crate) holds: BTreeMap<(EntityId, u8), Tick>,
}

/// Hold kind: the unit is a boarded enemy whose recharge delay was set.
pub(crate) const TARGET_HOLD: u8 = 0;
/// Hold kind: the unit is a carrier whose shields are off; they return in full when it ends.
pub(crate) const CARRIER_HOLD: u8 = 1;

/// A party as a snapshot row: arrive, seq, target, size bits, strength bits, race, team, source.
pub type PartyRow = (Tick, u32, EntityId, i64, i64, String, PlayerId, EntityId);

/// The snapshot form of [`Transports`] (format 29; `attacks` from format 35).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransportsRec {
    pub version: u8,
    /// `(carrier, target, next pulse)`, ascending carrier.
    pub rows: Vec<(EntityId, EntityId, Tick)>,
    /// `(arrive, seq, target, size bits, strength bits, race, team, source)`, ascending `(arrive, seq)`.
    pub parties: Vec<PartyRow>,
    pub next_seq: u32,
    /// `(entity, kind, held until)`, ascending `(entity, kind)`.
    pub holds: Vec<(EntityId, u8, Tick)>,
    /// Carriers whose transport is an attack, ascending (version 2, format 35).
    pub attacks: Vec<EntityId>,
}

/// May this carrier transport attack (Roots): the switch and `weldingAnimSpeed = 0`.
pub fn attack_capable(db: &ContentDb, d: &UnitDef) -> bool {
    db.unit_features(d).transport_attack_by_weld && d.transport.welding_anim_speed == Some(Fixed::ZERO)
}

fn alive(e: &Entity) -> bool {
    e.hull[0] > Fixed::ZERO && !e.flags.contains(UnitFlags::DYING)
}

/// Centre distance at most `reach`, in 128-bit arithmetic (no square root).
fn within(a: Vec3, b: Vec3, reach: Fixed) -> bool {
    let d = |p: Fixed, q: Fixed| i128::from(p.to_bits()) - i128::from(q.to_bits());
    let (dx, dy, dz) = (d(a.x, b.x), d(a.y, b.y), d(a.z, b.z));
    let r = i128::from(reach.to_bits().max(0));
    dx * dx + dy * dy + dz * dz <= r * r
}

/// Total shield strength of a unit.
fn shield_total(e: &Entity) -> Fixed {
    e.shields.now.iter().fold(Fixed::ZERO, |a, &s| a + s)
}

impl Transports {
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty() && self.parties.is_empty() && self.holds.is_empty()
    }

    /// Every active transport as `(carrier, target)`, ascending carrier.
    pub fn pairs(&self) -> impl Iterator<Item = (EntityId, EntityId)> + '_ {
        self.rows.iter().map(|(&c, r)| (c, r.target))
    }

    /// The target a carrier is transporting to.
    pub fn target_of(&self, carrier: EntityId) -> Option<EntityId> {
        self.rows.get(&carrier).map(|r| r.target)
    }

    /// Parties on their way to a target.
    pub fn incoming(&self, target: EntityId) -> usize {
        self.parties.iter().filter(|p| p.target == target).count()
    }

    /// Whether a unit's shields may not recharge now.
    pub(crate) fn shields_held(&self, id: EntityId) -> bool {
        self.holds.contains_key(&(id, TARGET_HOLD)) || self.holds.contains_key(&(id, CARRIER_HOLD))
    }

    /// Whether a transporter's pulse holds the target's shields now (the Armada II family: its `shieldDelay`
    /// countdown).
    pub(crate) fn target_held(&self, id: EntityId) -> bool {
        self.holds.contains_key(&(id, TARGET_HOLD))
    }

    /// Whether a transfer's pulse still holds the unit's shields off ([`CARRIER_HOLD`]).
    pub(crate) fn carrier_held(&self, id: EntityId) -> bool {
        self.holds.contains_key(&(id, CARRIER_HOLD))
    }

    /// A target's pulse hold stands still for one tick, as the craft's shield countdown does
    /// ([`super::damage::shield_delay_counts`]).
    pub(crate) fn pause_target_hold(&mut self, id: EntityId) {
        if let Some(until) = self.holds.get_mut(&(id, TARGET_HOLD)) {
            *until = until.saturating_add(1);
        }
    }

    /// The same for a carrier whose update is skipped.
    pub(crate) fn pause_carrier_hold(&mut self, id: EntityId) {
        if let Some(until) = self.holds.get_mut(&(id, CARRIER_HOLD)) {
            *until = until.saturating_add(1);
        }
    }

    /// Parties on their way to a craft whose update is skipped wait a tick longer: the craft itself counts them down
    /// (read from the executables, static).
    fn hold_parties(&mut self, skipped: impl Fn(EntityId) -> bool) {
        let mut any = false;
        for p in self.parties.iter_mut().filter(|p| skipped(p.target)) {
            p.arrive += 1;
            any = true;
        }
        if any {
            self.parties.sort_by_key(|p| (p.arrive, p.seq));
        }
    }

    /// Holds that ended by `tick` are dropped (before the recharge pass); returns the
    /// carriers whose shields-off hold ended, ascending.
    pub(crate) fn expire(&mut self, tick: Tick) -> Vec<EntityId> {
        let ended: Vec<EntityId> = self.holds.iter().filter(|((_, kind), until)| *kind == CARRIER_HOLD && **until <= tick).map(|((id, _), _)| *id).collect();
        self.holds.retain(|_, until| *until > tick);
        ended
    }

    /// Hold `id` of `kind` until `until`, keeping a later end if there is one.
    pub(super) fn hold(&mut self, id: EntityId, kind: u8, until: Tick) {
        let held = self.holds.entry((id, kind)).or_insert(until);
        *held = (*held).max(until);
    }

    /// A carrier's transport ends (a new order, a change of owner).
    pub(crate) fn end(&mut self, carrier: EntityId) {
        self.rows.remove(&carrier);
    }

    /// An entity left the world.
    pub(crate) fn remove_entity(&mut self, id: EntityId) {
        self.rows.remove(&id);
        self.rows.retain(|_, r| r.target != id);
        self.parties.retain(|p| p.target != id);
        self.holds.remove(&(id, TARGET_HOLD));
        self.holds.remove(&(id, CARRIER_HOLD));
        self.reset_seq();
    }

    fn reset_seq(&mut self) {
        if self.parties.is_empty() {
            self.next_seq = 0;
        }
    }

    /// Queue a party in flight; it arrives at its `arrive` tick ([`crate::Sim::step_transports`]).
    pub(crate) fn send(&mut self, mut party: Party) {
        party.seq = self.next_seq;
        self.next_seq = self.next_seq.wrapping_add(1);
        let at = self.parties.partition_point(|p| (p.arrive, p.seq) <= (party.arrive, party.seq));
        self.parties.insert(at, party);
    }

    pub(crate) fn to_rec(&self) -> TransportsRec {
        let Transports { rows, parties, next_seq, holds } = self;
        TransportsRec {
            version: 2,
            rows: rows.iter().map(|(&c, &TransportRow { target, next_pulse, attack: _ /* `attacks` */ })| (c, target, next_pulse)).collect(),
            attacks: rows.iter().filter(|(_, r)| r.attack).map(|(c, _)| *c).collect(),
            parties: parties
                .iter()
                .map(|Party { arrive, seq, target, size, strength, race, team, source }| {
                    (*arrive, *seq, *target, size.to_bits(), strength.to_bits(), race.clone(), *team, *source)
                })
                .collect(),
            next_seq: *next_seq,
            holds: holds.iter().map(|((id, kind), t)| (*id, *kind, *t)).collect(),
        }
    }

    /// Rebuild from a snapshot record: ascending ids and order keys, entities that exist, sane sizes.
    pub(crate) fn from_rec(rec: TransportsRec, exists: impl Fn(EntityId) -> bool) -> Option<Transports> {
        if rec.version != 2
            || !rec.rows.windows(2).all(|w| w[0].0 < w[1].0)
            || !rec.attacks.windows(2).all(|w| w[0] < w[1])
            || !rec.attacks.iter().all(|c| rec.rows.binary_search_by_key(c, |r| r.0).is_ok())
            || !rec.holds.windows(2).all(|w| (w[0].0, w[0].1) < (w[1].0, w[1].1))
            || !rec.parties.windows(2).all(|w| (w[0].0, w[0].1) < (w[1].0, w[1].1))
        {
            return None;
        }
        const LIMIT: i64 = 1_000_000i64 << 32;
        let rows_ok = rec.rows.iter().all(|r| exists(r.0) && exists(r.1) && r.0 != r.1);
        let parties_ok = rec.parties.iter().all(|p| p.1 < rec.next_seq && exists(p.2) && (1..=LIMIT).contains(&p.3) && (0..=LIMIT).contains(&p.4));
        let holds_ok = rec.holds.iter().all(|h| exists(h.0) && h.1 <= CARRIER_HOLD);
        if !(rows_ok && parties_ok && holds_ok) || (rec.parties.is_empty() && rec.next_seq != 0) {
            return None;
        }
        Some(Transports {
            rows: rec.rows.into_iter().map(|(c, target, next_pulse)| (c, TransportRow { target, next_pulse, attack: rec.attacks.binary_search(&c).is_ok() })).collect(),
            parties: rec
                .parties
                .into_iter()
                .map(|(arrive, seq, target, size, strength, race, team, source)| Party {
                    arrive,
                    seq,
                    target,
                    size: Fixed::from_bits(size),
                    strength: Fixed::from_bits(strength),
                    race,
                    team,
                    source,
                })
                .collect(),
            next_seq: rec.next_seq,
            holds: rec.holds.into_iter().map(|(id, kind, until)| ((id, kind), until)).collect(),
        })
    }

    pub(crate) fn hash_into(&self, h: &mut Fnv) {
        h.str("transports-v1");
        h.u64(self.rows.len() as u64);
        for (c, r) in &self.rows {
            h.u64(u64::from(c.0));
            h.u64(u64::from(r.target.0));
            h.u64(r.next_pulse);
        }
        h.u64(self.parties.len() as u64);
        for p in &self.parties {
            h.u64(p.arrive);
            h.u64(u64::from(p.seq));
            h.u64(u64::from(p.target.0));
            h.fixed(p.size);
            h.fixed(p.strength);
            h.str(&p.race);
            h.u64(u64::from(p.team.0));
            h.u64(u64::from(p.source.0));
        }
        h.u64(u64::from(self.next_seq));
        h.u64(self.holds.len() as u64);
        for ((id, kind), until) in &self.holds {
            h.u64(u64::from(id.0));
            h.u64(u64::from(*kind));
            h.u64(*until);
        }
        // Only when there is one, so runs without a transport attack keep their digests.
        if self.rows.values().any(|r| r.attack) {
            h.str("transport-attacks");
            for (c, _) in self.rows.iter().filter(|(_, r)| r.attack) {
                h.u64(u64::from(c.0));
            }
        }
    }

    /// A sample with a transport, a party in flight and two shield holds (digest pin).
    #[cfg(test)]
    pub(crate) fn sample_for_test() -> Transports {
        let (carrier, target) = (EntityId(2), EntityId(1));
        let mut t = Transports::default();
        t.rows.insert(carrier, TransportRow { target, next_pulse: 120, attack: false });
        t.send(Party { arrive: 135, seq: 0, target, size: Fixed::from_int(5), strength: Fixed::ONE, race: "federation".into(), team: PlayerId(0), source: carrier });
        t.holds.insert((carrier, CARRIER_HOLD), 219);
        t.holds.insert((carrier, TARGET_HOLD), 205);
        t.holds.insert((target, TARGET_HOLD), 210);
        t
    }
}

/// One party's boarding fight: `kills = size x A / D`; when `kills > crew`,
/// `survivors = (kills - crew) x D / A` (measured), else none.
pub(crate) fn outcome(size: Fixed, attack: Fixed, defence: Fixed, crew: Fixed) -> (Fixed, Fixed) {
    let kills = size * attack / defence;
    if kills > crew && attack > Fixed::ZERO {
        (kills, (kills - crew) * defence / attack)
    } else {
        (kills, Fixed::ZERO)
    }
}

impl Sim {
    /// The transporter state (read-only).
    pub fn transports(&self) -> &Transports {
        &self.transports
    }

    /// A launched party that would fight this owner if it arrived now. Transport
    /// orders and shield holds alone are not boarding; arrival also loses a party
    /// whose source left the world and checks the party's current diplomatic view.
    pub(crate) fn has_incoming_hostile_party(&self, target: EntityId, owner: PlayerId) -> bool {
        let diplomacy = Diplomacy::new(&self.players, &self.relations);
        self.transports.parties.iter().any(|p| {
            p.target == target && self.units.get(p.source).is_some() && diplomacy.is_enemy(p.team, owner)
        })
    }

    /// `Order::Transport`: see the module docs. The order is taken for a unit that
    /// is a transporter with more than `min_crew`, whatever the range or the
    /// target's shields (the pulse tests those); false when no unit could take it.
    pub(crate) fn apply_transport(&mut self, player: PlayerId, carriers: &[EntityId], target: EntityId, attack: bool) -> bool {
        let Some(db) = self.content.clone() else { return false };
        // Transport attack (Roots): never from an AI seat.
        if attack && (self.ai_seats.binary_search(&player).is_ok() || !player.is_player()) {
            return false;
        }
        let races_only = Transporter::of(db.profile()) == Transporter::RacesOnly;
        // Gemini duplicates are barred at either end of a transport.
        if races_only && self.specials.is_gemini(target) {
            return false;
        }
        let Some(t) = self.units.get(target).filter(|t| alive(t)) else { return false };
        let target_ok = matches!(t.kind, EntityKind::Craft | EntityKind::Station)
            && t.crew.is_some_and(|c| c[1] >= Fixed::ONE)
            && db.unit(t.def).is_some_and(|d| d.planet_role.is_none());
        if !target_ok || !(races_only || can_be_commandeered(&db, self.unit_race(target).unwrap_or(""))) {
            return false;
        }
        let target_owner = t.owner;
        let mut ids: Vec<EntityId> = carriers
            .iter()
            .copied()
            .filter(|&id| {
                id != target
                    && !self.production.is_welding(id)
                    && !(races_only && self.specials.is_gemini(id))
                    && self.units.get(id).filter(|u| alive(u)).is_some_and(|u| {
                        let def = db.unit(u.def);
                        matches!(u.kind, EntityKind::Craft | EntityKind::Station)
                            // The carrier's race must be allowed to take units of another team.
                            && (races_only || self.same_team(u.owner, target_owner) || can_commandeer(&db, self.unit_race(id).unwrap_or("")))
                            && (!player.is_player() || u.owner == player)
                            && def.is_some_and(|d| u.crew.is_some_and(|c| can_transport(&db, d, c)))
                            && (!attack || def.is_some_and(|d| attack_capable(&db, d)))
                    })
            })
            .collect();
        ids.sort();
        ids.dedup();
        if ids.is_empty() {
            return false;
        }
        // The transport replaces whatever the carrier is doing, like every such order, or runs beside
        // it; the carrier does not move.
        if !races_only {
            self.weapons.stop_attack(&self.units, player, &ids);
            self.economy.cancel(self.content.as_deref(), &self.units, player, &ids);
            self.production.cancel(&db, &self.units, &mut self.economy, player, &ids);
            self.clear_scripted(player, &ids);
            for &id in &ids {
                self.watchdog.remove(id);
                self.movement.clear_waypoints(id);
                self.set_target(id, None);
                self.colonies.end_process(id, false);
            }
        }
        for &id in &ids {
            self.transports.rows.insert(id, TransportRow { target, next_pulse: self.clock, attack });
        }
        true
    }

    /// `Order::StopTransport`: end the transport of each of the player's carriers that has
    /// one. A party already in flight still arrives. False when none was transporting.
    pub(crate) fn apply_stop_transport(&mut self, player: PlayerId, carriers: &[EntityId]) -> bool {
        let mut ended = false;
        for &id in carriers {
            if self.units.get(id).is_some_and(|u| !player.is_player() || u.owner == player) {
                ended |= self.transports.rows.remove(&id).is_some();
            }
        }
        ended
    }

    /// What other orders do to a transporting carrier: they end its transport, where it is an order itself
    /// ([`Transporter`]).
    pub(crate) fn transports_after_order(&mut self, player: PlayerId, order: &crate::command::Order) {
        use crate::command::Order;
        if self.transports.rows.is_empty() || self.content.as_deref().is_some_and(|db| Transporter::of(db.profile()) == Transporter::RacesOnly) {
            return;
        }
        let units: &[EntityId] = match order {
            Order::Stop { units }
            | Order::StandDown { units }
            | Order::Move { units, queue: false, .. }
            | Order::MoveWarp { units, .. }
            | Order::Attack { units, .. }
            | Order::TacticalAttack { units, .. }
            | Order::Mine { units, .. }
            | Order::Patrol { units, .. }
            | Order::SearchAndDestroy { units }
            | Order::Scout { units }
            | Order::AttackAny { units }
            | Order::AttackPoint { units, .. }
            | Order::TacticalAttackPoint { units, .. }
            | Order::Guard { units, .. }
            | Order::Colonize { units, .. } => units,
            Order::Build { builder, .. } | Order::BuildFacing { builder, .. } => std::slice::from_ref(builder),
            _ => return,
        };
        for &id in units {
            if self.units.get(id).is_some_and(|u| !player.is_player() || u.owner == player) {
                self.transports.end(id);
            }
        }
    }

    /// One tick: every carrier's due pulse (ascending id), then the parties that arrive (in order).
    pub(crate) fn step_transports(&mut self) {
        if self.transports.is_empty() {
            return;
        }
        let Some(db) = self.content.clone() else { return };
        let rules = TransportRules::of(&db);
        let ids: Vec<EntityId> = self.transports.rows.keys().copied().collect();
        for id in ids {
            let Some(row) = self.transports.rows.get(&id).copied() else { continue };
            if self.specials.update_skipped(db.profile(), id, self.clock) {
                if let Some(row) = self.transports.rows.get_mut(&id).filter(|r| r.next_pulse > self.clock) {
                    row.next_pulse += 1;
                }
                continue;
            }
            if self.clock >= row.next_pulse && !self.pulse(&db, &rules, id, row.target) {
                self.transports.rows.remove(&id);
            }
        }
        self.transports.hold_parties(|id| self.specials.update_skipped(db.profile(), id, self.clock));
        let due = self.transports.parties.partition_point(|p| p.arrive <= self.clock);
        let arriving: Vec<Party> = self.transports.parties.drain(..due).collect();
        self.transports.reset_seq();
        for party in arriving {
            self.resolve_party(&db, party);
        }
    }

    /// One pulse of `carrier` to `target`; false when the transport ends.
    fn pulse(&mut self, db: &ContentDb, rules: &TransportRules, carrier: EntityId, target: EntityId) -> bool {
        let attack = self.transports.rows.get(&carrier).is_some_and(|r| r.attack);
        let Some(c) = self.units.get(carrier).filter(|u| alive(u)) else { return false };
        let Some(t) = self.units.get(target).filter(|u| alive(u)) else { return false };
        let (Some(cdef), Some(tdef)) = (db.unit(c.def), db.unit(t.def)) else { return false };
        let (Some([cnow, cmax]), Some([tnow, tmax])) = (c.crew, t.crew) else { return false };
        let races_only = rules.transporter == Transporter::RacesOnly;
        // Centre to centre or surface to surface.
        let near = if races_only {
            within(c.pos, t.pos, rules.range)
        } else {
            within(object_centre(db, c), object_centre(db, t), rules.range + cdef.class_radius() + tdef.class_radius())
        };
        if tmax < Fixed::ONE || !near {
            return false;
        }
        let (owner, tshield, tpos_owner) = (c.owner, shield_total(t), t.owner);
        let enemy = Diplomacy::new(&self.players, &self.relations).is_enemy(owner, tpos_owner);
        if enemy {
            let derelict = self.subsystems.get(target).is_some_and(|r| r.derelict);
            if !attack && if races_only { !pool_down(t, derelict) } else { tshield > SHIELDS_DOWN } {
                return false;
            }
        } else if tnow >= tmax {
            return false;
        }
        let size = rules.party.min(cnow);
        if size <= Fixed::ZERO {
            return false;
        }
        let strength = race_strength(db, self.unit_race(carrier).unwrap_or("")) * if races_only { Fixed::ONE } else { boarding_multiplier(cdef) };
        let race = self.unit_race(carrier).unwrap_or("").to_owned();
        // Each end by its own class's key (read from the executables, static).
        let [drops, target_drops] = [cdef, tdef].map(|def| !races_only && drops_shields(def));
        let [delay, target_delay] = [cdef, tdef].map(|def| shield_delay(db, def, rules.target_shield_hold));
        let tick = self.clock;
        if enemy {
            self.transports.hold(target, TARGET_HOLD, tick + shield_hold(db, tdef, rules));
        } else if target_drops {
            // A non-enemy target's shields drop for the transfer too and return in full after the
            // hold, like the carrier's (M on an allied target; an own-team target is assumed equal).
            self.record_downed_shields(target, target_delay);
            if let Some(t) = self.units.get_mut(target) {
                t.shields.now = [Fixed::ZERO; 4];
            }
            self.transports.hold(target, CARRIER_HOLD, tick + rules.carrier_shield_return);
        }
        if drops {
            self.record_downed_shields(carrier, delay);
        }
        let Some(c) = self.units.get_mut(carrier) else { return false };
        c.crew = Some([cnow - size, cmax]);
        if drops {
            c.shields.now = [Fixed::ZERO; 4];
            self.transports.hold(carrier, CARRIER_HOLD, tick + rules.carrier_shield_return);
        }
        let party = Party { arrive: tick + if enemy { rules.action_delay } else { 0 }, seq: 0, target, size, strength, race: race.clone(), team: owner, source: carrier };
        if enemy {
            self.transports.send(party);
        } else {
            self.resolve_party(db, party);
        }
        if let Some(r) = self.transports.rows.get_mut(&carrier) {
            r.next_pulse = tick + rules.delay;
        }
        // The stop level: another pulse would take the crew to the race's red status.
        let red = crew_red_status(db, &race);
        let after = cnow - size;
        // Equality stops (M); the 32.32 value of 0.2 is a hair under, so the level is
        // rounded to 1/65536 before the comparison.
        let level = Fixed::from_bits(((red * cmax).to_bits() + (1 << 15)) & !((1i64 << 16) - 1));
        after - rules.party > level
    }

    /// A party reaches its target (see the module docs). True when it took the target by
    /// fighting (not a derelict taken without a fight).
    pub(crate) fn resolve_party(&mut self, db: &ContentDb, p: Party) -> bool {
        let target = p.target;
        let fought = self.resolve_arrival(db, p);
        let clears_at_once = match db.profile() {
            // It runs no casualty model to clear the derelict latch, so a re-crewed unit clears it here
            // (S: crew of 1 or more).
            Profile::Sta1Classic => true,
            // The casualty model clears it on the next tick (`casualty::step`).
            Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 | Profile::Native => false,
        };
        if clears_at_once {
            let Some(t) = self.units.get_mut(target).filter(|t| alive(t)) else { return fought };
            let (Some(def), Some([now, _])) = (db.unit(t.def), t.crew) else { return fought };
            if now >= Fixed::ONE && self.subsystems.get(target).is_some_and(|r| r.derelict) {
                let mut ctx = Ctx { upgrades: &Default::default(), subsystems: &mut self.subsystems, rng: &mut self.rng, switches: &self.switches, colonies: &mut self.colonies, timed: Some((&self.specials, self.clock)) };
                super::casualty::clear_derelict(t, def, &mut ctx);
            }
        }
        fought
    }

    /// True when the party took the target by fighting.
    fn resolve_arrival(&mut self, db: &ContentDb, p: Party) -> bool {
        // A party whose carrier is gone is lost (S).
        if self.units.get(p.source).is_none() {
            return false;
        }
        let Some(t) = self.units.get(p.target).filter(|t| alive(t)) else { return false };
        let Some([now, max]) = t.crew.filter(|c| c[1] > Fixed::ZERO) else { return false };
        let Some(def) = db.unit(t.def) else { return false };
        let owner = t.owner;
        let derelict = self.subsystems.get(p.target).is_some_and(|r| r.derelict);
        let enemy = Diplomacy::new(&self.players, &self.relations).is_enemy(p.team, owner);
        if !enemy {
            // Crew above the maximum is lost (M).
            if let Some(t) = self.units.get_mut(p.target) {
                t.crew = Some([(now + p.size).min(max), max]);
            }
            if derelict && !p.race.is_empty() && self.same_team(p.team, owner) {
                self.attrs.set_race(p.target, &p.race);
            }
            return false;
        }
        if derelict {
            if let Some(t) = self.units.get_mut(p.target) {
                t.crew = Some([(now + p.size).min(max), max]);
            }
            // Taken without a fight: no shared view, no invulnerability (S).
            self.capture(p.target, &p);
            return false;
        }
        let race = race_strength(db, self.unit_race(p.target).unwrap_or(""));
        let defence = match Transporter::of(db.profile()) {
            Transporter::RacesOnly => race,
            Transporter::UnitAndRace => boarding_multiplier(def) * race * DEFENCE_FACTOR,
        };
        if defence <= Fixed::ZERO {
            return false;
        }
        let (kills, survivors) = outcome(p.size, p.strength, defence, now);
        let takes = kills > now;
        let mut ctx = Ctx { upgrades: &Default::default(), subsystems: &mut self.subsystems, rng: &mut self.rng, switches: &self.switches, colonies: &mut self.colonies, timed: Some((&self.specials, self.clock)) };
        let Some(t) = self.units.get_mut(p.target) else { return false };
        // Armada I's latch empties the health pool (see `casualty::a1_empty_health`).
        let latched = kill_crew(t, &mut ctx, kills) && db.unit_features(def).a1_compat;
        if latched {
            super::casualty::a1_empty_health(t);
            self.a1_drop_attacks_on(p.target);
        }
        let Some(t) = self.units.get_mut(p.target) else { return false };
        let emptied = t.crew.is_some_and(|c| c[0] <= Fixed::ZERO);
        if takes && survivors > Fixed::ZERO && emptied && self.capture(p.target, &p) {
            if let Some(t) = self.units.get_mut(p.target) {
                t.crew = Some([survivors.min(max), max]);
            }
            // A starbase taken by fighting boarders, whatever brought them, lets the capturing seat see
            // what the old owner sees for 5 s, one way only (ends early in `Specials::capture_views`).
            if def.is_starbase && captured_starbase_shares_its_sight(db.profile()) && owner != p.team && self.players.iter().any(|(q, _)| *q == owner) {
                self.specials.give_capture_view(p.target, p.source, p.team, owner, self.clock.saturating_add(CAPTURE_VIEW));
            }
            return true;
        } else if emptied {
            // A tie (or a refused capture) leaves a derelict that keeps its owner; its order is Stop.
            self.stop_order(p.target);
        }
        false
    }

    /// Armada I: when a unit latches derelict, every attack on it ends, ordered or picked;
    /// an attack order given afterwards holds (measured on the original, for a crew loss by
    /// script and by weapon fire).
    pub(crate) fn a1_drop_attacks_on(&mut self, target: EntityId) {
        for id in self.weapons.attackers_of(target) {
            self.stop_order(id);
        }
    }

    /// The unit's order becomes Stop (as a capture leaves it).
    pub(crate) fn stop_order(&mut self, id: EntityId) {
        self.specials.cancel_fleet_ram(id);
        self.weapons.stop_attack(&self.units, PlayerId::SCRIPT, &[id]);
        self.clear_scripted(PlayerId::SCRIPT, &[id]);
        self.movement.clear_waypoints(id);
        self.set_target(id, None);
    }

    /// Carriers whose shields-off hold ended get their shields back in full in one step (measured).
    pub(crate) fn restore_carrier_shields(&mut self, carriers: &[EntityId]) {
        for &id in carriers {
            let derelict = self.subsystems.get(id).is_some_and(|r| r.derelict);
            if let Some(u) = self.units.get_mut(id).filter(|u| alive(u) && !derelict && !u.shields.armour) {
                u.shields.set_fraction(Fixed::ONE);
            }
        }
    }

    fn same_team(&self, a: PlayerId, b: PlayerId) -> bool {
        let team_of = |p: PlayerId| self.players.iter().find(|(q, _)| *q == p).map(|(_, t)| *t);
        a == b || team_of(a).is_some() && team_of(a) == team_of(b)
    }

    /// The boarders take the unit: owner and race on this tick, the perceived
    /// owner with them, the order Stop (by the shared guarded transfer).
    fn capture(&mut self, id: EntityId, p: &Party) -> bool {
        // A captured yard's queue is lost with nothing refunded to either side (M);
        // the shared transfer would refund the old owner's paid items. Cargo and
        // special energy are not touched by the transfer (M).
        let queue = self.production.take_queue_for_capture(id);
        if !self.transfer_owner(PlayerId::SCRIPT, id, p.team) {
            self.production.restore_queue_after_refused_capture(id, queue);
            return false;
        }
        // The transfer keeps what the unit showed; the boarders show themselves, which ends attacks on it
        // from a side that now sees it otherwise.
        self.set_perceived_owner(id, p.team);
        if !p.race.is_empty() {
            self.attrs.set_race(id, &p.race);
        }
        true
    }
}
