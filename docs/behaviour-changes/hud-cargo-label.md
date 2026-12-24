# PR #2651: The cargo text of a selected freighter is the game's own

Armada I is unchanged; STA64's own HUD look changes only by the hold of other players' craft. Evidence for the original's side: read from the executables, static. Not measured in a running game.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Cargo text of one selected freighter or cargo ship, stock HUD | Sta2Classic, Fo3, FleetOps4, Fo4 | STA64's own words and "amount/capacity", inside the cargo bar, and only where the bar is tall enough. | The game's own string and the whole units aboard ("name: amount"), or its string for an empty hold, in `infoSingleCaptainTextArea`, in the resource's colour. The bar has no text. | The original's text, place and colour. |
| Cargo of another player's selected freighter or cargo ship, every HUD look | Sta2Classic, Fo3, FleetOps4, Fo4 | Hidden. | Text and bar show as for the player's own craft, while the craft is visible. Its build queue stays hidden. | The original's panel has no test of the owner. |
| Traded crew in the hold, stock HUD | Sta2Classic, Fo3, FleetOps4, Fo4 | "Cargo". | The game's own word for crew, in the crew readout's colour. | As the original. |
| The hold on a sheet without a cargo bar but with `infoSingleCaptainTextArea` | Sta2Classic, Fo3, FleetOps4, Fo4 | On STA64's own card beside the panel. | In the area only. | The original's place. |
| The same text for a craft with a captain's name | Sta2Classic, Fo3, FleetOps4, Fo4 | As above. | The game's text, inside the bar as before; the name keeps the area. | STA64's own rule: both have the same area. |
| Biomatter in that text for a race with `planetCrewAccumulationModifier = 0` | Fo4 | The ordinary name. | The other name. | Roots tests the player's race's value for zero. |
| Open menu after a build key | Sta2Classic, Fo3, FleetOps4, Fo4 | Only the build menu closed, after a construction ship's or an evolving craft's press. | The formation and order menus and the build menu of a class with `research` or `evolve` close too; the AI menu and a yard's build menu stay. | As the original. |
| Long tooltip of a special-weapon button | Sta2Classic, Fo3, FleetOps4, Fo4 | The text and `verboseTooltip`. | Also a line for each technology the weapon still needs. | As the original. |
