# PR #2651: The cargo text of a selected freighter is the game's own

Armada I and STA64's own HUD look are unchanged. Evidence for the original's side: read from the executables, static. Not measured in a running game.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Cargo text of one selected freighter or cargo ship, stock HUD | Sta2Classic, Fo3, FleetOps4, Fo4 | STA64's own words and "amount/capacity", inside the cargo bar, and only where the bar is tall enough. | The game's own string and the whole units aboard ("name: amount"), or its string for an empty hold, in `infoSingleCaptainTextArea`, in the resource's colour. The bar has no text. | The original's text, place and colour. |
| The same text for a craft with a captain's name | Sta2Classic, Fo3, FleetOps4, Fo4 | As above. | The game's text, inside the bar as before; the name keeps the area. | STA64's own rule: both have the same area. |
| Biomatter in that text for a race with `planetCrewAccumulationModifier = 0` | Fo4 | The ordinary name. | The other name. | Roots tests the player's race's value for zero. |
| Open menu after a build key | Sta2Classic, Fo3, FleetOps4, Fo4 | Only the build menu closed, after a construction ship's or an evolving craft's press. | The formation and order menus and a research station's build menu close too; the AI menu and a yard's build menu stay. | As the original. |
| Long tooltip of a special-weapon button | Sta2Classic, Fo3, FleetOps4, Fo4 | The text and `verboseTooltip`. | Also a line for each technology the weapon still needs. | As the original. |
