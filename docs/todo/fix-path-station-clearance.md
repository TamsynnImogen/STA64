# Planner station clearance

## Needs your check

- [?] Playtest on stock Armada II: order a very large ship through the gap between an asteroid belt and a station that the station's footprint leaves open but its shield outline closes; it should go round, not plan in and stop.

## Follow-ups

- [x] Goal displacement (`goal_obstacles`) could use the shield ellipsoid's bounding sphere instead of the model circle. (duplicate of the first line of `fix-shield-pad-below-the-radius.md`)
- [ ] The planner blocks stations outright; the originals give their footprint a very high but finite cost. Not changed here.
- [ ] When no straightened leg keeps the clearance, string pulling falls back to the grid's own path, whose diagonal step round a box corner can pass up to a unit or two inside the clearance (SIM-21 still steers round it).
- [ ] Steering's exact outline test samples the whole leg, up to 512 points. Sample only the chord inside the grown outline: fewer points, and about one-unit spacing on long legs.
- [?] Watch: in unusual geometry a craft could alternate between planning while clear and SIM-21 detouring while resting against the outline. Each phase makes progress and the flight test converges.
