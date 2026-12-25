# PR #2796: Guards and rams measure by the class radius

The class radius is the largest radius of the shield ellipsoid the engine fits to the model, `shieldPad` included. Guards and rams of the Armada II family still added the model's hull circles, measured from the model origins.

Evidence grade: guard read from the executables, ram read from the hooks and the executables, static; neither measured in a running game. Armada I and Native do not change.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Guard: how far from its ward a guard keeps station, the point it flies to beside the ward or toward the ward's enemy, and the circle round a station (`shieldPad`) | Sta2Classic, Fo3, FleetOps4, Fo4 | From both hull circles, between the model origins | From both class radii, between the middles of the shield ellipsoids | The original's measure |
| Ram weapon (`ramweapon`): when it strikes (`range`, `shieldPad`) | Fo3, FleetOps4, Fo4 | When the hull circles touch; `range` was ignored | As soon as the target is within the weapon's `range` plus both class radii | The hooks' ram has no contact test of its own; it strikes at a weapon's normal reach |
| Ram weapon with a fire arc (`fireArcYaw` and its relatives), target in reach but outside the arc | the same | The ram was dropped without a strike | The run goes on until the target is in the arc; a target too close to turn to can leave the ship standing | The engine asks for reach and arc together and tries again every update |
