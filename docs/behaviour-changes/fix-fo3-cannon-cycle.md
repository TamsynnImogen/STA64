# PR #NNNN: Fleet Operations 3.x cannons run through their numbered delays

Evidence grade: read from the hook, static (the whole timer, the key loading and its caller; the same routines as in Evolution and Roots, where Roots was also measured).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| numbered `shotDelay#` on a `cannonimp`, also one given by `extraWeapon` or carried by an effect object | Fo3 | the first number as a fixed reload | each volley waits the next number; after the last the cycle goes on at `saveFireCyclePoint`. Many cannons fire more slowly | the cannon class of the 3.x hook has a shot-delay routine of its own, as in the other hooks; that this hook leaves the engine's general routine alone concerns other weapons only |
| `shotCycleResetTime` | Fo3 | no effect on cannons | a cannon that has been ready that long without firing begins again at `shotDelay0` | same |
| first shot of such a cannon | Fo3 | after a random share of `shotDelay0` | after a random share of `shotDelay`, one second when absent | the hook leaves the first wait to the engine |
| reload of any other weapon that has `shotDelay0` but no `shotDelay` | Fo3 | every `shotDelay0` | every second, the default for an absent `shotDelay` | only the cannon class reads the numbers |
| content digest: the numbered delays, `saveFireCyclePoint` and `shotCycleResetTime` of a cannon | Fo3, Fo4, Native | left out: two players whose files differed only there could start a match and ran apart | part of the digest: the join is refused and names the weapon | the simulation reads them |
