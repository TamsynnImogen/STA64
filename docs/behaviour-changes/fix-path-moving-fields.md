# PR #NNNN: Pathfinding: pass behind moving asteroid fields

Evidence grade: measured (the original's behaviour: Armada I keeps moving fields out of its planner and has a look-ahead only with `OBSTACLE_AVOIDANCE` on, which the stock configuration turns off and the bench read off at run time; a parked craft is shoved along). STA64's new rule: not measured (its own improvement, Cedric's decision 2026-12-20).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Craft meeting a moving asteroid field | All (in practice Armada I: only its maps move fields; Native wherever a map has a moving belt; the Armada II family never moves a field) | Steering left moving fields out; the craft flew into the field, was pushed out every tick and carried along the belt, as in stock Armada I | The craft passes behind the field (its trailing side, chosen from the field's velocity, so a group goes round one side); fields close together are gone round as one; it waits and brakes only when passing would arrive no sooner than waiting for the field to clear its line, or when it cannot outrun the field | Ships got stuck on moving belts in play; the rule is how a player orders them by hand |
