# PR #2668: The cargo bar has the colour of its text, and a menu button without a picture is blank

Armada I and STA64's own HUD look are unchanged. Evidence for the original's side: read from the executables, static, and the installs' own sprite tables (read from data). Not measured in a running game.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Colour of the cargo bar of one selected freighter or cargo ship, stock HUD | Sta2Classic, Fo3, FleetOps4, Fo4 | `infoSingleDilithiumBarColor`, `infoSingleLatinumBarColor` or `infoSingleMetalBarColor`, and the theme's colour for biomatter where the sheet gives none. | The resource's colour in the readout (`resource_N_color`, else the game's own palette), as the text has. | The original has one palette for both and reads none of these keys. |
| Colour of a dilithium moon's bar, stock HUD | Sta2Classic, Fo3, FleetOps4, Fo4 | `infoSingleDilithiumBarColor`. | The resource's colour in the readout. | The original draws it with the cargo bar. |
| Colour of the cargo text of an empty cargo ship and of mission goods | Sta2Classic, Fo3, FleetOps4, Fo4 | The plain text colour. | The palette's colour for a hold without a resource. | As the original. |
| Menu button whose picture no sprite table of the install has | Sta2Classic, Fo3, FleetOps4, Fo4 | An empty square in STA64's button colour. | Nothing is drawn; the place can still be clicked and has its tooltip. | As the original. |
| Trade menu button of a player whose race has `canTrade = 0` | Sta2Classic, Fo3, FleetOps4, Fo4 | Shown with a cargo ship selected. | Not shown. | The original asks the player's race first. |
