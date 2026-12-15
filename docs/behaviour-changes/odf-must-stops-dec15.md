# PR #2035: Stop seven behaviours the original games never show

Evidence grade for every row: read from the executables and hooks, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `avoidMe` on a prop | A2, FO3, FO4, Roots | a prop with `avoidMe = 1` was a solid that craft were pushed out of and routed round | the key has no effect on a prop; the prop never blocks a craft (Native unchanged; Armada I unchanged, its reader is not traced) | the engine reads `avoidMe` for craft pairs only; its push for other objects never reads it |
| latinum fields and station sites | A2, FO3, FO4, Roots, Native | a latinum field blocked a station site over its square | a station may be placed over a latinum field (Armada I unchanged: it has no latinum class) | the latinum class reads neither placement key, registers in no grid and the placement test skips it |
| latinum fields and routes | A2, FO3, FO4, Roots, Native | a latinum field without a node was a solid for steering and the path planner | craft fly through it (Armada I unchanged: it has no latinum class) | the latinum class is in no path planner and is not avoided |
| unlisted build items, XML tech tree | every profile (XML trees are read in FO4 and Roots) | an item the tree does not list was buildable from a slot with an availability line, by every player from a builder that flags no slot, and by computer players from any other slot | not listed means not offered, for every player and every computer player; only an AI plan that skips the technology check still builds it | no game has such a fallback: an unlisted item's button is empty and its hotkey refused |
| node keys in Armada I | A1 | a `resource` naming a node file gave the A2 node keys (`isInfinite`, `miningRate`, `trickle*`, `amt<R>`) their effect | ignored; Armada I moons keep `infinite` | Armada I has no reader for these keys (dormant: no Armada I file sets them) |
| `destroyed*Cost` on a script explode or hull write to zero | FO3, FO4, Roots | the owner paid the destroyed cost | nothing is charged; the unit still explodes | the script explode never reaches the routine that charges, and the script hull write only sets the value (dormant in shipped missions) |
| `healthRate` in Armada I | A1 | an authored value set the yard's hull repair rate | ignored; the default rate applies | Armada I has no such key (dormant: no Armada I file sets it) |
| mission `giveOrder` with the movement or special-weapon autonomy orders | every profile with the mission Lua binding | a move to the target point, or a special attack | sets the movement or special-weapon autonomy to the order's level, then stops the unit | the engine's command for these ids is an autonomy setting followed by Stop |
