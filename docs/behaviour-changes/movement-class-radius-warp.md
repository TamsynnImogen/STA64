# PR #2716: Warp and wormholes measure ships by the class radius

The class radius is the largest radius of the shield ellipsoid the engine fits to the model, `shieldPad` included. STA64 took the model's unpadded bounding circle. It can be larger or smaller than that circle.

Evidence grade: read from the executable, static; the hooks do not patch these routines (one of them gets a sound setting only), and Roots' own executable does not differ in them. Not measured. Armada I and Native do not change.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Entering and leaving warp: length of the ramp and the extra way over it | Sta2Classic, Fo3, FleetOps4, Fo4 | By the model's bounding circle | By the class radius | The engine's one object radius |
| Distance before the goal at which a ship leaves warp, on a move and on an attack (where the combat speed limit, which stock Armada II applies from the warp distance on, has not ended warp before) | the same | By the model's bounding circle | By the class radius | As above |
| Size of the field round a planet or a black hole that stops warp, on the minimap too | the same | The multiplier times the model's bounding circle | The multiplier times the class radius | As above |
| How far out a ship meets such a field, and the way the planner keeps from it | the same | Field radius plus the ship's bounding circle | Field radius plus the ship's class radius | As above |
| Distance at which a ship joins a wormhole's queue | the same | Twice both bounding circles, plus the turning reach | Twice both class radii, plus the turning reach | As above |
| Where a ship comes out of a wormhole | the same | Ahead by twice (the larger of `ScaleEffectRange` and the ship's own circle, plus that circle) | Ahead by twice (the larger of `ScaleEffectRange` and the wormhole's class radius, plus the ship's) | The engine compares with the wormhole's size, not the ship's |
| How high the way through a wormhole rises half way | the same | Twice the ship's bounding circle | The wormhole's class radius plus the ship's | As above |
| Several ships out of a wormhole whose far side is full | the same | All at the one point ahead of the exit; pushed up and down only, they stayed one above the other | Each at a point of its own: the point ahead, or where another ship is already there the spot round the gate furthest from all ships | STA64's own choice. The original puts all on the one point (read from the executable, static), but no two ships may stop on one spot |
| The goal of a ship bound for a wormhole while other craft stand at the gate or are passing through it (`avoidanceClass`) | the same | Moved off them, as every move goal: the ship could stop beside the gate | Stays on the gate, when that gate lets its owner in | The original steers such a ship to the gate its order holds and never asks that rule |
