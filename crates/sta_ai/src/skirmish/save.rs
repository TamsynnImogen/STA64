//! The planner's mutable state at the end of a tick. Setup and preset tuning
//! are rebuilt by the registry before the save is restored.

use serde::{Deserialize, Serialize};

use super::{
    BTreeMap, BTreeSet, Command, ContentKey, Controller, ControllerState, EntityId, OrderKey, PlanCursor, ResourcePlan, ScoutPlan,
    Sent, SimEvent, SkirmishController, Think, Tick, Vec3, Wave, WorldView, distress,
};
use super::base_sites::BaseSites;
use super::fleets::Fleets;
use super::goals::Goals;
use super::posture::Posture;
use super::station_sites::StationSites;
use super::strategic_map::StrategicMap;

const VERSION: u32 = 15;

#[derive(Serialize, Deserialize)]
struct State {
    rng: u64,
    seq: u32,
    sent: BTreeMap<u32, Sent>,
    queued: BTreeMap<EntityId, Vec<(u32, ContentKey)>>,
    rig_jobs: BTreeMap<EntityId, (ContentKey, Tick, Vec3)>,
    sites_used: usize,
    orders: BTreeMap<EntityId, OrderKey>,
    nodes: BTreeMap<EntityId, (Vec3, u8)>,
    mining: BTreeMap<EntityId, EntityId>,
    waves: Vec<Wave>,
    wave_size: usize,
    next_wave: usize,
    pd_attacked: BTreeMap<EntityId, (Tick, EntityId)>,
    pd_on: BTreeSet<EntityId>,
    distress: Option<distress::Distress>,
}

impl Controller for SkirmishController {
    fn think(&mut self, view: &WorldView, events: &[SimEvent], out: &mut Vec<Command>) {
        self.think_as(view, events, out, Think::Full);
        self.answer_distress(view, events, out);
        self.report_plan_tech(true, out);
    }

    fn save_state(&self) -> Option<ControllerState> {
        let state = State {
            rng: self.rng,
            seq: self.seq,
            sent: self.sent.clone(),
            queued: self.queued.clone(),
            rig_jobs: self.rig_jobs.clone(),
            sites_used: self.sites_used,
            orders: self.orders.clone(),
            nodes: self.nodes.clone(),
            mining: self.mining.clone(),
            waves: self.waves.clone(),
            wave_size: self.wave_size,
            next_wave: self.next_wave,
            pd_attacked: self.pd_attacked.clone(),
            pd_on: self.pd_on.clone(),
            distress: self.distress.clone(),
        };
        let mut data = postcard::to_allocvec(&state).ok()?;
        data.extend(postcard::to_allocvec(&(self.strategy_epoch, self.last_strategy_clock)).ok()?);
        data.extend(postcard::to_allocvec(&self.node_defs).ok()?);
        data.extend(postcard::to_allocvec(&self.scout_draws).ok()?);
        data.extend(postcard::to_allocvec(&self.plan_sent).ok()?);
        data.extend(postcard::to_allocvec(&self.plan_cursor).ok()?);
        data.extend(postcard::to_allocvec(&self.strategic).ok()?);
        data.extend(postcard::to_allocvec(&self.goals).ok()?);
        data.extend(postcard::to_allocvec(&self.fleets).ok()?);
        data.extend(postcard::to_allocvec(&(&self.posture, self.forced_pass, &self.engaged)).ok()?);
        data.extend(postcard::to_allocvec(&self.scout_plan_sent).ok()?);
        data.extend(postcard::to_allocvec(&self.tech_skip_sent).ok()?);
        data.extend(postcard::to_allocvec(&self.base_sites).ok()?);
        data.extend(postcard::to_allocvec(&self.station_sites).ok()?);
        data.extend(postcard::to_allocvec(&self.seen_stations).ok()?);
        Some(ControllerState { version: VERSION, data })
    }

