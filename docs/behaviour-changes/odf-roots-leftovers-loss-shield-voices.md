# PR #0000: Roots leftovers for loss costs, shields and combat voices

Evidence grade for every row: read from the executables and the Fleet Operations hooks, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `shieldGeometryName` letter case | A1, A2, FO 3.x, FO 4, Roots | a name in another letter case than the engine's list drew the plain hit | it picks its type | the engine compares the names without regard to letter case |
| `shieldGeometryName` in Armada I | A1 | two types known | every Armada II family type but the last | Armada I's type table |
| `shieldGeometryName` under the Fleet Operations hooks | FO 3.x, FO 4, Roots | the stock names picked the first four types | the hooks' renamed names pick them and load their models; the stock names of those four are unknown | the hooks rename the first four entries of the engine's table |
| Plain shield-hit cap | FO 3.x | the stock cap model | the hooks' renamed first type, as in FO 4 and Roots | the hook renames it |
| Shields-down model | FO 3.x, FO 4, Roots | the stock model when a craft names none | the hooks' renamed model | the hooks rename it |
| `shieldGeometryName` not in the list | Roots | the plain hit | the target craft's `ShieldDown` model when it has one, else the plain hit | Roots' hook takes that key for an unknown type |
| `shieldScale` cap and shields-down drawing | Roots | scaled by the key | the craft's own size | the shield draw scales only an object drawn at a scale of its own |
| `shieldScale` beam end | Roots | on the craft's own shield ellipsoid | on the ellipsoid with its radii times the key | the ordnance collision tests and places the hit there |
| Combat situation of the Fleet Operations combat voice lines | FO 3.x, FO 4, Roots | counted a fully phase-cloaked unit | skips it, friend or enemy | the assessment skips units its phase-cloak flag marks |
