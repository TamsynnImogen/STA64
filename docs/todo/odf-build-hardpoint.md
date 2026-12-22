# buildHardpoint: the engine's class radius and model centre, no extra exit push (#2406)

## Needs your check

- [?] Bench (#1772), stock Armada II, Fleet Operations 3.x and 4.0 and Roots: a yard with a large sprite node (glow or flare) builds a ship; the ship appears at the node, leaves along its axis and turns to its rally point about 1.1 times the two class radii out, whether or not that point lies over the yard's outline, and the default rally sits at the sprite-inclusive model-centre height.

## Follow-ups

- [ ] #2406 The class radius used here is the model's class sphere radius already used for footprints (`UnitDef::sphere_radius`'s rule: the largest radius of the shield ellipsoid); the research note described it as the plain bounding sphere with sprite nodes. Compare the two rules on the bench against a yard's real exit distance and use the one that matches.
- [ ] #2406 Roots only: a positive `collisionRadius` sets the build radius (the key file's Roots rule). Stock Armada II, Fleet Operations 3.x and Evolution read no size from it; confirm that the Roots rule holds for the build exit as well as for the AI gate.
- [ ] #2406 Armada I (paused) keeps the horizontal bounding circle and the centre fallback; its own rule is not compared.
- [ ] #2406 `buildHardpoint` is `partial` in the Armada II family until the sphere compare above is done; regrade to `yes` then.
- [ ] #2406 The two sphere rules differ beyond the shield fit: `model_sphere` (sta_content) leaves out particle-cloud emitters, keeps oriented sprite-node sizes unscaled by `scaleSOD` and reads only the last parentless node's subtree; `engine_model_sphere` (sta64 render, transport glow) counts cloud emitters, scales oriented sprite corners with the model and walks every node. A yard with a cloud emitter gets a smaller class radius than the engine's point set gives. Settle which point set the class sphere uses (the shield fit reads the box of the same points) and share one point collector in sta_content.
- [ ] #2406 After the exit leg STA64's separation still pushes a craft let go inside its builder's shield outline out radially (the hull is no longer guided). `a_new_hull_is_let_go_at_the_end_of_the_exit_leg_even_inside_its_builders_outline` stops at the release; add steps after it and decide whether the push matches the original (the removed code's comment said the original's build queue is not pushed by stations).
