# PR #2742: A replacement weapon admits a class the tech tree does not name (FO4, Roots)

Evidence grade: read from the hooks, static (the 4.0 and Roots routines are byte-identical).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| replacement weapon with `replacementMode` 0 whose class the tech tree names nowhere | FO4, Roots | refused (since #2035, which took the "not listed is allowed" fallback out for build lists and, with it, for replacements) | admitted, without a fleet-cap test | the hooks' test for this mode answers yes when the tree has no item for the class |
