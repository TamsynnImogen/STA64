# Roots loader for mods: mining and trading stations, repair queues (#2028 R2, part 2)

## Needs your check

- [?] `miningQueue` / `repairQueue` `direction`, `offset` and `endOffset` come from STA64's dock and repair berth data with the engine's rule (step back 25 units until clear of the station's radius; the end moved back by the diameters in line). The original's vectors are not measured, and whether the craft at the berth still counts in the line's length is not established.
- [ ] `repairTarget = craft` from a mission script repairs for one update but shows no repair shot; the original also fires the repair weapon at the craft.
