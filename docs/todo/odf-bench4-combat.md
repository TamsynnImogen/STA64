# Bench batch 4 combat rules (#883, #1739, #1769, #1775)

## Needs your check

- [?] Bench: firing reach in a Fleet Operations build (the hooks add a check of their own before the engine's reach test; not traced).
- [?] Bench: a special ordered out of reach on a Fleet Operations build and on Roots (the hooks rewrite three calls in the follow-up; not read).

## Follow-ups

- [ ] Firing reach (#883): artillery and point targets, cannon target search, the Armada I area cannon, beam break and the attack approach's buffer and goal distances still measure on the map plane without radii (its stop test is the 3D reach); Armada I tests 3D from the firing hardpoint without radii (STA64: flat, centre to centre).
- [ ] A craft closing in for a special flies at normal speed (the bench saw a slow creep after the warp dropped); with `warpEnable` the warp should go on but ends with the replaced order (`clear_orders_keeping_warp` removes the scripted order that carries it); Armada I script specials keep their own path.
- [ ] Attack decloak (#1739): Armada I decloaks only once the hull-to-hull distance is below the weapon range, with no `cloakEnable` exception (not implemented); Roots also decloaks in an attack state without a target (STA64 has no such state); scripted attack jobs without an attack row do not decloak.
- [x] Nebula shields (#1775): with `shieldRate` 0 or less and a positive delay the engine never returns them (not implemented). (Armada I's return of the recorded value on the first tick outside is done, `nebula/shields.rs`.) (done: the countdown stands still without a `shieldRate`)
