//! The client's link to the simulation (docs/WORKPLAN.md S8).
//!
//! - [`SimLinkPlugin`] decides from [`AnimClock`] how many ticks run this
//!   frame, steps the [`WorldSource`], shifts `prev`/`curr`, and sends a
//!   [`SimMsg`] per event. Nothing else calls `step`.
//! - Interpolation: a thing is drawn at `lerp(prev, curr, alpha)`; heading
//!   lerps then renormalises. An id only in `curr` appears at `curr`; an id
//!   only in `prev` is gone (its `Destroyed` event drives the effect).
//! - Render-side entities link to the sim only by [`SimEntity`]; nothing
//!   keys on Bevy `Entity` across frames.
//! - [`PlaySound`] is how UI, render and input ask for audio without
//!   depending on the audio module.
//!
//! Positions here are the sim's map space (left-handed); the renderer
//! mirrors Z when it places things.

#[path = "radar_trace.rs"]
pub mod radar_trace;

use std::collections::BTreeMap;
use std::sync::Arc;

use bevy::platform::cell::SyncCell;
use bevy::ecs::message::MessageId;
use bevy::prelude::*;
use bevy::time::Real;
use sta_content::{ContentDb, Profile};
use sta_sim::command::{Command, CommandKind, CommandRouter, Order};
use sta_sim::replay::{DEFAULT_DIGEST_EVERY, Replay};
use sta_sim::setup::Controller;
use sta_sim::{EntityId, PlayerId, SimEvent, Vec3 as SimVec3, WorldSource, WorldView};

use crate::app::GameSet;
use crate::clock::AnimClock;
use crate::shared::camera::CinematicCamera;
use crate::shared::local_player::LocalPlayer;
use crate::shared::mcp_seat::SeatControl;
use crate::shared::run::play_mode;
use crate::shared::selection::{ControlGroups, own_unseen, selectable, target_seen};

#[cfg(test)]
#[path = "sim_link_warp_tests.rs"]
mod warp_tests;

#[cfg(test)]
#[path = "sim_link_production_tests.rs"]
mod production_tests;

#[cfg(test)]
#[path = "sim_link_dying_tests.rs"]
mod dying_tests;

/// The running world source, its router and the last two views.
#[derive(Resource)]
pub struct SimLink {
    /// Which game this link runs ([`SimLink::game`]): new for every link and every game swapped into one.
    game: u64,
    source: SyncCell<Box<dyn WorldSource>>,
    router: SyncCell<Box<dyn CommandRouter>>,
    prev: Arc<WorldView>,
    curr: Arc<WorldView>,
    production: Vec<sta_sim::production::view::ProductionView>,
    cargo: Vec<sta_sim::economy::view::CargoView>,
    /// Resource-node amounts at the same tick as `curr` (UI-48).
    nodes: Vec<sta_sim::economy::view::NodeView>,
    systems: Vec<sta_sim::combat::damage::SystemView>,
    impulse_caps: Vec<(EntityId, sta_sim::Fixed)>,
    /// Weapons that wait before their next shot, at the same tick as `curr`.
    weapon_waits: Vec<sta_sim::combat::weapons::WeaponWait>,
    /// Who this client's [`CommandQueue`] speaks for.
    player: PlayerId,
    /// Next sequence number for this client's commands.
    seq: u32,
    /// Computer players of this game (`sta_ai`), thinking after every tick.
    controllers: SyncCell<Vec<Box<dyn Controller>>>,
    mission_journal: bool,
    /// Commands the controllers have sent, for the log.
    controller_commands: u64,
    /// The game so far as a replay, when something asked for one (the playtest
    /// capture, TOOL-14): what each tick was given, never read by the sim.
    log: Option<Replay>,
    /// Presentation views when the player lifted the fog or this link is an observer;
    /// `None` otherwise, when they are `prev` and `curr`.
    lifted: Option<(Arc<WorldView>, Arc<WorldView>)>,
    fog_lifted: bool,
    match_fog_lifted: bool,
    /// A read-only client with no player seat. Only presentation views are unrestricted.
    observer: bool,
    pub mcp: Option<SeatControl>,
    /// Commands handed to the router that no tick has taken yet (single player: the router is local).
    /// A save keeps them with the client's state, so a load applies them on the next tick as the
    /// uninterrupted game would (UI-55).
    in_flight: Vec<Command>,
}

/// What a load gives a link in place of the game it was built with (UI-55, ADR 0010). Used by the
/// save module.
pub struct Restored {
    /// The saved sim, at the saved tick.
    pub sim: sta_sim::Sim,
    /// The journal from tick 0 to the saved tick; the link goes on logging into it.
    pub replay: Replay,
    /// The computer players, restored.
    pub controllers: Vec<Box<dyn Controller>>,
    /// Commands that were on their way to the next tick when the game was saved, in submission order.
    pub in_flight: Vec<Command>,
    /// The link's next command number at the save (one counter for player and sandbox commands).
    pub next_seq: u32,
}

impl SimLink {
    pub fn new(source: Box<dyn WorldSource>, router: Box<dyn CommandRouter>, player: PlayerId) -> SimLink {
        let view = source.view();
        let production = source.production_view();
        let cargo = source.cargo_view();
        let nodes = source.node_view();
        let systems = source.system_view();
        let impulse_caps = source.impulse_caps();
        let weapon_waits = source.weapon_waits();
        SimLink { game: next_game(), source: SyncCell::new(source), router: SyncCell::new(router), prev: view.clone(), curr: view, production, cargo, nodes, systems, impulse_caps, weapon_waits, player, seq: 0, controllers: SyncCell::new(Vec::new()), mission_journal: false, controller_commands: 0, log: None, lifted: None, fog_lifted: false, match_fog_lifted: false, observer: false, mcp: None, in_flight: Vec::new() }
    }

    /// A number for the game this link runs, unique in the process: client state kept per game (the station
    /// copies, #2244) starts again when it changes (a new match, a loaded save, an editor checkpoint).
    pub fn game(&self) -> u64 {
        self.game
    }

    /// Commands submitted and not yet taken by a tick, in submission order (UI-55: a save keeps them).
    pub fn in_flight(&self) -> &[Command] {
        &self.in_flight
    }

    /// The computer players, for a save to ask each for its record.
    pub fn controller_refs(&mut self) -> &[Box<dyn Controller>] {
        self.controllers.get().as_slice()
    }

    /// The next command number: one counter for the player's and the sandbox's commands (a save stores it).
    pub fn next_seq(&self) -> u32 {
        self.seq
    }

    /// Replaces the game this link runs with a saved one (UI-55), as the editor's undo swaps the source:
    /// the views are made again, the journal continues the saved one, the command counter is the saved
    /// one and the in-flight commands go to a new router in their order. The controllers do not think:
    /// a save is taken after they thought about the last step, and their commands are in flight.
    pub fn restore(&mut self, r: Restored) {
        let Restored { sim, replay, controllers, in_flight, next_seq } = r;
        *self.source.get() = Box::new(sim);
        self.game = next_game();
        *self.router.get() = Box::new(sta_sim::command::LocalRouter::new());
        self.seq = next_seq;
        self.in_flight.clear();
        for c in in_flight {
            self.in_flight.push(c.clone());
            self.router.get().submit(c);
        }
        self.controllers = SyncCell::new(controllers);
        self.refresh_views();
        self.log = Some(replay);
    }

    pub fn with_mcp_seat(mut self, player: PlayerId, bounds: (sta_sim::Vec3, sta_sim::Vec3)) -> Self {
        self.mcp = Some(SeatControl::new(player, bounds));
        self
    }

    fn mcp_controls(&self, player: PlayerId) -> bool {
        self.mcp.as_ref().is_some_and(|seat| seat.player == player && seat.claimed())
    }

    pub fn can_edit_placements(&mut self) -> bool {
        !self.observer && self.source.get().supports_placement_edits()
    }

    pub fn edit_placement(&mut self, edit: sta_sim::source::PlacementEdit) -> Option<EntityId> {
        let id = self.source.get().edit_placement(edit)?;
        self.refresh_editor_views();
        Some(id)
    }

    /// An editor undo/redo checkpoint was taken from this paused local world.
    pub fn restore_editor_snapshot(&mut self, bytes: &[u8], db: Arc<ContentDb>) -> Result<(), sta_sim::snapshot::SnapshotError> {
        let sim = sta_sim::Sim::from_snapshot(bytes, Some(db))?;
        *self.source.get() = Box::new(sim);
        self.game = next_game();
        self.refresh_editor_views();
        Ok(())
    }

    fn refresh_editor_views(&mut self) {
        self.refresh_views();
        // A command replay cannot represent a placement edit between ticks.
        self.log = None;
        self.refresh_lifted();
    }

