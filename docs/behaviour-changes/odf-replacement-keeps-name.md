# PR #2620: A ship that is replaced or upgraded keeps its name

Evidence grade: read from the executables (Armada I, stock Armada II) and the Fleet Operations hooks (3.x, 4.0, Roots), static, with synthetic regression tests. Nothing was measured in a running game. Derived, not read separately: the stock evolving, separating and copying routines and the name setter as they run under Fleet Operations and Roots (unchanged there). Roots' evolver was read: it leaves the name out.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `replacementKeepName = 1` | FO3, FO4, Roots, Native | only a name a script had set went to the new craft; a drawn name was lost | the name the old craft shows, its letter included, goes to every result, stations too | the hooks hand the shown name to each new object |
| `replacementKeepName` | A1, A2 | a script-set name was handed on | ignored | neither engine reads the key |
| rank promotion | FO3, FO4, Roots | the promoted ship drew a new name unless a script had named it | it always keeps the old name | the hooks' promotion hands the name over without a key |
| change of class on capture (owner variants) | all with such a mod | as above | the captured ship keeps its name | the extension this follows uses the evolver's hand-over |
| evolving | A2, FO3, FO4, Native | the product drew a new name | it takes the evolver's name | the engine's evolver sets it. Roots is unchanged: its engine drops that step, so the product draws its own |
| separating and rejoining | A2, FO3, FO4, Roots, Native | the halves and the rejoined ship drew new names | both halves take the ship's name, the rejoined ship the saucer half's | the engine's routines set them |
| combat copy | all | the copy drew its own name | it carries the original's; Armada I adds no letter | the engines' copy routines set it |
| a name handed on, or set by a script | A2, FO3, FO4, Roots, Native | a script's name lay over the drawn one, whose entry stayed counted | a name the class lists (any case) takes that entry, with a letter by its count; other text is shown as written and the drawn entry is free | the engine's name setter |
| a script sets an empty name | A2, FO3, FO4, Roots, Native | the drawn name came back | the craft has no name; its type caption shows | the engine's name setter |
| a script names a station | A2, FO3, FO4, Roots | refused | the station takes the name | stations are craft in the engine |
| letter after a repeated name | A1 | any repeated name got one | only a craft that is not a hero and found every name of its class taken; a hero's repeated name stays plain | Armada I's naming routine |

A craft that is handed a name still draws one first, so the random sequence has as many draws as before; that draw now happens at the hand-over instead of at the end of the tick.
