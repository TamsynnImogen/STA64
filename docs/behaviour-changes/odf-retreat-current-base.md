# PR #2632: a damaged computer craft retreats to its side's current base

Evidence grade: read from the executables and the Fleet Operations and Roots hooks, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| where a damaged computer craft goes without a usable yard (`retreatStrength`, `crewRetreatRatio`) | FO3, FO4, Roots | its side's newest finished starbase, else its start position | an open spot at the base its computer player is building at; without a founded base it fights on | the hooks read the current site of the side's base-building record |
| retreat test with the shield generator destroyed | Sta2Classic, FO3, FO4, Roots | the live shield or hull share | always too low | the recorded shields are compared, and a generator lost to damage records none |
| retreat test with the shield generator switched off by an effect or a script | Sta2Classic, FO3, FO4, Roots | the live shield or hull share | the shield points recorded at that moment, compared with the share as they are: too low only when practically none were left | as above |
| retreat of an idle craft in a mission | Sta2Classic, FO3, FO4, Roots | as in other games | none | the idle test asks the game type first |
| retreat of an idle craft with a target | Sta2Classic, FO3, FO4, Roots | left for the yard | stays while it has a target, except at green alert | the idle routine fires at its target instead of testing |
| retreat of a seat whose AI-team flag a mission script wrote (`SetIsAITeam`, `Player.isAI`) | Sta2Classic, FO3, FO4, Roots | by the seat's kind at the start | by the flag | the original tests the flag |
