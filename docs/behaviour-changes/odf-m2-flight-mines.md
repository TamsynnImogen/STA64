# PR #2005: Flight and mine keys from sweep slice M2 follow each game

Evidence grade for every row: read from the stock Armada II executable, static; the Fleet Operations engines and Roots run the same routine (derived). Not measured.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| height of a smooth craft whose physics file sets `pitchOmega` | Sta2Classic, Fo3, FleetOps4, Fo4 | moved on a straight line to the goal, the height share of each tick's travel, from the first tick | the pitch servo turns the nose toward the point's height at the `pitchOmega` / `pitchAlpha` limits and the craft flies along its pitched nose (a level first tick, then a climb that follows the pitch); idle craft return to `pitchDefault` or keep their pitch; a craft arriving off its point's height on a steep approach settles straight onto it before it counts as arrived (interim) | the smooth control integrates pitch and moves the craft along its pitched nose |
| `rollCoupling` | Sta2Classic, Fo3, FleetOps4, Fo4 | not read: craft turned level | the craft banks into its turns, `rollCoupling / 20` times the yaw rate, fading to none at 45 degrees of pitch (drawn on the model and its shot origins) | the smooth control sets the roll from the yaw change each step |
| pitch rate above impulse speed | Sta2Classic, Fo3, FleetOps4, Fo4 | no pitch | `pitchOmegaFractionAtRest` and `pitchAlphaFractionAtRest` scale the pitch limits above impulse speed, as the turn fractions do the turn | same at-rest factor as the turn keys |
