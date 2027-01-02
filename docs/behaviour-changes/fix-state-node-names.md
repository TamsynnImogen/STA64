# PR #0: Hull parts named after a ship system are drawn

Evidence grade: measured in Roots; the other games read from the executables (static); per row below.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| a mesh, sprite or emitter node that is itself named `engines`, `target`, `shields`, `life` or `sensors`, anywhere in a SOD or M3D model of a ship or station | all | hidden while that system worked, drawn only while it was off | always drawn; only what hangs below it follows the system | meshes measured in Fo4 (Roots) for `engines`, `shields` and `sensors` with the systems on, for `engines` also with the engines off, under the root and under `damage`; the rest read from the executables, static; Native follows |
| a mesh, sprite or emitter node that is itself named `crew` | Sta2Classic, Fo3, FleetOps4, Fo4, Native | drawn on a craft, left out of its pictures, its icon and its build-up | always drawn, there too | meshes measured in Fo4 (Roots) with a full crew and with none; the rest read from the executables, static; Native follows |
| the same in Sta1Classic | Sta1Classic | the first crew part: hidden with a full crew; left out of pictures | the first crew part as before; drawn in pictures | read from the executable, static; the pictures are an accepted difference (docs/DIFFERENCES.md) |
| those nodes in pictures of a craft (front end, model viewer), in the icon made from the model, on a placement ghost, in the build-up | all | left out | drawn, unless they hang under `damage` where that group is left out (ghost, disguise) | they are ordinary parts of the craft |

Unchanged: damage pictures that hang below an empty system node, the crew steps, `damage`, `borg`, `lights`, `hardpoints`, and which of several nodes of one name counts (the last in the file).
