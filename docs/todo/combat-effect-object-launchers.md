# Effect objects fire their searching cannons (combat/effect-object-launchers)

## Needs your check

- [?] Roots: an ability that hurts, disables or arms the ships around it through an invisible object now does so, on the ships its `hitMode` names and up to its number of targets.

## Follow-ups

- [ ] `[Roots]` A `cannon`, `launcher` or `cannonimp` with `usePrimaryTarget = 1` that also sets `targetLocation` shoots at a stored point in the original. Which point that is on an effect object is not established; STA64 fires nothing. Nothing in Roots' own data needs it: no effect object there has such a weapon. Only the Fleet Operations 4 rule set that comes with Roots has some, and they are `special`, which Fleet Operations 3.x and 4 do not trigger on an object (read from data) (#2568).
- [ ] `[A2 FO3 FO4 Roots]` A `toggleweapon` on an effect object takes the object as its target, and each trigger switches it on or off (read from the executables, static). STA64 has no effect for it to switch; it goes with the ordnance effects (#2573). No effect object in stock Armada II, Fleet Operations 3.x, 4 or Roots has one (read from data).
- [ ] `[FO3 FO4 Roots]` A `cannonimp` with `targetSelf = 1` and its primary target in use would take the effect object itself; STA64 fires nothing. No effect object in the three games has one (read from data).
- [ ] `[Roots]` Whether a ship's cannon that gains energy damages a moon it finds is not established; STA64 does no damage. No weapon of a ship in Roots gains energy that way (read from data).