    fn refresh_views(&mut self) {
        let source = self.source.get();
        self.curr = source.view();
        self.prev = self.curr.clone();
        self.production = source.production_view();
        self.cargo = source.cargo_view();
        self.nodes = source.node_view();
        self.systems = source.system_view();
        self.impulse_caps = source.impulse_caps();
        self.weapon_waits = source.weapon_waits();
        self.refresh_lifted();
    }

    /// Write the initial digest into a new replay and journal future orders and digests.
    pub fn with_replay(mut self, mut replay: Replay) -> SimLink {
        replay.digests.push((self.curr.tick, self.curr.digest));
        replay.end_tick = self.curr.tick;
        self.log = Some(replay);
        self
    }

    /// The replay of the game so far, if the link is logging one.
    pub fn replay(&self) -> Option<&Replay> {
        self.log.as_ref()
    }

    /// The source's snapshot at the current tick, if it can make one.
    pub fn snapshot(&mut self) -> Option<Vec<u8>> {
        self.source.get().snapshot()
    }

    /// Seat computer players: each reads the new view and the tick's events
    /// after every tick and its commands go to the router like a player's
    /// (D3: controllers run on the host and are never rerun by replays).
    pub fn with_controllers(mut self, controllers: Vec<Box<dyn Controller>>) -> SimLink {
        self.controllers = SyncCell::new(controllers);
        self
    }

    pub fn with_mission_journal(mut self, mission: bool) -> Self {
        self.mission_journal = mission;
        self
    }

    /// Present the whole world without taking a player seat or sending client commands.
    /// Controllers still read the simulation's real view and submit their own commands.
    pub fn with_observer(mut self) -> SimLink {
        self.observer = true;
        self.refresh_lifted();
        self
    }

    pub fn is_observer(&self) -> bool {
        self.observer
    }

    /// How many controllers run.
    pub fn controllers(&mut self) -> usize {
        self.controllers.get().len()
    }

    /// The path debug picture of `ids` (and the planner's obstacles when `map`) for the F11
    /// overlay, worked out without changing the game; `None` for a source with no planner.
    pub fn path_debug(&mut self, ids: &[EntityId], map: bool) -> Option<sta_sim::path_debug::PathDebug> {
        self.source.get().path_debug(ids, map)
    }

    /// The view before the last tick, as the client draws it (every unit shown while the fog is lifted).
    pub fn prev(&self) -> &Arc<WorldView> {
        self.lifted.as_ref().map_or(&self.prev, |l| &l.0)
    }

    /// The view after the last tick, as the client draws it (every unit shown while the fog is lifted).
    pub fn curr(&self) -> &Arc<WorldView> {
        self.lifted.as_ref().map_or(&self.curr, |l| &l.1)
    }

    /// The sim's own view after the last tick, whatever the client shows: what captures, replays and
    /// anything that must not depend on a cheat read.
    pub fn real_curr(&self) -> &Arc<WorldView> {
        &self.curr
    }

    /// The craft's warp phase in the sim's own view (`real_curr`), when it has one: `true` while
    /// entering or at warp, `false` while dropping out. A view without warp rows (a recorded or
    /// fed view) leaves motion classification to the view's speed.
    pub fn warp_phase(&self, id: EntityId) -> Option<bool> {
        self.curr.warp_of(id).map(|row| row.phase != sta_sim::view::WarpPhase::Leaving)
    }

    /// The weapons of `id` that wait before their next shot.
    pub fn weapon_waits(&self, id: EntityId) -> impl Iterator<Item = &sta_sim::combat::weapons::WeaponWait> {
        self.weapon_waits.iter().filter(move |wait| wait.unit == id)
    }

    /// The source's live impulse cap, including ship upgrades and overrides.
    pub fn impulse_cap(&self, id: EntityId) -> Option<sta_sim::Fixed> {
        self.impulse_caps.binary_search_by_key(&id, |row| row.0).ok().map(|i| self.impulse_caps[i].1)
    }

    /// Queue/site metadata at the same simulation tick as `curr`.
    pub fn production(&self) -> &[sta_sim::production::view::ProductionView] {
        &self.production
    }

    /// Economy cargo metadata at the same simulation tick as `curr`.
    pub fn cargo(&self) -> &[sta_sim::economy::view::CargoView] {
        &self.cargo
    }

    /// Resource-node amounts at the same simulation tick as `curr` (UI-48).
    pub fn nodes(&self) -> &[sta_sim::economy::view::NodeView] {
        &self.nodes
    }

    /// Damaged or switched-off systems (UI-48 system icons), refreshed each tick.
    pub fn systems(&self) -> &[sta_sim::combat::damage::SystemView] {
        &self.systems
    }

    /// UI-46 (presentation only): show every unit to the local player while `lifted`. The shown views
    /// are copies of the sim's with every player's visibility list made complete; the sim's views, the
    /// controllers, the replay log, the snapshot and the digest are never given them.
    pub fn set_fog_lifted(&mut self, lifted: bool) {
        self.fog_lifted = lifted;
        self.refresh_lifted();
    }

    pub fn fog_lifted(&self) -> bool {
        self.fog_lifted
    }

    pub fn with_match_fog_lifted(mut self, lifted: bool) -> Self {
        self.match_fog_lifted = lifted;
        if lifted {
            self.refresh_lifted();
        }
        self
    }

    fn refresh_lifted(&mut self) {
        self.lifted = (self.observer || self.fog_lifted || self.match_fog_lifted).then(|| (self.presentation_view(&self.prev), self.presentation_view(&self.curr)));
    }

    fn presentation_view(&self, view: &Arc<WorldView>) -> Arc<WorldView> {
        if !self.observer {
            return all_seen(view);
        }
        if view.visibility.is_empty() {
            return view.clone();
        }
        let mut shown = (**view).clone();
        shown.visibility.clear();
        Arc::new(shown)
    }

    pub fn player(&self) -> PlayerId {
        self.player
    }

    /// Stamp a command as this client's next and hand it to the router.
    pub fn submit(&mut self, kind: CommandKind) {
        if self.observer || self.mcp_controls(self.player) {
            return;
        }
        self.submit_local(kind);
    }

    /// The player's speed choice: a write of the session's game-speed setting
    /// (`CommandKind::GameSpeed`), the one a mission script writes too, the last writer winning.
    /// An observer of a local match chooses the pace as well.
    pub fn submit_game_speed(&mut self, setting: u16) {
        self.submit_local(CommandKind::GameSpeed(setting));
        if let Some(seat) = self.mcp.as_mut().filter(|seat| seat.player == self.player) {
            seat.reserve_setup_sequence(self.seq);
        }
    }

    pub fn submit_mission_reply(&mut self, reply: sta_sim::present::MissionReply) {
        if !self.observer {
            self.submit_local(CommandKind::MissionReply(reply));
        }
    }

    fn submit_local(&mut self, kind: CommandKind) {
        let cmd = Command { player: self.player, seq: self.seq, kind };
        self.seq += 1;
        self.in_flight.push(cmd.clone());
        self.router.get().submit(cmd);
    }

    /// UI-47: already-authorized local sandbox input. Only the single-player cheat dispatcher
    /// calls this; a normal player's `submit` keeps that player's identity and cannot edit.
    /// BENCH has its own reserved identity, separate from the mission's SCRIPT sequence.
    /// The router and replay log see these requests exactly like any existing bench command.
    pub fn submit_sandbox(&mut self, kind: CommandKind) {
        if self.observer {
            return;
        }
        let cmd = Command { player: PlayerId::BENCH, seq: self.seq, kind };
        self.seq += 1;
        self.in_flight.push(cmd.clone());
        self.router.get().submit(cmd);
    }

    /// Where to draw `id` at `alpha` between the last two ticks: map-space
    /// position and XZ heading, as floats for rendering. `None` once gone.
    pub fn interpolate(&self, id: EntityId, alpha: f32) -> Option<([f32; 3], [f32; 2])> {
        let now = self.curr.unit(id)?;
        // Snap between linked gates or from off-map holding into an exit spline.
        let moved_gate = self.curr.transit(id).is_some_and(|current| match self.prev.transit(id) {
            Some(previous) => previous.gate != current.gate,
            None => self.prev.unit(id).is_some_and(|unit| !selectable(unit)),
        });
        let then = self.prev.unit(id).filter(|_| !moved_gate).unwrap_or(now);
        let pos = Vec3::from(then.pos.to_f32()).lerp(Vec3::from(now.pos.to_f32()), alpha);
        let h = |u: &sta_sim::UnitView| Vec2::new(u.heading.0.to_f32(), u.heading.1.to_f32());
        let heading = h(then).lerp(h(now), alpha).normalize_or(h(now));
        Some((pos.to_array(), heading.to_array()))
    }

