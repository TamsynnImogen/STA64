# PR #2870: The last places that size an object take the class radius

The class radius is the largest radius of the shield ellipsoid the engine fits to the model, `shieldPad` included. STA64 used the model's circle or the size of the drawn model instead, which can be larger or smaller.

Evidence grade: read from the executable, static, for stock Armada II; the routines are the same in the other engines of the family but for two places in Roots that do not touch the radius. Nothing here is measured. Armada I and Native do not change. An object without a class radius keeps the size it had.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Orbital stations: how near to a planet the pointer picks it, and the ring a station is built and circles on | Sta2Classic (no orbital stations in the other games' files) | The planet's model circle | The planet's class radius, with the same distances added | The original's measure |
| An orbital station in the way of a new site | the same | Its footprint | The square of its class radius, as for any other object | The original has no exception for it |
| `GetAttackLocation` in mission scripts | Sta2Classic, Fo3, FleetOps4, Fo4 | The first object's model circle | Its class radius | The original's measure |
| Where a special shot that misses flies to | the same | Past the target's model origin at its model circle | Past the middle of its shape at its class radius | As above |
| Picking under the pointer | the same | The size of the drawn model's box | The class radius | As above |
| Death explosion and its ring (`shockwaveMinimum`, `radiusFactor`) | the same | The size of the drawn model's box | The class radius; a self-destruct keeps its own radius | As above |
| Cinematic window: distance to its subject, and the flight time of the shot shown | the same | The size of the drawn model's box, times `directorRadiusScale` | The class radius, times `directorRadiusScale`; a craft that turns into its station takes no scale | As above |
