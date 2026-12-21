# Pathfinding: routes are costed by time, nebula danger by lasting damage (PR #2418)

## Needs your check

- [?] Routes by time: on an Armada I map with harmless nebulae between a ship and its goal (the ones that turn shields or weapons off and do not slow), order the ship across: it flies nearly straight through them, with no zigzag.
- [?] Routes by time: order a ship past a damaging nebula: it goes round without touching it; ordered to a point inside, it flies in.
- [?] Routes by time: a group crossing a field of harmless nebulae stays together behind its leader (ADR 0011 G5).

## Follow-ups

- [ ] Routes by time: a bend's lost time takes the Armada II and native models to lose half their speed in a turn (STA64's estimate); derive it from each flight model's own speed while turning.
- [ ] Routes by time: the time cost ignores acceleration and the Armada I speed lag after a turn; a craft at rest is costed at cruise speed.
- [ ] Routes by time: whether a craft needs a route at all (`NebulaPlan::blocks`) reads each nebula's cost by its speed fractions alone; a nebula slowing only by an absolute `craft_speed_limit` above the fraction is planned for every craft or none.
- [ ] Routes by time: a nebula that regenerates shields or repairs systems costs open space; a damaged craft gains nothing from a route through it.
- [ ] Routes by time: the danger cost is a fixed multiple of open space; a mod nebula with a mild `damageValue` is avoided as strongly as one that kills.
- [ ] Routes by time: a group's route is costed with the leader's speeds and turn rate, while ADR 0011 G7 holds the group to its slowest member's pace; a slower follower may lose more in a harmless nebula or a bend than the route allowed for.
- [ ] Routes by time: an Armada I craft at warp whose `headingCloseEnoughForWarp` lies between 45 and 90 degrees drops to impulse in a right-angle turn, yet a bend is charged nothing for it (the cost counts only the band below 45 degrees).
- [ ] Routes by time: the craft's own initial heading is not charged; a route that starts with a turn away from where the craft faces costs the same as one straight ahead.
- [ ] Routes by time: a craft that cannot move inside a harmless nebula (speed capped to zero) costs `MAX_COST` per cell, which is more than a dangerous nebula's cost, so it prefers a damaging nebula to one that only holds it.
