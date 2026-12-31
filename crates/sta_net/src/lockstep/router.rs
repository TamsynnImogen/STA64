//! The lockstep [`CommandRouter`] (docs/NET.md, sections 1, 3, 6, 7, 8).

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use sta_core::{PlayerId, Tick};
use sta_sim::command::{Command, CommandRouter};

use super::transport::{Destination, Incoming, Transport, TransportError};
use crate::proto::{
    MAX_CHAT_BYTES, MAX_SCHEDULE_PER_TURN, Action, Chat, ChatScope, DesyncNotice, DropChoice, LeaveReason, Message, Occupant, ProtoError, RouterSeed, Scheduled, SeatSeed, SectionReport, SenderKind, SeqSeen, Start, TickDigest,
    TurnCommands, TurnConfig,
};

/// Turns of digests a router keeps for comparison (docs/NET.md, 3.1).
pub const DIGESTS_KEPT: usize = 64;

/// Records one seat may have queued ahead of the turn this peer will run
/// next. An honest peer leads by at most its delay (30) plus ours (30) plus
/// the extended lead of a drop; a seat past this is flooding (NET-03: a
/// hostile peer must not grow the queue without bound).
pub const MAX_QUEUED_TURNS: usize = 128;

/// Unread events kept; later ones are dropped.
pub const MAX_EVENTS: usize = 1024;

fn seat_bit(seat: PlayerId) -> u8 {
    1u8.checked_shl(u32::from(seat.0)).unwrap_or(0)
}

fn chat_text(text: &str) -> String {
    let clean: String = text.chars().filter(|c| !c.is_control()).collect();
    let clean = clean.trim();
    let mut end = clean.len().min(MAX_CHAT_BYTES);
    while !clean.is_char_boundary(end) {
        end -= 1;
    }
    clean[..end].trim_end().to_owned()
}

/// Messages the router does not act on that it holds for the layer above
/// (rejoin and resync traffic, NET-04): room for one catch-up (parts and
/// every seat's records) and a few requests. Later ones are dropped.
pub const MAX_INBOUND: usize =
    crate::proto::MAX_SNAPSHOT_PARTS as usize + crate::proto::MAX_CATCH_UP_RECORDS + 64;

/// Bytes of snapshot parts and catch-up records held for the layer above:
/// one full snapshot and its records, and no more.
pub const MAX_INBOUND_BYTES: usize = crate::proto::MAX_SNAPSHOT_BYTES + 4 * 1024 * 1024;

/// Duplicate records one seat may re-send after a catch-up (each is dropped
/// or compared with the copy the host sent).
const MAX_DUPLICATES: u32 = 2 * MAX_QUEUED_TURNS as u32;

/// Digest mismatches a referee's router keeps, and desync claims it keeps
/// to check (NET-05): a hostile seat cannot grow either.
pub const MAX_REFEREE_FINDINGS: usize = 64;

/// A seat whose digest differs from the referee's (NET-05), the earliest
/// such tick per seat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Divergence {
    pub seat: PlayerId,
    /// The seat's reported digest.
    pub theirs: TickDigest,
    /// The referee's own at the same tick.
    pub reference: u64,
}

/// Why a received message was not applied. The message's sender is faulted:
/// a real transport disconnects it, and the sim stalls on its seat until the
/// host drops it (docs/NET.md, sections 6 and 8).
#[derive(Debug, Clone, PartialEq)]
pub enum RouterError {
    /// Role, bounds or authority (`Message::check_sender`,
    /// `TurnCommands::authorize`, `Message::validate`).
    Proto(ProtoError),
    /// The sender holds no seat that sends turn records.
    UnknownSeat(PlayerId),
    /// A seat's turns must arrive in order without gaps and without repeats.
    OutOfOrder {
        slot: PlayerId,
        expected: u32,
        got: u32,
    },
    /// A player's `seq` must keep increasing across turns.
    SeqNotIncreasing {
        player: PlayerId,
        seq: u32,
        last: u32,
    },
    /// A record after the seat's `last_turn` (it was dropped), or from a
    /// seat already faulted.
    SeatClosed(PlayerId),
    /// The seat is more than [`MAX_QUEUED_TURNS`] records ahead of this peer.
    TooFarAhead(PlayerId),
    /// A record a seat sent differs from the copy the host sent for the same
    /// turn after a catch-up: one of them is not telling the truth.
    Contradiction { slot: PlayerId, turn: u32 },
    /// A catch-up that does not fit this router (seats, order, gaps).
    BadSeed(&'static str),
}

impl std::fmt::Display for RouterError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RouterError::Proto(e) => write!(f, "{e}"),
            RouterError::UnknownSeat(s) => write!(f, "seat {} sends no turn records", s.0),
            RouterError::OutOfOrder {
                slot,
                expected,
                got,
            } => write!(f, "seat {}: turn {got}, expected {expected}", slot.0),
            RouterError::SeqNotIncreasing { player, seq, last } => {
                write!(f, "player {}: seq {seq} after {last}", player.0)
            }
            RouterError::SeatClosed(s) => write!(f, "seat {} is closed", s.0),
            RouterError::TooFarAhead(s) => {
                write!(f, "seat {} is too many turns ahead", s.0)
            }
            RouterError::Contradiction { slot, turn } => write!(
                f,
                "seat {}'s record for turn {turn} differs from the host's copy",
                slot.0
            ),
            RouterError::BadSeed(why) => write!(f, "catch-up does not fit: {why}"),
        }
    }
}

impl std::error::Error for RouterError {}

/// Things a router noticed that the layers above show or act on.
#[derive(Debug, Clone, PartialEq)]
pub enum RouterEvent {
    /// A command submitted here was refused and not sent.
    LocalRejected {
        player: PlayerId,
        seq: u32,
        why: &'static str,
    },
    /// A message from `from` broke a rule; its seat is faulted.
    Protocol { from: PlayerId, error: RouterError },
    /// This peer found a digest that is not its own. The match halts.
    Desync(DesyncNotice),
    /// Another peer reported a desync. The match halts.
    PeerDesync { from: PlayerId, notice: DesyncNotice },
    /// A scheduled change took effect at `turn`.
    Scheduled { turn: u32, change: Scheduled },
    /// A seat was dropped: its records after `last_turn` do not exist.
    /// `then` says what must follow in the sim, which the layer above does: for a takeover
    /// the host sends `CommandKind::ComputerTakesOver` in the same record and then runs the
    /// seat's computer player; elimination has no command (docs/NET.md, open question 9).
    SeatDropped {
        slot: PlayerId,
        last_turn: u32,
        then: DropChoice,
    },
    /// The transport failed.
    Transport(TransportError),
    /// A chat line for this seat from another authenticated match peer.
    Chat(Chat),
    /// A seat that still sends said that it leaves for good (`Message::Leave`), before it
    /// closes its connection: the layer above need not hold the seat for a rejoin when its
    /// departure marker comes. The word alone changes nothing here.
    Left { slot: PlayerId, reason: LeaveReason },
    /// `take_ready` was asked for a turn other than the next one.
    OutOfSequence { asked: u32, expected: u32 },
    /// The host named the room's referee (`None`: there is none).
    Referee(Option<PlayerId>),
    /// The referee's digest at `tick` differs from this peer's, and every
    /// seat agrees with this peer: the referee is the odd one out and is
    /// not believed from here on (NET-05, `referee::judge`).
    RefereeOutvoted { tick: Tick },
    /// Referee: a seat's digest differs from the referee's.
    SeatDiverged(Divergence),
}

#[derive(Debug, Default)]
struct SeatState {
    /// The turn this seat's next record must be for.
    next_turn: u32,
    /// Received, not yet consumed; contiguous.
    queue: VecDeque<TurnCommands>,
    /// After a drop: the last turn this seat has a record for.
    last_turn: Option<u32>,
    /// Broke a rule; nothing more is accepted.
    faulted: bool,
}

impl SeatState {
    fn needed_for(&self, turn: u32) -> bool {
        self.last_turn.is_none_or(|l| turn <= l)
    }
}

