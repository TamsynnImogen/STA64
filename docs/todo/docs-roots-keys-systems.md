# Roots subsystem, hit-location and repair keys (#2110, part of #883)

## Needs your check

- [?] Roots' engine changes the yard repair routine's early exit when a craft has nothing left to repair (it copies one craft field into another before returning); which fields, and whether players see it, is not established. The hull, system and crew repair rules of `healthRate` and `<system>RepairTime` are unchanged in Roots (executable, static). Read the two fields, or bench a fully repaired craft docked at a Roots yard (#1772).
