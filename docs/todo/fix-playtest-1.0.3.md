# Small faults from the playtest of 1.0.3-alpha

## Needs your check

- [?] Fleet Operations and Roots: hover a build button until the long tooltip shows: no line starts with "?".
- [?] Load a match and read the briefing card: the settings are separated by a dash. Open Load game: the times are your local ones.

## Follow-ups

- [ ] Map list (Armada II family): Roots opens it as a window over the setup screen, which stays visible behind it (seen in the original; the other games are not measured); STA64 shows its own 3D menu scene there, which is a bare star field in a game that has none of the scene's ships. Draw the setup screen's picture behind the list (`backdrop_stems_for` and `sync_backdrop` in `crates/sta64/src/frontend/shell_art.rs`), and check the other windows that open over a screen.
- [ ] A ship whose model is there but whose texture is missing is drawn plain white, in a match too. What the originals draw is not established.
