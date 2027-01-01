# Freighter drop-off per game (odf/freighter-dropoff)

## Needs your check

- [?] Bench (#2946), Roots: give a half-loaded freighter beside a moon, with a mining station across the map, a Mine order without a target, on a human and on a computer seat. It should start mining the moon beside it and unload only when its hold is full. Read from the Roots executable, not run on the bench.

## Follow-ups

- [x] A freighter whose own node runs dry while it carries cargo, when the next node gives another resource: the engine empties the hold there too (one resource per hold, read from the executable, static); STA64 still sends that cargo home first. Done in odf/dry-node-cargo: the hold is emptied and the freighter mines the new resource.

- [x] Roots Mine step quirk: done in odf/remembered-dropoff-station. A full Roots freighter with no node heads for its remembered station while that station is dying, and keeps it in memory; stock and the other engines take the nearest station then.
- [x] Roots Mine step: the Fleet Operations hook redirects the stock step's node-pick call, but Roots' replacement step calls the engine's own node pick. Whether the hook also patches the replacement is not established; STA64 applies the hook rules to Roots' pick as before (interim). (settled by the measurement in `docs/todo/odf-mine-node-choice.md`: a Roots freighter told to mine without a node took the nearest node with an enemy group parked on it, which is the hook's pick; the engine's own would have gone to the farther one. STA64 keeps the hook rules. How the hook reaches the replacement step is not read.)
