# PR #1952: Effect keys from sweep slice R5 follow each game

Evidence grade for every row: read from the executables and the Fleet Operations hooks, static (not measured).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| beam impact particle with `explosionHit` | Fo3, FleetOps4, Fo4 | the fixed impact sprite on a hull hit, besides the `explosionHit` explosion | only the `explosionHit` explosion | the hooks build that explosion in place of the particle |
| beam impact particle without `explosionHit` | Fo3, FleetOps4, Fo4 | the fixed sprite, size and life | `explosionSprite` (else the fixed sprite), `explosionSizeFactor` times the size, `explosionDuration` as the life | the hooks' detour of the particle |
| ion storm size (`scalingCount`, `scalingStepSize`) | all | drawn at the model's own size for its whole life | grows by one count per simulation step to `scalingCount`, drawn at the count times `scalingStepSize`, holds, shrinks the same way | the storm's own animation step |
| ion storm life and damage | all | lived `lifeTimer`, harming all along | lives its growth, `lifeTimer` and its shrink; harms until the shrink begins | the storm holds for `lifeTimer` after growing and shrinks after it; that the shrink does no harm is inferred |
