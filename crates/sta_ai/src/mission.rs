//! Mission-side AI plans (AI-06): a mission script gives an AI seat its plan
//! at run time (`AI_Team_Load_AIP`, `Player:loadAIP`).
//!
//! Rules (read from the Armada II executable, static; the file names from the
//! installed AIPs):
//!
//! - All `AI/AIPs/*.aip` are loaded when the game starts; a request names one
//!   by file name, case-insensitively. An unknown name changes nothing.
//! - A mission seat starts with no plan. Strategic building and waves wait for
//!   the first load. Armada II campaign defenders can already answer distress.
//! - A loaded file is an overlay: keys it sets replace the seat's values,
//!   keys it leaves out keep them, and the build list is replaced only by a
//!   file that has `the_build_list` ([`Params::overlay`]).
//! - It takes effect on the seat's next think (the AI plans every half
//!   second, so its behaviour changes at its next plan), keeps the seat's units, queues and waves, and
//!   has no effect on a seat that is not AI-controlled (no controller here).
//!
//! Not measured: the engine's default for a value no file set (the skirmish
//! defaults stand in).
//!
//! # The AI switches (LUA-20)
//!
//! `DisableAllAITeams`, `EnableAllAITeams`, `EnableTeam`, `DisableTeam`,
//! `SetIsAITeam` and `ResetStrategyCycle` reach the hub in one ordered request
//! list with the plan loads ([`AiRequest`]), so a load and a switch of the
//! same tick keep their order. Per seat the hub keeps two flags, as the
//! original's AI team does (read from the executables, static; nothing
//! measured on the bench): `ai` (true for every seat with a controller here,
//! false for the human's, which has none) and `enabled` (false at start; a
//! plan load that resolves sets it true, in both games). Applied in order:
//!
//! - `Enable` / `Disable`: only on an `ai` seat; elsewhere nothing.
//! - `EnableAll` / `DisableAll`: every `ai` seat; the human seat is untouched.
//! - `SetAi`: the original forces the flag back to true on the next tick for
//!   every non-human seat, so on a seat here it changes nothing at all (the hub does not even
//!   record it), unless a `SeatAi` made the seat's lobby kind human.
//! - `SeatAi` (MMM's `Player.isAI = b`, read from the loader's source): both flags to `b`, and
//!   the seat's lobby kind to a computer or a human seat. A seat set to false is no AI team
//!   any more: the flag-back leaves it alone and nothing of its AI runs, distress answers
//!   included, until a `SeatAi` true. On the human seat (no controller here) it changes
//!   nothing; the script binding counts `isAI = true` there as unsupported. The original is not quite as inert: a `SetIsAITeam(computer, false)` followed
//!   in the same tick by `EnableTeam` / `DisableTeam` would see the flag false and have them
//!   ignored until the next tick forces it back; here they apply. On the human
//!   seat no computer player starts, as there is no controller for it (the script binding counts
//!   `SetIsAITeam(human seat, true)` as unsupported; no stock mission does it); in the Armada II
//!   family the simulation keeps the flag, and the seat's craft follow the computer seats' idle
//!   rules (`sta_sim::ai_team`).
//! - `Replan` (`ResetStrategyCycle`): timing only. Armada I plans with an
//!   authored `recompute_strategy_period` restart their game-clock cycle and
//!   stagger strategic evaluations by team. In the Armada II family the one
//!   cycle count of all teams starts again at 0 with the next AI step, so each
//!   team's map, goal and matching passes fall on its own slots from there;
//!   nobody plans at once, and a seat that is off or has no plan is on the new
//!   count too (read from the executable, static). Other seats plan on their
//!   next think instead of waiting for the next period tick; unloaded and
//!   disabled ones defer that until they can plan again.
//! - Orders a script gives to a seat's ships ([`MissionAiHub::submit_orders`]): the
//!   Armada II family's engines run the computer players before the mission's script in
//!   every update, and a craft takes the last order it got. The seats think after the script
//!   here, so what they order a ship the script ordered in the same tick is left out.
//!
//! What a loaded seat does: enabled, as before; disabled, only the unit-level
//! part (point defence, [`crate::skirmish::Think::UnitsOnly`]) and it still
//! reads events (the original keeps its strategic maps current while
//! disabled). It stops building, planning goals, carrying them out (Armada II
//! family) or forming and sending waves (Armada I, Native), and assigning
//! freighters. Orders already given stay with the sim: freighters keep mining,
//! yards finish what is queued (the latter not established for the original).
//! The Armada II family fleets the seat already has run on, as the engines run
//! every fleet each step (read from the executable, static).
//!
//! The original still answers distress calls with its strategy disabled (read
//! from the executable, static). Stock Armada II campaign seats use the
//! separate distress response.
//!
//! The mission end-blocks that LUA-20 cleared (`api/taint.rs`: a2_borg01, a2_borg10, a2_fed05)
//! rest on this deviation not mattering for the end rule: the end queries (`IsCompromised`,
//! `CountStations`) read nothing from the AI, so the original's distress responses and
//! running fleets matter only if they change what those queries count. a2_borg01 and a2_borg10
//! disable all AI teams near their ends, which is where it would show. Not measured.
//!
//! # Replay and where the requests are applied
//!
//! The plan and the flags reach the seat through a shared [`MissionAiHub`],
//! not through the command stream; the commands the AI issues are recorded as
//! usual. [`MissionAiHub::submit`] applies the requests at once, in order, and
//! both hosts call it once per tick right after the script has thought and
//! before any seat thinks (`ActiveMission::tick`, `mission_host::Shared::think`),
//! so every seat sees the same flags and the plans of the script's own tick in
//! that tick's think, whatever the seat order. A request submitted after the
//! seats have thought reaches them on the next tick. Both are deterministic for what the
//! script does inside its own `think`: the same script and world give the same requests at
//! the same ticks and the same commands.
//!
//! **Requests raised outside `think` (live client only):** script calls the host makes
//! itself (`deliver_reply_host_side` for a movie, message or cineractive answer, a host
//! `eval`) queue their requests in the runtime like any other, but nothing takes them until
//! the next tick's `take_ai_requests`. They are therefore applied on that tick *before* the
//! requests of that tick's own script `think`, and which tick that is depends on the frame
//! the client handled the player's input in, not on the sim tick, so it is not reproducible
//! from the game alone (the same gap as the replies themselves, WORKPLAN SIM-61). A seat with no plan yet sees no events, so it starts with no
//! memory of the past. Files are found by name only: two files of one name in
//! different folders collapse to the later one in listing order.
//!
//! The original saves the flags and the strategy cycle with its saved game
//! (read from the executable, static). STA64 mission saves recreate that host
//! state by replaying the mission's orders and checking the script's AI requests
//! and the AI's emitted commands on every tick. Ordinary replays still use the
//! recorded commands alone. Network peers run neither the AI nor the script.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

