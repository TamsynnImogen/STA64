# Asset format records: models, materials, textures and sprite tables (PR #2855)

The gaps themselves are in the records (`docs/data/assets/`, handbook page Graphics > Format support). Here is what no record can carry.

## Follow-ups

- [x] Measure how sharp textures are at a distance against the original, and follow it. (continued in `fix-assets-textures.md`: the reported blur was a magnified texture without its relief; the comparison of a texture without level files is a bench line there)
- [ ] Settle what the original does where a record says it is not known: `sod.container.short_file`, `sprite.table.duplicates` (`texture.size.limits` has its line in `fix-assets-textures.md`).
- [ ] Measure the blend records in Armada I and the bump records in Fleet Operations 3 and 4; they are only read from the executable or the hook there.
- [ ] Compare how the back of a two-sided face is lit (`sod.mesh.cull`): STA64 lights it from its own side; the original also has a light routine for two-sided meshes, and which meshes take it is not read.
- [ ] Armada II family: sprite animations run on the game clock, so they stand still in a pause; only during a movie in the cinematic window do they run on real time (read from the executable, static). STA64 animates them on real time (`sprite.anim.clock`).
- [ ] Find out which Roots texts use the extra small font set (`sprite.font.size-sets`).
