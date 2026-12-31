# PR #2959: bump-mapped hulls show their relief, hull textures are sharper in Fleet Operations and Roots

Evidence grade: measured for stock Armada II, Fleet Operations 4 and Roots; read from the executable, static, for Fleet
Operations 3. All rows apply to the Stock look; Armada I has no bump maps, only the
last row reaches it.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| bump texture in a SOD | all but Armada I | relief only when the content declared a bump suffix in `ART_CFG.h`; otherwise an ordinary, flat hull | relief for every mesh whose bump texture loads, without a declaration | the original draws it |
| ambient light on such a hull | all but Armada I | added as on any hull unless a suffix was declared | none, neither the map's nor the material's: the side away from every light is black, with a flat bump map too | the original lights bump-mapped meshes in a routine of their own |
| team group (`team*` material) on such a hull | all but Armada I | in the team colour | in the `diffuse` colour of its material, no team colour | same |
| lighting model 0 on such a hull | all but Armada I | flat, without light | lit like the other models | same |
| additive and blended groups of a mesh with a bump texture | all but Armada I | with a declared suffix: lit by the relief rule | lit like any other hull: ambient light, team colour, no relief (read from the executables, static) | same |
| light of nebulae and shots on such a hull | all but Armada I | lighting model 1 weaker with distance than model 2, model 0 none | every model like model 2 (read from the executables, static) | same |
| cut-out (`alphathreshold`) on such a hull | all but Armada I, also in the Refit look | cut unless a suffix was declared | not cut | same |
| sharpness of hull textures | Fleet Operations 3, Fleet Operations 4, Roots | the usual mip level | 1.1 levels sharper | the original does the same while a bump-mapped mesh is in view, for all textures; STA64 does it always, for hulls only |
| scene without a map (model viewer, main menu scene) | all | no ambient light: sides away from the lights could be black | a weak, even grey light on every hull, bump-mapped ones too | these scenes are STA64's own; the original games open on a flat picture (Armada I and II measured, the others read from data) |
