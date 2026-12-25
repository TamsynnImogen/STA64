# Minimap footprints use the engine's shield-ellipsoid radius (#1812, #1808)

## Needs your check

- [?] #1808: on a stock Armada II map with nebulae, the minimap's nebula patches are as wide as in the original (they were narrower before).

## Follow-ups

- [ ] #1808: the shield bubble and shield hits (`launch.rs` `ShieldGeometry` for the sim's torpedo and Armada I mine hits, the renderer's `ShieldHull` in `render/fx/impacts.rs`) fit their ellipsoid to a box of every mesh vertex of the model (`Sod::model_vertices`: all roots, through `model_transform`), while the original takes the box of the same points as the minimap (root subtree only, root transform left out, sprite-node corners included) and a sprite-only model still gets the square-root-of-three ellipsoid. A station's collision outline and the routes round it read the sim's shape too. Compare per profile and share one fit with `model_sphere.rs` (issue #2798); the sim's shape is in the content digest (replay bump).
- [ ] #1808: Fleet Operations, Dominion War and Evolution nebulae that mix meshes and sprites take the mesh-fit branch: not benched.
