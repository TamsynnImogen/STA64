# PR #NNNN: the Fleet Operations front end plays cfgSOUND_SHELL_MUSIC

Evidence grade: read from the executable, static (the hooks read the key); its value read from data.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| front-end music | Fo3, FleetOps4, Fo4 | the first playable race's `singleplayermusic` | `RTS_CFG.h` `cfgSOUND_SHELL_MUSIC` when set and non-empty, else as before | the Fleet Operations hooks read the key for the menus |
