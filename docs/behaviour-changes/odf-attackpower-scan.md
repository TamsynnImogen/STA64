# PR #2448: ODF: attackPower targets scanned in 3D and held out of reach (Armada II family)

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `attackPower` automatic fire target | Sta2Classic, Fo3, FleetOps4, Fo4 | An idle or moving craft picked the best-scoring enemy within its weapon reach | Picks the best-scoring enemy within its scan radius (`rangeScan`, or the longest regular weapon range if longer) and keeps it even out of reach: a better target just out of reach holds fire while a worse one sits in reach; the idle craft stays where it is (executable, static; not measured) | The engine's candidate table and fire-target choice |
| Target candidate distance (`attackPower` best pick, nearest fallback, assist pick, guard pick) | Sta2Classic, Fo3, FleetOps4, Fo4 | Scan reach tested on the map plane | Tested by the 3D centre distance (executable, static) | The engine takes candidates by the 3D centre distance |
