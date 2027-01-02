# Pathfinding: formation followers keep clear of solids (#2373)

## Follow-ups

- [x] Followers and solids, group move: only points on the way are left out of solids. On a straight leader leg past a narrow gap a group-move follower's shifted leg still meets the solid, and large members go round the outside of it (the group splits), as before this rule. Give the shifted leg the leader's track there (points before and after the solid, staggered per member so two members never share one). Done: `docs/behaviour-changes/movement-group-follows-track.md`.
- [ ] Followers and solids: after the gap a follower closes on its slot's line slowly, because its slot point lies at the leader's far aim point or destination; along the line it catches up only on arrival, flying at the leader's speed. Decide whether a follower off its slot's line steers at its slot beside the leader for a while (a general formation steering change, not only here).
- [ ] Followers and solids: two followers with the same slot distance (mirror slots of a line or wedge) get the same place in the file and are kept apart by separation only. Stagger them by slot rank if a playtest shows them jostling in a gap.
