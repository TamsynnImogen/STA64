# Pathfinding: a group move files past solids on the leader's track

## Follow-ups

- [ ] A group ordered to move while it already stands close before a gap has no room to drop back into a file, so some members may still go round. Give the file its order while the craft wait beside the gap, if a playtest shows this.
- [ ] The file is laid out when the order is given: a station built beside the track later is planned round by each member on its own, and moving asteroid fields are not solids to the rule (see the moving-field item of [fix-path-followers-solids.md](fix-path-followers-solids.md)).
- [ ] A move queued behind another has no shared route: each craft plans its own legs to its slot, so a group can split at a solid on a queued leg, as before. Give a queued group move the leader's route and file when the craft start it (a queued group record; the route must be taken where the previous leg ends).
- [ ] A craft that has left the file and whose own place at the destination lies on the leader's track still counts as in the file until the stuck-order watch replans it, at most 10 s (`Sim::file_pace` goes by the target's position). Go by the craft's points in the file (`Groups::filed`) instead.
- [ ] Groups of twelve at a crowd parked in a gap: the file brings one ship after another to the parked ship, so more of them replan than without it, and in one run a wide ship stays there and its order ends (the jam of [movement-waypoint-radius.md](movement-waypoint-radius.md)). Wait for the bench answer noted there before changing the rule.
