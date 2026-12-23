# Pathfinding: removed nebulae stop shaping routes (#2368)

## Follow-ups

- [ ] Removed nebulae in the planner: each contribution of the effect cover is planned as its own hazard, so where a moved-then-removed nebula's leftover overlaps another nebula of the same kind (the two cancel and nothing acts there) the planner still goes round the overlap. Plan from the summed cover if a map shows it.
- [x] Removed nebulae in the planner: no Armada II family engine or Fleet Operations hook withdraws a removed nebula's cost (executable and hooks, static), as Armada I; no bench needed for the rule. STA64's withdrawal stays a deliberate divergence (`pathing_cost` key note; Roots small batch PR).
- [ ] Removed nebulae in the planner: if the reproduced leftover of moved-then-removed nebulae is dropped (#1485 decision), the planner follows without change; the test of the leftovers then changes with it.
