# The beneficial flag's pick: alert gates and the valid ordered target (PR #2314)

## Follow-ups

- [ ] `beneficial`, the pick's cost: `Sim::beneficial_picks` scans every unit for each flagged craft with an attack order out of reach each tick (flagged crafts times units); a spatial query would bound it if flagged fleets grow large.
- [ ] `beneficial`, multi-ship weapons: the engine skips storing the order only when the order activates the special; STA64 skips the flag write for every order of a multi-ship weapon.