/// The lockstep router of one peer.
///
/// Per turn it sends one record (docs/NET.md, 3.2: commands submitted during
/// local turn *T* go out as turn *T + delay*), and `take_ready` releases turn
/// *T* only when every seat that still sends has its record for *T*. The
/// driver ([`Peer`](super::Peer), or the game's tick loop) calls
/// [`LockstepRouter::set_digest`] at each turn's first tick, before
/// `take_ready`, so the digest travels with the next record.
pub struct LockstepRouter {
    me: PlayerId,
    host: PlayerId,
    cfg: TurnConfig,
    start_delay: u32,
    transport: Box<dyn Transport>,
    seats: BTreeMap<PlayerId, SeatState>,
    /// Seats the host speaks for: computer seats, widened by AI takeovers.
    host_speaks: Vec<PlayerId>,
    /// Local: commands waiting for the next record, last `seq` submitted.
    pending: Vec<Command>,
    last_submitted: BTreeMap<PlayerId, u32>,
    /// Host: changes queued for the next record.
    schedule: Vec<Scheduled>,
    /// The next turn this peer will send a record for.
    next_send: u32,
    flushed: Option<u32>,
    /// The next turn `take_ready` will release.
    next_turn: u32,
    delivered: Option<(u32, Vec<Command>)>,
    /// Remote: last `seq` accepted per (sender, player). Per sender, because
    /// different senders' frames may arrive in any order (after an AI
    /// takeover two senders speak for one player).
    seq_seen: BTreeMap<(PlayerId, PlayerId), u32>,
    // Pause: the turn whose record paused us, and Resumes not yet matched.
    paused_at: Option<u32>,
    resumed_for: Option<u32>,
    resumes: u32,
    // Digests.
    ours: BTreeMap<Tick, u64>,
    seen: BTreeMap<Tick, BTreeMap<PlayerId, u64>>,
    unchecked: Vec<(PlayerId, TickDigest)>,
    digest_to_send: Option<TickDigest>,
    desync: Option<DesyncNotice>,
    peer_desync: Option<(PlayerId, DesyncNotice)>,
    // Section digests (NET_DECISIONS N6): ours for the same turns as `ours`,
    // those peers sent after a mismatch (at most DIGESTS_KEPT turns per seat),
    // and the turns we already announced ours for.
    our_sections: BTreeMap<Tick, Vec<u64>>,
    their_sections: BTreeMap<PlayerId, BTreeMap<Tick, Vec<u64>>>,
    sections_sent: BTreeSet<Tick>,
    events: Vec<RouterEvent>,
    // NET-04: messages for the layer above, whether a catch-up is expected,
    // and the seats whose live records may repeat what the host sent.
    inbound: VecDeque<Incoming>,
    inbound_bytes: usize,
    expect_catch_up: bool,
    tolerant: BTreeMap<PlayerId, u32>,
    // NET-05: the referee. `referee` is the slot the host named (or, in a
    // referee's own router, its own); `spectator` marks a referee's router:
    // it sends no record, never halts, and keeps what it finds.
    referee: Option<PlayerId>,
    spectator: bool,
    /// Peer: referee digests that differ from ours, until every seat's
    /// digest for the tick is known and `referee::judge` can say who is odd.
    referee_pending: BTreeMap<Tick, u64>,
    /// The referee was found to be the odd one out: its digests are ignored.
    referee_ignored: bool,
    /// The slot that was found to be the odd one out: re-seating it does not
    /// restore belief.
    ignored_slot: Option<PlayerId>,
    /// Referee: the records of a seat overran the queue (the referee fell
    /// behind the room).
    overrun: bool,
    /// Referee: the first mismatch per seat, and the desync claims peers sent.
    divergences: BTreeMap<PlayerId, Divergence>,
    claims: Vec<(PlayerId, DesyncNotice)>,
    seated: bool,
    /// Digests and desync notices for ticks up to this one are history: a
    /// resync loaded the state at it, and what a diverged seat sent before
    /// may still be in flight.
    stale_before: Tick,
    /// Ticks the referee judged clean after a claim stopped the match for
    /// nothing: later reports about them are dropped (at most 64).
    ignored_ticks: BTreeSet<Tick>,
}

impl LockstepRouter {
    /// The router of seat `me` for the game `start` describes. `me` must be a
    /// person's seat.
    pub fn new(
        start: &Start,
        me: PlayerId,
        transport: Box<dyn Transport>,
    ) -> Result<LockstepRouter, ProtoError> {
        LockstepRouter::build(start, me, transport, false)
    }

    /// The router of a referee (NET-05) on the connection in slot `me`,
    /// which is no seat of `start`: it assembles every seat's turns and
    /// compares every digest like any router, sends no record, never halts,
    /// and sends its own digest for each turn (`Message::Reference`).
    pub fn spectator(
        start: &Start,
        me: PlayerId,
        transport: Box<dyn Transport>,
    ) -> Result<LockstepRouter, ProtoError> {
        LockstepRouter::build(start, me, transport, true)
    }

    fn build(
        start: &Start,
        me: PlayerId,
        transport: Box<dyn Transport>,
        spectator: bool,
    ) -> Result<LockstepRouter, ProtoError> {
        let delay = u32::from(start.turn.delay_turns);
        let mut seats = BTreeMap::new();
        let mut host_speaks = Vec::new();
        for s in &start.seats {
            match &s.occupant {
                Occupant::Peer => {
                    seats.insert(
                        s.slot,
                        SeatState {
                            next_turn: delay,
                            ..SeatState::default()
                        },
                    );
                }
                Occupant::Ai(_) => host_speaks.push(s.slot),
                Occupant::Idle => {}
            }
        }
        if spectator {
            if seats.contains_key(&me) || start.seats.iter().any(|s| s.slot == me) || me.0 as usize >= crate::proto::MAX_SEATS {
                return Err(ProtoError::Invalid("a referee's slot is a seat of the game"));
            }
        } else if !seats.contains_key(&me) {
            return Err(ProtoError::Invalid("local seat is not a person's seat"));
        }
        if !seats.contains_key(&start.host) {
            return Err(ProtoError::Invalid("host is not a seated peer"));
        }
        if start.turn.ticks_per_turn == 0 || delay == 0 {
            return Err(ProtoError::Invalid("turn configuration"));
        }
        Ok(LockstepRouter {
            me,
            host: start.host,
            cfg: start.turn,
            start_delay: delay,
            transport,
            seats,
            host_speaks,
            pending: Vec::new(),
            last_submitted: BTreeMap::new(),
            schedule: Vec::new(),
            next_send: delay,
            flushed: None,
            next_turn: 0,
            delivered: None,
            seq_seen: BTreeMap::new(),
            paused_at: None,
            resumed_for: None,
            resumes: 0,
            ours: BTreeMap::new(),
            seen: BTreeMap::new(),
            unchecked: Vec::new(),
            digest_to_send: None,
            desync: None,
            peer_desync: None,
            our_sections: BTreeMap::new(),
            their_sections: BTreeMap::new(),
            sections_sent: BTreeSet::new(),
            events: Vec::new(),
            inbound: VecDeque::new(),
            inbound_bytes: 0,
            expect_catch_up: false,
            tolerant: BTreeMap::new(),
            referee: spectator.then_some(me),
            spectator,
            referee_pending: BTreeMap::new(),
            referee_ignored: false,
            ignored_slot: None,
            overrun: false,
            divergences: BTreeMap::new(),
            claims: Vec::new(),
            seated: false,
            stale_before: 0,
            ignored_ticks: BTreeSet::new(),
        })
    }

    // ---- inspection -------------------------------------------------------

    /// This peer's seat.
    pub fn me(&self) -> PlayerId {
        self.me
    }

    /// Whether this peer is the host.
    pub fn is_host(&self) -> bool {
        self.me == self.host
    }

    /// Whether this is a referee's router ([`LockstepRouter::spectator`]).
    pub fn is_spectator(&self) -> bool {
        self.spectator
    }

    /// The slot the host named as the room's referee, if any (a referee's own
    /// router: its own slot).
    pub fn referee(&self) -> Option<PlayerId> {
        self.referee
    }