    /// The bench's frame path steps its own sim: it hands each new view in here,
    /// so effects and units read it as they read a link's. A caller that builds the
    /// new view from the old one starts from [`SimLink::real_curr`], never `curr()`
    /// (which shows every unit while the fog is lifted, UI-46).
    pub fn feed(&mut self, view: Arc<WorldView>) {
        self.feed_with_production(view, Vec::new());
    }

    /// A bench owning the source can hand in both immutable views together.
    pub fn feed_with_production(&mut self, view: Arc<WorldView>, production: Vec<sta_sim::production::view::ProductionView>) {
        self.feed_with_production_and_cargo(view, production, Vec::new());
    }

    /// A bench owning the source can supply its actual production and economy
    /// metadata alongside the view from the same tick.
    pub fn feed_with_production_and_cargo(&mut self, view: Arc<WorldView>, production: Vec<sta_sim::production::view::ProductionView>, cargo: Vec<sta_sim::economy::view::CargoView>) {
        self.prev = std::mem::replace(&mut self.curr, view);
        self.production = production;
        self.cargo = cargo;
        self.impulse_caps.clear();
        self.weapon_waits.clear();
        self.refresh_lifted();
    }

    /// Run one tick if the router has its commands; `None` on a stall.
    pub fn tick(&mut self) -> Option<Vec<SimEvent>> {
        self.tick_traced(None)
    }

    fn tick_traced(&mut self, mut trace: Option<&mut radar_trace::Trace>) -> Option<Vec<SimEvent>> {
        let mut batch = self.router.get().take_ready(self.curr.tick + 1)?;
        self.in_flight.clear();
        let submitted = self.mcp.as_mut().map(|seat| seat.merge_orders(&mut batch)).unwrap_or_default();
        let before = self.curr.tick;
        if let Some(trace) = trace.as_deref_mut() {
            trace.commands(self, &batch);
        }
        let out = self.source.get().step(&batch);
        if let Some(trace) = trace {
            trace.observe(&self.curr, &out.view, &out.events);
        }
        if let Some(seat) = &mut self.mcp {
            seat.record_results(out.view.tick, submitted, &out.events);
        }
        self.production = self.source.get().production_view();
        self.cargo = self.source.get().cargo_view();
        self.nodes = self.source.get().node_view();
        self.systems = self.source.get().system_view();
        self.impulse_caps = self.source.get().impulse_caps();
        self.weapon_waits = self.source.get().weapon_waits();
        if let Some(log) = &mut self.log {
            let interval = if self.mission_journal { 1 } else { DEFAULT_DIGEST_EVERY };
            log.log_step(before, &batch, out.view.tick, out.view.digest, interval);
        }
        // While lifted, the new shown `prev` is the old shown `curr`: no second copy.
        let old_shown = self.lifted.take().map(|l| l.1);
        self.prev = std::mem::replace(&mut self.curr, out.view);
        self.lifted = (self.observer || self.fog_lifted || self.match_fog_lifted).then(|| (old_shown.unwrap_or_else(|| self.presentation_view(&self.prev)), self.presentation_view(&self.curr)));
        let mut cmds = Vec::new();
        for c in self.controllers.get().iter_mut() {
            c.think(&self.curr, &out.events, &mut cmds);
        }
        for cmd in cmds {
            if self.mcp_controls(cmd.player) {
                continue;
            }
            self.controller_commands += 1;
            if self.controller_commands == 1 || self.controller_commands.is_multiple_of(50) {
                info!("ai: command {} at tick {}: seat {} {:?}", self.controller_commands, self.curr.tick, cmd.player.0, cmd.kind);
            }
            self.in_flight.push(cmd.clone());
            self.router.get().submit(cmd);
        }
        Some(out.events)
    }
}

/// A copy of `view` in which every player sees every unit. A view without visibility data already
/// shows everything and is returned as it is.
pub fn all_seen(view: &Arc<WorldView>) -> Arc<WorldView> {
    if view.visibility.is_empty() {
        return view.clone();
    }
    let ids: Vec<EntityId> = view.units.iter().map(|u| u.id).collect();
    let mut v = (**view).clone();
    for (_, seen) in &mut v.visibility {
        seen.clone_from(&ids);
    }
    Arc::new(v)
}

/// The ids of units a mission script removed with a removal call (`Entity.remove`) whose `Destroyed`
/// the client has not met yet. Rule: a scripted removal shows no death effect (inferred from the stock
/// openings showing none; not measured). Fed by the mission's controller after each think, read by
/// [`step_sim`], which drops the matching `Destroyed` events. Calls that explode a unit on purpose,
/// damage and hull edits are not listed. Armada I and II removal calls map to the same sim edit but
/// are left out until their documentation says the original removes silently.
#[derive(Resource, Clone, Default)]
pub struct ScriptRemovals(std::sync::Arc<std::sync::Mutex<std::collections::BTreeSet<EntityId>>>);

impl ScriptRemovals {
    /// Ids the script has just removed.
    pub fn add(&self, ids: impl IntoIterator<Item = EntityId>) {
        self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner).extend(ids);
    }

    /// Whether `id` was a scripted removal; the entry is spent (ids are not reused within a sim).
    pub fn take(&self, id: EntityId) -> bool {
        self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner).remove(&id)
    }
}

/// A mission or match starting or ending: the list belonged to the last sim, whose ids the next one reuses.
fn forget_removals(mut commands: Commands) {
    commands.remove_resource::<ScriptRemovals>();
}

/// Marks a link the bench feeds itself: `step_sim` leaves it alone.
#[derive(Resource)]
pub struct BenchDriven;

/// A launched mission's sim waits for the game to be shown: its tick 0 and the script's opening
/// ticks ([`crate::clock::OPENING_TICKS`]) are the first in-game frame, whatever the load took. Inserted when the mission is
/// started, removed on entering `InGame` (or back at the front end). Menu scene, skirmish and
/// multiplayer links never get it.
#[derive(Resource)]
pub struct SimHeld;

/// Links a render-side entity to the sim entity it shows.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SimEntity(pub EntityId);

/// Render-side entity per sim entity, for whoever spawns them (RND-02).
#[derive(Resource, Debug, Default)]
pub struct SimEntities(pub BTreeMap<EntityId, Entity>);

/// A sim event, sent after the tick that produced it.
#[derive(Message, Debug, Clone)]
pub struct SimMsg(pub SimEvent);

/// What the listener could hear immediately before removal. A frame may
/// advance several ticks, so the final pair of views can both lack the unit.
/// Keep only the removal samples for this frame, never entire world views.
#[derive(Resource, Default)]
pub struct DeathSounds(pub std::collections::HashMap<EntityId, DeathSample>);

/// Where and how a unit was seen last. Written by `step_sim`, into [`DeathSounds`].
pub struct DeathSample {
    pub pos: SimVec3,
    pub def: sta_sim::ContentKey,
    pub visible: bool,
    pub cloaked: bool,
}

impl DeathSounds {
    fn record(&mut self, before: &WorldView, events: &[SimEvent], content: Option<&sta_content::ContentDb>, local: Option<PlayerId>) {
        for event in events {
            let SimEvent::Destroyed { id, .. } = event else { continue };
            let Some(unit) = before.unit(*id) else { continue };
            // Same ascending player and unit lists as WorldView::visible_to,
            // without constructing a list of every visible unit per casualty.
            // An own object is heard wherever it is, but not one with `clearsFog = 0` the player does not see
            // (`audio::sfx::Sight`).
            let own_is_seen = content.and_then(|db| db.unit(unit.def)).is_none_or(|def| def.clears_fog);
            let visible = local.is_none_or(|p| p == unit.owner && own_is_seen || before.visibility.is_empty()
                || before.visibility.binary_search_by_key(&p, |v| v.0).is_ok_and(|i| before.visibility[i].1.binary_search(id).is_ok()));
            self.0.insert(*id, DeathSample {
                pos: unit.pos,
                def: unit.def,
                visible,
                cloaked: unit.flags.contains(sta_sim::view::UnitFlags::CLOAKED),
            });
        }
    }
}

/// Each rendered hit needs the struck facing from the tick that emitted it.
/// IDs distinguish repeated hits on the same target in one render frame.
/// Keep just the answer, never a history of world views or simulation state.
#[derive(Resource, Default)]
pub struct HitShields(Vec<(MessageId<SimMsg>, bool)>);

