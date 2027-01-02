# PR #2992: Save screen, setup options and loading screen

## Save screen, options and conversion messages

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Save entry of the in-game menu where saving is not allowed | Sta2Classic, Fo3, FleetOps4, Fo4 | a live button that opens the Save screen with the reason | a dead entry with the "not allowed" caption | the original builds the entry disabled (read from the executable, static) |
| Questions of the save screens, Delete button | all with the captions in `label.map` | STA64's own words | the install's words for overwriting, deleting and the two buttons; STA64's own where a caption is missing or blank, and for the question about leaving a match | the install has captions for these questions (read from data) |
| Enter in the save's name field | all | leaves the field | presses Save | STA64's own convenience |
| "Cinematic window" check box | all | always shown | shown only where the game has the window: Armada II family, not switched off by `cfgCINEMATIC_WINDOW_ENABLED`, and a panel in a race's interface layout | the box did nothing elsewhere |
| Intro movies | all | off only with `--nointro` or by hand in `settings.cfg` | also a check box on the Game page | STA64's own convenience |
| `graphics_detail` and the stars | Sta2Classic, Fo3, FleetOps4, Fo4 | from the next map on | at once | the setting's other effects are live |
| `sta64_<language>.strings` | all | bytes that are not UTF-8 became replacement marks | read as Windows-1252, as the games' own text files | German files from older editors lost their umlauts |
| `stock_folder` with a relative path | conversion of a mod's missions | refused also where the install has the engine files itself | refused only where the folder is needed; the text says that a leading `~` is not expanded | a stale setting blocked runs that did not need it |
| Notice about edited scripts moved aside | conversion | only after a completed run, counting files of the older tool too | after a cancelled or stopped run too, counting only the player's edits | the player has to find the edits |

Unchanged: Armada I's Save entry (its text file has no "not allowed" caption, and how its menu refuses is not established)
and the one of STA64's own look open the Save screen with the reason.

## Setup options, their dialog in the lobby and the loading screen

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
