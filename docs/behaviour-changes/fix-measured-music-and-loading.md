# PR #2640: the menu list takes only race tracks whose exact file is there

Evidence grade: measured.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `singlePlayerMusic`, `multiPlayerMusic`, `track#` in the menu list | FleetOps4, Fo4 | a name also took a file of the same stem with another extension | the mount must hold the very file named, extension included; otherwise the track is left out with a warning | the originals leave such a track out |
