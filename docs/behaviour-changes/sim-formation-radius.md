# PR #2641: formation spacing follows the original's ship radius

Evidence grade: read from the executable, static (stock Armada II and Roots alike; assumed for the Fleet Operations engines). Not measured on the bench.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| formation scale (`shieldPad`, model shape, `scaleSOD`) | Sta2Classic, Fo3, FleetOps4, Fo4 | the largest member's model circle seen from above, without `shieldPad`; floor 28 | the largest member's class radius (longest axis of the fitted shield ellipsoid grown by `shieldPad`); floor 28 | the engine scales a formation by the object's one radius, which the shield set-up overwrites |
