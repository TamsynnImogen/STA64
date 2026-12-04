//! Which answers may rest on a gap (LUA-13).
//!
//! STA64 can run a mission and still not do something the original does: an
//! order with no seam, an edit the sim rejects, a spawn that fails. A mission
//! loss that follows from such a deviation is not taken, and a win that does is
//! marked as one ([`crate::api::a2`] `mission_end.rs`). This
//! module follows the deviation, per object, instead of treating every
//! unsupported call as poison.
//!
//! Rule (STA64's own, not read from the game):
//!
//! * A call to the `A2` table is a *gap call* when it raises or the call
//!   counted something unsupported (a call that is not bound at all reaches
//!   [`Taint::gap`] through `A2.NoteGap`, which the converted scripts' guard
//!   makes). Its handle arguments are *tainted*: argument 1 when it is a
//!   positive integer, later arguments only above 8 (small integers there
//!   are team numbers), and no small integer of a call that takes a team
//!   first (`Count...`, `SetRelation`, resource calls). The owner each had at that time is kept.
//!   One closed allow list (#1435): a `RemoveObject` of an object that the view showed earlier and
//!   that is gone when the call is made does not taint that object (its first argument): it asks for
//!   what is already true, and an ownerless handle would taint every team-wide count (it blocked a
//!   won mission's end). Every other call naming a gone object taints as before, by default. STA64's
//!   own reasoning, INTERIM, not measured on the original.
//!   A second closed list (#1445): a call that only changes what the player sees (the camera,
//!   cineractive shots, titles, minimap messages; `PRESENTATION_ONLY`) taints nothing when it
//!   fails, since no object, team or count can differ because of it. STA64's own reasoning, INTERIM.
//! * A read (`Is...`, `Count...`, `Get...`, `Does...`) that is itself a gap call
//!   gave no answer, so it is a tainted read.
//! * A gap call that should have returned a handle (`BuildObject`,
//!   `GetHandle`, `GetNearest...`, ...) records that handles may be missing
//!   because of a gap.
//! * A *read* is a condition query (`IsAlive`, `Exists`, `DoesNotExist`,
//!   `IsCompromised`, the `Count...` searches). It is *tainted* when it names
//!   a tainted handle, or a handle that never existed (0, never in a view)
//!   while a handle-producing call has been a gap, or, for a team-wide count,
//!   when a tainted handle belongs to a team the count covers.
//! * `SucceedMission` / `FailMission` are held back when a tainted read came
//!   before the call. Reads are not tied to the rule that made the call, so
//!   this over-blocks: a tainted read in an unrelated rule blocks a real end.
//!   It never reports a loss, or a clean win, that rests on a tainted read it saw.
//!
//! * A gap call that changes the world with no object to name (`SetRelation`,
//!   `SetPerceivedTeam`) taints every later read.
//!
//!   `DisableAllAITeams`, `EnableAllAITeams` and `ResetStrategyCycle` were on that list
//!   until LUA-20 and are not any more, one by one (read from the executable, static; the
//!   AI-seam derivation): none of them touches an object, a relation or a resource, and the
//!   queries behind the end rules read nothing from the AI. `IsCompromised` looks at an
//!   object's team and alive/derelict state only; `CountStations` counts objects of a team
//!   by class flag only. The calls now reach the host's AI hub (`api::ai_switch`) and
//!   change only what orders the AI gives afterwards, which is not a query answer; they are
//!   no gap, so they taint nothing. (`EnableTeam`, `DisableTeam` and `SetIsAITeam` were never
//!   on the list; they take a team first, so a team number is no handle.) A host that takes no
//!   AI requests still counts them as unsupported under their own names (`AI.<call>`; plan
//!   loads stay `Player.loadAIP`), which is not a gap either.
//!
//!   The end-blocks this clears (a2_borg01, a2_borg10, a2_fed05 on the readiness runs) rest on
//!   a known deviation not mattering for the end rule: a seat disabled here also drops the
//!   distress responses and the formed waves that the original's disabled team keeps
//!   (`sta_ai::mission` docs). a2_borg01 and a2_borg10 disable the AI near their ends, so
//!   their end no longer waits on it; whether the original's remaining AI would have changed
//!   what a query sees there is not measured. When a switch call itself raises (wrong
//!   arity or type, a failed submit) the A2 wrapper below still treats it as a gap call:
//!   that taints the handle-looking arguments it names, and no later end is blocked by the
//!   name, since none of the switches is a world effect.
//!
//! Limits: any other influence that never passes through an argument (the
//! other global switches, an AI that is not seated) taints nothing; and the
//! rule over-blocks: an end is held back by any tainted read before it, not
//! only the ones its own rule depended on, and a tainted read never clears.

use std::cell::RefCell;
use std::collections::BTreeMap;

