# Armada I mission camera, fade and fleet-wide order calls follow the original (#2028 C1)

## Needs your check

- [?] `CineractiveShotTrackLeft` (#2028 C1): the latch rule (in front, left of centre, moving left) is read from the executable, static; its lag and latch constants are not established, and which side counts as left on screen follows the shot model's eye frame. No stock mission calls it, so no frame was taken: check it on a bench scene where a ship crosses a fixed camera.
- [?] `CineractiveTargetOffset` (#2028 C1): no headless frame was taken (no stock mission calls it); check that a target offset of (0, 10, 0) aims above the target in the client.
- [?] `SetPathSegmentSpeedModifier` (#2028 C1): Cinematic path speed (bench): with constant speed off, apply a segment speed modifier and see whether that segment's timing changes. (settled: A segment speed modifier multiplies that segment's factor in place, only for an index inside the current list; switching constant speed on or off rebuilds the list from scratch (so earlier modifiers are lost); read from the executable, static)

## Follow-ups

- [ ] A1 `InQueue` (#2028 C1): the queue stage is also set outside wormholes (yard launch and docking, by the engine's dequeue code). Docking lines done by mission/compromised-and-queue; the yard launch is left there.
- [ ] A1 `AttackMainEnemyBase` (#2028 C1): Armada I AttackMainEnemyBase: give the attack-move to the centre of the main-enemy-base cell on the team AI's strategic map whenever the craft passes the gate, also on a map where the enemy has no station (STA64 gives no order then); confirm on the bench (#1772). (settled: Armada I gives the order whenever the craft passes the gate (live craft, not dying, scripted-orders flag set): an attack-move (or tactical attack) to the centre of the main-enemy-base cell recorded on the team AI's strategic map; there is no separate case for a map without an enemy station; read from the executable, static)
- [ ] A1 `Add_Team_To_Group` (#2028 C1): adds the team's rule-engine character to a rule-engine group whose callbacks may attach AI rules; STA64 keeps bookkeeping only (AI note on #916, closed; AI work now #2050).
