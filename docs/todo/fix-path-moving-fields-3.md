# Pathfinding: judge moving fields at the speed actually flown (PR #2390)

## Needs your check

- [?] Moving asteroid fields: on an Armada I map where ships fly at warp across moving belts, order long moves across and along the belts: ships fly on past fields coming up behind them, never turn back toward where they came from, and get there in about the time of an open course.

## Follow-ups

- [ ] Moving asteroid fields: an Armada I craft is judged at warp whenever its order allows warp and its course is long enough, though the flight model warps only on legs aligned within `headingCloseForWarp`; a craft turning hard is judged faster than it flies for a moment.
- [ ] Moving asteroid fields: the test that a way round wraps only the fields it crosses passes on the code before its fix too; build a belt that code wraps.
- [ ] Moving asteroid fields: no committed test replays a recorded game; add an invented fixture of a warp craft crossing two belt trains with several orders, checked for arrival time and no turning back.
- [ ] Moving asteroid fields: the Armada I gravity slow is not applied to the judged warp, so a craft slowed by gravity is judged faster than it flies.
- [ ] Moving asteroid fields: a nebula warp cap below the impulse cap is over-estimated (the judge takes the larger of the two); use the warp cap as it is where it is above zero.
- [ ] Moving asteroid fields: where only ways back exist and waiting is safe but no field ever clears the line, the craft waits indefinitely and the watchdog always excuses it; allow ways back after some seconds, or stop excusing such a wait.
- [ ] Moving asteroid fields: an Armada I craft flying in reverse has a negative present speed, so the judged speed-up delay comes out longer than `SPEED_UP` (stricter, but unclean); clamp the present speed at zero before comparing it with the speed judged.
- [ ] Moving asteroid fields: a craft at rest checks its ways behind a field at the speed judged with no speed-up delay; only ways ahead and the straight course allow for it. Judge ways behind late by the speed-up too, with the `SPEED_UP` acceleration line in `fix-path-moving-fields-2.md`.
