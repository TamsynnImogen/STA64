//! A match started from the multiplayer lobby, played in lockstep (INT-M5).
//!
//! ```text
//!   Lobby --Launch--> NetGameReady + NetLaunch --on_ready--> StartGame --> Loading
//!        Loading: the map view's `rebuild` builds the map and calls [`build_side`]
//!        (the sim, the same on every peer) and [`link`] (the lockstep peer under a SimLink)
//!   InGame: SimLink -> PeerRouter::take_ready -> Peer::step -> the sim, only ever
//! ```
//!
//! - **One sim per peer, stepped only through its [`Peer`].** The map view's `SimLink` is
//!   built over two adapters that share the peer: [`PeerRouter`] is its
//!   `CommandRouter` (`submit` goes to the lockstep router, `take_ready` runs one
//!   `Peer::step`) and [`PeerSource`] is its `WorldSource` (it hands back what that step
//!   produced). Input, the HUD and the renderers read the `SimLink` as in single player;
//!   the host's AI controllers think after every tick and submit through the same router
//!   as a player (`Control::Ai` seats run here, `Control::RemoteAi` seats do not).
//! - **Same map.** [`check_map`] compares the host's `Start.map.digest` with the map this
//!   peer is about to play on and refuses a start naming the map.
//! - **Duties** ([`net_duties`], every frame): router events (a protocol violation is a
//!   kick, [`protocol_reaction`]), departures (the host waits [`NetOptions::drop_grace`]
//!   for a rejoin, never drops a seat whose rejoin is in progress, then schedules the
//!   drop), resync events (a seat that keeps abusing the host's patience is kicked), the
//!   desync report (written once when the match halts), stalls and endings. What the
//!   player sees is in [`super::net_overlay`].
//! - **A seat that is waited for** (#2590): once the match has waited [`NetOptions::drop_after`]
//!   for a seat, the host may stop waiting ([`NetGame::drop_waited_for`], the button of the
//!   waiting box). A seat that is still connected (a frozen game) is first closed by the relay,
//!   so its departure marker fixes its last record as for any drop (NET.md section 8, "Drop,
//!   without a race"); a seat whose connection is already gone loses the rest of its rejoin
//!   grace. There is no vote (decided 2026-12-24): only the host decides, the others see the
//!   box without the button. A frozen host cannot be dropped: the host leaving ends the match,
//!   so the others can only leave.
//! - **A desync nobody repairs** ends the match with the reason: on a host that is the
//!   authority, once no repair has been under way for `ResyncLimits::repair_wait`
//!   ([`NetShared::end_unrepaired`]), which ends it for the others too, who are told why (a
//!   host that goes while the match is stopped). A peer that waits for the authority's word
//!   is only told at `ResyncEvent::RepairOverdue` that the repair takes long: a repair the
//!   host is still sending may take longer than that. It ends the match itself once the host
//!   has shown no sign for as long as one repair may take ([`NetShared::end_overdue`]), which
//!   is what is left when the host's game does not answer.
//! - **A player who leaves through the menu** says so first (`Message::Leave`, then the
//!   connection closes): the host drops that seat when its departure marker is read, with no
//!   wait for a rejoin, and every peer reads that the player left. A game that is closed or
//!   crashes says nothing and is held for the grace like a lost connection.
//! - **The computer plays on for a dropped seat** (decided 2026-12-24; docs/NET.md section 8).
//!   The host's record that drops the seat (`Action::Drop` with `DropChoice::AiTakeover`)
//!   carries `CommandKind::ComputerTakesOver` in the seat's name, so every peer's sim makes
//!   the seat a computer's at the same tick, and a snapshot (a resync) and the replay hold it.
//!   When that turn has run, the host seats the ordinary skirmish computer for the seat
//!   ([`seat_takeovers`]); its commands go through the router like those of any computer
//!   seat, which the drop lets the host send. A seat that had already lost is only closed
//!   (`DropChoice::Eliminate`): nothing is left to play. The host's own seat is never
//!   dropped: the host leaving ends the match.
//!
//! Evidence grades: lockstep, drop and resync behaviour are NET-02/NET-04's (tested there);
//! this module's claims are measured by `net_match_tests` over a relay on 127.0.0.1.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use bevy::prelude::*;
use sta_content::{MapDef, Races};
use sta_core::{PlayerId, Tick};
use sta_net::lockstep::{Fault, Peer, RouterEvent, StepOutcome};
use sta_net::proto::{self, Action, Chat, ChatScope, DropChoice, Start};
use sta_net::resync::{ResyncEvent, ResyncLimits};
use sta_net::transport::{CloseReason, NetControl};
use sta_sim::command::{Command, CommandKind, CommandRouter};
use sta_sim::replay::StartRec;
use sta_sim::setup::{Controller, GameSetup};
use sta_sim::{Sim, TickOutput, WorldSource, WorldView};

use crate::shared::run::LeaveMatch;
use super::{Seats, local_race};
use crate::app::{AppState, GameSet};
use crate::frontend::lobby::{Multiplayer, NetGameReady, NetLaunch, NetMatch};
use crate::frontend::screens::{Screen, StartGame};
use crate::shared::run::{NetGameRunning, NetSetup};
use crate::shared::text_entry::ChatTarget;
use crate::sim_link::SimLink;
use crate::ui::notices::ChatMsg;
use crate::shared::notices::{LineOf, Notice, Severity};

// ---------------------------------------------------------------------------
// Settings
// ---------------------------------------------------------------------------

/// Timings and places of a networked match. The defaults are the product's; tests shorten
/// them.
#[derive(Resource, Debug, Clone)]
pub struct NetOptions {
    /// Host: replaces the default `ResyncLimits` (tests).
    pub limits: Option<ResyncLimits>,
    /// Where desync reports and the replay of a match that ended go
    /// (default: `<config dir>/net-reports`, else the temp dir).
    pub report_dir: Option<PathBuf>,
    /// A stall shows its "waiting for" lines after this long (NET.md section 8: 3 s).
    pub stall_after: Duration,
    /// Host: how long a seat whose connection ended is kept for a rejoin before it is
    /// dropped. **A named default**: the design leaves the wait open.
    pub drop_grace: Duration,
    /// Host: the waiting box offers to drop a seat once the match has waited for it this long.
    /// **A named default** of STA64's own: in the originals the wait is the transport's and
    /// depends on the session's connection setting (not measured).
    pub drop_after: Duration,
}

impl Default for NetOptions {
    fn default() -> NetOptions {
        NetOptions { limits: None, report_dir: None, stall_after: Duration::from_secs(3), drop_grace: Duration::from_secs(30), drop_after: Duration::from_secs(10) }
    }
}

impl NetOptions {
    fn dir(&self) -> PathBuf {
        self.report_dir.clone().or_else(|| crate::shared::user_dirs::config_dir().map(|d| d.join("net-reports"))).unwrap_or_else(std::env::temp_dir)
    }
}

// ---------------------------------------------------------------------------
// The state of a running match
// ---------------------------------------------------------------------------

