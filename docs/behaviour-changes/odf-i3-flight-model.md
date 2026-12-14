# PR #1966: Movement and map-object keys from sweep slice R4 follow each game

Evidence grade: read from the executable, static (stock Armada II engine, Armada I); read from the hook, static (the Fleet Operations hooks).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `backwardAccel`, approach to a point at rest | Fo3, FleetOps4, Fo4 | the forward acceleration until the craft reached the point, `backwardAccel` times it only once there | `backwardAccel` times the forward acceleration for the whole approach, speeding up as well as braking | the hooks switch the acceleration on the speed the craft asks for, which is zero all the way to a point at rest |
| `backwardAccel = 0` | Fo3, FleetOps4, Fo4 | read as absent: the forward acceleration | a value: no acceleration when the craft asks for no speed (it neither starts a short move nor stops) | the hooks multiply by the value as written |
| speed asked for behind a moving chase point | Fo3, FleetOps4, Fo4 | the chase velocity along the nose, floored at zero | the length of the component-wise product of nose and chase velocity | the hooks replace the stock routine with this formula |
| ion storm `Rotation` | all | an ion storm with the key turned about its up axis | it stands still | the engine's only reader of the key is never called (Armada II family); Armada I has no reader |
| deploy reach of a rig | Sta2Classic, Fo3, FleetOps4, Fo4 (and Armada I's own model) | the slow-turn orbit used the native blend of `turnOmegaFractionAtRest` | the full turn rate at that speed, so the reach is smaller for craft with a low fraction | the smooth model's at-rest fraction acts only above impulse speed |
| nebula `damageValue` below zero | all | clamped to zero: no damage | kept: any non-zero value deals damage, each draw floored at zero | the engine does not clamp the value |
| ion storm `damageValue` | Sta2Classic, Fo3, FleetOps4, Fo4 | the value with its fraction | a whole number, the fraction dropped toward zero | the engine stores the key as an integer |
