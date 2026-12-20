# Planner station clearance

## Needs your check

- [?] Playtest on stock Armada II: order a very large ship through the gap between an asteroid belt and a station that the station's footprint leaves open but its shield outline closes; it should go round, not plan in and stop.

## Follow-ups

- [ ] Formation followers and solids (ADR 0011 open question 4): a follower's slot point inside a solid's clearance that the leader's matching point is not near could fall back to the leader's track, as #1543 does for hazard nebulae. Needs a G5 amendment.
- [ ] The planner ignores turn radius: a slow-turning large ship aimed into a gap at an angle can still overshoot into a solid (not reproduced).
- [ ] The planner blocks stations outright; the originals give their footprint a very high but finite cost. Not changed here.
- [ ] When no straightened leg keeps the clearance, string pulling falls back to the grid's own path, whose diagonal step round a box corner can pass up to a unit or two inside the clearance (SIM-21 still steers round it).
