# PR #0: Save screen, options and conversion messages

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