    /// Who decides a desync here: the referee when there is one and it has
    /// not been found to be the odd one out (NET_DECISIONS N5), else the
    /// host (N3).
    pub fn authority(&self) -> PlayerId {
        match self.referee {
            Some(r) if !self.referee_ignored && !self.spectator => r,
            _ => self.host,
        }
    }

    /// Whether the host is the authority (no referee, or an ignored one).
    pub fn host_is_authority(&self) -> bool {
        self.authority() == self.host
    }

    /// Host: names the referee (or `None`: there is none) to everyone and
    /// takes it as the authority itself. `slot` must be no seat of the game.
    pub fn seat_referee(&mut self, slot: Option<PlayerId>) -> Result<(), ProtoError> {
        if !self.is_host() {
            return Err(ProtoError::Authority("only the host names the referee"));
        }
        self.adopt_referee(slot).map_err(|e| match e {
            RouterError::Proto(p) => p,
            _ => ProtoError::Invalid("referee"),
        })?;
        self.send(Destination::All, &Message::RefereeSeated { slot });
        Ok(())
    }

    fn adopt_referee(&mut self, slot: Option<PlayerId>) -> Result<(), RouterError> {
        if let Some(s) = slot
            && (self.seats.contains_key(&s) || s == self.host || s == self.me && !self.spectator)
        {
            return Err(RouterError::Proto(ProtoError::Invalid(
                "the referee is no player's seat",
            )));
        }
        if self.spectator {
            self.seated = slot == Some(self.me);
            return Ok(());
        }
        if slot != self.referee {
            self.referee_ignored = slot.is_some() && slot == self.ignored_slot;
            self.referee_pending.clear();
            self.unchecked.retain(|(p, _)| Some(*p) != self.referee);
        }
        self.referee = slot;
        self.note(RouterEvent::Referee(slot));
        Ok(())
    }

    /// Referee: the seats whose digest differed from ours, the earliest
    /// tick of each.
    pub fn divergences(&self) -> Vec<Divergence> {
        self.divergences.values().copied().collect()
    }

    /// Referee: takes the desync claims peers sent since the last call, to
    /// be checked against the digests the referee holds. At most
    /// [`MAX_REFEREE_FINDINGS`] are kept between calls, the newest.
    pub fn take_claims(&mut self) -> Vec<(PlayerId, DesyncNotice)> {
        std::mem::take(&mut self.claims)
    }

    /// Referee: whether the room ran more than [`MAX_QUEUED_TURNS`] turns
    /// ahead of it.
    pub fn overrun(&self) -> bool {
        self.overrun
    }

    /// Referee: whether the host has seated this referee (`RefereeSeated`).
    /// A referee that is not seated sends and serves nothing.
    pub fn seated(&self) -> bool {
        self.seated
    }

    /// The seats that still send records and whose digest for `tick` is
    /// known here, and those whose is not.
    pub fn digest_coverage(&self, tick: Tick) -> (Vec<(PlayerId, u64)>, Vec<PlayerId>) {
        let known = self.seen.get(&tick);
        let mut have = Vec::new();
        let mut missing = Vec::new();
        for (&p, s) in &self.seats {
            if s.last_turn.is_some() {
                continue;
            }
            match known.and_then(|k| k.get(&p)) {
                Some(&d) => have.push((p, d)),
                None => missing.push(p),
            }
        }
        (have, missing)
    }

    /// This router's own digest at `tick`, if it still holds it.
    pub fn own_digest(&self, tick: Tick) -> Option<u64> {
        self.ours.get(&tick).copied()
    }

    /// The current turn timing; `delay_turns` follows the host's scheduled changes. The wall
    /// pace of turns is the sim's game-speed setting, not the router's.
    pub fn config(&self) -> TurnConfig {
        self.cfg
    }

    /// The next turn that `take_ready` will release.
    pub fn next_turn(&self) -> u32 {
        self.next_turn
    }

    /// The seats the next turn waits on (for the stall dialog): those whose
    /// record for it is missing. Empty when nothing is missing.
    pub fn waiting_on(&self) -> Vec<PlayerId> {
        let turn = self.next_turn;
        if turn < self.start_delay {
            return Vec::new();
        }
        self.seats
            .iter()
            .filter(|(_, s)| s.needed_for(turn) && s.queue.front().map(|r| r.turn) != Some(turn))
            .map(|(&p, _)| p)
            .collect()
    }

    /// The last turn `slot` has a record for here (received, or sent if it
    /// is this seat), consumed or not. What the host reads for
    /// `Action::Drop::last_turn` once the relay has closed the seat.
    pub fn last_record(&self, slot: PlayerId) -> Option<u32> {
        let s = self.seats.get(&slot)?;
        (s.next_turn > self.start_delay).then(|| s.next_turn - 1)
    }

    /// The desync this peer found, the earliest turn if several.
    pub fn desync(&self) -> Option<&DesyncNotice> {
        self.desync.as_ref()
    }

    /// A desync another peer reported to us.
    pub fn peer_desync(&self) -> Option<&(PlayerId, DesyncNotice)> {
        self.peer_desync.as_ref()
    }

    /// Whether the match is stopped by a desync (docs/NET.md, section 7).
    pub fn halted(&self) -> bool {
        self.desync.is_some() || self.peer_desync.is_some()
    }

    /// Stopped by another peer's notice for a tick this peer has not reached:
    /// it still runs the turns up to that tick (every seat's records for them
    /// were sent, since the reporter ran them) and stops there, so that it has
    /// its own digest for the tick and says it. Without that, a host behind
    /// the reporter never has the authority's digest for the differing tick,
    /// the diverged seat cannot ask to be repaired (it does not know it is the
    /// one), and the match stays stopped for good.
    /// The tick this peer runs on to while stopped (see `running_on`), from
    /// the turn it releases next; `None` when it is not running on.
    pub fn runs_on_to(&self) -> Option<Tick> {
        let tpt = Tick::from(self.cfg.ticks_per_turn.max(1));
        let at = self.peer_desync.as_ref()?.1.ours.tick;
        self.running_on(Tick::from(self.next_turn) * tpt).then_some(at)
    }

    fn running_on(&self, tick: Tick) -> bool {
        if self.desync.is_some() || self.spectator {
            return false;
        }
        let Some((_, notice)) = &self.peer_desync else {
            return false;
        };
        let at = notice.ours.tick;
        tick < at && !self.ours.contains_key(&at)
    }

    /// Whether a scheduled pause holds the next turn.
    pub fn paused(&self) -> bool {
        self.paused_at.is_some()
    }

    /// Every digest known for `tick`, ours included, by seat. Kept for
    /// [`DIGESTS_KEPT`] turns.
    pub fn digests_at(&self, tick: Tick) -> Vec<(PlayerId, u64)> {
        self.seen
            .get(&tick)
            .map(|m| m.iter().map(|(&p, &d)| (p, d)).collect())
            .unwrap_or_default()
    }

    /// Every section digest list known for `tick`, ours included, by seat: ours
    /// from [`LockstepRouter::set_sections`], the others' from the
    /// [`Message::Sections`] they sent after a mismatch at `tick`. A list holds
    /// one digest per section, in the sim's section order.
    pub fn sections_at(&self, tick: Tick) -> Vec<(PlayerId, Vec<u64>)> {
        let mut all: BTreeMap<PlayerId, Vec<u64>> = BTreeMap::new();
        for (&seat, m) in &self.their_sections {
            if let Some(d) = m.get(&tick) {
                all.insert(seat, d.clone());
            }
        }
        if let Some(d) = self.our_sections.get(&tick) {
            all.insert(self.me, d.clone());
        }
        all.into_iter().collect()
    }

    /// Takes the events noticed since the last call.
    pub fn take_events(&mut self) -> Vec<RouterEvent> {
        std::mem::take(&mut self.events)
    }

    // ---- driver input -----------------------------------------------------

