# Places of a group order's bunches (PR #2747)

- [ ] Group moves: `crate::group::places` does not ask whether a way leads to the place it moves a cluster to (`Sim::goal_is_clear`). Ships sent into a closed pocket stop at the nearest point they can reach.
- [ ] Group moves (FO4): with large ships in three bunches of three, one order is often still ended by the stuck-order watch, with the bunches' places apart (`crate::group::places`). Cause not traced.
- [ ] Group moves: with path planning switched off, `Sim::goal_is_clear` does not see damaging nebulae and belt tracks, and it never sees a black hole that is kept out of the planner (`addToPlanner = 0`). `crate::group::places` can then move a cluster into one.
