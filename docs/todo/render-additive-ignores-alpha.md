# Additive model parts ignore the texture's alpha; additive and blended parts are lit

## Follow-ups

- [x] Overlapping additive layers, soft blended edges: the original adds and blends the stored colour numbers (measured, Armada II and Roots), STA64 blended in linear light, so overlaps came out darker. (done in `fix/stored-glows` in the Stock look; what still blends light is in `fix-stored-glows.md`)
- [x] Sprite nodes and particles named `additive` still multiply their colour by the texture's alpha; the original ignores it (measured, Armada II and Roots). (done: the picture is loaded without its alpha, so ADR 0009's equality test stands)
- [x] `translucent` groups blend by the texture's alpha; the original blends them at a fixed half (measured, Armada II and Roots). `wormhole` groups are still drawn additive and unlit; the original blends them by the texture's alpha (measured, same games). (done in the Stock look; the rest is in `fix-assets-cutout.md`)
- [x] Solid hull groups of the Armada II family still multiply scene and material ambient, while additive and blended groups add them (measured); drop the special case in `render/stock/hulls.rs` when the hulls take the sum.
- [x] A scene without a map (viewer, menu) sets a white ambient light, so under the sum its additive and blended parts show at full strength from every side in the Armada II family.
- [x] Additive groups of a background sky model still multiply their colour by the texture's alpha (they draw on the unlit general material). (done in `fix/asset-round-2b`)
- [ ] M3D models: additive and blended groups keep the general material (unlit, scaled by alpha; or its own light): nothing is measured or read for that format. The group name `transparent` is not one the original engine knows; STA64 blends it with its general material as before.
