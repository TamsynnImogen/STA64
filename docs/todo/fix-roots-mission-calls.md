# Mission fleets form up on their centre ship; the Admiral's Log and the team charge follow the script (PR #3036)

## Needs your check

- [?] A siege fleet in a stock mission lines up at the end of its gathering around one of its own ships, and a fleet whose ships stand far apart lines up in several groups (bench #2946).
- [?] After a stock mission with a cutscene, the Admiral's Log lists none of the ships the script took out of it.
- [?] `TeamKamikaze` in a stock mission: the team's remaining warships charge the player's base, and its freighters, construction ships and yards without engines blow up.
- [?] `RemoveFromAdLog`: does the original also take the ship's losses, kills and battle rows out of the log? STA64 removes only the Ships screen entries and the built counts.
- [?] `TeamKamikaze`: does every station class of the install blow up in the original? In STA64 a station blows up by class only with `is_starbase` (or as `evolver`, `constructionrig`, `freighter`, `cargo_ship`); any other station, a yard included, only when its engines or life support are out or its class has none.
- [?] AI switch of a mission (`SetAIEnabled` and the like): what do the yards of a disabled team do with builds already queued? Not read from the executable.

## Follow-ups

- [ ] `AddToAdLog` on a ship that is in the log: the original appends a second record (the ship is listed twice); STA64 does nothing. The Fleet Operations hook's skip byte and override id around the record are not read.
- [x] `TeamKamikaze`: the team's computer player is not told that its ships left its planner beyond the special-forces flag. An order of the computer player in the same update can override the charge, and members of a strike force stay with the planner. (done in fix/mission-calls-2: a script's order stands against the computer player's in the same update. Strike-force members stay with their force, as in the original, which takes no marked ship out of its fleets; read from the executable, static)
- [x] `SetAngularVelocity` keeps the yaw rate only (pitch and roll are dropped), stores it only with the engines off, and does not spin derelict or dying hulks (`api/a2/orders.rs`, `sta_sim::kinematics::placement`). Needs a three-axis spin in the sim and the renderer. (done in fix/mission-calls-2: `sta_sim::kinematics::tumble`)
- [x] `ResetStrategyCycle` in the Armada II family forces the next plan at once but does not restart the per-team schedule of the map, goal and matching passes, which the engine's cycle counter does (`sta_ai::skirmish::goals`). (done in fix/mission-calls-2: the cycle starts again, and no team plans at once; read from the executable, static)
- [ ] Roots Lua, differences found in the recount and tracked nowhere: `officers` of a resource node reads 0 and drops a write (the original stores it); a write to `colonists`, `initialColonists` or `initialPopulation` of a colony ship without an order is dropped; `cargoName` is found by the goods' value and `currentCargo` answers 0 with goods aboard; `Map.getVisibility` does not ask whether the match has shroud or fog.
- [ ] `Entity.builder`, `Entity.buildClass` and `Producer.constructionObject` answer the station under construction in place of the original's construction object: record it in `docs/DIFFERENCES.md` or build the object.
