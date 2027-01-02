# PR #2953: Point defence lasers take every shot aimed at their own side

Evidence grade per row in the last column.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| point defence laser (`pointdefenselaser`), rate | A1, A2, FO 3.x, FO 4 | after each intercepted shot it waited `shotDelay`, so most of a volley got through | takes every shot it may in the same moment, also at the moment its energy runs out; in the Armada II family a laser with numbered delays, or with the `A2FOPointDefenseCycles` module active, still waits those delays | stock Armada II: no wait, measured; Armada I: read from the executable, static; the hooks keep the stock routine (read from the executable and the hooks, static) |
| the same | Roots | waited a plain `shotDelay` after each shot | its own timer again: time without a shot to take is saved up and spent on the next ones | measured on Roots |
| point defence laser, which shots | A1, A2, FO 3.x, FO 4, Roots | any hostile shot in range, also one aimed at a third side | shots aimed at its own side: its ship, its owner's others and those of allies | Armada I and stock Armada II: read from the executables, static; the others not established, kept as already set for them |
| both of the above | Native | as Armada I before | as stock Armada II | ours: one rule for every game |
| point defence that runs on energy, which shots | Native | shots aimed at its own ship | shots aimed at its own side | ours: the same rule |
| switching a point defence laser on (`specialEnergyCost`) | A1 | went on with one tick's share of the cost left | needs the full cost, as in the Armada II family | read from the executable, static |

The cause: the loader marks this class as a special of that kind (in the Armada II family with `special = 1`, in Native with `a1_compat`), and the simulation tied rules of its own to the mark, which no original has.
