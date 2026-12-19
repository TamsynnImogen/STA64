# PR #NUMBER: ODF: move goal, depth and collision radius per game

Evidence grade for every row: read from the executable, static. Armada I and Native are
unchanged.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| formation follower slot point inside a stopped outsider, leader on its way | A2, FO3, FO4, Roots | the follower flew into the object and separation pushed both apart | the slot point is turned toward the object's edge at the same travel distance, afresh each tick | the original's follow routine runs the move-goal test on the slot point |
| formation follower slot point inside a stopped outsider, leader idle | A2, FO3, FO4, Roots | the follower steered at the slot point | the follower is held: it keeps the point it had and gets no new steering while the slot point stays inside | the original skips the follower's steering when the followed craft is on its stop command |
| `collisionRadius` on a warship, skirmish AI | A2, FO3, FO4 | one exact value kept the warship out of the AI's fleets and goals | ignored: the warship plays its normal role | these engines read no rule from the key |
| `collisionRadius` on a warship, skirmish AI | Roots | only one exact value kept the warship out | any positive value whose single-precision float has a zero low byte keeps it out (whole numbers, halves, quarters and others); other values do not | the Roots engine's AI agent gate tests that byte |