/// Why a networked match ended for this player.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ending {
    /// The host's connection ended: computer players and missions go with it (NET.md section 8).
    HostLeft,
    /// The relay closed this connection without a word: the host removed this player, or
    /// the relay stopped.
    Removed,
    /// The connection failed.
    ConnectionLost(String),
    /// The host sent something that breaks the protocol.
    HostProtocol(String),
    /// This player left on purpose.
    Left,
    /// The match went out of step and was not repaired in the time the host has for it
    /// (`ResyncLimits::repair_wait`): nothing more would happen, so it is over. With the
    /// desync report, if one was written.
    NotRepaired(Option<PathBuf>),
}

impl Ending {
    /// In plain words.
    pub fn text(&self) -> String {
        match self {
            Ending::HostLeft => "The host left, so the game is over. The computer players and the mission ran on the host.".into(),
            Ending::Removed => "You were removed from the game by the host, or the relay stopped.".into(),
            Ending::ConnectionLost(why) => format!("The connection to the relay was lost: {why}."),
            Ending::HostProtocol(why) => format!("The host sent something the game cannot accept ({why}); the game is over."),
            Ending::Left => "You left the game.".into(),
            Ending::NotRepaired(Some(report)) => format!("The game went out of step and was not repaired in time, so the game is over. The report is {}.", report.display()),
            Ending::NotRepaired(None) => "The game went out of step and was not repaired in time, so the game is over.".into(),
        }
    }
}

/// What came of a desync, as far as this peer knows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DesyncStage {
    /// Stopped; this peer is asking the host for its state, or the host is repairing the others.
    Repairing,
    /// The host's state was loaded here (or the others were repaired): playing on.
    Repaired,
    /// Nothing more will happen: the match stays stopped.
    Stopped(String),
}

/// A desync this peer found or was told of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesyncInfo {
    pub tick: Tick,
    /// The report (`<stem>.star` and `<stem>.star.desync.txt`) if it could be written.
    pub report: Option<PathBuf>,
    pub error: Option<String>,
    pub stage: DesyncStage,
}

/// How many desync reports one match writes at most (STA64's own): a match that goes out of step
/// again and again is still told so, and does not fill the folder.
pub(super) const DESYNC_REPORTS: u32 = 8;

/// Whether a stop on a digest mismatch at `tick` is a desync this peer has not noted yet: the
/// match's first, or one at a later tick than a noted one that was repaired. One that is still
/// being repaired, or that stopped the match for good, is the same one.
pub(super) fn is_new_desync(noted: Option<&DesyncInfo>, tick: Tick) -> bool {
    noted.is_none_or(|d| d.stage == DesyncStage::Repaired && tick > d.tick)
}

/// A dropped seat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dropped {
    pub last_turn: u32,
    /// The computer plays on for it (`false`: the seat had lost already and was only closed).
    pub computer: bool,
}

/// A seat the match has been waiting for, as the waiting box shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WaitedFor {
    pub seat: PlayerId,
    /// The host's game may stop waiting for it now ([`NetGame::drop_waited_for`]). Never set on
    /// another peer, and never for the host's own seat.
    pub may_drop: bool,
}

/// The waiting box: how long the next turn has been waited for, and for whom.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Waiting {
    pub waited: Duration,
    pub seats: Vec<WaitedFor>,
}

/// The chat's destinations as the lockstep peer knows them.
trait ChatRecipients {
    fn scope(self) -> ChatScope;
    fn includes(self, view: &WorldView, sender: PlayerId, seat: PlayerId) -> bool;
}

impl ChatRecipients for ChatTarget {
    fn scope(self) -> ChatScope {
        match self {
            Self::All => ChatScope::All,
            Self::Allies => ChatScope::Allies,
            Self::Enemies => ChatScope::Enemies,
            Self::Private(_) => ChatScope::Private,
        }
    }

    fn includes(self, view: &WorldView, sender: PlayerId, seat: PlayerId) -> bool {
        use sta_sim::view::Relation;
        let stance = |from, toward| view.player(from)?.relations.iter()
            .find_map(|&(player, relation)| (player == toward).then_some(relation));
        match self {
            Self::All => true,
            Self::Private(target) => seat == target,
            // Armada I's presets compare both players' stances.
            Self::Allies => stance(sender, seat) == Some(Relation::Ally) && stance(seat, sender) == Some(Relation::Ally),
            Self::Enemies => stance(sender, seat) == Some(Relation::Enemy) || stance(seat, sender) == Some(Relation::Enemy),
        }
    }
}

#[cfg(test)]
#[test]
fn armada_one_chat_presets_use_both_diplomatic_stances() {
    use sta_core::{Fixed, TeamId};
    use sta_sim::view::{PlayerView, Relation};
    let sender = PlayerId(0);
    let other = PlayerId(1);
    let player = |id: PlayerId, peer: PlayerId, relation: Relation| PlayerView {
        id, team: TeamId(id.0), resources: vec![], officers: [Fixed::ZERO; 2], eliminated: false,
        relations: vec![(peer, relation)], crew: None,
    };
    let mut view = WorldView {
        players: vec![player(sender, other, Relation::Ally), player(other, sender, Relation::Enemy)],
        ..WorldView::default()
    };
    assert!(ChatTarget::Enemies.includes(&view, sender, other));
    assert!(!ChatTarget::Allies.includes(&view, sender, other));
    view.players[1].relations[0].1 = Relation::Neutral;
    assert!(!ChatTarget::Enemies.includes(&view, sender, other));
    assert!(!ChatTarget::Allies.includes(&view, sender, other));
    view.players[1].relations[0].1 = Relation::Ally;
    assert!(ChatTarget::Allies.includes(&view, sender, other));
    assert!(ChatTarget::Private(other).includes(&view, sender, other));
}

/// How long a stopped peer that runs on to the differing tick may take before it writes its
/// desync report anyway (its records are ones every seat already sent: normally a few frames).
const RUN_ON_WAIT: Duration = Duration::from_secs(10);

