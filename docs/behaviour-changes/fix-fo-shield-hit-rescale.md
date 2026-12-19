# PR #2203: Fleet Operations shield hits follow SHIELD_EFFECT_RESCALE

Evidence grade: read from the executable, static (the hooks' doubling rule); the switch's value read from data.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| shield-hit cap size | Fo3 | the engine's size | twice the engine's size | the FO 3.x hook always doubles it |
| `SHIELD_EFFECT_RESCALE` = 1 | FleetOps4, Fo4 | ignored: the engine's size | twice the engine's size | the FO 4 hooks double the cap when the switch is 1 |
| `SHIELD_EFFECT_RESCALE` absent | FleetOps4, Fo4 | the engine's size | unchanged (INTERIM) | the hooks' default for an absent key is not read |
