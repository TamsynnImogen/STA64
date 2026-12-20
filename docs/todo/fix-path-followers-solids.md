# Pathfinding: formation followers keep clear of solids (#2373)

## Follow-ups

- [ ] Followers and solids, group move: only points on the way are left out of solids. On a straight leader leg past a narrow gap a group-move follower's shifted leg still meets the solid, and large members go round the outside of it (the group splits), as before this rule. Give the shifted leg the leader's track there (points before and after the solid, staggered per member so two members never share one).
- [ ] Followers and solids: after the gap a follower closes on its slot's line slowly, because its slot point lies at the leader's far aim point or destination; along the line it catches up only on arrival, flying at the leader's speed. Decide whether a follower off its slot's line steers at its slot beside the leader for a while (a general formation steering change, not only here).
- [ ] Followers and solids: the slot lane is tested a fixed way ahead (the follower's lead or its slot distance, plus twice the slot distance; STA64's own). Bench how far ahead the originals' followers bunch at a gap, if they do, and tune the length.
- [ ] Followers and solids: two followers with the same slot distance (mirror slots of a line or wedge) get the same place in the file and are kept apart by separation only. Stagger them by slot rank if a playtest shows them jostling in a gap.
- [ ] Followers and solids: moving asteroid fields are not solids to the rule. Since #2370 avoidance passes behind them as dynamic obstacles, while `Sim::obstacles` (which the rule reads) still leaves them out; decide whether formation followers file behind the leader past a moving field too, from #2370's swept shapes.
- [ ] Followers and solids: a follower filing behind the leader at warp keeps G7's warp pace (only the impulse pace is replaced). Check a warp formation move through a narrow gap once warp routing passes gaps.
