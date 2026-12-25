# PR #2734: Orbital stations ask for a free planet only

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Building site of an orbital station (`classLabel = "p_mining"`, `orbitTime`) | all | Besides a planet with a free slot, its place on the orbit had to be clear of nebulae, asteroid fields, stations and ships. Else the site was shown as blocked and the order refused; a computer player sent it again and again | A planet in reach with a free slot is enough | The original's test for this class asks nothing else (Armada II executable, static) |
