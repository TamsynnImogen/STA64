# PR #2722: Building sites, planets in the line of fire and fleeing scouts use the class radius

The class radius is the largest radius of the shield ellipsoid the engine fits to the model, `shieldPad` included.

Evidence grade: read from the executable, static; the hooks do not change these tests. Not measured. Armada I and Native do not change.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Distance a new station keeps from an existing station that is no starbase, besides the station grid | Sta2Classic, Fo3, FleetOps4, Fo4 | The two boxes may not overlap | The new station's box may not overlap a square round the centre of the old one's shape, its half side the class radius | The original's object test knows one size for every object |
| The same for a ship, a planet or another object in the way | the same | A square from the footprint or the model's circle | The square of the class radius | As above |
| Which objects are in a site's height band on the deep map depth | the same | By the footprint or the model's circle | By the class radius | As above |
| Reach of a nebula with `nebulaType = 6` that keeps stations out | the same | The model's circle | The class radius, still at most the search's margin | As above |
| When a planet blocks a shot, and an attacker keeps closing in for it | the same | The line comes nearer to its centre than the model's circle | Nearer than the class radius | The original's test |
| Where a scout that was hit flees to beside its own yard | the same | 1.2 times both models' circles from the yard | 1.2 times both class radii | The original's rule |
| Outlines of objects shown while a site is chosen | the same | The station's box, or the footprint | The square that blocks; a starbase keeps its box | They show what refuses the site |
