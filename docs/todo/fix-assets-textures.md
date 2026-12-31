# Textures: the file the original shows, level files, folder names (PR #0000)

## Needs your check

- [?] A Roots or Fleet Operations mod that ships a `.tga` where the game below has a `.dds` of the same name: the ship shows the game's DDS, as in the original, not the mod's TGA.
- [?] A texture with numbered level files (`_1`, `_2`): far away the ship shows the authored levels; a ship whose texture name is another's with a digit added keeps its own picture at every distance.

## Follow-ups

- [ ] Bench (#2946): how a texture without level files looks at a distance in the originals (one level, read from the executable, static: sharp and restless), against STA64's generated levels (`texture.mip.none-generated`, and below the last authored level, `texture.mip.files-a2`). The blur a tester reported was a magnified texture without its relief, which levels do not touch; so nothing measured speaks against the generated levels yet. Continues the first line of `docs-asset-format-records.md`.
- [ ] An uncompressed DDS loses the levels it carries; all are generated from the largest (`texture.mip.dds-chain`). Read them.
- [ ] A sky model's textures repeat at the edge, where the Armada II family clamps them: a seam line is possible (`texture.address.clamp-sky`). Check first that no installed sky model maps beyond the picture's edge.
- [ ] The `@skip` colour of a sprite table makes a DDS transparent in Fleet Operations 4 and Roots; STA64 applies it to interface art and cursors only, not to sprites in the world (`texture.dds.colour-key`).
- [ ] A sprite node whose picture is missing adds solid white in the originals (measured in Armada II and Roots); STA64 draws a plain square in the node's colour, and a shot without its picture draws nothing (`texture.search.missing`).
- [ ] A picture larger than the graphics card allows is not tested; drop the largest levels instead of failing (`texture.size.limits`).
- [ ] Menu pictures under a standalone mod: the hooks still find the pictures of the game below (read from the hooks, static). Check what STA64's menu does there (`texture.shell.bmp`).
- [ ] A texture name with a folder that exists only as a DDS: what the Fleet Operations hooks then draw was not followed; STA64 shows the DDS (`texture.search.subfolder-name`).
- [ ] Front-end tools that mount an install without the profile (`Vfs::mount_install` directly: model viewer tests, shell art source) ask in STA64's own order; route them through the profile's mount where they draw mod textures.
