# Pathfinding: judge moving fields at the speed actually flown (PR #2390)

## Needs your check

- [?] Moving asteroid fields: on an Armada I map where ships fly at warp across moving belts, order long moves across and along the belts: ships fly on past fields coming up behind them, never turn back toward where they came from, and get there in about the time of an open course.

## Follow-ups

- [ ] Moving asteroid fields: an Armada I craft is judged at warp whenever its order allows warp and its course is long enough, though the flight model warps only on legs aligned within `headingCloseForWarp`; a craft turning hard is judged faster than it flies for a moment.
- [ ] Moving asteroid fields: a field behind the craft and slower along its course is never counted, even where it drifts across fast enough to clip the craft's margin from the side; judge such a field by its closest approach at the speed flown instead.
- [ ] Moving asteroid fields: the test that a way round wraps only the fields it crosses passes on the code before its fix too; build a belt that code wraps.
- [ ] Moving asteroid fields: no committed test replays a recorded game; add an invented fixture of a warp craft crossing two belt trains with several orders, checked for arrival time and no turning back.
