# Admiral's Log timeline graph (LOG-C, #1749)

## Needs your check

- [?] Admiral's Log, classic looks: compare the Timeline screen with the original in stock Armada II, Fleet Operations 3.x and 4.0 and Roots (column spread, icon height and spacing, legend); bench checklist #1772.

## Follow-ups

- [ ] Admiral's Log: what "strength" is per snapshot is not established (STA64 counts live ships and stations of each seat).
- [ ] Admiral's Log: the unit of `cfgTIMELINE_FREQ` is read as snapshots per game minute; not measured.
- [ ] Admiral's Log: which snapshot a column shows (nearest), the stacking order (first seat on top), the vertical place of the icons (battles along the bottom, planets along the top), the right-edge limit of icons and whether the ten-pixel gap is between centres are not established.
- [ ] Admiral's Log: which events the engine counts as colonisation points is inferred (a planet changing to a seat that did not own it); a column whose snapshot has no strength at all draws nothing.
- [ ] Admiral's Log: the legend text colour is the general text colour and has no per-seat colour key (not traced); data the sim does not record (#1750) is still missing: trade, spending, nebula and crew events.
- [ ] Admiral's Log: snapshots are kept up to 1024 per seat; a longer match drops its oldest.
- [ ] Admiral's Log (review of #1877): the planet legend label is hidden when `timelinePlanetIcon` is absent; the engine draws the label in `timeLinePlanetArea` whatever the icon key says (invisible only when the rectangle is null), so a layout with the area but no icon loses its label in STA64.
- [ ] Admiral's Log (review of #1877): `Report::timeline` looks every seat's sample up by tick with a linear search per snapshot (snapshots x seats x samples per dialog rebuild); the seats are sampled on the same ticks, so a zip over the sample queues would do.
