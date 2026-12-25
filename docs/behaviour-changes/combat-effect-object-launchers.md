# PR #2735: Effect objects fire the cannons that find their own targets

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `cannonimp` with `usePrimaryTarget = 0` on an effect object (`u_ball_obj`) | FO 3.x, FO 4, Roots | never fired | finds its targets by its own keys on every update its `shotDelay` and energy allow; pays and reloads only for a volley, or with `alwaysDeductValues` | read from the hooks, static |
| `special = 1` on an effect object's weapon | Roots | never fired | its area launchers and searching cannons with plain damage or `uni` ordnance fire like the others; a `replaceweapon` does not | read from the executable, static |
| `cannonimp` whose ordnance has a negative `specialEnergyCost` | Roots | found only craft and stations | finds every object, on a ship as on an effect object; one that is no craft or station takes no damage | the search read from the hook, static; the damage not established |
