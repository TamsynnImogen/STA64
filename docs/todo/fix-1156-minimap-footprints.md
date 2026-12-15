# Minimap footprints: size, shape and redraw rules (#1156, PR #1699)

## Needs your check

- [x] #1156 (bench, #1772): a nebula patch's shape on the minimap is a rounded square with a short soft edge and a flat interior, each kind in its own colour (measured, stock Armada II); drawn that way since #1861. The corner radius and edge width are invented fractions of the patch size (INTERIM, `docs/todo/fix-1861-minimap-nebula-shape.md`).
- [?] #1156: on an Armada II map with nebulae (stock or Fleet Operations), the minimap's nebula patches are sized by the nebula model, and overlapping same-kind nebulae do not brighten where they meet (unsettled: the measured scene had one brighter strip; needs a clean scene with only two same-kind patches).
- [?] #1156: in an Armada I mission whose script moves a nebula, the minimap keeps the patch at the old place until something is built or destroyed, then shows it at the new place.

## Follow-ups

- [x] #1156 (bench, #1772): one isolated nebula on a map of known size, at two window sizes: does the footprint side match the model sphere rule? No: the shield-ellipsoid radius does (#1808).
- [ ] #1156 (bench, #1772): a nebula moved by a script: does its footprint wait for the next rebuild?
- [ ] #1156 (bench, #1772): Armada I with a non-uniform map sprite: which texture row and columns the cross reads (static read, low-medium confidence).
- [ ] #1156 (bench, #1772): Armada I's redraw triggers (create, destroy, move) and whether a resolved map sprite always replaces the icon: not read; STA64 applies the Armada II rule.
- [ ] #1156 (bench, #1772): a Fleet Operations hook-built craft class with a map sprite and no `mapSize`: the craft default or one texel.
- [x] #1156 (bench, #1772): the 16-bit map picture formats' blends, if a 16-bit display mode is still reachable (only the 32-bit one was read). (accepted: 16-bit display modes unlikely reachable; edge case)
- [ ] #1156: the minimap draws every object of the sim's view with these rules, script-built ones included; whether a nebula or field a mission script builds also gets its region effects in the sim (cover, routing) is not part of this change and not checked.
- [x] #1156: particle-emitter nodes add no points to the model sphere in STA64 (not read; no footprint model uses one). (accepted: Particle emitter nodes in model sphere; no footprint model uses one)
