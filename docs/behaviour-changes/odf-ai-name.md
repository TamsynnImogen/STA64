# PR #2476: ODF: aiName — objects without a controller stay passive; station idle rules follow the controller

Evidence grade: read from the executable, static (stock Armada II; the Fleet Operations 3.x, 4.0 and Roots engines run the same controller dispatch and idle routines). Armada I and STA64's own profile are unchanged.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `aiName` missing, empty or unknown on a craft or station | A2, FO 3.x, FO 4, Roots | the unit picked targets and fired on its own, cast automatic specials, joined fights near it, and a repair ship repaired on its own | none of these: it fires nothing and casts nothing on its own | only the controller's idle routine picks a target and fires; no controller, no idle routine |
| next-ship key over a unit without a controller | A2, FO 3.x | the unit was in the cycle | passed over; click and box still select it | the cycle's list keeps only units with a controller |
| `aiName` naming the starbase controller on a ship class | A2, FO 3.x, FO 4, Roots | the ship joined fights near it (idle assist) and, as a repair ship, repaired on its own | it fires in place and does neither | the starbase controller's idle routine has no assist and no idle repair |
| `aiName` naming the craft controller on a station class | A2, FO 3.x, FO 4, Roots | the station only fired in place | it also joins a fight near it (takes an attack on the attacker, as an idle ship does) | the craft controller's idle routine runs the assist, whatever the class label |
| idle-station special-weapon rule (#2470) | A2, FO 3.x, FO 4, Roots | applied to units of a station class | applied to units running the starbase controller's idle routine: a station naming the craft controller casts as a ship, a ship naming the starbase controller follows the station rule | the rule is part of the starbase controller's idle routine |
