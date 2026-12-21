# Pathfinding: anticipate moving asteroid fields (PR #2381)

## Needs your check

- [?] Moving asteroid fields: on an Armada I map with a moving belt, order ships across in front of a belt's head, across a belt that will have moved on, and alongside a belt: they cross ahead of the head, go straight on, and keep their speed; ships that would meet the belt still pass behind it.

## Follow-ups

- [ ] Moving asteroid fields: the way ahead of a field is judged at the craft's present speed and a ring a body wider, not at its acceleration; a craft speeding up may still be refused a way ahead that would have cleared.
- [ ] Moving asteroid fields: a way round is checked only to its tangent point and a ring's width past it; the flight on from there to the point is estimated straight, so a second belt beyond is found only on a later tick.
- [ ] Route planner: the string pulling in the waypoint list a formation leader's route is captured as (`plan_points`) still allows only an open-space cell of extra cost on its first segment; give it the own-cell allowance too.
- [ ] Moving asteroid fields: each judged craft checks every way round every field in range against every field, about four times the square of the fields near it per tick; a big belt could cache the fields in range per craft.
- [ ] Moving asteroid fields: steering pushes the aim point on along the course (a second's flight, the path lead, the warp distance), which can lie beyond the span the way was checked for; the next tick judges afresh from where the craft is.
- [ ] Route planner: add a unit test for the own-cell allowance in string pulling (an aim beyond a costly band from inside it), and one that a path round a nebula still never cuts through it.
- [ ] Moving asteroid fields: the tests for a craft with no way past and no safe wait, for a follower whose leader's side is ahead of its own field, and for a craft at rest pointed along a way ahead pass on the code before their fixes too; build cases that code fails.
- [ ] Moving asteroid fields: add a sim test that an Armada I craft passing a field on an order shorter than its warp distance does not go to warp because of the pushed aim point.
- [ ] The way ahead from rest assumes 0 to cruise in 2 s for every craft (`SPEED_UP`); a craft that speeds up slower (slow capital ships in Armada I flight) can be sent ahead with too little room, and only the start point is checked during the speed-up (by `fix/path-moving-fields-3`), not the slow first stretch. Derive the loss from the craft's acceleration (`(s - now)² / (2·accel·s)`, capped at the horizon); test the at-rest scan with 0 to cruise in 4 s.
