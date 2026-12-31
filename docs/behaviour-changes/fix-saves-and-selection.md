# PR #2963: Saves keep what the player had; selection, group numbers and marks beside ships

Evidence grade: read from the executable and the hooks, static, where the row says so; nothing here is measured.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Control groups | all | nine, on the keys 1 to 9 | ten; the tenth is on the key 0 (bindable) and shows the number 0 | as the Armada II family (read from the executable, static); the other games get it too |
| Backing of the control-group number | Sta2Classic, Fo3, FleetOps4, Fo4 | a solid black box | the game's own backing sprite in dark blue, a pixel wider on the left; the box where the sprite is missing | read from the executable, static |
| Rank (`XPlevel`, `canGainXP`) | Fo3, FleetOps4, Fo4 | a text in the panel of the selected unit | an icon beside every own and allied unit with a rank, all the time, at half strength until the unit is hovered or selected; the text is gone | read from the hooks, static: they draw the icon and no text |
| Range rings | Fo3, FleetOps4, Fo4 | only from the pictures and buttons of the HUD | also with the pointer on the sensor or weapon icon under an own unit | read from the hooks, static |
| System icons (`selectSystem`) | Sta2Classic, Fo3, FleetOps4, Fo4 | always the default sprite entry | the entry the layout names | read from the executable, static |
| `preferredSelect` | Fo3, FleetOps4, Fo4 | Roots only, and only when the box caught an armed ship; ignored in 3.x and 4.0 | once a unit with the key on is caught, units with it off are left out or leave the selection, in all three | read from the hooks, static |
| Selection when a cutscene starts | Sta2Classic, Fo3, FleetOps4, Fo4 | kept, without effect | cleared; the control groups stay. Armada I and Native keep it | read from the executable, static |
| Move path laid with the waypoint key when a cutscene starts | all | sent once the key was let go after the cutscene | dropped, as when the menu opens | STA64's own rule: no order goes out that nobody sees given |
| Enemy or neutral unit selected alone that leaves the player's sight | Sta2Classic, Fo3, FleetOps4, Fo4 | stayed selected | deselected, unless the fog is lifted or there is no local player | read from the executable, static; Armada I is not read and keeps it |
| Loading a save | all | control groups, tactical camera, pause, chosen team colours, a mission's view distances and the stations last seen in the fog were lost | they come back | the originals save the stations last seen (read from the executables, static); the rest is STA64's own |
| A save whose map cannot be read, or a skirmish save whose seats the match would refuse or whose map is not in the map list | all | found only after the running match was left | refused while the running match goes on | STA64's own rule |
| A save on a map that another file of the same name now hides | all | could load on the wrong map | refused, naming both files | STA64's own rule |

Older saves load as before, with defaults for what they do not hold.
