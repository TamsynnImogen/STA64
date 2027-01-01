---
"sta64": patch
---

The game no longer closes when a screen is redrawn in the same frame in which one of its fields or lists is painted, for example a multiplayer room that changes while you click into the chat line. Should a command of that kind still fail somewhere, the game now writes it to the log and carries on; each kind of failure is logged once.
