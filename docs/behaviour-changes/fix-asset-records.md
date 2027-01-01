# PR #3033: Armada I's title font, the free freighter's race

Evidence grade: read from the executables, static; neither was seen on screen.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| the font of a mission's typed title | Sta1Classic | the text font, like every other text | the game's title font file, at the same scale; the text font where the install has no such file | Armada I opens a font of its own for this title and draws nothing else in it |
| `freighterName`: the race of a mining station's free freighter | Sta2Classic, Fo3, FleetOps4, Fo4, Native (Sta1Classic unchanged: the original hands no race on) | the race of the freighter's class | the station's race where it differs (the station took it from its construction ship) | the originals hand the station's race on, as a mission's `buildFreighter` already did in STA64; the freighter of an assimilated station is drawn assimilated |
