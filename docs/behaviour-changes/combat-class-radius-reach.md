# PR #2748: Weapons and attacks reach by the class radius

The class radius is the largest radius of the shield ellipsoid the engine fits to the model, `shieldPad` included. STA64 added the model's unpadded bounding circles instead, which can be larger or smaller, and measured between the model origins.

Evidence grade: weapon reach measured on stock Armada II; everything else read from the executable, static. Armada I and Native do not change.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Reach of weapons, ordered specials and missile detonators (`range`, `shieldPad`) | Sta2Classic, Fo3, FleetOps4, Fo4 | Distance of the model origins, less both hull circles | Distance of the middles of the shield ellipsoids, less both class radii | The original's measure |
| Attack approach: when it stops, and the size of fly-by, circle and cloverleaf | the same | Hull circles | Class radii, so an attacker still stops within its reach | As above |
| Nearest enemy, and the reach of automatic specials | the same | Hull circles | Class radii | As above |
| Boarding by transporter, and the break distance of holding, assimilation, disruptor and plasma beams | the same | Hull circles | Class radii | As above |
| Mine array noticing an enemy (`detectRange`) | the same | Within `detectRange` plus the enemy's hull circle | Squared distance at most the product of both class radii, each with `detectRange` added | The original compares these two |
| Mine array's last step (half the target's radius) | the same | Hull circle | Class radius | The original's measure |
