# Bench batch 4 combat rules (#883, #1739, #1769, #1775)

## Needs your check

- [?] Bench: firing reach in a Fleet Operations build (the hooks add a check of their own before the engine's reach test; not traced).
- [?] Bench: a special ordered out of reach on a Fleet Operations build and on Roots (the hooks rewrite three calls in the follow-up; not read).

## Follow-ups

- [ ] Firing reach (#883): artillery and point targets, cannon target search, the Armada I area cannon, beam break and the attack approach's buffer and goal distances still measure on the map plane without radii (its stop test is the 3D reach); Armada I tests 3D from the firing hardpoint without radii (STA64: flat, centre to centre).
- [ ] Special order approach (#1769): the craft closes in at its normal speed (the bench saw a slow creep after the warp dropped); with `warpEnable` the orders end without a stop, but STA64 has no warp outside a warp or attack order, so the warp still ends with them; terrain artillery picks and Armada I script specials keep their own paths; Armada I has no warp, its player specials are not changed here.
- [ ] Attack decloak (#1739): Armada I decloaks only once the hull-to-hull distance is below the weapon range, with no `cloakEnable` exception (not implemented); Roots also decloaks in an attack state without a target (STA64 has no such state); scripted attack jobs without an attack row do not decloak.
- [ ] Nebula shields (#1775): Armada I returns the recorded value on the first tick outside whatever `shieldDelay` is (STA64 recharges from zero there); with `shieldRate` 0 or less and a positive delay the engine never returns them (not implemented).
