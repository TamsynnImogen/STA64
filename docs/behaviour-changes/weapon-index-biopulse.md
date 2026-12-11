# PR #1723: weapon index for ships and bio-pulse keys follow each game's rule

Evidence grade for every row: read from the executable, static (stock Armada II;
the Fleet Operations builds run the same routines unchanged). Armada I has no bio
pulse class.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `chargeDelay` | A2, FO | added to `mainDelay` as the wait before the main unit's shot | no effect | the engine reads it in the constructor only |
| `mainDelay`, `damageRate`, `specialEnergyLossRate` absent | A2, FO | zero | the engine's constructor defaults | the constructor sets them |
| bio pulse length | A2, FO | ended a fixed time after the cast | no time limit: ends when the main unit's special energy is gone (or the group breaks up) | the fleet routine ends it on empty energy only |
| bio pulse energy drain | A2, FO | drained from the cast; the pulse ended when a tick's cost could not be paid | drains from the main unit's shot on, down to zero, and ends there | the fleet routine drains only after the main shot |
| bio pulse damage | A2, FO | `damageRate` a second for every supporting ship | `damageRate` a second for every ship of the group, the main unit included | the fleet routine multiplies by the whole group |
| Mine order on an enemy ship | A2, FO, Native | refused; the right-click attacked or moved | a freighter with `weaponIndexForShips` attacks it with that weapon; the right-click and Mine button offer it | the freighter's command and cursor routines |
