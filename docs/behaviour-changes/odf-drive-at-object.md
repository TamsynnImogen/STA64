# PR #2520: transwarp drive launched at an object; damaged-ship cycle skips units without hull

Evidence grade: read from the executable and the Fleet Operations hooks, static (drive rows); not measured (hull
row, our rule).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| transwarp drive whose launcher clears `targetLocation`, fired at a unit | Fo3, FleetOps4, Fo4, Native | refused | the caster jumps to the unit's place at the jump (re-read then, so a moving unit is followed); with the unit gone it stops without jumping | the hooks' drive routine takes the target object's place as the destination; Native follows the hooks |
| the same launch | Sta2Classic | refused | the caster jumps to the map point nearest the world origin, wherever the unit is; the drive model faces the origin | a deliberate bug-compatible rule: the stock drive reads only its target point, which an object launch leaves at the zero vector (an engine defect). Mod-only, no shipped launcher clears `targetLocation`. Taken under "measured rules win"; Cedric may overrule it (then STA64 refuses the launch again in this profile) |
| the same launch | Sta1Classic | refused | refused (unchanged) | not measured for Armada I |
| damaged-ship cycle (select-next-ship key) | Fo4 | a craft whose maximum hull is 0 counted as damaged | never counted as damaged | ours: the routine's hull test would pass it at 0 <= 0 |