    /// This peer's section digests at `tick` (`SectionDigests::values`), kept
    /// for the same turns as the digest. Call it with the digest, before
    /// [`LockstepRouter::set_digest`], so a mismatch found there can send them.
    pub fn set_sections(&mut self, tick: Tick, digests: Vec<u64>) {
        self.our_sections.insert(tick, digests);
        while self.our_sections.len() > DIGESTS_KEPT {
            self.our_sections.pop_first();
        }
        let floor = self.our_sections.keys().next().copied().unwrap_or(0);
        self.sections_sent = self.sections_sent.split_off(&floor);
    }

    /// Sends our section digests for `tick` to everyone, once.
    fn announce_sections(&mut self, tick: Tick) {
        if !self.sections_sent.insert(tick) {
            return;
        }
        if let Some(digests) = self.our_sections.get(&tick).cloned() {
            self.send(Destination::All, &Message::Sections(SectionReport { tick, digests }));
        }
    }

    /// This peer's sim digest at `tick`, the first tick of a turn, before its
    /// commands apply. It is compared with every report and rides in the
    /// next record sent.
    pub fn set_digest(&mut self, tick: Tick, digest: u64) {
        if self.ours.insert(tick, digest).is_some() {
            return;
        }
        self.seen.entry(tick).or_default().insert(self.me, digest);
        if self.spectator {
            self.send(Destination::All, &Message::Reference(TickDigest { tick, digest }));
        } else {
            self.digest_to_send = Some(TickDigest { tick, digest });
        }
        while self.ours.len() > DIGESTS_KEPT {
            let Some(&oldest) = self.ours.keys().next() else {
                break;
            };
            self.ours.remove(&oldest);
            self.seen.remove(&oldest);
        }
        let floor = self.ours.keys().next().copied().unwrap_or(0);
        self.sections_sent = self.sections_sent.split_off(&floor);
        let waiting = std::mem::take(&mut self.unchecked);
        for (slot, theirs) in waiting {
            if theirs.tick == tick {
                self.compare(slot, theirs);
            } else if theirs.tick >= floor {
                self.unchecked.push((slot, theirs));
            }
        }
    }

    /// Host: puts `action` in the next record, effective at that turn.
    pub fn schedule(&mut self, action: Action) {
        if self.is_host() {
            if let Action::Drop {
                slot,
                then: DropChoice::AiTakeover(_),
                ..
            } = &action
                && !self.host_speaks.contains(slot)
            {
                self.host_speaks.push(*slot);
            }
            self.schedule.push(Scheduled {
                by: self.me,
                action,
            });
        }
    }

    /// Non-host: asks the host to schedule `action` (pause, speed, delay).
    /// On the host it is the same as [`LockstepRouter::schedule`].
    pub fn request(&mut self, action: Action) {
        if self.is_host() {
            self.schedule(action);
        } else {
            self.send(Destination::Seat(self.host), &Message::Request(action));
        }
    }

    /// Call it once per drop: every call leads one more turn, and a seat
    /// more than `MAX_QUEUED_TURNS` ahead is faulted by its receivers.
    ///
    /// Sends the next record now, a turn beyond the usual lead (a sender's
    /// lead may be any size, docs/NET.md, 3.2). A host stalled on a missing
    /// seat uses it to put an `Action::Drop` where its peers can read it
    /// without the host advancing.
    pub fn extend_lead(&mut self) {
        if self.halted() || self.spectator {
            return;
        }
        let target = self.next_send;
        self.pending.sort_by_key(Command::sort_key);
        let flushed = self.flushed.take();
        // `flush` sends up to `turn + delay`; ask for one more turn.
        let turn = target.saturating_sub(u32::from(self.cfg.delay_turns));
        self.flush(turn);
        self.flushed = flushed;
    }

    /// Host: resumes a paused game, effective on receipt.
    pub fn resume(&mut self) {
        if self.is_host() && self.paused_at.is_some() {
            self.resumes += 1;
            self.send(Destination::All, &Message::Resume { by: self.me });
        }
    }

    /// Records an event, up to [`MAX_EVENTS`] unread ones: a hostile peer
    /// that provokes errors cannot grow the list without bound.
    fn note(&mut self, e: RouterEvent) {
        // Only error noise is capped; state changes (drops, schedules,
        // desyncs) are never lost to a flood of junk.
        let noise = matches!(e, RouterEvent::Protocol { .. }
                | RouterEvent::Transport(_)
                | RouterEvent::Chat(_)
                | RouterEvent::PeerDesync { .. }
                | RouterEvent::LocalRejected { .. }
                | RouterEvent::Left { .. }
        );
        if !noise || self.events.len() < MAX_EVENTS {
            self.events.push(e);
        }
    }

    // ---- sending ----------------------------------------------------------

    fn send(&mut self, to: Destination, msg: &Message) {
        if let Err(e) = self.transport.send(to, msg) {
            self.note(RouterEvent::Transport(e));
        }
    }

    /// Sends `msg` through this router's transport (the layer above sends
    /// its snapshot traffic this way); a failure is also noted as an event.
    pub fn send_message(&mut self, to: Destination, msg: &Message) -> Result<(), TransportError> {
        match self.transport.send(to, msg) {
            Ok(()) => Ok(()),
            Err(e) => {
                self.note(RouterEvent::Transport(e.clone()));
                Err(e)
            }
        }
    }

    /// Send chat directly to the named live peer seats. The returned line is
    /// for the local player's display since the relay does not echo it.
    pub fn send_chat(&mut self, scope: ChatScope, recipients: &[PlayerId], text: &str) -> Option<Chat> {
        let text = chat_text(text);
        if self.spectator || !self.sends(self.me) || text.is_empty() {
            return None;
        }
        let recipients = recipients.iter().copied()
            .filter(|&seat| seat != self.me && self.sends(seat))
            .fold(0, |mask, seat| mask | seat_bit(seat));
        if recipients == 0 {
            return None;
        }
        let line = Chat { from: self.me, scope, recipients, text };
        let msg = Message::Chat(line.clone());
        let mut sent = false;
        for n in 0..crate::proto::MAX_SEATS as u8 {
            let seat = PlayerId(n);
            if recipients & seat_bit(seat) != 0 {
                sent |= self.send_message(Destination::Seat(seat), &msg).is_ok();
            }
        }
        sent.then_some(line)
    }

    /// Records that a message from `from` broke a rule.
    pub fn note_protocol(&mut self, from: PlayerId, error: RouterError) {
        self.note(RouterEvent::Protocol { from, error });
    }

    fn host_speaks_for(&self, p: PlayerId) -> bool {
        p == PlayerId::SCRIPT || self.host_speaks.contains(&p)
    }

    fn reject(&mut self, c: &Command, why: &'static str) {
        self.note(RouterEvent::LocalRejected {
            player: c.player,
            seq: c.seq,
            why,
        });
    }

    /// Sends this turn's record, and empty ones for any turns between the
    /// last sent and the new lead (docs/NET.md, 3.2). Once per turn.
    fn flush(&mut self, turn: u32) {
        if self.flushed.is_some_and(|f| f >= turn) {
            return;
        }
        self.flushed = Some(turn);
        let target = turn.saturating_add(u32::from(self.cfg.delay_turns));
        self.pending.sort_by_key(Command::sort_key);
        while self.next_send <= target {
            let t = self.next_send;
            self.next_send += 1;
            let last = t == target;
            // At most MAX_SCHEDULE_PER_TURN go in one record (the wire bound);
            // the rest wait for the next one.
            let schedule = if last {
                let n = self.schedule.len().min(MAX_SCHEDULE_PER_TURN);
                self.schedule.drain(..n).collect()
            } else {
                Vec::new()
            };
            let digest = self.digest_to_send.take();
            let mut none = Vec::new();
            let pending = if last { &mut self.pending } else { &mut none };
            let (rec, too_big) = TurnCommands::fill(t, self.me, schedule, digest, pending);
            for c in &too_big {
                self.reject(c, "command too large for a frame");
            }
            self.send(Destination::All, &Message::Turn(rec.clone()));
            if self.is_host() {
                self.note_drops(&rec);
            }
            if let Some(s) = self.seats.get_mut(&self.me) {
                s.queue.push_back(rec);
                s.next_turn = t + 1;
            }
        }
    }

    // ---- receiving --------------------------------------------------------

