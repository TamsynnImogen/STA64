# Recycling yards and build-item limits follow each game (#1792)

## Needs your check

- [?] Recycling yards (#1792): in stock Armada II select a ship and order decommission with only a faction shipyard that does not set `decommissionFacility`: STA64 now sends it there (read from the executable, static). Bench (#1772) the original to confirm the order is offered at such a yard and refused at a starbase without the key (a starbase that sets it to 1 takes ships: read from the executable, static, odf-roots-command-buttons).

## Follow-ups

- [ ] S07 leftovers (#1787): Armada I station placement (listed in `stations-techtree-visible.md`). Done: Fo3 `buildItem#Availability` / `buildItem#AvailabilityParent` (#1820); Fo3 ship-upgrade pod redirect and the FO repair-yard weight (#1817); allied yards for Fo3/Fo4 (#1803). Check whether stock Armada II inherits `buildItem#` from a parent ODF (the loader clears the list per class).
