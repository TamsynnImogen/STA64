# Small faults from the playtest of 1.0.3-alpha

## Follow-ups

- [x] Map list (Armada II family): Roots opens it as a window over the setup screen, which stays visible behind it (seen in the original; the other games are not measured); STA64 shows its own 3D menu scene there, which is a bare star field in a game that has none of the scene's ships. Draw the setup screen's picture behind the list (`backdrop_stems_for` and `sync_backdrop` in `crates/sta64/src/frontend/shell_art.rs`), and check the other windows that open over a screen. (done: Roots and Fleet Operations, in the PR of `fix/setup-and-loading`; stock Armada II is in `fix-setup-and-loading.md`)
- [ ] A ship whose model is there but whose texture is missing is drawn plain white, in a match too. What the originals draw is not established.
