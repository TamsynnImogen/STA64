# Model parts are cut out, blended and drawn solid as their texture material says (PR #2985)

## Needs your check

- [?] [A1 A2 FO3 FO4 Roots] A model with a grid, a frame or a window whose part is named `default` and has a 32-bit texture shows holes there now. Compare one such model per game with the original, and look for a hull that got holes it should not have.
- [?] [A1 A2 FO3 FO4 Roots] A wormhole is lit by the map's lights and laid over the picture by its texture's alpha; before it was added as a glow. Compare with the original on a map with a strong light from one side.
- [?] [A1 A2 FO3 FO4 Roots] A sky or backdrop model with a `default` part and a texture with an alpha channel is cut out like a hull. The rule is the mesh reader's and so holds for every model, but no frame of a sky was compared.

## Follow-ups

- [x] [A1] A mesh with a self-illuminating lighting material and a `default` part with an alpha texture is left whole, as in the Armada II family. Whether Armada I cuts such a part was not read. (settled: Armada I's reader knows no self-illuminating material and refuses the file versions that carry one, read twice from the executable, static; no file it reads has such a mesh, so there is nothing to follow) (done in `fix/asset-records`)
- [ ] `translucent` is half the texture's alpha in the Stock look only: the Remaster look and an M3D model blend it by the texture's alpha alone, and a blended table entry of a file before 1.7 is not cut there (`render/materials.rs`).
- [ ] A texture-material table entry (model file before 1.7) with blend factors other than the three pairs installed files use takes the nearest of them (`sta_assets/src/model.rs`, `table_blend`). No installed file has one.
- [x] [A1 A2 FO3 FO4 Roots] `@skip` in a sprite table: Armada I makes the colour transparent, on sprites in the world too; Armada II and Fleet Operations 3 ignore it; Fleet Operations 4 and Roots use it for DDS pictures only (read from the executables and hooks, static). STA64 keys interface art in every game and no sprite in the world (`render/gui_sprites.rs`); the loaders there need the game profile. (done in `fix/asset-round-2b`: world sprites follow each game's rule; the cursors of the Armada II family continue in its todo file)
- [ ] A 16-bit TGA counts as a texture with alpha when its header names alpha bits: the rule of the Fleet Operations reader (read from the hook, static, not measured). Armada II reads no 16-bit TGA (read from the executable, static), Armada I was not read; STA64 shows such a file there too, by the same rule (`sta_assets/src/lib.rs`, `file_has_alpha`).
- [ ] [FO3 FO4 Roots] The fixed level-of-detail bias of hull textures (`render/stock/hulls.rs`, `texture_bias`) comes on top of 8x anisotropic filtering and may undersample a hull seen at a flat angle (shimmer). To try: less bias while anisotropy is on.
- [ ] A cut-out grid gets thinner with distance: the smaller levels of a texture average its alpha, so thin bars fall under one half. The originals do the same with their own levels; whether they look alike at a distance was not compared. Remedy to try if not: keep the covered share per level when levels are made (`render/textures.rs`).
- [ ] The shadow of a cut-out part is the shadow of the whole part (`render/hulls.rs`, prepass of the hull material).
- [ ] [A1] `interface` is solid and cut at half alpha in Armada I and blended by alpha in the others (read from the executables, static); STA64 blends it in every game. No installed model uses the name (`render/materials.rs`).
- [ ] While a unit fades (cloak, build), the original draws an alpha-tested part blended by its texture's alpha instead of cut (read from the Armada II executable, static); STA64 keeps the cut (`render/hulls.rs`, `alpha_mode`).
- [ ] An uncompressed 16-bit DDS with an alpha mask counts as a texture with alpha like a 32-bit one (rule of the measured 32-bit case; the 16-bit case itself not measured) (`sta_assets/src/dds.rs`).
- [ ] [FO3 FO4] A mesh with the bump flag is never cut out: measured on Roots with the bump option on and off, taken over for Fleet Operations 3.x and 4, which share the hook's bump drawing (`render/stock/hulls.rs`, `bump_mesh_is_never_cut`).
- [ ] A sprite or particle with `translucent` is laid over at a fixed half (`render/sprites.rs`); on a model part the original multiplies the texture's alpha in as well (measured on Armada II and Roots). Whether its sprites do the same was not measured.
- [ ] A mesh of a model file before 1.7 shows the picture of its material's name; a table entry whose second string names a different picture is not followed (`a2fmt/src/sod.rs`, `read_mesh`). Which of the two the original shows then was not measured; no installed file was checked for the case.
