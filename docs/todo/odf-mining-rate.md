# Follow-ups from `miningRate` live-shot tail behaviour

- [ ] A mining shot should keep the node it was fired at until its life ends; STA64's live shots credit from the freighter's current node (wrong after a redirect mid-shot) and are cut when the node is cleared by `drop_nodes` or a no-node dock run. Store the node per shot (new snapshot data).
- [?] First-tick hit delay and end-frame rounding of a mining-beam shot: STA64 mines from the fire tick for `lifeSpan` ticks (at least one); the original's first-hit frame and end-frame boundary are not measured.
- [ ] No test saves and restores mid-tail: stop a freighter with live shots, snapshot, restore, and check the shots keep crediting (the idle Miner record and the beam row both have to survive); `roots_zero_sprite_duration_credits_the_selected_pool_once_and_survives_restore` restores only before the stop.
- [?] `Economy::drop_nodes` and a no-node dock run set the node to none; `tidy_beams` then ends the live shots at once, where the original's shot keeps its own target node until its life runs out (same root as the per-shot node item above).
- [?] A live shot keeps filling the hold while the freighter unloads at a dock and after it reaches empty (the credit lands after the `Delivered` event, so the freighter can leave with a small cargo); assumed to match the original, which never checks the freighter's phase, but not measured at the dock.
- [ ] `a_stopped_freighter_finishes_its_live_shots_without_firing_new_ones` computes `total = before_stop + (cargo - before_stop)`, which is just `cargo`; assert on `cargo` directly.
