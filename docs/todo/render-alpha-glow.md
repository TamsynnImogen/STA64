# Render: alpha lightmaps glow on the meshes and at the strength the original uses

## Needs your check

- [?] Alpha lightmap (bench): compare one stock Armada II hull with a self-lit group and a strong team colour against the original, and an Evolution hull that carries only the mesh flag; no original frames were compared (#1772).
- [?] Alpha lightmap (frames): the brief's before/after headless frames were not produced (build queue): an Evolution ship with only the mesh flag, a stock Armada II ship with mixed groups in a strong team colour, and an Armada I ship (unchanged).

## Follow-ups

- [ ] Alpha lightmap: the original shares a lighting material by name between SODs (the first one loaded wins), so a group's self-illumination can come from another file's material of the same name; STA64 reads each SOD's own table. Not followed up in the executable (Part of #2217).
- [ ] Alpha lightmap: `A2FO_EMISSIVE_SUFFIX` maps, M3D models and specular are not covered by this rule (Part of #2217).
- [ ] Alpha lightmap: a glowing mesh whose hull look is not drawn (a surface-recipe rock, a native model) keeps its lit Bevy material and does not glow; the group-only case behaved the same before.
- [ ] Alpha lightmap: no test reads a version 1.93 mesh flag of 4 from SOD bytes into `Mesh::flags` (`Model::from_sod`); `glow_parts` in `render/model_scene.rs` sets the flag after parsing. Give `sod_with_texture_materials` a flags argument and assert that a written 4 glows.
- [ ] Alpha lightmap: the Armada I profile has no gate, so a mod's version 1.9+ SOD with the flag or a self-illuminating group glows there, where the original engine refuses such files. Decide whether the Sta1Classic profile ignores the flag.
