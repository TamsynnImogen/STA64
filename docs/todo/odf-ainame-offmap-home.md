# aiName: marauders come from and return to a home off the map (PR #2554)

## Needs your check

- [?] Roots, stock Armada II, Fleet Operations: with a derelict on the map a marauder flies in from outside, tows it out over the edge and comes back for the next one; none waits in sight at the map edge (#2400).
- [?] A derelict whose scavenger is destroyed outside the map stays out there, still its owner's, and is not on the minimap; check that this reads as intended (#2400).

## Follow-ups

- [ ] The trader controller has the same kind of home: the original's traders come into play at a random point off the map, value their goods from there, return to it after a visit and have hull and crew restored; STA64's come and go at the map edge and are not restored (`ferengi.rs` `spawn_pose`, `economy/trade.rs`; read from the executable, static). Not reached by Roots' own data, which has no trading station (#2400).
- [ ] On a map without any trading station the original destroys the unowned traders, and with stations those beyond two for each; STA64 leaves them alone (read from the executable, static) (#2400).
- [ ] The arrival test also stops at a fixed number of salvage controllers of any owner; STA64 counts the unowned scavengers alone (no shipped data gives a seat one) (#2400).
