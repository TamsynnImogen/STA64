# A mission's orders do what the original's do: every engine command, three-axis spins, special shots at unseen targets

## Needs your check

- [?] A derelict a stock mission sets spinning (Armada II or Roots) turns smoothly about the axes the original turns it about, and in the same direction. The direction of a positive pitch and roll is inferred from the yaw's.
- [?] `TeamKamikaze` in a stock mission: ships of a running strike force charge at once and are not called back in the same moment.
- [?] `ResetStrategyCycle` in a stock mission: the computer players go on planning within one cycle after it.

## Follow-ups

- [ ] A script's go command toward an object (`Goto(unit, object)`, `SetCommandWhatWhoVO` and `SetCommandWhatWhoParamVO` with a move command): the original heads for where the object is on every update, follows a ship until another order or the ship's loss, and stops within arrival distance of a station; the command keeps answering go (read from the executable, static). STA64 flies to where the object was when the call was made. Needs an order of its own in the sim that reuses the guard's station keeping, so that a group following one ship does not press on it, with a defined end for the target's death, cloak, change of owner, warp, wormhole and carry-off.
- [ ] A computer player's idle freighter in a skirmish: the original sends one with damage or few crew to a yard before it mines again (read from the executable, static); STA64 mines at once.
- [ ] A special-forces ship in an ordinary (non-strike) fleet of the computer player leaves the fleet in STA64; the original keeps it (read from the executable, static).
- [ ] Fleet Operations 3: whether its hook's terrain artillery asks sight of a commanded target is not read; Fleet Operations 4 and Roots use the stock hit tests, which do not (`sta_sim::specials::rules`).
- [ ] A match with fog and shroud both off: the original marks every node as seen for every team (read from the executable, static), so a freighter picks the nearest of all. The sim is not told of the setting (it is the client's, not in `GameOptions`) and counts only nodes the team's own sensors have covered.
- [ ] Armada I: whether a script's order stands against the computer player's in the same update is not read; the computer player's wins (`sta_ai::skirmish::rules`).
