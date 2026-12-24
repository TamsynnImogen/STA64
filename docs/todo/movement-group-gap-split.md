# Pathfinding: ships do not halt before a narrow gap they fit through

## Follow-ups

- [ ] Group moves still split at a gap: a follower's straight shifted leg meets the solid beside it and its own planning takes the outside way (the first follow-up of [fix-path-followers-solids.md](fix-path-followers-solids.md)). Giving the leg the leader's track changes a sentence of ADR 0011 G5, so it waits for that amendment.
- [ ] The planner misses a gap whose passable strip is narrower than its cells when no cell's centre lies in it: whether a craft goes through or round then depends on where the gap lies against the grid. A craft whose straight way is clear is not affected. Decide whether such a gap gets a finer grid or an exact test.
