# Shots fly to and draw at their rolled hit location (#1975, part of #883)

## Needs your check

- [?] Plasma and chain specials, Armada II family: the plasma special rolls its location when made, like any shot (shooter and firing node, so the facing blend applies) and flies to that location's aim node. The chain special also rolls when made; at each landing it rolls again on the craft hit (its shooter as attacker, no firing node, so no facing blend), applies that hit, and aims the next jump at the newly rolled location's node on the next target nearest to the node it reached. Armada I: no change. (build-ready: A2, FO 3.x, FO 4, Roots: as stated (executable, static))

## Follow-ups

- [x] The firing node is the listed node nearest the target among the nodes that pass: the original first passes over nodes out of range, out of arc or behind a planet, then takes the nearest of the rest (Armada II family; same gap as the multi-node `weaponHardpoints#` item). (build-ready: A2, FO 3.x, FO 4, Roots: as stated in the item (executable, static))
- [x] The simulation's launch point and the drawn muzzle of a multi-node mount (and of a weapon gained in play) should be the firing node chosen for the shot (as in odf-hit-location-followups.md), not the list's first name. (build-ready: No per-game rule beyond odf-hit-location-followups.md: STA64 wiring)
- [x] The drawing picks its own aim node from the rolled location (nearest its drawn muzzle), which can differ from the simulation's node when the muzzle differs; carry the simulation's node in the roll event. (build-ready: No per-game rule needed: carry the simulation's aim node in the roll event so the drawing aims where the sim does)
- [ ] Armada I shots: the item says the original aims them at the rolled location's node by the same rule, but the Armada I mine trace shows Armada I rolling its location at the hit and aiming at the root; whether ordinary Armada I shots carry a location from firing is not settled. (bench: A1: mines aim at the root and roll at the hit (executable, static); ordinary shots not traced. Bench or static question: does an Armada I torpedo fly to a node (location rolled at firing) or to the centre?)
