# Trial: glows added as stored numbers in a layer camera (#2949, PR #3001)

## Needs your check

- [?] The comparison frames of the trial (a battle and a nebula map, layer on and off, kept outside the repository): is the brighter, clipped overlap the look to go for? The layer is off unless `STA64_STORED_LAYER=1` is set or a performance run names the `stored-layer` toggle.

## Follow-ups

- [ ] The stored layer is a trial: `render/stored_layer.rs`, its shader and test, `STORED_OUT` in `fx/stock_shots.wesl`, `StoredLayerCamera`, the `stored-layer` performance toggle and the environment switch are removed in one PR if the look is not adopted. If it is: ADR 0009 S3 and S4 are amended first, then sprite nodes, see-through hull parts, particles and the fade copies get `STORED_OUT`, and the switch becomes the Stock look's rule.
- [ ] With the layer on, only the drawings of the shots' material are in it (shots, flares, sparks, shield hits, shields-down bands, explosions, bubbles), and with `STA64_STORED_LAYER_SPRITES=1` the sprite nodes (stock nebula puffs, running lights). See-through hull parts, particles (the exhaust behind a ship among them), the warp flash and the mining beam still blend as light, and are drawn before the layer whatever their depth order against it.
- [ ] With the layer on in a window at render scale 1, the HUD is drawn by the scene camera and so lies under the layer's glows: the composite camera of `render_scale.rs` has to stay on at scale 1 before the layer can be more than a headless trial.
- [ ] With the layer on, the action view's small picture draws the layer's things as light, as today.
- [ ] The layer camera gets its `Rgba8Unorm` picture by asking Bevy for `CompositingSpace::Srgb`, which Bevy answers for a 3D camera with a one-time warning and the format; re-check on every Bevy upgrade (the GPU test `stored_layer_gpu.rs` fails if the format is not given).
- [ ] An alpha-blended drawing in the layer over an area that already clips at full comes out brighter than in the original, and the layer's edge pixels are composited after the multisample resolve (both known from the design; not measured against the original).
