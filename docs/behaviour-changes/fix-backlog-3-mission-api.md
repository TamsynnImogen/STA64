# PR #3012: Mission scripts: the API

## Roots mission scripts: objects, fields and map

| key / rule | profiles | before | after | why |
|---|---|---|---|---|
| a field that neither the original nor STA64 gives a script handle (entity, player, `Objectives`, timer); a member of the original that STA64 does not bind yet keeps the stand-in | every profile with scripts | a stand-in that counts as true | nil, still counted | the loader answers nil (read from the loader source, static) |
| `Timer.getAll()` | every profile with scripts | listed every timer ever made, stopped ones in their place | a stopped timer leaves its place, later ones move down and the list keeps its length | the loader's list (read from the loader source, static) |
| `Camera.target` read | every profile with scripts | the last centred point only | the last centred place, also when an entity or a path named it | the loader keeps one place (read from the loader source, static) |
| handle from `Entity.add` after a replacement | FO, Roots | named the object that is gone | names the successor, as other handles do | one reference per object (read from the loader source, static) |
| `Entity.Type.BackgroundPlanet`, `Entity.Type.ConstructionObject` | every profile with scripts | matched nothing | match background planets and construction placeholders | their class labels (read from the executable, static) |
| `entity:addWeapon(name)` | FO, Roots | counted, no effect | adds the weapon at the first hardpoint entry, once per class and within `maxExtraWeapons` | read from the loader and the executable, static |
| `Map:getVisibility(pos, player)` | FO, Roots | counted, no answer | shrouded, fogged or visible, from that seat's own sight | read from the executable, static; the rim of a sight circle is interim |
| `UI.teamText` after a load | every profile with scripts | the text from before the load | empty | the engine clears it as it sets up the teams (read from the executable, static) |
| handle of a map's nebula: `class`, `hull`, `hullValue`, `maxHull`, `remove()` | every profile with scripts | nil, the values of a handle naming nothing, no effect | the nebula's class and hull; `remove()` takes the nebula away | they work on the nebula object (read from the loader source, static) |
| `allowConstruction = b` on a map's nebula | every profile with scripts | counted, read back the old value | reads back; building rules stay | the engine asks the switch only when it makes the nebula (read from the executable, static) |
| second argument of `Map:loadStarfield` and `Starfield_Load_New_Background_Geometry` | A2, FO, Roots | ignored | the stars are built again from that ODF; a missing file leaves them (STA64's own rule) | read from the executable, static |
| a script's background and stars after a load | A2, FO, Roots | the map's own | the script's | the choice is saved (read from the executable, static) |

## Armada II missions play through: loops, zoom, start stocks, unset handles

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
