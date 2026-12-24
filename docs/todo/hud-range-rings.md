# Range rings of weapons, systems and building sites (PR #2638)

The rules are read from the hooks (static); no frame of the originals has been compared yet.

## Needs your check

- [?] Roots: point at a beam's icon in the selected-unit panel, at a special weapon's button with several ships selected, at the sensor and the weapons system, and place a building: rings as in the handbook (HUD, Range rings).

## Follow-ups

- [ ] [?] Bench (#1772), one frame each in Roots, and the first also in Fleet Operations 3.x: a panel icon, the weapons system, a building in placement. They settle the line's width, whether it is hidden behind hulls, how the faint green of the building's scan ring is blended, and whether an enemy's panel shows weapon icons (STA64 draws the ring wherever the icon is).
- [ ] Fleet Operations 3.x and 4: the sensor ring is multiplied by the scanner's environment factor, which makes it smaller inside some nebulae; Roots leaves the factor out (read from the hooks, static). STA64's sensors have no such factor, so sight and ring lack it alike.
- [?] A craft with `clearsFog = 0` has a sensor ring like any other (inferred, not measured): check in the hooks or on the bench (#1772) whether the originals draw it.
