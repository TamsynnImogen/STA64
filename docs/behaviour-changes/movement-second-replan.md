# PR #2689: A pinned ship gets past at the map's edge, and plans again at a second place

Evidence grade: not measured (STA64's own rule).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Stuck-order watch: replans per order | all | One. A ship that got past the first place and was held up at another lost its order there after 40 s | Two. After progress since the first replan, 20 s without headway plan the route again round the new place; the order ends 40 s after the last replan without headway. Where the second replan does not help either, the ship stands about 60 s at the second place before its order ends, not 40 s | A ship recovers where another way exists |
| Stuck-order watch: a goal at the edge of the map | all | The ship's replan was thrown away, because the goal counted as cut off; the ship stayed where it was and its order ended | The replan stands, as for any other goal | The planner itself accepts a goal within two cells of one it can reach; the replan's check now does too |
| Stuck-order watch: ships held up at one place | all | Each planned round a spot of its own, just ahead of it | They share the spot of the first one if it lies within a quarter of the spot's radius of their own. A ship keeps its own where the shared one would cover the ship or its goal, cuts the goal off, or is the one it was already held up with | One planner grid for the crowd instead of one each |
