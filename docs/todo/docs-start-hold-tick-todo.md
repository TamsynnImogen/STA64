# Slow ticks that come only once in a match (#2804)

## Follow-ups

- [ ] The tick in which the start hold of the weapons ends (`START_HOLD_TICKS`) is dear when hundreds of ships already face each other then: every ready weapon looks for its targets and its fire node at once (about 40 ms with 200 ships at war, normally 3 to 4 ms). It does not come back later in the match, since ships reach their targets one by one. Worth a fix only if a mission opens with a battle of that size.
- [ ] The first orders to a fleet build a path grid for each new body size in the same tick, from nothing (about 15 ms for 20 ships a side on a large map, 35 ms for 200 ships). A grid of the next smaller body could be the start for one of a larger, as every cell the smaller body blocks the larger one blocks too.
