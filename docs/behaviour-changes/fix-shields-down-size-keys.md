# PR #2773: the shields-down effect of the Fleet Operations family changes its size and flickers

Evidence grade: the two animations per node are read from data. How the original plays them together is not measured: STA64 uses its own rule for every other model (the size multiplies the movement, each on its own period).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| bands of the shields-down model (default or `ShieldDown`) and of the special shield bubbles, where a node has a size animation | FO3, FO4, Roots; other games only with a model that has one | only the first animation of a node was looked at, and a size animation was then ignored: the bands stood still at full size | a node plays its movement and its size: the default model's visible band pulses and flickers | the model's own data |
