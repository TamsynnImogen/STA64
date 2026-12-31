# Model parts are cut out, blended and drawn solid as their texture material says (PR #2985)

## Needs your check

- [?] [A1 A2 FO3 FO4 Roots] A model with a grid, a frame or a window whose part is named `default` and has a 32-bit texture shows holes there now. Compare one such model per game with the original, and look for a hull that got holes it should not have.
- [?] [A1 A2 FO3 FO4 Roots] A wormhole is lit by the map's lights and laid over the picture by its texture's alpha; before it was added as a glow. Compare with the original on a map with a strong light from one side.
- [?] [A1 A2 FO3 FO4 Roots] A sky or backdrop model with a `default` part and a texture with an alpha channel is cut out like a hull. The rule is the mesh reader's and so holds for every model, but no frame of a sky was compared.

## Follow-ups

- [ ] [A1] A mesh with a self-illuminating lighting material and a `default` part with an alpha texture is left whole, as in the Armada II family. Armada I has no whole-mesh glow; whether it cuts such a part was not read (`render/model_scene.rs`, `spawn_mesh`).
- [ ] `translucent` is a fixed half in the Stock look only: the Remaster look and an M3D model still blend it by the texture's alpha, and a blended table entry of a file before 1.7 is not cut there (`render/materials.rs`).
- [ ] A texture-material table entry (model file before 1.7) with blend factors other than the three pairs installed files use takes the nearest of them (`sta_assets/src/model.rs`, `table_blend`). No installed file has one.
- [ ] [A1 A2 FO3 FO4 Roots] `@skip` in a sprite table: Armada I makes the colour transparent, on sprites in the world too; Armada II and Fleet Operations 3 ignore it; Fleet Operations 4 and Roots use it for DDS pictures only (read from the executables and hooks, static). STA64 keys interface art in every game and no sprite in the world (`render/gui_sprites.rs`); the loaders there need the game profile.
- [ ] A 16-bit TGA counts as a texture with alpha when its header names alpha bits (read from the executables, static, not measured).
- [ ] [A2 FO3 FO4 Roots] Relief is drawn on the groups of a bump-mapped mesh that are drawn solid, unknown names included; its additive and blended groups (`wormhole` among them) are ordinary hulls. In the Armada II executable the bump path is chosen by the mesh flag alone and ignores the texture material once it draws; whether see-through groups leave that path before it was not read to the end. Needs a frame of the original (`render/hulls.rs`, `hull_material`).
- [ ] [FO3 FO4 Roots] The fixed level-of-detail bias of hull textures (`render/stock/hulls.rs`, `texture_bias`) comes on top of 8x anisotropic filtering and may undersample a hull seen at a flat angle (shimmer). To try: less bias while anisotropy is on.
