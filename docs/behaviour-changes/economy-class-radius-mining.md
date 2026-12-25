# PR #2826: Mining and colonizing measure by the class radius

The class radius is the largest radius of the shield ellipsoid the engine fits to the model, `shieldPad` included. STA64 took the model's unpadded bounding circle at resources and planets. It can be larger or smaller than that circle, and an object without a mesh has none.

Evidence grade: read from the executable, static; distances are taken from the model origins, as before. The hooks of Fleet Operations and Roots replace only the choice of the resource in these routines, no size or distance. Not measured. Armada I and Native do not change.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Distance at which a freighter starts to mine (`shieldPad`, the mining weapon's `range`) | Sta2Classic, Fo3, FleetOps4, Fo4 | Range plus both hull circles | Range plus both class radii | The original's measure |
| Height of a mining freighter's circle, by its handle | Sta2Classic, Fo3, FleetOps4, Fo4 | By the resource's hull circle: a nebula without a mesh kept every freighter at one height | By the resource's class radius | The original's measure |
| Range at which a colony ship starts, and the point it flies to | Sta2Classic, Fo3, FleetOps4, Fo4 | Hull circles of planet and ship | Class radii | The original's measure |
| Circle of a colony ship that launches pods, the landing of the pods and of the ship | Sta2Classic, Fo3, FleetOps4, Fo4 | The planet's hull circle | The planet's class radius | The original's measure |
