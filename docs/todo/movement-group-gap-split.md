# Pathfinding: ships do not halt before a narrow gap they fit through

## Follow-ups

- [x] Group moves still split at a gap: a follower's straight shifted leg meets the solid beside it and its own planning takes the outside way (the first follow-up of [fix-path-followers-solids.md](fix-path-followers-solids.md)). Giving the leg the leader's track changes a sentence of ADR 0011 G5, so it waits for that amendment. Done with the amendment: `docs/behaviour-changes/movement-group-follows-track.md`.
- [ ] A formation follower flying straight at its slot point (or its point on the leader's track), with no planner aim point between, is still treated as before: a point nearer to a solid than a destination may be is moved out, and within deploy reach the follower holds for that tick. No halt from it was seen in the gap runs. Decide whether such a point counts as on the way while the leader moves, with a test that fails first.
- [ ] The planner misses a gap whose passable strip is narrower than its cells when no cell's centre lies in it: whether a craft goes through or round then depends on where the gap lies against the grid. A craft whose straight way is clear is not affected. Decide whether such a gap gets a finer grid or an exact test.
