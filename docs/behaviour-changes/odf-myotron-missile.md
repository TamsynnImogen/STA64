# PR #2518: Myotron and missile ordnance: flight and shield contact per game

Evidence grade: read from the executable and the hooks, static (the engine's plain missile class runs its torpedoes' missile routine; the Fleet Operations hooks leave it unpatched). Not measured.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `missile` ordnance flight | Sta2Classic, Fo3, FleetOps4, Fo4 | flew as a plain homing shot in the plane, with no life, seek phase or climb, and struck at its aim point whatever the target's shields | flies the stock torpedo flight (`lifeSpan`, `seekTime`, `omegaTurn`, 3D launch and flight, a lost target is dropped) and, while the target's shields are up and the ordnance does not ignore shields, detonates on the shield ellipsoid (in Roots scaled by `shieldScale`) | the engine's missile class runs the same routine as its torpedoes |
