# Textures: the file the original shows, level files, folder names (PR #2987)

## Needs your check

- [?] A Roots or Fleet Operations mod that ships a `.tga` where the game below has a `.dds` of the same name: the ship shows the game's DDS, as in the original, not the mod's TGA.
- [?] A texture with numbered level files (`_1`, `_2`): far away the ship shows the authored levels; a ship whose texture name is another's with a digit added keeps its own picture at every distance.

## Follow-ups

- [x] Bench (#2946): how a texture without level files looks at a distance in the originals (one level, read from the executable, static: sharp and restless), against STA64's generated levels (`texture.mip.none-generated`, and below the last authored level, `texture.mip.files-a2`). The blur a tester reported was a magnified texture without its relief, which levels do not touch; so nothing measured speaks against the generated levels yet. Continues the first line of `docs-asset-format-records.md`. (measured: one level; the generated levels are kept, docs/DIFFERENCES.md) (done in fix/asset-bench-rules)
- [x] An uncompressed DDS loses the levels it carries; all are generated from the largest (`texture.mip.dds-chain`). Read them. (fix: in the Fleet Operations family the levels in the file are read, normal maps included but not emissive maps, and only the missing ones made) (done in fix-textures-at-a-distance)
- [x] A block-compressed DDS with a single level is drawn from it at every distance; the hooks' loader generates the smaller levels (read from the hooks, static). Decoding such files costs too much video memory; generate the smaller levels and pack them again as blocks, keeping the file's own blocks for the largest (`texture.mip.dds-chain`). The map loader in `render/mapped.rs` reads a DDS the same way and wants the same step. (fix: in the Fleet Operations family the smaller levels are made and packed in the file's format, in both loaders) (done in fix-textures-at-a-distance)
- [x] The copy of a mod in the settings folder: the hooks ask it before the mod's own folder, STA64 ranks it below (Roots), and does not mount it for Fleet Operations 3 and 4, whose hooks keep it under the user's application data (`texture.search.mod-layers`). (accepted, docs/DIFFERENCES.md)
- [ ] Level files beyond `_9`: the Armada II family counts nine at most (read from the executable, static); STA64 reads on while files follow.
- [x] A sky model's textures repeat at the edge, where the Armada II family clamps them: a seam line is possible (`texture.address.clamp-sky`). Check first that no installed sky model maps beyond the picture's edge. (done in fix/assets-roots-rest: installed sky models do reach the edge)
- [x] The `@skip` colour of a sprite table makes a DDS transparent in Fleet Operations 4 and Roots; STA64 applies it to interface art and cursors only, not to sprites in the world (`texture.dds.colour-key`). (done in `fix/asset-round-2b`)
- [x] Armada I: check that a sprite node without its picture shows the node's colour, as in Armada II and STA64 (`texture.search.missing`). (read in fix/assets-leftovers: it does, static)
- [x] A picture larger than the graphics card allows is not tested; drop the largest levels instead of failing (`texture.size.limits`). (fix: the largest levels are dropped, a picture of one level is halved; unit tests with an invented limit) (done in fix-textures-at-a-distance)
- [x] Menu pictures under a standalone mod: the hooks still find the pictures of the game below (read from the hooks, static). Check what STA64's menu does there (`texture.shell.bmp`). (accepted, docs/DIFFERENCES.md)
- [ ] A texture name with a folder that exists only as a DDS: what the Fleet Operations hooks then draw was not followed; STA64 shows the DDS (`texture.search.subfolder-name`).
- [ ] Tools and tests that mount an install without the profile (`Vfs::mount_install` directly: the `model_textures` example, the shell art source) ask in STA64's own order and read level files as STA64's own mods do; route them through the profile's mount where they report or draw a game's textures.
- [ ] The Fleet Operations search chooses a loose file, but hands on only its path: where a nearer layer holds the same path inside an archive, that entry is read instead of the chosen file. Hand on the layer with the path.
