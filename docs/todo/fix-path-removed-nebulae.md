# Pathfinding: removed nebulae stop shaping routes (#2368)

## Follow-ups

- [ ] Removed nebulae in the planner: each contribution of the effect cover is planned as its own hazard, so where a moved-then-removed nebula's leftover overlaps another nebula of the same kind (the two cancel and nothing acts there) the planner still goes round the overlap. Plan from the summed cover if a map shows it.
- [ ] Removed nebulae in the planner: whether the Armada II family's planner withdraws a removed nebula's cost is not established; Armada I keeps it (read from the executable, static). Bench a `lifeTimer` nebula across a route in Armada II and Fleet Operations to see which way ships fly once it is gone.
- [ ] Removed nebulae in the planner: if the reproduced leftover of moved-then-removed nebulae is dropped (#1485 decision), the planner follows without change; the test of the leftovers then changes with it.
