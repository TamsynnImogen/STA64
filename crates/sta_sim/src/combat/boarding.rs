//! The transporter order, crew transfer, boarding and capture (SIM-46 P1).
//!
//! Armada II family: a transport is accepted when the carrier's resolved
//! features have `crew_loss_on_hit` (stock A2, Classic, FO 3.x, Roots), because
//! the derelict latch the capture rules lean on exists only there. The Armada I
//! profile (SIM-71) is accepted too, with its own differences below; Native is
//! refused. Planets, boarding specials, the other Roots/FO deltas and hold fire are not
//! here.
//!
//! **Transport attack** (`Order::Transport { attack: true }`, Armada II family; read
//! from the executables and the hooks, static). It is an attack: the craft closes in and
//! fires. While its target can be boarded (an enemy with its shields down, in transporter
//! range, more own crew than the floor) it beams parties over instead, and neither fires nor
//! manoeuvres ([`Sim::step_transport_attacks`]). It has no red status stop: it goes on to the crew floor.
//! - A craft with `ASSAULT` takes the order; in Roots any craft does that may attack at all. The palette offers
//!   it for `ASSAULT`, and in Roots for now for `weldingAnimSpeed` 0 as well ([`attack_offered`]).
//! - A plain attack of a craft with `ASSAULT` becomes one, by who commands it and its special
//!   weapon autonomy ([`TransportAttack`]).
//! - On a target it was not ordered at, a human's craft boards at high special weapon autonomy, at
//!   medium only with more than half its crew, at low not. The hooks compare the crews besides.
//! - Roots: a plain transport order of a craft with `weldingAnimSpeed` 0 that cannot start
//!   becomes one too (measured on a shielded target).
//! - It ends when its target becomes an ally's, as after the capture. The original then takes up the
//!   order before it; STA64 stops the craft.
//!
//! Not modelled: the original boards only once the target is within weapon range too.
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
//! A non-enemy target's shields drop for the transfer and return like the
//! carrier's (its own class's `disableShieldsOnTransport`; [`crate::nebula::shields`]).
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
//!   pulse (M); its shields go to 0 at the first pulse and return as
//!   [`crate::nebula::shields`] says; the target's recharge delay is set to 3.0 s on every
//!   pulse (M).
//!
//! **Content seam (SIM-69).** The numbers come from content: the header's
//! `TRANSPORTER_*` ([`TransportRules`]), the unit's `transporter`,
//! `boardingPartyStrength`, `disableShieldsOnTransport` and `shieldDelay`, the
//! race's `boardingStrength`, `canCommandeer` and `canBeCommandeered` (through
//! `Rules::race_boarding`). Absent keys take the documented defaults of
//! `sta_content`. All of them are in the content digest when set. The
//! executable constants (crew floor 9, the 1.5 defence factor) and the race `crewRedStatus` stay as before.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use sta_content::{ContentDb, Profile, UnitDef};
use sta_core::{EntityId, Fixed, PlayerId, TICK_HZ, Tick, Vec3};

use super::casualty::{Ctx, kill_crew};
use super::rules::{TransportAttack, Transporter, captured_starbase_shares_its_sight};
use crate::avoid::object_centre;
use crate::production::rules::LostJobs;
use crate::view::UnitFlags;
use crate::world::{Entity, EntityKind, Fnv};
use crate::{Sim, SimEvent};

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
    /// Boarded enemies whose recharge delay a pulse set: their shields do not recharge until this tick (exclusive).
    pub(crate) holds: BTreeMap<EntityId, Tick>,
    /// The craft whose attack is a transport attack, boarding or not.
    attacks: BTreeSet<EntityId>,
    /// The tick before which a carrier whose transport ended sends no party: stopping and starting anew does not
    /// shorten the wait between two (Armada II family; read from the executable, static).
    waits: BTreeMap<EntityId, Tick>,
}

/// The kinds of hold in a snapshot row. The numbered formats had another, 1, for carriers, which is not read.
const TARGET_HOLD: u8 = 0;
/// A row of [`Transports::waits`].
const PULSE_WAIT: u8 = 2;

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
    /// The craft on a transport attack, ascending (version 2, format 35).
    pub attacks: Vec<EntityId>,
}

