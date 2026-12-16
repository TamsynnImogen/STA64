# Freighter drop-off per game (odf/freighter-dropoff)

## Needs your check

- [?] Bench (#1772), Roots: give a half-loaded freighter beside a moon, with a mining station across the map, a Mine order without a target, on a human and on a computer seat. It should start mining the moon beside it and unload only when its hold is full. Read from the Roots executable, not run on the bench.
- [?] Bench (#1772), stock Armada II: a freighter carrying one resource, with no station of its team that takes it and only nodes of another resource, told to mine without a node: it should drop the old cargo and mine the new resource. Read from the executable, not run on the bench.
- [?] Mine order without a node in stock Armada II with only a starbase that takes no dilithium: a half-loaded dilithium freighter should go on mining the nearest moon, keep its load and stop when full. The bench run covered a full hold only.

## Follow-ups

- [x] A freighter whose own node runs dry while it carries cargo, when the next node gives another resource: the engine empties the hold there too (one resource per hold, read from the executable, static); STA64 still sends that cargo home first. Done in odf/dry-node-cargo: the hold is emptied and the freighter mines the new resource.

- [ ] Roots Mine step quirk: when the freighter's remembered station still exists but fails the engine's liveness tests, a full freighter is sent to that station anyway. Same remembered-station test as the Roots no-node case; STA64 never remembers a station (no Mine order on a station), so the quirk cannot arise yet: it goes with the remembered-station follow-up in `docs/todo/odf-roots-dry-no-node.md` (read from the executable, static; outcome not measured).
- [ ] Roots Mine step: the Fleet Operations hook redirects the stock step's node-pick call, but Roots' replacement step calls the engine's own node pick. Whether the hook also patches the replacement is not established; STA64 applies the hook rules to Roots' pick as before (interim).
