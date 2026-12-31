# Keys with a second function: corrections (PR #<number>)

## Needs your check

- [?] Clairvoyance in stock Armada II: the target stays revealed for one second (read from the executable, static; not seen on the bench).

## Follow-ups

- [ ] `scaleSize` on a map's black hole (Sta2Classic, Fo3, FleetOps4, Fo4): scale the drawn model by it, once, default 1 (read from the executables, static). The pull and the horizon do not change.
- [ ] `[Roots]` `crewHitPercent = 0` on an `evolver` picks the second cocoon model (executable, static); `render/build_visuals.rs` knows the default and the `cocoon` key only. No installed content sets it.
