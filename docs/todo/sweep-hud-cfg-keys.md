# HUD cfg sweep: help button tooltip modes and the tooltip frame (PR #2103)

## Needs your check

- [?] Armada II: the framed tooltip mode (help button pressed once) against the original at one window size: the frame's place over the HUD, the side stack's growth with a long verbose text, the text's position in it and the black rectangle behind it. The layout is read from the executable only; no frame of the original shows it. Bench checklist #1772.

## Follow-ups

- [ ] The help button's start mode: the original starts from a value in the player's profile; STA64 starts at the pointer at each launch and keeps the choice for the session. Establish whether the original saves the button's choice and where, then follow it. Tracked in #879.
- [ ] Fleet Operations look: draw the tooltip frame in the framed mode once that look takes the stock tooltip box (#1159); until then the framed mode keeps the verbose text at the pointer there. Tracked in #879.
