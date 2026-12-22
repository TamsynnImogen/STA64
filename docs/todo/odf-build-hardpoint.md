# buildHardpoint: the engine's class radius and model centre, no extra exit push (#2406)

## Needs your check

- [?] Bench (#1772), stock Armada II, Fleet Operations 3.x and 4.0 and Roots: a yard with a large sprite node (glow or flare) builds a ship; the ship appears at the node, leaves along its axis and turns to its rally point about 1.1 times the two class radii out, whether or not that point lies over the yard's outline, and the default rally sits at the sprite-inclusive model-centre height.

## Follow-ups

- [ ] #2406 The class radius used here is the model's class sphere radius already used for footprints (`UnitDef::sphere_radius`'s rule: the largest radius of the shield ellipsoid); the research note described it as the plain bounding sphere with sprite nodes. Compare the two rules on the bench against a yard's real exit distance and use the one that matches.
- [ ] #2406 Roots only: a positive `collisionRadius` sets the build radius (the key file's Roots rule). Stock Armada II, Fleet Operations 3.x and Evolution read no size from it; confirm that the Roots rule holds for the build exit as well as for the AI gate.
- [ ] #2406 Armada I (paused) keeps the horizontal bounding circle and the centre fallback; its own rule is not compared.
- [ ] #2406 `buildHardpoint` is `partial` in the Armada II family until the sphere compare above is done; regrade to `yes` then.
- [ ] #2406 The two sphere rules (`model_sphere` in sta_content, `engine_model_sphere` in the sta64 transport glow) still differ in two points: `model_sphere` keeps oriented sprite-node sizes unscaled by `scaleSOD` and reads only the last parentless node's subtree (both documented in its module text as read from the executable and fitted to measured nebula footprints), where the glow's sphere scales oriented corners and walks every node. Cloud emitters are now counted by both (`SphereTables::cloud_radius`). Settle on the bench which point set is right and share one collector (the glow's `Model` is not a `Sod`, and its tests pin the scaled corners, so the two were not merged here).
- [x] #2406 After the exit leg a craft let go beyond its builder's shield outline drives on without a jump (`a_hull_released_beyond_the_outline_drives_on_without_a_jump`). A craft let go inside the outline (a class radius smaller than the outline, invented) is moved out in one step by station collision, to just past the outline, and stops there if its rally lies inside it; real content's class radius is the outline's largest radius, so only a node pointing inward can end the leg inside. The push in the guided exit stays removed.
- [?] #2406 Bench a yard whose build node points inward or sideways (exit leg ends inside the outline): does the original's craft pass through, or is it moved?