use sta_content::Aip;
use sta_core::{EntityId, Fixed, PlayerId};
use sta_sim::SimEvent;
use sta_sim::command::{Command, CommandKind};
use sta_sim::setup::{Controller, GameSetup};
use sta_sim::view::WorldView;

use crate::skirmish::{Params, SkirmishConfig, SkirmishController, Think};

/// First sequence number of a seat's AI commands.
const AI_SEQ_BASE: u32 = 0x4000_0000;

/// Every AIP of the install, by upper-cased file name.
#[derive(Debug, Clone, Default)]
pub struct AipLibrary {
    by_name: BTreeMap<String, Arc<Aip>>,
}

fn key(name: &str) -> String {
    name.rsplit(['/', '\\']).next().unwrap_or(name).to_ascii_uppercase()
}

impl AipLibrary {
    pub fn new() -> AipLibrary {
        AipLibrary::default()
    }

    pub fn insert(&mut self, name: &str, aip: Aip) {
        self.by_name.insert(key(name), Arc::new(aip));
    }

    /// Parse each of `names` (paths as `read` knows them); includes resolve
    /// through `read` by the name as written. Files that cannot be read are
    /// skipped.
    pub fn load(names: &[String], read: &mut dyn FnMut(&str) -> Option<String>) -> AipLibrary {
        let mut lib = AipLibrary::new();
        let dir = |n: &str| n.rfind(['/', '\\']).map_or(0, |i| i + 1);
        for n in names.iter().filter(|n| n.to_ascii_lowercase().ends_with(".aip")) {
            if let Some(text) = read(n) {
                let mut first = Some(text);
                let mut load = |inc: &str| {
                    if inc == n.as_str() {
                        return first.take();
                    }
                    // Includes are named by file name: the including file's
                    // folder first, then any file of that name.
                    let want = key(inc);
                    let same = names.iter().find(|c| key(c) == want && c[..dir(c)] == n[..dir(n)]);
                    let path = same.or_else(|| names.iter().find(|c| key(c) == want))?;
                    read(path)
                };
                let (aip, _) = Aip::load(n, &mut load);
                lib.insert(n, aip);
            }
        }
        lib
    }

