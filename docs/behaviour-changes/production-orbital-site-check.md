# PR #2734: Orbital stations ask for a free planet only

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Building site of an orbital station (`classLabel = "p_mining"`, `orbitTime`) | all | Besides a planet with a free slot, its place on the orbit had to be clear of nebulae, asteroid fields, stations and ships. Else the site was shown as blocked and the order refused; a computer player sent it again and again | A planet in reach with a free slot is enough | The original's test for this class asks nothing else (executable, static; Fleet Operations 3, 4 and Roots run the same code and their hooks leave it alone). Armada I and Native: STA64's own rule, the same |
| A computer player's choice of the planet | all | Did not count the planets its construction ships were already on their way to; a second one could ask for the same planet and be refused | Counts them | STA64's own: a planet is taken from the order on. The original tests on arrival only |
