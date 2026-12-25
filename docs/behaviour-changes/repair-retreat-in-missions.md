# PR #2753: a mission's computer sides retreat to repair

Evidence grade: read from the executables and the Fleet Operations and Roots hooks, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| retreat of attacking craft (`retreatStrength`, `crewRetreatRatio`) of a mission's own computer sides | Sta1Classic, Sta2Classic, FO3, FO4, Roots | they fought on, unless a script had switched the side's AI-team flag on | they leave for repair like a computer player's craft in other games | the Armada II family tests the AI-team flag, which every computer start location sets; Armada I tests nothing |

| ships the computer player's plan leaves alone because they fly to their base (`is_retreating` in the view) | Sta2Classic, FO3, FO4, Roots | every ship of a computer player on a warp move | only damaged ships on their way to a spot at the base; stock Armada II has none | STA64's own bookkeeping: the plan stopped ordering ships it had itself sent at warp |

Unchanged: idle craft do not retreat in missions, special-forces craft and the human's craft fight on. In Armada I the last is STA64's interim choice, not measured: its code tests nothing, so by it the human's craft would retreat as well.
