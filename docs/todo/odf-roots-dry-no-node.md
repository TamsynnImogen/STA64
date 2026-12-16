# Roots freighters with no node left (odf/roots-dry-no-node)

## Needs your check

- [?] Bench (#1772), Roots: a human freighter mines a small node dry with its hold partly full, no other node on the map and a mining station of its own nearby: it should stop beside the empty node with the load aboard, not fly to the station. Read from the Roots executable, not run on the bench.

## Follow-ups

- [x] Remembered drop-off station: done in odf/remembered-dropoff-station. A Mine order aimed at a transfer station (the context order on an own, built station that takes the carried resource, or a mission's Mine) makes the freighter remember it; a Mine order without a node, a stop while mining, or an invalid station at a use forgets it (moves, attacks and Mine on a node do not, measured statically, which corrects the "any later order" reading above). Roots' no-node step follows the remembered station as described here, with the quirk.
- [x] Roots marker freighters (the stop order sends them back to mining): done in odf/mine-order-differences. When the mining step ends with no node they keep their Mine order without a node, look for a node every update and start mining when one becomes available (read from the executable, static).
