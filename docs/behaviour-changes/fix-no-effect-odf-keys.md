# PR #1709: ODF keys with no effect are ignored per game

Evidence grade for every row: read from the executable, static. Depends on
the added gate drain (`drainRate` on the wormhole generator, A2 family).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `TurnModifier`, `HitModifier` (chant) | all | the chant multiplied the unit's turn rate and divided the hit roll | no effect; fields removed | the chant class stores both and nothing reads them |
| `SpeedModifier` (chant) | Sta1Classic | the chant scaled impulse speed | no effect (A2 family unchanged) | Armada I's class stores it and never reads it |
| `facility`, `has_crew` | Sta1Classic | a value of 0 turned off a station's recrew (sim and LCARS button) | not read; recrew follows the class | Armada I reads no command-palette flag |
| `timeAtMaxSize` (black hole, flux wave) | Sta2Classic, Fo3, FleetOps4, Fo4 | the ODF value set the full-size hold | the engine default hold | the original looks the key up under a name no ODF line matches |
| `scaleCount` (utritium beam) | A2 family | the ODF count sized the field | the engine's own constructor count | the class stores it and never uses it |
| `extractionInterval` (resource extraction beam) | A2 family | drained in pulses of the ODF interval | drains every tick: same total, a spark every tick | no game reads the key |
| `lifetime` (wormhole generator) | A2 family | the gate closed after the ODF time | no time limit: closes when switched off or when `drainRate` cannot be paid | the original counts the timer down but never tests it |
