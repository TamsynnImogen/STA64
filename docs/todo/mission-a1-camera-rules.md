# Armada I mission camera, fade and fleet-wide order calls follow the original (#2028 C1)

## Needs your check

- [?] `CineractiveShotTrackLeft` (#2028 C1): the latch rule (in front, left of centre, moving left) is read from the executable, static; its lag and latch constants are not established, and which side counts as left on screen follows the shot model's eye frame. No stock mission calls it, so no frame was taken: check it on a bench scene where a ship crosses a fixed camera.
- [?] `CineractiveTargetOffset` (#2028 C1): no headless frame was taken (no stock mission calls it); check that a target offset of (0, 10, 0) aims above the target in the client.
- [?] `SetPathSegmentSpeedModifier` (#2028 C1): the factors apply only while constant speed is on, and `CineractiveConstantSpeed(true)` builds a fresh list of ones each time (read from the executable, static, for the list's construction; whether the engine reads the list without constant speed is not established).

## Follow-ups

- [ ] A1 `InQueue` (#2028 C1): the queue stage is also set outside wormholes (yard launch and docking, by the engine's dequeue code). Docking lines done by mission/compromised-and-queue; the yard launch is left there.
- [ ] A1 `AttackMainEnemyBase` (#2028 C1): what the engine targets when the strategic map has no enemy station is not established; STA64 gives no order then.
- [x] A1 `Add_Team_To_Group` (#2028 C1): adds the team's rule-engine character to a rule-engine group whose callbacks may attach AI rules; STA64 keeps bookkeeping only (AI note on #916). (accepted: Bookkeeping-only Add_Team_To_Group is a known deviation)
