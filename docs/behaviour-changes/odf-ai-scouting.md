# PR #0000: AI: computer scouts roam and take refuge in nebulae

Evidence grade for every row: read from the executable, static (stock Armada II; Fleet
Operations 3.x and 4 and Roots run the same scout routine: no hook patches it and Roots'
executable leaves it unchanged). Armada I keeps its own scout order.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| computer scout on the scout order, outside missions (`scoutRandomlyRatio`) | A2, FO, Native | searched for unexplored ground near where it was ordered | starts where it was ordered; at its point or stalled for a few seconds it takes a random map point at the plan's `scoutRandomlyRatio` chance per step, else stays (never leaves with 0) | the engine's scout routine branches on a computer craft outside missions |
| scout hit at yellow or green alert | A2, FO, Native | kept scouting | flies once to beside its nearest own shipyard or starbase (its own position without one) | the scout routine's flight |
| computer scout hit at yellow or green alert (`nebulaType` 4) | A2, FO, Native | kept scouting | flies once into the first `nebulaType` 4 nebula the map lists, whatever its distance | the flight's refuge search keeps the first candidate |
