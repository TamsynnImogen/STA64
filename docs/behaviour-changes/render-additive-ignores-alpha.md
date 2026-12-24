# PR #2623: additive model parts ignore the texture's alpha; additive and blended parts are lit

Evidence grade: measured for stock Armada II and Roots; read from the executables, static, for Armada I and Fleet
Operations. The rows apply to SOD models in the Stock look; M3D models and the Remaster look are unchanged.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `additive` SOD group, texture alpha | all | the added colour was multiplied by the texture's alpha | the alpha is ignored, the whole colour is added | the original adds the colour as it is |
| `additive` SOD group, light | all | unlit, always at full strength, material colour ignored | lit from its lighting material like the hull, darker away from the light; model 0 flat in its `diffuse` colour | the original lights every group alike |
| `additive` group of a beam model (`shotGeometry`), texture alpha | all | the added colour was multiplied by the texture's alpha | the alpha is ignored; still flat in its `diffuse` colour | same as any additive group |
| `alpha`, `atmosphere`, `translucent` SOD groups, light | all | lit by the engine's general material, model 0 included | lit from the lighting material like the hull; model 0 flat | same |
| ambient light on these groups | all | none (additive), general material (blended) | scene ambient plus material ambient; a team face takes the scene ambient alone | the original adds the two |
| `additive` group of a fading or cloaked unit | all | drawn as a blended surface during the fade | stays additive, its light scaled by the fade | follows from the rows above (not measured) |
| additive and blended groups of a copy out of sight | all | kept their own look | take the ghost lighting material like the rest of the copy | one lighting path for the whole model (not measured) |
