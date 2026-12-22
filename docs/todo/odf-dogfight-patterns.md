# Dogfight patterns follow each game (PR #0000)

## Needs your check

- [?] Stock Armada II: an ordered fly-by and circle look like the original's: fly-by runs that pass the target on alternating sides, circles at the expected radius and lead (needs a bench run of the original).

## Follow-ups

- [ ] Roots cloverleaf: the Roots engine adds a regular-weapon shot each update for its hook fighter and build-yard classes while they fly the cloverleaf idle (no order), when the target is not at green alert and not scouting. STA64 does not model it; how it combines with STA64's own fire choice is not established. `westBuffer` stays partial under Roots until it is.
- [ ] Fly-by: where the original clears a craft's run (its started flag) is not established; STA64 keeps a run for as long as the craft attacks the same target and starts a new one with a new attack.
- [ ] Circle, interim: a radius raised to the point-aimed minimum past the craft's longest weapon range leaves no height at range (the engine takes the root of a negative number there); STA64 takes zero.
- [ ] Circle: the engine keeps the steering within the combat height bounds; STA64 steers at the aim point with its normal controller and does not apply that check here.
- [ ] Pattern reach: the longest range of all weapons is taken over every weapon of the class, tools and resource beams included; which weapons the engine's carrier record counts is not read in detail.
- [ ] Map clamp: aim points are clamped to the map bounds in the plane; the engine's map-edge routine may also hold the point inside an edge margin, not read.
- [ ] `ANCHOR_PURSUIT_POINT_ANGLE` content digest: raw `Rules` outside a loaded profile cannot tell content without the entry from content that sets it exactly to the other game's value (harmless once loaded).