    pub fn pump(&mut self) {
        loop {
            match self.transport.poll() {
                Ok(Some(Incoming { from, msg })) => {
                    if let Err(error) = self.receive(from, msg) {
                        self.note(RouterEvent::Protocol { from, error });
                    }
                }
                Ok(None) => break,
                Err(TransportError::Closed) => {
                    self.note(RouterEvent::Transport(TransportError::Closed));
                    break;
                }
                Err(e) => self.note(RouterEvent::Transport(e)),
            }
        }
        if !self.referee_pending.is_empty() {
            self.settle_referee();
        }
    }

    /// Handles one message as stamped by the transport. Chat goes to the
    /// match UI without entering the command stream. Lobby messages and pings
    /// are ignored here.
    pub fn receive(&mut self, from: PlayerId, msg: Message) -> Result<(), RouterError> {
        msg.validate().map_err(RouterError::Proto)?;
        let kind = if from == self.host
            && !(self.spectator && matches!(msg, Message::ResyncRequest(_) | Message::ResyncAck(_)))
        {
            SenderKind::Host
        } else if Some(from) == self.referee && from != self.me {
            SenderKind::Referee
        } else {
            SenderKind::Peer
        };
        msg.check_sender_kind(kind).map_err(RouterError::Proto)?;
        if !self.seats.contains_key(&from) && kind != SenderKind::Referee {
            return Err(RouterError::UnknownSeat(from));
        }
        match msg {
            Message::RefereeSeated { slot } => self.adopt_referee(slot),
            Message::Reference(d) => {
                if !self.referee_ignored {
                    self.compare(from, d);
                    self.settle_referee();
                }
                Ok(())
            }
            Message::Turn(rec) => self.receive_turn(from, rec),
            Message::Chat(mut line) => {
                if line.from != from {
                    return Err(RouterError::Proto(ProtoError::Authority("chat sender does not match the connection")));
                }
                if !self.spectator && from != self.me && self.sends(from) && line.recipients & seat_bit(self.me) != 0 {
                    line.text = chat_text(&line.text);
                    if !line.text.is_empty() {
                        self.note(RouterEvent::Chat(line));
                    }
                }
                Ok(())
            }
            Message::Desync(notice)
                if notice.ours.tick != notice.theirs.tick
                    || !notice
                        .ours
                        .tick
                        .is_multiple_of(Tick::from(self.cfg.ticks_per_turn.max(1))) =>
            {
                // Digests are taken at a turn's first tick, both of one tick.
                Err(RouterError::Proto(ProtoError::Invalid(
                    "desync notice off a turn boundary",
                )))
            }
            Message::Desync(notice)
                if notice.ours.tick.max(notice.theirs.tick) <= self.stale_before
                    || self.ignored_ticks.contains(&notice.ours.tick)
                    || self.ignored_ticks.contains(&notice.theirs.tick) =>
            {
                Ok(())
            }
            Message::Desync(notice) if self.spectator => {
                // A referee does not stop: it keeps the claim, to be checked
                // against the digests it holds. The digest the claim gives as
                // the claimer's own is its report (a seat that stopped sends no
                // record with it), noted as a divergence but never entered
                // among the turn records' digests.
                self.note_claimed(from, notice.ours);
                if self.claims.len() >= MAX_REFEREE_FINDINGS {
                    self.claims.remove(0);
                }
                self.claims.push((from, notice));
                Ok(())
            }
            Message::Desync(notice) => {
                // The reporter halted before it could send its own digest
                // for that turn; the notice carries both. Compare it as if
                // it had arrived in a record, and keep both for the sidecar.
                self.compare(from, notice.ours);
                if notice.slot != self.me && self.ours.contains_key(&notice.theirs.tick) {
                    self.seen
                        .entry(notice.theirs.tick)
                        .or_default()
                        .entry(notice.slot)
                        .or_insert(notice.theirs.digest);
                }
                // A peer that has not reached the tick runs on to it
                // (`running_on`). The seat the notice names reached it too and
                // says its own digest there (in its record, or in a notice of
                // its own when the notice stops it first), so this peer's
                // digest differs from one it holds and it says its own.
                self.note(RouterEvent::PeerDesync { from, notice });
                self.peer_desync.get_or_insert((from, notice));
                Ok(())
            }
            Message::Sections(report) => {
                let tpt = Tick::from(self.cfg.ticks_per_turn.max(1));
                if !report.tick.is_multiple_of(tpt) {
                    return Err(RouterError::Proto(ProtoError::Invalid(
                        "section report off a turn boundary",
                    )));
                }
                // A hostile peer cannot grow this: a bounded list per turn,
                // DIGESTS_KEPT turns per seat, oldest first out.
                let kept = self.their_sections.entry(from).or_default();
                kept.insert(report.tick, report.digests);
                while kept.len() > DIGESTS_KEPT {
                    kept.pop_first();
                }
                Ok(())
            }
            Message::Resume { .. } => {
                self.resumes += 1;
                Ok(())
            }
            // Rejoin and resync traffic belongs to the layer above (NET-04).
            Message::Rejoin(_) | Message::ResyncRequest(_) | Message::ResyncAck(_) => {
                if self.is_host() || self.spectator {
                    // The seat loaded the state at the ack's tick: what it
                    // reported for that tick and later before this ack (read
                    // in order with its records, so none after it) described
                    // the state it replaced.
                    if let Message::ResyncAck(a) = &msg {
                        self.forget_reports_of(from, a.tick);
                    }
                    let size = postcard::to_allocvec(&msg).map_or(crate::proto::MAX_FRAME_BYTES, |b| b.len() + 16);
                    self.stash(from, msg, size);
                    Ok(())
                } else {
                    Err(RouterError::Proto(ProtoError::Authority(
                        "request sent to a non-host",
                    )))
                }
            }
            Message::Resynced(_) | Message::Arrived(_) | Message::SnapshotRefused(_) => {
                self.stash(from, msg, 0);
                Ok(())
            }
            Message::SnapshotOffer(_)
            | Message::SnapshotPart(_)
            | Message::Replayed(_)
            | Message::CatchUpDone => {
                // Only when this peer asked for a snapshot: an unsolicited
                // transfer is dropped, never buffered.
                if self.expect_catch_up && from == self.authority() {
                    // Counted at what the frame weighs, so a flood of large
                    // records is bounded by bytes and not by count.
                    let size = match &msg {
                        Message::SnapshotPart(p) => p.data.len() + 16,
                        m => postcard::to_allocvec(m).map_or(crate::proto::MAX_FRAME_BYTES, |b| b.len() + 16),
                    };
                    self.stash(from, msg, size);
                }
                Ok(())
            }
            Message::Leave(reason) => {
                if from != self.me && self.sends(from) {
                    self.note(RouterEvent::Left { slot: from, reason });
                }
                Ok(())
            }
            Message::Request(action) => {
                if self.is_host() {
                    // A peer cannot grow the queue without bound.
                    if self.schedule.len() < 4 * MAX_SCHEDULE_PER_TURN {
                        self.schedule.push(Scheduled { by: from, action });
                    }
                    Ok(())
                } else {
                    Err(RouterError::Proto(ProtoError::Authority(
                        "request sent to a non-host",
                    )))
                }
            }
            _ => Ok(()),
        }
    }

    fn receive_turn(&mut self, from: PlayerId, rec: TurnCommands) -> Result<(), RouterError> {
        if let Some(seen) = self.tolerant.get_mut(&from) {
            let next = self.seats.get(&from).map_or(0, |s| s.next_turn);
            if rec.turn < next {
                // A live record the catch-up already carried: it must say
                // what the host's copy says, and is otherwise dropped.
                *seen += 1;
                if *seen > MAX_DUPLICATES {
                    return Err(RouterError::SeatClosed(from));
                }
                let copy = self
                    .seats
                    .get(&from)
                    .and_then(|s| s.queue.iter().find(|r| r.turn == rec.turn));
                return match copy {
                    Some(c) if c != &rec => {
                        if let Some(s) = self.seats.get_mut(&from) {
                            s.faulted = true;
                        }
                        Err(RouterError::Contradiction {
                            slot: from,
                            turn: rec.turn,
                        })
                    }
                    _ => Ok(()),
                };
            }
            self.tolerant.remove(&from);
        }
        let result = self.check_turn(from, &rec);
        match result {
            Ok(()) => {
                // A takeover widens the host's authority from its record on,
                // before the commands that rely on it are checked.
                if let Some(s) = self.seats.get_mut(&from) {
                    s.next_turn = rec.turn + 1;
                    s.queue.push_back(rec.clone());
                }
                if from == self.host {
                    self.note_drops(&rec);
                }
                for c in &rec.commands {
                    self.seq_seen.insert((from, c.player), c.seq);
                }
                if let Some(d) = rec.digest {
                    self.compare(from, d);
                }
                Ok(())
            }
            Err(e) => {
                if let Some(s) = self.seats.get_mut(&from) {
                    s.faulted = true;
                }
                Err(e)
            }
        }
    }