/// Whether a craft of this class takes a player's transport attack order: never without the COMBAT type bit, and in
/// some games only with `ASSAULT`.
fn attack_capable(db: &ContentDb, d: &UnitDef) -> bool {
    TransportAttack::of(db.profile()).is_some_and(|rules| d.transport.assault || !rules.order_needs_assault) && !d.combat_orders_refused
}

/// Whether the palette offers a craft of this class the transport attack: with `ASSAULT` (read from the executables,
/// static). Interim, Roots: also a class with `weldingAnimSpeed` 0, as STA64 offered it before. Roots itself was read
/// to offer the command by `ASSAULT` alone, which none of its classes sets, but that was not seen in the running game
/// (`docs/todo/fix-transport-attack.md`); the order is taken from such a craft either way.
pub fn attack_offered(db: &ContentDb, d: &UnitDef) -> bool {
    (d.transport.assault || attacks_by_weld(db, d)) && attack_capable(db, d)
}

/// Roots: the class whose plain transport order may become a transport attack.
fn attacks_by_weld(db: &ContentDb, d: &UnitDef) -> bool {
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

/// Surface to surface: whether two units are within transporter range of each other.
fn in_reach(db: &ContentDb, range: Fixed, (a, adef): (&Entity, &UnitDef), (b, bdef): (&Entity, &UnitDef)) -> bool {
    within(object_centre(db, a), object_centre(db, b), range + adef.class_radius() + bdef.class_radius())
}

/// Whether the hull of the enemy `target` is low enough to beam onto it (`healthBeamRatio` of its class: read from the
/// hooks of Fleet Operations 4 and Roots, static; 1.0 is no limit).
fn hull_lets_board(target: &Entity, def: &UnitDef) -> bool {
    let most = def.transport.health_beam_ratio;
    most == Fixed::ONE || target.hull[0] <= target.hull[1] * most
}

/// Total shield strength of a unit.
fn shield_total(e: &Entity) -> Fixed {
    e.shields.now.iter().fold(Fixed::ZERO, |a, &s| a + s)
}

impl Transports {
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty() && self.parties.is_empty() && self.holds.is_empty() && self.attacks.is_empty() && self.waits.is_empty()
    }

    /// Every active transport as `(carrier, target)`, ascending carrier.
    pub fn pairs(&self) -> impl Iterator<Item = (EntityId, EntityId)> + '_ {
        self.rows.iter().map(|(&c, r)| (c, r.target))
    }

    /// The target a carrier is transporting to.
    pub fn target_of(&self, carrier: EntityId) -> Option<EntityId> {
        self.rows.get(&carrier).map(|r| r.target)
    }

    /// The target of a carrier's transport order; none for a transport attack, whose order is the attack.
    pub(crate) fn ordered_target_of(&self, carrier: EntityId) -> Option<EntityId> {
        self.target_of(carrier).filter(|_| !self.attacks.contains(&carrier))
    }

    /// The target a craft on a transport attack is boarding.
    pub(crate) fn boarding_target_of(&self, carrier: EntityId) -> Option<EntityId> {
        self.target_of(carrier).filter(|_| self.attacks.contains(&carrier))
    }

    /// Whether the attack of `id` is a transport attack.
    #[cfg(test)]
    pub(crate) fn is_attack(&self, id: EntityId) -> bool {
        self.attacks.contains(&id)
    }

    /// Parties on their way to a target.
    pub fn incoming(&self, target: EntityId) -> usize {
        self.parties.iter().filter(|p| p.target == target).count()
    }

    /// Whether a unit's shields may not recharge now.
    pub(crate) fn shields_held(&self, id: EntityId) -> bool {
        self.holds.contains_key(&id)
    }

    /// The tick up to which an enemy's boarding pulse holds the shields of `id` (the Armada II family: its
    /// `shieldDelay` countdown).
    pub(crate) fn target_hold(&self, id: EntityId) -> Option<Tick> {
        self.holds.get(&id).copied()
    }

    /// A target's pulse hold stands still for one tick, as the craft's shield countdown does
    /// ([`super::damage::shield_delay_counts`]).
    pub(crate) fn pause_target_hold(&mut self, id: EntityId) {
        if let Some(until) = self.holds.get_mut(&id) {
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

    /// Holds and waits that ended by `tick` are dropped (before the recharge pass).
    pub(crate) fn expire(&mut self, tick: Tick) {
        self.holds.retain(|_, until| *until > tick);
        self.waits.retain(|_, until| *until > tick);
    }

    /// Hold the shields of `id` until `until`, keeping a later end if there is one.
    pub(super) fn hold(&mut self, id: EntityId, until: Tick) {
        let held = self.holds.entry(id).or_insert(until);
        *held = (*held).max(until);
    }

    /// A carrier's transport, ordered or an attack's, ends and nothing of it is kept (a change of owner).
    pub(crate) fn end(&mut self, carrier: EntityId) {
        self.rows.remove(&carrier);
        self.attacks.remove(&carrier);
        self.waits.remove(&carrier);
    }

    /// A carrier beams nothing over any more; the wait for its next party goes on.
    fn pause(&mut self, carrier: EntityId, now: Tick) {
        if let Some(row) = self.rows.remove(&carrier).filter(|row| row.next_pulse > now) {
            self.waits.insert(carrier, row.next_pulse);
        }
    }

    /// A carrier's transport and its transport attack end; the wait for its next party goes on.
    fn stop(&mut self, carrier: EntityId, now: Tick) {
        self.pause(carrier, now);
        self.attacks.remove(&carrier);
    }

    /// A carrier transports to `target` from now on, its first party no sooner than its wait allows.
    fn start(&mut self, carrier: EntityId, target: EntityId, now: Tick) {
        let wait = self.waits.remove(&carrier);
        let next_pulse = self.rows.get(&carrier).map(|row| row.next_pulse).or(wait).unwrap_or(now).max(now);
        self.rows.insert(carrier, TransportRow { target, next_pulse });
    }

    /// An entity left the world.
    pub(crate) fn remove_entity(&mut self, id: EntityId) {
        self.rows.remove(&id);
        self.rows.retain(|_, r| r.target != id);
        self.parties.retain(|p| p.target != id);
        self.holds.remove(&id);
        self.attacks.remove(&id);
        self.waits.remove(&id);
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
        let Transports { rows, parties, next_seq, holds, attacks, waits } = self;
        let mut held: Vec<(EntityId, u8, Tick)> = holds.iter().map(|(id, t)| (*id, TARGET_HOLD, *t))
            .chain(waits.iter().map(|(id, t)| (*id, PULSE_WAIT, *t)))
            .collect();
        held.sort_unstable();
        TransportsRec {
            version: 2,
            rows: rows.iter().map(|(&c, &TransportRow { target, next_pulse })| (c, target, next_pulse)).collect(),
            attacks: attacks.iter().copied().collect(),
            parties: parties
                .iter()
                .map(|Party { arrive, seq, target, size, strength, race, team, source }| {
                    (*arrive, *seq, *target, size.to_bits(), strength.to_bits(), race.clone(), *team, *source)
                })
                .collect(),
            next_seq: *next_seq,
            holds: held,
        }
    }

    /// Rebuild from a snapshot record: ascending ids and order keys, entities that exist, sane sizes.
    pub(crate) fn from_rec(rec: TransportsRec, exists: impl Fn(EntityId) -> bool) -> Option<Transports> {
        if rec.version != 2
            || !rec.rows.windows(2).all(|w| w[0].0 < w[1].0)
            || !rec.attacks.windows(2).all(|w| w[0] < w[1])
            || !rec.attacks.iter().all(|c| exists(*c))
            || !rec.holds.windows(2).all(|w| (w[0].0, w[0].1) < (w[1].0, w[1].1))
            || !rec.parties.windows(2).all(|w| (w[0].0, w[0].1) < (w[1].0, w[1].1))
        {
            return None;
        }
        const LIMIT: i64 = 1_000_000i64 << 32;
        let rows_ok = rec.rows.iter().all(|r| exists(r.0) && exists(r.1) && r.0 != r.1);
        let parties_ok = rec.parties.iter().all(|p| p.1 < rec.next_seq && exists(p.2) && (1..=LIMIT).contains(&p.3) && (0..=LIMIT).contains(&p.4));
        let holds_ok = rec.holds.iter().all(|h| exists(h.0) && h.1 <= PULSE_WAIT);
        if !(rows_ok && parties_ok && holds_ok) || (rec.parties.is_empty() && rec.next_seq != 0) {
            return None;
        }
        Some(Transports {
            rows: rec.rows.into_iter().map(|(c, target, next_pulse)| (c, TransportRow { target, next_pulse })).collect(),
            attacks: rec.attacks.into_iter().collect(),
            waits: rec.holds.iter().filter(|h| h.1 == PULSE_WAIT).map(|&(id, _, until)| (id, until)).collect(),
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
            holds: rec.holds.into_iter().filter(|h| h.1 == TARGET_HOLD).map(|(id, _, until)| (id, until)).collect(),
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
        for (id, until) in &self.holds {
            h.u64(u64::from(id.0));
            h.u64(u64::from(TARGET_HOLD));
            h.u64(*until);
        }
        // Only when there is one, so runs without them keep their digests.
        if !self.attacks.is_empty() {
            h.str("transport-attacks");
            for c in &self.attacks {
                h.u64(u64::from(c.0));
            }
        }
        if !self.waits.is_empty() {
            h.str("transport-waits");
            for (c, until) in &self.waits {
                h.u64(u64::from(c.0));
                h.u64(*until);
            }
        }
    }

    /// A sample with a transport, a party in flight and two shield holds (digest pin).
    #[cfg(test)]
    pub(crate) fn sample_for_test() -> Transports {
        let (carrier, target) = (EntityId(2), EntityId(1));
        let mut t = Transports::default();
        t.rows.insert(carrier, TransportRow { target, next_pulse: 120 });
        t.send(Party { arrive: 135, seq: 0, target, size: Fixed::from_int(5), strength: Fixed::ONE, race: "federation".into(), team: PlayerId(0), source: carrier });
        t.holds.insert(carrier, 205);
        t.holds.insert(target, 210);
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
        let diplomacy = self.diplomacy();
        self.transports.parties.iter().any(|p| {
            p.target == target && self.units.get(p.source).is_some() && diplomacy.is_enemy(p.team, owner)
        })
    }

    /// `Order::Transport`: see the module docs. The order is taken for a unit that
    /// is a transporter with more than `min_crew`, whatever the range or the
    /// target's shields (the pulse tests those); false when no unit could take it. With `attack` it is a transport
    /// attack, on an enemy only: the craft attacks, and [`Self::step_transport_attacks`] boards.
    pub(crate) fn apply_transport(&mut self, player: PlayerId, carriers: &[EntityId], target: EntityId, attack: bool) -> bool {
        let Some(db) = self.content.clone() else { return false };
        // The computer players' own attacks become transport attacks without this order.
        if attack && (self.ai_seats.binary_search(&player).is_ok() || !player.is_player()) {
            return false;
        }
        let races_only = Transporter::of(db.profile()) == Transporter::RacesOnly;
        // Gemini duplicates are barred at either end of a transport.
        if races_only && self.specials.is_gemini(target) {
            return false;
        }
        let Some(t) = self.units.get(target).filter(|t| alive(t)) else { return false };
        let target_ok = matches!(t.kind, EntityKind::Craft | EntityKind::Station) && !t.is_unfinished()
            && t.crew.is_some_and(|c| c[1] >= Fixed::ONE)
            && db.unit(t.def).is_some_and(|d| d.planet_role.is_none());
        if !target_ok || !(races_only || can_be_commandeered(&db, self.unit_race(target).unwrap_or(""))) {
            return false;
        }
        let target_owner = t.owner;
        let diplomacy = self.diplomacy();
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
                            && (!attack || def.is_some_and(|d| attack_capable(&db, d)) && diplomacy.is_enemy(u.owner, target_owner))
                    })
            })
            .collect();
        ids.sort();
        ids.dedup();
        if ids.is_empty() {
            return false;
        }
        let attackers: Vec<EntityId> = ids.iter().copied().filter(|&id| attack || self.transport_becomes_attack(&db, player, id, target)).collect();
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
            if races_only {
                self.transports.rows.insert(id, TransportRow { target, next_pulse: self.clock });
            } else if attackers.contains(&id) {
                self.transports.pause(id, self.clock);
                self.transports.attacks.insert(id);
                self.weapons.set_attack(id, target);
            } else {
                self.transports.attacks.remove(&id);
                self.transports.start(id, target, self.clock);
            }
        }
        if !attackers.is_empty() {
            self.count_ally_attacks(&attackers, target);
            self.clear_invalid_mark_on_order(&attackers, target);
        }
        true
    }

    /// Roots: whether a player's plain transport order of `id` to `target` becomes a transport attack, because it
    /// cannot start: at a crewed enemy, by a craft with `weldingAnimSpeed` 0 that is not docked. That a shielded target
    /// does it is measured; the conditions are read from the executable, static.
    fn transport_becomes_attack(&self, db: &ContentDb, player: PlayerId, id: EntityId, target: EntityId) -> bool {
        let (Some(u), Some(t)) = (self.units.get(id), self.units.get(target)) else { return false };
        player.is_player()
            && self.ai_seats.binary_search(&player).is_err()
            && db.unit(u.def).is_some_and(|d| !d.combat_orders_refused && attacks_by_weld(db, d))
            && TransportAttack::of(db.profile()).is_some()
            && u.kind == EntityKind::Craft
            && !self.repairs.guided(id)
            && t.crew.is_some_and(|c| c[0] >= Fixed::ONE)
            && self.diplomacy().is_enemy(u.owner, t.owner)
            && !self.is_being_taken_apart(target)
            && !self.can_board(db, id, target)
    }

    /// Whether the decommissioning of `id` has begun: nobody beams over to it then (Armada II family; read from the
    /// executable, static).
    fn is_being_taken_apart(&self, id: EntityId) -> bool {
        self.recycles.job_of(id).is_some_and(|job| job.left.is_some())
    }

    /// Whether a transport attack of `carrier` may beam a party over to `target` now (Armada II family).
    fn can_board(&self, db: &ContentDb, carrier: EntityId, target: EntityId) -> bool {
        let Some(c) = self.units.get(carrier).filter(|u| alive(u)) else { return false };
        let Some(t) = self.units.get(target).filter(|u| alive(u) && !u.is_unfinished()) else { return false };
        let (Some(cdef), Some(tdef)) = (db.unit(c.def), db.unit(t.def)) else { return false };
        let (Some(crew), Some([_, target_max])) = (c.crew, t.crew) else { return false };
        can_transport(db, cdef, crew)
            && target_max >= Fixed::ONE
            && tdef.planet_role.is_none()
            && shield_total(t) <= SHIELDS_DOWN
            && hull_lets_board(t, tdef)
            && in_reach(db, TransportRules::of(db).range, (c, cdef), (t, tdef))
            && self.diplomacy().is_enemy(c.owner, t.owner)
            && can_be_commandeered(db, self.unit_race(target).unwrap_or(""))
            && (self.same_team(c.owner, t.owner) || can_commandeer(db, self.unit_race(carrier).unwrap_or("")))
            && !self.is_being_taken_apart(target)
    }

    /// Whether the plain attack of `id` is a transport attack ([`TransportAttack::converts`]).
    fn attack_converts(&self, db: &ContentDb, id: EntityId) -> bool {
        let Some(rules) = TransportAttack::of(db.profile()) else { return false };
        let Some(u) = self.units.get(id).filter(|u| u.kind == EntityKind::Craft) else { return false };
        db.unit(u.def).is_some_and(|d| d.transport.assault && !d.combat_orders_refused)
            && rules.converts(self.a2_computer_seat(u.owner), self.autonomy.levels(id)[1])
    }

    /// Whether the craft `id` on a transport attack is to board its target `target`, which it may: see the module docs.
    fn chooses_to_board(&self, rules: &TransportAttack, id: EntityId, target: EntityId) -> bool {
        let (Some(c), Some(t)) = (self.units.get(id), self.units.get(target)) else { return false };
        let (Some([crew, most]), Some([theirs, _])) = (c.crew, t.crew) else { return false };
        let two = Fixed::from_int(2);
        if self.a2_computer_seat(c.owner) {
            return !rules.compares_crews || theirs * two < most;
        }
        let ordered = !self.attacks_without_a_target(id) && !self.watchdog.is_own_pick(id, target);
        ordered || (!rules.compares_crews || theirs < most) && match self.autonomy.levels(id)[1] {
            0 => false,
            1 => crew * two > most,
            _ => true,
        }
    }

    /// The transport attacks before this tick's fire: each starts, keeps up or leaves off beaming parties to its
    /// target. Returns the craft that do, which fire nothing.
    pub(crate) fn step_transport_attacks(&mut self, db: &ContentDb) -> Vec<EntityId> {
        let Some(rules) = TransportAttack::of(db.profile()) else { return Vec::new() };
        // The engine gives an idle craft that picks an enemy a plain attack order.
        for (id, pick) in self.watchdog.own_picks_rec() {
            if self.weapons.attack_of(id) == Some(pick.enemy) && self.attack_converts(db, id) {
                self.transports.attacks.insert(id);
            }
        }
        let mut boarding = Vec::new();
        for id in self.transports.attacks.iter().copied().collect::<Vec<_>>() {
            let target = self.weapons.attack_of(id);
            if target.is_none() && !self.attacks_without_a_target(id) {
                self.transports.stop(id, self.clock);
                continue;
            }
            match target.filter(|&t| self.can_board(db, id, t) && self.chooses_to_board(&rules, id, t)) {
                Some(target) => {
                    self.transports.start(id, target, self.clock);
                    boarding.push(id);
                }
                None => self.transports.pause(id, self.clock),
            }
        }
        boarding
    }

    /// `Order::StopTransport`: end the transport of each of the player's carriers that has
    /// one. A party already in flight still arrives. False when none was transporting.
    pub(crate) fn apply_stop_transport(&mut self, player: PlayerId, carriers: &[EntityId]) -> bool {
        let mut ended = false;
        for &id in carriers {
            if self.units.get(id).is_some_and(|u| !player.is_player() || u.owner == player) && self.transports.rows.contains_key(&id) {
                self.transport_over(id);
                ended = true;
            }
        }
        ended
    }

    /// The transport of `id` is over. In Armada I it leaves no wait behind (its timer is not compared).
    fn transport_over(&mut self, id: EntityId) {
        if self.content.as_deref().is_some_and(|db| Transporter::of(db.profile()) == Transporter::RacesOnly) {
            self.transports.end(id);
        } else {
            self.transports.pause(id, self.clock);
        }
    }

    /// What other orders do to a transporting carrier: they end its transport, where it is an order itself
    /// ([`Transporter`]). An attack that is a transport attack keeps it for [`Self::step_transport_attacks`].
    pub(crate) fn transports_after_order(&mut self, player: PlayerId, order: &crate::command::Order) {
        use crate::command::Order;
        let Some(db) = self.content.clone() else { return };
        let attacks = matches!(order, Order::Attack { .. } | Order::TacticalAttack { .. } | Order::AttackAny { .. });
        if Transporter::of(db.profile()) == Transporter::RacesOnly || !attacks && self.transports.rows.is_empty() && self.transports.attacks.is_empty() {
            return;
        }
        let units: &[EntityId] = match order {
            Order::Stop { units }
            | Order::StandDown { units }
            | Order::StopKeepingQueue { units }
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
            | Order::Follow { units, .. }
            | Order::Guard { units, .. }
            | Order::Colonize { units, .. } => units,
            Order::Build { builder, .. } | Order::BuildFacing { builder, .. } | Order::Refit { source: builder, .. } => std::slice::from_ref(builder),
            _ => return,
        };
        for &id in units {
            if self.units.get(id).is_some_and(|u| !player.is_player() || u.owner == player) {
                let took = match order {
                    Order::Attack { target, .. } | Order::TacticalAttack { target, .. } => self.weapons.attack_of(id) == Some(*target),
                    Order::AttackAny { .. } => self.attacks_without_a_target(id),
                    _ => false,
                };
                if took && self.attack_converts(&db, id) {
                    self.transports.attacks.insert(id);
                } else {
                    self.transports.stop(id, self.clock);
                }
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
                self.transport_over(id);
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
        let attack = self.transports.attacks.contains(&carrier);
        let Some(c) = self.units.get(carrier).filter(|u| alive(u)) else { return false };
        let Some(t) = self.units.get(target).filter(|u| alive(u)) else { return false };
        let (Some(cdef), Some(tdef)) = (db.unit(c.def), db.unit(t.def)) else { return false };
        let (Some([cnow, cmax]), Some([tnow, tmax])) = (c.crew, t.crew) else { return false };
        let races_only = rules.transporter == Transporter::RacesOnly;
        // Centre to centre or surface to surface.
        let near = if races_only {
            within(c.pos, t.pos, rules.range)
        } else {
            in_reach(db, rules.range, (c, cdef), (t, tdef))
        };
        if tmax < Fixed::ONE || !near || !races_only && self.is_being_taken_apart(target) {
            return false;
        }
        let (owner, tshield, tpos_owner) = (c.owner, shield_total(t), t.owner);
        let enemy = self.diplomacy().is_enemy(owner, tpos_owner);
        if enemy {
            let derelict = self.subsystems.get(target).is_some_and(|r| r.derelict);
            let shielded = if races_only { !pool_down(t, derelict) } else { tshield > SHIELDS_DOWN };
            if shielded || !hull_lets_board(t, tdef) {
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
        let tick = self.clock;
        if enemy {
            self.transports.hold(target, tick + shield_hold(db, tdef, rules));
        } else if target_drops {
            // A non-enemy target's shields drop for the transfer too and return like the carrier's (M on an allied
            // target; an own-team target is assumed equal).
            self.take_shields_down(db, target);
        }
        if drops {
            self.take_shields_down(db, carrier);
        }
        let Some(c) = self.units.get_mut(carrier) else { return false };
        c.crew = Some([cnow - size, cmax]);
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
        // A transport attack asks before each party whether it still may ([`Self::step_transport_attacks`]).
        attack || after - rules.party > level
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
                let mut ctx = Ctx { upgrades: &Default::default(), subsystems: &mut self.subsystems, rng: &mut self.rng, switches: &self.switches, colonies: &mut self.colonies, holds: Some(crate::system_holds::SystemHolds { specials: &self.specials, shields: &self.nebula_shields, now: self.clock }) };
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
        let enemy = self.diplomacy().is_enemy(p.team, owner);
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
        let mut ctx = Ctx { upgrades: &Default::default(), subsystems: &mut self.subsystems, rng: &mut self.rng, switches: &self.switches, colonies: &mut self.colonies, holds: Some(crate::system_holds::SystemHolds { specials: &self.specials, shields: &self.nebula_shields, now: self.clock }) };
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

    fn same_team(&self, a: PlayerId, b: PlayerId) -> bool {
        let team_of = |p: PlayerId| self.players.iter().find(|(q, _)| *q == p).map(|(_, t)| *t);
        a == b || team_of(a).is_some() && team_of(a) == team_of(b)
    }

    /// The boarders take the unit: owner and race on this tick, the perceived
    /// owner with them, the order Stop (by the shared guarded transfer).
    pub(super) fn capture(&mut self, id: EntityId, p: &Party) -> bool {
        // A captured yard's queue is lost with nothing refunded to either side (M), unless the game says
        // otherwise ([`LostJobs`]): then the shared transfer refunds the old owner's paid items. Cargo and
        // special energy are not touched by the transfer (M).
        let queue = (!self.gives_jobs_back(id, LostJobs::of_boarded)).then(|| self.production.take_queue(id));
        // The transport attacks of the capturing team on the unit: over once it is theirs.
        let boarders: Vec<EntityId> = self.weapons.attackers_of(id).into_iter()
            .filter(|b| self.transports.attacks.contains(b) && self.units.get(*b).is_some_and(|u| self.same_team(u.owner, p.team)))
            .collect();
        if !self.transfer_owner(PlayerId::SCRIPT, id, p.team) {
            if let Some(queue) = queue {
                self.production.restore_queue_after_refused_capture(id, queue);
            }
            return false;
        }
        // The transfer keeps what the unit showed; the boarders show themselves, which ends attacks on it
        // from a side that now sees it otherwise.
        self.set_perceived_owner(id, p.team);
        for boarder in boarders {
            self.transports.stop(boarder, self.clock);
            self.stop_order(boarder);
        }
        if !p.race.is_empty() {
            self.attrs.set_race(id, &p.race);
        }
        self.events.push(SimEvent::Boarded { id, by: p.team, race: p.race.clone() });
        true
    }
}
