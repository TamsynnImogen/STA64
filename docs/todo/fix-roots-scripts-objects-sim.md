# What Roots scripts write on objects: the simulation's half (PR #0000)

## Follow-ups

- [ ] `PlanetMiningBase.orbitalOmega = x` on a station a holding beam holds moves it at once in STA64; the original places the station by its bearing only in the orbital step, so it would move when it is released. (read from the executable, static)
- [ ] The Armada II system query for a destroyed system compares the points with the class's (`sta_mission/src/api/state_queries.rs`), so it does not count one that is offline below a higher maximum a script wrote. No stock script writes both.