    fn check_turn(&mut self, from: PlayerId, rec: &TurnCommands) -> Result<(), RouterError> {
        let seat = self.seats.get(&from).ok_or(RouterError::UnknownSeat(from))?;
        if seat.faulted || seat.last_turn.is_some_and(|l| rec.turn > l) {
            return Err(RouterError::SeatClosed(from));
        }
        if seat.queue.len() >= MAX_QUEUED_TURNS {
            if self.spectator {
                // A referee that fell this far behind the room cannot verify
                // it any more: it says so (`overrun`) and ends.
                self.overrun = true;
            }
            return Err(RouterError::TooFarAhead(from));
        }
        if rec.turn != seat.next_turn {
            return Err(RouterError::OutOfOrder {
                slot: from,
                expected: seat.next_turn,
                got: rec.turn,
            });
        }
        if from == self.host {
            for s in &rec.schedule {
                if let Action::Drop {
                    slot,
                    then: DropChoice::AiTakeover(_),
                    ..
                } = &s.action
                    && !self.host_speaks.contains(slot)
                {
                    self.host_speaks.push(*slot);
                }
            }
        }
        let speaks = |p| self.host_speaks_for(p);
        rec.authorize(from, from == self.host, speaks)
            .map_err(RouterError::Proto)?;
        for c in &rec.commands {
            if let Some(&last) = self.seq_seen.get(&(from, c.player))
                && c.seq <= last
            {
                return Err(RouterError::SeqNotIncreasing {
                    player: c.player,
                    seq: c.seq,
                    last,
                });
            }
        }
        Ok(())
    }

    // ---- catch-up (NET-04) ------------------------------------------------

    /// Keeps `msg` for [`LockstepRouter::take_inbound`], within the bounds.
    fn stash(&mut self, from: PlayerId, msg: Message, bytes: usize) {
        if self.inbound.len() >= MAX_INBOUND || self.inbound_bytes + bytes > MAX_INBOUND_BYTES {
            return;
        }
        self.inbound_bytes += bytes;
        self.inbound.push_back(Incoming { from, msg });
    }

    /// Takes what arrived that is not the lockstep stream's: `Rejoin`,
    /// `ResyncRequest` and `ResyncAck` (host only), `Resynced`, `Arrived`,
    /// `SnapshotRefused`, and, while [`LockstepRouter::expect_catch_up`] is
    /// set, the snapshot offer, parts and catch-up records.
    pub fn take_inbound(&mut self) -> Vec<Incoming> {
        self.inbound_bytes = 0;
        self.inbound.drain(..).collect()
    }

    /// Whether snapshot traffic from the host is kept (this peer asked for
    /// it) or dropped.
    pub fn expect_catch_up(&mut self, on: bool) {
        self.expect_catch_up = on;
    }

    /// The host's seat.
    pub fn host_seat(&self) -> PlayerId {
        self.host
    }

    /// The next record this router expects from `slot`: how many of its turns
    /// have arrived (or been sent, for this seat).
    pub fn seat_next(&self, slot: PlayerId) -> Option<u32> {
        self.seats.get(&slot).map(|s| s.next_turn)
    }

    /// Seats that send turn records, with whether the next turn still waits
    /// on them (not dropped).
    pub fn seats(&self) -> Vec<PlayerId> {
        self.seats.keys().copied().collect()
    }

    /// Whether `slot` still sends records (it was not dropped).
    pub fn sends(&self, slot: PlayerId) -> bool {
        self.seats.get(&slot).is_some_and(|s| s.last_turn.is_none())
    }

    /// The highest `seq` seen for `player` from any sender (or submitted
    /// here): where a restarted peer's command numbering must continue.
    pub fn last_seq(&self, player: PlayerId) -> Option<u32> {
        self.seq_seen
            .iter()
            .filter(|((_, p), _)| *p == player)
            .map(|(_, &q)| q)
            .chain(self.last_submitted.get(&player).copied())
            .max()
    }

    /// Ends the stop of a desync that was repaired (NET_DECISIONS N2): the
    /// host resynced the diverged seats and said so.
    pub fn clear_desync(&mut self) {
        self.desync = None;
        self.peer_desync = None;
    }

    /// Ends the stop of a claim the referee judged false at `turn`'s first
    /// tick: reports about that one tick are dropped from now on.
    pub fn release_tick(&mut self, turn: u32) {
        self.clear_desync();
        if self.ignored_ticks.len() >= 64 {
            self.ignored_ticks.pop_first();
        }
        let tick = Tick::from(turn) * Tick::from(self.cfg.ticks_per_turn.max(1));
        self.ignored_ticks.insert(tick);
        self.unchecked.retain(|(_, d)| d.tick != tick);
    }

    /// [`LockstepRouter::clear_desync`] for a resync that left every seat at
    /// the state of `turn`'s first tick: what any seat reported for a tick up
    /// to it (a digest, a desync notice) described the state that was
    /// replaced, and is dropped, including what is still in flight.
    pub fn clear_desync_at(&mut self, turn: u32) {
        self.clear_desync();
        // A turn far beyond this router's own is nonsense (a hostile
        // authority must not blind the comparison by naming one).
        if u64::from(turn) > u64::from(self.next_turn) + MAX_QUEUED_TURNS as u64 {
            return;
        }
        let tick = Tick::from(turn) * Tick::from(self.cfg.ticks_per_turn.max(1));
        self.stale_before = self.stale_before.max(tick);
        let floor = self.stale_before;
        self.unchecked.retain(|(_, d)| d.tick > floor);
        self.referee_pending.retain(|t, _| *t > floor);
    }

    /// A seat loaded the state at `tick` (a repair or a rejoin): what it
    /// reported for that tick and later ones before (a seat runs up to the
    /// turn delay ahead of the one that repairs it) described the state that
    /// was replaced, and is dropped. The serving host calls it as it reads the
    /// seat's ack, in order with the seat's records, so it drops exactly the
    /// earlier ones. Other peers call it on `Resynced`, which reaches them by
    /// another path than the seat's records: a report the seat made after its
    /// repair may already be here and is dropped too, so those first turns
    /// are not checked by them (the host checks them).
    pub fn forget_reports_of(&mut self, slot: PlayerId, tick: Tick) {
        if slot == self.me {
            return;
        }
        self.unchecked.retain(|(s, d)| *s != slot || d.tick < tick);
        for (_, by_seat) in self.seen.range_mut(tick..) {
            by_seat.remove(&slot);
        }
    }

    /// This router's state at a turn boundary, for a snapshot taken there
    /// (the sim at the first tick of `next_turn`, before its commands apply),
    /// and the records every seat has queued from that turn on, seat by seat
    /// in turn order. `None` when the state does not fit the wire bounds.
    pub fn seed(&self) -> Option<(RouterSeed, Vec<TurnCommands>)> {
        let mut seats = Vec::new();
        let mut records = Vec::new();
        for (&slot, s) in &self.seats {
            if s.queue.len() > MAX_QUEUED_TURNS || s.queue.iter().any(|r| r.turn < self.next_turn) {
                return None;
            }
            seats.push(SeatSeed {
                slot,
                next_turn: s.next_turn,
                last_turn: s.last_turn,
                queued: u16::try_from(s.queue.len()).ok()?,
            });
            records.extend(s.queue.iter().cloned());
        }
        let mut host_speaks = self.host_speaks.clone();
        host_speaks.sort();
        host_speaks.dedup();
        let seq_seen = self
            .seq_seen
            .iter()
            .map(|(&(sender, player), &seq)| SeqSeen {
                sender,
                player,
                seq,
            })
            .collect();
        Some((
            RouterSeed {
                turn: self.next_turn,
                cfg: self.cfg,
                seats,
                host_speaks,
                seq_seen,
                resumes: self.resumes,
            },
            records,
        ))
    }

