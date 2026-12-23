# Computer scouts roam and take refuge in nebulae (Armada II family)

## Needs your check

- [?] Armada II family skirmish: a computer player's scouts that left on the scout order stay where they were sent when the plan in force has no `scoutRandomlyRatio` (stock Armada II's base plan), and cross the whole map when it has one (Fleet Operations 3.x and 4, Roots, and stock Armada II's hard plans that set it); compare with the originals.
- [?] A player's scout set to yellow or green alert and given the scout order flies to the side of its nearest own shipyard or starbase when an enemy hits it; on a map with a `nebulaType` 4 nebula a computer scout in the same state flies into the first such nebula of the map. Compare with the originals.

## Follow-ups

- [ ] The flight also starts in the engines when a flag of the craft's combat assessment is set (the 1.1 readme says on sight of an armed enemy; the flag's writer was not traced); STA64 starts it on an enemy hit within the last second only (#1772).
- [ ] A computer scout's third flee candidate, the least-threatened explored cell of its team's strategic map (taken when nearer than the yard point), is not built: it matters only on a map without a `nebulaType` 4 nebula and only for computer craft at yellow or green alert (the routine that finds the cell was read for its result, not traced; #1772).
- [ ] A roaming scout that stalls marks its point explored on its team's strategic map in the engines (unless a "cannot reach" flag of the craft is set, not traced); the sim does not tell the planner's exploration layer.
- [ ] The roaming draw is made on every STA64 tick (thirty a second); the length of the engines' craft step was not established.
- [x] The refuge nebula's position is the region's drawn centre, standing in for the nebula object's position, which was not read. (read since, #2523: the engines take the nebula's placed origin, which is the drawn centre STA64 uses)
- [x] The engines' refuge search lets a later `nebulaType` 4 nebula whose centre lies within one unit of the scout replace the first one, and takes the first only inside the search's starting bound (its value was not read); STA64 always takes the first live one. (done in #2523: `orders/a2_scout.rs` `refuge_nebula` takes the first live one unless a later one lies strictly within one unit, the last such)
- [ ] Whether starbases sit on the engines' shipyard list that the flee point's yard search walks was not established (the same open question as the mission API's nearest repair facility); STA64 counts shipyards, buildyards and starbases (interim).
