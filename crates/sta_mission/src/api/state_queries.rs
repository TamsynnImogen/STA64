//! Read-only state queries shared by the `A1` and `A2` tables (#2028, B7a): the subsystem
//! states, the relation tests, the AI switches' read-back and the special flags. No stock
//! mission calls them; mods may.
//!
//! Rules (read from the executables, static; nothing measured in game; the Armada I and II
//! bodies have the same shape, field offsets aside):
//!
//! - **Subsystems.** `<System>Active`, `<System>Disabled` and `<System>Destroyed` (engines,
//!   sensors, shield generator, life support, weapons) take a live craft or station and answer
//!   false for anything else. *Active*: the system is online and the unit is not derelict.
//!   *Disabled*: a switch (`Disable<System>`) or a timed effect holds the system off; the
//!   derelict latch plays no part. *Destroyed*: the system is offline and below its full hit
//!   points, so a system held off at full hit points is not destroyed, nor is one that is online
//!   but damaged.
//! - **Relations.** `IsUnconfirmed<R>(a, b)` is a's own view of b; `IsConfirmed<R>(a, b)` is the
//!   lower of the two views (enemy below neutral below ally), so one enemy side makes the pair
//!   confirmed enemies. A team stands as an ally to itself.
//! - **AI.** `IsAITeam(t)` is the team's AI flag; `IsEnabled(t)` is that flag and the enable
//!   flag together, so a human team is never enabled.
//! - **Flags.** The carrier of a script flag: `GetLocationOfFlag` returns its handle (not a
//!   place, whatever the name says), 0 for no flag or no carrier; the team calls answer -1 there.
//!   `IsRaceOfFlag` compares the carrier's race name case included.

use sta_core::{EntityId, PlayerId};
use sta_sim::view::{Relation, UnitView};

use super::Ctx;
use super::a2::conditions::derelict;

/// What a subsystem query asks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SystemQuery {
    Active,
    Disabled,
    Destroyed,
}

/// The fifteen subsystem queries: the call name, the system (in
/// [`sta_sim::appearance::AppearanceView::systems`] order) and what it asks.
pub(crate) const SYSTEM_CALLS: [(&str, usize, SystemQuery); 15] = {
    use SystemQuery::{Active, Destroyed, Disabled};
    [
        ("EnginesActive", 0, Active),
        ("EnginesDisabled", 0, Disabled),
        ("EnginesDestroyed", 0, Destroyed),
        ("WeaponsActive", 1, Active),
        ("WeaponsDisabled", 1, Disabled),
        ("WeaponsDestroyed", 1, Destroyed),
        ("ShieldGeneratorActive", 2, Active),
        ("ShieldGeneratorDisabled", 2, Disabled),
        ("ShieldGeneratorDestroyed", 2, Destroyed),
        ("LifeSupportActive", 3, Active),
        ("LifeSupportDisabled", 3, Disabled),
        ("LifeSupportDestroyed", 3, Destroyed),
        ("SensorsActive", 4, Active),
        ("SensorsDisabled", 4, Disabled),
        ("SensorsDestroyed", 4, Destroyed),
    ]
};

/// The six relation queries: the call name, whether both views count, and the relation asked.
pub(crate) const RELATION_CALLS: [(&str, bool, Relation); 6] = [
    ("IsUnconfirmedAlly", false, Relation::Ally),
    ("IsUnconfirmedNeutral", false, Relation::Neutral),
    ("IsUnconfirmedEnemy", false, Relation::Enemy),
    ("IsConfirmedAlly", true, Relation::Ally),
    ("IsConfirmedNeutral", true, Relation::Neutral),
    ("IsConfirmedEnemy", true, Relation::Enemy),
];

/// A live craft or station (with no content, a unit counts as a craft): the craft guard of the
/// queries that read a craft's own state.
pub(crate) fn live_craft(c: &Ctx, id: EntityId) -> Option<&UnitView> {
    c.alive(id).filter(|u| !derelict::fixture(c, u))
}

/// Whether system `n` of `u`, one without hit points, is online. A system the class does not have starts off and
/// stays off until a script switches it on (the Armada II family; read from the executable, static), whether it is
/// disabled (`held`) or not. Elsewhere one without hit points is on unless it is held off.
pub(crate) fn online_without_points(c: &Ctx, u: &UnitView, n: usize, held: bool) -> bool {
    if c.def(u).is_some_and(|d| d.systems_absent & (1 << n) != 0) {
        c.view.appearance.absent_off(u.id) & (1 << n) == 0
    } else {
        !held
    }
}