/// What the layers over the peer record about the match, for the overlay and the tests.
pub struct NetShared {
    peer: Peer,
    out: Option<TickOutput>,
    pub me: PlayerId,
    pub host: PlayerId,
    control: NetControl,
    opts: NetOptions,
    names: BTreeMap<PlayerId, String>,
    /// Host: where the peer's departure source also writes what it took.
    departures: Arc<Mutex<Vec<PlayerId>>>,
    /// Seats whose connection ended and that are not dropped yet, with the time the
    /// marker was read.
    pub departed: BTreeMap<PlayerId, Instant>,
    /// Seats to take out at once: kicked for a protocol violation, no longer waited for by the
    /// host, or left by their player.
    drop_now: BTreeSet<PlayerId>,
    /// Host: the match as it was set up, which a computer that takes a seat over is built from.
    setup: Option<GameSetup>,
    /// Host: per seat handed to the computer, the number its commands start from: one past the
    /// `CommandKind::ComputerTakesOver` sent in its name, which is past all its player sent.
    takeover_seq: BTreeMap<PlayerId, u32>,
    /// Host: computer players to seat on the link, made when their seat's drop took effect.
    takeovers: Vec<Box<dyn Controller>>,
    pub dropped: BTreeMap<PlayerId, Dropped>,
    pub stall: Option<(Instant, Vec<PlayerId>)>,
    pub desync: Option<DesyncInfo>,
    /// The desync reports this match has written ([`DESYNC_REPORTS`]).
    desync_reports: u32,
    /// When this peer was first seen stopped while it ran on to the differing tick.
    running_on_since: Option<Instant>,
    /// Host: since when a desync has held the match with no repair under way.
    unrepaired_since: Option<Instant>,
    /// A peer that waits for the host to repair the others: since when the host has shown no
    /// sign of it, counted from the cue that the repair is overdue.
    overdue_since: Option<Instant>,
    /// Seats whose player said that they leave (`Message::Leave`). Host: such a seat is dropped
    /// when its connection ends, with no wait for a rejoin.
    left: BTreeSet<PlayerId>,
    pub ending: Option<Ending>,
    /// Every line said to the player, oldest first (the overlay shows the newest).
    pub said: VecDeque<String>,
    /// Lines not yet turned into notices.
    fresh: Vec<Notice>,
    chat: Vec<ChatMsg>,
    /// Seats rejoining or back.
    pub rejoining: BTreeSet<PlayerId>,
    /// Steps that found the next turn incomplete, in all.
    pub stalls: u64,
    /// The first protocol violation per seat (the text the host kicked it for).
    pub violations: BTreeMap<PlayerId, String>,
    /// The replay was written to this path when the match ended without a desync.
    pub replay_path: Option<PathBuf>,
    /// Each seat's race key, from the match setup (a networked link keeps no replay to read them from).
    pub races: Vec<(PlayerId, String)>,
}

impl NetShared {
    fn name(&self, seat: PlayerId) -> String {
        self.display_name(seat)
    }

    /// A seat's name as the lobby showed it, else "Seat n".
    pub fn display_name(&self, seat: PlayerId) -> String {
        self.names.get(&seat).cloned().filter(|n| !n.is_empty()).unwrap_or_else(|| format!("Seat {}", seat.0 + 1))
    }

    pub fn opts_stall_after(&self) -> Duration {
        self.opts.stall_after
    }

    pub fn opts_drop_grace(&self) -> Duration {
        self.opts.drop_grace
    }

    pub fn opts_drop_after(&self) -> Duration {
        self.opts.drop_after
    }

    /// The waiting box at `now`: `None` while the match runs, has ended or is stopped by a
    /// desync, and while the wait is shorter than [`NetOptions::stall_after`]. A desync that
    /// was repaired is over: the match waits for seats again as before it.
    pub fn waiting(&self, now: Instant) -> Option<Waiting> {
        let (since, seats) = self.stall.as_ref()?;
        let waited = now.saturating_duration_since(*since);
        let stopped = self.desync.as_ref().is_some_and(|d| d.stage != DesyncStage::Repaired);
        if self.ending.is_some() || stopped || waited < self.opts.stall_after {
            return None;
        }
        let seats = seats.iter().map(|&seat| WaitedFor { seat, may_drop: self.may_drop(seat, now) }).collect();
        Some(Waiting { waited, seats })
    }

    /// Whether this is the host and it may stop waiting for `seat` at `now`: the next turn has
    /// waited for the seat for [`NetOptions::drop_after`], and the seat is neither the host's
    /// own, dropped, on its way out, nor rejoining. Never while a desync holds the match: the
    /// drop would not be scheduled ([`NetShared::drop_departed`]).
    pub fn may_drop(&self, seat: PlayerId, now: Instant) -> bool {
        self.is_host()
            && seat != self.me
            && self.ending.is_none()
            && !self.peer.router().halted()
            && !self.dropped.contains_key(&seat)
            && !self.drop_now.contains(&seat)
            && !self.rejoining.contains(&seat)
            && !self.peer.rejoin_in_progress(seat)
            && self.stall.as_ref().is_some_and(|(since, waiting)| waiting.contains(&seat) && now.saturating_duration_since(*since) >= self.opts.drop_after)
    }

    /// Host: stops waiting for `seat` ([`NetShared::may_drop`]). A seat whose connection is
    /// still open is closed by the relay first, and dropped when its departure marker is read;
    /// one that is already gone is dropped by the next [`NetShared::drop_departed`]. Whether
    /// anything was done.
    fn drop_waited_for(&mut self, seat: PlayerId, now: Instant) -> bool {
        if !self.may_drop(seat, now) {
            return false;
        }
        let why = "the host stopped waiting for them";
        if self.departed.contains_key(&seat) {
            self.drop_now.insert(seat);
            let name = self.name(seat);
            self.say_of(seat, Severity::Bad, format!("{name} was removed from the game: {why}."));
        } else {
            self.kick(seat, why);
        }
        self.drop_now.contains(&seat)
    }

    fn say(&mut self, sev: Severity, text: String) {
        if self.said.len() >= 50 {
            self.said.pop_front();
        }
        self.said.push_back(text.clone());
        self.fresh.push(Notice::new(sev, text));
    }

    /// [`NetShared::say`] of `seat`, on screen during the match. The panel of `net_overlay` shows the rest there: a
    /// desync, the end of the match and what becomes of a dropped player's ships.
    fn say_of(&mut self, seat: PlayerId, sev: Severity, text: String) {
        self.say(sev, text);
        if let Some(notice) = self.fresh.last_mut() {
            notice.in_match = Some(LineOf::Player(seat));
        }
    }

    fn show_chat(&mut self, line: Chat) {
        let name = self.display_name(line.from);
        let from = match line.scope {
            ChatScope::All => name,
            ChatScope::Allies => format!("{name} (allies)"),
            ChatScope::Enemies => format!("{name} (enemies)"),
            ChatScope::Private => format!("{name} (private)"),
        };
        self.chat.push(ChatMsg { seat: line.from, from, text: line.text });
    }

    pub fn peer(&self) -> &Peer {
        &self.peer
    }

    pub fn is_host(&self) -> bool {
        self.me == self.host
    }
}

/// The running match: the lockstep peer behind the map view's `SimLink`, and what the
/// overlay and the duties keep about it. Cloning shares it.
#[derive(Resource, Clone)]
pub struct NetGame(Arc<Mutex<NetShared>>);

impl NetGame {
    fn lock(&self) -> MutexGuard<'_, NetShared> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Reads the state.
    pub fn read<R>(&self, f: impl FnOnce(&NetShared) -> R) -> R {
        f(&self.lock())
    }

    pub(crate) fn send_chat(&self, target: ChatTarget, text: &str) -> bool {
        let mut state = self.lock();
        if state.ending.is_some() {
            return false;
        }
        let view = state.peer.sim().view();
        let recipients: Vec<_> = state.peer.router().seats().into_iter().filter(|&seat| target.includes(&view, state.me, seat)).collect();
        if let Some(line) = state.peer.router_mut().send_chat(target.scope(), &recipients, text) {
            state.show_chat(line);
            true
        } else {
            false
        }
    }

