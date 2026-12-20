# PR #2371: Pathfinding: plan around stations as they collide

Evidence grade: STA64's own improvements (ADR 0011 G11), not rules of the originals. The originals plan round a station's footprint (model box and side buffers) without the mover's size, on a quadtree, at a very high but finite cost (read from the executable, static); collision uses the shield ellipsoid in the Armada II family. On by default in every profile.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Station shape in the planner | Sta2Classic, Fo3, FleetOps4, Fo4 | The footprint box only | The footprint box together with the shield outline collision uses, both from the one function collision calls | A route through a gap the outline closes planned a large ship into a station it could not pass |
| Station shape in the planner | Sta1Classic, Native | The circle collision uses | Unchanged (the circle is the collision shape; no footprint) | Already one shape |
| Planner clearance round every solid | All | Body radius | Body radius plus SIM-21's contact margin (the same constant steering detours at) | A gap the planner admitted could be one steering detoured away from |
| Straightened legs | All | Checked per cell: a leg could cut a passable cell's corner up to half a cell diagonal inside a solid's reach | Also checked exactly against every solid's shape and the clearance; the farthest leg that passes is taken | Legs no longer graze corners |
| `addToPlanner = 0` | All (the key is read in the Armada II family) | The unit was left out of planning entirely | Its footprint is left out (as in the original); its collision shape is still planned round | Plan round what you collide with, everywhere |
| Goal displacement out of solids | All | By the body | By the body and SIM-21's contact margin, as the grid blocks cells | The goal's own cell is free |
| Blocked-leg test (whether a craft plans at all) | All | A box was tested as its bounding circle, other solids within body plus one unit | Each solid tested exactly as its own shape (box, circle, outline) at the clearance; a shield outline the target lies in still counts while the craft is clear of it | Long boxes no longer make clear legs plan; ellipses are tested as themselves; an outline's contact region is not convex, so a straight final approach can be cut off |