    pub fn get(&self, name: &str) -> Option<&Arc<Aip>> {
        self.by_name.get(&key(name))
    }

    pub fn len(&self) -> usize {
        self.by_name.len()
    }

    pub fn is_empty(&self) -> bool {
        self.by_name.is_empty()
    }
}

/// What a mission script asked of the AI, in call order (`take_ai_requests` of the runtime).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum AiRequest {
    /// `AI_Team_Load_AIP`, `Player:loadAIP`: overlay the file on the seat's plan and enable it.
    Load(PlayerId, String),
    /// `EnableTeam`.
    Enable(PlayerId),
    /// `DisableTeam`.
    Disable(PlayerId),
    /// `EnableAllAITeams`.
    EnableAll,
    /// `DisableAllAITeams`.
    DisableAll,
    /// `SetIsAITeam`.
    SetAi(PlayerId, bool),
    /// `ResetStrategyCycle`.
    Replan,
    /// `SetTeamDistressCallRange`, or the default range for a nonpositive value.
    DistressRange(PlayerId, Fixed),
    /// MMM's `Player.isAI = b`: both flags of the seat to `b`, and its lobby kind to a computer
    /// seat (true) or a human one (false), so the flag-back of non-human seats keeps a seat
    /// switched off.
    SeatAi(PlayerId, bool),
}

/// The two flags of a seat's AI team (module docs).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Flags {
    ai: bool,
    enabled: bool,
}

/// What the hub holds for one seat between a request and the seat's next think.
#[derive(Debug, Default)]
struct Seat {
    flags: Option<Flags>,
    /// Plans loaded since the seat last thought, in order.
    plans: Vec<Arc<Aip>>,
    replan: bool,
    /// Ships a script ordered this tick ([`MissionAiHub::submit_orders`]), ascending.
    ordered: BTreeSet<EntityId>,
    distress_range: Option<Fixed>,
    /// A script set the seat's lobby kind to human ([`AiRequest::SeatAi`] with false): the
    /// flag-back no longer applies to it.
    lobby_human: bool,
}

#[derive(Debug, Default)]
struct Shared {
    /// Requests that changed nothing: no AI seat of that id, or a file that is
    /// not in the library. In the order they were found.
    unresolved: Vec<(PlayerId, String)>,
    /// Seats that have an AI controller.
    seats: BTreeMap<PlayerId, Seat>,
}

impl Shared {
    fn flags(&mut self, p: PlayerId) -> Option<&mut Flags> {
        self.seats.get_mut(&p).and_then(|s| s.flags.as_mut())
    }
}

fn lock(s: &Mutex<Shared>) -> std::sync::MutexGuard<'_, Shared> {
    s.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The library and the queue between a mission script and the seats' AI.
#[derive(Debug, Clone)]
pub struct MissionAiHub {
    library: Arc<AipLibrary>,
    shared: Arc<Mutex<Shared>>,
}

impl MissionAiHub {
    pub fn new(library: AipLibrary) -> MissionAiHub {
        MissionAiHub { library: Arc::new(library), shared: Arc::default() }
    }

    /// Apply plan loads in call order (see [`MissionAiHub::submit_requests`]).
    pub fn submit(&self, requests: impl IntoIterator<Item = (PlayerId, String)>) {
        self.submit_requests(requests.into_iter().map(|(p, n)| AiRequest::Load(p, n)));
    }

