# PR #1892: Nebulae tumble and pulse as in each game

Evidence grade: read from the executable, static (stock Armada II; Fleet Operations 3.x and 4 run the same routine; Roots turns the weights off; Armada I has the same keys and defaults, its routine was read by shape only). Not measured on the bench.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| billboard nebula puffs, Stock look | Sta1Classic, Sta2Classic, Fo3, FleetOps4 | static | the nebula turns each simulated step (while in view) in its own frame by the engine's yaw-pitch-roll turn: pitch, yaw and roll are the phase step (from `min_speed_change`, `speed_change_period_divisor` and `speed_change_range`) times its three random axis weights; the step is the one that drives the light pulse | the engine composes the nebula's rotation with the phase step weighted per axis |
| billboard nebula puffs | Fo4 (Roots) | static | static (the engine passes zero axis weights); the light pulse still runs | Roots turns the nebula tumble off |
| nebula start orientation, billboard puffs (Stock look) | all | the map's orientation | a random orientation per nebula (front along a random direction, right level); the map's position is kept | the engine replaces the map's orientation with a random one when it sets a nebula up |
| nebula step factor `K` (pulse and tumble rate) | all | a large per-nebula factor (from #1816) | the engine's small base plus a small random addition per nebula: the phase, light pulse and tumble run about a hundred times slower | the engine adds a small base, not a large constant, to the per-nebula draw (an earlier static read misread the constant) |
| Remaster look gas volume | all | static | unchanged | one field per class; no per-nebula tumble |
