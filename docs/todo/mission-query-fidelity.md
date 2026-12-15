# Mission query fidelity, batch B4 of #2028 (#2031)

## Follow-ups

- [ ] `GetAttackLocation` with an absent first object still raises and is counted: the engine returns a global constant vector whose value was not read (#2028 M7).
- [ ] `GetRealTeam` and `GetOriginalRace` on a handle that names nothing live still raise, and `SetSpecialEnergy` too: their dead-handle answers were not read (#2028 M7).
- [ ] `CountVisibleUnitsNearObject` still ignores its bool and counts derelicts: the Armada II body was not read (#2028 M7). Armada I's `CountVisibleUnits` bool is not established either (#2028 M4).
- [ ] Craft walk (`GetFirstCraft` / `GetNextCraft`): whether unfinished buildings are in the engine's craft list is not measured; they stay left out (#2028 M7).
- [ ] Resource calls (`SetMetal` and siblings): the clamp to the per-resource maximum is read from the executable, but that the maxima come from `RTS_CFG.h` is inferred from names only, and the unlimited-team flag is not modelled; STA64 keeps 0..1e9 (#2028 M5).
- [ ] Armada I path lookup still falls back to a case-insensitive match; the Armada I mission calls' lookup was not read (#2028 M4).
- [ ] Roots `Entity.hull` is in hit points; the original reads a fraction (1.0 for a dead handle). No stock use; not changed here.
- [ ] Roots `Player.maxOfficers`: the sim now takes the value for any seat (the rejection the audit saw is gone); it still floors at 0 and caps at 1e9 where the original stores the value unclamped.
- [ ] WORKPLAN LUA-33, LUA-34, LUA-35 and LUA-37 still read "Not started" although wormhole and special-attack bindings exist; their real state could not be verified from merged PRs here: refresh the rows (#2028).
