# PR #2139: Roots wormholes answer their display name to scripts

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `entity.name` on a wormhole (Roots mission Lua) | Fo4 | "" unless a script wrote a name | The name the map file gives the wormhole (its own 128-byte name buffer, raw text), which a script write replaces; "" when the map gives none (read from the loader source and the executable, static) | The loader answers the engine's one name buffer, which the map file fills |
