# Admiral's Log timeline graph (LOG-C, #1749)

## Needs your check

- [?] Admiral's Log, classic looks: compare the Timeline screen with the original in stock Armada II, Fleet Operations 3.x and 4.0 and Roots (column spread, icon height and spacing, legend); bench checklist #1772.

## Follow-ups

- [ ] Admiral's Log: the legend text colour is the general text colour and has no per-seat colour key (not traced); data the sim does not record (#1750) is still missing: trade, spending, nebula and crew events.
- [ ] Admiral's Log: whether a craft under construction counts toward a seat's strength is not established (STA64 leaves it out); which craft the engine's list holds, besides ships and stations, is inferred.
- [ ] Admiral's Log: which events the engine counts as colonisation points is inferred (a planet changing to a seat that did not own it); whether a column whose snapshot has no strength consumes events is not established (STA64 skips them).
- [ ] Admiral's Log: STA64 keeps the default interval for a `cfgTIMELINE_FREQ` that is not positive; the engine would snapshot every step.
- [ ] Admiral's Log (verification of #1877): the handbook page `rules/admirals-log.mdx` states the engine's snapshot limit as a number; the handbook's clean-room rule bars stock values, so say "a fixed limit" there (the constant stays in code).
- [ ] Admiral's Log (verification of #1877): a unit with no fleet bucket is skipped before its cost is summed, so a craft the Ships tally does not bucket is not in the strength; the engine sums every craft in its list.
