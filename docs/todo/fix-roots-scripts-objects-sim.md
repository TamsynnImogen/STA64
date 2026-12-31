# What Roots scripts write on objects: the simulation's half (PR #0000)

## Follow-ups

- [ ] An ion storm no special weapon made (a map's or a script's) runs its life and hurts the craft in its radius in the Armada II family (`specials/storms.rs`), but a script still reads `IonStorm.state` as Open and `timeLeft` as the class's `lifeTimer`, and a write is counted. Reading them needs only the pending expiry, as rows in `Sim::mission_field_rows`; a write also needs the tick the storm appeared, which is not saved. Continues the `IonStorm.state` item of `mission-r3-part2.md`.
- [ ] `craft.systems.*.maxHitpoints` on a system the class gives no hit points: the engine's repair mends any system below its maximum, so it gives such a system points and brings it online; STA64 keeps it absent. (read from the executable, static)
- [ ] `PlanetMiningBase.orbitalOmega = x` on a station a holding beam holds moves it at once in STA64; the original places the station by its bearing only in the orbital step, so it would move when it is released. (read from the executable, static)
- [ ] The rate at which a planet's drawn population follows its people (`Planet.oldRace`, `colony/last_race.rs`, and the cities the client draws) is a constant; the engine keeps it in a config variable (`cfgPLANET_POP_MORPH_RATE`). Not checked whether a mod's `RTS_CFG.h` can set it; if it can, read it from the header in both places.
- [ ] The Armada II system query for a destroyed system compares the points with the class's (`sta_mission/src/api/state_queries.rs`), so it does not count one that is offline below a higher maximum a script wrote. No stock script writes both.
