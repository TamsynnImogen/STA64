# PR #2663: A ship keeps the name its map gave it when it is replaced

Evidence grade: read from the executable, static (how a craft's name is loaded from the map and set). That a scripted shot stays where a gone ship was: read from the executables, static, and measured in Roots for a replaced ship; Armada I was not read for this and gets the same rule. Synthetic regression tests.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| a name the map file gives a craft or station | A2, FO3, FO4, Roots, STA64's own | only shown; the simulation drew another name | the craft's name, set like a script's: a name in the class's `possibleCraftNames` takes that entry | the engine sets it as it loads the map |
| the same name when the ship is replaced (`replacementKeepName = 1`), promoted, separated or copied | A2, FO3, FO4, Roots, STA64's own | the new ship had the drawn name | it has the map's name | as above |
| `entity.name` of such a craft | FO4, Roots | the drawn name | the map's name | as above |
| a mission empties such a name | A2, FO3, FO4, Roots | the map's name showed again | the ship has no name of its own | as above |
| a ship of a formation move that is replaced with `replacementMaintainOrders = 1` | FO3, FO4, Roots | flew to the leader's own place in the layout | flies to the point the move was ordered to, or to the last point queued | measured in Roots |
| a ship that is replaced after a queued move was given to several ships | FO3, FO4, Roots | flew to its own place beside the last point | flies to the last point itself | as above |
| a cutscene shot on a unit that is replaced | every profile | the shot went over to the new unit | it stays at the old unit's last place until the next shot | the shot's track keeps its last value when its object is gone |
| a cutscene shot on a unit that dies or is removed | every profile | the shot went on with the wreck, then the whole camera stood still | the followed end stays where the unit died; a flight of the eye goes on | as above |

Replays and saves now hold these names.
