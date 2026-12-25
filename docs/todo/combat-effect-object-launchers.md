# Effect objects fire their searching cannons (combat/effect-object-launchers)

## Needs your check

- [?] Roots: an ability that hurts, disables or arms the ships around it through an invisible object now does so, on the ships its `hitMode` names and up to its number of targets.

## Follow-ups

- [ ] `[A2 FO3 FO4 Roots]` A `cannon`, `launcher` or `cannonimp` with `usePrimaryTarget = 1` that also sets `targetLocation` shoots at a stored point in the original. Which point that is on an effect object is not established; STA64 fires nothing (#2568).
- [ ] `[A2 FO3 FO4 Roots]` A `toggleweapon` on an effect object takes the object as its target, and each trigger switches it on or off (read from the executables, static). STA64 has no effect for it to switch; it goes with the ordnance effects (#2573).
