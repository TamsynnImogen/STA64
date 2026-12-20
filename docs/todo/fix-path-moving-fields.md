# Pathfinding: pass behind moving asteroid fields (PR #2370)

## Needs your check

- [?] Moving asteroid fields: play an Armada I map with a moving belt and check that ships ordered across it pass behind the fields, a group on one side, and wait only when a field is about to clear their way.

## Follow-ups

- [ ] Moving asteroid fields: the original's look-ahead with `OBSTACLE_AVOIDANCE = 1` (the craft stops and holds while a belt is about to hit it) is not ported; a mod setting the key gets STA64's pass-behind rule.
- [ ] Moving asteroid fields: the route planner still sees only the belt's authored track; a field whose sweep covers the leader's next path segment could make the planner consider crossing the track elsewhere.
- [ ] Moving asteroid fields: fields gone round as one are taken at the velocity of the first field met; a field of another belt met on the way behind is gone round where it will be, or the craft waits, which is an estimate.
- [ ] Moving asteroid fields: the wait-or-pass estimate counts turns at the cruise turn rate and flight at cruise speed, not acceleration; a craft at rest may wait where a moving one would pass.
- [ ] Moving asteroid fields: a craft that can neither pass behind a field nor wait safely flies on and is pushed out; it could instead step aside along the field's motion when that is cheap.
- [ ] Moving asteroid fields: no bias toward the craft's present heading between ticks, so a craft near the wait-or-pass boundary may switch between them.
- [ ] Moving asteroid fields: when a formation leader's way is clear, a follower judges for itself, so the outer craft of a wide formation may wait alone while the leader carries on and the group splits for a moment; a follower could wait in that case only when it cannot pass.
- [ ] Moving asteroid fields: a formation leader is judged on its order's own target, while steering uses the target after the push out of a static solid and the map-volume contact; the two differ only for a destination inside a static solid or outside the volume. Judge the leader on the same pushed target.