    /// Host: stops waiting for `seat`, once the match has waited [`NetOptions::drop_after`] for it
    /// (the waiting box's button). Whether anything was done: nothing on another peer, for the
    /// host's own seat, before the wait is over or while the seat rejoins.
    pub fn drop_waited_for(&self, seat: PlayerId) -> bool {
        self.lock().drop_waited_for(seat, Instant::now())
    }

    /// Reaches the peer itself (tests inject faults and read digests through it).
    pub fn with_peer<R>(&self, f: impl FnOnce(&mut Peer) -> R) -> R {
        f(&mut self.lock().peer)
    }

    /// Tests: hands the duties a resync event as the peer would.
    #[cfg(test)]
    pub(super) fn on_resync_event(&self, e: ResyncEvent) {
        self.lock().on_resync_event(e);
    }

    /// Tests: the match has waited for `seats` since `since`, as a step that found the next
    /// turn incomplete records it.
    #[cfg(test)]
    pub(super) fn set_stall(&self, since: Instant, seats: Vec<PlayerId>) {
        self.lock().stall = Some((since, seats));
    }

    /// The connection's handle (tests cut or kick through it).
    pub fn control(&self) -> NetControl {
        self.lock().control.clone()
    }

    pub fn inject(&self, fault: Fault) {
        self.with_peer(|p| p.inject(fault));
    }

    pub fn tick(&self) -> Tick {
        self.read(|s| s.peer.tick())
    }

    pub fn digest(&self) -> u64 {
        self.read(|s| s.peer.sim().digest())
    }

    pub fn ending(&self) -> Option<Ending> {
        self.read(|s| s.ending.clone())
    }
}

/// The `CommandRouter` the map view's `SimLink` has: commands go to the lockstep router
/// and a tick runs only when the router releases its turn.
pub struct PeerRouter(NetGame);

/// The `WorldSource` the map view's `SimLink` has: it holds the sim's last step for the
/// link and takes no commands of its own.
pub struct PeerSource(NetGame);

impl CommandRouter for PeerRouter {
    fn submit(&mut self, cmd: Command) {
        let mut s = self.0.lock();
        if s.ending.is_none() {
            s.peer.submit(cmd);
        }
    }

    fn take_ready(&mut self, _tick: Tick) -> Option<Vec<Command>> {
        let mut s = self.0.lock();
        if s.ending.is_some() {
            return None;
        }
        match s.peer.step() {
            StepOutcome::Ran { events, .. } => {
                s.stall = None;
                let view = s.peer.sim().view();
                s.out = Some(TickOutput { view, events });
                // The peer applied the turn's commands itself; the link steps "nothing".
                Some(Vec::new())
            }
            StepOutcome::Stalled { waiting } => {
                s.stalls += 1;
                let since = s.stall.as_ref().map_or_else(Instant::now, |(t, _)| *t);
                s.stall = Some((since, waiting));
                None
            }
            StepOutcome::Halted => {
                // A desync stop is not a wait for a seat: the time it takes must not count
                // against whoever the match waits for first when it plays on (the host's
                // drop button goes by that time).
                s.stall = None;
                // The first halt writes the report, before any repair changes the sim.
                s.note_desync();
                None
            }
        }
    }
}

impl WorldSource for PeerSource {
    fn step(&mut self, _commands: &[Command]) -> TickOutput {
        let mut s = self.0.lock();
        match s.out.take() {
            Some(o) => o,
            None => TickOutput { view: s.peer.sim().view(), events: Vec::new() },
        }
    }

    fn view(&self) -> Arc<WorldView> {
        self.0.lock().peer.sim().view()
    }

    fn snapshot(&self) -> Option<Vec<u8>> {
        Some(self.0.lock().peer.sim().snapshot())
    }

    fn production_view(&self) -> Vec<sta_sim::production::view::ProductionView> {
        self.0.lock().peer.sim().production_view()
    }

    fn cargo_view(&self) -> Vec<sta_sim::economy::view::CargoView> {
        self.0.lock().peer.sim().cargo_view()
    }

    fn node_view(&self) -> Vec<sta_sim::economy::view::NodeView> {
        self.0.lock().peer.sim().node_view()
    }

    fn recycle_view(&self) -> Vec<sta_sim::economy::recycle::RecycleView> {
        self.0.lock().peer.sim().recycle_view()
    }

    fn system_view(&self) -> Vec<sta_sim::combat::damage::SystemView> {
        self.0.lock().peer.sim().system_view()
    }

    fn weapon_waits(&self) -> Vec<sta_sim::combat::weapons::WeaponWait> {
        self.0.lock().peer.sim().weapon_waits()
    }

    fn impulse_caps(&self) -> Vec<(sta_sim::EntityId, sta_sim::Fixed)> {
        self.0.lock().peer.sim().impulse_caps()
    }

    /// The two movement diagnostics stay local-match tools: the plan borrows from the sim, which
    /// is behind the match's lock here, and the path picture could be asked for any seat's routes.
    fn movement_plan(&self, _id: sta_sim::EntityId) -> Option<(Option<sta_sim::Vec3>, &[sta_sim::Vec3])> {
        None
    }

    fn path_debug(&self, _ids: &[sta_sim::EntityId], _map: bool) -> Option<sta_sim::path_debug::PathDebug> {
        None
    }

    /// A placement made on one machine only would end the match as a desync.
    fn supports_placement_edits(&self) -> bool {
        false
    }

    fn edit_placement(&mut self, _edit: sta_sim::source::PlacementEdit) -> Option<sta_sim::EntityId> {
        None
    }
}

// ---------------------------------------------------------------------------
// Building the match
// ---------------------------------------------------------------------------

/// Whether this peer's own copy of the map is the one the host's `Start` names. Refuses
/// a start naming the map, so two peers never play on maps that merely share a name.
pub fn check_map(start: &Start, own: &MapDef) -> Result<(), String> {
    let digest = proto::map_digest(own);
    if own.name.eq_ignore_ascii_case(&start.map.name) && digest == Some(start.map.digest) {
        return Ok(());
    }
    Err(if own.name.eq_ignore_ascii_case(&start.map.name) {
        format!("The map {} on this machine is not the host's copy of it (the files differ). Everyone must play the same map file.", start.map.name)
    } else {
        format!("The host chose the map {}, but this machine loaded {}.", start.map.name, own.name)
    })
}

/// What the sim's side of the match is made of.
pub struct NetSide {
    pub setup: GameSetup,
    pub sim: Sim,
    /// The AI seats this machine runs: the host's `Control::Ai` seats only.
    pub controllers: Vec<Box<dyn Controller>>,
    pub seats: Seats,
}

