# Fleet Operations wormhole gates transit as stock Armada II (PR #2482)

## Follow-ups

- [ ] Roots: miners on a mining trip and cargo or trader craft on a trade run plan their way through gate pairs whatever their team's travel switch (the Roots path planner adds Mine and Trading orders and the trader process to the switch; read from the executable, static). Needs the economy's mining and trade legs to ask for the way through a pair (`shorter_through`); the entry check above still applies. Tracked on #1791.
- [ ] The Armada II gate's right-click falls back to the plain action on a gate whose partner is gone or off the map (the entry check with its exit test); STA64 still shows the gate cursor there.
- [x] Review: no test round-trips a non-empty `Transits::emptied` through a snapshot (save after one craft has left the exit queue while another is still in transit, load, and check the restored sim sounds the closing at the same end and keeps the digest); add one to `wormholes_tests` (done: `a_gate_that_emptied_its_queue_keeps_its_closing_end_through_a_snapshot`).
- [x] Which end sounds when both gates of a pair qualify on the same tick (two entering craft, or the last craft dying outside a queue step): the original steps the newest object first, so the later-created gate sounds (read from the executable, static); STA64 takes the higher id (test `a_tie_between_both_gates_sounds_the_later_created_one`).
