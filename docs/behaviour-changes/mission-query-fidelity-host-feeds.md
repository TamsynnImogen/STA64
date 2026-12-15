# PR #2048: Mission queries and host feeds follow each game

Evidence grade: read from the executable, static (and the Roots loader's published source for `Entity.hull`).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `SetMetal`/`AddMetal` and the dilithium, latinum, biomatter pairs | Armada II family | clamped to 0..1e9 | clamped to 0..`RTS_CFG.h` `MAX_<resource>` (1e9 only when the header lacks the key) | the engine clamps to the configured maximum |
| Roots `Entity.hull` read | Roots Lua | hit points | `hullValue / maxHull`; 1.0 for a handle naming nothing live | the loader's getter is that fraction |
| Roots `Entity.hull = v` | Roots Lua | absolute hit points, clamped to the maximum, 0 destroys | `hullValue = v * maxHull`: no upper clamp, 0 does not destroy, an invincible unit ignores a lower value | the loader's setter calls the hit-point setter with the scaled value |
| `GetAttackLocation(a, b)`, `a` names nothing | Armada II family | raised, counted as a gap | zero vector; a dying object counts as there | the engine's constant vector; its guard tests existence only |
| `GetRealTeam` / `GetOriginalRace` on a dead handle | Armada II family | raised | team 0 / nil | the engine's guard constants |
| `SetSpecialEnergy` on a dead handle; on a unit without an energy pool | Armada II family | raised | does nothing; counted as unsupported | the engine's guard returns |
| `CountVisibleUnitsNearObject(h, r, team, perceived, odf)` | Armada II family | perceived flag ignored, derelicts counted, `h` left out, sight of `h`'s owner | perceived team must match as well as the real one; derelicts left out; `h` itself counted | the engine's body |
| `GetNearestVehicle` | Armada II family | ships only | any Craft: ships, stations, `planet`-class planets, mine arrays | the engine's craft bit |
| `GetNearestRepairFacility` | Armada II family | shipyards and build yards | also starbases whose ODF sets `repairFacility` | starbases are on the engine's yard list |
| `FindGameEvent` after a repeated event name | all | a repeated name took no number, later events shifted down | every block takes a number | the engine numbers every block it reads |
| `IsShipAliveAndOffMap` on the map's edge | Armada II family | on the map | off the map | the engine tests strictly inside |
| `CraftCannotDie`, `SetCurrentHealth`, `DestroyCritical`, `SetCanBeDecommissioned` on a `planet`-class planet or mine array | Armada II family | did nothing unless STA64 classed it a craft or station | act on it | the engine's craft bit covers its whole Craft class tree |
| `MonitorInputControls(fn)` | Armada II family | counted as unsupported, never called | accepted and never called (not counted) | deliberate deviation: the original calls it every frame with the local player's input, and per-client input must not reach lockstep mission Lua (multiplayer and replays) |
| `GetInputControlPointer(name)` | Armada II family | reads 0 (no host filled the table) | reads 0, by rule | deliberate deviation for the same reason; the original reads the local player's controls |
