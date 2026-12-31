# Nebulae and ion storms

## Needs your check

- [?] Bench, stock Armada II: a craft of known shields and hull in a nebula with `damageValue`, once with shields up and once with shields down, read once a second. STA64's damage may be twice too high; it stays as it is until this is measured.
- [?] Bench, stock Armada II: how soon after leaving a weapons-off nebula a craft fires again, once whole and once with a damaged weapons system. STA64: a second, and when the system is whole.

## Follow-ups

- [ ] The disable timer runs on while a craft is derelict; the original's stands still (read from the executable, static).
- [ ] Armada I: whether weapons and life support stay off for a moment after a nebula, whether its repair reaches destroyed systems, whether a new ion storm closes others, and whether an ion storm the map placed grows are not read. STA64 keeps them off, or as they were.
- [ ] An ion storm no weapon made takes no crew (INTERIM, `Sim::step_placed_storms`): which casualty law the original uses for a storm is not read.
- [ ] What the Armada I minimap draws for a nebula a mission moved or removed (#1485); a bench look. What such a nebula hides follows its effect already.
