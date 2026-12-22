# warp-in starts from the original's off-map point (PR #2475)

## Needs your check

- [?] `warpIn` (Fo3, FleetOps4, Fo4): the start is now unturned (facing +Z on every side), so a result starting on the east or west side first has to turn toward its destination under STA64's warp turn limits; the notes name no follow-up turn in the original. Watch a warp-in on a side facing away from the owner for a visible loop or a long delay.

## Follow-ups

- [ ] Pick draw: the integer draw is `along % whole units` on the sim stream; how the original's integer draw is reduced is not read, so the sequence is STA64's own (the pick itself is the original's).
