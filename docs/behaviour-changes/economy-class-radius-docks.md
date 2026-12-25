# PR #2725: Docks measure ships and stations by the class radius

The class radius is the largest radius of the shield ellipsoid the engine fits to the model, `shieldPad` included. STA64 took the model's unpadded bounding circle at docks. It can be larger or smaller than that circle.

Evidence grade: read from the executable, static; the hooks of Fleet Operations 4 and Roots replace the choice of a repair yard, and their version takes the same radii; their other changes to these routines do not touch a size or a distance. The Fleet Operations 3 hook has a yard choice of its own that was not found in use. Not measured. Armada I and Native do not change.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Nearest repair yard, and the reach at which a yard serves or lets wait (`shieldPad`) | Sta2Classic, Fo3, FleetOps4, Fo4 | Distance from the yard's model origin, less both hull circles | Distance from the middle of the yard's shield ellipsoid, less both class radii | The original's measure |
| Berth beside a repair hardpoint: approach, waiting line and exit (`repairHardpoint`, `repairSide`) | Sta2Classic, Fo3, FleetOps4, Fo4 | Laid out by the hull circles | Laid out by the class radii, still from the model origin, as the hardpoint is | The original's measure and point |
| Freighters at a station: approach, line and exit (`shieldPad`) | Sta2Classic, Fo3, FleetOps4, Fo4 | Hull circles | Class radii, still from the model origin | The original's measure and point |
| Freighters: the approach and the exit of a station whose shield ellipsoid lies far off its model origin | Sta2Classic, Fo3, FleetOps4, Fo4 | Could lie inside the station's outline, where no ship can go | Moved along the berth's axis until the ship is clear of the outline, as at a repair yard | STA64's own: no ship may wait for ever |
| Freighters: choice of the station | Sta2Classic, Fo3, FleetOps4, Fo4 | Distance between the model origins, less both hull circles | Distance between the middles of the shield ellipsoids, less both class radii | The original's measure |
| Decommissioning at a yard: the reach | Sta2Classic, Fo3, FleetOps4, Fo4 | From the model origin, less both hull circles | From the middle of the shield ellipsoid, less both class radii | The reach itself stays STA64's own |
| A repair ship's choice of a target and its beam | Sta2Classic, Fo3, FleetOps4, Fo4 | Between the model origins, less both hull circles | Between the middles of the shield ellipsoids, less both class radii | The original's measure |
| A ship as near to a yard without a berth as steering brings it | Sta2Classic, Fo3, FleetOps4, Fo4 | Could stop short of the reach and wait for ever | Counts as arrived once its body is at the yard's outline | STA64's own: no ship may wait for ever |
| The goal of a ship on its way to a yard for repair (`avoidanceClass`) | Sta2Classic, Fo3, FleetOps4, Fo4 | Moved off standing objects like any move goal, off the yard itself as well: the ship could stop short of the line | Stays where the yard puts it | The original applies that rule to its move and stop orders only |
| Followers of a formation leader that is on its way to a yard | Sta2Classic, Fo3, FleetOps4, Fo4 | Could take the leader for idle while it had no goal, and act as if it had stopped | See a leader with a job | Follows from the line above; the original was not read here |
| Queue positions a Roots mission reads (`OrientedQueue`) | Fo4 | Hull circles | Class radii | Follows the lines above |
