# PR #2991: Minimap, Admiral's Log, stop key and Controls page

## Minimap: warnings, remembered stations and orders

Evidence grade: read from the executable, static, except where a row says otherwise.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `Marker`, `Text` of the events table | all | shown for the warning of a pause only | every event that plays shows its text, and its ring at the unit it is about; an event about no unit has a text and no ring | each engine raises these events at an object and shows both lines of the entry |
| `Marker` outside the map | all | the part of it that reached the map was drawn | no ring | the engine tests the place against the map |
| last-seen copies of stations | all with copies | no mark on the minimap | a dot or map icon as the living station's, in the colour of the owner it had | the copies are drawn in the same pass |
| an armed command and the minimap | Fo3, FleetOps4, Fo4 | the right press dropped the command and the click moved the selection | the command is aimed at the point, as in Armada II | the Fleet Operations builds leave Armada II's minimap input as it is |
| cursor over the minimap with a command or building armed | Sta2Classic, Fo3, FleetOps4, Fo4 | the arrow | the command's own cursor on open ground, its refused one where the command needs an object | same |
| repair on the minimap | FleetOps4, Fo4 | nothing | a green line from each selected craft on its way to a yard, and the repair yard picture on the yards on offer | the Fleet Operations 4 hook adds both |
| dragging in the minimap | all | a drag that left the square went on along its edge | it rests until the pointer is back on the square. Armada I: not read | the display must hold the pointer |
| dragging in the minimap in the tactical view | all | the view jumped from craft to craft while the button was held | one step per click. Armada I: not read | the tactical view takes the click only |
| a minimap click with Alt in the tactical view | all | looked at the nearest craft | looks at the point itself. Armada I: not read | Alt turns the snap off |
| the camera's outline in the tactical view | all | a white trapezoid | a yellow circle round the point the camera turns about, with a tick on the side it looks to. Armada I: not read | the tactical camera has its own outline |
| `minimapShipFilterBorder`, `minimapStationFilterBorder` | Sta2Classic, Fo3, FleetOps4, Fo4 | not read, no border | the named border, else the standard one | the filters are standard buttons |
| `MinimapMessage(object, ...)` | all | units only | any object of the map, nebulae and asteroid fields included, and a craft that has just been destroyed | the call asks only for an object of the map |

## What the Admiral's Log counts

Evidence grade: read from the executable, static, except where a row says otherwise.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| ships and stations built (Military, Build and Score screens) | Sta2Classic, Fo3, FleetOps4, Fo4 | those built in the match, or come of a change of class | every entry of the Ships list, so those a side starts with or a script brings count too | the engine counts the entries; it raises the military score |
| strength on the Timeline | Sta2Classic, Fo3, FleetOps4, Fo4 | finished, living craft of a class the lists have a group for | every craft and station there is, also one under construction or going down, at its full cost | the engine sums its list of craft without asking for their state |
| a Timeline column without any strength | Sta2Classic, Fo3, FleetOps4, Fo4 | the icons due there moved to the next column | they are lost | the column takes them and draws nothing |
| what a battle is | Sta2Classic, Fo3, FleetOps4, Fo4 | losses less than 20 seconds apart, anywhere | fighting at one planet: a hit on an enemy opens it, and it ends after five minutes without a new fighter or a loss. A target counts again after five minutes. A map without planets has one place | the engine keeps battles by place |
| ships lost in a battle | Sta2Classic, Fo3, FleetOps4, Fo4 | every loss in the time window | fighters of that battle that somebody destroyed, in Armada II also those boarders took | same |
| a ship boarders took | Sta2Classic | stayed on the old owner's list | ends there as taken, or assimilated, and opens an entry for its new owner, which counts as built | the engine writes both |
| a ship destroyed on its way to be decommissioned | Sta2Classic | recycled | destroyed | only a finished decommission is recorded as recycled |
| a derelict a neutral scavenger took home | Sta2Classic, Fo3, FleetOps4, Fo4 | recycled | the game's own word for it | the engine has an end of its own for it |
| `Entity:replace` by something that is no ship or station | Fo3, FleetOps4, Fo4 | recycled | the entry has no end | read from the hook, static |
| the log after loading a save | Sta2Classic, Fo3, FleetOps4, Fo4 | began at the load | goes on from the save | STA64's own: whether the originals keep it is not read |

A save now holds the log. A save made before has none, and its log begins at the load, as before.

## Stop key and Controls page

Evidence grade: read from the executable, static, except where a row says otherwise.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| a stop key the player chose, and S and Space where the input map gives none | Sta2Classic, Fo3, FleetOps4, Fo4 | every selected unit stopped and a producer lost its whole queue | the palette's stop command, as from the map's key: one selected unit needs the command's `source` flags, and a producer loses the build in work only | one rule for the command, whichever key gives it (decided 2026-12-31) |
| stop on a producer that builds | Sta2Classic, Fo3, FleetOps4, Fo4 | the build ended; the producer went on firing | it stops as well; the rest of its queue goes on | the command reaches the unit too |
| a command and the open menu | Sta2Classic, Fo3, FleetOps4, Fo4 | the menu stayed open | it closes. The alert, autonomy, buy, sell and recycle commands leave it | same switch in the palette |
| cancel and the open menu | Sta2Classic, Fo3, FleetOps4, Fo4 | closed the build menu only | closes any menu of the palette, under the same condition as before | same |
| `keymapLabel` | Sta1Classic | not read | the control of `Input.map` with that label builds the item, also at a yard at work; with an `Input.map` the items' `hotkeyLabel` keys on the build page no longer act | Armada I's build keys |
| the key for the next ship | FleetOps4 | W | left bracket | read from data: W is Roots' |
| Controls page: keys shown | Sta2Classic, Fo3, FleetOps4, Fo4 | STA64's default for every order but Stop | the input map's key for each order it gives one | it is the key that works |
| Controls page: S or Space for another action | all | refused until Stop was bound to something else | taken; Stop keeps the other one | STA64's own page: most games take Stop's key from their input map |
| Controls page: a key the map gives an order, or a special weapon | Sta2Classic, Fo3, FleetOps4, Fo4 | not noticed, except for Stop | refused for an order; told for a weapon | STA64's own page |
| a build key on a group, camera reset, view switch, strategic icon or Armada I rail key | all with build keys | both acted | the build only | STA64's own rule for its fixed keys, now for all of them |
