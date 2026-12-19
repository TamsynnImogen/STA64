# PR #2205: ODF: loss costs, invincibility and shield draw per game

Evidence grade for every row: read from the executable or the Fleet Operations hooks, static, except Sta1Classic in the first row: inferred (the same timed invincibility effect is present in its executable; not traced).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| shield remodulation and the invincible flag | Sta2Classic, Fo3, FleetOps4, Fo4, Native, Sta1Classic (inferred) | a remodulated unit took no hits, but script hull decreases, script damage calls and nebula damage still landed; its end left a class or mission invincibility in place | while remodulated the unit counts as invincible on every path (script hull writes and damage, nebula damage, the script's `invincible` read); its end clears the per-object invincible flag | the timed remodulation effect sets the engine's per-object invincible flag every update and clears it when it ends |
| `shieldsReturned` above one | Sta2Classic, Fo3, FleetOps4, Fo4, Native | shields raised to at most their maximum | shields raised to the factor times their maximum, also above it | the engineering team's routine does not cap the factor |
| `reflectionRatio` zero on a missile reflector: repeat build | FleetOps4 | a deferred-payment yard repeated completed products | no repeat | the repeat is a patch of the Roots executable; FleetOps4 runs the stock executable, whose production finish the hooks only wrap |
| `reflectionRatio` zero: no reflect effect | Sta2Classic, Fo3, FleetOps4, Native | a zero-ratio reflector drew no effect | it draws its effect like any reflector | only the Roots executable skips the effect and sound at zero |
| `missileDetonator` and the planet push | Sta2Classic, Fo3, FleetOps4, Fo4, Native | a detonator craft overlapping the planet it attacks was pushed out | it is not pushed out of that planet (other solids and craft still push it) | the push routine skips the planet the detonator weapon targets |
