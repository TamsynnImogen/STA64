# PR #2743: Granted cannons search for their targets, granted area launchers go off

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `extraWeapon` naming a `cannonimp` with target keys of its own (`usePrimaryTarget = 0`, `baseTargets`, ...) | FO3, FO4, Roots | fired at the ship's target alone | looks for its targets as a built-in one does | read from the hooks, static: a granted weapon is built like any other |
| `extraWeapon` naming a cannon with numbered `shotDelay#` | FO4, Roots | always the same delay | runs through its delays; a longer gift goes on with the cycle, a new one starts it over | same; FO3 follows in #2892 |
| reload of every granted weapon that fires by itself | FO3, FO4, Roots | not changed by crew, upgrades or a death chant | changed by them as a built-in weapon's | same |
| `extraWeapon` naming an `areacannon` or `areamissile` without `special` | FO3, FO4, Roots | took the ship's target like a gun | goes off around the ship by its `hitCondition` and `maxTargets` whenever reload and energy allow, while the ship's weapons are on, also one that only gains energy; a weapon enhancer changes its damage and reach | the trigger inferred: measured in Roots with a granted regeneration; the enhancer's reach read from the executable, static |
