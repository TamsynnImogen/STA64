# PR #2746: A granted replaceweapon starts by itself and answers its button

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `extraWeapon` naming a `replaceweapon` with `replacementInstantPlayer`, `replacementInstantAI` or `replacementInstantDerelict` | FO3, FO4, Roots | did nothing | starts as a built-in one does: `replacementInstantDelay` and `replacementInstantCycle` count from the hit, `concurrentChilds` holds for the time of the gift | read from the hooks, static: a granted weapon is built like any other |
| `extraWeapon` naming a `replaceweapon` with a button | FO3, FO4, Roots | no button, and an order for it was dropped | has its button, which works while the gift lasts under the conditions of a built-in one (first wait, `concurrentChilds` shared with its timers) | read from the executable, static: a gained weapon joins the list that buttons and special orders read |
| `overrideCeaseFire` on a gained special weapon | FO3, FO4, Roots | not read: its order was refused under a cease-fire | the order is taken | as above |
