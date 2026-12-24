# PR #2634: a new ship's special weapon starts on its first wait

Evidence grade: read from the executables and the hooks, static; the effect of `initialShotDelayModifier` 0, above 0 and absent measured in Roots.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| first use of a new ship's special weapon, or its replacement weapon (Fleet Operations only) | Sta2Classic, FO3 | ready on the first tick | after a random share of `shotDelay` | every weapon is built with its timer running |
| the same, `initialShotDelayModifier` | FO4, Roots | ignored for these weapons | 0: ready at once; above 0: that share of `shotDelay`; below 0: a random time up to that share; absent: as -1 | the hooks scale the first timer with the key |
| first shot of a cannon with numbered delays (`shotDelay0` and on) | FO4, Roots | after `shotDelay0` | after `shotDelay` times `initialShotDelayModifier`, as for every weapon; without `shotDelay` the default of one second counts | measured on effect objects in Roots; Evolution's hook reads the key the same way |
| reload of a weapon other than a `cannonimp` (or a point defence weapon) that has `shotDelay0` but no `shotDelay` | FO4, Roots | every `shotDelay0` | every second, the default for an absent `shotDelay` | only the hooks' cannon class reads the numbered delays (read from the hooks, static) |
| recharge fill of a new ship's special button | FO4, Roots | full | shows the first wait | the fill reads the weapon's timer |
| weapons of a replacement craft without an equivalent on the old one, when another weapon has `preserveStatus = 1` | FO3, FO4, Roots | ready at once | on their own first wait | the new craft's weapons are built before the old state is copied |
| `SetSpecialEnergy`, `Entity.specialEnergy` | Sta2Classic, FO3, FO4, Roots | clamped to 0 up to the maximum | stored as given; the next refill brings it back within them | the original's setter does not clamp |
