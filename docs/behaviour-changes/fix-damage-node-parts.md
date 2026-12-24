# PR #2633: Model parts under the damage node are always drawn

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| meshes, sprites and emitters directly under a model's `damage` node, on ships and stations | all | hidden until the hull fell below 75 % or a system was off | always drawn | measured in Sta2Classic, FleetOps4 and Fo4; Fo3 inferred (same engine); Sta1Classic read from the executable, static |
| the same parts while a ship or station is built | all | a ship in a yard: left out; a station: hidden, not part of the build-up | appear with the rest of the hull | they are ordinary parts of the craft (inferred) |
| the same parts in the strategic icon made from the model | all | left out | included | as above |
| `engines` and `target` nodes (also `shields`, `life`, `sensors`) of a class that gives the system no hit points | Sta2Classic, Fo3, FleetOps4, Fo4 | never shown | shown all the time, undamaged too; not while under construction (interim) | such a system is off from the start; measured for engines and weapons on a station in Sta2Classic, FleetOps4 and Fo4; the other systems, ships and Fo3 inferred |
| `crew` node | Sta2Classic, Fo3, FleetOps4, Fo4, Native | shown below 50 % hull | not shown; its steps by crew loss are not drawn yet | measured in Sta2Classic, FleetOps4 and Fo4: not drawn at any hull value with a full crew; Fo3 inferred; Native is STA64's own choice. Sta1Classic keeps the old rule (not run) |
| meshes, sprites and emitters under a `hardpoints` node | all | drawn | not drawn; the nodes still give their positions | meshes measured in Sta2Classic, FleetOps4 and Fo4; Fo3 inferred; the rest read from the executable, static |
| `damage` group of a holographic disguise's model | all | as on a craft | left out | read from the executable, static |
| model viewer, damage switch | all | off: `damage` group left out; on: state nodes stayed hidden | off: a healthy craft; on: every state node shown | follows the rules above; the switch had stopped working |

Unchanged: a system node shows while its system is off, whatever the hull (measured on a ship: all five systems in Sta2Classic, engines and weapons in FleetOps4, engines in Fo4; the others and Fo3 inferred); `borg` parts are not drawn; hit meshes, bounds and damage pictures.
