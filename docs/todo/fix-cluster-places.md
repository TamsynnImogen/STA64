# Places of a group order's bunches (PR #2747)

- [ ] Group moves: the places of an order's clusters are compared as if every group arrives heading straight for its goal (`crate::group::places`). A route that bends turns the places with its last leg, so large craft of two clusters can still end close together there.
- [ ] Group moves: where `crate::group::places` finds no free place for a cluster near enough to the ordered point (map edge, solids, other clusters of the order; with four or more clusters of large craft one line is not enough), the cluster keeps its old one, and its ships can still overlap those of another cluster.
- [ ] Group moves: `crate::group::places` does not ask whether a way leads to the place it moves a cluster to (`Sim::goal_is_clear`). Ships sent into a closed pocket stop at the nearest point they can reach.
- [ ] Group moves (FO4): with large ships in three bunches of three, one order is often still ended by the stuck-order watch, with the bunches' places apart (`crate::group::places`). Cause not traced.
- [ ] Group moves (Roots): with ships in three bunches of three, some still come to rest overlapping, seen from above, with the bunches' places apart (`crate::group::places`). They do not touch. Cause not traced.
- [ ] Group moves: with path planning switched off, `Sim::goal_is_clear` does not see damaging nebulae and belt tracks, and it never sees a black hole that is kept out of the planner (`addToPlanner = 0`). `crate::group::places` can then move a cluster into one.
