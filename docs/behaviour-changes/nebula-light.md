# PR #1816: Nebulae light their surroundings as in the original

Evidence grade for every row: read from the executable, static (stock Armada II; Fleet Operations and Roots run the
same routines; Armada I has the same light, pulse and lighting arithmetic, its registration not traced). Not measured.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| nebula light, Stock look | all | a Refit-calibrated light (glow x 1.4, reach 8x the falloff, the gas recipe's hue) that the Stock hulls did not take at all | ships and stations near a nebula's centre take its light: the glow colour as is, full strength up to `glow_falloff_start`, then fading to nothing over `glow_falloff_range`, times the material's diffuse colour and N.L, added to the map's lights | the engine's point light on every nebula |
| absent `red_glow` / `green_glow` / `blue_glow` / falloff keys, Stock look | all | no light (absent colour 0); falloff defaults STA64's own | the engine's defaults for colour and falloff, so a nebula that sets none still lights | the engine's defaults |
| nebula light pulse, Stock look | all | steady | the colour pulses by `*_glow_range` with the nebula's tumble phase, which only advances while the nebula is in view; channels floor at 0 | the engine steps the phase and sets the light each cycle the nebula was drawn |
| lighting model 1 materials, Stock look | all | (no nebula light) | take the nebula light divided by the distance once more, so much weaker; model 0 materials take none | the engine's per-light routine for that model (bug-compatible) |
| Refit's nebula light under the Stock look | all | on (lit non-hull parts) | off; other looks unchanged | the Stock look draws the engine's light instead |
| summed hull light, Stock look | Sta2Classic, Fo3, FleetOps4, Fo4 (Armada I already) | only the final colour clipped at 1, so light sums above 1 brightened the texture | the sum of ambient, map and nebula light is clamped to [0, 1] before the texture, so overlapping lights saturate instead of brightening past the texture | the engine's vertex lighting clamps each vertex's sum |
