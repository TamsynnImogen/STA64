# Doubled node names, bump map level files, `@skip` in the world, a sky's additive parts, saved copies (PR #3037)

## Needs your check

- [?] [A2 FO3 FO4 Roots] A hull with a bump map far away: the relief comes from the bump map's own level files now, not from its largest picture made smaller. Compare a far hull under a moving light with the original (read from the executable, static; no frame of the original was compared).
- [x] [A1 A2 FO3 FO4 Roots] A world sprite under `default` whose picture has a soft alpha: is it blended by the alpha or cut at half in the running original? The code of the Armada II family reads as blended (static), STA64 cuts. One sprite node with an alpha ramp before a white plate decides; no installed file has one (`sprite.blend.default`). (measured in Armada II and Roots: solid; followed on sprite nodes of models in the Armada II family) (done in fix/asset-bench-rules)

## Follow-ups

- [x] [A2 FO3 FO4 Roots] Continues the level-file lines of `fix-assets-textures.md` and `fix-textures-at-a-distance.md`: below the last authored level file STA64 still makes smaller levels, for pictures and now for bump maps alike, where the original has none (read from the executable, static). Waits for a comparison with the running original (`texture.mip.files-a2`, `texture.mip.none-generated`). (measured: the last level stays) (done in fix/asset-bench-rules)
- [ ] [FO3] Continues the second-picture line of `fix-assets-models.md`: on a bumped mesh the original takes an assimilated craft's second picture for a height map; installed files of Fleet Operations 3 reach it (`sod.mesh.alternate`). Accepted for Armada II and Fleet Operations 4 (docs/DIFFERENCES.md).
- [x] [A2 Roots] Continues the `@tile_u` line of `fix-assets-sprites.md`: installed files of Armada II and of Roots reach it: the original shows the whole picture per repeat, STA64 the rectangle (`render/fx/stock_shots.rs`, `sprite.option.tile-u`). Accepted for Fleet Operations 3 and 4 (docs/DIFFERENCES.md).
- [ ] `@skip`: the colour belongs to the picture, and of several sprite lines that name one picture with and without a colour STA64 lets the last decide; which the originals take was not read (`render/textures/rules.rs`). A keyed picture's smaller levels are made from its largest, whatever levels its file holds.
- [ ] [A1 A2 FO3] STA64 keys the TGA cursor pictures under `@skip` in the Armada II family too, where the texture loader ignores the colour; whether the cursor code keys them on its own was not read (`render/gui_sprites.rs`, `ui/cursor.rs`).
- [ ] [A1] Not read in Armada I, and what keeps its grades: where a freighter docks at a starbase and the worker point (`sod.node.hardpoints`), which folders the search for a menu background covers (`texture.shell.bmp`), the default interface table of a race without one and the marks' lookup (`sprite.table.gui`), and what it does with a texture its graphics card does not take (`texture.size.limits`).
- [ ] [A1 A2 FO3 FO4 Roots] `sprite.option.anim`: the cursor's clock runs on in a pause (`ui/cursor.rs`). (Interface pictures play since fix/asset-bench-rules.)
- [ ] [A1] `sod.node.borg`: what Armada I shows of the assimilated parts on a craft drawn with another model, and on the pieces of a wreck, was not read (`render/units.rs`, `render/model_scene.rs`).
- [ ] `@skip` on a world sprite: the cleared texels are black, so the smaller levels made from the picture are a little darker along the cut edge (`render/textures.rs` `keyed_sprite`); how Armada I draws a keyed texel was not followed (accepted, docs/DIFFERENCES.md).