    /// Takes over the state a snapshot belongs to: this router continues at
    /// `seed.turn` as the host's does. `records` are the host's queued
    /// records (checked by the caller against the seed); any record this
    /// router received itself that the host's copy does not cover is kept
    /// behind it, and one the host's copy does cover must be the same.
    ///
    /// Digests, the stop of a desync and unchecked reports are cleared: they
    /// described a state that is gone.
    pub fn adopt(
        &mut self,
        seed: &RouterSeed,
        records: Vec<TurnCommands>,
    ) -> Result<(), RouterError> {
        let bad = RouterError::BadSeed;
        if seed.seats.len() != self.seats.len()
            || seed.seats.iter().any(|s| !self.seats.contains_key(&s.slot))
        {
            return Err(bad("seats differ from the game's"));
        }
        let mut by_seat: BTreeMap<PlayerId, VecDeque<TurnCommands>> = BTreeMap::new();
        for r in records {
            by_seat.entry(r.slot).or_default().push_back(r);
        }
        // Check everything before changing anything.
        let mut merged: BTreeMap<PlayerId, (VecDeque<TurnCommands>, u32)> = BTreeMap::new();
        for s in &seed.seats {
            let mut queue = by_seat.remove(&s.slot).unwrap_or_default();
            if queue.len() != usize::from(s.queued) {
                return Err(bad("record count differs from the seed's"));
            }
            if let Some(first) = queue.front() {
                if first.turn < seed.turn || first.turn > seed.turn.max(self.start_delay) {
                    return Err(bad("records do not start at the seed's turn"));
                }
                let mut expect = first.turn;
                for r in &queue {
                    if r.turn != expect || r.slot != s.slot {
                        return Err(bad("records not contiguous"));
                    }
                    expect += 1;
                }
                if expect != s.next_turn {
                    return Err(bad("seat's next turn does not follow its records"));
                }
            } else if s.last_turn.is_none() && s.next_turn < seed.turn {
                return Err(bad("seat's next turn is behind the seed's"));
            }
            let mine = self.seats.get(&s.slot).expect("checked above");
            let mut next = s.next_turn;
            for r in &mine.queue {
                if r.turn < next {
                    match queue.iter().find(|q| q.turn == r.turn) {
                        Some(q) if q != r => {
                            return Err(RouterError::Contradiction {
                                slot: s.slot,
                                turn: r.turn,
                            })
                        }
                        _ => {}
                    }
                } else if r.turn == next && s.last_turn.is_none_or(|l| r.turn <= l) {
                    queue.push_back(r.clone());
                    next += 1;
                } else {
                    return Err(bad("this peer's records leave a gap after the host's"));
                }
            }
            merged.insert(s.slot, (queue, next));
        }
        if !by_seat.is_empty() {
            return Err(bad("record from a seat not in the seed"));
        }
        for s in &seed.seats {
            let (queue, next) = merged.remove(&s.slot).expect("built above");
            let seat = self.seats.get_mut(&s.slot).expect("checked above");
            seat.queue = queue;
            seat.next_turn = next;
            seat.last_turn = s.last_turn;
        }
        self.cfg = seed.cfg;
        self.host_speaks = seed.host_speaks.clone();
        for e in &seed.seq_seen {
            let k = (e.sender, e.player);
            let v = self.seq_seen.entry(k).or_insert(e.seq);
            *v = (*v).max(e.seq);
        }
        self.resumes = seed.resumes;
        self.paused_at = None;
        self.resumed_for = None;
        self.next_turn = seed.turn;
        self.delivered = None;
        // Our own record numbering continues after what the host holds.
        let own = self.seats.get(&self.me).map_or(0, |s| s.next_turn);
        self.next_send = self.next_send.max(own);
        // The state those described is gone.
        self.ours.clear();
        self.seen.clear();
        self.unchecked.clear();
        self.referee_pending.clear();
        self.our_sections.clear();
        self.their_sections.clear();
        self.sections_sent.clear();
        self.digest_to_send = None;
        self.desync = None;
        self.peer_desync = None;
        self.tolerant = self
            .seats
            .keys()
            .filter(|&&p| p != self.me)
            .map(|&p| (p, 0))
            .collect();
        // This seat's own queued records were written by the state that was
        // replaced: their digests are not compared.
        let me = self.me;
        let digests: Vec<(PlayerId, TickDigest)> = self
            .seats
            .iter()
            .filter(|(p, _)| **p != me)
            .flat_map(|(&p, s)| s.queue.iter().filter_map(move |r| r.digest.map(|d| (p, d))))
            .collect();
        for (p, d) in digests {
            self.compare(p, d);
        }
        Ok(())
    }

    // ---- digests ----------------------------------------------------------

    fn compare(&mut self, slot: PlayerId, theirs: TickDigest) {
        if theirs.tick <= self.stale_before || self.ignored_ticks.contains(&theirs.tick) {
            return;
        }
        // Only ticks this peer has digests for are kept, so a hostile peer
        // cannot grow the map by naming ticks.
        if self.ours.contains_key(&theirs.tick) {
            self.seen
                .entry(theirs.tick)
                .or_default()
                .insert(slot, theirs.digest);
        }
        match self.ours.get(&theirs.tick) {
            Some(&d) if d != theirs.digest && self.spectator => {
                // A referee is the reference: it records which seat differs
                // and goes on. Its section digests go out once, so the seat
                // (and every peer's sidecar) can name the sections.
                self.announce_sections(theirs.tick);
                let found = Divergence {
                    seat: slot,
                    theirs,
                    reference: d,
                };
                let known = self.divergences.get(&slot).is_some_and(|f| f.theirs.tick <= theirs.tick);
                if !known && (self.divergences.contains_key(&slot) || self.divergences.len() < MAX_REFEREE_FINDINGS) {
                    self.divergences.insert(slot, found);
                    self.note(RouterEvent::SeatDiverged(found));
                }
            }
            Some(&d) if d != theirs.digest && Some(slot) == self.referee => {
                // The referee's digest is not ours: who is odd is judged once
                // every seat's digest for the tick is known.
                if self.referee_pending.len() >= DIGESTS_KEPT {
                    self.referee_pending.pop_first();
                }
                self.referee_pending.insert(theirs.tick, theirs.digest);
            }
            Some(&d) if d != theirs.digest => {
                let notice = DesyncNotice {
                    slot,
                    ours: TickDigest {
                        tick: theirs.tick,
                        digest: d,
                    },
                    theirs,
                };
                let first = self.desync.is_none();
                self.announce_sections(theirs.tick);
                if self.desync.is_none_or(|n| theirs.tick < n.theirs.tick) {
                    self.desync = Some(notice);
                }
                if first {
                    self.note(RouterEvent::Desync(notice));
                    self.send(Destination::All, &Message::Desync(notice));
                }
            }
            Some(_) => {}
            None => {
                let newest = self.ours.keys().next_back().copied();
                if newest.is_none_or(|n| theirs.tick > n) {
                    // Bounded: at most a window of ticks for every seat.
                    // and per seat, so one flooder evicts only its own.
                    let mine = self.unchecked.iter().filter(|(s, _)| *s == slot).count();
                    if mine >= DIGESTS_KEPT
                        && let Some(i) = self.unchecked.iter().position(|(s, _)| *s == slot)
                    {
                        self.unchecked.remove(i);
                    }
                    self.unchecked.push((slot, theirs));
                }
            }
        }
    }

