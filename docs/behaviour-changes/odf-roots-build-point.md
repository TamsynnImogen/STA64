# PR #2172: Roots keys: yards place new units ahead of them when the build point is missing, as in the original

Evidence grade: read from the executable, static (stock Armada II; the Fleet
Operations builds and Roots run the same routine unchanged). Armada I and Native
are not changed.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `buildHardpoint` absent | A2, FO | the unit appeared at the yard's centre | the engine's default node is tried first; the unit appears there when the model has it | the producer's geometry setup falls back to a fixed default node name |
| `buildHardpoint` names a node the model lacks, or is empty | A2, FO | the unit appeared at the yard's centre | the unit appears ahead of the yard, facing ahead, at a distance proportional to the yard's bounding radius | the producer creates a node there when the lookup fails |