/// The sim every peer of this match builds: the setup from the host's `Start` over this
/// peer's own `map` (checked against `Start.map.digest`) and content, each seat with its
/// race's starting forces. Computer players: `Control::Ai` seats (this machine is the
/// host) get a controller, `Control::RemoteAi` seats stay AI seats in the sim without one.
/// `content` is the lobby's content with the tree of the match's tech level
/// (`crate::map::with_match_tech_tree`), which every peer loads from its own install.
pub fn build_side(nm: &NetMatch, own_map: MapDef, content: Arc<sta_content::ContentDb>, races: &Races) -> Result<NetSide, String> {
    check_map(&nm.start, &own_map)?;
    let mut setup = nm.setup.clone();
    setup.map = Arc::new(own_map);
    setup.content = content;
    let (sim, _warnings) = Sim::from_setup_with_starts(&setup, races);
    let controllers = super::controllers(&setup);
    let me = setup.players.iter().find(|p| p.id == nm.me).ok_or("the game has no seat for you")?;
    let local = local_race(races, &me.race);
    let summary = format!("multiplayer: you are seat {} ({}), {} seats, {}", me.id.0, me.race, setup.players.len(), if nm.me == nm.start.host { "you are the host" } else { "the host runs the computer players" });
    let seats = Seats { players: setup.players.clone(), local, summary };
    Ok(NetSide { setup, sim, controllers, seats })
}

/// Puts the lockstep peer under the map view's link: the sim `side` built goes into a
/// `Peer` over the match's transport, and the link steps only through it. Host: serves
/// rejoins and reads departures. Returns the link and the handle the duties and the
/// overlay use.
pub fn link(mut nm: NetMatch, setup: &GameSetup, sim: Sim, races: &Races, controllers: Vec<Box<dyn Controller>>, opts: &NetOptions) -> Result<(SimLink, NetGame), String> {
    let transport = nm.take_transport().ok_or("the match's connection is already taken")?;
    let mut peer = Peer::with_sim(&nm.start, setup, sim, nm.me, transport).map_err(|e| format!("the game could not start: {e}"))?;
    peer.set_engines(nm.engines.clone());
    peer.set_starts(StartRec::Races { loadouts: sta_sim::start::loadouts_hash(setup, races) });
    let departures: Arc<Mutex<Vec<PlayerId>>> = Arc::default();
    let is_host = nm.me == nm.start.host;
    if is_host {
        peer.serve_rejoins(crate::frontend::lobby::engine_id(), nm.tokens.iter().copied());
        if let Some(l) = &opts.limits {
            peer.set_resync_limits(l.clone());
        }
        let (control, seen) = (nm.control.clone(), departures.clone());
        peer.set_departure_source(move || {
            let d = control.take_departures();
            if !d.is_empty() {
                seen.lock().unwrap_or_else(|e| e.into_inner()).extend(d.iter().copied());
            }
            d
        });
    }
    let names = nm.start.seats.iter().map(|s| (s.slot, s.name.clone())).collect();
    let shared = NetShared {
        peer,
        out: None,
        me: nm.me,
        host: nm.start.host,
        control: nm.control.clone(),
        opts: opts.clone(),
        names,
        departures,
        departed: BTreeMap::new(),
        drop_now: BTreeSet::new(),
        setup: is_host.then(|| setup.clone()),
        takeover_seq: BTreeMap::new(),
        takeovers: Vec::new(),
        dropped: BTreeMap::new(),
        stall: None,
        desync: None,
        desync_reports: 0,
        running_on_since: None,
        unrepaired_since: None,
        overdue_since: None,
        left: BTreeSet::new(),
        ending: None,
        said: VecDeque::new(),
        fresh: Vec::new(),
        chat: Vec::new(),
        rejoining: BTreeSet::new(),
        stalls: 0,
        violations: BTreeMap::new(),
        replay_path: None,
        races: setup.players.iter().map(|p| (p.id, p.race.clone())).collect(),
    };
    let game = NetGame(Arc::new(Mutex::new(shared)));
    let link = SimLink::new(Box::new(PeerSource(game.clone())), Box::new(PeerRouter(game.clone())), nm.me).with_controllers(controllers)
        .with_seat_races(setup.players.iter().map(|p| p.race.clone()).collect());
    Ok((link, game))
}

// ---------------------------------------------------------------------------
// Starting from the lobby
// ---------------------------------------------------------------------------

/// A launched lobby's match, waiting for the map view to build it (`map::rebuild` takes it).
#[derive(Resource, Default)]
pub struct NetStart(pub Option<NetMatch>);

/// The map view's access to a match waiting to be built (one system parameter).
#[derive(bevy::ecs::system::SystemParam)]
pub struct NetBuild<'w> {
    start: Option<ResMut<'w, NetStart>>,
    failed: Option<ResMut<'w, NetStartFailed>>,
    opts: Option<Res<'w, NetOptions>>,
}

impl NetBuild<'_> {
    /// The waiting match, once.
    pub fn take(&mut self) -> Option<NetMatch> {
        self.start.as_mut().and_then(|s| s.0.take())
    }

    pub fn options(&self) -> NetOptions {
        self.opts.as_deref().cloned().unwrap_or_default()
    }

    /// The match is refused: the room is left and the reason goes to the multiplayer screen.
    pub fn fail(&mut self, nm: NetMatch, why: String) {
        nm.control.leave();
        self.failed_with(why);
    }

    pub fn failed_with(&mut self, why: String) {
        if let Some(f) = self.failed.as_mut() {
            f.0 = Some(why);
        }
    }
}

/// Why a started match could not be built: shown on the multiplayer screen.
#[derive(Resource, Default, Debug, Clone, PartialEq, Eq)]
pub struct NetStartFailed(pub Option<String>);

/// `NetGameReady`: the lobby launched. The match goes to the front end flow as an ordinary
/// start (loading screen, then the map view builds it), and the multiplayer screen is where
/// the player returns to.
pub fn on_ready(
    mut ready: MessageReader<NetGameReady>,
    mut launch: ResMut<NetLaunch>,
    mut start: ResMut<NetStart>,
    mut starts: MessageWriter<StartGame>,
    mut mp: ResMut<Multiplayer>,
    mut next: ResMut<NextState<Screen>>,
) {
    if ready.read().count() == 0 {
        return;
    }
    let Some(nm) = launch.0.take() else { return };
    starts.write(StartGame(nm.setup.clone(), crate::clock::MatchSpeed::Normal, None, Default::default(), None));
    start.0 = Some(nm);
    // The room is the match now; whatever the lobby session still holds is spent.
    mp.leave();
    mp.notice = None;
    next.set(Screen::Multiplayer);
}

/// The match did not start (the map view could not build it, or refused it): back to the
/// multiplayer screen with the reason, and the room is left so the others are not kept waiting.
pub fn on_start_failed(mut failed: ResMut<NetStartFailed>, mut start: ResMut<NetStart>, mut mp: ResMut<Multiplayer>) {
    if let Some(why) = failed.0.take() {
        if let Some(nm) = start.0.take() {
            nm.control.leave();
        }
        mp.notice = Some(why);
    }
}

