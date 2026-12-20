# Station collision by shield ellipsoid

## Needs your check

- [?] Bench (#1772): stock Armada II, one destroyer ordered past and into a long station along its long and short axes and diagonally; read the craft's closest centre distance to the station and compare it with the shield outline grown by the craft's body (STA64) and by the craft's own ellipsoid (the original). Also check whether a station turned by a map's own orientation collides turned.

## Follow-ups

- [ ] The craft side of a craft-station contact is its round body; the original uses the craft's own shield ellipsoid along the line between the centres. Moving craft to their ellipsoids is SIM-32's swap.
- [ ] The contact outline is the ellipse grown by the body on both semi-axes; the original's centre-line depth lies up to a few units further in between the axes. Revisit with the craft-ellipsoid swap.
- [ ] Route planning still plans round the footprint box: block the union of the box and the shield outline in the planner grids and its blocked-leg test (the follow-up planner PR).
- [ ] Fleet Operations 3.x and 4 shots and mines do not hit the shield ellipsoid yet (only Armada I and stock Armada II do); whether their hook changes the hit rule is not established.
- [ ] Roots' `shieldScale` key (meaning not traced) may change the shield ellipsoid there; STA64 ignores it.
- [ ] Craft-craft separation and the planner's turn radius are unchanged; a large ship turning into a gap can still overshoot (not reproduced).