impl HitShields {
    fn publish(
        &mut self,
        events: Vec<SimEvent>,
        view: &WorldView,
        db: Option<&sta_content::ContentDb>,
        messages: &mut Messages<SimMsg>,
    ) {
        // The view holds each pool after all of the tick's hits, so the pool right after a hit is the view's plus
        // what the later hits of the tick took from it (read from the sim's order). Walked backwards, one pool at a
        // time. The recharge runs before the damage; a yard's or a repair beam's refill runs after it and is not
        // taken out, so a craft under repair can read its shields as up after a hit that emptied them (INTERIM,
        // docs/todo/odf-roots-shield-fx.md).
        let directional = |target: EntityId| db.and_then(|db| view.unit(target).and_then(|u| db.unit(u.def)).map(|d| db.unit_features(d).directional_shields)).unwrap_or(false);
        let mut later: Vec<(EntityId, u8, sta_sim::Fixed)> = Vec::new();
        let mut raised = vec![None; events.len()];
        for (i, event) in events.iter().enumerate().rev() {
            if let SimEvent::Hit { target, facing, shield, .. } = event {
                let pool = if directional(*target) { *facing } else { 0 };
                let taken = later.iter().filter(|(t, p, _)| t == target && *p == pool).fold(sta_sim::Fixed::ZERO, |a, l| a + l.2);
                raised[i] = Some(Self::raised_after(db, view.unit(*target), *facing, taken));
                later.push((*target, pool, *shield));
            }
        }
        for (event, raised) in events.into_iter().zip(raised) {
            let id = messages.write(SimMsg(event));
            if let Some(raised) = raised {
                self.0.push((id, raised));
            }
        }
    }

    /// [`Self::raised`] for a pool that held `taken` more right after the hit than the view shows.
    fn raised_after(db: Option<&sta_content::ContentDb>, unit: Option<&sta_sim::UnitView>, facing: u8, taken: sta_sim::Fixed) -> bool {
        unit.is_some_and(|u| {
            u.shields.get(usize::from(facing)).is_some_and(|s| s[0] + taken > sta_sim::Fixed::ZERO)
                || db.is_some_and(|db| db.unit(u.def).is_some_and(|d| d.hit_effects_see_full_shields(db.profile())))
        })
    }

    /// Whether the hit's impact counts the target's shields as up: the hit side's shields above zero after the
    /// hit, or a Roots class whose hit effects see full shields
    /// ([`sta_content::UnitDef::hit_effects_see_full_shields`]).
    pub fn raised(db: Option<&sta_content::ContentDb>, unit: Option<&sta_sim::UnitView>, facing: u8) -> bool {
        unit.is_some_and(|u| {
            u.shields.get(usize::from(facing)).is_some_and(|s| s[0] > sta_sim::Fixed::ZERO)
                || db.is_some_and(|db| db.unit(u.def).is_some_and(|d| d.hit_effects_see_full_shields(db.profile())))
        })
    }

    pub fn get(&self, id: MessageId<SimMsg>) -> Option<bool> {
        // Messages are published in ascending ID order.
        self.0
            .binary_search_by_key(&id, |entry| entry.0)
            .ok()
            .map(|index| self.0[index].1)
    }
}

/// What kind of order input just gave; for voice acks, which play on input,
/// not on the tick. Grouped as the original engines' order handler picks a unit voice topic
/// (`audio::voices::topic_for_order`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum OrderKind {
    Move,
    Stop,
    Attack,
    Build,
    Formation,
    /// A special-weapon order: the unit's special slot it uses, and whether it asks for the weapon to go on whatever
    /// the button shows: it names a target (a unit or a point), or Shift is held. A press of a lit button without
    /// either switches the weapon off.
    Special { slot: u8, activate: bool },
    Cloak,
    Mine,
    /// Go to a yard for repair.
    Repair,
    /// A repair order naming a target. A repair ship may be helping another
    /// craft rather than requesting service at a yard.
    RepairAt(EntityId),
    /// Priority repair (the super-repair order).
    PriorityRepair,
    /// Beam crew over (not the attack-then-beam transport, which is [`OrderKind::Attack`]).
    Transport,
    Alert(sta_sim::command::AlertState),
    Decommission,
    Recrew,
    /// Orders the engines answer with `eventAcknowledge`: search and destroy, autonomy, colonize.
    Acknowledge,
    /// A click no selected unit can carry out: no command went to the sim.
    Refused,
}

impl OrderKind {
    /// `None` for orders no unit voice answers.
    pub fn of(order: &Order) -> Option<OrderKind> {
        Some(match order {
            // The move-type commands (go, warp, guard, scout, patrol) say the same topic.
            Order::Move { .. } | Order::MoveWarp { .. } | Order::Guard { .. } | Order::Scout { .. } | Order::Patrol { .. } => OrderKind::Move,
            Order::Stop { .. } | Order::StopKeepingQueue { .. } | Order::StandDown { .. } => OrderKind::Stop,
            // An attack at a point answers as an attack on a unit (the same command and voice topic in Armada II,
            // read from the executable, static).
            Order::Attack { .. } | Order::AttackPoint { .. } | Order::AttackAny { .. } | Order::TacticalAttack { .. } | Order::TacticalAttackPoint { .. } => OrderKind::Attack,
            Order::Transport { attack: true, .. } => OrderKind::Attack,
            Order::Transport { attack: false, .. } => OrderKind::Transport,
            Order::Build { .. } | Order::BuildFacing { .. } => OrderKind::Build,
            Order::Formation { .. } => OrderKind::Formation,
            Order::Special { slot, target, .. } | Order::A1SpecialAttack { slot, target, .. } => {
                OrderKind::Special { slot: *slot, activate: *target != sta_sim::command::Target::None }
            }
            Order::Cloak { .. } => OrderKind::Cloak,
            Order::Mine { .. } => OrderKind::Mine,
            Order::Repair {
                yard: Some(target), ..
            } => OrderKind::RepairAt(*target),
            Order::Repair { yard: None, .. } => OrderKind::Repair,
            Order::PriorityRepair { .. } => OrderKind::PriorityRepair,
            Order::Alert { level, .. } => OrderKind::Alert(*level),
            Order::Decommission { .. } => OrderKind::Decommission,
            Order::Recrew { .. } => OrderKind::Recrew,
            Order::SearchAndDestroy { .. } | Order::Autonomy { .. } | Order::Colonize { .. } => OrderKind::Acknowledge,
            _ => return None,
        })
    }

    /// Where a move-type order sends the units, for the Fleet Operations flee line.
    pub fn destination(order: &Order) -> Option<SimVec3> {
        match order {
            Order::Move { to, .. } | Order::MoveWarp { to, .. } => Some(*to),
            _ => None,
        }
    }
}

/// Input gave an order (sent by input when it queues the command).
#[derive(Message, Debug, Clone)]
pub struct OrderIssued {
    pub units: Vec<EntityId>,
    pub kind: OrderKind,
    /// A move's destination ([`OrderKind::destination`]).
    pub to: Option<SimVec3>,
}

/// A click of an armed command the object under the cursor refused; no order was given.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct OrderRefused(pub OrderKind);

/// The selection changed (sent by input).
#[derive(Message, Debug, Clone, Default)]
pub struct SelectionChanged;

/// Commands from this client's input, waiting for the link to stamp them
/// with the player and a sequence number.
#[derive(Resource, Debug, Default)]
pub struct CommandQueue(pub Vec<CommandKind>);

/// The selected sim entities, in selection order.
#[derive(Resource, Debug, Default, Clone, PartialEq, Eq)]
pub struct Selection(pub Vec<EntityId>);

/// The content database of the running game.
#[derive(Resource, Clone)]
pub struct ContentRes(pub Arc<ContentDb>);

// S8 keeps its public types and queues. Only this adapter needs to know
// how the client delivers the requests to the mixer.
pub use crate::engine::audio::{Bus, EventMarker, EventShow, EventShown, FadeScriptSound, ImpactCue, PlayScriptSound, PlaySound, SoundSource, StopScriptSound, StopSounds};

impl Message for PlaySound {}
impl Message for EventShown {}
impl Message for PlayScriptSound {}
impl Message for StopScriptSound {}
impl Message for FadeScriptSound {}
impl Message for StopSounds {}

/// Steps the sim from the animation clock. Does nothing until a [`SimLink`]
/// resource exists.
/// The next [`SimLink::game`] number.
fn next_game() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// Steps the simulation and hands its views and events to the client.
pub struct SimLinkPlugin;

impl Plugin for SimLinkPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<SimMsg>()
            .add_message::<OrderIssued>()
            .add_message::<OrderRefused>()
            .add_message::<SelectionChanged>()
            .add_message::<PlaySound>()
            .add_message::<StopSounds>()
            .add_message::<PlayScriptSound>()
            .add_message::<StopScriptSound>()
            .add_message::<FadeScriptSound>()
            .init_resource::<HitShields>()
            .init_resource::<DeathSounds>()
            .init_resource::<AnimClock>()
            .init_resource::<CommandQueue>()
            .init_resource::<Selection>()
            .init_resource::<SimEntities>()
            .add_systems(OnEnter(crate::app::AppState::Loading), forget_removals)
            .add_systems(OnExit(crate::app::AppState::InGame), forget_removals)
            .add_systems(Update, drop_unselectable_from_selection.in_set(GameSet::Interpolate).run_if(resource_exists::<SimLink>))
            .add_systems(Update, step_sim.in_set(GameSet::SimLink).run_if(resource_exists::<SimLink>).run_if(not(resource_exists::<BenchDriven>)).run_if(not(resource_exists::<SimHeld>)).run_if(play_mode).in_set(StepSim));
    }
}

