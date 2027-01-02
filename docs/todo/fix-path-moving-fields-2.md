# Pathfinding: anticipate moving asteroid fields (PR #2381)

## Follow-ups

- [ ] Route planner: the string pulling in the waypoint list a formation leader's route is captured as (`plan_points`) still allows only an open-space cell of extra cost on its first segment; give it the own-cell allowance too.
- [ ] Route planner: add a unit test for the own-cell allowance in string pulling (an aim beyond a costly band from inside it), and one that a path round a nebula still never cuts through it.
- [ ] Moving asteroid fields: the tests for a craft with no way past and no safe wait, for a follower whose leader's side is ahead of its own field, and for a craft at rest pointed along a way ahead pass on the code before their fixes too; build cases that code fails.
- [ ] Moving asteroid fields: add a sim test that an Armada I craft passing a field on an order shorter than its warp distance does not go to warp because of the pushed aim point.
- [ ] The way ahead from rest assumes 0 to cruise in 2 s for every craft (`SPEED_UP`); a craft that speeds up slower (slow capital ships in Armada I flight) can be sent ahead with too little room, and only the start point is checked during the speed-up (by `fix/path-moving-fields-3`), not the slow first stretch. Derive the loss from the craft's acceleration (`(s - now)² / (2·accel·s)`, capped at the horizon); test the at-rest scan with 0 to cruise in 4 s.
