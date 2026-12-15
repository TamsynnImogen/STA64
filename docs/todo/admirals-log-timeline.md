# Admiral's Log timeline graph (LOG-C, #1749)

## Needs your check

- [?] Admiral's Log, classic looks: compare the Timeline screen with the original in stock Armada II, Fleet Operations 3.x and 4.0 and Roots (column spread, icon height and spacing, legend); bench checklist #1772.

## Follow-ups

- [ ] Admiral's Log: the legend text colour is the general text colour and has no per-seat colour key (not traced); data the sim does not record (#1750) is still missing: trade, spending, nebula and crew events.
- [ ] Admiral's Log: count a station under construction (any craft object that exists) toward its seat's strength at its full build cost. (fix: A seat's strength sums the full build cost of every craft object of that seat that exists, ships and stations alike, including a station still under construction; read from the executable, static)
- [ ] Admiral's Log Timeline: let a column with no strength consume each seat's next event (its icon is dropped) instead of skipping it. (fix: Colonisation points are a colony ship's colonisation and a planet taken over by boarding (any change of a planet to a seat). A column whose snapshot has no strength still consumes the next event of each seat, so that event's icon is lost; read from the executable, static)
- [x] Admiral's Log: STA64 keeps the default interval for a `cfgTIMELINE_FREQ` that is not positive; the engine would snapshot every step. (accepted: Non-positive cfgTIMELINE_FREQ edge case; STA64 keeps default)
- [ ] Admiral's Log (verification of #1877): a unit with no fleet bucket is skipped before its cost is summed, so a craft the Ships tally does not bucket is not in the strength; the engine sums every craft in its list.
