# Station collision by shield ellipsoid

## Needs your check

- [?] Bench (#1772): stock Armada II, one destroyer ordered past and into a long station along its long and short axes and diagonally; read the craft's closest centre distance to the station and compare it with the shield outline grown by the craft's body (STA64) and by the craft's own ellipsoid (the original). Also check whether a station turned by a map's own orientation collides turned.

## Follow-ups

- [ ] The craft side of a craft-station contact is its round body; the original uses the craft's own shield ellipsoid along the line between the centres. Moving craft to their ellipsoids is SIM-32's swap.
- [x] Route planning still plans round the footprint box: block the union of the box and the shield outline in the planner grids and its blocked-leg test (the follow-up planner PR, #2371).
- [ ] Fleet Operations 3.x and 4 shots and mines do not hit the shield ellipsoid yet (only Armada I and stock Armada II do); whether their hook changes the hit rule is not established.
- [x] Roots' `shieldScale` key (meaning not traced) may change the shield ellipsoid there; STA64 ignores it. (traced since, `docs/data/odf/shieldscale.toml`: it scales the ellipsoid of the ordnance hit test, the shield drawing and the placement up buffer, not the craft-station contact; STA64 applies the hit test in `combat/ordnance_motion.rs`)
- [ ] Craft-craft separation and the planner's turn radius are unchanged; a large ship turning into a gap can still overshoot (not reproduced).
- [ ] A leg crossing the outline grown by the body is checked against the contact region at points a unit apart, at most 512 of them: a leg longer than 512 units can pass a graze shallower than its sample gap. Short per-tick legs are exact to a unit.
- [ ] Whether the original's repair queue, like its build queue, is exempt from station collision is not established; STA64 steps the repair entry and exit clear of the outline instead.
- [ ] With a long outline a guided hull is carried further forward along its launch line before it turns to its rally point (the original's build queue releases it where its own queue manager does; not measured).
- [ ] A finished hull from a builder without a launch node is not guided out and is let go at its launch point, which may lie inside the builder's outline; it is pushed out sideways there.
- [ ] Queue entries are stepped with each ship's own body. A smaller ship behind a larger head can wait a little under its spacing behind the head (about 0.75 × the difference in radii, rounded to the 25-unit step); the gap stays positive.
