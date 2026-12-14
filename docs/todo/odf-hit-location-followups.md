# Shots fly to and draw at their rolled hit location (#1975, part of #883)

## Needs your check

- [?] Static: whether a reflected shot or beam rolls its new location with the reflector as the shooter (facing blend from a reflector node). STA64 rolls it without a facing share (INTERIM).
- [?] Static: when the chain and plasma specials roll their location (both the flight and the hit routines call the roll) and with which shooter; STA64 still rolls theirs when the hit lands and flies them to the target's centre.

## Follow-ups

- [ ] The firing node is the listed node nearest the target among all listed nodes; the original first passes over nodes out of range, out of arc or behind a planet (same gap as the multi-node `weaponHardpoints#` item).
- [ ] The simulation's launch point and the drawn muzzle of a multi-node mount (and of a weapon gained in play) are still the list's first name; the aim and the facing blend use the node nearest the target.
- [ ] The drawing picks its own aim node from the rolled location (nearest its drawn muzzle), which can differ from the simulation's node when the muzzle differs; carry the simulation's node in the roll event.
- [ ] Armada I shots: the original aims them at the rolled location's node by the same rule; STA64's Armada I projectiles fly to the centre and roll their location when they land.
- [ ] Only the Fleet Operations 4.0 profile draws a cannon alternating over its slot's list (and the fire-arc preview of every listed node); every game now keeps the list, and the other Fleet Operations builds have the same `HardpointShift` rule.
- [ ] A shot in flight that is handed to a replacement entity (`retarget_replacement_shots`: a separation, a build product, a replaced unit) keeps the aim-node index it chose on the old unit's location list; on a replacement of another class it points at another node or, past the list, at the centre. Re-choose the node (or drop it to the centre) when the target is replaced (review of #1975).
