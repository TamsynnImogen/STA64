# Computer ships without a yard: the spot at the base (#2692)

## Follow-ups

- [ ] The search for a spot (`replacement.rs`, `open_spot`) does not ask the planner whether the craft can reach it; neither does the original's (read from the executable, static). A craft sent to a spot it cannot reach stops at the nearest place it can, tries again while that brings it nearer, and then parks there; it does not try again later, should the way open. The planner's answer (`nav`, `reachable`) needs a craft's whole route setup, so it is not cheap to ask for every point (#2692).
