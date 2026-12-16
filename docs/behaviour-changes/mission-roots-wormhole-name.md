# PR #2139: Roots wormholes answer their display name to scripts

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `entity.name` on a wormhole (Roots mission Lua) | Fo4 | "" unless a script wrote a name | The name the map file gives the wormhole (its own name buffer, bytes up to the NUL as stored: not trimmed, not decoded; only in maps above the engine's file version threshold), which a script write replaces; "" when the map gives none (read from the loader source and the executable, static) | The loader answers the engine's one name buffer, which the map file fills |
| `Wormhole.name = s` | Fo4 | Kept as UTF-8 text (invalid bytes replaced), cut to the byte limit on a character boundary | Kept as the script's bytes up to the first NUL, cut at the engine's byte limit (a character may be split, as the engine copies bytes; the engine's copy has no bound, STA64 keeps what fits its buffer) | The engine copies a C string byte for byte |
| Match digest and lobby map digest | all | - | A map whose wormholes carry names hashes them with the match from tick 0; every map's lobby digest (`map_digest`, postcard of `MapDef`) moves by the new `wormhole_names` field | The names are sim state from map data |