/// The set of [`step_sim`] alone: whoever makes the match wait (the briefing) gives it a run condition.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct StepSim;

/// The ticks this frame ran, for a reader that follows the game tick by tick (the admiral's log). Kept only
/// where such a reader inserted it. Written by `step_sim`; the reader runs after [`StepSim`] and empties it.
#[derive(Resource, Default)]
pub struct SteppedTicks(pub Vec<SteppedTick>);

/// One tick: the views on both sides of it and its events. Written by `step_sim`.
pub struct SteppedTick {
    pub before: Arc<WorldView>,
    pub after: Arc<WorldView>,
    /// Every event of the tick, scripted removals included.
    pub events: Vec<SimEvent>,
}

/// The ticks' record, the content and the scripted camera, which `step_sim` reads when present.
type StepExtras<'w> = (Option<ResMut<'w, SteppedTicks>>, Option<Res<'w, ContentRes>>, Option<Res<'w, CinematicCamera>>);

#[allow(clippy::too_many_arguments)] // Bevy injects these system parameters.
fn step_sim(
    mut trace: Option<ResMut<radar_trace::Trace>>,
    time: Res<Time<Real>>,
    mut clock: ResMut<AnimClock>,
    mut link: ResMut<SimLink>,
    mut queue: ResMut<CommandQueue>,
    mut out: ResMut<Messages<SimMsg>>,
    mut hit_shields: ResMut<HitShields>,
    mut deaths: ResMut<DeathSounds>,
    local: Option<Res<LocalPlayer>>,
    mut selection: ResMut<Selection>,
    mut selection_changed: MessageWriter<SelectionChanged>,
    mut groups: Option<ResMut<ControlGroups>>,
    removals: Option<Res<ScriptRemovals>>,
    (mut stepped, content, cinematic): StepExtras<'_>,
) {
    for kind in queue.0.drain(..) {
        link.submit(kind);
    }
    hit_shields.0.clear();
    deaths.0.clear();
    let due = clock.begin_frame(time.delta_secs_f64());
    for _ in 0..due {
        // A stall (lockstep waiting for a peer) holds anim time at alpha 1.
        let result = match trace.as_deref_mut() {
            Some(trace) => link.tick_traced(Some(trace)),
            None => link.tick(),
        };
        let Some(mut events) = result else { break };
        clock.ticked();
        if let Some(stepped) = &mut stepped {
            stepped.0.push(SteppedTick { before: link.prev.clone(), after: link.curr.clone(), events: events.clone() });
        }
        // A unit the script removed with a removal call raises no death effect, sound, notice or
        // music weight, at any tick of the mission (the script itself still sees the event). A
        // destruction the script causes on purpose, or any other kill, is delivered as it is.
        if let Some(r) = &removals {
            events.retain(|e| !matches!(e, SimEvent::Destroyed { id, .. } if r.take(*id)));
        }
        let remapped = remap_replaced_selection(&mut selection, &events, link.real_curr(), link.player());
        let selected = apply_replacement_select(&mut selection, groups.as_mut().map(|g| g.reborrow()), &events, link.real_curr(), link.player());
        if remapped || selected {
            selection_changed.write(SelectionChanged);
        }
        deaths.record(link.prev(), &events, content.as_deref().map(|c| &*c.0), local.as_deref().and_then(|l| l.0));
        hit_shields.publish(events, link.real_curr(), content.as_deref().map(|c| &*c.0), &mut out);
    }
    // The session's game speed is lockstep state (a script's and the player's writes alike);
    // every peer paces its clock by it, so every peer's turns run at the same wall pace. A
    // cineractive runs at real time whatever the setting. Whether one runs is the client's
    // cinematic camera, which follows the sim's presentation events but is also released by the
    // host's own `CineractiveReleased` reply: peers may pace differently for a few frames around
    // a cineractive's start or end. Pacing only, never sim state: lockstep stalls the faster
    // peer, nothing desyncs.
    if let Some(content) = &content {
        let speed = content.0.rules().game_speed(content.0.profile());
        let cineractive = cinematic.is_some_and(|cam| cam.locked);
        clock.set_game_speed(crate::clock::wall_pace(link.real_curr().attrs.game_speed, speed, cineractive));
    }
    clock.end_frame();
}

/// A unit that becomes unselectable leaves the local selection. A unit in its
/// dying phase also leaves the control groups.
///
/// Grades: a selected unit leaves the local selection when it starts to die (read from the executable, static;
/// measured once: the selected craft is deselected on the tick its hull reaches zero). INTERIM, STA64's own
/// guard and not measured: a unit that is picked again while the phase lasts goes again, and a control group
/// keeps no dying member (the original's handling of both is not read). With the switch off no unit is ever
/// flagged dying, so nothing here runs on any other profile.
///
/// An own unit that is the whole selection leaves it too when the player no longer sees it, which only an object with
/// `clearsFog = 0` can come to; one of several stays (Fleet Operations hooks and executable, static).
///
/// In the Armada II family any other object that is the whole selection, an enemy's or a neutral one such as a planet,
/// leaves it as well when it goes out of the player's sight: the engine asks this of every game object ([`lost_from_sight_leaves`]); without a local player, or with the fog lifted, everything is seen.
///
/// No `SelectionChanged` is sent: its reader plays the first selected unit's select voice, which a death must
/// not trigger. The interface follows the `Selection` resource itself.
///
/// Contract: it runs in [`GameSet::Interpolate`], after the sim step and before every reader in `Render`, `Ui`
/// and `Audio`, so a pick made earlier in the same frame is gone before anything is drawn or heard from it
/// (declared gap: the pick paths in `input/` do not test the flag themselves, and the orders they issue in that
/// frame name a dying unit, which the sim refuses). The test `the_prune_runs_after_the_input_and_before_the_interface`
/// pins the placement.
fn drop_unselectable_from_selection(
    link: Res<SimLink>,
    content: Option<Res<ContentRes>>,
    local: Option<Res<LocalPlayer>>,
    mut selection: ResMut<Selection>,
    groups: Option<ResMut<ControlGroups>>,
) {
    let view = link.curr();
    // Touch a resource mutably only when something goes: change detection of the selection must stay quiet.
    let unavailable = |id| view.unit(id).is_some_and(|unit| !selectable(unit));
    if selection.0.iter().copied().any(unavailable) {
        selection.0.retain(|id| !unavailable(*id));
    }
    if let [id] = selection.0[..]
        && (own_unseen(view, content.as_deref().map(|c| &*c.0), link.player(), id)
            || content.as_deref().is_some_and(|c| lost_from_sight_leaves(c.0.profile()))
                && view.unit(id).is_some_and(|u| u.owner != link.player())
                && !target_seen(view, local.and_then(|l| l.0), id))
    {
        selection.0.clear();
    }
    if let Some(mut groups) = groups
        && groups.groups.iter().flatten().any(|id| is_dying(view, *id))
    {
        for group in &mut groups.groups {
            prune_dying(view, group);
        }
    }
}

/// Whether an object that is not the player's, neutral ones included, selected alone, is deselected when it goes out of the player's sight.
fn lost_from_sight_leaves(profile: Profile) -> bool {
    match profile {
        // Read from the executable, static; the Fleet Operations games run the same code.
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
        // Armada I is not read: kept as it was. Native is STA64's own choice.
        Profile::Sta1Classic | Profile::Native => false,
    }
}

fn is_dying(view: &WorldView, id: EntityId) -> bool {
    view.unit(id).is_some_and(|u| u.flags.contains(sta_sim::view::UnitFlags::DYING))
}

/// Remove from `ids` every unit the view flags as dying.
fn prune_dying(view: &WorldView, ids: &mut Vec<EntityId>) {
    ids.retain(|id| !is_dying(view, *id));
}

/// Whether warp is on offer to the player: the mission switch the view carries, the content's own warp switch
/// (`Rules::warp_enabled`) and the match option (`GameOptions::allow_warp`, shown by the view as
/// `attrs.match_warp_off`, counted only under the profile that offers it) must all allow it: the same three
/// conditions the sim ANDs into every warp decision (`Sim::warp_allowed`). STA64's own rule (#1102): with warp
/// off the client gives no warp cursor and sends no warp move; the sim would not warp such a craft either, so
/// this only keeps the offer honest. A view without content has warp.
pub fn warp_allowed(view: &WorldView, content: Option<&ContentDb>) -> bool {
    view.attrs.mission_switches.allow_warp && !view.attrs.match_warp_off && content.is_none_or(|db| db.rules().warp_enabled())
}