    /// Referee: a seat's own digest as given in a `Desync` claim.
    pub fn note_claimed(&mut self, slot: PlayerId, ours: TickDigest) {
        let Some(&d) = self.ours.get(&ours.tick) else { return };
        if d == ours.digest {
            return;
        }
        self.announce_sections(ours.tick);
        let found = Divergence { seat: slot, theirs: ours, reference: d };
        let known = self.divergences.get(&slot).is_some_and(|f| f.theirs.tick <= ours.tick);
        if !known && (self.divergences.contains_key(&slot) || self.divergences.len() < MAX_REFEREE_FINDINGS) {
            self.divergences.insert(slot, found);
            self.note(RouterEvent::SeatDiverged(found));
        }
    }

    /// Decides the referee digests that differed from ours (peers, NET-05):
    /// once every seat's digest for the tick is known, `referee::judge` says
    /// whether this peer differs from the referee (then it is a mismatch like
    /// any other: the match stops, the peer asks the referee for the state)
    /// or every seat agrees against it (then the referee is the odd one out
    /// and is no longer believed).
    fn settle_referee(&mut self) {
        let Some(referee) = self.referee else { return };
        let floor = self.ours.keys().next().copied().unwrap_or(0);
        let ticks: Vec<Tick> = self.referee_pending.keys().copied().collect();
        for tick in ticks {
            let (have, missing) = self.digest_coverage(tick);
            // A tick that left the window is judged with what is known: a seat
            // that never reported its digest does not agree with anyone.
            if !missing.is_empty() && tick >= floor {
                continue;
            }
            let Some(reference) = self.referee_pending.remove(&tick) else { continue };
            if !self.ours.contains_key(&tick) {
                continue;
            }
            let seats: Vec<u64> = have.iter().map(|(_, d)| *d).collect();
            let verdict = if missing.is_empty() {
                crate::referee::judge(&seats, reference)
            } else {
                crate::referee::Verdict::ReferenceStands
            };
            match verdict {
                crate::referee::Verdict::RefereeOutvoted => {
                    self.referee_ignored = true;
                    self.ignored_slot = Some(referee);
                    self.referee_pending.clear();
                    self.unchecked.retain(|(p, _)| *p != referee);
                    self.note(RouterEvent::RefereeOutvoted { tick });
                    return;
                }
                crate::referee::Verdict::ReferenceStands => {
                    let theirs = TickDigest { tick, digest: reference };
                    let Some(&mine) = self.ours.get(&tick) else { continue };
                    let notice = DesyncNotice {
                        slot: referee,
                        ours: TickDigest { tick, digest: mine },
                        theirs,
                    };
                    let first = self.desync.is_none();
                    self.announce_sections(tick);
                    if self.desync.is_none_or(|n| tick < n.theirs.tick) {
                        self.desync = Some(notice);
                    }
                    if first {
                        self.note(RouterEvent::Desync(notice));
                        self.send(Destination::All, &Message::Desync(notice));
                    }
                }
            }
        }
    }

    // ---- releasing turns --------------------------------------------------

    /// Notes the drops in a host record as soon as it is here, not when its
    /// turn comes: a peer stalled on the dropped seat can only read the
    /// record that releases it from the queue ahead (docs/NET.md, section 8).
    /// Safe because `last_turn` is final: every record anyone ran precedes
    /// the departure marker the host waited for.
    fn note_drops(&mut self, rec: &TurnCommands) {
        for s in &rec.schedule {
            if let Action::Drop {
                slot,
                last_turn,
                then,
            } = &s.action
            {
                if *slot == self.host {
                    continue;
                }
                if let DropChoice::AiTakeover(_) = then
                    && !self.host_speaks.contains(slot)
                {
                    self.host_speaks.push(*slot);
                }
                if let Some(seat) = self.seats.get_mut(slot)
                    && seat.last_turn.is_none()
                {
                    seat.last_turn = Some(*last_turn);
                    seat.queue.retain(|r| r.turn <= *last_turn);
                }
            }
        }
    }
}

impl CommandRouter for LockstepRouter {
    fn submit(&mut self, cmd: Command) {
        if self.spectator {
            return self.reject(&cmd, "a referee sends no commands");
        }
        let is_host = self.is_host();
        let probe = TurnCommands {
            turn: 0,
            slot: self.me,
            commands: vec![cmd.clone()],
            schedule: Vec::new(),
            digest: None,
        };
        if let Err(e) = probe.authorize(self.me, is_host, |p| self.host_speaks_for(p)) {
            let why = match e {
                ProtoError::Authority(w) => w,
                _ => "not allowed",
            };
            return self.reject(&cmd, why);
        }
        if Message::Turn(probe).validate().is_err() {
            return self.reject(&cmd, "invalid command");
        }
        // Also past anything seen from the seat's own peer (an AI takeover
        // continues the seat's seq, docs/NET.md section 6).
        let seen = self
            .seq_seen
            .iter()
            .filter(|((_, p), _)| *p == cmd.player)
            .map(|(_, &q)| q)
            .max();
        if self
            .last_submitted
            .get(&cmd.player)
            .copied()
            .into_iter()
            .chain(seen)
            .any(|last| cmd.seq <= last)
        {
            return self.reject(&cmd, "seq does not increase");
        }
        self.last_submitted.insert(cmd.player, cmd.seq);
        self.pending.push(cmd);
    }

    fn take_ready(&mut self, tick: Tick) -> Option<Vec<Command>> {
        self.pump();
        let running_on = self.halted() && self.running_on(tick);
        if self.halted() && !running_on {
            return None;
        }
        let tpt = Tick::from(self.cfg.ticks_per_turn);
        if !tick.is_multiple_of(tpt) {
            return Some(Vec::new());
        }
        let turn = u32::try_from(tick / tpt).unwrap_or(u32::MAX);
        if let Some((t, cmds)) = &self.delivered
            && *t == turn
        {
            return Some(cmds.clone());
        }
        if turn != self.next_turn {
            self.note(RouterEvent::OutOfSequence {
                asked: turn,
                expected: self.next_turn,
            });
            return None;
        }
        // A stopped peer that runs on sends no new record: the turns it runs
        // are ones the reporter already ran, so every record for them is out.
        if !self.spectator && !running_on {
            self.flush(turn);
        }

        let mut released: Vec<TurnCommands> = Vec::new();
        if turn >= self.start_delay {
            // The host's record first: it says who still sends (drops) and
            // whether the turn is held (pause).
            let host_rec = self
                .seats
                .get(&self.host)
                .and_then(|s| s.queue.front())
                .filter(|r| r.turn == turn)
                .cloned();
            let host_rec = host_rec?;
            if !self.waiting_on().is_empty() {
                return None;
            }
            if host_rec
                .schedule
                .iter()
                .any(|s| matches!(s.action, Action::Pause))
                && self.resumed_for != Some(turn)
            {
                if self.resumes > 0 {
                    self.resumes -= 1;
                    self.resumed_for = Some(turn);
                    self.paused_at = None;
                } else {
                    self.paused_at = Some(turn);
                    return None;
                }
            }
            for seat in self.seats.values_mut() {
                if seat.needed_for(turn)
                    && let Some(r) = seat.queue.pop_front()
                {
                    released.push(r);
                }
            }
            for s in &host_rec.schedule {
                self.apply(turn, s);
            }
        }
        let mut cmds: Vec<Command> = released.into_iter().flat_map(|r| r.commands).collect();
        cmds.sort_by_key(Command::sort_key);
        self.next_turn = turn + 1;
        self.delivered = Some((turn, cmds.clone()));
        Some(cmds)
    }
}

impl LockstepRouter {
    fn apply(&mut self, turn: u32, s: &Scheduled) {
        match &s.action {
            Action::Pause => {}
            Action::SetDelay(d) => self.cfg.delay_turns = *d,
            // Retired: refused on the wire; the game speed is the sim's setting.
            Action::SetSpeed(_) => {}
            Action::Drop {
                slot,
                last_turn,
                then,
            } => self.note(RouterEvent::SeatDropped {
                slot: *slot,
                last_turn: *last_turn,
                then: then.clone(),
            }),
        }
        self.note(RouterEvent::Scheduled {
            turn,
            change: s.clone(),
        });
    }
}
