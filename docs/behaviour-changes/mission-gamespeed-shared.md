# PR #2161: Game speed: one shared setting for player and script, and turns that follow it

Evidence grade: read from the executable, static (Armada I's speed field and its message; the cineractive mode in Roots and Armada I); that Roots' options write the script's field is inferred. Not run on the bench.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| The player's game speed (0.5x/1x/2x at the match setup) | every profile | Client-side pace that multiplied on top of a script's setting; restored from the save's client record | A lockstep write of the session's game-speed setting on the first tick (half or twice the default setting); a script's later write replaces it and the other way round; kept in the replay and the snapshot | The original's player choice and script write one session setting; the last writer wins |
| The player's "0.5x" choice | every profile | Half the pace | Half the default setting, rounded up (not half where the default is odd); interim, the shell's own setting steps are not offered | The choice is now a write of the setting, which is a whole number |
| `Game.gameSpeed = n` | every profile with mission Lua | The clock ran at the setting's ratio to the default, times the player's match speed | The clock runs at the setting's ratio to the default alone | As above |
| Game speed during a cineractive | every profile | The setting applied | Real time whatever the setting | The engines' speed modifier is 1.0 in their cineractive mode |
| Speed in a network game | multiplayer | `Action::SetSpeed` and `TurnConfig::speed_percent` (unused by the client); only the host's script could write the setting | The host's own seat or its script writes the setting with `CommandKind::GameSpeed`, a peer is refused; `Action::SetSpeed` is refused and `speed_percent` is 100 (protocol 107); every peer paces its turns by the setting | One setting, applied on every peer at the same tick |
| Starting game speed (`cfgDEFAULT_GAMESPEED`, `GAMESPEED_SCALING`) | Roots | Every session started at real time, whatever the header set | A session runs at the default setting times the scaling of real time; the session's setting scales that pace by its ratio to the default; a cineractive runs at real time | The engine's speed is the setting times the scaling from the start of the session |