    /// Apply what the script asked for, in call order. This is the one point where requests
    /// take effect (module docs): the hosts call it after the script thought and before the
    /// seats do.
    pub fn submit_requests(&self, requests: impl IntoIterator<Item = AiRequest>) {
        let mut s = lock(&self.shared);
        for r in requests {
            match r {
                AiRequest::Load(p, name) => {
                    let aip = if s.seats.contains_key(&p) { self.library.get(&name).cloned() } else { None };
                    match aip {
                        Some(aip) => {
                            let seat = s.seats.entry(p).or_default();
                            seat.plans.push(aip);
                            if let Some(f) = seat.flags.as_mut() {
                                f.enabled = true;
                            }
                        }
                        None => s.unresolved.push((p, name)),
                    }
                }
                AiRequest::Enable(p) | AiRequest::Disable(p) => {
                    if let Some(f) = s.flags(p).filter(|f| f.ai) {
                        f.enabled = matches!(r, AiRequest::Enable(_));
                    }
                }
                AiRequest::EnableAll | AiRequest::DisableAll => {
                    for f in s.seats.values_mut().filter_map(|seat| seat.flags.as_mut()).filter(|f| f.ai) {
                        f.enabled = r == AiRequest::EnableAll;
                    }
                }
                // The original forces the flag back for every non-human seat on its next tick, so
                // only a seat whose lobby kind a script made human keeps what it is given.
                AiRequest::SetAi(p, on) => {
                    if let Some(f) = s.seats.get_mut(&p).filter(|seat| seat.lobby_human).and_then(|seat| seat.flags.as_mut()) {
                        f.ai = on;
                    }
                }
                AiRequest::SeatAi(p, on) => {
                    if let Some(seat) = s.seats.get_mut(&p).filter(|seat| seat.flags.is_some()) {
                        seat.flags = Some(Flags { ai: on, enabled: on });
                        seat.lobby_human = !on;
                    }
                }
                AiRequest::Replan => {
                    for seat in s.seats.values_mut() {
                        seat.replan = true;
                    }
                }
                AiRequest::DistressRange(player, range) => {
                    if let Some(seat) = s.seats.get_mut(&player) { seat.distress_range = Some(range); }
                }
            }
        }
    }

    /// The script's commands of this tick, given before any seat thinks: each seat leaves out its own orders to the
    /// ships in them, whether the script gave them in the seat's name or in its own (module docs).
    pub fn submit_orders(&self, commands: &[Command]) {
        let mut units = BTreeSet::new();
        for order in commands.iter().filter_map(|command| command.kind.order()) {
            if let Some(list) = order.clone().unit_list_mut() {
                units.extend(list.iter().copied());
            }
        }
        for seat in lock(&self.shared).seats.values_mut() {
            seat.ordered.clone_from(&units);
        }
    }

    /// Whether `seat` has an AI team here (`AI::IsAITeam`).
    pub fn is_ai(&self, seat: PlayerId) -> bool {
        lock(&self.shared).seats.get(&seat).and_then(|s| s.flags).is_some_and(|f| f.ai)
    }

    /// Whether a script made the seat's lobby kind human ([`AiRequest::SeatAi`] with false), so
    /// `SetAi` sets its AI flag as given.
    pub fn is_lobby_human(&self, seat: PlayerId) -> bool {
        lock(&self.shared).seats.get(&seat).is_some_and(|s| s.lobby_human)
    }

    /// Whether the hub runs an AI for `seat` (a computer seat of the setup), whatever its flags.
    pub fn runs(&self, seat: PlayerId) -> bool {
        lock(&self.shared).seats.get(&seat).is_some_and(|s| s.flags.is_some())
    }

    /// Whether the seat's strategic AI is switched on (`AI::IsEnabled`: `ai` and `enabled`).
    pub fn is_enabled(&self, seat: PlayerId) -> bool {
        lock(&self.shared).seats.get(&seat).and_then(|s| s.flags).is_some_and(|f| f.ai && f.enabled)
    }

    /// Requests that changed nothing: a seat without AI (the human's,
    /// neutral, unknown) or a file not in the library.
    pub fn unresolved(&self) -> Vec<(PlayerId, String)> {
        lock(&self.shared).unresolved.clone()
    }

    /// The AI of `seat`: its strategy waits for a plan. A seat not in the setup
    /// gets an idle controller.
    pub fn controller(&self, setup: &GameSetup, seat: PlayerId) -> Box<dyn Controller> {
        match self.scripted(setup, seat) {
            Some(ai) => Box::new(ai),
            None => Box::new(crate::IdleController),
        }
    }

    /// The mission AI of `seat`, if the seat is in the setup.
    fn scripted(&self, setup: &GameSetup, seat: PlayerId) -> Option<ScriptedAi> {
        match SkirmishConfig::from_setup(setup, seat) {
            Some(cfg) => {
                let mut s = lock(&self.shared);
                s.seats.entry(seat).or_default().flags = Some(Flags { ai: true, enabled: false });
                let mut ai = SkirmishController::new(cfg.clone());
                ai.enable_campaign_distress();
                // Its sequence numbers stay clear of the script's, which counts
                // up from 1 for the same player, so a rejection is never
                // credited to the wrong sender.
                ai.set_seq_base(AI_SEQ_BASE);
                Some(ScriptedAi { seat, hub: self.clone(), params: cfg.params, ai, loaded: false, replan: false })
            }
            None => None,
        }
    }
}

