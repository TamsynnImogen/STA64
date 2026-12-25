# PR #2746: A granted replaceweapon starts by itself

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `extraWeapon` naming a `replaceweapon` with `replacementInstantPlayer`, `replacementInstantAI` or `replacementInstantDerelict` | FO3, FO4, Roots | did nothing | starts as a built-in one does: `replacementInstantDelay` and `replacementInstantCycle` count from the hit, `concurrentChilds` holds for the time of the gift | read from the hooks, static: a granted weapon is built like any other |