// ---------------------------------------------------------------------------
// Duties
// ---------------------------------------------------------------------------

/// The computer player that plays on for a dropped seat, by `sta_ai` registry name: the
/// ordinary skirmish computer, of the medium level. STA64's own choice; the decision of
/// 2026-12-24 leaves the computer and its level open (docs/NET.md, open question 5).
pub const TAKEOVER_AI: &str = sta_ai::SKIRMISH;

/// What a protocol violation by `from` leads to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reaction {
    /// Host: the relay closes the seat's connection; it is then dropped like any departed seat.
    Kick(PlayerId),
    /// A peer's violation that this peer cannot act on: said, nothing more (the host sees
    /// the same stream and decides).
    Note,
    /// The host broke the protocol: the match is over for this peer.
    EndMatch,
}

/// **The named policy for `RouterEvent::Protocol`** (the lobby's open question 4): the host
/// kicks the seat that sent it, a peer ends the match when the host did and otherwise only
/// says so. Change the answer here.
pub fn protocol_reaction(me: PlayerId, host: PlayerId, from: PlayerId) -> Reaction {
    if from == me {
        Reaction::Note
    } else if me == host {
        Reaction::Kick(from)
    } else if from == host {
        Reaction::EndMatch
    } else {
        Reaction::Note
    }
}

/// What the desync report is called: the time it was written, the seat and the tick.
fn report_stem(s: &NetShared, tick: Tick) -> String {
    let when = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    format!("desync-{when}-seat{}-tick{tick}", s.me.0)
}

fn lost_text(r: &CloseReason) -> Ending {
    match r {
        CloseReason::Left => Ending::Left,
        CloseReason::RelayClosed => Ending::Removed,
        CloseReason::TimedOut => Ending::ConnectionLost("the relay stopped answering".into()),
        CloseReason::Io(e) => Ending::ConnectionLost(e.clone()),
        CloseReason::Protocol(e) => Ending::ConnectionLost(format!("the relay sent something invalid ({e})")),
        CloseReason::InboxFull => Ending::ConnectionLost("the game could not keep up with what arrived".into()),
        CloseReason::SendQueueFull => Ending::ConnectionLost("the relay could not take what was sent".into()),
    }
}

