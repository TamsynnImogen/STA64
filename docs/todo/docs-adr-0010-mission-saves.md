# ADR 0010 brought up to date and extended to mission saves

## Follow-ups

- [ ] LUA-43: the install-gated two-process check of the installs' converted missions (V4 b) has not been run; mission saves are enabled before it.
- [ ] LUA-45: bind the Lua loader's save and load data calls (V9) once V8 and V9 are accepted (resume not called, save buffer rebuilt by the re-run: decided 2026-12-15).
- [ ] SIM-83: mission-made class-data and map-bounds overrides as simulation state (V10).
- [ ] ADR 0010 open question 4: a test play started from the map editor (`AuthoringRun`: no match, no journal) is still refused at save. No other match is refused for its map: Armada II's random maps are saved by their seed.