use mlua::{Function, Lua, MultiValue, Table, Value};
use sta_core::{EntityId, PlayerId};

use super::{Ctx, Shared};

#[derive(Default)]
pub(crate) struct Taint {
    /// Tainted handles: the owner each had when it was tainted, and the call that tainted it
    /// first (so a held-back end names the kind of call it rests on).
    handles: BTreeMap<EntityId, (Option<PlayerId>, String)>,
    /// The first gap call that changes the world with no object to name.
    world_gap: Option<String>,
    /// The first gap call that should have produced a handle.
    handle_gap: Option<String>,
    /// The first tainted read: what was asked and why it is tainted.
    read: RefCell<Option<String>>,
}

/// The calls whose failure on an object that is already gone taints nothing (closed list, see [`Ctx::gap`]).
const GONE_OBJECT_OK: &[&str] = &["RemoveObject"];

/// Calls that only change what the player sees or hears: the camera, the cineractive shots, titles,
/// subtitles and minimap messages (#1445). None of them moves, orders, edits, spawns or removes an
/// object, so when one fails no object, team or count can differ from the original's: it taints
/// nothing (a failed one left a won mission held back by a team-wide count over the object its
/// shot looked at). Closed list; a call not on it taints as before, by default. STA64's own
/// reasoning, INTERIM (not measured on the original). Calls that hold a script step (fades,
/// `CineractiveStart`, sounds, movies) are not here: their failure can change when later steps run.
const PRESENTATION_ONLY: &[&str] = &[
    "CenterCamera",
    "SetCameraZoom",
    "CineractiveShot",
    "CineractiveCameraOffset",
    "CineractiveConstantSpeed",
    "ShowTitle",
    "ShowSubtitle",
    "RemoveTitle",
    "RemoveSubtitle",
    "MinimapMessage",
];

/// Calls whose result is an object handle.
fn yields_handle(name: &str) -> bool {
    matches!(name, "BuildObject" | "GetHandle" | "GetFirstCraft" | "GetNextCraft" | "GetPlayerHandle")
        || name.starts_with("GetNearest")
        || name.starts_with("Spawn")
}

/// Calls that change who fights whom, with no object to name: when one is a gap every later
/// read is tainted. The AI switches are not here (LUA-20, module docs).
fn world_effect(name: &str) -> bool {
    matches!(
        name,
        "SetRelation" | "SetPerceivedTeam" | "CommandAllShips"
    )
}

/// Calls that ask the world something (`Is...`, `Count...`, `Get...`, `Does...`).
fn reads_state(name: &str) -> bool {
    ["Is", "Count", "Get", "Does", "Exists", "UnderAttack", "AllStations"].iter().any(|p| name.starts_with(p))
}

/// Calls whose first argument is a team number, not a handle.
fn team_first(name: &str) -> bool {
    name.starts_with("Count")
        || name.starts_with("AllStations")
        || name.starts_with("AI_")
        || matches!(
            name,
            "SetRelation" | "SetIsAITeam" | "EnableTeam" | "DisableTeam" | "AddMetal" | "SetMetal" | "AddDilithium" | "SetDilithium" | "AddLatinum" | "SetLatinum"
                | "AddBiomatter" | "SetBiomatter" | "GetMetal" | "GetDilithium" | "GetLatinum" | "CreateNewSiegeFleet" | "CreateNewMoveFleet"
        )
}

/// The A2 resource writes: argument 2 is an amount, never a handle (LUA-22). Same shape as A1's
/// Add/SetDilithium, which this module does not wrap (only the `A2` table is).
fn resource_write(name: &str) -> bool {
    ["AddMetal", "SetMetal", "AddDilithium", "SetDilithium", "AddLatinum", "SetLatinum", "AddBiomatter", "SetBiomatter"].contains(&name)
}

impl Taint {
    /// The reason an end that follows now is blocked, if any.
    pub fn reason(&self) -> Option<String> {
        self.read.borrow().clone()
    }
}

