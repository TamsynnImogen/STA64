# PR #2157: Roots mission Lua: game speed as shared lockstep state

Evidence grade: read from the loader source and Roots' engine, static; that every peer takes the setting is inferred (each runs the same script). Not run on the bench.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `Game.gameSpeed = n` (n at least one) | every profile with mission Lua | Ignored (counted as unsupported) | Sets the session's speed setting for every player through a lockstep command from the host's script; kept in the replay and the save; the clock runs at the setting's ratio to the profile's default setting. Interim: the player's match speed multiplies on top, where the original has the last writer win | The loader writes the engine's session speed setting, which paces the simulation |
| `Game.gameSpeed` (read) | every profile with mission Lua | Always the profile's default setting | The setting a script set (also one queued the same tick), else the default | The loader returns the session's setting |
