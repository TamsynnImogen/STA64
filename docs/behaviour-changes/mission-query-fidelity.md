# PR #2031: mission query calls follow each game (counts, distances, timers, no-op calls)

Evidence grade for every row: read from the executable, static (stock Armada II for the
`A2` rows, which Fleet Operations and the Roots mission DLL host run unchanged; the Roots
engine and its Lua loader for the Roots rows). Nothing measured in game.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `HasTimeElapsed(t)` | A2, FO, Roots DLL host | true at mission time `t` or later | true only once the time is strictly past `t` | the engine compares with `>` |
| `GetDistance(a, b)` and `GetDistance(object, path, i)` | A2, FO, Roots DLL host | 3D distance | ground-plane distance (x and z) | the engine reads x and z only |
| `CountVisibleUnits(observer, team, bool, odf)` | A2, FO, Roots DLL host | bool ignored; derelicts counted | bool false compares the real team, true the perceived team; derelict craft skipped | the engine's loop selects the team field by the bool and skips derelicts |
| `CountStations(team)`, `AllStationsDestroyed(team)` | A2, FO, Roots DLL host | -1 meant any team; a number no seat has raised; derelicts counted | exact team compare: -1 or an unseated number counts nothing; derelicts skipped | the engine compares the team field exactly and tests the derelict byte |
| `GetNearestObjectNearPosition`, `GetNearestObjectNearMe` | A2, FO, Roots DLL host | derelict craft could be found | derelict craft skipped | the engine tests the derelict byte |
| `GetFirstCraft`, `GetNextCraft` | A2, FO, Roots DLL host | dying craft skipped | dying craft listed | the walk has no dying test (the engine's other walks of the same list test it themselves) |
| `ExplodeNow(h)` | A2, FO, Roots DLL host | any present object destroyed | only a craft (ships, stations, `planet`-class planets, mine arrays); anything else does nothing | the engine tests the craft type bit |
| `GetNearestEnemy(h, r)` | A2, FO, Roots DLL host | any unit could be found (background objects, fields, wormholes) | craft only (ships, stations, `planet`-class planets, mine arrays) | the engine's candidates carry the craft type bit |
| path names (`Goto`, `Patrol`, `PointAt`, `SetPosition`, `BuildObject`, `GetLocation`) | A2, FO, Roots DLL host | exact match, else the one name matching ignoring case; two such names raised | exact match only, case included | the engine's path lookup is exact and case-sensitive |
| `SetPosition(h, path[, i])` on a path the map lacks | A2, FO, Roots DLL host | raised and was counted | does nothing (an absent-path note) | the engine's null lookup returns |
| `GetLocation(path, i)` on a path of no points | A2, FO, Roots DLL host | raised and was counted | the zero vector | the engine's bounds test fails and it returns its default vector |
| `SetCommandWhatWhoWhereVO` with an unknown ODF | A2, FO, Roots DLL host | raised | does nothing | the engine's class lookup is null and it returns |
| `SetImpulseSpeed(h, v)` with a negative `v` | A2, FO, Roots DLL host | raised | passed on; the sim keeps it at its held floor, as for 0 | the engine has no range check |
| `IsVisibleToTeam(h, team)` with a team number no seat has | A2, FO, Roots DLL host | raised | false; the number is taken modulo 32 | the engine tests bit `team` of a 32-bit mask |
| setters on a handle naming nothing live (`SetForceOntoMap`, `SetRealTeam`, `SetPerceivedTeam`, `DisableEngines`, `DisableWeapons`, `DisableShieldGenerator`, `DisableLifeSupport`, `DisableSensors`, `SetShieldPercent`, `SetMaxShields`, `Damage<System>`, `SetPlanetCivPop`) | A2, FO, Roots DLL host | raised ("is not alive") | do nothing | the engine's object guard returns before the write |
| `Entity.hullValue`, `Entity.maxHull` of a handle naming nothing live | Roots | 0 | -1.0 | the loader's getters return -1.0 |
| `Entity.add(odf, ...)` with an ODF that is not found | Roots | raised | returns nil; reported as unsupported | the loader logs and returns nil |
