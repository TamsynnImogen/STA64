# PR #2640: the menu list takes only race tracks whose exact file is there; the loading screen has its sky

Evidence grade: measured (the sky in Roots; read from the executable, static, for Fleet Operations).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `singlePlayerMusic`, `multiPlayerMusic`, `track#` in the menu list | FleetOps4, Fo4 | a name also took a file of the same stem with another extension | the mount must hold the very file named, extension included; otherwise the track is left out with a warning | the originals leave such a track out |
| beside the loading picture in a wide window | Fo3, FleetOps4, Fo4 | black | the sky model the engine opens for this screen, seen straight ahead; from the mount, else from the model folder beside `Data`; black when neither has one or its texture is missing | the original draws that sky behind the picture |
