# PR #2870: The last places that size an object take the class radius

The class radius is the largest radius of the shield ellipsoid the engine fits to the model, `shieldPad` included. STA64 used the model's circle or the size of the drawn model instead, which can be larger or smaller.

Evidence grade: read from the executable, static, for stock Armada II; the executables of the other games have the same routines but for two places in Roots. The hooks of Fleet Operations and Roots change which objects the site test asks, and Evolution's and Roots' change the end of the death explosion, not the radius (the hooks were searched for patches at these routines, not read in full). Nothing here is measured. Armada I and Native do not change. A class without a shield shape falls back to its model circle, and to the drawn size without that.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Orbital stations: how near to a planet the pointer picks it, and the ring a station is built and circles on | Sta2Classic (no orbital stations in the other games' files) | The planet's model circle | The planet's class radius, with the same distances added | The original's measure |
| Orbital stations a map places | Sta2Classic | A station within 5 units of the ring by the model circle is set on it, circles and earns | The same rule with the new ring: on the installed maps the same stations circle and earn as before; in a mod a station on the old ring only would stop, one on the new ring only would start | Follows from the ring. The original has no such distance: a station keeps a reference to its planet and is put on the ring from any place |
| An orbital station in the way of a new site | Sta2Classic | Its footprint | The square of its class radius, as for any other object | The original has no exception for it |
| `GetAttackLocation` in mission scripts | Sta2Classic, Fo3, FleetOps4, Fo4 | The first object's model circle | Its class radius | The original's measure |
| Where a special shot that misses flies to | Sta2Classic, Fo3, FleetOps4, Fo4 | Past the target's model origin at its model circle | Past the middle of its shape at its class radius | As above |
| Picking under the pointer | Sta2Classic, Fo3, FleetOps4, Fo4 | The size of the drawn model's box | The class radius | As above |
| Death explosion and its ring (`shockwaveMinimum`, `radiusFactor`) | Sta2Classic, Fo3, FleetOps4, Fo4 | The size of the drawn model's box | The class radius; a self-destruct keeps its own radius | As above |
| Cinematic window: distance to its subject, and the flight time of the shot shown | Sta2Classic (the other games' window does not use this director in STA64) | The size of the drawn model's box, times `directorRadiusScale` | The class radius, times `directorRadiusScale`; a craft that turns into its station takes no scale | As above |
