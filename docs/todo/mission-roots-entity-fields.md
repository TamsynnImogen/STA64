# Roots mission scripts: entity fields, timers, finders and colours (#2037; #2028, #2034 follow-up)

## Follow-ups

- [x] Nebula spin weights (`deltaRoll`/`deltaYaw`/`deltaPitch`): a nonzero value has no presentation edit yet; stock writes are 0 (#2028). (done: `Presentation::NebulaSpin` since #2134; a drawn map nebula takes the weights since mission/roots-small-rows)
- [x] `Player.color` and the UI calls that take a `Color` have no effect yet: the loader sets the team and minimap colour (#2028). (done in #2134 and #2143: `Player.color` writes `Edit::SeatColour` and `UI:addMessage` draws the colour; the minimap-mark colour is read by `UI:addMinimapMark`)
- [x] Timers are never removed from the list, so a script that makes timers in a loop grows it; `Timer.getAll()` lists stopped ones too. (done: the list closes up after a stop as the loader's does and keeps its length)
- [x] Reading an unknown field never written returns the permissive stub (counted), where the loader returns nil. (done: it reads nil and is still counted)
- [x] The per-handle field store is rebuilt on load by the catch-up replay of the mission script, as all Lua state is; no test pins a stored field across a save and load (#2028). (accepted: Test coverage nit for save and load of field store)
