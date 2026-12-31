# The player is told (fix/player-notices)

- [?] What the originals do, if anything, when a ship cannot get to its goal: STA64 raises a notice of its own. The Armada II family writes no line of text for it (read from the executable, static); whether it speaks a line or marks the place on the map was not measured. If it does, do the same.
- [?] Look at the captions of the Refit HUD's button grid in a 1280x720 window: they now keep their size there, drawn from a scaled-down glyph; check that they fit their boxes and can be read.
- [?] What the Armada II family shows when every player left has derelicts alone: STA64 says nothing more until one of them has a crewed ship again.
- [ ] STA64's own notices stay hidden during a match (#1200), so a player sees none of them there, such as a ship that cannot reach its goal or one that was captured: decide where in STA64's own HUD they go.
- [ ] Seven modules expect dead code as a whole (`#![expect(dead_code)]`), which hides a system that is written and never added, as `ownership_notices` was: narrow each to the items that need it. `crates/sta64/src/audio/mod.rs`, `frontend/scene.rs`, `frontend/loading.rs`, `frontend/screens/mod.rs`, `frontend/lobby.rs`, `media/mod.rs`, and `crates/sta64_ui/src/ui/hud/mod.rs`; `ui/notices.rs` has one too.
