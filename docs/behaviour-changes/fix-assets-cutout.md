# PR #0000: Model parts are cut out, blended and drawn solid as their texture material says

Evidence grade: measured on Armada I, Armada II, Fleet Operations 4 and Roots for the `default` cut-out, `wormhole`, `translucent` and unknown names; read from the executables, static, for Fleet Operations 3.x and for every other row.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| texture material `default`, texture file with an alpha channel (32-bit TGA, 16-bit TGA with alpha bits, uncompressed DDS with an alpha mask, PNG with alpha), model file version 1.7 or later | all | drawn whole | texels under half alpha are cut out; not on a glowing mesh, not while relief is drawn | the engine swaps in its alpha-tested material when it reads such a mesh; the file's header decides, not the picture |
| texture material `wormhole` | all | added to the picture, unlit | laid over by the texture's alpha and lit like any blended group | the engine's `wormhole` material blends by alpha |
| texture material `translucent`, Stock look | all | laid over by the texture's alpha | laid over at a fixed half, whatever the alpha holds | the engine's `translucent` material has a fixed opacity |
| texture material names the engine does not build in and STA64 drew additive, unlit and two-sided (weapon and effect names), or blended (`zferengi`, `transparent`) | all | a look of STA64's own | solid, like `opaque` | a model file cannot define a texture material; the engine draws a name it does not know solid |
| texture materials `default_persp`, `nofilter`, `self_illuminating`, `wireframe`, `add_nomipf`, `cloaked`, `alpha_nof`, `interface` | all | solid, with a warning in the log | `add_nomipf` and `cloaked` add, `alpha_nof` and `interface` blend by alpha, the others stay solid; no warning | the engine builds these names in with those blends |
| a texture-material table entry (model file before 1.7) that blends by the source alpha, Stock look | all | blended | blended, and texels under half alpha are cut out | the engine alpha-tests every table entry whose two blend factors are not both "one" |
| a face group that names no lighting material of its model: a nebula's light on it, Stock look | all | as on a group of lighting model 2 | as on a group of lighting model 1 | the engine's default material is of model 1 |
