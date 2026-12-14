# PR #2010: Black-hole and flux-wave effect keys follow each game (sweep M2 leftovers)

Evidence grade for every row: read from the executable, static (Armada I and stock Armada II;
the Fleet Operations builds run the same routines unchanged).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `initialScale` (black hole creator, flux wave) | all with the class | the reach grew from nothing to `Radius` x `maxScale` | the reach grows from `Radius` x `initialScale` (default 0.1) to `Radius` x `maxScale` | the classes' scale starts at `initialScale` and the reach is `Radius` times the scale |
| `maxScale` default (flux wave) | Armada II family | a flux wave without `maxScale` reached nothing | it grows to `Radius` x 10.1, the class default, as the black hole creator already did | the flux wave class reads `maxScale` with the same default as the black hole creator |
| black hole and flux wave model | all with the class | not drawn | the `shotGeometry` model at `visualFactor` x the scale, from a scale of 0.01 on | the classes draw their model at that scale |
| `centerEffectOnTarget` (black hole creator) | Armada II family | a targeted black hole always opened on its target | it opens on its target only with the key set, and never on a planet; else at the shooter | the key gates the move to the target, and a planet target keeps it at the shooter |
| black hole placement | Armada I | a targeted black hole opened on its target | it always opens at the shooter | Armada I's class places it at its owner and reads no such key |
| flux wave placement | Armada II family | a targeted flux wave opened on its target | it opens at the shooter | the class never moves to its target |
