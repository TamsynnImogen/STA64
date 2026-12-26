# Asset format records: models, materials, textures and sprite tables (PR #0000)

The gaps themselves are in the records (`docs/data/assets/`, handbook page Graphics > Format support). Here is what no record can carry.

## Follow-ups

- [ ] Decide whether STA64 keeps generating smaller levels for a texture without level files (`texture.mip.none-generated`) and levels below the last authored one (`texture.mip.files-a2`). The original draws the full size at any distance, or the last level there is. If kept: a row in `docs/DIFFERENCES.md`, then `yes`.
- [ ] Decide whether hull light per pixel instead of per vertex (`material.model.lambert`) is an accepted difference, as it already is for nebula light and the cloak ripple; the row in `docs/DIFFERENCES.md` then covers it.
- [ ] Decide whether the "Team Colors" setting may change textures at once (`material.team.off_texture`); the original changes them when it next reads the model.
- [ ] Settle what the original does where a record says it is not known: `sod.container.short_file`, `sod.mesh.tail_list`, `sod.node.lights`, `sod.node.oq`, `sod.node.mrm`, `texture.size.limits`, `texture.dds.background-load`, `sprite.table.duplicates`.
- [ ] Measure the bump and blend records in Fleet Operations 3 and 4 and in Armada I; they are read from the executable there and measured only in Armada II and Roots.