impl NetShared {
    fn end(&mut self, why: Ending) {
        if self.ending.is_some() {
            return;
        }
        // Every peer writes its replay (NET.md section 8); a desync already wrote its own.
        if self.desync.is_none() && !matches!(why, Ending::Left) {
            let dir = self.opts.dir();
            let path = dir.join(format!("match-{}-seat{}-tick{}.star", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()), self.me.0, self.peer.tick()));
            if std::fs::create_dir_all(&dir).is_ok() && std::fs::write(&path, self.peer.replay().encode()).is_ok() {
                self.replay_path = Some(path);
            }
        }
        let sev = if matches!(why, Ending::Left) { Severity::Info } else { Severity::Bad };
        self.say(sev, why.text());
        self.ending = Some(why);
    }

    fn kick(&mut self, seat: PlayerId, why: &str) {
        if self.control.kick(seat).is_ok() {
            self.drop_now.insert(seat);
            let name = self.name(seat);
            self.say_of(seat, Severity::Bad, format!("{name} was removed from the game: {why}."));
        }
    }

    fn on_router_event(&mut self, e: RouterEvent) {
        match e {
            RouterEvent::Protocol { from, error } => {
                let text = error.to_string();
                self.violations.entry(from).or_insert_with(|| text.clone());
                match protocol_reaction(self.me, self.host, from) {
                    Reaction::Kick(seat) => self.kick(seat, &format!("it broke the network protocol ({text})")),
                    Reaction::EndMatch => self.end(Ending::HostProtocol(text)),
                    Reaction::Note => {}
                }
            }
            RouterEvent::SeatDropped { slot, last_turn, then } => {
                let computer = matches!(then, DropChoice::AiTakeover(_));
                self.dropped.insert(slot, Dropped { last_turn, computer });
                self.departed.remove(&slot);
                self.drop_now.remove(&slot);
                self.rejoining.remove(&slot);
                let name = self.name(slot);
                self.say_of(slot, Severity::Bad, format!("{name} dropped out of the game."));
                if computer {
                    self.say_of(slot, Severity::Info, format!("The computer plays on for {name}."));
                    // The turn of the drop has run here, so the sim holds the seat as a computer's:
                    // the host's computer for it thinks from the next tick.
                    if let (Some(setup), Some(&base)) = (self.setup.as_ref(), self.takeover_seq.get(&slot)) {
                        self.takeovers.push(sta_ai::SkirmishController::taking_over(setup, slot, base));
                    }
                }
            }
            RouterEvent::Transport(_) => {}
            RouterEvent::Chat(line) => self.show_chat(line),
            _ => {}
        }
    }

    fn on_resync_event(&mut self, e: ResyncEvent) {
        match e {
            ResyncEvent::SeatAbuse { slot } if self.is_host() => self.kick(slot, "it asked to rejoin or resync too often"),
            ResyncEvent::RejoinAccepted { slot } => {
                self.rejoining.insert(slot);
                let name = self.name(slot);
                self.say_of(slot, Severity::Info, format!("{name} is rejoining the game."));
            }
            ResyncEvent::Arrived { slot, .. } => {
                self.rejoining.remove(&slot);
                self.departed.remove(&slot);
                self.drop_now.remove(&slot);
                let name = self.name(slot);
                self.say_of(slot, Severity::Good, format!("{name} is back in the game."));
            }
            ResyncEvent::Repaired { .. } => {
                if let Some(d) = self.desync.as_mut() {
                    d.stage = DesyncStage::Repaired;
                }
                self.overdue_since = None;
                self.say(Severity::Good, "This game was repaired from the host's state and plays on.".into());
            }
            ResyncEvent::Resynced { last: true, .. } => {
                if let Some(d) = self.desync.as_mut() {
                    d.stage = DesyncStage::Repaired;
                }
                self.overdue_since = None;
            }
            // One seat is repaired and others follow: the host is at work, so the wait for
            // its word starts again.
            ResyncEvent::Resynced { last: false, .. } => {
                if self.overdue_since.is_some() {
                    self.overdue_since = Some(Instant::now());
                }
            }
            ResyncEvent::Failed(why) => {
                if let Some(d) = self.desync.as_mut() {
                    d.stage = DesyncStage::Stopped(format!("the host's state could not be loaded ({why})"));
                }
                self.say(Severity::Bad, format!("The game could not be repaired from the host's state ({why}). The match stays stopped."));
            }
            ResyncEvent::LimitReached { slot, .. } => {
                if let Some(d) = self.desync.as_mut() {
                    d.stage = DesyncStage::Stopped("the host will not repair this seat again".into());
                }
                let name = self.name(slot);
                self.say(Severity::Bad, format!("{name} has been repaired as often as the game allows. The match stays stopped."));
            }
            // A cue, not the end: the host may still be sending its state to a seat, which
            // takes longer than `repair_wait` for a large game or over a slow line, and
            // that match plays on when the host says so. A host that gives up ends the
            // match itself. What is left is a host whose game does not answer:
            // `end_overdue` ends the match when no sign of it has come for long enough.
            ResyncEvent::RepairOverdue if self.overdue_since.is_none() => {
                self.overdue_since = Some(Instant::now());
                self.say(Severity::Warn, "The host is taking long to repair the game. The game ends by itself if the host does not answer.".into());
            }
            _ => {}
        }
    }

    /// Once for every desync, when the match halts on a digest mismatch: the report that
    /// `sta-bench desync` and `sta_net::diagnose` read. A desync after a repaired one is a new
    /// one ([`is_new_desync`]); a match writes at most [`DESYNC_REPORTS`] reports.
    fn note_desync(&mut self) {
        let r = self.peer.router();
        if !r.halted() {
            return;
        }
        let Some(tick) = r.desync().map(|n| n.theirs.tick).or_else(|| r.peer_desync().map(|(_, n)| n.ours.tick)) else { return };
        if !is_new_desync(self.desync.as_ref(), tick) {
            return;
        }
        // A peer stopped before it reached the differing tick runs on to it first: its report
        // then holds that tick. One that cannot get there in time writes what it has.
        if r.runs_on_to().is_some() && Instant::now().saturating_duration_since(*self.running_on_since.get_or_insert_with(Instant::now)) < RUN_ON_WAIT {
            return;
        }
        let dir = self.opts.dir();
        let stem = report_stem(self, tick);
        let written = (self.desync_reports < DESYNC_REPORTS).then(|| std::fs::create_dir_all(&dir).and_then(|()| self.peer.write_desync_report(&dir, &stem)));
        let (report, error) = match written {
            Some(Ok(f)) => (Some(f.replay), None),
            Some(Err(e)) => (None, Some(e.to_string())),
            None => (None, None),
        };
        if self.desync_reports < DESYNC_REPORTS {
            self.desync_reports += 1;
        }
        let line = match (&report, &error) {
            (Some(p), _) => format!("The game went out of step at tick {tick}. The match is stopped while it is repaired from the host's state. The report is {}; compare yours with another player's using `sta-bench desync`.", p.display()),
            (_, Some(e)) => format!("The game went out of step at tick {tick}. The report could not be written ({e})."),
            _ => format!("The game went out of step at tick {tick}. The match is stopped while it is repaired from the host's state. No further report is written in this match."),
        };
        self.say(Severity::Bad, line);
        self.desync = Some(DesyncInfo { tick, report, error, stage: DesyncStage::Repairing });
        // The next desync runs on to its own tick.
        self.running_on_since = None;
    }

    /// Host: a match that a desync holds and that nobody is repairing ends after
    /// `ResyncLimits::repair_wait`, as it does on a peer that waits for the host
    /// (`ResyncEvent::RepairOverdue`). No seat asked for the host's state, or the host will not
    /// send it again: nothing else would end the stop.
    fn end_unrepaired(&mut self, now: Instant) {
        // With a referee as the authority the host waits like any peer (`RepairOverdue`).
        let held = self.is_host() && self.peer.router().host_is_authority() && self.ending.is_none() && self.desync.is_some() && self.peer.router().halted() && !self.peer.repair_in_progress();
        if !held {
            self.unrepaired_since = None;
            return;
        }
        let wait = self.opts.limits.as_ref().map_or_else(|| ResyncLimits::default().repair_wait, |l| l.repair_wait);
        if now.saturating_duration_since(*self.unrepaired_since.get_or_insert(now)) > wait {
            let report = self.desync.as_ref().and_then(|d| d.report.clone());
            self.end(Ending::NotRepaired(report));
        }
    }

    /// A peer that waits for the host to repair the others ends the match when the host has
    /// shown no sign of a repair for as long as the host itself gives one transfer
    /// (`ResyncLimits::send_deadline` and `ack_wait`), counted from the cue that the repair
    /// is overdue and again from every seat the host reports repaired. Nothing else ends that
    /// stop: a host that works ends it by its word, and one that gives up by leaving.
    fn end_overdue(&mut self, now: Instant) {
        let Some(since) = self.overdue_since else { return };
        if self.ending.is_some() {
            return;
        }
        let wait = self.opts.limits.as_ref().map_or_else(
            || {
                let limits = ResyncLimits::default();
                limits.send_deadline + limits.ack_wait
            },
            |l| l.send_deadline + l.ack_wait,
        );
        if now.saturating_duration_since(since) > wait {
            if let Some(d) = self.desync.as_mut() {
                d.stage = DesyncStage::Stopped("the host did not repair the game in time".into());
            }
            let report = self.desync.as_ref().and_then(|d| d.report.clone());
            self.end(Ending::NotRepaired(report));
        }
    }

    /// Host: a seat whose connection ended is dropped once its rejoin grace has passed (never
    /// while its rejoin is in progress), or at once when it was kicked for a violation, when
    /// the host stopped waiting for it or when its player had said that they leave.
    fn drop_departed(&mut self, now: Instant) {
        if !self.is_host() || self.peer.router().halted() {
            return;
        }
        let due: Vec<PlayerId> = self
            .departed
            .iter()
            .filter(|(seat, since)| {
                !self.dropped.contains_key(seat) && (self.drop_now.contains(seat) || (!self.peer.rejoin_in_progress(**seat) && now.saturating_duration_since(**since) >= self.opts.drop_grace))
            })
            .map(|(s, _)| *s)
            .collect();
        for seat in due {
            // The marker was read after every record the seat sent: the last one is final.
            let last_turn = self.peer.router().last_record(seat).unwrap_or(0);
            // The computer plays on, unless the seat has lost already: then it is only closed.
            let lost = self.peer.sim().view().player(seat).is_none_or(|p| p.eliminated);
            let then = if lost { DropChoice::Eliminate } else { DropChoice::AiTakeover(TAKEOVER_AI.into()) };
            // Scheduled first: the drop is what lets the host send commands in the seat's name.
            self.peer.router_mut().schedule(Action::Drop { slot: seat, last_turn, then });
            if !lost {
                // In the same record as the drop, so every peer's sim switches the seat at the
                // tick the drop takes effect. Numbered past everything the seat's player sent.
                let seq = self.peer.router().last_seq(seat).map_or(0, |last| last.saturating_add(1));
                self.peer.submit(Command { player: seat, seq, kind: CommandKind::ComputerTakesOver });
                self.takeover_seq.insert(seat, seq.saturating_add(1));
            }
            // One extension per drop: `extend_lead` is documented as called once per drop.
            self.peer.router_mut().extend_lead();
            self.departed.remove(&seat);
            self.drop_now.remove(&seat);
            self.dropped.insert(seat, Dropped { last_turn, computer: !lost });
        }
    }

    fn duties(&mut self, now: Instant) {
        // Taken before the departures are read: a player's word that they leave comes before
        // their departure marker, and decides what the marker means.
        let events = self.peer.router_mut().take_events();
        for e in &events {
            if let RouterEvent::Left { slot, .. } = e
                && self.left.insert(*slot)
            {
                let name = self.name(*slot);
                self.say_of(*slot, Severity::Warn, format!("{name} left the game."));
            }
        }
        // The connection first: a closed one ends the match whatever else is pending.
        if self.ending.is_none() {
            // Only one reader takes departure markers: on the host that is the peer's departure
            // source (it hands them to the rejoin logic and to `departures`), else a marker
            // read here would never reach `note_departed` and the seat would never be dropped.
            let gone = if self.is_host() { Vec::new() } else { self.control.take_departures() };
            if self.is_host() {
                let seen: Vec<PlayerId> = std::mem::take(&mut *self.departures.lock().unwrap_or_else(|e| e.into_inner()));
                for seat in seen {
                    if seat != self.me {
                        self.departed.entry(seat).or_insert(now);
                        // Whoever said that they leave does not come back: no rejoin to wait for.
                        if self.left.contains(&seat) {
                            self.drop_now.insert(seat);
                        }
                        let name = self.name(seat);
                        if !self.dropped.contains_key(&seat) && !self.drop_now.contains(&seat) {
                            self.say_of(seat, Severity::Warn, format!("{name} lost the connection. Their seat is held for {} seconds for a rejoin.", self.opts.drop_grace.as_secs()));
                        }
                    }
                }
            }
            let host_gone = gone.contains(&self.host);
            if host_gone {
                // A host that ends a match it could not repair goes like any host that leaves
                // (`end_unrepaired`): while a desync holds the match, that is the reason.
                let why = if self.peer.router().halted() { Ending::NotRepaired(self.desync.as_ref().and_then(|d| d.report.clone())) } else { Ending::HostLeft };
                self.end(why);
            }
            if let Some(r) = self.control.close_reason() {
                // A host whose room closes, or a peer whose connection ended.
                let why = match (&r, self.is_host()) {
                    // The host's own relay closed: nobody removed the host.
                    (CloseReason::RelayClosed, true) => Ending::ConnectionLost("the relay closed the room".into()),
                    _ => lost_text(&r),
                };
                self.end(why);
            }
        }
        self.note_desync();
        for e in events {
            self.on_router_event(e);
        }
        for e in self.peer.take_resync_events() {
            self.on_resync_event(e);
        }
        self.note_desync();
        if self.peer.resync_failed()
            && let Some(d) = self.desync.as_mut()
            && !matches!(d.stage, DesyncStage::Stopped(_))
        {
            d.stage = DesyncStage::Stopped("the host's state could not be loaded".into());
        }
        if let Some(d) = self.desync.as_mut()
            && d.stage == DesyncStage::Repairing
            && !self.peer.router().halted()
            && !self.peer.resyncing()
        {
            d.stage = DesyncStage::Repaired;
        }
        self.end_unrepaired(now);
        self.end_overdue(now);
        self.drop_departed(now);
    }
}