impl Ctx {
    /// A call named `name` did not do what the original does; taint its handles.
    pub fn gap(&mut self, name: &str, args: &[Value]) {
        if PRESENTATION_ONLY.contains(&name) {
            return;
        }
        for (i, v) in args.iter().enumerate() {
            let Value::Integer(n) = v else { continue };
            if *n <= 0 || ((i > 0 || team_first(name)) && *n <= 8) || (i == 0 && name == "CommandAllShips") || (i == 1 && resource_write(name)) {
                continue;
            }
            let Ok(n) = u32::try_from(*n) else { continue };
            let id = EntityId(n);
            // Only an object the view has shown, or a pending `BuildObject`
            // token, is a handle; any other integer is a value.
            if !self.seen.contains(&id) && n < 0x4000_0000 {
                continue;
            }
            // A closed allow list (#1435): the first argument of a call on `GONE_OBJECT_OK` (today only the removal
            // of an object) is not tainted when the object was shown by the view earlier and is gone now. A
            // removal of an object that is already gone asks for what is already true, so no effect was lost, and
            // no team count can differ because of it. Its handle has no owner, and an ownerless handle taints every
            // team-wide count, which blocked the win of a real mission. EVERY other call that names a gone object
            // (a spawn, a build, an edit, a world effect, a call this code does not know) taints as before, by
            // default; so does any object still in the view, a dying one included. Evidence: STA64's own
            // reasoning, INTERIM (not measured on the original).
            if i == 0 && GONE_OBJECT_OK.contains(&name) && self.seen.contains(&id) && self.unit(id).is_none() {
                continue;
            }
            let owner = self.unit(id).map(|u| u.owner);
            self.taint.handles.entry(id).or_insert_with(|| (owner, name.to_owned()));
        }
        if world_effect(name) && self.taint.world_gap.is_none() {
            self.taint.world_gap = Some(name.to_owned());
        }
        if yields_handle(name) && self.taint.handle_gap.is_none() {
            self.taint.handle_gap = Some(name.to_owned());
        }
    }

    /// A read that raised or was unsupported answers nothing: the script
    /// gets nil (or its own guess) in place of the game's answer.
    pub fn answerless_read(&self, name: &str) {
        if reads_state(name) {
            self.tainted_read(name, "that gave no answer".to_owned());
        }
    }

    fn tainted_read(&self, call: &str, what: String) {
        let mut r = self.taint.read.borrow_mut();
        if r.is_none() {
            *r = Some(format!("{call} {what} (tick {}); gap: see unsupported()", self.view.tick));
        }
    }

    /// A condition query named `id`.
    pub fn note_query(&self, id: EntityId, call: &'static str) {
        if let Some(gap) = &self.taint.world_gap {
            self.tainted_read(call, format!("on object {} after {gap} was a gap", id.0));
        } else if let Some((_, by)) = self.taint.handles.get(&id) {
            self.tainted_read(call, format!("on object {} that a failed call ({by}) named", id.0));
        } else if self.unit(id).is_none()
            && !self.seen.contains(&id)
            && let Some(gap) = &self.taint.handle_gap
        {
            self.tainted_read(call, format!("on object {} that never existed after {gap} was a gap", id.0));
        }
    }

    /// A team-wide count over `owner` (`None`: every team).
    pub fn note_team_query(&self, owner: Option<PlayerId>, call: &'static str) {
        if let Some(gap) = &self.taint.world_gap {
            self.tainted_read(call, format!("after {gap} was a gap"));
            return;
        }
        let hit = self.taint.handles.values().find(|(o, _)| match (owner, o) {
            (None, _) | (_, None) => true,
            (Some(a), Some(b)) => a == *b,
        });
        if let Some((_, by)) = hit {
            self.tainted_read(call, format!("over a team that has an object a failed call ({by}) named"));
        }
    }
}

/// Wrap every `A2` function so a gap call taints its handles, and add the
/// hidden `A2.NoteGap(name, ...)` for calls the table does not bind.
/// Call after all modules are installed and before `dll_objects::finish`, so
/// the wrapper sees the real entity ids.
pub(super) fn wrap(lua: &Lua, ctx: &Shared, a2: &Table) -> mlua::Result<()> {
    let c = ctx.clone();
    a2.set(
        "NoteGap",
        lua.create_function(move |_, args: MultiValue| {
            let mut it = args.into_iter();
            let name = match it.next() {
                Some(Value::String(s)) => s.to_string_lossy().to_string(),
                _ => return Ok(()),
            };
            let rest: Vec<Value> = it.collect();
            let mut c = c.borrow_mut();
            c.gap(&name, &rest);
            c.answerless_read(&name);
            Ok(())
        })?,
    )?;
    let entries: Vec<(String, Function)> = a2
        .pairs::<String, Value>()
        .filter_map(Result::ok)
        .filter_map(|(k, v)| match v {
            Value::Function(f) if k != "NoteGap" => Some((k, f)),
            _ => None,
        })
        .collect();
    for (name, inner) in entries {
        let c = ctx.clone();
        let key = name.clone();
        a2.set(
            name,
            lua.create_function(move |_, args: MultiValue| {
                let before: u32 = c.borrow().unsupported.values().sum();
                let kept: Vec<Value> = args.iter().cloned().collect();
                let out = inner.call::<MultiValue>(args);
                let after: u32 = c.borrow().unsupported.values().sum();
                if out.is_err() || after > before {
                    let mut c = c.borrow_mut();
                    c.gap(&key, &kept);
                    c.answerless_read(&key);
                }
                out
            })?,
        )?;
    }
    Ok(())
}
