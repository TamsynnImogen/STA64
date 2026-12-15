# Minimap footprints: size, shape and redraw rules (#1156, PR #1699)

## Needs your check

- [x] #1156 (bench, #1772): a nebula patch's shape on the minimap is a rounded square with a short soft edge and a flat interior, each kind in its own colour (measured, stock Armada II); drawn that way since #1861. The corner radius and edge width are invented fractions of the patch size (INTERIM, `docs/todo/fix-1861-minimap-nebula-shape.md`).
- [?] #1156: on an Armada II map with nebulae (stock or Fleet Operations), the minimap's nebula patches are sized by the nebula model, and overlapping same-kind nebulae do not brighten where they meet (unsettled: the measured scene had one brighter strip; needs a clean scene with only two same-kind patches).
- [?] #1156: in an Armada I mission whose script moves a nebula, the minimap keeps the patch at the old place until something is built or destroyed, then shows it at the new place.

## Follow-ups

- [x] #1156 (bench, #1772): one isolated nebula on a map of known size, at two window sizes: does the footprint side match the model sphere rule? No: the shield-ellipsoid radius does (#1808).
- [ ] #1156 (bench, #1772): a nebula moved by a script: does its footprint wait for the next rebuild?
- [ ] #1156 (bench, #1772): Armada I map sprite (bench): give a craft a non-uniform map sprite and compare which texture row and columns its minimap cross shows with STA64. (settled: Armada I's dot blend for a map sprite is read statically, but only with low to medium confidence: a square that is brightest on the centre cross and halves per texel away from it. Which texture row and columns the cross reads for a non-uniform sprite is the item's own bench question; read from the executable, static)
- [ ] #1156 (bench, #1772): Armada I minimap (bench): move, build and destroy objects and see when the minimap redraws, and whether a class with a map sprite always shows the sprite instead of its icon. (settled: Armada I's minimap redraw triggers (create, destroy, move) and whether a resolved map sprite always replaces the icon are not read statically. STA64 applies the Armada II rule; read from the executable, static)
- [ ] #1156 (bench, #1772): a Fleet Operations hook-built craft class with a map sprite and no `mapSize`: the craft default or one texel.
- [x] #1156 (bench, #1772): the 16-bit map picture formats' blends, if a 16-bit display mode is still reachable (only the 32-bit one was read). (accepted: 16-bit display modes unlikely reachable; edge case)
- [ ] #1156: Script-built nebulae and fields (Armada II family): give a nebula or asteroid field that a mission script builds its region effects in the sim (who is inside, cover, routing cost), as for a map-placed one. Still open: Armada I's rule. (fix: In the Armada II engine a nebula registers its region (the cells that decide who is inside it, and the routing cost when its class asks for one) as part of being built, and an asteroid field sets up its footprints the same way. Map loading is not involved, so a nebula or field a mission script builds acts like a map-placed one. STA64 takes nebula regions only from the map, so a script-built nebula has no effect in the sim; read from the executable, static)
- [x] #1156: particle-emitter nodes add no points to the model sphere in STA64 (not read; no footprint model uses one). (accepted: Particle emitter nodes in model sphere; no footprint model uses one)
