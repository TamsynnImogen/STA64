# PR #3048: Main menu follows the Single Player switch

Evidence grade: read from the executable, static (the hooks); the kept button places measured.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `cfgSINGLE_PLAYER_ENABLED = 0` in `RTS_CFG.h` | Fo3, FleetOps4, Fo4 | entry not read: Single Player button shown | no Single Player button; the other buttons keep their places (the plain menu closes up); a saved game is loaded from the in-match menu only | the hooks read the switch |
