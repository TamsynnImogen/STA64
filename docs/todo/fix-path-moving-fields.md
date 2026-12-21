# Pathfinding: pass behind moving asteroid fields (PR #2370)

## Needs your check

- [?] Moving asteroid fields: play an Armada I map with a moving belt and check that ships ordered across it pass behind the fields, a group on one side, and wait only when a field is about to clear their way.

## Follow-ups

- [ ] Moving asteroid fields: the original's look-ahead with `OBSTACLE_AVOIDANCE = 1` (the craft stops and holds while a belt is about to hit it) is not ported; a mod setting the key gets STA64's pass-behind rule.
- [ ] Moving asteroid fields: the route planner still sees only the belt's authored track; a field whose sweep covers the leader's next path segment could make the planner consider crossing the track elsewhere.
- [ ] Moving asteroid fields: every field is taken as moving on in a straight line at its present velocity for the whole look-ahead; a field on a curving stretch of its belt is predicted off its track.
- [ ] Moving asteroid fields: the wait-or-pass estimate counts turns at the cruise turn rate and flight at cruise speed, not acceleration; a craft at rest may wait where a moving one would pass.
- [ ] Moving asteroid fields: a craft that has no checked way past and cannot wait safely takes the way ahead that failed only for its speed, or else heads for the unchecked tangent behind the field met first; it could instead step aside along the field's motion when that is cheap.
- [ ] Moving asteroid fields: a way ahead the craft is already heading along keeps to that side, but there is no other bias toward the present heading between ticks: a craft near the wait-or-pass boundary, or between two ways behind, may switch between them.
- [ ] Moving asteroid fields: a formation leader is judged on its order's own target, while steering uses the target after the push out of a static solid and the map-volume contact; the two differ only for a destination inside a static solid or outside the volume. Judge the leader on the same pushed target.
