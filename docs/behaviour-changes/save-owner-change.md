# PR #2731: A craft that changes sides while it warps in no longer spoils the save

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `warpIn` result that a script gives to a side in flight | FO3, FO4, Roots | it stopped, waited and went to the side that called it in; a save until then was refused on loading, and others went on seeing it as neutral | same flight, the save loads, and others see it as its side's | the hooks keep the calling side in the flight and give it back on arrival with the routine a script's change of side uses (read from the hooks, static); that nobody sees it as neutral afterwards is inferred |
| `warpIn` result of a class with `perceivedNeutral` | FO3, FO4, Roots | a save during the flight was refused on loading | loads; seen as neutral once it has its side, as before | save fix |
| yards attached to a research station that changes sides | FO3, FO4, Roots | their own repair queue, recrewing, docks and resupply went on under the new side; a yard that others saw as the new side's already spoiled the save | they end, as they do for the station | the original gives each attached station over with the same routine as the station (read from the executable, static) |
| armed special button, when a special given for a time leaves the ship before the target is clicked | A2, FO3, FO4, Roots | the click could aim another special that moved to the button's place | the armed command stays with its weapon, or ends when the weapon is gone | held orders already compare the weapon |
