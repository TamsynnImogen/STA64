# PR #2879: The cinematic window follows Armada II's shot director in Fleet Operations and Roots

Armada I, Armada II and STA64's own content are unchanged. Evidence for the original's side: read from the executables and the Fleet Operations hooks, static. Not measured in a running game.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| What the cinematic window shows and how it is framed | Fo3, FleetOps4, Fo4 | Armada I's rules: only the player's own ships, at a fixed angle. | Armada II's shot director: the strongest event among everything the player's team sees, framed by its shot. | These games run Armada II's code for it unchanged. |
| `directorRadiusScale` | Fo3, FleetOps4, Fo4 | Ignored. | Scales the size a class is framed by, as in Armada II. | Same code. |
| `cfgCINEMATIC_WINDOW_ENABLED` in `RTS_CFG.h` | Fo3, FleetOps4, Fo4 | Ignored: the interface layout alone decided. | `0` hides the whole window, frame and still picture included. Another value, or no entry, leaves it to the layout. | The Fleet Operations hooks read it. |
