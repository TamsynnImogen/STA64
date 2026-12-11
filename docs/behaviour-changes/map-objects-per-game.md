# PR #1801: map objects: repulsion wave, nebula creator, shockwave variance, FO artillery

Evidence grade for every row: read from the executables, static (Armada I and stock Armada II);
the Dominion War and Evolution engines and the Roots engine run the same routines unchanged
(derived), and no Fleet Operations hook touches them. Native keeps its rules except where a row
names it.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `repulsionForce` on the repulsion wave | Sta1Classic, Sta2Classic, Fo3, FleetOps4, Fo4 | the wave ordnance's value pushed hit craft | the value of the explosion ODF the wave builds by a fixed name (its class default when absent); the ordnance's copy is ignored | the engines read the ordnance's copy and never use it; the push comes from the explosion |
| `waveArc` on the repulsion wave | Sta1Classic, Sta2Classic, Fo3, FleetOps4, Fo4 | the wave ordnance's value set the hit arc | the explosion ODF's value (class default when absent); the ordnance's copy is ignored | as above |
| engine hold of a pushed craft | Sta1Classic, Sta2Classic, Fo3, FleetOps4, Fo4 | the wave ordnance's `specialValue` | the explosion ODF's `disableTime` (class default when absent) | the explosion's hit switches the engines off for its `disableTime` |
| nebula creator, casting ship | Sta2Classic, Fo3, FleetOps4, Fo4 | could move while its cloud grew | engines off for `growTime` | the creator switches its owner's engines off while the cloud grows |
| shockwave blast damage (self-destruct, latinum freighter and artillery blasts) | all | `damageBase` per second, falling off with distance | `damageBase + damageVariance x U[-1, 1]` each tick, same falloff | the engines draw the variance every frame from the shockwave ODF |
| artillery ordnance fired at a location | Fo3, FleetOps4, Fo4 | a plain shot | the stock artillery rule: `objectName` explosion where it lands with `blastRadius`, shot limited by `lifeSpan` | the Fleet Operations engines run the stock artillery class and their hooks leave it alone |
| replay format | all | format 26 | format 28 (27 is #1799's); earlier recordings are refused | the nebula creator's engine hold does not move the content digest |
