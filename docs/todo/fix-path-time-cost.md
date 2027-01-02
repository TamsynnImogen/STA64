# Pathfinding: routes are costed by time, nebula danger by lasting damage (PR #2418)

## Follow-ups

- [ ] Routes by time: a craft that cannot move inside a harmless nebula (speed capped to zero) costs `MAX_COST` per cell, which is more than a dangerous nebula's cost, so it prefers a damaging nebula to one that only holds it.
