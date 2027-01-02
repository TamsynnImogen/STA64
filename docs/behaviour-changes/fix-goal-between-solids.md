# PR #2957: A ship ordered into a gap too narrow for it stops at the nearest place with room

Evidence grade: STA64's own rule, not measured.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| destination of a plain move inside a solid whose edge lies in another solid (a field, planet or station close to another one) | all | the ship was sent to that edge, where it has no room | the ship is sent to the nearest place on the map that is clear of all solids, and its order ends there; planner and steering use the same place. Ships sent there after the first come to rest beside it. It is looked for on points 25 units apart, at most 1000 units away in X and Z; without one, as before. Unchanged: gaps the ship fits into, a destination covered by one solid only, builders, attackers, freighters at work, ships bound for a dock, a repair yard or a wormhole gate and formation followers | the ship flew to and fro before the gap until the stuck-order watch ended its order. The cost: in a few cases it now ends a little farther from the point than before, and between two stations, or with several ships sent to the same point as a group, a few orders that used to end by themselves are now ended by the watch |
