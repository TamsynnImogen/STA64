# Roots freighters with no node left (odf/roots-dry-no-node)

## Needs your check

- [?] Bench (#1772), Roots: a human freighter mines a small node dry with its hold partly full, no other node on the map and a mining station of its own nearby: it should stop beside the empty node with the load aboard, not fly to the station. Read from the Roots executable, not run on the bench.

## Follow-ups

- [ ] Remembered drop-off station (every Armada II family engine): a Mine order aimed at an own built station that takes the freighter's cargo (the freighter's context order on such a station) makes the freighter remember that station; any later order, or a Mine order without a target, forgets it. While the freighter carries cargo the engines unload there instead of at the nearest station; a remembered station that no longer qualifies (another team, wrecked, not built, no rate for the cargo, or an empty hold) is forgotten. In Roots' mining step with no node left: a still-valid remembered station takes the load whatever its amount, an invalid one is forgotten and the nearest station is used only when the hold is full, and with none remembered the freighter stops. STA64 has no Mine order on a station, so it never remembers one (read from the executable, static). Which computer-player or hook paths give such an order is not established. The Roots step's quirk (a remembered station that exists but fails the liveness tests still takes a full freighter, `docs/todo/odf-freighter-dropoff.md`) belongs to the same test.
- [ ] Roots marker freighters (the stop order sends them back to mining): when the mining step ends with no node, the engine's stop handler orders them to mine again, so they keep looking for a node every update and start mining when one becomes available; STA64 ends the work and they wait until the next order (read from the executable, static; interim).
