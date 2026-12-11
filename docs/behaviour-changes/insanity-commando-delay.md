# PR #1719: psionic insanity and boarding delay follow each game's rule

Evidence grade for every row: read from the executable, static (the crew
threshold inferred as one or more).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| psionic insanity gate | Sta2Classic, Fo3, FleetOps4, Fo4, Native | gated on the race's `canBeCommandeered`; no crew check | gated on `affectedByPsionicInsanity` (default 1) and a crew of one or more | the engine's insanity routine tests the race flag and the crew |
| commando boarding | all | the team boarded at the hit | it boards `timeDelay` after the hit; lost if its target is gone | the engine creates a timed boarding effect that acts on expiry |
