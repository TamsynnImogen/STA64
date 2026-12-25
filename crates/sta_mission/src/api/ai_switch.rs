//! The stock AI switches shared by A1 and A2 (LUA-20): `DisableAllAITeams`,
//! `EnableAllAITeams`, `EnableTeam`, `DisableTeam`, `SetIsAITeam` and, A2 only,
//! `ResetStrategyCycle`.
//!
//! Each call appends one `sta_ai::AiRequest` to the script's ordered request list
//! (`MissionRuntime::take_ai_requests`), which the host gives to
//! `sta_ai::MissionAiHub::submit_requests` after the script has thought and before the seats
//! do. The rule per call, the flags and what a disabled seat still does are in that module's
//! docs. Grades: read from the executables, static; nothing measured on the original bench.
//!
//! * A team number is not range-checked by the original (the call does nothing to a team
//!   that is not an AI team). In A2 a number that names no seat here is therefore a no-op,
//!   not an error. A1's `team` helper keeps raising on an invalid number as before, and A1's
//!   team 0 (the neutral team) is valid: it queues a request the hub drops. Both are tested.
//! * Both games retain each call as `Presentation::Call("A1.<name>")` / `("A2.<name>")`,
//!   as every call of these tables does, so a recorded command stream is the same as before
//!   LUA-20. A host that takes no requests lists them in `MissionRuntime::unsupported()` as
//!   `AI.<call>` (plan loads stay `Player.loadAIP`).
//! * A call that raises (wrong arity or type, a failed submit) queues nothing. The A2 wrapper in
//!   `taint.rs` treats it as a gap call; none of the switches is a world effect there, so it
//!   blocks no later mission end by its name.
//! * `SetIsAITeam` on a computer seat has no lasting effect (the original forces the flag
//!   back every tick). `SetIsAITeam(<the human's seat>, true)` starts no computer player here:
//!   the hub has no controller for that seat, so the call is counted as unsupported; it is not a
//!   world gap (no stock mission does it), so it blocks no mission end. In the Armada II family the
//!   seat's craft still take the computer seats' idle rules (next point).
//! * In the Armada II family `SetIsAITeam` also reaches the simulation as
//!   `Edit::AiTeam { lobby: false }`, which keeps the flag for the computer seats' idle rules
//!   (red-alert pursuit, a freighter's choice of its node, Roots' marker freighter) where it lasts: on a seat that is not a computer
//!   seat of the setup, or one a script made human (`sta_sim::ai_team`). Armada I sends nothing.
//! * The calls change no object and no query answer: the condition queries
//!   (`IsCompromised`, `CountStations`, ...) read nothing from the AI (read from the
//!   executable, static), which is why none of them is a world effect for `taint.rs`.

use sta_ai::AiRequest;
use sta_core::PlayerId;

use super::Ctx;

#[cfg(test)]
mod tests;

/// The seat a stock team number names, if any (no range check, as in the original).
pub(crate) fn seat(c: &Ctx, number: i64) -> Option<PlayerId> {
    u8::try_from(number).ok().and_then(|n| c.player_numbering.decode(n)).filter(|p| p.is_player())
}

pub(crate) fn enable(c: &mut Ctx, team: Option<PlayerId>, on: bool) {
    if let Some(t) = team {
        c.ai_requests.push(if on { AiRequest::Enable(t) } else { AiRequest::Disable(t) });
    }
}

pub(crate) fn enable_all(c: &mut Ctx, on: bool) {
    c.ai_requests.push(if on { AiRequest::EnableAll } else { AiRequest::DisableAll });
}

/// `SetIsAITeam(team, ai)`. In the Armada II family the AI step that forces a computer seat's
/// flag back also switches that seat's wormhole travel on (read from the executable, static; the
/// hooks do not patch it), so a `false` there switches it on after the script's other commands
/// of the tick (a travel write of the same tick does not outlast it, as in the original).
pub(crate) fn set_is_ai(c: &mut Ctx, call: &str, team: Option<PlayerId>, ai: bool) {
    let Some(t) = team else { return };
    if ai && t == c.seat {
        c.unsupported(&format!("{call}: handing the human seat to the AI"));
    }
    let travel = !ai
        && c.content.as_ref().is_some_and(|db| db.profile().is_armada2())
        && super::state_queries::flag_forced_back(c, t);
    c.ai_requests.push(AiRequest::SetAi(t, ai));
    if c.content.as_ref().is_some_and(|db| db.profile().is_armada2()) {
        c.edit(sta_sim::command::Edit::AiTeam { seat: t, ai, lobby: false });
    }
    if travel {
        c.roots.force_travel(t);
    }
}

pub(crate) fn replan(c: &mut Ctx) {
    c.ai_requests.push(AiRequest::Replan);
}
