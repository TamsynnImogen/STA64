# PR #2722: Building sites, planets in the line of fire and fleeing scouts use the class radius

The class radius is the largest radius of the shield ellipsoid the engine fits to the model, `shieldPad` included.

Evidence grade: read from the executable, static; the hooks of Fleet Operations 3, 4 and Roots change one thing, the objects they pass over (its own row; read from the hooks, static). The class radii themselves agree with the game (three objects, measured in stock Armada II), and there an ion storm blocks a site only close to its middle, as its class radius says; the other rows are not measured. Armada I and Native do not change.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Distance a new station keeps from an existing station that is no starbase, besides the station grid | Sta2Classic, Fo3, FleetOps4, Fo4 | The two boxes may not overlap | The new station's box may not overlap a square round the centre of the old one's shape, its half side the class radius | The original's object test knows one size for every object |
| The same for a ship, a planet or another object in the way | the same | A square from the footprint or the model's circle | The square of the class radius | As above |
| Which objects are in a site's height band on the deep map depth | the same | By the footprint or the model's circle | By the class radius | As above |
| Reach of a nebula with `nebulaType = 6` that keeps stations out | the same | The model's circle, and never more than a short distance | The class radius | The engine's object search reaches as far as the largest object, which was misread before |
| Objects that do not keep a station away: those with `enginesHitPoints` above 0 (ships; stations write 0), with `avoidMe = 0` (the default of wrecks, wormholes, nebulae and background objects) and every `u_ball_obj` | Fo3, FleetOps4, Fo4 | They kept it away | They do not, and are not outlined | The three hooks pass over them |
| Latinum fields while a site is chosen | every game but Armada I | Outlined, though they block nothing | Not outlined | As above for the outlines |
| When a planet blocks a shot, and an attacker keeps closing in for it | the same | The line comes nearer to its centre than the model's circle | Nearer than the class radius | The original's test |
| Open spot for a replacement ship or station that asks for one, and for a computer player's ship falling back to its base | the same | The first point of the search clear of the other objects' boxes and circles | The first point clear of their class radius squares | The original uses the same test as for a building site |
| Where a scout that was hit flees to beside its own yard | the same | 1.2 times both models' circles from the yard | 1.2 times both class radii | The original's rule |
| Outlines of objects shown while a site is chosen | the same | The station's box, or the footprint | The square that blocks; a starbase keeps its box | They show what refuses the site |
| Where the computer player looks for a station's site | the same | Six points a ring, the rings wide apart, each point tried once | A square grid of close points round the base's middle, ring by ring, from the start again for every station; a point just used rests for the next searches. Nothing free there: STA64's old rings | The original's search (one routine, the same in stock Armada II and Roots, no hook in it). It then tries its next base, STA64 its wider rings |
