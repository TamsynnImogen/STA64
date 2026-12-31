# PR #2953: point defence lasers follow the rules of their own game

Evidence grade per row in the last column. Armada I and Native are unchanged.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| point defence laser (`pointdefenselaser`), rate | A2, FO 3.x, FO 4 | after each intercepted shot it waited `shotDelay`, so most of a volley got through | takes every shot in range while it is on | the original has no wait there: measured on stock Armada II; the hooks keep the stock routine (read from the executable and the hooks, static) |
| the same | Roots | waited a plain `shotDelay` after each shot | its own timer again: time without a shot to take is saved up and spent on the next ones | measured on Roots |
| point defence laser, which shots | A2, FO 3.x, FO 4, Roots | any hostile shot in range, also one aimed at a third side | shots aimed at its own ship or an ally | stock Armada II: read from the executable, static; the others not established, kept as already set for them |

The cause: the loader marks this class as the same kind of special in every game, and the simulation took the mark for Armada I.
