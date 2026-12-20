# The probe torpedo per game (#0000)

## Needs your check

- [?] Bench (#1772): a Fleet Operations effect object that fires probes clears the fog around it for its owner over the same ground as in the original, and the explored ground stays.

## Follow-ups

- [ ] A non-special area launcher fires only probe ordnance in STA64: its other ordnance (and a hidden effect object's other weapons) fire nothing or fire as a plain weapon in the Armada II family (#2250).
- [ ] The Fleet Operations hooks give the area launcher's `hitCondition` further modes (3 to 8, combined tests); STA64 lets every craft through for them. A probe that does not move scans the same ground whichever craft it was aimed at (read from the hooks, static) (#2250).
- [ ] The area launcher fires only while its owner's special energy covers the launcher's cost and its toggle is on (read from the executable, static); STA64 fires probes on the shot timer alone (#2250).
- [ ] With no craft in reach the launcher fires at a point its range away in a direction it draws; STA64 draws the direction on the ground plane from the sim's RNG (INTERIM: the original's draw is not traced) (#2250).
- [ ] A probe is built at the carrier's hardpoint; STA64 builds it at the carrier's centre (#2250).
- [ ] Presentation: a probe draws its sprite and the launcher plays its fire sound in the original; STA64 draws no probe and raises no fire event for it (#2250).
- [ ] Roots: the cloak flag is copied into the probe's scanner when it is built only, so a probe loaded from a save may no longer see cloaked craft in the original (inferred); STA64 keeps it (#2250).
