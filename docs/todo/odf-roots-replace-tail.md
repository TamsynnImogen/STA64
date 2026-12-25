# Replace weapon key tail per game (#2331)

## Follow-ups

- [ ] [FO3] Every instant replacement waits for the weapon's shot timer (started at a random fraction of `shotDelay`), and fires a tick after `replacementInstantDelay` ran out; the cycle counts up past the cycle. STA64 does neither (#2300).
- [x] [FO3] `replacementMaintainOrders`: the 3.x hook keeps its previous record while the craft runs a selection or special attack command, so the new craft gets the command before it; STA64 records the current command only (#2300). (done: `sta_sim` `replacement/orders.rs`)
- [ ] Roots, `warpInSpeed = 0`: a manual activation's resource costs should be tested before the owner destroys itself for lack of energy; STA64 tests them after (`replacement.rs`).
- [x] [FO4 Roots] `replacementMaintainOrders`: commands STA64 has no order for (follow, wormhole travel, resource gifts, decommission, priority repair, a move to the rally point) are not carried, and a scripted patrol path of two points is carried as a patrol (#2300). (done: `sta_sim` `replacement/orders.rs`; rest in docs/todo/sim-replacement-orders.md)
- [?] [FO] `selectMode` 1: does it select results that belong to another player? STA64 selects only the player's own (bench, #1772).
- [ ] [FO3] `selectMode`: the 3.x hook sets the group flag for the first result whatever `selectMode` is; its creation consumer is not traced, and STA64 adds no group there (#2300).
- [ ] [Roots] An order to use a replacement weapon given during a build-queue hold's first delay survives to the release in the hook; STA64 drops it (#2300).
- [?] [Roots] Does a stop or another order clear a kept order to use a replacement weapon (given short of special energy)? STA64 keeps it until the energy is there, the hold drops it or its target is gone (#2300).
- [x] [FO] `warpIn` flight, `warpInSpeed` sentinel and `replacement#Class#Position` under warp-in (#2329). (done in #2329 and #2529: `sta_sim` `warp_in.rs`; its interims are in docs/todo/odf-warp-in-flight.md)
