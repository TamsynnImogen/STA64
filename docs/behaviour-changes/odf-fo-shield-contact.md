# PR #NNNN: FO profiles: torpedo flight and projectile shield contact

Evidence grade: read from the executable and the hooks, static (the hooks build their torpedo class on the engine's missile routine and patch no shot-to-shield test; the Roots engine scales that test by `shieldScale`). Not measured.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `unitorpedo` flight | Fo3, FleetOps4, Fo4 | flew as a plain homing shot in the plane, with no life, seek phase or climb | flies the stock torpedo flight (`lifeSpan`, `seekTime`, `omegaTurn`, 3D launch and flight, a lost target is dropped) like the stock torpedo classes | the hooks' class runs the engine's own missile routine |
| projectile shield contact | Fo3, FleetOps4, Fo4 | a flown torpedo struck at its aim point on the hull, whatever the target's shields | while the target's shields are up (and the ordnance does not ignore shields) it detonates where it enters the fitted shield ellipsoid, as in stock Armada II | no hook patches the engine's shot-to-shield test |
| `shieldScale` on the shot contact | Fo4 | not read by the simulation | a positive value scales the contact ellipsoid's radii and centre; the contact is placed at that point of the scaled radii about the fitted centre; zero, negative or absent change nothing | the Roots engine scales its collision test by the key |
