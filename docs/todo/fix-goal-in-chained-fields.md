# Destinations inside touching asteroid fields (fix/goal-in-chained-fields, PR #2850)

## Follow-ups

- [ ] Some groups ordered into touching asteroid fields arrive later than before (19 of 120 invented scenes with nine ships, by more than five seconds; 62 arrived sooner). In the scene looked at, the nearest reachable place is a notch between two fields, and the ships enter it one after another.
- [ ] Planning a group's way into touching asteroid fields can make a single tick slow: at worst about 12 ms for nine ships in the invented scenes, against 8 ms before (release build). It is rare; where the time goes was not looked at.
- [ ] A ship can stay stuck in a gap between stations, or between a station and an asteroid field, until the stuck-order watch ends its order. With planned ways into fields this is met slightly more often in group moves (one more ship each in the Armada II and the Roots group runs). In both runs the ship stops beside a station; in the one traced step by step, the planner finds no way out of the place it stands in.
