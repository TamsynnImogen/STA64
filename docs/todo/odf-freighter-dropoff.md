# Freighter drop-off per game (odf/freighter-dropoff)

## Needs your check

- [?] Mine order without a node in Roots: give a half-loaded freighter beside a moon, with a mining station across the map, a Mine order without a target. It should start mining the moon beside it and unload only when its hold is full. Read from the Roots executable, not run on the bench.
- [?] Mine order without a node in stock Armada II with only a starbase that takes no dilithium: a half-loaded dilithium freighter should go on mining the nearest moon, keep its load and stop when full. The bench run covered a full hold only.

## Follow-ups

- [ ] Roots Mine step quirk: when the freighter's remembered station still exists but fails the engine's liveness tests, a full freighter is sent to that station anyway. Not traced to a player-visible case; STA64 drops an invalid remembered station (read from the executable, static; outcome not measured).
- [ ] Roots Mine step: the Fleet Operations hook redirects the stock step's node-pick call, but Roots' replacement step calls the engine's own node pick. Whether the hook also patches the replacement is not established; STA64 applies the hook rules to Roots' pick as before (interim).