/// Every frame: the connection, the events, the host's drop policy, the desync report.
/// Says what happened as notices, and leaves the match when it is over.
pub fn net_duties(game: Option<Res<NetGame>>, mut notices: MessageWriter<Notice>, mut chat: MessageWriter<ChatMsg>, mut leave: MessageWriter<LeaveMatch>, mut mp: ResMut<Multiplayer>) {
    let Some(game) = game else { return };
    let mut s = game.lock();
    s.duties(Instant::now());
    for notice in s.fresh.drain(..) {
        notices.write(notice);
    }
    for line in s.chat.drain(..) {
        chat.write(line);
    }
    // A match that is over for this peer returns to the multiplayer screen with the reason.
    if let Some(end) = s.ending.clone() {
        mp.notice = Some(end.text());
        leave.write(LeaveMatch);
    }
}

/// Host: seats the computer players that take over dropped seats on the link, once the turn
/// of their drop has run (`NetShared::on_router_event`). Chained after [`net_duties`].
pub fn seat_takeovers(game: Option<Res<NetGame>>, link: Option<ResMut<SimLink>>) {
    let (Some(game), Some(mut link)) = (game, link) else { return };
    let waiting = std::mem::take(&mut game.lock().takeovers);
    for controller in waiting {
        link.add_controller(controller);
    }
}

/// The match runs over the network from here: its link, its peer, [`NetGameRunning`], which tells the renderer, and
/// [`NetSetup`], which tells the Admiral's Log what the link keeps no record of. [`clear_net`] takes the last three away.
pub fn enter(commands: &mut Commands, link: SimLink, game: NetGame) {
    commands.insert_resource(NetSetup { map: game.with_peer(|p| p.replay().map.name.clone()), races: game.read(|n| n.races.clone()) });
    commands.insert_resource(link);
    commands.insert_resource(game);
    commands.insert_resource(NetGameRunning);
}

/// The match's resources go with it: the peer's connection closes when the last handle drops.
pub fn clear_net(mut commands: Commands, game: Option<Res<NetGame>>, start: Option<ResMut<NetStart>>) {
    if let Some(g) = game {
        let mut s = g.lock();
        // Leaving a running match on purpose: the others are told first, so that the host need
        // not hold the seat for a rejoin (the frame goes out before the connection closes).
        // The host's own leaving ends the match, which its departure says.
        if s.ending.is_none() && !s.is_host() {
            s.peer.router_mut().send_message(sta_net::lockstep::Destination::All, &proto::Message::Leave(proto::LeaveReason::Quit)).ok();
        }
        // And the relay, now rather than at drop time.
        s.control.leave();
    }
    commands.remove_resource::<NetGame>();
    commands.remove_resource::<NetGameRunning>();
    commands.remove_resource::<NetSetup>();
    if let Some(mut s) = start
        && let Some(nm) = s.0.take()
    {
        nm.control.leave();
    }
}

pub struct NetMatchPlugin;

impl Plugin for NetMatchPlugin {
    fn build(&self, app: &mut App) {
        if !app.world().contains_resource::<NetOptions>() {
            app.init_resource::<NetOptions>();
        }
        app.init_resource::<NetStart>()
            .init_resource::<NetStartFailed>()
            .add_message::<ChatMsg>()
            .add_systems(OnEnter(AppState::FrontEnd), clear_net)
            .add_systems(
                Update,
                (
                    // As `flow::on_start`.
                    on_ready.before_weak(crate::frontend::screens::on_buttons).run_if(in_state(AppState::FrontEnd)),
                    on_start_failed,
                    net_duties.in_set(crate::app::UiStep::NetMatch).run_if(resource_exists::<NetGame>).run_if(crate::shared::run::match_running),
                    seat_takeovers.in_set(crate::app::UiStep::NetMatch).run_if(resource_exists::<NetGame>).run_if(crate::shared::run::match_running),
                )
                    .chain()
                    .in_set(GameSet::Ui),
            );
    }
}