/// The answer of `<SYSTEMS[n]><query>` for a live craft or station.
pub(crate) fn system_state(c: &Ctx, u: &UnitView, n: usize, query: SystemQuery) -> bool {
    let held_rows = &c.view.attrs.held_systems;
    let held = held_rows.binary_search_by_key(&u.id, |r| r.0).is_ok_and(|i| held_rows[i].1 & (1 << n) != 0);
    // A system with no hit points is not listed, and never destroyed.
    // The sim does not switch a system off when its hit points run out, so a system at zero
    // counts as offline here, as the engine's damage would have taken it offline.
    let system = c.view.appearance.systems(u.id).and_then(|s| s[n]);
    let online = system.map_or_else(|| online_without_points(c, u, n, held), |s| s.enabled && s.health[0] > sta_core::Fixed::ZERO);
    match query {
        SystemQuery::Active => online && !derelict::latched(u),
        SystemQuery::Disabled => held,
        SystemQuery::Destroyed => system.is_some_and(|s| !online && s.health[0] < s.health[1]),
    }
}

/// The engine's relation code: 0 enemy, 1 neutral, 2 ally.
fn code(r: Relation) -> u8 {
    match r {
        Relation::Ally => 2,
        Relation::Neutral => 1,
        _ => 0,
    }
}

/// `Is[Un]confirmed<want>(a, b)`.
pub(crate) fn relation_is(c: &Ctx, a: PlayerId, b: PlayerId, confirmed: bool, want: Relation) -> bool {
    let mine = code(c.relation(a, b));
    let seen = if confirmed { mine.min(code(c.relation(b, a))) } else { mine };
    seen == code(want)
}

/// `(IsAITeam, IsEnabled)` of a seat: the host's AI hub, with the switches this tick queued and
/// the host has not taken yet applied as the hub will apply them (`sta_ai::mission`). A plan load
/// counts as enabling, as it does when the hub finds the file. `None` without a hub.
pub(crate) fn ai_state(c: &Ctx, seat: PlayerId) -> Option<(bool, bool)> {
    use sta_ai::AiRequest;
    let hub = c.ai_hub.as_ref()?;
    let mut ai = hub.is_ai(seat);
    let mut enabled = hub.is_enabled(seat);
    let computer = hub.runs(seat);
    let mut lobby_human = hub.is_lobby_human(seat);
    for request in &c.ai_requests[c.ai_requests_taken.min(c.ai_requests.len())..] {
        match request {
            AiRequest::SeatAi(t, on) if *t == seat && computer => {
                (ai, enabled) = (*on, *on);
                lobby_human = !on;
            }
            // Only a seat whose lobby kind a script made human keeps what `SetAi` gives it.
            AiRequest::SetAi(t, on) if *t == seat && lobby_human => ai = *on,
            AiRequest::Enable(t) | AiRequest::Load(t, _) if *t == seat => enabled = true,
            AiRequest::Disable(t) if *t == seat => enabled = false,
            AiRequest::EnableAll => enabled = true,
            AiRequest::DisableAll => enabled = false,
            _ => {}
        }
    }
    Some((ai, ai && enabled))
}

/// Whether the original's AI step would force `seat`'s AI flag back on next tick (a computer
/// seat a script has not made human), with the switches this tick queued applied as in
/// [`ai_state`]. False without a hub.
pub(crate) fn flag_forced_back(c: &Ctx, seat: PlayerId) -> bool {
    use sta_ai::AiRequest;
    let Some(hub) = c.ai_hub.as_ref() else { return false };
    if !hub.runs(seat) {
        return false;
    }
    let mut lobby_human = hub.is_lobby_human(seat);
    for request in &c.ai_requests[c.ai_requests_taken.min(c.ai_requests.len())..] {
        if let AiRequest::SeatAi(t, on) = request && *t == seat {
            lobby_human = !on;
        }
    }
    !lobby_human
}

/// `IsAITeam(seat)` for the Roots field that asks it (`entity.aiControlled`): the
/// hub's answer, else false, counted as `what` (no hub attached).
pub(crate) fn is_ai_team(c: &mut Ctx, seat: PlayerId, what: &str) -> bool {
    match ai_state(c, seat) {
        Some((ai, _)) => ai,
        None => {
            c.unsupported(&format!("{what}: the host attached no AI hub"));
            false
        }
    }
}

/// The unit carrying script flag `flag`, if the flag exists and is carried by a unit still in
/// the world (a dying carrier included).
pub(crate) fn flag_carrier(c: &Ctx, flag: i64) -> Option<EntityId> {
    let id = u32::try_from(flag).ok()?;
    c.edit_feedback.pending_a1_flag(id).or_else(|| c.view.a1_hero_flags.flag(id)?.carrier).filter(|&u| c.unit(u).is_some())
}

/// Whether `id` carries a script flag.
pub(crate) fn has_flag(c: &Ctx, id: EntityId) -> bool {
    c.view.a1_hero_flags.flags.iter().any(|f| flag_carrier(c, i64::from(f.id)) == Some(id))
}

/// The race name a unit has now: the script's (`SetRace`), else its definition's.
pub(crate) fn race<'c>(c: &'c Ctx, u: &'c UnitView) -> Option<&'c str> {
    let races = &c.view.attrs.races;
    races.binary_search_by_key(&u.id, |r| r.0).ok().map(|i| races[i].1.as_str()).or_else(|| c.def(u).map(|d| d.race.as_str()))
}
