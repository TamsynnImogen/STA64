# PR #2008: Shockwave, wave and black-hole effect keys follow each game (sweep M2 leftovers)

Evidence grade for every row: read from the executable, static (Armada I and stock Armada II;
the Fleet Operations builds run the same routines unchanged).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| shockwave of class `omegaexplode` | all | drawn as the plain ring: one band from one to two ring radii and two crossed bands, scaled by `rate` times the age, the plain fade | four concentric rings, each a band up and a band down to `waveHeight` at `topEdgeModifier` of its base radius; scaled by the age; its colour drops to a third when the fade starts | the omega class builds its own mesh and divides its fade by three |
