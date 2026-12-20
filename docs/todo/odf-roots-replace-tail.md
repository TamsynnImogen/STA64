# Replace weapon key tail per game (#2331)

## Follow-ups

- [ ] [FO3] Every instant replacement waits for the weapon's shot timer (started at a random fraction of `shotDelay`), and fires a tick after `replacementInstantDelay` ran out; the cycle counts up past the cycle. STA64 does neither (#2300).
- [ ] [FO3] `replacementMaintainOrders`: the 3.x hook's re-issue filter was not traced apart from the 4.x one; trace it and grade FO3 (#2300).
- [ ] [Roots] A manual activation short of special energy is not dropped: the request stays and fires once the energy is there (read from the hook, static). STA64 refuses it (#2300).
- [ ] [Roots] With `warpInSpeed` 0 the hook tests the resource costs of a manual activation before the self-destruction; STA64 tests the energy first (#2300).
- [ ] [FO4 Roots] `replacementMaintainOrders`: commands STA64 has no order for (follow, wormhole travel, resource gifts, decommission, priority repair, a move to the rally point) are not carried, and a scripted patrol path of two points is carried as a patrol (#2300).
- [ ] [FO] `selectMode` 0 and 1: every result selected (1: always), the first in the source's numbered group; STA64 hands the selection to the first result only. Roots data does not reach it (#2300).
- [ ] [FO] `warpIn` flight, `warpInSpeed` sentinel and `replacement#Class#Position` under warp-in (#2329).
