# The beneficial flag's pick: alert gates and the valid ordered target (PR #PRNUM)

## Follow-ups

- [ ] `beneficial`, the combat assessment's pick after a beneficial special: STA64 leaves the team's sensor upgrade out of the reach (it has no such upgrade yet), re-picks every tick where the engine refreshes the assessment every two seconds or when a unit it tracks dies, and breaks ties by map-plane distance, then id (the engine's tie order is not read). Only the timing at the edges differs.
- [ ] `beneficial`, the pick's cost: `Sim::beneficial_picks` scans every unit for each flagged craft with an attack order out of reach each tick (flagged crafts times units); a spatial query would bound it if flagged fleets grow large.
- [ ] `beneficial`, same-tick orders: a Special then an Attack order for the same craft within one tick is applied in command order; whether the engine's command queue gives the same flag and target in that case is not read.
- [ ] `beneficial`, an active toggle whose special needs no target, ordered at a target by a script's order: whether the engine's switch-off branch returns before the order is stored (no flag write) is not traced for this case; STA64 writes the flag for every targeted order that passes its early returns.
