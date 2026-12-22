# buildHardpoint: the engine's class radius and model centre, no extra exit push (#2406)

## Needs your check

- [?] Bench (#1772), stock Armada II, Fleet Operations 3.x and 4.0 and Roots: a yard with a large sprite node (glow or flare) builds a ship; the ship appears at the node, leaves along its axis and turns to its rally point about 1.1 times the two class radii out, whether or not that point lies over the yard's outline, and the default rally sits at the sprite-inclusive model-centre height.

## Follow-ups

- [ ] #2406 The class radius used here is the model's class sphere radius already used for footprints (`UnitDef::sphere_radius`'s rule: the largest radius of the shield ellipsoid); the research note described it as the plain bounding sphere with sprite nodes. Compare the two rules on the bench against a yard's real exit distance and use the one that matches.
- [ ] #2406 Roots only: a positive `collisionRadius` sets the build radius (the key file's Roots rule). Stock Armada II, Fleet Operations 3.x and Evolution read no size from it; confirm that the Roots rule holds for the build exit as well as for the AI gate.
- [ ] #2406 Armada I (paused) keeps the horizontal bounding circle and the centre fallback; its own rule is not compared.
