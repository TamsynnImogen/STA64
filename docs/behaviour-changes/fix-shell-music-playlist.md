# PR #NNNN: the menus play each game's own music list

Evidence grade: read from the executable, static; not measured. Inferred: that both music files of a race count after a match as well, and that the list starts over after a full-screen movie in the menus.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `cfgSOUND_SHELL_MUSIC` | FleetOps4, Fo4 | the one menu track, looped | the first track; then every race's `singlePlayerMusic`, `multiPlayerMusic` and `track#`, unplayable races included, shuffled at the start, after each match and on a mod launch; after the last track the list starts again | the hook builds this list when the menus open |
| `cfgSOUND_SHELL_MUSIC` absent | Fo3, FleetOps4, Fo4 | the first playable race's `singlePlayerMusic` | the hook's default file name | the hook sets it |
| `cfgSOUND_SHELL_MUSIC` empty | Fo3, FleetOps4, Fo4 | the first playable race's `singlePlayerMusic` | no shell track | an empty name is no file |
| `cfgSOUND_LOADING_MUSIC` absent | Fo3, FleetOps4, Fo4 | the menu music plays on | the hook's default file name; the menu music plays on when the mount has no such file | the hook sets it |
| menu music | Sta1Classic, Sta2Classic | the first playable race's `singlePlayerMusic`, looped | the one sound the executable names, looped | the executables read no key and no race for it |
| menu or loading file the mount lacks | all | asked for again every few seconds | left out of the list, with one warning in the log | the hook skips it when it builds the list |
| menu music under a full-screen movie | all | ran on unheard | starts from its first track when the movie ends | the menus open after the intro |