/// An AI seat of a mission.
#[derive(Debug)]
pub struct ScriptedAi {
    seat: PlayerId,
    hub: MissionAiHub,
    params: Params,
    ai: SkirmishController,
    loaded: bool,
    /// A strategy reset taken from the hub while the seat was no AI team, kept for when it is one
    /// again.
    replan: bool,
}

impl ScriptedAi {
    /// Whether a plan has been loaded (the seat acts only then).
    pub fn has_plan(&self) -> bool {
        self.loaded
    }

    /// The tuning in force.
    pub fn params(&self) -> &Params {
        &self.params
    }

    /// Take what the hub holds for the seat: plans (overlaid in order), the replan flag, and the
    /// flags as they stand.
    fn take_requests(&mut self) -> (Flags, bool, BTreeSet<EntityId>) {
        let mut s = lock(&self.hub.shared);
        let off = Flags { ai: false, enabled: false };
        let Some(seat) = s.seats.get_mut(&self.seat) else { return (off, false, BTreeSet::new()) };
        let plans = std::mem::take(&mut seat.plans);
        let replan = std::mem::take(&mut seat.replan);
        let ordered = std::mem::take(&mut seat.ordered);
        let distress_range = seat.distress_range.take();
        let flags = seat.flags.unwrap_or(off);
        drop(s);
        if let Some(range) = distress_range { self.ai.set_distress_range(range); }
        if !plans.is_empty() {
            for aip in &plans {
                self.params.overlay(aip);
            }
            self.ai.set_params(self.params.clone());
            self.loaded = true;
        }
        (flags, replan, ordered)
    }

    /// Take the ships of `ordered` out of the orders in `out[from..]` (module docs).
    fn leave_to_the_script(&self, ordered: &BTreeSet<EntityId>, from: usize, out: &mut Vec<Command>) {
        if ordered.is_empty() || !self.ai.a_scripts_order_stands() {
            return;
        }
        let mine = out.split_off(from);
        out.extend(mine.into_iter().filter_map(|mut command| {
            if let CommandKind::Order(order) = &mut command.kind
                && let Some(units) = order.unit_list_mut()
            {
                let before = units.len();
                units.retain(|id| !ordered.contains(id));
                if units.is_empty() && before > 0 {
                    return None;
                }
            }
            Some(command)
        }));
    }
}

impl Controller for ScriptedAi {
    fn think(&mut self, view: &WorldView, events: &[SimEvent], out: &mut Vec<Command>) {
        let from = out.len();
        let (flags, replan, ordered) = self.take_requests();
        // The one cycle of the Armada II family's teams starts again whatever the seat's state.
        let family_reset = replan && self.ai.shares_the_strategy_cycle();
        let replan = std::mem::take(&mut self.replan) || replan && !family_reset;
        // A seat a script took off the AI (`SeatAi` false) is not an AI team: nothing runs for it,
        // and its plan no longer skips the replacement tech test.
        self.ai.report_plan_tech(flags.ai, out);
        if !flags.ai {
            self.replan = replan;
            if family_reset {
                self.ai.reset_strategy_cycle(view.clock);
            }
            return;
        }
        let enabled = flags.enabled;
        let immediate = replan && !self.ai.reset_strategy_cycle(view.clock);
        if self.loaded {
            let mode = match (enabled, immediate) {
                (false, _) => Think::UnitsOnly,
                (true, true) => Think::FullNow,
                (true, false) => Think::Full,
            };
            self.ai.think_as(view, events, out, mode);
        } else {
            // The engines keep every team's strategic map, agents and escort goals from the start,
            // before any plan loads.
            self.ai.observe_planner(view, events, out);
            self.ai.end_ai_step(view.clock);
            self.ai.idle_colony_ships(view, out);
        }
        self.ai.answer_distress(view, events, out);
        if family_reset {
            self.ai.reset_strategy_cycle(view.clock);
        }
        self.leave_to_the_script(&ordered, from, out);
    }
}

#[cfg(test)]
mod tests;
