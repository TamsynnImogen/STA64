# Sweep of small review leftovers (PR #2560)

## Needs your check

- [?] Armada II family: when the last crewed ships of both sides are gone and only a derelict is left, nobody wins and nobody is told anything, also not the player who has nothing left; the match goes on until the players leave it. That is the original's last-seat test (read from the executable, static); whether the original shows a player with nothing left some message there is not known.

## Follow-ups

- [ ] Review low: the assault and colonize-planets results still count a seat that has lost everything while only derelicts are left (`victory.rs`, `check_assault` and `check_planet_majority` ask `is_eliminated`, not `is_out`), so a team can win at the deadline, or share a planet majority, through such a seat. What the original's own tests of these modes do with it is to be read first.
- [ ] Review low: the capture the flag view still lists the flag of such a seat although the flag is gone (`capture_flag.rs`, `match_flag_view` asks `is_eliminated`, not `is_out`).
- [ ] Review nit: `victory.rs` works out `only_stranded_seats_left` on every tick, also when no seat lost anything; ask it only then.
- [ ] Review nit: a quick press of the shared stop and cancel key, while the view still shows a producer's last build although it is already cancelled, gives that producer neither a cancel nor a stop (`ui/hud/cancel.rs`, `owed`). Nothing is left to end there.
