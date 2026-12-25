# PR #2733: Computer players plan with their free officers

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `officerCost`, a computer player's choice of what to build | all | The planner looked at resources and crew only. A build with more officers than were free was ordered, refused, and ordered again at the next plan | What needs more officers than are free, less what the same plan already ordered, waits like something too dear; what needs none is never held up. A yard or construction ship with a build list waits at that row, as for missing resources | The original's planner counts officers with the resources and stops its pass at the first row it cannot pay (Armada II executable, static). Armada I and Native: STA64's rule, because the match refuses the order there too |
