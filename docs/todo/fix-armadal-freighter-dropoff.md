# Fleet Operations 4 folders, game data folder, Android launch and freighter docking (PR #0000)

## Needs your check

- [?] Freighters at a mining station: compare leaving the berth with the original in stock Armada II and Roots (acceleration away from the dock, no jump in speed), and the Armada I stop alongside the station and turn away, for every race's station.

- [?] Android: install the APK, open it from the installer, go home, open it from the app drawer: the game shows (no hang). Then Back and open again.
- [?] Android: with no game in the app's storage, the Game data folder screen opens; "Allow file access" leads to the system page; after allowing, browse to a copied game folder, use it, close and reopen: the game loads.
- [?] Desktop: Options, Game data folder: pick a game folder for a copy of STA64 placed in an empty folder; Restart STA64 loads it.
- [?] Android: Instant Action Launch starts a match on the Fleet Operations install (reported: did nothing); if refused, the notice says why.
- [?] Android: a session log appears in `Documents/STA64/logs`; the launcher shows STA64's icon.

## Follow-ups

- [ ] Freighter departure: measure the original's speed and acceleration out of the berth and replace STA64's interim ramp.
- [ ] Armada I freighter berth: measure where the original stops a freighter relative to the dock node and the station's hull, and how it turns away.
- [ ] Random maps on Fleet Operations 4 and Roots read their placement table only from the stock executable's name; decide whether the renamed executable may be read for it.
- [ ] Android: start the game again after a new game data folder without the player reopening it (the process only ends now).
- [ ] Android: a Storage Access Framework importer for store builds, where "All files access" is not allowed.
- [ ] Android: measure the start-up time with a large install in shared storage (reported slow) and find where it goes.
