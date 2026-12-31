# PR #NNNN: Weapon, warp and repair effects by the originals' rules

Evidence grade: read from the executables, static, unless a row says otherwise.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| repair sparks (`<system>SparkTime`), who raises them | all but Native | every damaged system that nothing holds off, on a craft with crew | the systems the crew, a yard or a repair ship mends: none after a script's `CraftCanRepair(false)`, none on a destroyed system a timed effect holds; a damaged shield generator sparks under a Fleet Operations cloak, and a class without crew places sparks too | one routine mends the system and raises the spark |
| repair sparks | Native | every damaged system | only at a yard or in a repair ship's beam | STA64's own rule: the same question, and Native's crew repairs nothing |
| the hull's stretch at warp, with its selection bubble and shield hits | FO3, FO4, Roots | the hull kept its length | stretches as in stock Armada II | one warp effect in the whole family, which no hook changes |
