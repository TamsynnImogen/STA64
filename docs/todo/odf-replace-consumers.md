# Replace-weapon key readers under the Fleet Operations hooks (#2302)

## Needs your check

- [?] `replacementMode` 3 and 4 (bench #1772): a label that names no class, or a class without `nextrankClass`, crashes the original (read from the hooks, static: the class is used without a check); STA64 builds nothing.

## Follow-ups

- [ ] Instant triggers (`replacementInstantPlayer`, `replacementInstantAI`, `replacementInstantDerelict`) are tested every tick against the current owner in the hooks; STA64 decides when the object appears. `replacementInstantDelay` and `replacementInstantCycle` count only while the trigger holds (#2300).
- [ ] Roots tests and spends the special energy cost on instant activations too, and `warpInSpeed` zero lets an owner short of energy destroy itself; STA64 does neither (#2300).
- [ ] `replacementMaintainOrders` carries one current command (no stop, no waypoint list; 4.0 and Roots also the rally point); STA64 carries the attack or move target with its waypoints (#2300).
- [ ] `transferStats` also carries subsystem health and state, state flags and one scaled timed effect; every hook also carries the experience fraction; STA64 carries hull, shields, energy and crew only (#2300).
- [ ] `replacementFindOpenSpot` uses the engine's open-spot search; STA64 its own ring search (#2300).
- [ ] `warpIn` / `warpInSpeed` flight (off-map start, no team or hits in flight, arrival re-check, source stop) and `replacement#Class#Position` under warp-in (#2300).
- [ ] `selectMode`: selection of every result and numbered-group membership (#2300).
