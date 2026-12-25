# PR #0: Effect objects fire the cannons that find their own targets

| Game | Before | After | Evidence |
|---|---|---|---|
| Fleet Operations 3.x, 4, Roots | A `cannonimp` with `usePrimaryTarget = 0` on an effect object (`u_ball_obj`) never fired | It finds its targets by its own keys on every update its `shotDelay` and energy allow, and pays and reloads only for a volley, or with `alwaysDeductValues` | read from the hooks, static |
| Roots | A `special` weapon of an effect object never fired | Its `special` area launchers and searching cannons with plain damage or `uni` ordnance fire like the others; a `replaceweapon` does not | read from the executable, static |
| Roots | A `cannonimp` whose ordnance has a negative `specialEnergyCost` found only craft and stations | It finds every object; one that is no craft or station takes no damage | read from the hook, static |