/// Follow replacement events in their emitted order, then validate the final
/// identity. An intermediate replacement can already be gone by this tick's view.
fn remap_replaced_selection(selection: &mut Selection, events: &[SimEvent], view: &WorldView, player: PlayerId) -> bool {
    let mut changed = false;
    for selected in &mut selection.0 {
        let original = *selected;
        let mut next = original;
        for event in events {
            if let SimEvent::Replaced { old, new, select: true } = event
                && *old == next
            {
                next = *new;
            }
        }
        if next != original && view.unit(next).is_some_and(|u| u.owner == player
            && selectable(u)
            && u.hull[0] > sta_sim::Fixed::ZERO)
        {
            *selected = next;
            changed = true;
        }
    }
    changed
}

/// Fleet Operations `selectMode` ([`SimEvent::ReplacementSelect`]; read from the hooks, static):
/// each selectable result goes into the selection in the old object's place when the old one was
/// selected; with `always` the player's own results are added at the end when it was not (INTERIM:
/// whether value 1 selects another player's results is not measured); an old object that is gone
/// leaves the selection. With `group` the first result joins every numbered group of the old
/// object.
fn apply_replacement_select<G: std::ops::DerefMut<Target = ControlGroups>>(
    selection: &mut Selection, mut groups: Option<G>,
    events: &[SimEvent], view: &WorldView, player: PlayerId,
) -> bool {
    let mut changed = false;
    for event in events {
        let SimEvent::ReplacementSelect { old, results, always, group } = event else { continue };
        let pickable = |id: &EntityId| view.unit(*id).is_some_and(|u| u.hull[0] > sta_sim::Fixed::ZERO && selectable(u));
        let ours = |id: &EntityId| pickable(id) && view.unit(*id).is_some_and(|u| u.owner == player);
        let at = selection.0.iter().position(|id| id == old);
        if at.is_some() || *always {
            let picked: Vec<EntityId> = results.iter().copied()
                .filter(|id| if at.is_some() { pickable(id) } else { ours(id) } && !selection.0.contains(id)).collect();
            if !picked.is_empty() {
                let at = at.unwrap_or(selection.0.len());
                selection.0.splice(at..at, picked);
                changed = true;
            }
        }
        if view.unit(*old).is_none() && let Some(gone) = selection.0.iter().position(|id| id == old) {
            selection.0.remove(gone);
            changed = true;
        }
        // Read first and written only on a join, so the resource's change detection stays quiet.
        if *group && let (Some(first), Some(groups)) = (results.first().filter(|id| ours(id)), groups.as_mut())
            && groups.groups.iter().any(|g| g.contains(old) && !g.contains(first))
        {
            for g in groups.groups.iter_mut().filter(|g| g.contains(old) && !g.contains(first)) {
                g.push(*first);
            }
        }
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The death of an own object with `clearsFog = 0` is heard only if the player saw it.
    #[test]
    fn the_death_of_an_own_object_out_of_sight_is_silent_only_with_clears_fog_off() {
        let mut def = sta_content::UnitDef::new("fx_drone", "craft");
        for clears in [true, false] {
            def.clears_fog = clears;
            let db = sta_content::ContentDb::builder().profile(sta_content::Profile::Fo4).unit(def.clone()).build().unwrap();
            let mut sim = Sim::new(1);
            let id = sim.spawn(0, SimVec3::ZERO, (Fixed::ZERO, Fixed::ONE), MoveStats::from_f32(140.0, 100.0, 1.0, 1.0, 1.0));
            let mut view = (*sim.view()).clone();
            view.units[0].def = db.key("fx_drone").unwrap();
            for (seen, heard) in [(vec![], clears), (vec![id], true)] {
                view.visibility = vec![(PlayerId(0), seen)];
                let mut deaths = DeathSounds::default();
                deaths.record(&view, &[SimEvent::Destroyed { id, by: None, cause: sta_sim::Removal::Exploded }], Some(&db), Some(PlayerId(0)));
                assert_eq!(deaths.0[&id].visible, heard, "clearsFog {clears}");
            }
        }
    }

    #[test]
    fn a_fleet_operations_replacement_selects_its_results_where_the_old_one_was() {
        let mut sim = Sim::new(1);
        let spawn = |sim: &mut Sim, owner| sim.spawn(owner, SimVec3::ZERO,
            (Fixed::ZERO, Fixed::ONE), MoveStats::from_f32(140.0, 100.0, 1.0, 1.0, 1.0));
        let (first, other, a, b, gone) = (spawn(&mut sim, 0), spawn(&mut sim, 0), spawn(&mut sim, 0), spawn(&mut sim, 0), EntityId(999));
        let mut view = (*sim.view()).clone();
        for unit in &mut view.units {
            unit.hull = [Fixed::ONE; 2];
        }
        let select = |always, group| [SimEvent::ReplacementSelect { old: gone, results: vec![a, b], always, group }];
        // Value 0: the old one was selected, so are the results, in its place, and the first joins its group.
        let mut selection = Selection(vec![first, gone, other]);
        let mut groups = ControlGroups::default();
        groups.groups[3] = vec![gone];
        assert!(apply_replacement_select(&mut selection, Some(&mut groups), &select(false, true), &view, PlayerId(0)));
        assert_eq!(selection.0, [first, a, b, other]);
        assert_eq!(groups.groups[3], [gone, a]);
        // Value 0, the old one not selected: nothing is selected.
        let mut selection = Selection(vec![first]);
        assert!(!apply_replacement_select(&mut selection, None::<&mut ControlGroups>, &select(false, false), &view, PlayerId(0)));
        assert_eq!(selection.0, [first]);
        // Value 1 selects them anyway.
        assert!(apply_replacement_select(&mut selection, None::<&mut ControlGroups>, &select(true, false), &view, PlayerId(0)));
        assert_eq!(selection.0, [first, a, b]);
    }

    #[test]
    fn a_stop_that_keeps_the_queue_is_answered_as_a_stop() {
        assert_eq!(OrderKind::of(&Order::StopKeepingQueue { units: vec![EntityId(8)] }), Some(OrderKind::Stop));
    }

    #[test]
    fn a_repair_ack_preserves_only_an_explicit_target() {
        let repair = |yard| Order::Repair {
            units: vec![EntityId(8)],
            yard,
        };
        assert_eq!(OrderKind::of(&repair(None)), Some(OrderKind::Repair));
        let target = EntityId(21);
        assert_eq!(
            OrderKind::of(&repair(Some(target))),
            Some(OrderKind::RepairAt(target))
        );
        assert_eq!(OrderKind::destination(&repair(Some(target))), None);
        let priority = Order::PriorityRepair {
            units: vec![EntityId(8)],
            yard: Some(target),
        };
        assert_eq!(OrderKind::of(&priority), Some(OrderKind::PriorityRepair));
    }

    #[test]
    fn repeated_hits_in_one_frame_keep_their_own_ticks_shields() {
        use sta_sim::{ContentKey, Fixed};
        let mut unit = sta_sim::world::Entity::new(
            sta_sim::world::EntityKind::Craft,
            ContentKey::NONE,
            PlayerId(1),
            SimVec3::ZERO,
            (Fixed::ZERO, Fixed::ONE),
            sta_content::MoveStats::default(),
        )
        .view();
        unit.id = EntityId(17);
        unit.shields[2][0] = Fixed::from_int(7);
        let hit = SimEvent::Hit {
            target: unit.id,
            by: EntityId(3),
            weapon: ContentKey::NONE,
            facing: 2,
            shield: Fixed::ONE,
            hull: Fixed::ZERO,
            at: SimVec3::ZERO,
        };
        let mut view = WorldView {
            units: vec![unit],
            ..default()
        };
        let mut samples = HitShields::default();
        let mut messages = Messages::default();
        let mut cursor = messages.get_cursor();
        samples.publish(vec![hit.clone()], &view, None, &mut messages);
        view.tick += 1;
        view.units[0].shields[2][0] = Fixed::ZERO;
        samples.publish(
            vec![SimEvent::Spawned { id: EntityId(4) }, hit.clone()],
            &view,
            None,
            &mut messages,
        );
        view.tick += 1;
        view.units[0].shields[2][0] = Fixed::from_int(2);
        samples.publish(vec![hit], &view, None, &mut messages);
        let levels: Vec<_> = cursor
            .read_with_id(&messages)
            .map(|(_, id)| samples.get(id))
            .collect();
        assert_eq!(levels, [Some(true), None, Some(false), Some(true)]);
    }

    /// The Fleet Operations hooks pick a torpedo's impact explosion right after its own damage: in one tick, the hit
    /// before the one that empties the shields still sees them up. Before: both read the tick's end (down).
    #[test]
    fn each_hit_of_a_tick_reads_the_shields_right_after_itself() {
        use sta_sim::{ContentKey, Fixed};
        let mut unit = sta_sim::world::Entity::new(
            sta_sim::world::EntityKind::Craft,
            ContentKey::NONE,
            PlayerId(1),
            SimVec3::ZERO,
            (Fixed::ZERO, Fixed::ONE),
            sta_content::MoveStats::default(),
        )
        .view();
        unit.id = EntityId(17);
        unit.shields = [[Fixed::ZERO, Fixed::from_int(10)]; 4];
        let hit = |shield: i32, target| SimEvent::Hit {
            target, by: EntityId(3), weapon: ContentKey::NONE, facing: 1,
            shield: Fixed::from_int(shield), hull: Fixed::ZERO, at: SimVec3::ZERO,
        };
        let view = WorldView { units: vec![unit], ..default() };
        let mut samples = HitShields::default();
        let mut messages = Messages::default();
        let mut cursor = messages.get_cursor();
        samples.publish(vec![hit(1, EntityId(17)), hit(5, EntityId(9)), hit(3, EntityId(17))], &view, None, &mut messages);
        let levels: Vec<_> = cursor.read_with_id(&messages).map(|(_, id)| samples.get(id)).collect();
        assert_eq!(levels, [Some(true), Some(false), Some(false)]);
    }

    #[test]
    fn replacement_selection_follows_chain_without_selecting_unselected_units() {
        let mut sim = Sim::new(1);
        let spawn = |sim: &mut Sim, owner| sim.spawn(owner, SimVec3::ZERO,
            (Fixed::ZERO, Fixed::ONE), MoveStats::from_f32(140.0, 100.0, 1.0, 1.0, 1.0));
        let old = spawn(&mut sim, 0);
        let middle = spawn(&mut sim, 0);
        let newest = spawn(&mut sim, 0);
        let other_player = spawn(&mut sim, 1);
        let mut view = (*sim.view()).clone();
        for unit in &mut view.units {
            unit.hull = [Fixed::ONE; 2];
        }
        let mut selection = Selection(vec![old]);
        let chain = [
            SimEvent::Replaced { old, new: middle, select: true },
            SimEvent::Replaced { old: middle, new: newest, select: true },
        ];
        assert!(remap_replaced_selection(&mut selection, &chain, &view, PlayerId(0)));
        assert_eq!(selection.0, [newest]);
        assert!(!remap_replaced_selection(&mut selection, &chain, &view, PlayerId(0)));
        assert_eq!(selection.0, [newest]);
        let mut selection = Selection(vec![old]);
        assert!(!remap_replaced_selection(&mut selection,
            &[SimEvent::Replaced { old, new: other_player, select: true }], &view, PlayerId(0)));
        assert_eq!(selection.0, [old]);
        assert!(!remap_replaced_selection(&mut selection,
            &[SimEvent::Replaced { old, new: middle, select: false }], &view, PlayerId(0)));
        assert_eq!(selection.0, [old]);
    }
    use bevy::ecs::system::RunSystemOnce;
    use bevy::time::TimeUpdateStrategy;
    use sta_sim::command::LocalRouter;
    use sta_sim::{Fixed, MoveStats, Sim};
    use std::time::Duration;

    #[test]
    fn externally_fed_view_drops_cached_live_warp_phase() {
        use sta_sim::view::{WarpPhase, WarpRow};
        struct Phased(Arc<WorldView>);
        impl WorldSource for Phased {
            fn step(&mut self, _: &[Command]) -> sta_sim::view::TickOutput {
                sta_sim::view::TickOutput { view: self.0.clone(), events: Vec::new() }
            }
            fn view(&self) -> Arc<WorldView> { self.0.clone() }
            fn impulse_caps(&self) -> Vec<(EntityId, sta_sim::Fixed)> { vec![(EntityId(7), sta_sim::Fixed::from_int(80))] }
        }
        let row = |phase| WarpRow { id: EntityId(7), phase, ramp_start: 0, ramp_len: 10, stretch: sta_sim::Fixed::from_int(3) };
        let warping = Arc::new(WorldView { warp_rows: vec![row(WarpPhase::Entering)], ..WorldView::default() });
        let mut link = SimLink::new(Box::new(Phased(warping.clone())), Box::new(LocalRouter::new()), PlayerId(0));
        // The phase comes from the view itself: entering and at warp read as in warp, leaving as dropping out.
        assert_eq!(link.warp_phase(EntityId(7)), Some(true));
        assert_eq!(link.warp_phase(EntityId(8)), None);
        assert_eq!(link.impulse_cap(EntityId(7)), Some(sta_sim::Fixed::from_int(80)));
        link.feed(Arc::new(WorldView { warp_rows: vec![row(WarpPhase::Leaving)], ..WorldView::default() }));
        assert_eq!(link.warp_phase(EntityId(7)), Some(false));
        link.feed(Arc::new(WorldView::default()));
        assert_eq!(link.warp_phase(EntityId(7)), None);
        assert_eq!(link.impulse_cap(EntityId(7)), None);
    }

    #[test]
    fn observer_presents_every_unit_and_cannot_submit_commands() {
        let mut sim = Sim::new(1);
        let a = sim.spawn(0, SimVec3::ZERO, (Fixed::ZERO, Fixed::ONE), MoveStats::from_f32(140.0, 100.0, 1.0, 1.0, 1.0));
        let b = sim.spawn(0, SimVec3::ZERO, (Fixed::ZERO, Fixed::ONE), MoveStats::from_f32(140.0, 100.0, 1.0, 1.0, 1.0));
        let mut restricted = (*sim.view()).clone();
        restricted.visibility = vec![(PlayerId(0), vec![a])];
        let mut link = SimLink::new(Box::new(sim), Box::new(LocalRouter::new()), PlayerId::BENCH).with_observer();
        link.feed(Arc::new(restricted.clone()));
        link.feed(Arc::new(restricted));

        assert!(link.is_observer());
        assert_eq!(link.real_curr().visible_to(PlayerId::BENCH).len(), 0);
        assert_eq!(link.real_curr().visible_to(PlayerId(0)).len(), 1);
        assert_eq!(link.prev().visible_to(PlayerId::BENCH).len(), 2);
        assert_eq!(link.curr().visible_to(PlayerId::BENCH).len(), 2);
        assert_eq!(link.curr().visibility.len(), 0);
        assert!(link.curr().unit(b).is_some());

        link.set_fog_lifted(true);
        link.set_fog_lifted(false);
        assert_eq!(link.curr().visible_to(PlayerId::BENCH).len(), 2);
        link.submit(CommandKind::Order(Order::Stop { units: vec![a] }));
        link.submit_sandbox(CommandKind::Order(Order::Stop { units: vec![b] }));
        assert_eq!(link.seq, 0);
        assert!(link.router.get().take_ready(1).unwrap().is_empty());
    }

    #[test]
    fn observer_does_not_suppress_controller_commands() {
        let mut sim = Sim::new(1);
        let id = sim.spawn(0, SimVec3::ZERO, (Fixed::ZERO, Fixed::ONE), MoveStats::from_f32(140.0, 100.0, 1.0, 1.0, 1.0));
        let killer = Killer { due: vec![(1, id, false)], removals: ScriptRemovals::default(), seq: 0 };
        let mut link = SimLink::new(Box::new(sim), Box::new(LocalRouter::new()), PlayerId::BENCH)
            .with_controllers(vec![Box::new(killer)]).with_observer();
        assert!(link.tick().is_some());
        let queued = link.router.get().take_ready(2).unwrap();
        assert_eq!(queued.len(), 1);
        assert_eq!(queued[0].player, PlayerId::SCRIPT);
        assert!(matches!(&queued[0].kind, CommandKind::Edit(sta_sim::command::Edit::Kill(killed)) if *killed == id));
    }

    /// UI-55: a restore takes the saved counter and the commands in flight in order, and no controller thinks.
    #[test]
    fn a_restore_takes_the_saved_counter_and_in_flight_commands_and_does_not_think() {
        struct Thinks(Arc<std::sync::atomic::AtomicU32>);
        impl Controller for Thinks {
            fn think(&mut self, _: &WorldView, _: &[SimEvent], _: &mut Vec<Command>) {
                self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            }
        }
        let cmd = |player: u8, seq: u32| Command { player: PlayerId(player), seq, kind: CommandKind::Order(Order::Stop { units: vec![EntityId(1)] }) };
        let replay = Replay::new(&sta_sim::setup::GameSetup {
            seed: 1,
            map: Arc::new(sta_content::fake::two_bases()),
            content: Arc::new(sta_content::fake::db()),
            players: Vec::new(),
            options: Default::default(),
        });
        let thinks = Arc::new(std::sync::atomic::AtomicU32::new(0));
        let mut link = SimLink::new(Box::new(Sim::new(1)), Box::new(LocalRouter::new()), PlayerId(0));
        let flight = vec![cmd(0, 5), cmd(255, 6), cmd(0, 7)];
        link.restore(Restored { sim: Sim::new(1), replay, controllers: vec![Box::new(Thinks(thinks.clone()))], in_flight: flight.clone(), next_seq: 8 });
        assert_eq!(thinks.load(std::sync::atomic::Ordering::SeqCst), 0, "no think on restore");
        assert_eq!((link.next_seq(), link.in_flight()), (8, flight.as_slice()));
        link.submit(CommandKind::Order(Order::Stop { units: vec![EntityId(1)] }));
        assert_eq!(link.next_seq(), 9);
        assert_eq!(link.in_flight().len(), 4);
        link.tick().unwrap();
        assert!(link.in_flight().is_empty(), "a tick takes them");
        assert_eq!(link.replay().unwrap().commands.len(), 4, "the journal logged them when they were stepped");
        assert_eq!(thinks.load(std::sync::atomic::Ordering::SeqCst), 1, "the controller thinks after the step");
    }

    #[derive(Resource, Default)]
    struct Seen(Vec<SimEvent>);

    fn collect(mut seen: ResMut<Seen>, mut msgs: MessageReader<SimMsg>) {
        seen.0.extend(msgs.read().map(|m| m.0.clone()));
    }

    #[test]
    fn link_steps_the_sim_from_the_clock() {
        let mut sim = Sim::new(1);
        let id = sim.spawn(0, SimVec3::ZERO, (Fixed::ZERO, Fixed::ONE), MoveStats::from_f32(140.0, 100.0, 1.0, 1.0, 1.0));
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
            .configure_sets(Update, GameSet::SimLink)
            .add_plugins(SimLinkPlugin)
            .insert_resource(SimLink::new(Box::new(sim), Box::new(LocalRouter::new()), PlayerId(0)))
            .init_resource::<Seen>()
            .add_systems(Update, collect.after(GameSet::SimLink));
        let to = SimVec3::from_f32([0.0, 0.0, 1000.0]);
        app.world_mut().resource_mut::<CommandQueue>().0.push(CommandKind::Order(Order::Move { units: vec![id], to, queue: false, mode: None }));
        for _ in 0..121 {
            app.update();
        }
        let link = app.world().resource::<SimLink>();
        let clock = app.world().resource::<AnimClock>();
        // Two seconds of 60 Hz frames: about 60 ticks (the first frame has no
        // time yet), the clock and the views agreeing.
        assert!((59..=60).contains(&link.curr().tick), "{}", link.curr().tick);
        assert_eq!(clock.tick(), link.curr().tick);
        assert_eq!(link.prev().tick + 1, link.curr().tick);
        let z = link.curr().unit(id).unwrap().pos.z.to_f32();
        assert!(z > 100.0, "the move order reached the sim: z = {z}");
        let (p, _) = link.interpolate(id, 0.5).unwrap();
        let (p0, p1) = (link.prev().unit(id).unwrap().pos.z.to_f32(), z);
        assert!((p[2] - (p0 + p1) / 2.0).abs() < 1e-3);
        // The one-unit move is also reported for mission script fleets.
        let ordered = SimEvent::Ordered { units: vec![id], player: PlayerId(0), seq: 0, kind: sta_sim::OrderedKind::Move, by_script: false };
        assert_eq!(app.world().resource::<Seen>().0, [SimEvent::Spawned { id }, ordered]);
    }

    /// A stand-in script: after the tick a unit is due, it kills it (`listed`: through a removal call).
    struct Killer {
        due: Vec<(u64, EntityId, bool)>,
        removals: ScriptRemovals,
        seq: u32,
    }

    impl Controller for Killer {
        fn think(&mut self, view: &WorldView, _: &[SimEvent], out: &mut Vec<sta_sim::command::Command>) {
            for &(tick, id, listed) in &self.due {
                if view.tick == tick {
                    if listed {
                        self.removals.add([id]);
                    }
                    self.seq += 1;
                    out.push(sta_sim::command::Command { player: PlayerId::SCRIPT, seq: self.seq, kind: CommandKind::Edit(sta_sim::command::Edit::Kill(id)) });
                }
            }
        }
    }

    #[derive(Resource, Default)]
    struct Died(Vec<(u64, EntityId)>);

    fn record_deaths(mut died: ResMut<Died>, mut msgs: MessageReader<SimMsg>, link: Res<SimLink>) {
        for m in msgs.read() {
            if let SimEvent::Destroyed { id, .. } = m.0 {
                died.0.push((link.curr().tick, id));
            }
        }
    }

    /// A sim with `n` units, the stand-in script as its controller and `removals` as the world's list.
    fn killer_app(n: usize, due: impl Fn(&[EntityId]) -> Vec<(u64, EntityId, bool)>, opening: bool) -> (App, Vec<EntityId>, ScriptRemovals) {
        let mut sim = Sim::new(1);
        let ids: Vec<EntityId> = (0..n).map(|i| sim.spawn(0, SimVec3::from_f32([i as f32 * 100.0, 0.0, 0.0]), (Fixed::ZERO, Fixed::ONE), MoveStats::from_f32(140.0, 100.0, 1.0, 1.0, 1.0))).collect();
        let removals = ScriptRemovals::default();
        let killer = Killer { due: due(&ids), removals: removals.clone(), seq: 0 };
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
            .configure_sets(Update, GameSet::SimLink)
            .add_plugins(SimLinkPlugin)
            .insert_resource(SimLink::new(Box::new(sim), Box::new(LocalRouter::new()), PlayerId(0)).with_controllers(vec![Box::new(killer)]))
            .insert_resource(removals.clone())
            .init_resource::<Died>()
            .add_systems(Update, record_deaths.after(GameSet::SimLink));
        if opening {
            app.world_mut().resource_mut::<AnimClock>().start_fresh();
        }
        (app, ids, removals)
    }

    fn run(app: &mut App, ticks: u64) {
        for _ in 0..(ticks * 3) {
            app.update();
        }
    }

    /// The latency `clock::OPENING_TICKS` adds up: a controller thinks after a tick and its command
    /// applies on the next one. A change in how `SimLink::tick` steps and thinks fails here.
    #[test]
    fn a_controller_command_applies_on_the_next_tick() {
        let (mut app, ids, _) = killer_app(1, |ids| vec![(1, ids[0], false)], false);
        run(&mut app, 6);
        assert_eq!(app.world().resource::<Died>().0, [(2, ids[0])], "thought after tick 1, applied on tick 2");
        assert_eq!(crate::clock::OPENING_TICKS, 4, "the number's parts are derived in `clock`; a changed latency means a new sum");
    }

    #[test]
    fn a_script_removed_unit_raises_no_death_event_at_tick_2_nor_at_tick_500() {
        let (mut app, ids, removals) = killer_app(2, |ids| vec![(1, ids[0], true), (499, ids[1], true)], false);
        run(&mut app, 520);
        assert!(app.world().resource::<SimLink>().curr().unit(ids[0]).is_none() && app.world().resource::<SimLink>().curr().unit(ids[1]).is_none(), "both are gone");
        assert!(app.world().resource::<Died>().0.is_empty(), "{:?}", app.world().resource::<Died>().0);
        assert!(!removals.take(ids[0]) && !removals.take(ids[1]), "the entries are spent");
    }

    #[test]
    fn a_unit_the_script_destroys_on_purpose_keeps_its_effect_also_in_the_opening_ticks() {
        let (mut app, ids, _) = killer_app(1, |ids| vec![(1, ids[0], false)], true);
        run(&mut app, 6);
        assert_eq!(app.world().resource::<Died>().0, [(4, ids[0])], "delivered in the first frame, which ran the opening ticks");
    }

    #[test]
    fn a_new_sim_does_not_inherit_the_last_ones_removals() {
        let (mut app, ids, removals) = killer_app(1, |ids| vec![(3, ids[0], false)], false);
        removals.add([ids[0]]); // left over from a mission that ended
        app.world_mut().run_system_once(forget_removals).unwrap();
        app.update();
        run(&mut app, 8);
        assert_eq!(app.world().resource::<Died>().0, [(4, ids[0])], "the same id in a new sim shows its death");
    }

    #[test]
    fn an_ordinary_kill_keeps_its_effect_late_in_a_mission() {
        let (mut app, ids, _) = killer_app(2, |ids| vec![(1, ids[0], true), (499, ids[1], false)], false);
        run(&mut app, 520);
        assert_eq!(app.world().resource::<Died>().0, [(500, ids[1])], "only the removed one is silent");
    }
}
