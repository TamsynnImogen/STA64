# PR #1991: Effect keys from sweep slice M2 follow each game

Evidence grade for every row: read from the executable, static (Armada I and stock Armada II; the Fleet Operations hooks; the Roots engine). Presentation only.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| build sparks, Stock look | all | STA64's procedural welding streaks at stations and yards | a sprite (`weldingSpriteName`) sized by `weldingRadius` runs along each edge of the newly revealed geometry at `weldingSpeed`; the procedural streaks stay in the Remaster look only | the original draws its build sparks this way from these keys |
| `shieldDown` | FO3, FO4, Roots | not read; every craft draws the default shields-down model | a craft's own model, the default without the key | every Fleet Operations hook picks the craft's model by this key |
| `shieldScale` | Roots | not read | a non-zero value scales the craft's shield hit and shields-down drawing | the Roots engine multiplies the shield drawing by it |
