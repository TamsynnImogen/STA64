# aiName: marauders come from and return to a home off the map (PR #2554)

## Needs your check

- [?] Roots, stock Armada II, Fleet Operations: with a derelict on the map a marauder flies in from outside, tows it out over the edge and comes back for the next one; none waits in sight at the map edge (#2400).
- [?] A derelict whose scavenger is destroyed outside the map stays out there, still its owner's, and is not on the minimap; check that this reads as intended (#2400).

## Follow-ups

- [ ] The trader controller has the same kind of home: the original's traders come into play at a random point off the map, value their goods from there, return to it after a visit and have hull and crew restored; STA64's come and go at the map edge and are not restored (`ferengi.rs` `spawn_pose`, `economy/trade.rs`; read from the executable, static). Not reached by Roots' own data, which has no trading station (#2400).
- [ ] On a map without any trading station the original destroys the unowned traders, and with stations those beyond two for each; STA64 leaves them alone (read from the executable, static) (#2400).
- [ ] The arrival test also stops at a fixed number of salvage controllers of any owner; STA64 counts the unowned scavengers alone (no shipped data gives a seat one) (#2400).
- [x] A tow ended with the tractor ordnance's `lifeSpan`, so a marauder dropped the derelict on the way home (review). Done: no tow has a time limit, in any game (read from the executables, static).
- [x] A seat whose last craft was a derelict, or was towed away, stayed in the game (review). Done: a derelict no longer keeps its seat in, in every original game outside scripted missions (read from the executables, static).
- [ ] While others still fight, the originals of the Armada II family show a player left with derelicts alone the "eliminated" message and take it back once a ship is crewed again; STA64 announces it only when the seat is out for good (`victory.rs` `check_stranded_seats`; read from the executable, static) (#2400).
- [ ] Armada I: the tractor beam's own update has no break distance; STA64 ends an Armada I tow at the Armada II family's multiple of the weapon range (`specials/a2_channel.rs` `tractor_broken`). Read the weapon's side before changing it (read from the executable, static) (#2400).
- [x] With nobody but stranded seats left, nobody has won in the original (Armada II family). In STA64 a seat that then loses its last derelict, or that loses its last crewed ship on the tick the other seat's last ship becomes a derelict, is eliminated, and the other seat wins with a derelict alone: `Victory::winners` does not leave stranded seats out. Fix it there, add the test, and name the towed-away derelict in the module's rule on when a seat is checked (`victory.rs`) (review) (#2400). Done in sweep/2026-12-24-leftovers: such a seat is undecided and is eliminated once a seat counts again or nobody has anything left.
- [x] Capture the flag and defend the planet eliminate a seat after the last-seat test of the tick, so a stranded ally of the winner is among the winners for one tick and is eliminated on the next (`lib.rs` `advance`, `victory.rs` `check_stranded_seats`) (review) (#2400). Done in sweep/2026-12-24-leftovers: the last-seat test runs after both modes.
- [ ] The Armada II family's last-seat test also wants the allied-victory switch of both seats on, not only their alliance; STA64 has that switch for Armada I multiplayer alone (`victory.rs`; read from the executable, static; older than this PR) (review) (#2400). Left open in sweep/2026-12-24-leftovers: the match has no such switch in this family, neither a command nor a setup value, and what the switch starts at is not read; asking for it without either would keep every allied match from ending.
