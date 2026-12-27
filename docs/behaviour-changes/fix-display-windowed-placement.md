# PR #2925: Restore windowed monitor placement on X11

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Windowed monitor placement | Desktop X11, all content profiles | A manager placing the first window could override the requested output and STA64 saved the fallback. | When the window is still on the wrong output, retry once with the live frame decorations and observe the result before saving. | A two-output KWin Xwayland test reproduced the loss of the secondary selection. |

In a second control KWin moved the window after an unplug, while the saved monitor still named the disconnected output. The X11 adapter now checks active RandR connectors during inventory refresh and reconciles the preference even if the compositor has already moved the window.
