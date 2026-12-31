# PR #0: Armada II missions play through: loops, zoom, start stocks, unset handles

Evidence grade for every row: read from the executables, static (stock Armada II; Fleet Operations and Roots
keep the routines where they were compared). Not measured.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| a map path's `pathType` 2 | all | ignored until a script set the type: `Goto` along the path ended at its last point | `Goto` along it patrols the path, until the script sets another type | the engine reads the type from the path the map loaded |
| `SetCameraZoom`, `Camera:zoom` | all | nothing happened | the level sets the strategy camera's height between `OVERVIEW_MIN_HEIGHT` and `OVERVIEW_MAX_HEIGHT`; the player's angle stays | the engine's rule for the level |
| script camera move outside a cutscene onto a unit replaced in the same update | all | skipped | goes to the replacement | the move was lost |
| a nil handle in a converted mission's call | Sta1Classic, Sta2Classic and mods of their missions | the call failed and its step stopped | the call answers as for the handle 0, no object | an array slot the script never set reads 0 in the original |
| `IsShipAliveAndOffMap` | Armada II calls | false for stations and map objects | any live object | the guard asks for a live object, not a ship |
| `entity:canPlayerSee` | all | true for what an ally sees | the player's own scan only | the original reads the player's own scan |
| mission map without a team table | Armada II family | every team started with nothing | `STARTING_DILITHIUM`, `STARTING_LATINUM`, `STARTING_METAL`, `STARTING_CREW`, their sum as biomatter, `SINGLE_PLAYER_OFFICER_LIMIT` | the header fills every team before the map's table replaces it |
| script defend fleet, random guard point | Armada II family | up to the map's edge | x and z stay `MAP_EDGE_BUFFER` inside it | the engine keeps the buffer |
| script siege fleet, cloaking spotter | Armada II family | alert unchanged | green alert after the cloak order | the engine sets it |
| `moons_team_N` in mission rules | Armada II family | always the start value | the resource objects each team owns, every 20 seconds | the engine counts them |
