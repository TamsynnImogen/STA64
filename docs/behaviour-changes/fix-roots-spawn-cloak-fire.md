# PR #1938: Roots: map and script spawns cloak by stepSize; fire from cloak by avoidance class

Evidence grade: read from the Roots executable (`Data/ArmadaL.exe`), static; that the shipped
map files store no cloak state for their objects is read from data. Only the `fo4` profile
changes.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `stepSize` = 0 on a stock `cloakingdevice` / `phasecloakdevice` | Fo4 | only a unit a yard finished engaged its cloak | every unit engages as it is created: yard builds, map objects, mission-script spawns, starting units, replacements | the Roots engine engages the device at the end of the object constructor, which every one of these goes through; map files carry no device state that would undo it |
| regular and artillery fire from a full cloak | Fo4, units of the Roots fire-from-cloak `avoidanceClass` | weapons held from engage to the end of disengage, as for every stock-device craft | regular weapons fire while fully cloaked and the unit stays cloaked; held while engaging and disengaging as before; specials keep their `cloakEnable` gate | the Roots engine's fully-cloaked test reads false for that class in regular fire, artillery fire and the attack order |
| replay format | all | format 40 | format 42 (41 is taken by another PR); formats 40 and 41 are refused | neither rule moves the content digest, so an older recording would be accepted and then desync |
