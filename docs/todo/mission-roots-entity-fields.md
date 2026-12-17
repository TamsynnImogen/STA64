# Roots mission scripts: entity fields, timers, finders and colours (#2037; #2028, #2034 follow-up)

## Follow-ups

- [ ] `wormhole.link` reads back what this handle was given, not the sim's partner: the view has no partner field. A link to a non-wormhole reads back that value where the original keeps the old partner (#2028).
- [x] Nebula spin weights (`deltaRoll`/`deltaYaw`/`deltaPitch`): a nonzero value has no presentation edit yet; stock writes are 0 (#2028). (done: `Presentation::NebulaSpin` since #2134; a drawn map nebula takes the weights since mission/roots-small-rows)
- [ ] `EntityFinder({f, g})` (a table of filters) and `EntityFinder(42)` (no filter, every entity) are not implemented; a plain table with `evaluate` is still treated as an object filter, where the loader iterates it as a list (#2028).
- [x] `Player.color` and the UI calls that take a `Color` have no effect yet: the loader sets the team and minimap colour (#2028). (done in #2134 and #2143: `Player.color` writes `Edit::SeatColour` and `UI:addMessage` draws the colour; the minimap-mark colour is read by `UI:addMinimapMark`)
- [ ] Timers are never removed from the list, so a script that makes timers in a loop grows it; `Timer.getAll()` lists stopped ones too (#2028).
- [ ] Reading an unknown field never written returns the permissive stub (counted), where the loader returns nil (#2028).
- [ ] `wormhole.expireOnClose` reads back the value written on that handle (`false` after `= false`), though the gate's expiry is armed either way; the loader's read is the gate's flag (#2028).
- [x] The per-handle field store is rebuilt on load by the catch-up replay of the mission script, as all Lua state is; no test pins a stored field across a save and load (#2028). (accepted: Test coverage nit for save and load of field store)
