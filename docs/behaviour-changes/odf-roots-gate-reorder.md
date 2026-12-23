# PR #2541: toggle: an open gate ordered at another point closes

Evidence grade: read from the executable, static (the special-attack handler and the
wormhole generator's update; the Fleet Operations hooks and the Roots engine leave both).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `toggle` with `needTarget = 1`, open gate ordered at a point in reach | A2, FO3, FO4, Roots | order refused, gate stays open | gate closes, the new point is not used, the order is spent | the handler's switch-off and the new trigger merge into one request, and a request on an open gate closes it, untimed |
| `toggle` with `needTarget = 1`, open gate ordered at a point out of reach | A2, FO3, FO4, Roots | order refused, gate stays open | gate closes at once; the craft closes in and opens a gate at the new point on arrival if the weapon is ready and paid for | the handler's switch-off acts at the next update; the held order triggers the closed gate once in reach |
