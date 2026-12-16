# PR #2154: Roots mission Lua: message alignment and nebula tumbling drawn

Evidence grade: read from the executable and the loader source, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `UI:addMessage`, `print` lines, `UI.teamText` / `SetTeamText` positions | Armada II family | Points on an interim canvas stretched over the window | Points on the GUI canvas (`cfgSCREEN_WIDTH` × `cfgSCREEN_HEIGHT`, the titles' canvas) | The engine draws this text in GUI canvas units |
| `UI.Justify.*ByLine` | Armada II family | Lines started at the block's left edge, as the plain form | Each line aligned by the horizontal mode | The engine places each line of a by-line message by its own width |
| Nebula a script made | Armada II family | Drawn as a plain model: no tumble, no board fade, no nebula light; `deltaRoll`/`deltaYaw`/`deltaPitch` noted as unhandled | Drawn as a map nebula: random start orientation, board fade, light, tumbling by its own or the script's weights | A script-made nebula is the same engine nebula object |
