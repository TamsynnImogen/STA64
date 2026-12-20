# PR #2256: pitch and roll attitude per game

Evidence grade for every row: read from the executable, static (stock Armada II; the Fleet Operations and Roots
engines run the same routines, and their hooks leave these parts alone).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| warp legs of a craft with a pitch servo (`pitchOmega`) | Sta2Classic, Fo3, FleetOps4, Fo4 | height moved on a straight line to the goal; pitch frozen | the pitch servo runs in every warp phase and the craft moves along its pitched nose, the warp exit's forward push included | the original moves along the pitched nose in every phase |
| too-close-to-turn band, pitched craft | Sta2Classic, Fo3, FleetOps4, Fo4 | the pitch servo kept aiming at the point | no direction servo: the idle rule (`pitchDefault`, `pitchDefaultSpeed`) runs | the close servo sets the speed only |
| arrival of a pitched craft | Sta2Classic, Fo3, FleetOps4, Fo4 | decided on the plane; a craft off its point's height settled straight onto it before arriving | decided in three dimensions within `tooCloseToTurn`; the craft stops where it is and keeps the height left | the original's arrival test and stop |
| too-close test of a pitched craft | Sta2Classic, Fo3, FleetOps4, Fo4 | final point measured on the plane | measured in three dimensions, as the arrival | the original's close test |
| speed asked of a pitched craft | Sta2Classic, Fo3, FleetOps4, Fo4 | distance and chase pace measured along the level heading | along the pitched nose, height terms included (stock projection and the Fleet Operations product) | the original's speed servo is three-dimensional |
| firing nodes, torpedo origins, hit locations | Sta2Classic, Fo3, FleetOps4, Fo4 | turned by the heading only | tilted by the hull's pitch and bank as well | the original hangs them off the full transform |
| `turnControlSquared` | Sta2Classic, Fo3, FleetOps4, Fo4 | any non-zero number counted as true | `true`/`false`, else the whole-number prefix (a fraction below one is false) | the engines' Boolean read |
