# PR #0: Setup options, their dialog in the lobby and the loading screen

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Starting resources | Sta2Classic, Fo3, FleetOps4, Fo4 | two levels: normal, lots | a third, unlimited: every resource and the crew at the team's maximum (`MAX_DILITHIUM`, `MAX_METAL`, `MAX_LATINUM`, `MAX_BIOMATTER`, `MAX_CREW`) | the originals have three (read from the executable, static; Fleet Operations 3.x derived) |
| Match option "Ferengi" | Sta2Classic, Fo3, FleetOps4, Fo4 | missing, always on | off: craft with the salvage controller are removed as they come into play and no marauder is sent in; traders stay. On by default | read from the executable, static |
| Match option "automatic special weapons" | Sta2Classic, Fo3, FleetOps4, Fo4 | missing, always on | off: a craft's special-weapon autonomy stays at its class default, for players, scripts and computer players. On by default, in missions too | read from the executable, static |
| Options in the multiplayer lobby | all but Sta1Classic | officer limit, build time, sliders and map depth in the room itself | the same Advanced dialog as in Instant Action, opened by a button; Cancel takes the changes back; a guest can look but not change | the originals open one dialog from both (read from the executable, static); the guest's view is STA64's own |
| Map depth in the setup | Sta2Classic | a button that cycles | a slider with three steps in the dialog | read from the executable, static |
| Random in the list of sides | all | first where the mount has no caption for it, else last | always last | read from the executable, static |
| An open list with long names | all | as wide as its field, names run out | as wide as its longest entry, inside the window | STA64's own; the original's answer is not known |
| Behind the map list | Fo3, FleetOps4, Fo4 | the menu's 3D scene | the setup screen's picture | the list opens over the setup screen (measured, Roots; Fleet Operations derived) |
| Multiplayer screens in a wide window | stock look, all but Native | spread past the picture's sides | on the fitted picture | the picture keeps its shape, so the controls follow it |
| Loading screen | Sta2Classic, stock look | STA64's own screen | the logo model over its sky and a plain bar at the foot of the window: fixed colour, margins and height in pixels, no tips and no delay | read from the executable, static |
| Network protocol | all | 118 | 123 | the new options travel with the match setup |
| Save container | all | 10 | 11 | the new options are part of the saved setup |

Unchanged: Armada I's lobby and setup, and Native's loading screen.
