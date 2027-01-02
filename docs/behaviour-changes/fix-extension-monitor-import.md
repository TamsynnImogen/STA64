# PR #2922: First display choice from A2FOExtensions

Evidence comes from the published extension's Game monitor selection description at revision `7eaa2c7`. A physical Windows comparison remains open in #2231.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `[Display] GameMonitorDevice` in the host Data directory | Windowed Windows client using an A2FOExtensions install | The first launch chose the default output. | If no STA64 monitor preference exists, match the authored Win32 adapter name before choosing the default. Record the active display in STA64 settings after native confirmation. | Carry the player's existing monitor choice into STA64. |

The original extension keeps its own saved device when the monitor disconnects. STA64 keeps the extension file intact and records a confirmed fallback in its own settings.
