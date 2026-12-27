# PR #2905: Shield geometry in the Armada II family

Shot contact, station outlines and the rendered shield use the fitted class ellipsoid. Previously each used a mesh-only fit. Model scale applies to node positions and cloud radii, sprite sizes follow the sprite table, and shield padding applies once. All three axes must have positive extent for a simulation collision shape.

The point-set rule comes from the static engine evidence recorded in model_sphere.rs. Models whose fitted geometry changes can acquire a different content digest. Matched original-engine shield captures and station traffic comparisons remain open.
