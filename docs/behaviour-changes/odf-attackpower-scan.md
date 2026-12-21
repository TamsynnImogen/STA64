# PR #2448: ODF: attackPower targets scanned in 3D and held out of reach (Armada II family)

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `attackPower` automatic fire target | Sta2Classic, Fo3, FleetOps4, Fo4 | An idle, moving or guarding craft (and a station) picked the best-scoring enemy within its weapon reach; so did a Roots builder at work and a Roots craft whose ordered target was out of a weapon's reach | Picks the best-scoring enemy within its scan radius (`rangeScan`, or the longest regular weapon range if longer) and keeps it even out of reach: a better target just out of reach holds fire while a worse one sits in reach; the idle craft stays where it is; the same pick holds a Roots craft's fire on its way to an ordered target out of reach (executable, static; not measured) | The engine's candidate table and fire-target choice |
| Target candidate distance (`attackPower` best pick, nearest fallback, assist pick, guard pick) | Sta2Classic, Fo3, FleetOps4, Fo4 | Scan reach tested on the map plane | Tested by the 3D centre distance (executable, static) | The engine takes candidates by the 3D centre distance |