    fn restore_state(&mut self, stored: &ControllerState) -> Result<(), String> {
        if !matches!(stored.version, 1..=VERSION) {
            return Err(format!("skirmish AI state version {} is unsupported", stored.version));
        }
        let (state, tail): (State, _) = postcard::take_from_bytes(&stored.data)
            .map_err(|err| format!("invalid skirmish AI state: {err}"))?;
        let ((strategy_epoch, last_strategy_clock), tail): ((Tick, Option<Tick>), _) = if stored.version == 1 {
            ((0, None), tail)
        } else {
            postcard::take_from_bytes(tail).map_err(|err| format!("invalid skirmish AI strategy clock: {err}"))?
        };
        // Version 3 adds the node definitions; earlier states fall back to each node's own resource.
        let (node_defs, tail): (BTreeMap<EntityId, ContentKey>, _) = if stored.version < 3 {
            (BTreeMap::new(), tail)
        } else {
            postcard::take_from_bytes(tail).map_err(|err| format!("invalid skirmish AI node definitions: {err}"))?
        };
        // Version 4 adds the idle-scout draws; earlier states draw again.
        let (scout_draws, tail): (BTreeMap<EntityId, bool>, _) = if stored.version < 4 {
            (BTreeMap::new(), tail)
        } else {
            postcard::take_from_bytes(tail).map_err(|err| format!("invalid skirmish AI scout draws: {err}"))?
        };
        // Version 5 adds the last resource plan sent; earlier states send it again.
        let (plan_sent, tail): (Option<ResourcePlan>, _) = if stored.version < 5 {
            (None, tail)
        } else {
            postcard::take_from_bytes(tail).map_err(|err| format!("invalid skirmish AI resource plan: {err}"))?
        };
        // Version 6 adds the plan cursor's stall count; earlier states start it afresh.
        let (plan_cursor, tail): (PlanCursor, _) = if stored.version < 6 {
            (PlanCursor::default(), tail)
        } else {
            postcard::take_from_bytes(tail).map_err(|err| format!("invalid skirmish AI plan cursor: {err}"))?
        };
        // Version 7 adds the strategic map. It is saved, not rebuilt: its loss log and explored
        // ground carry history the view no longer shows, and its layers answer between passes.
        // Earlier states start the map afresh.
        let (strategic, tail): (Option<StrategicMap>, _) = if stored.version < 7 {
            (self.strategic.clone(), tail)
        } else {
            postcard::take_from_bytes(tail).map_err(|err| format!("invalid skirmish AI strategic map: {err}"))?
        };
        // Version 8 adds the goals, squads and pairings: saved, since the squads, commitments and
        // stable orders carry history. Version 9 adds the ships' goal kinds to them, and the fleets
        // and strike forces. Earlier states start both afresh (a version 8 record's goals are
        // passed over).
        let (goals, tail): (Option<Goals>, _) = if stored.version < 9 {
            (self.goals.clone(), &[][..])
        } else {
            postcard::take_from_bytes(tail).map_err(|err| format!("invalid skirmish AI goals: {err}"))?
        };
        let (fleets, tail): (Option<Fleets>, _) = if stored.version < 9 {
            (self.fleets.clone(), tail)
        } else {
            postcard::take_from_bytes(tail).map_err(|err| format!("invalid skirmish AI fleets: {err}"))?
        };
        // Version 10 adds the skirmish posture (its plan loads, stance and all-out attacks), the
        // forced pass and the firing memo; earlier states start them afresh.
        let ((posture, forced_pass, engaged), tail): ((Posture, bool, BTreeMap<EntityId, Tick>), _) = if stored.version < 10 {
            ((Posture::default(), false, BTreeMap::new()), tail)
        } else {
            postcard::take_from_bytes(tail).map_err(|err| format!("invalid skirmish AI posture: {err}"))?
        };
        // Version 11 adds the last scouting plan sent; earlier states send it again.
        let (scout_plan_sent, tail): (Option<ScoutPlan>, _) = if stored.version < 11 {
            (None, tail)
        } else {
            postcard::take_from_bytes(tail).map_err(|err| format!("invalid skirmish AI scouting plan: {err}"))?
        };
        // Version 12 adds the last plan tech-test switch sent; earlier states send it again.
        let (tech_skip_sent, tail): (Option<bool>, _) = if stored.version < 12 {
            (None, tail)
        } else {
            postcard::take_from_bytes(tail).map_err(|err| format!("invalid skirmish AI plan tech switch: {err}"))?
        };
        // Version 13 adds the founded bases; earlier states found them again.
        let (base_sites, tail): (BaseSites, _) = if stored.version < 13 {
            (BaseSites::default(), tail)
        } else {
            postcard::take_from_bytes(tail).map_err(|err| format!("invalid skirmish AI base sites: {err}"))?
        };
        // Version 14 adds the station sites that sit out; earlier states start without any.
        let (station_sites, tail): (StationSites, _) = if stored.version < 14 {
            (StationSites::default(), tail)
        } else {
            postcard::take_from_bytes(tail).map_err(|err| format!("invalid skirmish AI station sites: {err}"))?
        };
        // Version 15 adds the enemy stations seen; earlier states collect them from now on.
        let (seen_stations, tail): (BTreeSet<EntityId>, _) = if stored.version < 15 {
            (BTreeSet::new(), tail)
        } else {
            postcard::take_from_bytes(tail).map_err(|err| format!("invalid skirmish AI seen stations: {err}"))?
        };
        if fleets.is_some() != goals.is_some() {
            return Err("skirmish AI fleets do not fit this match's map and settings".into());
        }
        let goals_fit = match (&goals, &self.goals) {
            (None, None) => true,
            (Some(saved), Some(fresh)) => saved.same_grid(fresh),
            _ => false,
        };
        if !goals_fit {
            return Err("skirmish AI goals do not fit this match's map and settings".into());
        }
        let layout_fits = match (&strategic, &self.strategic) {
            (None, None) => true,
            (Some(saved), Some(fresh)) => saved.same_layout(fresh),
            _ => false,
        };
        if !layout_fits {
            return Err("skirmish AI strategic map does not fit this match's map and settings".into());
        }
        if node_defs.keys().any(|id| !state.nodes.contains_key(id)) {
            return Err("invalid skirmish AI node definitions".into());
        }
        // The Hard preset can raise the minimum above the mounted AIP's cap.
        // The draw then records the minimum and dispatch still applies the cap.
        let minimum = self.cfg.params.min_attack.max(1);
        let cap = self.cfg.params.max_attack;
        let capped_wave = cap > 0 && cap < minimum
            && (state.wave_size, state.next_wave) == (cap, minimum);
        if !tail.is_empty() || state.next_wave == 0 || (state.next_wave > state.wave_size && !capped_wave)
            || last_strategy_clock.is_some_and(|clock| clock < strategy_epoch)
        {
            return Err("invalid skirmish AI state".into());
        }
        self.rng = state.rng;
        self.seq = state.seq;
        self.sent = state.sent;
        self.queued = state.queued;
        self.rig_jobs = state.rig_jobs;
        self.sites_used = state.sites_used;
        self.orders = state.orders;
        self.nodes = state.nodes;
        self.node_defs = node_defs;
        self.scout_draws = scout_draws;
        self.plan_sent = plan_sent;
        self.scout_plan_sent = scout_plan_sent;
        self.plan_cursor = plan_cursor;
        self.tech_skip_sent = tech_skip_sent;
        self.base_sites = base_sites;
        self.station_sites = station_sites;
        self.seen_stations = seen_stations;
        self.strategic = strategic;
        self.goals = goals;
        self.fleets = fleets;
        self.mining = state.mining;
        self.waves = state.waves;
        self.wave_size = state.wave_size;
        self.next_wave = state.next_wave;
        self.pd_attacked = state.pd_attacked;
        self.pd_on = state.pd_on;
        self.distress = state.distress;
        self.posture = posture;
        self.forced_pass = forced_pass;
        self.engaged = engaged;
        if !self.posture.loaded.is_empty() {
            self.replay_loads();
        }
        self.strategy_epoch = strategy_epoch;
        self.last_strategy_clock = last_strategy_clock;
        Ok(())
    }
}
