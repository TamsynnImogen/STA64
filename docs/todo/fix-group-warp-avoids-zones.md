# Groups on a warp move go round a planet's no-warp zone together (PR #3018)

## Needs your check

- [?] Armada II, nine ships on a warp move in formation past a planet, the group's edge over the planet's no-warp zone: the edge ships swing round the zone at warp, most often on the leader's side, and take their places again behind it; nobody drops out of warp before the goal. The same with the group move (the other move mode).

## Follow-ups

- [ ] The planner prices a cell of a no-warp zone by `cfg_WARP_INHIBITION_COST` (STA64's default where the header has none: ten times open space), not by the time lost at impulse. Round one zone that is always the faster way; round a row of overlapping zones a ship can take a way that is slower than crossing. Decide whether the price follows the time (ADR 0011 G15) where the header sets none.
- [ ] Pace (not built): the leader does not slow down for a follower on its way round a zone. In the test scenes the group arrives within a second without it. It would take a lower warp cap for the leader while a follower plans its own leg, with a limit so that a follower that cannot get on holds nobody.
- [ ] Not measured in the originals: whether a follower of a group leaves warp at the points of its leader's way round something, and where it crosses a no-warp zone. STA64's followers now stay at warp with their leader; a measurement on the bench would settle the row in docs/DIFFERENCES.md and the two "end of warp" rules.
- [ ] A follower that ends its own way back into the formation a few ship lengths short of the goal while the group is still under way stays there when the group dissolves, as it counts as arrived (seen before and after this change, rarely). Decide whether it should fly on to its place.
- [ ] A group on a warp move past a zone plans for its followers as well: about 0.1 ms per tick and group of nine in the measuring scene, and one tick of up to 50 ms when eight groups start at once (group moves cost that already). Spread the first searches over several ticks if that shows in play.
- [ ] A goal beside a planet's zone: a wide ship whose own place there lies inside the zone as its hull counts it, or behind the planet, still crosses the zone on its last leg, as a ship sent there alone does. Two rules were tried in scenes with a small leader and two or four wide ships (the group's zone priced until the last leg; the smallest zone for followers' points) and brought no fewer crossings.
