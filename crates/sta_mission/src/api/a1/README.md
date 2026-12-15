# LUA-06 Armada I mission calls (`A1` table)

The stock Armada I missions import 213 engine functions by name from
`Armada.exe` (`docs/MISSION_DLL_API.md`). 41 are the DLLs' own plumbing (hot
and timer variables, save/load, rule registration): plain Lua variables,
monitors and tables here. The other 172 imported
signatures are bound as `A1.<Name>`, one Lua function per name, with overloads
selected by argument count and type. The table also exposes the original
`PlayCinematicMovie` export, host completion reports and `A1.paths`.

Arguments are strict: exact arity, integral handles, finite numbers, strict
booleans. A malformed call is a Lua error and queues nothing. `BuildObject`
and `ReplaceObject` return a handle (`>= 0x40000000`) that resolves to an
entity when its spawn receipt arrives. Armada I object lookups reuse that
handle for the lifetime of the object so mission scripts can compare it
directly. Reads see the last world snapshot, as for `A2`.

## What each call does

- **Same operation as A2, reused** (the `A2` binding is called, errors say
  `A1.`): `RemoveObject CraftCannotDie IsAlive IsCompromised Exists DoesNotExist Cloak
  Decloak ImmediateCloak DisableWeapons DisableEngines SetSpecialEnergy
  IsVisibleToTeam GetRealTeam SetRealTeam SetPerceivedTeam
  ObjectivesDisplay_Set_Visibility`, and `GetNearestStarbase` uses
  `A2.IsStation`. `CraftCannotDie` with a nil or 0 handle is a silent no-op (LUA-23). When no
  overload of a call fits, the error is the best-matching overload's.
  `ObjectivesDisplay_Set_Text_From_File(file)` calls the A2 loader with
  `resetCompleted = true` (a fresh load).
