# Nebulae and ion storms

## Needs your check

- [?] Bench, stock Armada II: a craft of known shields and hull in a nebula with `damageValue`, once with shields up and once with shields down, read once a second. STA64's damage may be twice too high; it stays as it is until this is measured.
- [?] Bench, stock Armada II: how soon after leaving a weapons-off nebula a craft fires again, once whole and once with a damaged weapons system. STA64: a second, and when the system is whole. The same run with damaged life support in a crew-off nebula: whether the crew goes on falling outside until life support is whole (STA64: yes; read from the executable, static, the same routine in the Roots engine).

## Follow-ups

- [ ] The disable timer runs on while a craft is derelict; the original's stands still (read from the executable, static).
- [ ] Armada I: whether weapons and life support stay off for a moment after a nebula, whether its repair reaches destroyed systems, whether a new ion storm closes others, and whether an ion storm the map placed grows are not read. STA64 keeps them off, or as they were.
- [ ] An ion storm no weapon made takes no crew (INTERIM, `Sim::step_placed_storms`): which casualty law the original uses for a storm is not read.
- [ ] What the Armada I minimap draws for a nebula a mission moved or removed (#1485); a bench look. What such a nebula hides follows its effect already.
- [ ] A nebula a script built slows craft but the watch on stuck orders measures their way without it: where such a nebula holds a craft below about a quarter of its speed (no shipped class does), the order can end after the watch's two windows. Goes away once routes reckon with built nebulae (the line in `fix-1156-minimap-footprints.md`).
- [ ] A script cannot hold a placed ion storm open: a write of `IonStorm.timeLeft` on a storm no weapon made is refused, and the storm now goes when its `lifeTimer` is over (before, it stood for ever). The line in `fix-roots-scripts-objects-sim.md` says what the write needs.
- [?] A ship a script has told never to repair keeps a damaged system a nebula switched off until a yard mends it. Check against the original.
- [ ] "Off until whole" applies only to a nebula's timers here, while the original uses the same routine for the timed disables of special weapons (read from the executable, static). Measure and align.
