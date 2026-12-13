# PR #1892: Nebulae tumble and pulse as in each game

Evidence grade: read from the executable, static (stock Armada II; Fleet Operations 3.x and 4 run the same routine; Roots turns the weights off; Armada I has the same keys and defaults, its routine was read by shape only). Not measured on the bench.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| billboard nebula puffs, Stock look | Sta1Classic, Sta2Classic, Fo3, FleetOps4 | static | the nebula turns each simulated step (while in view) about its own random mix of three axes, by the phase step of `min_speed_change`, `speed_change_period_divisor` and `speed_change_range`; the step is the one that drives the light pulse | the engine composes the nebula's rotation with the phase step weighted per axis |
| billboard nebula puffs | Fo4 (Roots) | static | static (the engine passes zero axis weights); the light pulse still runs | Roots turns the nebula tumble off |
| Remaster look gas volume | all | static | unchanged | one field per class; no per-nebula tumble |
