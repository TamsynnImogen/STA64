# Fleet Operations wormhole gates transit as stock Armada II (PR #2482)

## Follow-ups

- [x] Review: no test round-trips a non-empty `Transits::emptied` through a snapshot (save after one craft has left the exit queue while another is still in transit, load, and check the restored sim sounds the closing at the same end and keeps the digest); add one to `wormholes_tests` (done: `a_gate_that_emptied_its_queue_keeps_its_closing_end_through_a_snapshot`).
- [x] Which end sounds when both gates of a pair qualify on the same tick (two entering craft, or the last craft dying outside a queue step): the original steps the newest object first, so the later-created gate sounds (read from the executable, static); STA64 takes the higher id (test `a_tie_between_both_gates_sounds_the_later_created_one`).
