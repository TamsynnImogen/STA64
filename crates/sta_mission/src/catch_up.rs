//! Rebuild a mission controller by playing its recorded inputs in the same order
//! as a live match. The replay holds applied commands. The controller trace
//! identifies what the script and its AI produced, including requests that
//! change their behavior without producing a simulation command.

use serde::{Deserialize, Serialize};
use sta_ai::AiRequest;
use sta_core::Tick;
use sta_sim::{Sim, SimEvent, WorldSource, command::Command, replay::Replay, setup::ControllerState, view::WorldView};

const LEGACY_BRIDGE_TRACE_VERSION: u32 = 1;
const TRACE_VERSION: u32 = 2;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Trace {
    frames: Vec<Frame>,
    #[serde(skip)]
    legacy_bridge_movies: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Frame {
    tick: Tick,
    commands: Vec<Command>,
    ai: Vec<AiRequest>,
}

impl Trace {
    pub fn with_legacy_bridge_movies(mut self, legacy: bool) -> Self {
        self.legacy_bridge_movies = legacy;
        self
    }

    pub fn legacy_bridge_movies(&self) -> bool {
        self.legacy_bridge_movies
    }

    /// After a completed simulation tick, in the controller's emission order.
    pub fn record(&mut self, tick: Tick, commands: &[Command], ai: &[AiRequest]) {
        if commands.is_empty() && ai.is_empty() { return; }
        self.frames.push(Frame { tick, commands: commands.to_vec(), ai: ai.to_vec() });
    }

    pub fn save(&self) -> Option<ControllerState> {
        let version = if self.legacy_bridge_movies { LEGACY_BRIDGE_TRACE_VERSION } else { TRACE_VERSION };
        Some(ControllerState { version, data: postcard::to_allocvec(self).ok()? })
    }

    pub fn read(version: u32, bytes: &[u8]) -> Result<Self, String> {
        if !matches!(version, LEGACY_BRIDGE_TRACE_VERSION | TRACE_VERSION) {
            return Err(format!("unsupported mission trace version {version}"));
        }
        let (trace, rest): (Self, _) = postcard::take_from_bytes(bytes)
            .map_err(|err| format!("the mission trace does not parse: {err}"))?;
        if !rest.is_empty() { return Err("the mission trace has trailing bytes".into()); }
        Ok(trace.with_legacy_bridge_movies(version == LEGACY_BRIDGE_TRACE_VERSION))
    }
}

/// A live mission thinks after each step. Recreate that controller over a fresh
/// simulation and the saved inputs, checking every world digest and every
/// controller output before continuing. Its last commands belong to the
/// in-flight batch and are checked without applying that batch.
pub fn replay(
    mut sim: Sim,
    journal: &Replay,
    trace: &Trace,
    in_flight: &[Command],
    mut think: impl FnMut(&WorldView, &[SimEvent], &mut Vec<Command>) -> Vec<AiRequest>,
    mut keep_going: impl FnMut() -> bool,
) -> Result<Sim, String> {
    let total = journal.end_tick;
    if sim.tick != 0 || journal.digests.first() != Some(&(0, sim.digest())) {
        return Err("the mission's initial simulation state changed".into());
    }
    if !journal.digests.iter().map(|&(tick, _)| tick).eq(0..=total) {
        return Err("the mission journal has no digest for every tick".into());
    }
    if !trace.frames.windows(2).all(|pair| pair[0].tick < pair[1].tick)
        || trace.frames.iter().any(|frame| !(1..=total).contains(&frame.tick) || frame.commands.is_empty() && frame.ai.is_empty())
    {
        return Err("the mission controller trace has invalid ticks".into());
    }
    if !journal.commands.windows(2).all(|pair| pair[0].tick <= pair[1].tick)
        || journal.commands.last().is_some_and(|c| c.tick >= total)
    {
        return Err("the mission journal has commands outside the recorded ticks".into());
    }

    let mut frames = trace.frames.iter().peekable();
    let mut commands = journal.commands.as_slice();
    let mut generated = Vec::new();
    let mut batch = Vec::new();
    for &(tick, digest) in &journal.digests[1..] {
        if !keep_going() {
            return Err("mission verification was cancelled".into());
        }
        let n = commands.partition_point(|entry| entry.tick < tick);
        batch.extend(commands[..n].iter().map(|entry| entry.command.clone()));
        commands = &commands[n..];
        check_applied(tick - 1, &generated, &batch)?;

        let result = sim.step(&batch);
        if result.view.tick != tick || result.view.digest != digest {
            return Err(format!("the mission simulation differs at tick {tick}"));
        }
        batch.clear();
        generated.clear();
        let requests = think(&result.view, &result.events, &mut generated);
        let expected = frames.next_if(|frame| frame.tick == tick);
        if generated.as_slice() != expected.map_or(&[][..], |frame| frame.commands.as_slice()) {
            return Err(format!("the mission controller issued different commands at tick {tick}"));
        }
        if requests.as_slice() != expected.map_or(&[][..], |frame| frame.ai.as_slice()) {
            return Err(format!("the mission script issued different AI requests at tick {tick}"));
        }
    }
    check_applied(total, &generated, in_flight)?;
    Ok(sim)
}

fn check_applied(tick: Tick, commands: &[Command], batch: &[Command]) -> Result<(), String> {
    if commands.is_empty() { return Ok(()); }
    // Commands share the local router with UI input. The script and each AI
    // seat number their own outputs and the journal keeps those commands.
    let mut recorded = batch.iter().collect::<Vec<_>>();
    recorded.sort_by_key(|cmd| cmd.sort_key());
    let mut outputs = commands.iter().collect::<Vec<_>>();
    outputs.sort_by_key(|cmd| cmd.sort_key());
    let mut recorded = recorded.as_slice();
    for cmd in outputs {
        let key = cmd.sort_key();
        let first = recorded.partition_point(|candidate| candidate.sort_key() < key);
        recorded = &recorded[first..];
        let last = recorded.partition_point(|candidate| candidate.sort_key() == key);
        if !recorded[..last].contains(&cmd) {
            return Err(format!("the mission journal is missing a controller command after tick {tick}"));
        }
        recorded = &recorded[last..];
    }
    Ok(())
}