- **Sim-backed**: orders as the unit's owner (`Goto Stop Attack(unit, unit)
  Mine Build StopAllShips`), SCRIPT edits (`SetImpulseSpeed`, alerts,
  `DisableShieldGenerator`, `SetDilithium`/`AddDilithium`,
  `RemoveAllObjects`, `RemoveAllCraft`, `BuildObject`), and reads of the
  view (`GetHandle GetLocation GetDistance GetShieldPercent GetCrew
  CountUnits* CountVisibleUnits* GetNearest* IsValid IsExploding GetTime`).
- **Presentation** (`Edit::Present`, no client consumer yet): bridge scenes and
  movies, cineractive mode and shots, fades, titles, audio messages, minimap
  messages, credits, grid, billboards, transporter effect, starfield. Typed
  where the seam has a variant (`Movie`, `StopMovie`, `Cineractive`, `Fade`,
  `Title`, `RemoveTitle`, `Sound`, `StopSound`, `Effect`), otherwise
  `Presentation::Call` named `A1.<Name>` with the arguments in call order.
- **Seam gaps**: see below.

## Bridge scenes (for MED-03 and the bridge display)

| call | event |
|---|---|
| `PreLoadBridgeScene(type)` | `Call A1.PreLoadBridgeScene [Int type, Text race]` |
| `SetBridgeSceneRace(type)` | `Call A1.SetBridgeSceneRace [Int type, Text race]` |
| `ShowBridgeScene(bool)` | `Call A1.ShowBridgeScene [Bool]` |
| `ShowBridgeOnScreen(bool)` | `Call A1.ShowBridgeOnScreen [Bool]` |
| `PlayBridgeMovie(name, int)` | `BridgeMovie { name, plays }`. A positive count gives the number of plays. A negative count loops until stopped. Zero shows the first frame. |
| `PlayCinematicMovie(name, int)` | Draws in the tactical HUD panel and uses the same play count and active movie state as `PlayBridgeMovie`. |
| `StopMovie()` | `StopBridgeMovie` |
| `IsMoviePlaying()` | True while the shared movie is active, until `StopMovie` or the host's `A1.MovieDone()`. |

The race text is empty for type 0 (no `Text` argument is sent).

## Evidence grade

Argument shapes: read from the DLL import signatures. The bridge type to race
mapping, the title/subtitle rectangle layout and the shield fraction scale
were measured on the install's mission DLLs; details live outside the
repository. Everything under "Not measured" is a guess flagged in the code.

## Which calls do what

"Callable" in `docs/MISSION_DLL_API.md` only means the name and signature are
bound. The generated summary splits them: working (sim- or view-backed),
presentation events with no consumer yet, retained-and-counted requests with
no effect, and calls that always raise for lack of world-view data.

## Not measured (guesses are flagged in the code comments)

The meaning of bridge type 0, the `TeamRelation` values,
the `IsCompromised` rule (A2's, shared; read statically from both
executables). `FailMission` / `SucceedMission` take the mission time the end
is due at, on the game clock (read from the executable, static).

## Seams the host fills

- **`A1.paths`**: `name -> { {x=,y=,z=}, ... }`. The API holds no map data.
  `Goto(unit, path)`, `BuildObject(odf, team, path, n)`, `GetLocation(path, i)`,
  `GetDistance(unit, path, i)` and `CountUnitsNearPoint` read it. A missing
  host table is an error naming `A1.paths`.
- **Completion**: `A1.MovieDone()` and `A1.AudioMessageDone(id)` (not DLL
  calls) tell the runtime the client finished. Until then a movie or an audio
  message counts as playing until stopped.
- **Labels**: `GetHandle(label)` uses the existing label map (`MissionConfig::labels`).

## Held calls, gone objects and order state (LUA-17)

- `BuildObject` with team 0 takes any unit class, craft and stations included (read from data:
  stock victory cutscenes build story objects that way). `Entity.add` and `A2.BuildObject` keep
  their rule that the neutral owner holds only resources and props.
- A void order, setter or camera call given a `BuildObject` handle that is still pending is
  held and replayed after the spawn receipt, as on `A2` (`hold.rs`).
- `AI_Attack(unit, target | point)` / `AI_Attack(unit)` is A2's order of the same name: the
  first argument is a unit handle (read from data, Federation 1).
- `InQueue(unit)` answers whether the craft stands in a queue (queue stage above zero; read
  from the executable, static; flying under orders and the gate queue measured): a wormhole
  gate's entry or exit queue, a repair yard's line or a resource-transfer berth's line
  (`WorldView::dock_queued`). The yard-launch queue of a new craft is not covered. A handle
  that names nothing live answers false (read from the executable, static).
- `InStopMode(unit)` reads the live craft's stop state. `InAttackMode(unit)` reads the
  regular or tactical attack state, including the approach before the first shot.

## LUA-30 (sim-backed)

`DestroyCritical` and the five `Destroy<System>` calls apply shield-bypassing hits on live craft and stations.
Critical hits enter the dying phase. System hits use the stock subsystem and crew damage rules.
`Attack(unit, Vector)` and `GetAttackLocation` use the same point rules as A2.
`ReplaceObject` retains the owner's placement and heading, and returns a pending handle for the new object.
The damage and replacement rules come from static executable evidence.

## Warp speed (LUA-31)

`SetWarpSpeed(unit, v)` and `ResetWarpSpeed(unit)` send `Edit::WarpSpeed` (the craft's absolute warp
speed; reset restores the class value); `GetWarpSpeed(unit)` answers the current value and
`GetImpulseSpeed(unit)` is the Armada II getter under this name. A live craft only: anything else does
nothing and the getters answer 0. The sim keeps the value between 0 and 1000, saves it per unit, resets it
(with the impulse speed) at the end of a cineractive, and flies a keyed craft's aligned far leg at it even
below impulse; at or below a crawl a craft has no warp leg (rule from the executable, static; not measured;
see `sta_sim::warp_override`). `GetWarpSpeed` sees both queued and submitted edits, including resets
at the end of a cineractive. With no pending edit it reads the view, then the class default.

`ObstacleAvoidence(on)` is accepted and changes nothing: the engine's switch only reaches a
steering step that stock Armada I's `RTS_CFG.h` leaves off (`OBSTACLE_AVOIDANCE`; read from the
executable, static, and from data; measured on the original).

`GetHandle` on a scenery prop's label returns a handle that names its place for
`CineractiveShot`. A scenery light's handle lets `EnableLight` change the lighting.
The switch survives a save and reload.
Labelled asteroid fields also supply their current belt position to
`GetLocation` and `GetDistance`.

`AttackMainEnemyBase(craft, aiAttack)` uses the strategic map cell with the most
enemy stations and requires the special-forces flag. `aiAttack` true gives the AI attack
order on that point (the tactical point attack), false the plain point attack (read from the
executable, static).

`LinkWormHoles(a, b)`, `SetWormholeTeam(gate, team)` and `EnableWormholeTravel(team, on)` are not
gaps (#1480): each sends `Edit::Wormhole` (`api/a1/wormholes.rs`; rules in `sta_sim::wormholes::links`).

## Not available until a sim seam exists

Writes are retained as `Call A1.<Name>` and counted in `unsupported()` (also `Load_Rules` and
`Load_Action_Scripts`, which load nothing and answer -1, the original's failure value). `SetRelation(a, b, r)` is not a
gap: it sends `Edit::SetRelation` (SIM-63; 0 enemy, 1 neutral, 2 ally, a's view of b only). The gaps:
`SetPosition PointAt
Special_Attack SetSpecialWeaponAttackInterval
AllowMultipleSpecialWeaponFire SetSpecialForcesFlag TransferFlag
RecruitSpecialForces SetRace
SetOfficers AddOfficers SetTeamCrew AddCrew SetCrew`.

The AI switches `DisableAllAITeams EnableAllAITeams DisableTeam EnableTeam SetIsAITeam` are not
gaps (LUA-20): each queues one request for the host's AI hub (`MissionRuntime::take_ai_requests`,
`api/ai_switch.rs`; rules and grades in `sta_ai::mission`), and retains `Presentation::Call("A1.<name>")`
as the A2 calls do. An invalid team number raises, as everywhere in A1 (A2 treats it as the original's no-op);
`NEUTRAL` is a valid team and queues a request the hub drops. A host that takes no requests lists untaken
switches in `unsupported()` as `AI.<call>`. `ResetStrategyCycle` is not exported by
Armada I.

Queries raise an error naming the missing data (`hot_float_value`).
`InQueue`, `UnderAttack`, `GetAllyShipAttacks`, `GetAllyStationAttacks` and
`IsThereARomulanSpyOnShip` read the view (see above and `seams.rs`).

`GetTranswarpExitWormhole` returns the sensor station's active exit handle. It
returns zero when the station has no active exit. `GetNearestTranswarpGate`
finds the closest live sensor array marked `isTranswarpGate` in the map plane,
excluding the object used as the search origin.

`GetDilithiumOnFreighter` reads the carried dilithium and returns `-1` if
the handle names no live freighter.

`AI_Team_Load_AIP` queues the file like `Player:loadAIP` for the host's AI seats (AI-06).
`CineractiveStart/End` set the shared `Cineractive.active` singleton.
`CreateSpecialFlag` and the flag edits use simulation state. `GetLocationOfFlag`
reports the current carrier or returns a null handle. Player special transport
uses the directional relation, range, shield and recipient rules read from the
original executable. An authored recipient restriction waits for the spawn
receipt when it names a ship the script just built.

No stock mission was run through this table; the tests use fake content.

`GroupNew`, `GroupDelete` and `Add_Team_To_Group` are runtime bookkeeping only. In the original,
`Add_Team_To_Group(team, group)` adds the team's rule-engine character to one of the rule engine's
own groups, whose callbacks may attach AI rules (read from the executable, static); no stock
mission calls it, and STA64's AI does not read the groups (noted on the AI issue).
`AddDilithium`/`SetDilithium` chain within a tick (writes are absolute; the view is a snapshot).

## Camera shots and fades (#2028 C1)

`FadeIn/FadeOut(seconds, delay, colour)`: a colour other than 0 is white, 0 black; the call sets
the screen at once to the fade's start (covered for a fade in, clear for a fade out) and the fade
runs after the delay. `CineractiveShot` takes all twelve forms (eye: object, `(path, int)` point,
`(path, float)` speed; target: the same or a `bool`), `CineractiveCameraOffset` and
`CineractiveTargetOffset` the fixed and path forms, and `CineractiveShotTrackLeft` reads its start
point from the eye path (an original bug, kept). The rules are the shared shot model,
`crate::cineractive` (read from the executable, static).

## Fleet-wide orders

`StopAllShips(team, odf, flagged, skipStarbases)` is `CommandAllShips(STOP, ...)`: live craft that
are not derelicts, special-forces craft only when `flagged`, and no class marked `is_starbase` when
`skipStarbases` (read from the executable, static; `mod_actions.rs`).

## Orders: the trailing integer

The trailing `int` of `Goto` (both forms), `Stop` and `Attack(unit, target, int)` is validated and
ignored: the engine's bodies never read it (read from the executable, static).

## State queries for mods (#2028, B7a)

No stock mission imports these; rules in `unit_state.rs` and `api/state_queries.rs` (read from the
executable, static): the fifteen `<System>Active/Disabled/Destroyed` calls, the six
`Is[Un]Confirmed<Relation>` calls, `GetPerceivedTeam` (0 for no live object), `IsAITeam`,
`IsEnabled` (from the host's AI hub, `MissionRuntime::attach_ai_hub`), `GetTeamCrew`,
`GetMaxCrew(team)` (truncated), `GetOfficers` (the free pool), `GetMaxOfficers`, `IsOdf` (the stem,
case ignored: `name.odf` never matches), `IsRace` (case ignored) and `GetSpecialEnergy` (a 0..1
fraction, -1 for no live craft, while `SetSpecialEnergy` takes absolute energy).

The sight checks (`IsVisibleToTeam`, `CountVisibleUnits`, the `...Near...` counts and nearest searches
with a viewing team, `GetNearestEnemy`) use the team's own scan: a confirmed ally's sight does not
count (read from the executable, static; same as Armada II). `CountVisibleUnits(viewer, team,
perceived, odf)` is the near-object counter at any distance: with `perceived` and a team, the perceived
team must match as well; derelicts are left out.

## Proximity searches and nebula handles (#1485)

The `...Near...` counts and the nearest searches follow the executable (read, static; not measured):
a real-team filter (-1 any), ground-plane distance (a negative radius is unlimited), derelicts left
out, the centre object counted by the counts, `CountUnitsNearPoint`'s last argument the point index,
the `CountVisible*`/`GetNearestObject*` `bool` a perceived-team match and the `GetNearestObject*` `int`
a team that must see the object; each answers 0 for a handle naming nothing live. Rules in
`proximity.rs`. `GetHandle` compares labels exactly, case included, units first, then the map's
labelled nebulae; `RemoveObject` and `SetPosition` on a nebula's handle send `Edit::Region`, and
`RemoveObject`/`SetPosition` on a handle naming nothing live do nothing (`regions.rs`).

## Searches and counts for mods (#2028, B7a)

`GetNearestObject`, `GetNearestVehicle` (handle and path forms), `GetNearestShipyard`,
`GetNearestRepairFacility`, `CountUnitsInRectangle`, `CountVisibleUnitsNearPoint` and `FindGameEvent`
follow the executable (read, static); no stock mission imports them. `FindGameEvent` numbers every
block of the events file, a repeated name too; `GetNearestVehicle` keeps ships only (Armada I's craft
bit members are not read). Rules in `searches.rs` and the
shared `api/area_search.rs`. The nearest-object calls answer 0 for a dead centre where the original
crashes (a deliberate deviation). `strength_team_1/2` called as functions answer the team's summed pool
maximum at the call; the converted missions read the engine variables (`a2/team_strength.rs`, now also
for Armada I).

## Script pause

`PauseSimulation` / `UnpauseSimulation` send `Edit::ScriptPause` (`sta_sim` `script_pause`). Measured on the
original: while paused nothing moves, fires, recharges or builds and the game clock stands still, so `GetTime`,
cooldowns and timed effects keep their time. The mission's rules, scripts and timers run on, an
object built then is there at once and an order given then is carried out after the pause.

## Dead-handle answers (LUA-21)

`Goto` and `Attack` do nothing when the unit they name is gone or dying, or the target is gone; `Attack` also
does nothing for a dying target, while `Goto` to a dying target (still in the world) ends the unit's order and it
stops (measured on the original). `GetDistance` (both forms), `GetRealShieldPercent`, `GetCrew` and `GetLocation(handle)` answer the
executable's constants for a handle that names nothing live (1e30, -33.0, -1.0, the zero vector),
instead of raising. Both `GetDistance` overloads measure distance on the map plane. The path form returns
1e30 for a missing handle or path and clamps the point index to the path's first or last point. These rules
come from the executable. Pending `BuildObject` tokens
still raise. A handle that was never alive because of a gap, or that an earlier failed call named, is noted as a
tainted read (LUA-13); one that was alive and is destroyed answers cleanly.

`IsDerelict(object)` (LUA-26) is the A2 binding under the A1 name: true for a gone, dying or non-craft
handle, else the derelict test on the view's crew pair (see `a2/conditions/derelict.rs`: the whole A1 profile
has no casualty model, so a crew edit never latches or tops up there). A pending `BuildObject` handle
raises ("still being built"), a failed or unknown one answers true. Read from the executable, static.

## Exports for mods and plumbing ignored on purpose (#2028, B7b)

`mod_actions.rs`. No stock mission imports these. Rules read from the executable, static.

- **Accepted and ignored on purpose** (no command, no request, not counted): `Log_Message`, `Trash_Rules`,
  `Trash_Action_Scripts`, `LoadScriptUtils`, `SaveScriptUtils`, `PostLoadScriptUtils`, `in`, `out` (the
  save calls and `in` / `out` answer true), `add_unit_to_group`, `remove_unit_from_group` (the rule engine's
  own groups, not unit handles). Tested to change nothing. `Load_Rules` / `Load_Action_Scripts` stay counted
  gaps and answer -1, the original's failure status.
- **Same operation as A2:** `DisableLifeSupport`, `DisableSensors`, `GetRepair`, `Scout`, `HideObject`,
  `SetPathType` (one path-type table for both bindings; `Patrol` marks its path too).
  `CommandAllShips` takes Armada I's command numbers: STOP 2, ATTACK 5 and AI_ATTACK 7 (both an attack on
  what the craft sees); other commands are counted and raise.
- **Presentation requests:** `AddBillboardEffect` (first per object until `RemoveBillboardEffect`),
  `TriggerGameEvent` (the object may be dying; a negative index names no event).
