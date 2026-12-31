# PR #NNNN: Weapon, warp and repair effects by the originals' rules

Evidence grade: read from the executables, static, unless a row says otherwise.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| repair sparks (`<system>SparkTime`), who raises them | all but Native | every damaged system that nothing holds off, on a craft with crew | the systems the crew, a yard or a repair ship mends: none after a script's `CraftCanRepair(false)`, none on a destroyed system a timed effect holds; a damaged shield generator sparks under a Fleet Operations cloak, and a class without crew places sparks too | one routine mends the system and raises the spark |
| repair sparks | Native | every damaged system | only at a yard or in a repair ship's beam | STA64's own rule: the same question, and Native's crew repairs nothing |
| the hull's stretch at warp, with its selection bubble and shield hits | FO3, FO4, Roots | the hull kept its length | stretches as in stock Armada II | one warp effect in the whole family, which no hook changes |
| a shot in flight under the fog of war | Armada II, FO3, FO4, Roots | shown when its shooter was in sight at the fire, else only over ground in sight | shown while its shooter or its target is in sight, asked every frame; failing both, over ground in sight within the object culling distance | the original's rule; a target a nebula hides does not count for a shooter outside one |
| a model beam (mining, tractor, holding) of a shooter the player cannot see | all | the model was drawn all the same | hidden like every other shot | the rule for shots did not reach beams drawn as a model |
| a model beam whose model names no material | Armada II, FO3, FO4, Roots | added to the scene (glowing) | drawn opaque, the file's own default | nothing in the original makes a beam additive |
| `opaque` and unknown `@tmaterial` names on sprites and particles | all | blended by the picture's alpha | solid, whatever the alpha | the originals draw them solid (measured, Armada II and Roots) |
| `default` as the `@tmaterial` of a sprite or particle | all | blended by the picture's alpha | cut out at half alpha; solid where the picture has no alpha channel | the originals cut such a picture at one half (measured, Armada I and II); no sprite of the scene in the games' own data uses the name |
| sprite animations on models (blinking, colour cycles, flipbooks, scrolling textures) | Armada II, FO3, FO4, Roots | real time: ran on in a pause, ignored the game speed | the game's clock; real time while a movie plays in the cinematic window | the original's clock |
| `BEAM_MISS_LIFETIME` missing from `RTS_CFG.h` | Armada II, FO3, FO4, Roots | a beam that lost its target ended at once | drawn on for the engine's own short time, counted from the shot | the executables carry a default |
| `particleArt` of a micro-organism drain and a psionic disruption beam | Armada II, FO3, FO4, Roots | drawn nowhere | the model stands on the target while the drain or the disruption lasts | the original's rule; an ordnance without the key still draws nothing |
| a ship copier's shot that misses | Armada II, FO3, FO4, Roots | not seen | flies past its target | every special that misses does |
