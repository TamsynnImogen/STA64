# Follow-ups from `miningRate` live-shot tail behaviour

- [ ] A mining shot should keep the node it was fired at until its life ends; STA64's live shots credit from the freighter's current node (wrong after a redirect mid-shot) and are cut when the node is cleared by `drop_nodes` or a no-node dock run. Store the node per shot (new snapshot data).
- [ ] No test saves and restores mid-tail: stop a freighter with live shots, snapshot, restore, and check the shots keep crediting (the idle Miner record and the beam row both have to survive); `roots_zero_sprite_duration_credits_the_selected_pool_once_and_survives_restore` restores only before the stop.
- [ ] `a_stopped_freighter_finishes_its_live_shots_without_firing_new_ones` computes `total = before_stop + (cargo - before_stop)`, which is just `cargo`; assert on `cargo` directly.
