# Additive model parts ignore the texture's alpha; additive and blended parts are lit

## Needs your check

- [?] Stock look, an Armada II or Roots skirmish: engine glows and other additive parts of ships and stations should look as in the original from the lit and the unlit side, and yards, planet shells and Borg parts with blended groups should darken away from the light.
- [?] A ship with additive parts that cloaks: the parts should fade out as light. Not compared with the original.

## Follow-ups

- [ ] Overlapping additive layers, soft blended edges: the original adds and blends the stored colour numbers (measured, Armada II and Roots), STA64 blends in linear light, so overlaps come out darker. Options: (a) blend the Stock look's see-through parts into a second, non-sRGB view of the main texture, each of their shaders writing stored numbers (own render phase and pipelines for hulls, sprites, particles and shots; the scene behind needs no copy); (b) the whole Stock scene in stored numbers, encoded in every shader (touches every material, Bevy's included); (c) a corrected colour per part from a copy of the frame (wrong where parts overlap each other). (a) looks right; it needs a design first and covers the same open point for shots, bubbles and nebulae.
- [x] Sprite nodes and particles named `additive` still multiply their colour by the texture's alpha; the original ignores it (measured, Armada II and Roots). (done: the picture is loaded without its alpha, so ADR 0009's equality test stands)
- [ ] `translucent` groups blend by the texture's alpha; the original blends them at a fixed half (measured, Armada II and Roots). `wormhole` groups are still drawn additive and unlit; the original blends them by the texture's alpha (measured, same games).
- [ ] Solid hull groups of the Armada II family still multiply scene and material ambient, while additive and blended groups add them (measured); drop the special case in `render/stock/hulls.rs` when the hulls take the sum.
- [ ] A scene without a map (viewer, menu) sets a white ambient light, so under the sum its additive and blended parts show at full strength from every side in the Armada II family.
- [ ] Armada I and Fleet Operations: the light on additive and blended groups is read from the executables, not compared with a frame.
- [ ] Model beams: the light on an additive beam model is not established, so its groups stay flat in their `diffuse` colour (they ignore the texture's alpha now). Read or measure whether the original lights them.
- [ ] Additive groups of a background sky model still multiply their colour by the texture's alpha (they draw on the unlit general material).
- [ ] M3D models: additive and blended groups keep the general material (unlit, scaled by alpha; or its own light): nothing is measured or read for that format. The group name `transparent` is not one the original engine knows; STA64 blends it with its general material as before.
