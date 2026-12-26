---
"sta64": minor
---

Fights in Fleet Operations 3.x get slower: many cannons fired too fast, because STA64 repeated their first delay only. They now run through all of `shotDelay0`, `shotDelay1` and so on, with `saveFireCyclePoint` and `shotCycleResetTime`, as the original does. Multiplayer now also refuses a join when the players' files differ in one of these cannon delays (Fleet Operations 3.x and Roots); before, such a match started and ran apart.
