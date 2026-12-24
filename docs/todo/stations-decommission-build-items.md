# Recycling yards and build-item limits follow each game (#1792)

## Needs your check

- [?] Recycling yards (#1792): in stock Armada II select a ship and order decommission with only a faction shipyard that does not set `decommissionFacility`: STA64 now sends it there (read from the executable, static). Bench (#1772) the original to confirm the order is offered at such a yard and refused at a starbase without the key (a starbase that sets it to 1 takes ships: read from the executable, static, odf-roots-command-buttons).

## Follow-ups

- [ ] Check whether stock Armada II inherits `buildItem#` from a parent ODF (its loader clears the list per class; STA64 takes the inherited keys). (#1787)
