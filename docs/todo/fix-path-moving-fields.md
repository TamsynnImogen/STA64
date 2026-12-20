# Pathfinding: pass behind moving asteroid fields (PR #NNNN)

## Needs your check

- [?] Moving asteroid fields: play an Armada I map with a moving belt and check that ships ordered across it pass behind the fields, a group on one side, and wait only when a field is about to clear their way.

## Follow-ups

- [ ] Moving asteroid fields: the original's look-ahead with `OBSTACLE_AVOIDANCE = 1` (the craft stops and holds while a belt is about to hit it) is not ported; a mod setting the key gets STA64's pass-behind rule.
- [ ] Moving asteroid fields: the route planner still sees only the belt's authored track; a field whose sweep covers the leader's next path segment could make the planner consider crossing the track elsewhere.
- [ ] Moving asteroid fields: fields gone round as one are taken at the velocity of the first field met; fields of different belts moving different ways are not combined.
- [ ] Moving asteroid fields: a field coming head-on along the craft's course leaves the side to the tie rule (anticlockwise), so craft either side of its line may split.
- [ ] Moving asteroid fields: the wait-or-pass estimate counts turns at the cruise turn rate and flight at cruise speed, not acceleration; a craft at rest may wait where a moving one would pass.
