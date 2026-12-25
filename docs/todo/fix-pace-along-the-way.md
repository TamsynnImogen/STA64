# Pace of formation followers (PR #2787)

- [ ] Group moves: the slots of a formation turn with the hull of its leader also where that is a craft that flies with any side ahead (Borg flight control). The original turns them with the direction of the formation (read from the executable, static).
- [ ] Stuck-order watch: where a stopped craft pushes the goal of a formation follower on its own way (`solo_target`) beyond the map's edge, the watch's row holds the point on the map and `watch_progress` gets the one off it, so the way left is not measured and the order can end after 60 s although the ship gets nearer (from reading `crate::watchdog`, not seen in a run).
