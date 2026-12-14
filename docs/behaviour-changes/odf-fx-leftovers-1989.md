# PR #2003: Special-weapon effect keys follow each game (sweep M2 leftovers)

Evidence grade for every row: read from the executable or its hooks, static. Not measured.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `lightColor`, `lightFalloffStart`, `lightFalloffRange` on ordnance | all (Stock look) | read, no light drawn | a shot the Stock look draws that sets `lightColor` lights the hulls around it: full up to the falloff start, linear to nothing over the range | the engine registers a point light at every live ordnance of a class with the key, lit by the same point-light routine as the nebula light |
| `lightColor` on other objects | Fo3, FleetOps4, Fo4, Native (Stock look) | no light | any non-nebula object class that sets it lights the hulls around it from its centre | the Fleet Operations hooks give every object class without a light one from these keys; Native follows them (STA64's choice) |
| point lights lighting the hulls at once | all (Stock look) | the eight nearest nebula lights | the sixteen nearest point lights, nebulae, shots and objects together: a scene with no lit shots or objects and up to eight nebula lights is lit as before, one with nine to sixteen now takes them all; in a fight with many lit shots near the camera, shots can push nebula lights out, so a hull in a nebula can lose the nebula's colour while they fly | STA64's limit (INTERIM); the original's is not traced |
