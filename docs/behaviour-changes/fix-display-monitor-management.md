# PR #2914: Select the desktop output for the game window

Evidence grade: not measured on physical multi-monitor systems.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Desktop fullscreen and startup placement | All desktop profiles | Fullscreen used the window's current monitor. The window manager chose the initial output. | The player can choose an output and supported fullscreen mode. The game records the output and mode observed by the window backend. If the output disappears, it tries the primary or first available output. | Support persistent display choice and docking. |
