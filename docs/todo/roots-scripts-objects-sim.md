# What Roots scripts write on objects: the simulation's half (PR #0000)

## Follow-ups

- [ ] An ion storm no special weapon made (a map's or a script's) stands open for good and hurts nobody; `IonStorm.state` reads Open, `timeLeft` the class's `lifeTimer`, and a write is counted. In the Armada II family every storm lives the same life whatever made it: it grows, holds while its seconds counter runs down from `lifeTimer`, shrinks and is removed, and it hurts the craft in its radius at `damage` a second as a special weapon's storm does, with no owner or weapon behind the hit (read from the executable, static). Needs a start and end tick per storm as saved state, its model's growth in `Specials::field_model_scales`, a hit without a weapon, and then rows in `Sim::mission_field_rows`. Continues the `IonStorm.state` item of `mission-r3-part2.md`.
- [ ] `craft.systems.*.maxHitpoints` on a system the class gives no hit points: the engine's repair mends any system below its maximum, so it gives such a system points and brings it online; STA64 keeps it absent. (read from the executable, static)
- [ ] `PlanetMiningBase.orbitalOmega = x` on a station a holding beam holds moves it at once in STA64; the original places the station by its bearing only in the orbital step, so it would move when it is released. (read from the executable, static)
