# PR #1784: panel group tint read from the install's button ODF (issue #1773)

Evidence grade: read from data (the `colorNormal`, `colorMouseOver`, `colorPressed` keys of the shared button ODF); that the engine tints by their ratios is read from the executable, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| hover and pressed tint of the button panel group | Sta2Classic stock HUD | fixed per-channel factors in code, measured at one window size | per-channel ratios of the shared button ODF's `colorMouseOver` and `colorPressed` to `colorNormal`; no tint when the install's ODF lacks the trio | clean-room (ADR 0003): no game-file values in code; the original reads them from the ODF |
