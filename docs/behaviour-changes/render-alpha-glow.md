# PR #2458: Render: alpha lightmaps glow on the meshes and at the strength the original uses

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| SOD mesh flag value 4 (alpha lightmap) | Sta2Classic, Fo3, FleetOps4, Fo4, Native | Ignored: only a group whose own lighting material is self-illuminating glowed | The whole mesh glows by its diffuse alpha when the flag is set (executable, static) | The original reads the flag and lights the whole mesh |
| Any self-illuminating group makes its whole mesh glow | Sta2Classic, Fo3, FleetOps4, Fo4, Native | Only that group glowed; other groups of the mesh, `team` groups included, drew lit | Every group of the mesh glows, so glowing texels of a `team` group no longer take the team colour (executable, static) | The original ors the group flag into the mesh flag |
| Glow strength, Stock look | Sta2Classic, Fo3, FleetOps4, Fo4 | The texture drawn at 1.8x where alpha marks glow (Refit's value leaked into Stock) | 1.0x (executable, static) | The original adds the texture unscaled |
| Blend of a glowing mesh | Sta2Classic, Fo3, FleetOps4, Fo4, Native | Authored `alpha`, `additive` or `alphathreshold` blends drew as authored | Drawn opaque, no cutout (executable, static) | The original swaps in its opaque glow material |
| Refit look glow factor | any, Refit look | 1.8x | unchanged | Refit's own choice |
| Armada I | Sta1Classic | a self-illuminating group glows alone | unchanged for stock files (version 1.8 or older, neither flag); the mesh flag and the whole-mesh rule are ignored, only a group's own self-illuminating material glows | executable, static: the engine refuses the versions that carry the flag |
