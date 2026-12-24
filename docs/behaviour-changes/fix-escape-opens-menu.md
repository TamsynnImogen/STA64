# PR #0000: Escape always opens the in-game menu

Evidence grade: that one press opens the menu, whatever is armed, is read from data (the input map) and read from the executable, static, for the Armada II family. That the armed command survives the menu is inferred from the same reading (nothing on the menu's path resets it), not measured. Armada I does not bind Escape in a match (read from data and from the executable, static); that it opens the menu there is STA64's convenience.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Escape while a command waits for its target or a building for its site | All | The first press only cancelled the command or placement; the menu took a second press. | The first press opens the menu. | The originals of the Armada II family have no cancel on Escape. It looked as if the key did not work. |
| An armed command or placement when the menu opens (Escape or the HUD's menu button) | All | Dropped. | Still armed when the menu closes. | Follows the originals of the Armada II family (inferred). |
| Cancelling an armed command or placement | All | Escape or right-click. | Right-click. | As above. |
| Points laid with the waypoint key held (patrol, move path) when the menu opens | Sta1Classic (patrol), All (move path) | Escape dropped patrol points; a move path went out when the menu closed. | Both are dropped when the menu opens. An armed Patrol stays armed. | An order must not go out because a key was let go under the menu. STA64's rule; not measured. |
| Key that leaves a decided match | All | Escape, also when the game menu's key was rebound. | The game menu's key. | The rebound key did nothing there. |
| Placement ghost while the menu is open | All | Removed. | Stays where it was. | The placement stays armed. |
| Hint when a command is armed | All | Ended in "(Esc cancels)". | Without it. | No longer true. |
| Escape in a session started from the map editor (test play included) once a side is eliminated | All | Did nothing: the menu took the match for decided, the key that leaves a decided match did not. | Opens the menu. | Both, and the result banner, now ask the same check. |
