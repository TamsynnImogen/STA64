# Render: alpha lightmaps glow on the meshes and at the strength the original uses

## Needs your check

- [?] Alpha lightmap (bench): compare one stock Armada II hull with a self-lit group and a strong team colour against the original, and an Evolution hull that carries only the mesh flag; no original frames were compared (#2946).

## Follow-ups

- [ ] Alpha lightmap: `A2FO_EMISSIVE_SUFFIX` maps, M3D models and specular are not covered by this rule (Part of #2217).
- [x] Alpha lightmap: no test reads a version 1.93 mesh flag of 4 from SOD bytes into `Mesh::flags` (`Model::from_sod`); `glow_parts` in `render/model_scene.rs` sets the flag after parsing. Give `sod_with_texture_materials` a flags argument and assert that a written 4 glows. (fix: `sod_with_mesh_flags` writes the flags and a test reads them back through `Model::from_sod`)
- [x] Alpha lightmap: the Armada I profile has no gate, so a mod's version 1.9+ SOD with the flag or a self-illuminating group glows there, where the original engine refuses such files. Decide whether the Sta1Classic profile ignores the flag. (fix: under Sta1Classic the mesh glow (flag or another group's material) is not drawn; a group's own self-illuminating material still glows; read from the executable, static)
