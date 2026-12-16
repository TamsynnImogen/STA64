# Roots wormholes answer their display name to scripts (#2139)

- [?] A wormhole's map record carries its name only above the engine's file version threshold (the engine's load compares the reader's version; read from the executable, static). That this is the map header's `version` is a structural reading: confirm it on a map saved at or below that threshold, if one exists. (#2028)
