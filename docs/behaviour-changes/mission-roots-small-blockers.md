# PR #2163: Roots mission Lua: messages after a load, the invincible flag's reach and the starting game speed

Evidence grade: read from the executable, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Starting game speed (`cfgDEFAULT_GAMESPEED`, `GAMESPEED_SCALING`) | Roots | Every session started at real time, whatever the header set | A session runs at the default setting times the scaling of real time; a script's setting scales that pace by its ratio to the default | The engine's speed is the setting times the scaling from the start of the session |
