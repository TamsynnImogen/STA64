# PR #2995: Long list rows and the log's player buttons stay inside their boxes

Evidence grade: the list rows: not measured, STA64's own rule, the one its list of saved games has. The player button:
what the original does is read from the executable, static (Armada II; the other games of the family inferred); what
STA64 does instead is its own rule (docs/DIFFERENCES.md).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| A row of a menu list (maps, the map editor's maps, missions) whose text is wider than the list | all | the text ran out of the list over the picture behind it | cut at the edge of the row, and the row is no wider than its panel | STA64's own: nothing may stand beside the list |
| The winner's word on a player button in the Admiral's Log | Sta2Classic, Fo3, FleetOps4, Fo4 | behind the second line, where it ran under the race icon and was partly hidden | on a line of its own; the three lines stand closer together where they would not fit the button's height | STA64's own. The original writes the word behind the second line too, but in a narrow face; the fonts STA64 draws with are wider |
| A mission's name that is wider than its row in the stock mission list | Sta1Classic, Sta2Classic, Fo3, FleetOps4, Fo4 | centred, so that both ends were cut | starts at the row's left edge, only its end is cut | STA64's own: the beginning of a name tells more than its middle |
| Name and second line of such a button | the same | ran under the icon | cut before the icon | STA64's own. The original cuts at the button's edge and draws the icon over the text |
