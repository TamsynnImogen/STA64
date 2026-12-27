# PR #2905: Shield geometry in the Armada II family

Shot contact, station outlines and the rendered shield use the fitted class ellipsoid. Previously each used a mesh-only fit. Model scale applies to node positions and cloud radii, sprite sizes follow the sprite table, and shield padding applies once. All three axes must have positive extent for a simulation collision shape.

The point-set rule comes from the static engine evidence recorded in model_sphere.rs. Models whose fitted geometry changes can acquire a different content digest. Matched original-engine shield captures and station traffic comparisons remain open.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Shield contact and station collision outline | Sta2Classic, Fo3, FleetOps4, Fo4 | Mesh-only fit | Class ellipsoid from the model root subtree, including sprite and cloud extents | The original uses the fitted class shape |
| Drawn shield | Same | Renderer fitted mesh bounds again | Renderer reads the scaled and padded simulation geometry when present | Shot contact and shield effects share a frame |
