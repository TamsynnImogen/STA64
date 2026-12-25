# TODO from movement/formation-place-at-map-edge

- [ ] `shieldPad` in the Armada II family: try the original's formation spacing (the largest member's fitted and padded shield radius) again once wide ships get past parked crowds and narrow gaps without jamming (`movement-waypoint-radius.md`); the orders it cost ended there. The code and its test are on the branch `sim/formation-radius` (PR #2641). Condition: no game shows more ships that never arrive or more ended orders in groups of up to nine. Then delete the row in `docs/DIFFERENCES.md`.
- [ ] Two followers whose places both lie past the map's edge can get places close together, or the same one, once they are moved onto the map. Look at a wide formation led along the edge, and spread such places if ships push each other there.
