# Pathfinding: anticipate moving asteroid fields (PR #2381)

## Needs your check

- [?] Moving asteroid fields: on an Armada I map with a moving belt, order ships across in front of a belt's head, across a belt that will have moved on, and alongside a belt: they cross ahead of the head, go straight on, and keep their speed; ships that would meet the belt still pass behind it.

## Follow-ups

- [ ] Moving asteroid fields: the way ahead of a field is judged at the craft's present speed and a ring a body wider, not at its acceleration; a craft speeding up may still be refused a way ahead that would have cleared.
- [ ] Moving asteroid fields: a way round is checked only to its tangent point and a ring's width past it; the flight on from there to the point is estimated straight, so a second belt beyond is found only on a later tick.
