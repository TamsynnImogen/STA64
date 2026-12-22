# Fleet Operations wormhole gates transit as stock Armada II (PR #2482)

## Needs your check

- [?] Fo3, FleetOps4 and Roots maps with a gate pair: a craft sent onto a gate dives into it along the entry spline, the pair grows open with its `openSound` at the gate it entered, the craft comes up out of the partner ahead along the way it was flying and the pair shrinks shut after it, the closing sound at the gate it entered.
- [?] Roots: a class whose `percentNebulaWarn` is exactly zero shows the plain move cursor over a gate when it is the only kind selected, and still goes through on a right-click.

## Follow-ups

- [ ] Roots: miners on a mining trip and cargo or trader craft on a trade run plan their way through gate pairs whatever their team's travel switch (the Roots path planner adds Mine and Trading orders and the trader process to the switch; read from the executable, static). Needs the economy's mining and trade legs to ask for the way through a pair (`shorter_through`); the entry check above still applies. Tracked on #1791.
- [ ] Armada II family: a guard or follower whose ward goes into a gate takes the same gate in every Armada II-family engine (the follow and guard steps ask the gate's entry check, which Roots extends with the zero-warning rule); STA64 does this for Armada I only (`follow_into_wormholes`). Build it for the family with `roots_refuses_gate_routes` applied in Roots.
- [ ] Fleet Operations fighters follow their carrier into a gate (all three hooks: a fighter whose carrier queues at a gate gets the go-through order directly, skipping the entry check, and carries its fighter duty through); STA64 has no carrier-follows-into-gate path for the hooks' fighter controller yet.
- [ ] Roots exit queue: a craft whose carried order was a repair trip stops instead of resuming it, and a trader process resumes trading like a cargo ship; no STA64 path carries a repair trip through a gate and no class maps to the trader process yet. Add both when they can occur.
- [ ] The Armada II gate's right-click falls back to the plain action on a gate whose partner is gone or off the map (the entry check with its exit test); STA64 still shows the gate cursor there.
- [ ] Bench (#1772): which end sounds when both gates of a pair gain an entering craft on the same tick, or the last craft dies outside a queue step (STA64: the lower id); the exit spline's end point and the spacing of several exits from one gate; the Roots audio rule for gate sounds (muted while the gate is unseen, no distance cull).
- [ ] Review: no test round-trips a non-empty `Transits::emptied` through a snapshot (save after one craft has left the exit queue while another is still in transit, load, and check the restored sim sounds the closing at the same end and keeps the digest); add one to `wormholes_tests`.
- [ ] Review: the closing end when the last craft dies is not always the lower id as the docs say: an earlier exit's `emptied` row still picks the end (both are INTERIM until the bench answers). Also a surviving gate whose partner was destroyed keeps its `emptied` row (saved and hashed) until it closes, and a script that links it again inherits it. Clear the rows when a pair breaks, or state the rule as it is.
