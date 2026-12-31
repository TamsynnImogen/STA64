# PR #0000: How the Admiral's Log looks

Evidence grade: read from the executable, static, except where a row says otherwise.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Build screen, order of the rows | Sta2Classic, Fo3, FleetOps4, Fo4 | opened by class name; a press chose the column, numbers always largest first | opens by date, earliest first; a press on the same column turns the order round, another column keeps the direction | the engine keeps one direction and flips it on the column already sorted |
| Tally screen, rows | Sta2Classic, Fo3, FleetOps4, Fo4 | one row per unit type, under the unit's name; rows past `bottomY` left out | one row per ship class (`shipClass`), under the class's text in the string table; every row laid out, the screen's rectangle cuts what runs past it | the engine tallies by ship class and has no row limit on this screen |
| Build screen, class names | Sta2Classic, Fo3, FleetOps4, Fo4 | as the ODF writes them | looked up in the string table, as on the Ships screen | the engine sends them through its string table |
| Ships screen, a destroyed ship | Sta2Classic, Fo3, FleetOps4, Fo4 | "destroyed by" and the side's name; no cause when none was known | the destroying craft's own name (its class without one), then its class and side in brackets on a second line; without a known craft the game's text for an unknown cause | the engine names the craft from its record |
| column headers of Battles, Build and Tally; Ships filter texts | Sta2Classic, Fo3, FleetOps4, Fo4 | STA64's own words | the label file's log section and the string table; STA64's words where the install has none, and for the first filter button | the engine reads them there |
| player button, second line | Sta2Classic, Fo3, FleetOps4, Fo4 | always the team number | a campaign mission and a match without teams: how the player stands to that side (ally, neutral, enemy); a match with teams: the team number | the engine chooses by the kind of match |
| scroll bar slider | Sta2Classic, Fo3, FleetOps4, Fo4 | could not be taken | a press on it takes it; the list follows in whole lines while the pointer is on the bar | the engine's bar |
| log pictures under a Fleet Operations hook | Fo3, FleetOps4, Fo4 | the `.png` of any mount came before every original file | mount by mount: the `.png`, then the original file, before the next mount is asked | read from the hook, static: it tries both names at one place before the next |
| native look and text export, Ships | Sta2Classic, Fo3, FleetOps4, Fo4 | one row per class with counts | one row per ship, by its own name, with how it ended | STA64's own list, brought in line with the Ships screen |
