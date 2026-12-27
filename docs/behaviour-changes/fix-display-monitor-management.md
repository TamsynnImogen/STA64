# PR #2914: Select the desktop output for the game window

Evidence grade: not measured on physical multi-monitor systems.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Desktop fullscreen and startup placement | All desktop profiles | Fullscreen used the window's current monitor. The window manager chose the initial output. | The player can choose an output and supported fullscreen mode. The game records the output and mode observed by the window backend. If the output disappears, it tries the primary or first available output. | Support persistent display choice and docking. |

On a KWin virtual Wayland desktop, a saved secondary output at [1280, 0]
was selected despite a stale ordinal. Disabling that output moved the game
to the remaining output and rewrote its preference. On the physical Linux
laptop the windowed game identified its 1920 x 1200 internal panel.
A 300-tick sim-only session wrote no display settings.

An X11 run without a window manager reproduced a false fullscreen acknowledgement:
the window remained 1024 x 768 on a 1440 x 900 output. The adapter now checks the
surface extent and the window manager's fullscreen property before persisting.
