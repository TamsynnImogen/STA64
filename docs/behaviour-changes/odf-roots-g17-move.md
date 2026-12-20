# PR #2234: ODF: move goal, depth and collision radius per game

Evidence grade for every row: read from the executable, static. The `avoidanceClass` rows
leave Armada I and Native unchanged.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| formation follower slot point inside a stopped outsider, leader on its way | A2, FO3, FO4, Roots | the follower flew into the object and separation pushed both apart | the slot point is turned toward the object's edge at the same travel distance, afresh each tick | the original's follow routine runs the move-goal test on the slot point |
| formation follower slot point inside a stopped outsider, leader idle (no target, no job) | A2, FO3, FO4, Roots | the follower steered at the slot point | the follower is held: it keeps the point it had and gets no new steering while the slot point stays inside | the original skips the follower's steering when the followed craft is on its stop command |
| `collisionRadius` on a warship, skirmish AI | A1, A2, FO3, FO4, Native | one exact value kept the warship out of the AI's fleets and goals | ignored: the warship plays its normal role | these engines read no AI rule from the key (Native: no original) |
| `collisionRadius` on a warship, skirmish AI | Roots | only one exact value kept the warship out of fleets and goals | any positive value whose single-precision float has a zero low byte (small whole numbers, halves, quarters and others) keeps it out; other values do not (other kinds keep their jobs: the original withholds only squad membership) | the Roots engine's AI agent gate tests that byte |
| formation follower flying its own solo point (G6) inside a stopped outsider | A2, FO3, FO4, Roots | the follower flew into the object | the solo point takes the move-goal rule and keeps the result | STA64's solo point stands for the follower's own move; the original displaces a move's last waypoint |
