# Mission fleets form up on their centre ship; the Admiral's Log and the team charge follow the script (PR #3036)

## Needs your check

- [?] A siege fleet in a stock mission lines up at the end of its gathering around one of its own ships, and a fleet whose ships stand far apart lines up in several groups (bench #2946).
- [?] After a stock mission with a cutscene, the Admiral's Log lists none of the ships the script took out of it.
- [?] `TeamKamikaze` in a stock mission: the team's remaining warships charge the player's base and its freighters and yards blow up.

## Follow-ups

- [ ] `RemoveFromAdLog`: only the Ships screen entries and the built counts follow the removal. Whether the engine also takes the ship's losses, kills and battle rows from the same records is not read.
- [ ] `AddToAdLog` on a ship that is in the log: the original appends a second record (the ship is listed twice); STA64 does nothing. The Fleet Operations hook's skip byte and override id around the record are not read.
- [ ] `TeamKamikaze`: a station without `is_starbase` blows up only when its class has no engines or life support; whether every stock station class reads so in the engine is not checked against an install. The team's computer player is not told that its ships left its planner beyond the special-forces flag.
- [ ] Mission fleets act one update late where the engine acts at once: the form-up's groups are made from the positions of the update before the sim makes its own (`api/a2/fleets/store.rs`), and the halt after the leader's loss comes one update after the sim's takeover. Kept on purpose, it needs a row in `docs/DIFFERENCES.md` (as `buildFreighter` has).
- [ ] Mission fleets: a leader is chosen again as the first live member, where the engine takes the lowest slot rank of the formation; without a computer-player hub only the mission's own seat counts as human for the rule that a player's order takes a ship out. Both lines were removed in the backlog sweep without a new home.
- [ ] `SetAngularVelocity` keeps the yaw rate only (pitch and roll are dropped), stores it only with the engines off, and does not spin derelict or dying hulks (`api/a2/orders.rs`, `sta_sim::kinematics::placement`). Needs a three-axis spin in the sim and the renderer.
- [ ] `ResetStrategyCycle` in the Armada II family forces the next plan at once but does not restart the per-team schedule of the map, goal and matching passes, which the engine's cycle counter does (`sta_ai::skirmish::goals`).
- [ ] Roots Lua, differences found in the recount and tracked nowhere: `officers` of a resource node reads 0 and drops a write (the original stores it); a write to `colonists`, `initialColonists` or `initialPopulation` of a colony ship without an order is dropped; `cargoName` is found by the goods' value and `currentCargo` answers 0 with goods aboard; `Map.getVisibility` does not ask whether the match has shroud or fog.
- [ ] `Entity.builder`, `Entity.buildClass` and `Producer.constructionObject` answer the station under construction in place of the original's construction object: record it in `docs/DIFFERENCES.md` or build the object.
