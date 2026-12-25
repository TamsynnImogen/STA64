# Replace-weapon key readers under the Fleet Operations hooks (#2302)

## Follow-ups

- [x] Instant triggers (`replacementInstantPlayer`, `replacementInstantAI`, `replacementInstantDerelict`) are tested every tick against the current owner in the hooks; STA64 decides when the object appears. `replacementInstantDelay` and `replacementInstantCycle` count only while the trigger holds (#2300). (done in odf-roots-replace-tail); the 3.x shot-timer gate stays open in `docs/todo/odf-roots-replace-tail.md`
- [x] Roots tests and spends the special energy cost on instant activations too, and `warpInSpeed` zero lets an owner short of energy destroy itself; STA64 does neither (#2300). (done in odf-roots-replace-tail)
- [x] `replacementMaintainOrders` carries one current command (no stop, no waypoint list; 4.0 and Roots also the rally point); STA64 carries the attack or move target with its waypoints (#2300). (done in odf-roots-replace-tail); the second record is the source's running transport, not a rally point
- [ ] `transferStats`: settle the experience fraction. Every hook was read to carry it, but `transferstats.toml` says nothing else is carried, and the weapon path copies none (only promotion does, `replacement.rs`). Read the hook once more, then fix the code or the note.
- [x] `replacementFindOpenSpot` uses the engine's open-spot search; STA64 its own ring search (#2300). (done: `sta_sim` `replacement.rs`, `engine_open_spot`)
- [x] `warpIn` / `warpInSpeed` flight (off-map start, no team or hits in flight, arrival re-check, source stop) and `replacement#Class#Position` under warp-in (#2329). (done in #2329 and #2529: `sta_sim` `warp_in.rs`; its interims are in docs/todo/odf-warp-in-flight.md)
- [ ] `selectMode`: selection of every result and numbered-group membership (#2300). Done for 4.x and Roots; the open points are in `docs/todo/odf-roots-replace-tail.md`.
- [ ] Replacement aim point: the hooks use the weapon's target point only when it is not the zero vector, and take any target object; STA64 uses a zero target point as given and refuses a target with no hull left (#2300).
