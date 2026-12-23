# PR #2533: a computer team's build time rounded once, as the engines do

Evidence grade for every row: read from the executables, static (stock Armada II and Roots run the same build-time
routine; the Fleet Operations hooks keep the engine's). The precision follows from the engines' own setting of the x87
precision control for the game step and their device creation flags that keep it.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `buildTime` of a computer team's item (AI build-time slider × level speed handicap) | Sta2Classic, Fo3, FleetOps4, Fo4 | slider × handicap rounded to single precision, then × the seconds, rounded again | slider × handicap × seconds kept at 64-bit precision and stored as a single once; at some slider positions the build finishes one tick earlier or later | the engines multiply all three in an x87 register and store once |
| recycle time of a computer team's craft (Fleet Operations hooks) | Fo3, FleetOps4, Fo4 | scaled by the single-rounded slider × handicap | scaled by the exact slider × handicap (STA64 still scales its fixed-point ticks there) | same factor as the build time |
