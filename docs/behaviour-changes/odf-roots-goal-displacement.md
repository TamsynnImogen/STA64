# PR #2174: Roots keys: stopped craft and planets displace move goals, as in the original

Evidence grade for every row: read from the executable, static (stock Armada II; Fleet
Operations 3.x, Evolution and Roots run the same routines unchanged). Armada I and Native
are unchanged.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| move goal inside a stopped craft | A2, FO3, FO4, Roots | the craft flew into it and separation shoved both apart | the goal is turned toward the craft's edge at the same travel distance, tick by tick, and the mover ends beside it; the parked craft stays put | the engine's move command displaces its last waypoint off stopped craft |
| move goal inside a stopped station or planet | A2, FO3, FO4, Roots | pushed to the nearest point just outside three quarters of its radius | first turned toward the edge of the two full radii at the same travel distance, then STA64's push applies as before | the same routine; planets and craft are the only object types it reads |
| `avoidanceClass = 0` | A2, FO3, FO4, Roots | no effect | the object never displaces another craft's move goal | the routine skips a zero class |
| goal inside a craft of the mover's own group | A2, FO3, FO4, Roots | unchanged | unchanged (the group's own members never displace each other's goals) | the routine skips the mover's own fleet |
