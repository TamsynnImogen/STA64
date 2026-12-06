# LUA-05 completion audit and next bindings

Status: historical audit. The adapters of the pre-implementation contract
below are merged, and later slices bound most of the camera, presentation,
alert, speed, target and subsystem edits the old audit listed as blocked on a
`sta_sim` seam (the sim now applies those edits; see `crates/sta_sim` and
`crates/sta_mission/src/api/a2/`). The per-signature state is no longer kept
here: [MMM_API.md](MMM_API.md) and [MISSION_DLL_API.md](MISSION_DLL_API.md) are
generated from the code by `tools/` and say what is bound. The original
workplan's zero-missing gate remains authoritative. A partial binding or an
error-only/no-op stub does not close the parent issue.

## Pre-implementation contract

The now-merged ownership and confinement simulation operations allow these
adapters without changing Core, content, wire formats or gameplay defaults:

- `A2.SetForceOntoMap(id, boolean)`: exactly two arguments, strict unsigned
  integral handle and Boolean. Require a current non-dying object, then queue
  the existing SCRIPT ForceOntoMap edit. Actual capability, map geometry,
  zero/false requests and rearming remain Core decisions. Add no getter or
  guessed flag to WorldView.
- `Entity.forceOntoMap = boolean`: strict Boolean; use a typed deferred action
  for pending entity receipts, retaining actor-local deferred dispatch order and failed
  spawn handling. A resolved non-dying entity uses the same SCRIPT edit. This
  fixes a setter that external ports use.
  This is dispatch order, not cross-player application order: Core still sorts
  commands by player and sequence. Await a refreshed host view when an owner
  order must observe a prior script edit.
- `A2.SetRealTeam(id, team)`: exactly two arguments and unsigned integral values;
  decode the existing configured numbering mode, accepting real slots and
  neutral only. Queue the existing SCRIPT Team edit. Core retains destination,
  target, unfinished-child, production, cargo and victory guards. Do not
  mutate the cached mission view or implement a second ownership algorithm.
  Reads see the previous snapshot until the next host tick.
- `A2.ObjectivesDisplay_Set_Text_From_File(path, resetCompleted)`: exactly two
  arguments, UTF-8 string and strict Boolean. Reuse the merged atomic
  `load_with_completion` helper: true resets, false preserves only completed
  ordinal slots. Reuse its content-reader paths, parse/error/missing-file policy,
  fresh IDs and metadata. No direct filesystem access or duplicate parser.

Native stock A2 wrappers support the confinement Boolean write and real-team
dispatch on existing/non-dying objects. The pinned objective loader and own-image
FO observations support reset-versus-preserve completion. Strict Lua validation,
pending scheduling and diagnosed failures are explicit bridge policies; native
invalid-input/ABI and full runtime parity are not implied.

## Rejected command feedback

Only these new reported edits and the existing Entity.player transfer are
tracked. Each record retains its SCRIPT sequence, operation and an initially
unsubmitted state. Mark submission only when its actual command is drained to
the host. On the next strictly newer view, match SCRIPT rejection events by
sequence, emit a detailed runtime error containing sequence and edit, count a
fixed operation-specific unsupported key, and retire all settled records.
Unsubmitted, unrelated-player and unrelated-sequence events must not generate
false failures; repeated views/events must not duplicate settled diagnostics.
Use the runtime's existing 100-error cap. Do not change spawn receipts, general
command semantics, sim events, saves or replay encoding. The host must deliver
the complete events of its submitted batch with the next view, as already
required for deferred spawns.

Owned source additions are the narrow mission api/a2 modules and tests;
Entity/EntityAction/spawn integration; private edit_feedback state, api/mod and
runtime processing; exact inventory signatures/tests and regenerated report.
The existing omitted-target Mine helper must also use Core's shared
`mineable_def` admission for current and pending targets. SIM-19 separated
background bodies from mining nodes; the mission selector must not keep
choosing a background or resource-less producer which Core will reject.
This adopts the merged capability rule rather than introducing a new policy.
No Core/content/client/network/dependency changes are authorized by this slice.

## What stayed open

Counts of exact and missing signatures were removed from this file; read them
from the generated inventory. The areas that need shared-simulation or content
seams before Lua can bind them honestly, as of the last audit, are: mutable
crew, mutable race, a shield-percent edit for scripts, movement and special-weapon
autonomy edits, heading and angular-velocity edits, entity and player names,
player colour and name in the game setup, a per-player officer limit edit, and
the race list (display names, slots) exposed by content to missions. Script-handle
calls (cinematics, fades, audio and music messages, enter-key waits) need the
script-handle lifecycle contract. Recording a presentation request is not
playback; a binding that only records is listed as such in the inventory.

Assignments the sim has no edit for are accepted and recorded in
`MissionRuntime::unsupported()` instead of aborting the callback with an
"unknown field" error.

Hook callbacks get a hook object with `hook.argument` and `hook.id`, as installed
scripts read them (timer, condition monitor and text-input hooks); a table
argument's fields stay reachable on the hook object, while scalar arguments
must be read as `hook.argument`.
